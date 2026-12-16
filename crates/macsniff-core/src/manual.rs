use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// User-confirmed manual check status. Controllers never auto-pass a port or panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ManualStatus {
    #[default]
    NotTested,
    InProgress,
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyboardLayout {
    Ansi,
    Iso,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PortKind {
    ThunderboltUsbC,
    Hdmi,
    SdCard,
    MagSafe,
    Headphone,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayReport {
    pub fills_viewed: Vec<String>,
    pub dead_pixels: ManualStatus,
    pub blotches: ManualStatus,
    pub backlight: ManualStatus,
    pub notes: Option<String>,
}

impl DisplayReport {
    pub fn overall(&self) -> ManualStatus {
        aggregate_status(&[self.dead_pixels, self.blotches, self.backlight])
    }
}

impl Default for DisplayReport {
    fn default() -> Self {
        Self {
            fills_viewed: Vec::new(),
            dead_pixels: ManualStatus::NotTested,
            blotches: ManualStatus::NotTested,
            backlight: ManualStatus::NotTested,
            notes: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardReport {
    pub layout: KeyboardLayout,
    pub expected_codes: Vec<String>,
    pub pressed_codes: Vec<String>,
    pub reserved_notes: Vec<String>,
    pub notes: Option<String>,
}

impl KeyboardReport {
    pub fn pressed_count(&self) -> usize {
        self.pressed_codes.len()
    }

    pub fn expected_count(&self) -> usize {
        self.expected_codes.len()
    }

    pub fn overall(&self) -> ManualStatus {
        if self.pressed_codes.is_empty() {
            ManualStatus::NotTested
        } else if self.pressed_count() >= self.expected_count() {
            ManualStatus::Pass
        } else if self.pressed_count() * 2 >= self.expected_count() {
            ManualStatus::Warn
        } else {
            ManualStatus::InProgress
        }
    }
}

impl Default for KeyboardReport {
    fn default() -> Self {
        let layout = KeyboardLayout::Ansi;
        Self {
            layout,
            expected_codes: expected_codes_for(layout),
            pressed_codes: Vec::new(),
            reserved_notes: default_reserved_notes(),
            notes: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackpadReport {
    pub click: ManualStatus,
    pub right_click: ManualStatus,
    pub scroll: ManualStatus,
    pub pinch: ManualStatus,
    pub rotate: ManualStatus,
    pub force_click: ManualStatus,
    pub observed_events: Vec<String>,
    pub notes: Option<String>,
}

impl TrackpadReport {
    pub fn overall(&self) -> ManualStatus {
        // Pinch/rotate/force are optional — WebView often cannot distinguish them.
        aggregate_status(&[self.click, self.right_click, self.scroll])
    }
}

impl Default for TrackpadReport {
    fn default() -> Self {
        Self {
            click: ManualStatus::NotTested,
            right_click: ManualStatus::NotTested,
            scroll: ManualStatus::NotTested,
            pinch: ManualStatus::NotTested,
            rotate: ManualStatus::NotTested,
            force_click: ManualStatus::NotTested,
            observed_events: Vec::new(),
            notes: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortCheck {
    pub id: String,
    pub label: String,
    pub kind: PortKind,
    pub controller_present: Option<bool>,
    pub detection_hint: Option<String>,
    pub status: ManualStatus,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCheck {
    pub id: String,
    pub label: String,
    pub status: ManualStatus,
    pub detail: Option<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualTestReport {
    pub display: DisplayReport,
    pub keyboard: KeyboardReport,
    pub trackpad: TrackpadReport,
    pub ports: Vec<PortCheck>,
    pub devices: Vec<DeviceCheck>,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

impl ManualTestReport {
    pub fn new_with_ports(ports: Vec<PortCheck>) -> Self {
        Self {
            display: DisplayReport::default(),
            keyboard: KeyboardReport::default(),
            trackpad: TrackpadReport::default(),
            ports,
            devices: default_devices(),
            sources: Vec::new(),
            limitations: vec![
                "Display defects are user observations; Macsniff never auto-passes a panel.".to_owned(),
                "Controllers do not prove a physical port works — plug in a known-good device.".to_owned(),
                "Camera/microphone permission denial is recorded as not tested, not a hardware fail.".to_owned(),
                "Touch ID, power, Globe/Fn and some media keys may not reach the WebView.".to_owned(),
            ],
        }
    }

    pub fn overall_display(&self) -> ManualStatus {
        self.display.overall()
    }

    pub fn overall_keyboard(&self) -> ManualStatus {
        aggregate_status(&[self.keyboard.overall(), self.trackpad.overall()])
    }

    pub fn overall_ports(&self) -> ManualStatus {
        let mut statuses: Vec<ManualStatus> = self.ports.iter().map(|port| port.status).collect();
        statuses.extend(self.devices.iter().map(|device| device.status));
        aggregate_status(&statuses)
    }
}

impl Default for ManualTestReport {
    fn default() -> Self {
        Self::new_with_ports(fallback_ports(None))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ManualError {
    #[error("port discovery failed: {0}")]
    Command(#[from] crate::command::CommandError),
    #[error("invalid system profiler JSON: {0}")]
    Json(#[from] serde_json::Error),
}

#[cfg(target_os = "macos")]
pub fn discover_ports(model_identifier: Option<&str>) -> Result<Vec<PortCheck>, ManualError> {
    let profiler = crate::command::run(
        "/usr/sbin/system_profiler",
        &[
            "-json",
            "SPThunderboltDataType",
            "SPDisplaysDataType",
            "SPMemoryCardDataType",
            "SPAirPortDataType",
            "SPBluetoothDataType",
            "SPPowerDataType",
        ],
        Duration::from_secs(20),
    )?;
    Ok(parse_port_inventory(&profiler, model_identifier))
}

#[cfg(not(target_os = "macos"))]
pub fn discover_ports(model_identifier: Option<&str>) -> Result<Vec<PortCheck>, ManualError> {
    Ok(fallback_ports(model_identifier))
}

pub fn parse_port_inventory(profiler_json: &str, model_identifier: Option<&str>) -> Vec<PortCheck> {
    let root: Value = match serde_json::from_str(profiler_json) {
        Ok(value) => value,
        Err(_) => return fallback_ports(model_identifier),
    };

    let thunderbolt_ports = thunderbolt_ports_from(&root);
    let mut ports = if thunderbolt_ports.is_empty() {
        expected_thunderbolt_ports(model_identifier)
    } else {
        thunderbolt_ports
    };

    if model_has_hdmi(model_identifier) || external_hdmi_hint(&root).is_some() {
        ports.push(PortCheck {
            id: "hdmi".to_owned(),
            label: "HDMI".to_owned(),
            kind: PortKind::Hdmi,
            controller_present: Some(true),
            detection_hint: external_hdmi_hint(&root),
            status: ManualStatus::NotTested,
            notes: None,
        });
    }

    if model_has_sd(model_identifier) {
        let card_hint = memory_card_hint(&root);
        ports.push(PortCheck {
            id: "sd-card".to_owned(),
            label: "SD card".to_owned(),
            kind: PortKind::SdCard,
            controller_present: Some(true),
            detection_hint: card_hint,
            status: ManualStatus::NotTested,
            notes: None,
        });
    }

    if model_has_magsafe(model_identifier) {
        ports.push(PortCheck {
            id: "magsafe".to_owned(),
            label: "MagSafe".to_owned(),
            kind: PortKind::MagSafe,
            controller_present: Some(true),
            detection_hint: charger_hint(&root),
            status: ManualStatus::NotTested,
            notes: None,
        });
    }

    if ports.is_empty() {
        return fallback_ports(model_identifier);
    }
    ports
}

pub fn adapter_summary(profiler_json: &str) -> (bool, bool) {
    let Ok(root) = serde_json::from_str::<Value>(profiler_json) else {
        return (false, false);
    };
    let wifi = root
        .get("SPAirPortDataType")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("spairport_airport_interfaces"))
        .and_then(Value::as_array)
        .is_some_and(|interfaces| !interfaces.is_empty());
    let bluetooth = root
        .get("SPBluetoothDataType")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("controller_properties"))
        .is_some();
    (wifi, bluetooth)
}

pub fn expected_codes_for(layout: KeyboardLayout) -> Vec<String> {
    let mut codes = vec![
        "Escape",
        "F1",
        "F2",
        "F3",
        "F4",
        "F5",
        "F6",
        "F7",
        "F8",
        "F9",
        "F10",
        "F11",
        "F12",
        "Backquote",
        "Digit1",
        "Digit2",
        "Digit3",
        "Digit4",
        "Digit5",
        "Digit6",
        "Digit7",
        "Digit8",
        "Digit9",
        "Digit0",
        "Minus",
        "Equal",
        "Backspace",
        "Tab",
        "KeyQ",
        "KeyW",
        "KeyE",
        "KeyR",
        "KeyT",
        "KeyY",
        "KeyU",
        "KeyI",
        "KeyO",
        "KeyP",
        "BracketLeft",
        "BracketRight",
        "Enter",
        "CapsLock",
        "KeyA",
        "KeyS",
        "KeyD",
        "KeyF",
        "KeyG",
        "KeyH",
        "KeyJ",
        "KeyK",
        "KeyL",
        "Semicolon",
        "Quote",
        "Backslash",
        "ShiftLeft",
        "KeyZ",
        "KeyX",
        "KeyC",
        "KeyV",
        "KeyB",
        "KeyN",
        "KeyM",
        "Comma",
        "Period",
        "Slash",
        "ShiftRight",
        "ControlLeft",
        "AltLeft",
        "MetaLeft",
        "Space",
        "MetaRight",
        "AltRight",
        "ArrowLeft",
        "ArrowUp",
        "ArrowDown",
        "ArrowRight",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();

    if matches!(layout, KeyboardLayout::Iso) {
        codes.push("IntlBackslash".to_owned());
    }
    codes
}

pub fn key_label(code: &str) -> &'static str {
    match code {
        "Escape" => "esc",
        "F1" => "F1",
        "F2" => "F2",
        "F3" => "F3",
        "F4" => "F4",
        "F5" => "F5",
        "F6" => "F6",
        "F7" => "F7",
        "F8" => "F8",
        "F9" => "F9",
        "F10" => "F10",
        "F11" => "F11",
        "F12" => "F12",
        "Backquote" => "`",
        "Digit1" => "1",
        "Digit2" => "2",
        "Digit3" => "3",
        "Digit4" => "4",
        "Digit5" => "5",
        "Digit6" => "6",
        "Digit7" => "7",
        "Digit8" => "8",
        "Digit9" => "9",
        "Digit0" => "0",
        "Minus" => "-",
        "Equal" => "=",
        "Backspace" => "delete",
        "Tab" => "tab",
        "KeyQ" => "Q",
        "KeyW" => "W",
        "KeyE" => "E",
        "KeyR" => "R",
        "KeyT" => "T",
        "KeyY" => "Y",
        "KeyU" => "U",
        "KeyI" => "I",
        "KeyO" => "O",
        "KeyP" => "P",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Enter" => "↵",
        "CapsLock" => "caps",
        "KeyA" => "A",
        "KeyS" => "S",
        "KeyD" => "D",
        "KeyF" => "F",
        "KeyG" => "G",
        "KeyH" => "H",
        "KeyJ" => "J",
        "KeyK" => "K",
        "KeyL" => "L",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backslash" => "\\",
        "ShiftLeft" | "ShiftRight" => "shift",
        "IntlBackslash" => "§",
        "KeyZ" => "Z",
        "KeyX" => "X",
        "KeyC" => "C",
        "KeyV" => "V",
        "KeyB" => "B",
        "KeyN" => "N",
        "KeyM" => "M",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "ControlLeft" | "ControlRight" => "ctrl",
        "AltLeft" | "AltRight" => "opt",
        "MetaLeft" | "MetaRight" => "cmd",
        "Space" => "space",
        "ArrowLeft" => "←",
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowRight" => "→",
        "Fn" => "fn",
        _ => "?",
    }
}

pub fn keyboard_rows(layout: KeyboardLayout) -> Vec<Vec<&'static str>> {
    let mut rows = vec![
        vec![
            "Escape", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
        ],
        vec![
            "Backquote",
            "Digit1",
            "Digit2",
            "Digit3",
            "Digit4",
            "Digit5",
            "Digit6",
            "Digit7",
            "Digit8",
            "Digit9",
            "Digit0",
            "Minus",
            "Equal",
            "Backspace",
        ],
        vec![
            "Tab",
            "KeyQ",
            "KeyW",
            "KeyE",
            "KeyR",
            "KeyT",
            "KeyY",
            "KeyU",
            "KeyI",
            "KeyO",
            "KeyP",
            "BracketLeft",
            "BracketRight",
            "Enter",
        ],
        vec![
            "CapsLock",
            "KeyA",
            "KeyS",
            "KeyD",
            "KeyF",
            "KeyG",
            "KeyH",
            "KeyJ",
            "KeyK",
            "KeyL",
            "Semicolon",
            "Quote",
            "Backslash",
        ],
        vec![
            "ShiftLeft",
            "KeyZ",
            "KeyX",
            "KeyC",
            "KeyV",
            "KeyB",
            "KeyN",
            "KeyM",
            "Comma",
            "Period",
            "Slash",
            "ShiftRight",
        ],
        vec![
            "ControlLeft",
            "AltLeft",
            "MetaLeft",
            "Space",
            "MetaRight",
            "AltRight",
            "ArrowLeft",
            "ArrowUp",
            "ArrowDown",
            "ArrowRight",
        ],
    ];
    if matches!(layout, KeyboardLayout::Iso) {
        rows[4].insert(1, "IntlBackslash");
    }
    rows
}

fn default_reserved_notes() -> Vec<String> {
    vec![
        "Touch ID / power button — mark separately; WebView cannot receive it.".to_owned(),
        "Globe / Fn and media keys may be swallowed by macOS.".to_owned(),
        "System shortcuts (Mission Control, screenshots) can steal key events.".to_owned(),
    ]
}

fn default_devices() -> Vec<DeviceCheck> {
    vec![
        DeviceCheck {
            id: "camera".to_owned(),
            label: "Camera".to_owned(),
            status: ManualStatus::NotTested,
            detail: None,
            limitations: vec![
                "Requires camera permission. Denial is not tested, not a fail.".to_owned(),
            ],
        },
        DeviceCheck {
            id: "microphone".to_owned(),
            label: "Microphone".to_owned(),
            status: ManualStatus::NotTested,
            detail: None,
            limitations: vec![
                "Requires microphone permission. Denial is not tested, not a fail.".to_owned(),
            ],
        },
        DeviceCheck {
            id: "speakers".to_owned(),
            label: "Left / right speakers".to_owned(),
            status: ManualStatus::NotTested,
            detail: None,
            limitations: vec!["Confirm left and right channels by ear.".to_owned()],
        },
        DeviceCheck {
            id: "wifi".to_owned(),
            label: "Wi-Fi".to_owned(),
            status: ManualStatus::NotTested,
            detail: None,
            limitations: vec![
                "Adapter presence is not proof of a working radio. Join a known network offline-check is enough.".to_owned(),
            ],
        },
        DeviceCheck {
            id: "bluetooth".to_owned(),
            label: "Bluetooth".to_owned(),
            status: ManualStatus::NotTested,
            detail: None,
            limitations: vec!["Pair or connect a known-good device to confirm the radio.".to_owned()],
        },
    ]
}

pub fn aggregate_status(statuses: &[ManualStatus]) -> ManualStatus {
    if statuses.is_empty()
        || statuses
            .iter()
            .all(|status| *status == ManualStatus::NotTested)
    {
        return ManualStatus::NotTested;
    }
    if statuses.contains(&ManualStatus::Fail) {
        return ManualStatus::Fail;
    }
    if statuses.contains(&ManualStatus::Warn) {
        return ManualStatus::Warn;
    }
    if statuses
        .iter()
        .any(|status| matches!(status, ManualStatus::NotTested | ManualStatus::InProgress))
    {
        return ManualStatus::InProgress;
    }
    ManualStatus::Pass
}

fn thunderbolt_ports_from(root: &Value) -> Vec<PortCheck> {
    let Some(buses) = root.get("SPThunderboltDataType").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut ports = Vec::new();
    for bus in buses {
        let receptacle = bus.get("receptacle_1_tag");
        let receptacle_id = receptacle
            .and_then(|value| value.get("receptacle_id_key"))
            .and_then(Value::as_str)
            .unwrap_or("?");
        let status = receptacle
            .and_then(|value| value.get("receptacle_status_key"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let connected = !status.contains("no_device");
        let hint = if connected {
            Some(format!("device reported on receptacle {receptacle_id}"))
        } else {
            Some(format!(
                "controller present · receptacle {receptacle_id} empty"
            ))
        };
        let index = receptacle_id
            .parse::<u32>()
            .unwrap_or((ports.len() + 1) as u32);
        ports.push(PortCheck {
            id: format!("tb-usb-{index}"),
            label: format!("USB-C / TB {index}"),
            kind: PortKind::ThunderboltUsbC,
            controller_present: Some(true),
            detection_hint: hint,
            status: ManualStatus::NotTested,
            notes: None,
        });
    }
    ports.sort_by(|left, right| left.label.cmp(&right.label));
    ports
}

fn expected_thunderbolt_ports(model_identifier: Option<&str>) -> Vec<PortCheck> {
    let count = thunderbolt_count(model_identifier).unwrap_or(3);
    (1..=count)
        .map(|index| PortCheck {
            id: format!("tb-usb-{index}"),
            label: format!("USB-C / TB {index}"),
            kind: PortKind::ThunderboltUsbC,
            controller_present: None,
            detection_hint: Some(
                "expected from model catalog; run discovery for live status".to_owned(),
            ),
            status: ManualStatus::NotTested,
            notes: None,
        })
        .collect()
}

fn fallback_ports(model_identifier: Option<&str>) -> Vec<PortCheck> {
    let mut ports = expected_thunderbolt_ports(model_identifier);
    if model_has_hdmi(model_identifier) {
        ports.push(PortCheck {
            id: "hdmi".to_owned(),
            label: "HDMI".to_owned(),
            kind: PortKind::Hdmi,
            controller_present: None,
            detection_hint: None,
            status: ManualStatus::NotTested,
            notes: None,
        });
    }
    if model_has_sd(model_identifier) {
        ports.push(PortCheck {
            id: "sd-card".to_owned(),
            label: "SD card".to_owned(),
            kind: PortKind::SdCard,
            controller_present: None,
            detection_hint: None,
            status: ManualStatus::NotTested,
            notes: None,
        });
    }
    if model_has_magsafe(model_identifier) {
        ports.push(PortCheck {
            id: "magsafe".to_owned(),
            label: "MagSafe".to_owned(),
            kind: PortKind::MagSafe,
            controller_present: None,
            detection_hint: None,
            status: ManualStatus::NotTested,
            notes: None,
        });
    }
    if ports.is_empty() {
        // Unknown machine: keep a usable baseline checklist.
        ports = vec![
            PortCheck {
                id: "tb-usb-1".to_owned(),
                label: "USB-C / TB 1".to_owned(),
                kind: PortKind::ThunderboltUsbC,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
            PortCheck {
                id: "tb-usb-2".to_owned(),
                label: "USB-C / TB 2".to_owned(),
                kind: PortKind::ThunderboltUsbC,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
            PortCheck {
                id: "tb-usb-3".to_owned(),
                label: "USB-C / TB 3".to_owned(),
                kind: PortKind::ThunderboltUsbC,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
            PortCheck {
                id: "hdmi".to_owned(),
                label: "HDMI".to_owned(),
                kind: PortKind::Hdmi,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
            PortCheck {
                id: "sd-card".to_owned(),
                label: "SD card".to_owned(),
                kind: PortKind::SdCard,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
            PortCheck {
                id: "magsafe".to_owned(),
                label: "MagSafe".to_owned(),
                kind: PortKind::MagSafe,
                controller_present: None,
                detection_hint: None,
                status: ManualStatus::NotTested,
                notes: None,
            },
        ];
    }
    ports
}

fn thunderbolt_count(model_identifier: Option<&str>) -> Option<u8> {
    let model = model_identifier?;
    if model.starts_with("MacBookAir")
        || model == "Mac14,2"
        || model == "Mac15,12"
        || model == "Mac15,13"
        || model == "Mac16,12"
        || model == "Mac16,13"
    {
        return Some(2);
    }
    if model.starts_with("MacBookPro")
        || model.starts_with("Mac14,")
        || model.starts_with("Mac15,")
        || model.starts_with("Mac16,")
    {
        // 14"/16" Pro family: three Thunderbolt ports is the common layout.
        return Some(3);
    }
    None
}

fn model_has_hdmi(model_identifier: Option<&str>) -> bool {
    let Some(model) = model_identifier else {
        return true;
    };
    !(model.starts_with("MacBookAir") || model == "Mac14,2" || model.contains("Air"))
}

fn model_has_sd(model_identifier: Option<&str>) -> bool {
    model_has_hdmi(model_identifier)
}

fn model_has_magsafe(model_identifier: Option<&str>) -> bool {
    let Some(model) = model_identifier else {
        return true;
    };
    // MagSafe 3 returned with M1 Pro/Max and later portables; older M1 13" used USB-C only.
    !matches!(
        model,
        "MacBookAir10,1" | "MacBookPro17,1" | "MacBookPro18,3" | "MacBookPro18,4"
    )
}

fn external_hdmi_hint(root: &Value) -> Option<String> {
    let displays = root.get("SPDisplaysDataType")?.as_array()?;
    for gpu in displays {
        let Some(items) = gpu.get("spdisplays_ndrvs").and_then(Value::as_array) else {
            continue;
        };
        for display in items {
            let connection = display
                .get("spdisplays_connection_type")
                .or_else(|| display.get("spdisplays_display_type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let name = display
                .get("_name")
                .and_then(Value::as_str)
                .unwrap_or("display");
            if connection.to_ascii_lowercase().contains("hdmi")
                || (!connection.to_ascii_lowercase().contains("internal")
                    && display
                        .get("spdisplays_connection_type")
                        .and_then(Value::as_str)
                        .is_some())
            {
                return Some(format!("external display seen: {name}"));
            }
        }
    }
    None
}

fn memory_card_hint(root: &Value) -> Option<String> {
    let cards = root.get("SPMemoryCardDataType")?.as_array()?;
    if cards.is_empty() {
        return Some("card reader present · no card detected".to_owned());
    }
    let name = cards
        .first()
        .and_then(|card| card.get("_name"))
        .and_then(Value::as_str)
        .unwrap_or("card");
    Some(format!("card detected: {name}"))
}

fn charger_hint(root: &Value) -> Option<String> {
    let power = root.get("SPPowerDataType")?.as_array()?;
    for item in power {
        if item.get("_name").and_then(Value::as_str) != Some("AC Charger Information") {
            continue;
        }
        let connected = item
            .get("sppower_battery_charger_connected")
            .or_else(|| item.get("AC Charger Connected"))
            .and_then(|value| {
                value
                    .as_bool()
                    .or_else(|| value.as_str().map(|text| text == "Yes"))
            });
        let name = item
            .get("sppower_battery_charger_name")
            .or_else(|| item.get("Name"))
            .and_then(Value::as_str);
        return match (connected, name) {
            (Some(true), Some(name)) => Some(format!("charger connected: {name}")),
            (Some(true), None) => Some("charger connected".to_owned()),
            _ => Some("MagSafe / charging needs a physical check".to_owned()),
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const THUNDERBOLT_FIXTURE: &str = r#"{
      "SPThunderboltDataType": [
        {
          "_name": "thunderboltusb4_bus_0",
          "receptacle_1_tag": {
            "receptacle_id_key": "1",
            "receptacle_status_key": "receptacle_no_devices_connected"
          }
        },
        {
          "_name": "thunderboltusb4_bus_1",
          "receptacle_1_tag": {
            "receptacle_id_key": "2",
            "receptacle_status_key": "receptacle_no_devices_connected"
          }
        },
        {
          "_name": "thunderboltusb4_bus_2",
          "receptacle_1_tag": {
            "receptacle_id_key": "3",
            "receptacle_status_key": "receptacle_device_connected"
          }
        }
      ],
      "SPDisplaysDataType": [],
      "SPMemoryCardDataType": [],
      "SPAirPortDataType": [{"spairport_airport_interfaces": [{"_name": "en0"}]}],
      "SPBluetoothDataType": [{"controller_properties": {"controller_state": "on"}}],
      "SPPowerDataType": []
    }"#;

    #[test]
    fn display_never_auto_passes() {
        let report = DisplayReport::default();
        assert_eq!(report.overall(), ManualStatus::NotTested);
        let mut filled = report;
        filled.fills_viewed = vec!["Red".to_owned()];
        assert_eq!(filled.overall(), ManualStatus::NotTested);
    }

    #[test]
    fn panel_ok_requires_all_observations() {
        let report = DisplayReport {
            fills_viewed: vec!["Red".to_owned(), "Green".to_owned()],
            dead_pixels: ManualStatus::Pass,
            blotches: ManualStatus::Pass,
            backlight: ManualStatus::Pass,
            notes: None,
        };
        assert_eq!(report.overall(), ManualStatus::Pass);
    }

    #[test]
    fn thunderbolt_inventory_keeps_user_confirmation() {
        let ports = parse_port_inventory(THUNDERBOLT_FIXTURE, Some("Mac14,6"));
        assert_eq!(
            ports
                .iter()
                .filter(|port| port.kind == PortKind::ThunderboltUsbC)
                .count(),
            3
        );
        assert!(ports.iter().any(|port| port.id == "hdmi"));
        assert!(ports.iter().any(|port| port.id == "sd-card"));
        assert!(ports.iter().any(|port| port.id == "magsafe"));
        assert!(
            ports
                .iter()
                .all(|port| port.status == ManualStatus::NotTested)
        );
        let connected = ports.iter().find(|port| port.id == "tb-usb-3").unwrap();
        assert!(
            connected
                .detection_hint
                .as_deref()
                .unwrap()
                .contains("device reported")
        );
    }

    #[test]
    fn air_model_has_two_thunderbolt_ports_without_hdmi() {
        let ports = fallback_ports(Some("Mac14,2"));
        assert_eq!(
            ports
                .iter()
                .filter(|port| port.kind == PortKind::ThunderboltUsbC)
                .count(),
            2
        );
        assert!(!ports.iter().any(|port| port.kind == PortKind::Hdmi));
        assert!(ports.iter().any(|port| port.kind == PortKind::MagSafe));
    }

    #[test]
    fn keyboard_iso_adds_intl_backslash() {
        let ansi = expected_codes_for(KeyboardLayout::Ansi);
        let iso = expected_codes_for(KeyboardLayout::Iso);
        assert!(!ansi.contains(&"IntlBackslash".to_owned()));
        assert!(iso.contains(&"IntlBackslash".to_owned()));
        assert_eq!(iso.len(), ansi.len() + 1);
    }

    #[test]
    fn keyboard_overall_stays_in_progress_until_majority() {
        let mut report = KeyboardReport::default();
        report.pressed_codes = report.expected_codes.iter().take(10).cloned().collect();
        assert_eq!(report.overall(), ManualStatus::InProgress);
        report.pressed_codes = report.expected_codes.clone();
        assert_eq!(report.overall(), ManualStatus::Pass);
    }

    #[test]
    fn adapter_summary_reads_wifi_and_bluetooth() {
        let (wifi, bluetooth) = adapter_summary(THUNDERBOLT_FIXTURE);
        assert!(wifi);
        assert!(bluetooth);
    }

    #[test]
    fn fail_dominates_port_overall() {
        let mut report = ManualTestReport::default();
        report.ports[0].status = ManualStatus::Pass;
        report.ports[1].status = ManualStatus::Fail;
        assert_eq!(report.overall_ports(), ManualStatus::Fail);
    }
}
