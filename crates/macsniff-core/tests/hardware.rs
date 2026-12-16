use macsniff_core::catalog::CatalogStatus;
use macsniff_core::hardware;
use macsniff_core::{ComparisonStatus, SellerPromise};

fn promise(model: &str, chip: &str, memory_gb: u32, ssd_gb: u32) -> SellerPromise {
    SellerPromise {
        model: Some(model.to_owned()),
        chip: Some(chip.to_owned()),
        memory_gb: Some(memory_gb),
        ssd_gb: Some(ssd_gb),
        ..SellerPromise::default()
    }
}

#[test]
fn m2_max_fixture_matches_seller_promise() {
    let report = hardware::parse(
        include_str!("fixtures/m2-max.json"),
        Some("\"IOPlatformSerialNumber\" = \"IOREGSERIAL1\""),
        &promise(
            "MacBook Pro 16\" (2023)",
            "M2 Max · 12 CPU / 38 GPU",
            32,
            1024,
        ),
    )
    .unwrap();

    assert_eq!(report.facts.model_identifier.as_deref(), Some("Mac14,6"));
    assert_eq!(report.facts.system_serial.as_deref(), Some("IOREGSERIAL1"));
    assert_eq!(report.facts.ssd_gb, Some(1024));
    assert_eq!(report.catalog_status, CatalogStatus::KnownConfiguration);
    assert!(
        report
            .comparisons
            .iter()
            .all(|item| item.status == ComparisonStatus::Match)
    );
}

#[test]
fn changed_ram_and_chip_are_mismatches() {
    let report = hardware::parse(
        include_str!("fixtures/m1-air.json"),
        None,
        &promise("MacBook Air 13\" (2020)", "M1 · 8 CPU / 8 GPU", 16, 256),
    )
    .unwrap();

    let status = |field: &str| {
        report
            .comparisons
            .iter()
            .find(|item| item.field == field)
            .unwrap()
            .status
    };
    assert_eq!(status("chip"), ComparisonStatus::Match);
    assert_eq!(status("gpuCores"), ComparisonStatus::Mismatch);
    assert_eq!(status("memory"), ComparisonStatus::Mismatch);
    assert_eq!(status("ssd"), ComparisonStatus::Match);
    assert!(
        report
            .limitations
            .iter()
            .any(|item| item.contains("IORegistry"))
    );
}

#[test]
fn empty_promise_marks_observed_facts_as_match() {
    let report = hardware::parse(
        include_str!("fixtures/m2-max.json"),
        Some("\"IOPlatformSerialNumber\" = \"IOREGSERIAL1\""),
        &SellerPromise::default(),
    )
    .unwrap();

    assert!(
        report
            .comparisons
            .iter()
            .filter(|item| item.actual.is_some())
            .all(|item| item.status == ComparisonStatus::Match)
    );
    assert!(
        report
            .comparisons
            .iter()
            .all(|item| item.promised.is_none())
    );
}

#[test]
fn unknown_model_and_missing_values_remain_unknown() {
    let report = hardware::parse(
        include_str!("fixtures/unknown.json"),
        None,
        &promise("MacBook Pro 16\" (2030)", "M9 · 20 CPU / 64 GPU", 128, 1024),
    )
    .unwrap();

    assert_eq!(report.catalog_status, CatalogStatus::UnknownModel);
    assert_eq!(report.facts.ssd_gb, None);
    assert!(
        report
            .comparisons
            .iter()
            .any(|item| item.field == "model" && item.status == ComparisonStatus::Unknown)
    );
    assert!(
        report
            .comparisons
            .iter()
            .any(|item| item.field == "ssd" && item.status == ComparisonStatus::Unknown)
    );
}
