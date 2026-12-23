//! Engine catalog tests with a fake describe source. No engine host runs here.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use app_core::engine_catalog::{
    Catalog, CatalogError, DESCRIBE_TIME_LIMIT, DescribeSource, EngineCatalog, UNIT_BYTES,
    field_unit,
};
use engine_client::{DescribeError, DescribeReport, LaunchConfig};
use engine_protocol::{ResourceField, ResourceTypeFrame};

/// A describe source that counts its calls and returns queued answers in order.
struct FakeSource {
    calls: AtomicUsize,
    answers: Mutex<VecDeque<Result<DescribeReport, DescribeError>>>,
    delay: Duration,
    last_limit: Mutex<Option<Duration>>,
}

impl FakeSource {
    fn with_answers(answers: Vec<Result<DescribeReport, DescribeError>>) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            answers: Mutex::new(answers.into()),
            delay: Duration::ZERO,
            last_limit: Mutex::new(None),
        })
    }

    fn slow(report: DescribeReport, delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            answers: Mutex::new(VecDeque::from([Ok(report)])),
            delay,
            last_limit: Mutex::new(None),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl DescribeSource for FakeSource {
    fn describe(
        &self,
        _config: &LaunchConfig,
        time_limit: Duration,
    ) -> Result<DescribeReport, DescribeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.last_limit.lock().unwrap() = Some(time_limit);
        thread::sleep(self.delay);
        self.answers
            .lock()
            .unwrap()
            .pop_front()
            .expect("the fake has an answer for each call")
    }
}

fn field(name: &str, field_type: &str, read_only: Option<bool>) -> ResourceField {
    ResourceField {
        name: name.to_owned(),
        field_type: field_type.to_owned(),
        read_only,
        default: None,
        choices: Vec::new(),
        unit: None,
    }
}

fn with_unit(unit: Option<&str>) -> ResourceField {
    let mut found = field("Pressure", "Real", Some(false));
    found.unit = unit.map(str::to_owned);
    found
}

#[test]
fn a_usable_unit_is_kept_and_anything_else_is_left_out() {
    assert_eq!(field_unit(&with_unit(Some("kPa"))).as_deref(), Some("kPa"));
    assert_eq!(
        field_unit(&with_unit(Some("kg-m^2"))).as_deref(),
        Some("kg-m^2")
    );
    assert_eq!(field_unit(&with_unit(None)), None, "no unit is no unit");
    assert_eq!(
        field_unit(&with_unit(Some(""))),
        None,
        "an empty unit is left out"
    );
    assert_eq!(
        field_unit(&with_unit(Some("  "))),
        None,
        "a blank unit is left out"
    );
    assert_eq!(
        field_unit(&with_unit(Some("kW?"))),
        None,
        "a placeholder is left out"
    );
    assert_eq!(field_unit(&with_unit(Some("TBD"))), None, "TBD is left out");
    assert_eq!(
        field_unit(&with_unit(Some("k\u{7}Pa"))),
        None,
        "control characters are left out"
    );
    let long = "m".repeat(UNIT_BYTES + 1);
    assert_eq!(
        field_unit(&with_unit(Some(&long))),
        None,
        "an over-long unit is left out"
    );
    let exact = "m".repeat(UNIT_BYTES);
    assert_eq!(
        field_unit(&with_unit(Some(&exact))).as_deref(),
        Some(exact.as_str())
    );
}

/// A report with two resource types and two commands. The flags set which
/// lists the host reports as cut short.
fn sample(cut_types: bool, cut_commands: bool, cut_fields: bool) -> DescribeReport {
    DescribeReport {
        resource_types: vec![
            ResourceTypeFrame {
                name: "Spacecraft".to_owned(),
                fields: vec![
                    field("SMA", "Real", Some(false)),
                    field("Epoch", "String", None),
                ],
                fields_truncated: false,
                skipped_fields: 2,
            },
            ResourceTypeFrame {
                name: "ImpulsiveBurn".to_owned(),
                fields: vec![field("Element1", "Real", Some(false))],
                fields_truncated: cut_fields,
                skipped_fields: 0,
            },
        ],
        commands: vec!["Propagate".to_owned(), "Target".to_owned()],
        resource_types_truncated: cut_types,
        commands_truncated: cut_commands,
        skipped_types: 0,
        skipped_fields: 2,
    }
}

fn config() -> LaunchConfig {
    LaunchConfig::new(
        PathBuf::from("/nonexistent/host"),
        PathBuf::from("/nonexistent/engine"),
        PathBuf::from("/nonexistent/mission/run.script"),
        PathBuf::from("/nonexistent/run"),
        true,
    )
}

fn catalog_with(source: Arc<FakeSource>) -> EngineCatalog {
    EngineCatalog::new(Some(config()), source)
}

#[test]
fn many_reads_ask_the_engine_once() {
    let source = FakeSource::with_answers(vec![Ok(sample(false, false, false))]);
    let catalog = catalog_with(Arc::clone(&source));

    let first = catalog.catalog().expect("first read");
    for _ in 0..5 {
        let again = catalog.catalog().expect("later read");
        assert!(
            Arc::ptr_eq(&first, &again),
            "later reads return the kept answer"
        );
    }
    assert_eq!(source.calls(), 1);
}

#[test]
fn concurrent_first_reads_ask_the_engine_once() {
    let source = FakeSource::slow(sample(false, false, false), Duration::from_millis(100));
    let catalog = catalog_with(Arc::clone(&source));

    let results: Vec<Arc<Catalog>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| catalog.catalog().expect("read")))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("thread"))
            .collect()
    });

    assert_eq!(source.calls(), 1);
    for result in &results {
        assert!(Arc::ptr_eq(&results[0], result));
    }
}

#[test]
fn a_failed_call_is_an_error_and_is_not_kept() {
    let source = FakeSource::with_answers(vec![
        Err(DescribeError::HostFailed {
            reason: "host went away".to_owned(),
        }),
        Ok(sample(false, false, false)),
    ]);
    let catalog = catalog_with(Arc::clone(&source));

    let failed = catalog.catalog();
    assert!(
        matches!(
            failed,
            Err(CatalogError::Describe(DescribeError::HostFailed { .. }))
        ),
        "got {failed:?}"
    );
    assert_eq!(source.calls(), 1);

    let next = catalog.catalog().expect("second read succeeds");
    assert_eq!(
        source.calls(),
        2,
        "the failure was not kept, so the engine is asked again"
    );
    assert_eq!(next.resource_types().len(), 2);

    catalog.catalog().expect("third read");
    assert_eq!(source.calls(), 2, "the successful answer is kept");
}

#[test]
fn no_engine_says_so_and_never_asks() {
    let source = FakeSource::with_answers(Vec::new());
    let catalog = EngineCatalog::new(None, Arc::clone(&source) as Arc<dyn DescribeSource>);

    let result = catalog.catalog();
    assert!(
        matches!(result, Err(CatalogError::NotConfigured)),
        "got {result:?}"
    );
    assert!(catalog.settings().is_none());
    assert_eq!(source.calls(), 0);
}

#[test]
fn the_time_limit_reaches_the_source() {
    let source = FakeSource::with_answers(vec![Ok(sample(false, false, false))]);
    let catalog = catalog_with(Arc::clone(&source)).with_time_limit(Duration::from_secs(7));
    catalog.catalog().expect("read");
    assert_eq!(
        *source.last_limit.lock().unwrap(),
        Some(Duration::from_secs(7))
    );

    let default = FakeSource::with_answers(vec![Ok(sample(false, false, false))]);
    catalog_with(Arc::clone(&default)).catalog().expect("read");
    assert_eq!(
        *default.last_limit.lock().unwrap(),
        Some(DESCRIBE_TIME_LIMIT)
    );
}

#[test]
fn queries_find_types_fields_and_commands() {
    let catalog = Catalog::from_report(sample(false, false, false));

    assert_eq!(catalog.resource_types().len(), 2);
    let spacecraft = catalog.resource_type("Spacecraft").expect("type");
    assert_eq!(spacecraft.name, "Spacecraft");
    assert!(
        catalog.resource_type("spacecraft").is_none(),
        "names match exactly"
    );
    assert!(catalog.resource_type("Missing").is_none());

    let fields = catalog.fields("Spacecraft").expect("fields");
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].field_type, "Real");
    assert_eq!(fields[1].read_only, None);
    assert!(catalog.fields("Missing").is_none());

    let with_sma: Vec<&str> = catalog
        .types_with_field("SMA")
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(with_sma, vec!["Spacecraft"]);
    assert!(catalog.types_with_field("Nothing").is_empty());

    assert_eq!(catalog.commands(), ["Propagate", "Target"]);
    assert!(catalog.has_command("Target"));
    assert!(!catalog.has_command("target"));
    assert_eq!(catalog.report().skipped_fields, 2);
}

#[test]
fn truncation_reports_each_cut_list() {
    let none = Catalog::from_report(sample(false, false, false));
    assert!(!none.any_truncated());
    assert!(!none.resource_types_truncated());
    assert!(!none.commands_truncated());

    let types = Catalog::from_report(sample(true, false, false));
    assert!(types.resource_types_truncated());
    assert!(types.any_truncated());

    let commands = Catalog::from_report(sample(false, true, false));
    assert!(commands.commands_truncated());
    assert!(commands.any_truncated());

    let fields = Catalog::from_report(sample(false, false, true));
    assert!(!fields.resource_types_truncated());
    assert!(!fields.commands_truncated());
    assert!(
        fields.any_truncated(),
        "a cut field list counts as truncated"
    );
}

#[test]
fn the_catalog_can_be_shared_between_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<EngineCatalog>();
    assert_send_sync::<Catalog>();
}
