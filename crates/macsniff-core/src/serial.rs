use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SerialStatus {
    Match,
    Mismatch,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialReport {
    pub system: Option<String>,
    pub case: Option<String>,
    pub box_sticker: Option<String>,
    pub promised: Option<String>,
    pub status: SerialStatus,
    pub coverage_url: Option<String>,
}

pub fn normalize(value: &str) -> Option<String> {
    let normalized = value.trim().to_ascii_uppercase();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

pub fn coverage_url(serial: &str) -> Result<String, SerialError> {
    let normalized = normalize(serial).ok_or(SerialError::Empty)?;
    if !(8..=14).contains(&normalized.len())
        || !normalized.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(SerialError::Invalid);
    }
    Ok(format!("https://checkcoverage.apple.com/?sn={normalized}"))
}

pub fn compare(
    system: Option<&str>,
    case_serial: Option<&str>,
    box_serial: Option<&str>,
    promised: Option<&str>,
) -> SerialReport {
    let system = system.and_then(normalize);
    let case_serial = case_serial.and_then(normalize);
    let box_serial = box_serial.and_then(normalize);
    let promised = promised.and_then(normalize);
    let provided: Vec<&String> = [&case_serial, &box_serial, &promised]
        .into_iter()
        .filter_map(Option::as_ref)
        .collect();

    let status = match &system {
        None => SerialStatus::Unknown,
        Some(system) if provided.is_empty() => SerialStatus::Unknown,
        Some(system) if provided.iter().any(|serial| *serial != system) => SerialStatus::Mismatch,
        Some(_) => SerialStatus::Match,
    };
    let coverage_url = system
        .as_deref()
        .and_then(|serial| coverage_url(serial).ok());

    SerialReport {
        system,
        case: case_serial,
        box_sticker: box_serial,
        promised,
        status,
        coverage_url,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SerialError {
    #[error("serial number is empty")]
    Empty,
    #[error("serial number must contain 8–14 ASCII letters or digits")]
    Invalid,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_matches_all_filled_serials() {
        let report = compare(
            Some("testserial01"),
            Some(" TESTSERIAL01 "),
            Some("testserial01"),
            None,
        );
        assert_eq!(report.status, SerialStatus::Match);
        assert_eq!(report.system.as_deref(), Some("TESTSERIAL01"));
    }

    #[test]
    fn one_mismatch_fails_the_comparison() {
        let report = compare(Some("SERIAL123"), Some("SERIAL123"), Some("OTHER123"), None);
        assert_eq!(report.status, SerialStatus::Mismatch);
    }

    #[test]
    fn no_manual_serial_is_unknown_not_match() {
        assert_eq!(
            compare(Some("SERIAL123"), None, None, None).status,
            SerialStatus::Unknown
        );
        assert_eq!(
            compare(None, Some("SERIAL123"), None, None).status,
            SerialStatus::Unknown
        );
    }

    #[test]
    fn coverage_url_uses_normalized_serial() {
        assert_eq!(
            coverage_url(" testserial01 ").unwrap(),
            "https://checkcoverage.apple.com/?sn=TESTSERIAL01"
        );
        assert!(coverage_url("bad serial!").is_err());
    }
}
