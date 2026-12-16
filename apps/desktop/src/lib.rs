use macsniff_core::{
    HardwareFacts, HardwareReport, InspectionSession, ManualTestReport, SellerPromise,
    SerialReport, SessionBundle, SessionMutation, SessionProjection, UiHints, advanced_telemetry,
    hardware, internals, locks, manual, memory, projection, radio, serial, session_file, storage,
    stress,
};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Manager, ipc::Channel};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    platform: &'static str,
}

#[derive(Default)]
struct JobRegistry {
    cancellations: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

struct AdvancedTelemetryRegistry {
    process: Arc<Mutex<Option<advanced_telemetry::PowermetricsProcess>>>,
}

impl Default for AdvancedTelemetryRegistry {
    fn default() -> Self {
        Self {
            process: Arc::new(Mutex::new(None)),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobEvent {
    run_id: String,
    phase: String,
    completed_bytes: usize,
    total_bytes: usize,
    sample: Option<stress::TelemetrySample>,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "Macsniff",
        version: env!("CARGO_PKG_VERSION"),
        platform: "macOS Apple Silicon",
    }
}

#[tauri::command]
fn new_inspection() -> InspectionSession {
    InspectionSession::new()
}

#[tauri::command]
async fn collect_hardware(promise: SellerPromise) -> Result<HardwareReport, String> {
    tauri::async_runtime::spawn_blocking(move || hardware::collect(&promise))
        .await
        .map_err(|error| format!("hardware worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn collect_locks(
    hardware_facts: HardwareFacts,
    find_my: locks::FindMyConfirmation,
) -> Result<locks::LockReport, String> {
    tauri::async_runtime::spawn_blocking(move || locks::collect(&hardware_facts, find_my))
        .await
        .map_err(|error| format!("locks worker failed: {error}"))
}

#[tauri::command]
async fn collect_internals(
    hardware_facts: HardwareFacts,
    promise: SellerPromise,
) -> Result<internals::InternalsReport, String> {
    tauri::async_runtime::spawn_blocking(move || internals::collect(&hardware_facts, &promise))
        .await
        .map_err(|error| format!("internals worker failed: {error}"))
}

#[tauri::command]
async fn install_smartmontools() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(storage::install_smartmontools)
        .await
        .map_err(|error| format!("smartmontools install worker failed: {error}"))?
        .map(|path| path.to_owned())
}

#[tauri::command]
async fn start_ssd_test(
    run_id: String,
    on_event: Channel<JobEvent>,
    registry: tauri::State<'_, JobRegistry>,
) -> Result<storage::SpeedReport, String> {
    let cancel = register_job(&registry, &run_id)?;
    let worker_cancel = Arc::clone(&cancel);
    let cleanup_run_id = run_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        storage::run_speed_test(
            &std::env::temp_dir(),
            storage::DEFAULT_BENCHMARK_BYTES,
            &worker_cancel,
            |progress| {
                on_event
                    .send(JobEvent {
                        run_id: run_id.clone(),
                        phase: match progress.phase {
                            storage::BenchmarkPhase::Write => "write".to_owned(),
                            storage::BenchmarkPhase::Read => "read".to_owned(),
                        },
                        completed_bytes: progress.completed_bytes,
                        total_bytes: progress.total_bytes,
                        sample: None,
                    })
                    .ok();
            },
        )
    })
    .await;
    registry
        .cancellations
        .lock()
        .unwrap()
        .remove(&cleanup_run_id);
    result
        .map_err(|error| format!("SSD worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn start_memory_test(
    run_id: String,
    on_event: Channel<JobEvent>,
    registry: tauri::State<'_, JobRegistry>,
) -> Result<memory::MemoryTestReport, String> {
    let cancel = register_job(&registry, &run_id)?;
    let worker_cancel = Arc::clone(&cancel);
    let cleanup_run_id = run_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        memory::run_test(memory::DEFAULT_TEST_BYTES, &worker_cancel, |progress| {
            on_event
                .send(JobEvent {
                    run_id: run_id.clone(),
                    phase: "memory".to_owned(),
                    completed_bytes: progress.completed_bytes,
                    total_bytes: progress.total_bytes,
                    sample: None,
                })
                .ok();
        })
    })
    .await;
    registry
        .cancellations
        .lock()
        .unwrap()
        .remove(&cleanup_run_id);
    result
        .map_err(|error| format!("memory worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn enable_advanced_telemetry(
    telemetry: tauri::State<'_, AdvancedTelemetryRegistry>,
) -> Result<(), String> {
    let slot = Arc::clone(&telemetry.process);
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if slot.lock().unwrap().is_some() {
            return Ok(());
        }
        let process = advanced_telemetry::PowermetricsProcess::start_session()
            .map_err(|error| error.to_string())?;
        let mut guard = slot.lock().unwrap();
        if guard.is_some() {
            drop(process);
            return Ok(());
        }
        *guard = Some(process);
        Ok(())
    })
    .await
    .map_err(|error| format!("advanced telemetry worker failed: {error}"))?
}

#[tauri::command]
fn disable_advanced_telemetry(telemetry: tauri::State<'_, AdvancedTelemetryRegistry>) {
    *telemetry.process.lock().unwrap() = None;
}

#[tauri::command]
async fn start_stress_test(
    run_id: String,
    duration_ms: u64,
    advanced: bool,
    on_event: Channel<JobEvent>,
    registry: tauri::State<'_, JobRegistry>,
    telemetry: tauri::State<'_, AdvancedTelemetryRegistry>,
) -> Result<stress::StressReport, String> {
    let cancel = register_job(&registry, &run_id)?;
    let cleanup_run_id = run_id.clone();
    // Reuse the session started when Advanced was toggled ON — do not re-prompt for password.
    let shared = Arc::clone(&telemetry.process);
    let result =
        tauri::async_runtime::spawn_blocking(move || -> Result<stress::StressReport, String> {
            let duration = Duration::from_millis(duration_ms);
            // Only start a one-off session if Advanced is on but enable was skipped.
            let mut owned = if advanced && shared.lock().unwrap().is_none() {
                advanced_telemetry::PowermetricsProcess::start(duration).ok()
            } else {
                None
            };
            let mut reading = || {
                if let Some(process) = shared.lock().unwrap().as_mut() {
                    return process.reading();
                }
                if let Some(process) = owned.as_mut() {
                    return process.reading();
                }
                if advanced {
                    advanced_telemetry::hid_only_reading()
                } else {
                    macsniff_core::telemetry::basic_reading()
                }
            };
            let config =
                stress::StressConfig::timed(duration).map_err(|error| error.to_string())?;
            stress::run_with_telemetry(
                config,
                &cancel,
                |sample| {
                    on_event
                        .send(JobEvent {
                            run_id: run_id.clone(),
                            phase: "stress".to_owned(),
                            completed_bytes: sample.elapsed_ms as usize,
                            total_bytes: duration_ms as usize,
                            sample: Some(sample.clone()),
                        })
                        .ok();
                },
                &mut reading,
            )
            .map_err(|error| error.to_string())
        })
        .await;
    registry
        .cancellations
        .lock()
        .unwrap()
        .remove(&cleanup_run_id);
    result.map_err(|error| format!("stress worker failed: {error}"))?
}

fn register_job(registry: &JobRegistry, run_id: &str) -> Result<Arc<AtomicBool>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut jobs = registry.cancellations.lock().unwrap();
    if jobs
        .insert(run_id.to_owned(), Arc::clone(&cancel))
        .is_some()
    {
        return Err("A job with this runId is already active".to_owned());
    }
    Ok(cancel)
}

#[tauri::command]
fn cancel_job(run_id: String, registry: tauri::State<'_, JobRegistry>) -> bool {
    registry
        .cancellations
        .lock()
        .unwrap()
        .get(&run_id)
        .map(|cancel| cancel.store(true, Ordering::Relaxed))
        .is_some()
}

#[tauri::command]
fn compare_serials(
    system: Option<String>,
    case_serial: Option<String>,
    box_serial: Option<String>,
    promised: Option<String>,
) -> SerialReport {
    serial::compare(
        system.as_deref(),
        case_serial.as_deref(),
        box_serial.as_deref(),
        promised.as_deref(),
    )
}

#[tauri::command]
async fn discover_manual_ports(
    model_identifier: Option<String>,
) -> Result<ManualTestReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ports = manual::discover_ports(model_identifier.as_deref())?;
        let mut report = ManualTestReport::new_with_ports(ports);
        report.sources.push(
            "system_profiler -json SPThunderboltDataType SPDisplaysDataType SPMemoryCardDataType SPAirPortDataType SPBluetoothDataType SPPowerDataType"
                .to_owned(),
        );
        Ok::<ManualTestReport, manual::ManualError>(report)
    })
    .await
    .map_err(|error| format!("manual ports worker failed: {error}"))?
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn collect_radio_snapshot() -> Result<macsniff_core::radio::RadioSnapshot, String> {
    tauri::async_runtime::spawn_blocking(radio::collect)
        .await
        .map_err(|error| format!("radio snapshot worker failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn open_check_coverage(serial_number: String) -> Result<(), String> {
    let url = serial::coverage_url(&serial_number).map_err(|error| error.to_string())?;
    macsniff_core::command::run("/usr/bin/open", &[&url], Duration::from_secs(5))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn open_find_my_settings() -> Result<(), String> {
    macsniff_core::command::run(
        "/usr/bin/open",
        &["x-apple.systempreferences:com.apple.Apple-ID-Settings"],
        Duration::from_secs(5),
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

/// Source of truth for Mac-health score, quest rows, and report stamps.
/// Frontend caches the projection; it must not re-derive these rules in TypeScript.
#[tauri::command]
fn evaluate_projection(session: InspectionSession, hints: Option<UiHints>) -> SessionProjection {
    projection::project_with(&session, hints.unwrap_or_default())
}

#[tauri::command]
fn apply_session_mutation(
    session: InspectionSession,
    mutation: SessionMutation,
    hints: Option<UiHints>,
) -> SessionBundle {
    projection::apply_and_project(session, mutation, hints.unwrap_or_default())
}

#[tauri::command]
fn save_session(path: PathBuf, session_json: String) -> Result<(), String> {
    session_file::save(&path, &session_json).map_err(|error| error.to_string())
}

#[tauri::command]
fn load_session(path: PathBuf) -> Result<InspectionSession, String> {
    session_file::load(&path).map_err(|error| error.to_string())
}

#[tauri::command]
fn save_text_file(path: PathBuf, contents: String) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if !matches!(extension, "html" | "htm" | "txt" | "md") {
        return Err("Export path must use a .html extension.".into());
    }
    if contents.len() > 8 * 1024 * 1024 {
        return Err("Export is too large (maximum 8 MiB).".into());
    }
    std::fs::write(&path, contents).map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(JobRegistry::default())
        .manage(AdvancedTelemetryRegistry::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                let registry = window.app_handle().state::<JobRegistry>();
                for cancel in registry.cancellations.lock().unwrap().values() {
                    cancel.store(true, Ordering::Relaxed);
                }
                *window
                    .app_handle()
                    .state::<AdvancedTelemetryRegistry>()
                    .process
                    .lock()
                    .unwrap() = None;
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            new_inspection,
            collect_hardware,
            collect_locks,
            collect_internals,
            install_smartmontools,
            start_ssd_test,
            start_memory_test,
            start_stress_test,
            enable_advanced_telemetry,
            disable_advanced_telemetry,
            cancel_job,
            compare_serials,
            discover_manual_ports,
            collect_radio_snapshot,
            open_check_coverage,
            open_find_my_settings,
            evaluate_projection,
            apply_session_mutation,
            save_session,
            load_session,
            save_text_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running Macsniff");
}
