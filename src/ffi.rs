//! Native ABI for embedding the default server validator.

use std::ffi::{CString, c_char};
use std::panic::{UnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Mutex;

use crate::{Event, server::Validator};

pub const FAIRVERITY_ABI_VERSION: u32 = 1;
pub const FAIRVERITY_OK: i32 = 0;
pub const FAIRVERITY_INVALID_ARGUMENT: i32 = 1;
pub const FAIRVERITY_INTERNAL_ERROR: i32 = 2;

/// An opaque handle to one authoritative player session.
pub struct FairVerityValidator {
    validator: Mutex<Validator>,
}

/// An opaque handle to an immutable observation result.
pub struct FairVerityReport {
    risk: f64,
    flags_json: CString,
}

/// The JSON string is borrowed from the report and valid until it is freed.
#[repr(C)]
pub struct FairVerityReportView {
    pub risk: f64,
    pub flags_json: *const c_char,
}

fn ffi_status(operation: impl FnOnce() -> i32 + UnwindSafe) -> i32 {
    catch_unwind(operation).unwrap_or(FAIRVERITY_INTERNAL_ERROR)
}

#[unsafe(no_mangle)]
pub extern "C" fn fairverity_abi_version() -> u32 {
    FAIRVERITY_ABI_VERSION
}

/// Creates a validator with the default server configuration.
///
/// # Safety
/// `out` must be null or point to writable storage for one validator pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairverity_validator_new(out: *mut *mut FairVerityValidator) -> i32 {
    if out.is_null() {
        return FAIRVERITY_INVALID_ARGUMENT;
    }

    // Clear the output before operations that can fail.
    unsafe { out.write(ptr::null_mut()) };
    ffi_status(|| {
        let handle = Box::new(FairVerityValidator {
            validator: Mutex::new(Validator::default()),
        });
        unsafe { out.write(Box::into_raw(handle)) };
        FAIRVERITY_OK
    })
}

/// Frees a validator. A null handle is ignored.
///
/// # Safety
/// A non-null handle must have been allocated by `fairverity_validator_new`.
/// It must be freed exactly once, with no concurrent use during or after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairverity_validator_free(handle: *mut FairVerityValidator) {
    if !handle.is_null() {
        let _ = catch_unwind(|| unsafe { drop(Box::from_raw(handle)) });
    }
}

/// Observes one sample and returns an independently owned report.
///
/// # Safety
/// `handle` must be null or a live validator from `fairverity_validator_new`.
/// `out` must be null or point to writable storage for one report pointer.
/// The output storage must not overlap the validator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairverity_validator_observe(
    handle: *const FairVerityValidator,
    tick_ms: u64,
    x: f64,
    y: f64,
    z: f64,
    out: *mut *mut FairVerityReport,
) -> i32 {
    if out.is_null() {
        return FAIRVERITY_INVALID_ARGUMENT;
    }

    unsafe { out.write(ptr::null_mut()) };
    let Some(handle) = (unsafe { handle.as_ref() }) else {
        return FAIRVERITY_INVALID_ARGUMENT;
    };

    ffi_status(|| {
        let Ok(mut validator) = handle.validator.lock() else {
            return FAIRVERITY_INTERNAL_ERROR;
        };
        let report = validator.observe(Event { tick_ms, x, y, z });
        drop(validator);

        let Ok(flags_json) = serde_json::to_string(&report.flags) else {
            return FAIRVERITY_INTERNAL_ERROR;
        };
        let Ok(flags_json) = CString::new(flags_json) else {
            return FAIRVERITY_INTERNAL_ERROR;
        };
        let result = Box::new(FairVerityReport {
            risk: report.risk,
            flags_json,
        });
        unsafe { out.write(Box::into_raw(result)) };
        FAIRVERITY_OK
    })
}

/// Reads the risk and the null-terminated UTF-8 JSON array of rule flags.
///
/// # Safety
/// `report` must be null or a live report from `fairverity_validator_observe`.
/// `out` must be null or point to writable storage for one view that does not
/// overlap the report. The returned string must not be mutated or individually freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairverity_report_view(
    report: *const FairVerityReport,
    out: *mut FairVerityReportView,
) -> i32 {
    if out.is_null() {
        return FAIRVERITY_INVALID_ARGUMENT;
    }

    let Some(report) = (unsafe { report.as_ref() }) else {
        unsafe {
            out.write(FairVerityReportView {
                risk: 0.0,
                flags_json: ptr::null(),
            });
        }
        return FAIRVERITY_INVALID_ARGUMENT;
    };

    unsafe {
        out.write(FairVerityReportView {
            risk: report.risk,
            flags_json: report.flags_json.as_ptr(),
        });
    }
    FAIRVERITY_OK
}

/// Frees a report and its borrowed JSON string. A null handle is ignored.
///
/// # Safety
/// A non-null report must have been returned by `fairverity_validator_observe`.
/// It must be freed exactly once, with no concurrent use during or after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairverity_report_free(report: *mut FairVerityReport) {
    if !report.is_null() {
        let _ = catch_unwind(|| unsafe { drop(Box::from_raw(report)) });
    }
}
