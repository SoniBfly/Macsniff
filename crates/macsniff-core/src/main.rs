use macsniff_core::{
    InspectionSession, hardware, internals, locks, manual, memory, storage, stress, verdict,
};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let collect = args.iter().any(|argument| argument == "--collect");
    let collect_locks = args.iter().any(|argument| argument == "--locks");
    let collect_internals = args.iter().any(|argument| argument == "--internals");
    let collect_ports = args.iter().any(|argument| argument == "--ports");
    let print_verdict = args.iter().any(|argument| argument == "--verdict");
    let ssd_test = args.iter().any(|argument| argument == "--ssd-test");
    let ram_test = args.iter().any(|argument| argument == "--ram-test");
    let quick_stress = args.iter().any(|argument| argument == "--quick-stress");
    let stress_ms = args
        .iter()
        .position(|argument| argument == "--stress-ms")
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse::<u64>().ok());
    let result = if print_verdict {
        let session = if let Some(path) = args
            .iter()
            .position(|argument| argument == "--session")
            .and_then(|index| args.get(index + 1))
        {
            std::fs::read_to_string(path)
                .map_err(|error| error.to_string())
                .and_then(|json| {
                    InspectionSession::from_json(&json).map_err(|error| error.to_string())
                })
        } else {
            Ok(InspectionSession::new())
        };
        session
            .map(|session| verdict::evaluate(&session))
            .and_then(|report| {
                serde_json::to_string_pretty(&report).map_err(|error| error.to_string())
            })
    } else if quick_stress || stress_ms.is_some() {
        stress::run(
            stress::StressConfig {
                duration: Duration::from_millis(stress_ms.unwrap_or(60_000)),
                sample_interval: Duration::from_millis(if stress_ms.is_some() {
                    250
                } else {
                    1000
                }),
                enable_cpu: true,
                enable_gpu: true,
            },
            &AtomicBool::new(false),
            |_| {},
        )
        .map_err(|error| error.to_string())
        .and_then(|report| serde_json::to_string_pretty(&report).map_err(|error| error.to_string()))
    } else if ssd_test {
        storage::run_speed_test(
            &std::env::temp_dir(),
            storage::DEFAULT_BENCHMARK_BYTES,
            &AtomicBool::new(false),
            |_| {},
        )
        .map_err(|error| error.to_string())
        .and_then(|report| serde_json::to_string_pretty(&report).map_err(|error| error.to_string()))
    } else if ram_test {
        memory::run_test(memory::DEFAULT_TEST_BYTES, &AtomicBool::new(false), |_| {})
            .map_err(|error| error.to_string())
            .and_then(|report| {
                serde_json::to_string_pretty(&report).map_err(|error| error.to_string())
            })
    } else if collect_ports {
        let model = hardware::collect(&macsniff_core::SellerPromise::default())
            .ok()
            .and_then(|report| report.facts.model_identifier);
        manual::discover_ports(model.as_deref())
            .map(|ports| {
                let mut report = manual::ManualTestReport::new_with_ports(ports);
                report.sources.push(
                    "system_profiler -json SPThunderboltDataType SPDisplaysDataType SPMemoryCardDataType SPAirPortDataType SPBluetoothDataType SPPowerDataType"
                        .to_owned(),
                );
                report
            })
            .and_then(|report| serde_json::to_string_pretty(&report).map_err(Into::into))
            .map_err(|error| error.to_string())
    } else if collect_internals {
        hardware::collect(&macsniff_core::SellerPromise::default())
            .map(|report| {
                internals::collect(&report.facts, &macsniff_core::SellerPromise::default())
            })
            .and_then(|report| serde_json::to_string_pretty(&report).map_err(Into::into))
            .map_err(|error| error.to_string())
    } else if collect_locks {
        hardware::collect(&macsniff_core::SellerPromise::default())
            .map(|report| locks::collect(&report.facts, locks::FindMyConfirmation::Unknown))
            .and_then(|report| serde_json::to_string_pretty(&report).map_err(Into::into))
            .map_err(|error| error.to_string())
    } else if collect {
        hardware::collect(&macsniff_core::SellerPromise::default())
            .and_then(|report| serde_json::to_string_pretty(&report).map_err(Into::into))
            .map_err(|error| error.to_string())
    } else {
        InspectionSession::new()
            .to_json()
            .map_err(|error| error.to_string())
    };
    match result {
        Ok(json) => println!("{json}"),
        Err(error) => {
            eprintln!("Macsniff diagnostics failed: {error}");
            std::process::exit(1);
        }
    }
}
