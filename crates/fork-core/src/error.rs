use thiserror::Error;

#[derive(Debug, Error)]
pub enum ForkError {
    #[error("vault is not initialized")]
    VaultNotInitialized,

    #[error("vault is locked")]
    VaultLocked,

    #[error("invalid passphrase")]
    InvalidPassphrase,

    #[error("biometric verification cancelled")]
    BiometricCancelled,

    #[error("biometric authentication unavailable on this device")]
    BiometricUnavailable,

    #[error("project authorization required")]
    ApprovalRequired,

    #[error("project binding is paused")]
    ProjectPaused,

    #[error("manifest error: {0}")]
    Manifest(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("database error: {0}")]
    Db(String),

    #[error("io error: {0}")]
    Io(String),

    #[error("ipc error: {0}")]
    Ipc(String),
}

impl From<rusqlite::Error> for ForkError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Db(value.to_string())
    }
}

impl From<std::io::Error> for ForkError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for ForkError {
    fn from(value: serde_json::Error) -> Self {
        Self::Db(format!("json error: {value}"))
    }
}
