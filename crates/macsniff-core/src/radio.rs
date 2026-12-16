//! Wi-Fi / Bluetooth snapshot from `system_profiler` for the Ports guided checks.
//!
//! This is presence + link quality + nearby/paired inventory — not a throughput
//! speed test and not proof that every radio path works under load.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioSnapshot {
    pub wifi: WifiSnapshot,
    pub bluetooth: BluetoothSnapshot,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiSnapshot {
    pub adapter_present: bool,
    pub status: Option<String>,
    pub current: Option<WifiNetwork>,
    pub nearby: Vec<WifiNetwork>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal_dbm: Option<i32>,
    pub noise_dbm: Option<i32>,
    /// PHY transmit rate in Mbps when known (link rate, not iperf throughput).
    pub tx_rate_mbps: Option<u32>,
    pub channel: Option<String>,
    pub phy_mode: Option<String>,
    pub security: Option<String>,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothSnapshot {
    pub adapter_present: bool,
    pub powered: Option<bool>,
    pub chipset: Option<String>,
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDevice {
    pub name: String,
    pub address: Option<String>,
    pub connected: bool,
    pub rssi_dbm: Option<i32>,
    pub kind: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum RadioError {
    #[error("radio snapshot failed: {0}")]
    Command(#[from] crate::command::CommandError),
}

#[cfg(target_os = "macos")]
pub fn collect() -> Result<RadioSnapshot, RadioError> {
    let json = crate::command::run(
        "/usr/sbin/system_profiler",
        &["-json", "SPAirPortDataType", "SPBluetoothDataType"],
        Duration::from_secs(25),
    )?;
    Ok(parse_radio_snapshot(&json))
}

#[cfg(not(target_os = "macos"))]
pub fn collect() -> Result<RadioSnapshot, RadioError> {
    Ok(empty_snapshot(vec![
        "Wi-Fi / Bluetooth snapshot needs macOS system_profiler.".to_owned(),
    ]))
}

pub fn parse_radio_snapshot(profiler_json: &str) -> RadioSnapshot {
    let Ok(root) = serde_json::from_str::<Value>(profiler_json) else {
        return empty_snapshot(vec![
            "Invalid system_profiler JSON for radio snapshot.".to_owned(),
        ]);
    };

    let wifi = parse_wifi(&root);
    let bluetooth = parse_bluetooth(&root);
    let mut limitations = vec![
        "Nearby Wi-Fi rows from system_profiler often omit RSSI; signal is shown for the current link when available.".to_owned(),
        "Transmit rate is the PHY link rate, not an internet throughput test.".to_owned(),
        "Bluetooth list is paired / recently seen devices from System Information — not a full LE advertisement scan.".to_owned(),
    ];
    if !wifi.adapter_present {
        limitations.push("No Wi-Fi interface reported.".to_owned());
    }
    if !bluetooth.adapter_present {
        limitations.push("No Bluetooth controller reported.".to_owned());
    }

    RadioSnapshot {
        wifi,
        bluetooth,
        sources: vec!["system_profiler -json SPAirPortDataType SPBluetoothDataType".to_owned()],
        limitations,
    }
}

fn empty_snapshot(limitations: Vec<String>) -> RadioSnapshot {
    RadioSnapshot {
        wifi: WifiSnapshot {
            adapter_present: false,
            status: None,
            current: None,
            nearby: Vec::new(),
        },
        bluetooth: BluetoothSnapshot {
            adapter_present: false,
            powered: None,
            chipset: None,
            devices: Vec::new(),
        },
        sources: Vec::new(),
        limitations,
    }
}

fn parse_wifi(root: &Value) -> WifiSnapshot {
    let Some(iface) = root
        .get("SPAirPortDataType")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|item| {
            item.get("spairport_airport_interfaces")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .find(|iface| {
            iface
                .get("spairport_current_network_information")
                .and_then(|current| current.get("_name"))
                .and_then(Value::as_str)
                .is_some()
        })
        .or_else(|| {
            root.get("SPAirPortDataType")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
                .and_then(|item| item.get("spairport_airport_interfaces"))
                .and_then(Value::as_array)
                .and_then(|ifaces| ifaces.first())
        })
    else {
        return WifiSnapshot {
            adapter_present: false,
            status: None,
            current: None,
            nearby: Vec::new(),
        };
    };

    let status = iface
        .get("spairport_status_information")
        .and_then(Value::as_str)
        .map(clean_status);

    let current = iface
        .get("spairport_current_network_information")
        .and_then(parse_wifi_network)
        .map(|mut network| {
            network.connected = true;
            network
        });

    let mut nearby = iface
        .get("spairport_airport_other_local_wireless_networks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_wifi_network)
        .collect::<Vec<_>>();
    nearby.sort_by(|a, b| {
        b.signal_dbm
            .unwrap_or(i32::MIN)
            .cmp(&a.signal_dbm.unwrap_or(i32::MIN))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    nearby.truncate(20);

    WifiSnapshot {
        adapter_present: true,
        status,
        current,
        nearby,
    }
}

fn parse_wifi_network(value: &Value) -> Option<WifiNetwork> {
    let ssid = value.get("_name").and_then(Value::as_str)?.trim();
    if ssid.is_empty() {
        return None;
    }
    let (signal_dbm, noise_dbm) =
        parse_signal_noise(value.get("spairport_signal_noise").and_then(Value::as_str));
    Some(WifiNetwork {
        ssid: ssid.to_owned(),
        signal_dbm,
        noise_dbm,
        tx_rate_mbps: value
            .get("spairport_network_rate")
            .and_then(json_u32)
            .or_else(|| {
                value
                    .get("spairport_network_rate")
                    .and_then(Value::as_str)
                    .and_then(|raw| raw.split_whitespace().next()?.parse().ok())
            }),
        channel: value
            .get("spairport_network_channel")
            .and_then(Value::as_str)
            .map(str::to_owned),
        phy_mode: value
            .get("spairport_network_phymode")
            .and_then(Value::as_str)
            .map(str::to_owned),
        security: value
            .get("spairport_security_mode")
            .and_then(Value::as_str)
            .map(clean_security),
        connected: false,
    })
}

fn parse_bluetooth(root: &Value) -> BluetoothSnapshot {
    let Some(bt) = root
        .get("SPBluetoothDataType")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
    else {
        return BluetoothSnapshot {
            adapter_present: false,
            powered: None,
            chipset: None,
            devices: Vec::new(),
        };
    };

    let controller = bt.get("controller_properties");
    let adapter_present = controller.is_some();
    let powered = controller
        .and_then(|item| item.get("controller_state"))
        .and_then(Value::as_str)
        .map(|state| state.eq_ignore_ascii_case("attrib_on") || state.eq_ignore_ascii_case("on"));
    let chipset = controller
        .and_then(|item| item.get("controller_chipset"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let mut devices = Vec::new();
    devices.extend(parse_bt_device_group(bt.get("device_connected"), true));
    devices.extend(parse_bt_device_group(bt.get("devices_connected"), true));
    devices.extend(parse_bt_device_group(bt.get("device_not_connected"), false));
    devices.extend(parse_bt_device_group(
        bt.get("devices_not_connected"),
        false,
    ));
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| {
                b.rssi_dbm
                    .unwrap_or(i32::MIN)
                    .cmp(&a.rssi_dbm.unwrap_or(i32::MIN))
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    BluetoothSnapshot {
        adapter_present,
        powered,
        chipset,
        devices,
    }
}

fn parse_bt_device_group(value: Option<&Value>, connected: bool) -> Vec<BluetoothDevice> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in list {
        if let Some(map) = entry.as_object() {
            for (name, detail) in map {
                out.push(BluetoothDevice {
                    name: name.replace('\u{00a0}', " "),
                    address: detail
                        .get("device_address")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    connected,
                    rssi_dbm: detail.get("device_rssi").and_then(json_i32),
                    kind: detail
                        .get("device_minorType")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                });
            }
        }
    }
    out
}

fn parse_signal_noise(raw: Option<&str>) -> (Option<i32>, Option<i32>) {
    let Some(raw) = raw else {
        return (None, None);
    };
    // "-64 dBm / -94 dBm"
    let mut nums = raw.split('/').filter_map(|part| {
        part.split_whitespace()
            .find_map(|token| token.trim_end_matches(',').parse::<i32>().ok())
    });
    (nums.next(), nums.next())
}

fn json_u32(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .map(|n| n as u32)
        .or_else(|| value.as_i64().and_then(|n| u32::try_from(n).ok()))
        .or_else(|| value.as_f64().map(|n| n.round() as u32))
}

fn json_i32(value: &Value) -> Option<i32> {
    value
        .as_i64()
        .map(|n| n as i32)
        .or_else(|| value.as_u64().and_then(|n| i32::try_from(n).ok()))
        .or_else(|| value.as_f64().map(|n| n.round() as i32))
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn clean_security(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("spairport_security_mode_")
        .replace('_', " ")
}

fn clean_status(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("spairport_status_")
        .replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixture_current_wifi_and_bt_rssi() {
        let json = include_str!("../tests/fixtures/radio_snapshot.json");
        let snap = parse_radio_snapshot(json);
        assert!(snap.wifi.adapter_present);
        let current = snap.wifi.current.expect("current wifi");
        assert!(!current.ssid.is_empty());
        assert!(current.signal_dbm.is_some());
        assert!(current.tx_rate_mbps.is_some());
        assert!(!snap.wifi.nearby.is_empty());
        assert!(snap.bluetooth.adapter_present);
        assert_eq!(snap.bluetooth.powered, Some(true));
        assert!(
            snap.bluetooth
                .devices
                .iter()
                .any(|device| device.rssi_dbm.is_some())
        );
    }
}
