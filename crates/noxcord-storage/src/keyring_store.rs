use noxcord_model::SecretToken;
use std::sync::Mutex;
use thiserror::Error;

const SERVICE_NAME: &str = "noxcord";
const ACCOUNT_NAME: &str = "discord_token";

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("keyring error: {0}")]
    Keyring(String),
    #[error("lock poisoned")]
    LockPoisoned,
}

pub trait TokenStore: Send + Sync {
    fn save_token(&self, token: &SecretToken) -> Result<(), StorageError>;
    fn load_token(&self) -> Result<Option<SecretToken>, StorageError>;
    fn delete_token(&self) -> Result<(), StorageError>;
}

/// OS Keyring-backed token storage (Windows Credential Manager, macOS Keychain, Linux Secret Service).
#[derive(Debug, Default)]
pub struct KeyringTokenStore;

impl KeyringTokenStore {
    pub fn new() -> Self {
        Self
    }

    fn entry() -> Result<keyring::Entry, StorageError> {
        keyring::Entry::new(SERVICE_NAME, ACCOUNT_NAME)
            .map_err(|e| StorageError::Keyring(e.to_string()))
    }
}

impl TokenStore for KeyringTokenStore {
    fn save_token(&self, token: &SecretToken) -> Result<(), StorageError> {
        let entry = Self::entry()?;
        entry
            .set_password(token.expose())
            .map_err(|e| StorageError::Keyring(e.to_string()))
    }

    fn load_token(&self) -> Result<Option<SecretToken>, StorageError> {
        let entry = Self::entry()?;
        match entry.get_password() {
            Ok(pwd) if !pwd.trim().is_empty() => Ok(Some(SecretToken::new(pwd))),
            Ok(_) => Ok(None),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(StorageError::Keyring(e.to_string())),
        }
    }

    fn delete_token(&self) -> Result<(), StorageError> {
        let entry = Self::entry()?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(StorageError::Keyring(e.to_string())),
        }
    }
}

/// In-memory token store for tests and headless environments without a system keyring.
#[derive(Debug, Default)]
pub struct MemoryTokenStore {
    token: Mutex<Option<SecretToken>>,
}

impl MemoryTokenStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenStore for MemoryTokenStore {
    fn save_token(&self, token: &SecretToken) -> Result<(), StorageError> {
        let mut guard = self.token.lock().map_err(|_| StorageError::LockPoisoned)?;
        *guard = Some(token.clone());
        Ok(())
    }

    fn load_token(&self) -> Result<Option<SecretToken>, StorageError> {
        let guard = self.token.lock().map_err(|_| StorageError::LockPoisoned)?;
        Ok(guard.clone())
    }

    fn delete_token(&self) -> Result<(), StorageError> {
        let mut guard = self.token.lock().map_err(|_| StorageError::LockPoisoned)?;
        *guard = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_token_store_lifecycle() {
        let store = MemoryTokenStore::new();
        assert!(store.load_token().expect("load").is_none());

        let token = SecretToken::new("test.token.value");
        store.save_token(&token).expect("save");
        assert_eq!(
            store
                .load_token()
                .expect("load")
                .map(|t| t.expose().to_string()),
            Some("test.token.value".to_string())
        );

        store.delete_token().expect("delete");
        assert!(store.load_token().expect("load").is_none());
    }
}
