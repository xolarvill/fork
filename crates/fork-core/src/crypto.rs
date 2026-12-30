use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::ForkError;

/// Lightweight yet strong Argon2id defaults tuned for older laptops (~32 MiB).
pub const DEFAULT_M_COST_KIB: u32 = 32 * 1024;
pub const DEFAULT_T_COST: u32 = 3;
pub const DEFAULT_P_COST: u32 = 1;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
const SALT_LEN: usize = 16;
const VMK_AAD: &[u8] = b"fork.vmk.wrap.v1";

#[derive(Clone)]
pub struct VaultKey(Zeroizing<[u8; KEY_LEN]>);

impl VaultKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        OsRng.fill_bytes(&mut bytes);
        Self(Zeroizing::new(bytes))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ForkError> {
        if bytes.len() != KEY_LEN {
            return Err(ForkError::Crypto(format!(
                "invalid vault key length: {}",
                bytes.len()
            )));
        }
        let mut arr = [0u8; KEY_LEN];
        arr.copy_from_slice(bytes);
        Ok(Self(Zeroizing::new(arr)))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedKeyRecord {
    pub version: u32,
    pub salt_b64: String,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub wrapped_b64: String,
}

fn derive_kek(
    passphrase: &str,
    salt: &[u8],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Zeroizing<[u8; KEY_LEN]>, ForkError> {
    let params = Params::new(m_cost, t_cost, p_cost, Some(KEY_LEN))
        .map_err(|e| ForkError::Crypto(format!("argon2 params: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, kek.as_mut())
        .map_err(|e| ForkError::Crypto(format!("argon2 derive: {e}")))?;
    Ok(kek)
}

pub fn encrypt_bytes(
    key: &[u8; KEY_LEN],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, ForkError> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, Payload { msg: plaintext, aad })
        .map_err(|e| ForkError::Crypto(format!("encrypt failed: {e}")))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn decrypt_bytes(
    key: &[u8; KEY_LEN],
    blob: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, ForkError> {
    if blob.len() < NONCE_LEN + 16 {
        return Err(ForkError::Crypto("ciphertext too short".to_string()));
    }
    let (nonce_bytes, ct) = blob.split_at(NONCE_LEN);
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = XNonce::from_slice(nonce_bytes);
    let pt = cipher
        .decrypt(nonce, Payload { msg: ct, aad })
        .map_err(|_| ForkError::Crypto("decryption authentication failed".to_string()))?;
    Ok(Zeroizing::new(pt))
}

pub fn wrap_vault_key(vmk: &VaultKey, passphrase: &str) -> Result<WrappedKeyRecord, ForkError> {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    let kek = derive_kek(passphrase, &salt, DEFAULT_M_COST_KIB, DEFAULT_T_COST, DEFAULT_P_COST)?;
    let wrapped = encrypt_bytes(&kek, vmk.as_bytes(), VMK_AAD)?;
    Ok(WrappedKeyRecord {
        version: 1,
        salt_b64: B64.encode(salt),
        m_cost: DEFAULT_M_COST_KIB,
        t_cost: DEFAULT_T_COST,
        p_cost: DEFAULT_P_COST,
        wrapped_b64: B64.encode(wrapped),
    })
}

pub fn unwrap_vault_key(record: &WrappedKeyRecord, passphrase: &str) -> Result<VaultKey, ForkError> {
    let salt = B64
        .decode(&record.salt_b64)
        .map_err(|e| ForkError::Crypto(format!("invalid salt base64: {e}")))?;
    let wrapped = B64
        .decode(&record.wrapped_b64)
        .map_err(|e| ForkError::Crypto(format!("invalid wrapped key base64: {e}")))?;
    let kek = derive_kek(passphrase, &salt, record.m_cost, record.t_cost, record.p_cost)?;
    let pt = decrypt_bytes(&kek, &wrapped, VMK_AAD).map_err(|_| ForkError::InvalidPassphrase)?;
    VaultKey::from_bytes(&pt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_unwrap_roundtrip_and_wrong_password() {
        let vmk = VaultKey::generate();
        let rec = wrap_vault_key(&vmk, "correct-horse-battery").unwrap();
        let recovered = unwrap_vault_key(&rec, "correct-horse-battery").unwrap();
        assert_eq!(vmk.as_bytes(), recovered.as_bytes());
        assert!(matches!(
            unwrap_vault_key(&rec, "wrong-password"),
            Err(ForkError::InvalidPassphrase)
        ));
    }

    #[test]
    fn encrypt_decrypt_checks_aad() {
        let vmk = VaultKey::generate();
        let ct = encrypt_bytes(vmk.as_bytes(), b"secret-token", b"prof-1").unwrap();
        let pt = decrypt_bytes(vmk.as_bytes(), &ct, b"prof-1").unwrap();
        assert_eq!(pt.as_slice(), b"secret-token");
        assert!(decrypt_bytes(vmk.as_bytes(), &ct, b"prof-2").is_err());
    }
}
