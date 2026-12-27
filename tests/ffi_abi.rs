use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::ptr;

use fairverity::ffi::*;
use fairverity::{Event, Report, server::Validator};

struct Session(*mut FairVerityValidator);

// The native handle serializes observation and this owner frees it only when
// every shared borrow, including borrows from scoped threads, has ended.
unsafe impl Sync for Session {}

impl Session {
    fn new() -> Self {
        let mut handle = ptr::null_mut();
        assert_eq!(
            unsafe { fairverity_validator_new(&mut handle) },
            FAIRVERITY_OK
        );
        assert!(!handle.is_null());
        Self(handle)
    }

    fn observe(&self, event: Event) -> ReportHandle {
        let mut report = ptr::null_mut();
        assert_eq!(
            unsafe {
                fairverity_validator_observe(
                    self.0,
                    event.tick_ms,
                    event.x,
                    event.y,
                    event.z,
                    &mut report,
                )
            },
            FAIRVERITY_OK
        );
        assert!(!report.is_null());
        ReportHandle(report)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe { fairverity_validator_free(self.0) };
    }
}

struct ReportHandle(*mut FairVerityReport);

impl ReportHandle {
    fn snapshot(&self) -> Report {
        let mut view = MaybeUninit::uninit();
        assert_eq!(
            unsafe { fairverity_report_view(self.0, view.as_mut_ptr()) },
            FAIRVERITY_OK
        );
        let view = unsafe { view.assume_init() };
        assert!(!view.flags_json.is_null());

        let json = unsafe { CStr::from_ptr(view.flags_json) }.to_str().unwrap();
        Report {
            risk: view.risk,
            flags: serde_json::from_str(json).unwrap(),
        }
    }
}

impl Drop for ReportHandle {
    fn drop(&mut self) {
        unsafe { fairverity_report_free(self.0) };
    }
}

fn sample(tick_ms: u64, x: f64) -> Event {
    Event {
        tick_ms,
        x,
        y: 0.0,
        z: 0.0,
    }
}

#[test]
fn ffi_reports_match_the_server_validator() {
    assert_eq!(fairverity_abi_version(), 1);
    let mut expected = Validator::default();
    let native = Session::new();
    let mut last = None;

    for event in [
        sample(0, 0.0),
        sample(100, 0.4),
        sample(100, 100.0),
        sample(99, 100.0),
        sample(150, f64::NAN),
        sample(200, 10.4),
        sample(300, 20.4),
        sample(400, 30.4),
    ] {
        let report = native.observe(event).snapshot();
        assert_eq!(report, expected.observe(event));
        assert!((0.0..=100.0).contains(&report.risk));
        last = Some(report);
    }

    let last = last.unwrap();
    assert!(last.risk > 0.0);
    assert!(last.flags.iter().any(|flag| flag == "speed_limit_exceeded"));
}

#[test]
fn independent_sessions_and_report_lifetimes() {
    let first = Session::new();
    let second = Session::new();
    let initial = first.observe(sample(0, 0.0));
    first.observe(sample(100, 10.0));
    first.observe(sample(200, 20.0));
    let confirmed = first.observe(sample(300, 30.0));
    assert_eq!(second.observe(sample(300, 30.0)).snapshot().risk, 0.0);

    drop(first);
    assert_eq!(initial.snapshot().risk, 0.0);
    assert!(initial.snapshot().flags.is_empty());
    assert!(confirmed.snapshot().risk > 0.0);
    assert!(
        confirmed
            .snapshot()
            .flags
            .iter()
            .any(|flag| flag == "speed_limit_exceeded")
    );
}

#[test]
fn null_arguments_are_rejected_without_advancing_a_session() {
    let session = Session::new();
    let mut report = ptr::dangling_mut();
    let mut view = MaybeUninit::uninit();

    unsafe {
        assert_eq!(
            fairverity_validator_new(ptr::null_mut()),
            FAIRVERITY_INVALID_ARGUMENT
        );
        fairverity_validator_free(ptr::null_mut());
        fairverity_report_free(ptr::null_mut());
        assert_eq!(
            fairverity_validator_observe(ptr::null(), 0, 0.0, 0.0, 0.0, &mut report),
            FAIRVERITY_INVALID_ARGUMENT
        );
        assert!(report.is_null());
        assert_eq!(
            fairverity_validator_observe(session.0, 0, 0.0, 0.0, 0.0, ptr::null_mut()),
            FAIRVERITY_INVALID_ARGUMENT
        );
        assert_eq!(
            fairverity_report_view(ptr::null(), view.as_mut_ptr()),
            FAIRVERITY_INVALID_ARGUMENT
        );
        let view = view.assume_init();
        assert_eq!(view.risk, 0.0);
        assert!(view.flags_json.is_null());
    }

    let initial = session.observe(sample(0, 0.0));
    assert!(initial.snapshot().flags.is_empty());
    assert_eq!(
        unsafe { fairverity_report_view(initial.0, ptr::null_mut()) },
        FAIRVERITY_INVALID_ARGUMENT
    );
}

#[test]
fn concurrent_duplicate_observations_are_serialized() {
    let session = Session::new();
    let event = sample(10, 0.0);
    let reports = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| session.observe(event).snapshot()))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect::<Vec<_>>()
    });

    assert_eq!(
        reports
            .iter()
            .filter(|report| report.flags.is_empty())
            .count(),
        1
    );
    assert!(reports.iter().all(|report| report.risk == 0.0));
}
