//! Application error type, serialised to the UI as `{ code, message, sw }`.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The card answered with a non-success status word.
    #[error("{message} (SW {sw:04X})")]
    Card { sw: u16, message: String },
    /// Malformed or unexpected data from the card, or a crypto check failed.
    #[error("{0}")]
    Protocol(String),
    /// PC/SC or reader problem.
    #[error("{0}")]
    Reader(String),
    /// Vault problem (locked, wrong password, corrupt file…).
    #[error("{0}")]
    Vault(String),
    /// Bad input from the UI.
    #[error("{0}")]
    Input(String),
    /// An irreversible operation was requested without the exact confirmation phrase.
    #[error("{0}")]
    ConfirmationRequired(String),
    #[error("{0}")]
    Io(String),
}

impl AppError {
    pub fn protocol(m: impl Into<String>) -> Self {
        AppError::Protocol(m.into())
    }
    pub fn input(m: impl Into<String>) -> Self {
        AppError::Input(m.into())
    }
    pub fn card(sw: u16, m: impl Into<String>) -> Self {
        AppError::Card {
            sw,
            message: m.into(),
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Card { .. } => "card",
            AppError::Protocol(_) => "protocol",
            AppError::Reader(_) => "reader",
            AppError::Vault(_) => "vault",
            AppError::Input(_) => "input",
            AppError::ConfirmationRequired(_) => "confirmation_required",
            AppError::Io(_) => "io",
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 3)?;
        st.serialize_field("code", self.code())?;
        // The status word travels in its own field, so the UI message of a
        // card error is the bare text (Display appends "(SW xxxx)" for logs).
        let (message, sw) = match self {
            AppError::Card { sw, message } => (message.clone(), Some(*sw)),
            other => (other.to_string(), None),
        };
        st.serialize_field("message", &message)?;
        st.serialize_field("sw", &sw)?;
        st.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_errors_serialise_the_status_word_once() {
        let v = serde_json::to_value(AppError::card(0x91AE, "Authentication error")).unwrap();
        assert_eq!(v["code"], "card");
        assert_eq!(v["message"], "Authentication error");
        assert_eq!(v["sw"], 0x91AE);
        assert_eq!(
            AppError::card(0x91AE, "Authentication error").to_string(),
            "Authentication error (SW 91AE)"
        );
        let v = serde_json::to_value(AppError::input("bad")).unwrap();
        assert_eq!(v["message"], "bad");
        assert!(v["sw"].is_null());
    }
}
