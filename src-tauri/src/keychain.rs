use std::fmt;

pub const KEYRING_SERVICE: &str = "com.draftkeep.app";
pub const KEYRING_ACCOUNT: &str = "database-master-key-v1";
pub const KEY_BYTES_LEN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeychainError {
    Unavailable(String),
    RngFailed(String),
    InvalidStoredKey(String),
}

impl fmt::Display for KeychainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(msg) => write!(
                f,
                "OS credential store is unavailable (refusing plaintext fallback): {}",
                msg
            ),
            Self::RngFailed(msg) => write!(f, "Failed to generate random database key: {}", msg),
            Self::InvalidStoredKey(msg) => {
                write!(f, "Stored database key is invalid: {}", msg)
            }
        }
    }
}

impl std::error::Error for KeychainError {}

pub trait SecretStore {
    fn get_secret(&self) -> Result<Option<String>, KeychainError>;
    fn set_secret(&self, secret: &str) -> Result<(), KeychainError>;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct OsKeyringStore {
    service: String,
    account: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl OsKeyringStore {
    pub fn new(service: impl Into<String>, account: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
        }
    }

    pub fn default_app() -> Self {
        Self::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl SecretStore for OsKeyringStore {
    fn get_secret(&self) -> Result<Option<String>, KeychainError> {
        let entry = keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| KeychainError::Unavailable(e.to_string()))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(KeychainError::Unavailable(e.to_string())),
        }
    }

    fn set_secret(&self, secret: &str) -> Result<(), KeychainError> {
        let entry = keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| KeychainError::Unavailable(e.to_string()))?;
        entry
            .set_password(secret)
            .map_err(|e| KeychainError::Unavailable(e.to_string()))
    }
}

/// Retrieves the existing 256-bit hex-encoded database key, or generates and stores one on first run.
/// Never falls back to plaintext storage when the credential store fails.
pub fn get_or_create_db_key(store: &dyn SecretStore) -> Result<String, KeychainError> {
    if let Some(existing) = store.get_secret()? {
        validate_hex_key(&existing)?;
        return Ok(existing);
    }

    let mut bytes = [0u8; KEY_BYTES_LEN];
    getrandom::fill(&mut bytes).map_err(|e| KeychainError::RngFailed(e.to_string()))?;
    let hex_key = hex::encode(bytes);
    store.set_secret(&hex_key)?;
    Ok(hex_key)
}

fn validate_hex_key(key: &str) -> Result<(), KeychainError> {
    let trimmed = key.trim();
    let decoded = hex::decode(trimmed)
        .map_err(|e| KeychainError::InvalidStoredKey(format!("not valid hex: {}", e)))?;
    if decoded.len() != KEY_BYTES_LEN {
        return Err(KeychainError::InvalidStoredKey(format!(
            "expected {} bytes, got {}",
            KEY_BYTES_LEN,
            decoded.len()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct MemoryStore {
        secret: RefCell<Option<String>>,
        fail: bool,
    }

    impl SecretStore for MemoryStore {
        fn get_secret(&self) -> Result<Option<String>, KeychainError> {
            if self.fail {
                return Err(KeychainError::Unavailable("locked".to_string()));
            }
            Ok(self.secret.borrow().clone())
        }

        fn set_secret(&self, secret: &str) -> Result<(), KeychainError> {
            if self.fail {
                return Err(KeychainError::Unavailable("read-only".to_string()));
            }
            *self.secret.borrow_mut() = Some(secret.to_string());
            Ok(())
        }
    }

    #[test]
    fn generates_and_reuses_256_bit_hex_key() {
        let store = MemoryStore {
            secret: RefCell::new(None),
            fail: false,
        };
        let k1 = get_or_create_db_key(&store).unwrap();
        assert_eq!(k1.len(), KEY_BYTES_LEN * 2);
        let k2 = get_or_create_db_key(&store).unwrap();
        assert_eq!(k1, k2);
    }

    #[test]
    fn refuses_plaintext_fallback_when_keychain_unavailable() {
        let store = MemoryStore {
            secret: RefCell::new(None),
            fail: true,
        };
        let err = get_or_create_db_key(&store).unwrap_err();
        assert!(matches!(err, KeychainError::Unavailable(_)));
        assert!(err.to_string().contains("refusing plaintext fallback"));
    }

    #[test]
    fn rejects_corrupted_stored_key() {
        let store = MemoryStore {
            secret: RefCell::new(Some("not-hex-key".to_string())),
            fail: false,
        };
        assert!(matches!(
            get_or_create_db_key(&store).unwrap_err(),
            KeychainError::InvalidStoredKey(_)
        ));
    }
}
