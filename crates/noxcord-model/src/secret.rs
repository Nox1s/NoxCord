use std::fmt;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Wrapper around a sensitive Discord authentication token.
/// Guarantees the token is never leaked in Debug/Display logs and is zeroed on drop.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct SecretToken(String);

impl SecretToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into().trim().to_string())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretToken([REDACTED])")
    }
}

impl fmt::Display for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_token_redacts_debug_and_display() {
        let raw = "mfa.super_secret_token_value_12345";
        let token = SecretToken::new(raw);

        let debug_str = format!("{token:?}");
        let display_str = format!("{token}");

        assert!(!debug_str.contains(raw));
        assert!(!display_str.contains(raw));
        assert_eq!(debug_str, "SecretToken([REDACTED])");
        assert_eq!(display_str, "[REDACTED]");
        assert_eq!(token.expose(), raw);
    }

    #[test]
    fn secret_token_trims_whitespace() {
        let token = SecretToken::new("  abc.def.ghi \n");
        assert_eq!(token.expose(), "abc.def.ghi");
    }
}
