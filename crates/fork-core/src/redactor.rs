use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};

const MIN_SECRET_LEN: usize = 6;
const REPLACEMENT: &[u8] = b"***";

#[derive(Clone)]
pub struct SecretRedactor {
    matcher: Option<Arc<AhoCorasick>>,
    max_len: usize,
}

impl SecretRedactor {
    pub fn from_secrets<I, S>(secrets: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut patterns: Vec<String> = Vec::new();
        let mut max_len = 0usize;
        for s in secrets {
            let trimmed = s.as_ref().trim();
            if trimmed.len() >= MIN_SECRET_LEN && !patterns.iter().any(|p| p == trimmed) {
                max_len = max_len.max(trimmed.len());
                patterns.push(trimmed.to_string());
            }
        }

        if patterns.is_empty() {
            return Self {
                matcher: None,
                max_len: 0,
            };
        }

        let matcher = AhoCorasickBuilder::new()
            .match_kind(MatchKind::LeftmostLongest)
            .build(&patterns)
            .ok()
            .map(Arc::new);

        Self { matcher, max_len }
    }

    pub fn is_empty(&self) -> bool {
        self.matcher.is_none()
    }

    pub fn redact_bytes(&self, input: &[u8]) -> (Vec<u8>, usize) {
        let Some(ac) = &self.matcher else {
            return (input.to_vec(), 0);
        };
        let mut out = Vec::with_capacity(input.len());
        let mut count = 0usize;
        let mut last = 0usize;
        for mat in ac.find_iter(input) {
            out.extend_from_slice(&input[last..mat.start()]);
            out.extend_from_slice(REPLACEMENT);
            last = mat.end();
            count += 1;
        }
        out.extend_from_slice(&input[last..]);
        (out, count)
    }

    /// Streams arbitrary chunks into `inner`, holding back only `max_len - 1` trailing bytes
    /// so secrets split across OS pipe read boundaries are still caught and replaced with `***`.
    pub fn stream_reader<R: io::Read, W: Write>(
        &self,
        mut reader: R,
        mut writer: W,
    ) -> io::Result<usize> {
        let mut buf = [0u8; 8192];
        let Some(ac) = &self.matcher else {
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                writer.flush()?;
            }
            return Ok(0);
        };

        let overlap = self.max_len.saturating_sub(1);
        let mut pending: Vec<u8> = Vec::with_capacity(overlap + buf.len());
        let mut count = 0usize;

        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);

            if pending.len() <= overlap {
                continue;
            }

            let safe_limit = pending.len() - overlap;
            let mut out = Vec::with_capacity(safe_limit);
            let mut last = 0usize;
            for mat in ac.find_iter(&pending) {
                if mat.start() >= safe_limit {
                    break;
                }
                out.extend_from_slice(&pending[last..mat.start()]);
                out.extend_from_slice(REPLACEMENT);
                last = mat.end();
                count += 1;
            }

            let emit_end = last.max(safe_limit);
            if last < safe_limit {
                out.extend_from_slice(&pending[last..safe_limit]);
            }
            if !out.is_empty() {
                writer.write_all(&out)?;
                writer.flush()?;
            }
            pending.drain(..emit_end);
        }

        if !pending.is_empty() {
            let (out, c) = self.redact_bytes(&pending);
            count += c;
            if !out.is_empty() {
                writer.write_all(&out)?;
                writer.flush()?;
            }
        }

        Ok(count)
    }

    pub fn stream_shared<R: io::Read, W: Write>(
        &self,
        reader: R,
        writer: Arc<Mutex<W>>,
    ) -> io::Result<usize> {
        struct LockedWriter<T>(Arc<Mutex<T>>);
        impl<T: Write> Write for LockedWriter<T> {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                let mut guard = self
                    .0
                    .lock()
                    .map_err(|_| io::Error::other("writer mutex poisoned"))?;
                guard.write(buf)
            }
            fn flush(&mut self) -> io::Result<()> {
                let mut guard = self
                    .0
                    .lock()
                    .map_err(|_| io::Error::other("writer mutex poisoned"))?;
                guard.flush()
            }
        }
        self.stream_reader(reader, LockedWriter(writer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ChunkReader<'a> {
        chunks: Vec<&'a [u8]>,
        idx: usize,
    }

    impl<'a> io::Read for ChunkReader<'a> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.idx >= self.chunks.len() {
                return Ok(0);
            }
            let c = self.chunks[self.idx];
            self.idx += 1;
            let n = c.len().min(buf.len());
            buf[..n].copy_from_slice(&c[..n]);
            Ok(n)
        }
    }

    #[test]
    fn redacts_secret_split_across_pipe_chunks() {
        let redactor = SecretRedactor::from_secrets(["shpat_1234567890abcdef"]);
        let reader = ChunkReader {
            chunks: vec![b"token=shpat_123", b"4567890abcdef\nok"],
            idx: 0,
        };
        let mut out = Vec::new();
        let count = redactor.stream_reader(reader, &mut out).unwrap();
        assert_eq!(count, 1);
        assert_eq!(String::from_utf8(out).unwrap(), "token=***\nok");
    }

    #[test]
    fn ignores_short_values() {
        let redactor = SecretRedactor::from_secrets(["12345"]);
        let (out, count) = redactor.redact_bytes(b"id=12345");
        assert_eq!(count, 0);
        assert_eq!(out, b"id=12345");
    }
}
