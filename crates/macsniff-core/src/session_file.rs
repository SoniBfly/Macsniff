use crate::{InspectionSession, SessionError};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SESSION_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SessionFileError {
    #[error("session path must have a .json extension")]
    Extension,
    #[error("session file is too large (maximum 2 MiB)")]
    TooLarge,
    #[error("session file I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Invalid(#[from] SessionError),
}

pub fn save(path: &Path, session_json: &str) -> Result<(), SessionFileError> {
    if path.extension().and_then(|value| value.to_str()) != Some("json") {
        return Err(SessionFileError::Extension);
    }
    let session = InspectionSession::from_json(session_json)?;
    let encoded = session.to_json()?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(".macsniff-{}-{nonce}.tmp", std::process::id()));
    std::fs::write(&temporary, encoded)?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        std::fs::remove_file(&temporary).ok();
        return Err(SessionFileError::Io(error));
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<InspectionSession, SessionFileError> {
    if path.metadata()?.len() > MAX_SESSION_BYTES {
        return Err(SessionFileError::TooLarge);
    }
    let encoded = std::fs::read_to_string(path)?;
    Ok(InspectionSession::from_json(&encoded)?)
}

pub fn temporary_session_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("macsniff-{name}-{}.json", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_round_trip() {
        let path = temporary_session_path("round-trip");
        let session = InspectionSession::new();
        save(&path, &session.to_json().unwrap()).unwrap();
        assert_eq!(load(&path).unwrap(), session);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn invalid_json_is_not_saved() {
        let path = temporary_session_path("invalid");
        let result = save(&path, "not json");
        assert!(matches!(result, Err(SessionFileError::Invalid(_))));
        assert!(!path.exists());
    }

    #[test]
    fn only_json_extension_is_accepted_for_save() {
        let path = std::env::temp_dir().join("macsniff-session.txt");
        let result = save(&path, &InspectionSession::new().to_json().unwrap());
        assert!(matches!(result, Err(SessionFileError::Extension)));
    }
}
