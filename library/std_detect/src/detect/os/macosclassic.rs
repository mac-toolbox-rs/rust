//! Run-time feature detection on classic Mac OS (PowerPC).
//!
//! `Gestalt` answers for the processor and for the system: the bit is set only when Mac OS also
//! keeps the AltiVec registers across task switches. Systems from before the G4 do not know the
//! selector.

use core::ffi::c_void;

use crate::detect::{Feature, bit, cache};

/// `gestaltPowerPCProcessorFeatures`
const PROCESSOR_FEATURES: u32 = u32::from_be_bytes(*b"ppcf");
/// `gestaltPowerPCHasVectorInstructions`, a bit number
const HAS_VECTOR_INSTRUCTIONS: u32 = 4;

unsafe extern "C" {
    fn Gestalt(selector: u32, response: *mut i32) -> i16;
    /// Of the C library: calls `f(arg)` on the main thread and waits for it. A preemptive thread
    /// must not call `Gestalt` itself.
    fn __mac_blue_call(f: unsafe extern "C" fn(*mut c_void), arg: *mut c_void);
}

unsafe extern "C" fn processor_features(result: *mut c_void) {
    let mut response = 0;
    // SAFETY: `response` can be written to, and `result` is `detect_features`' variable.
    unsafe {
        if Gestalt(PROCESSOR_FEATURES, &mut response) == 0 {
            *result.cast::<u32>() = response as u32;
        }
    }
}

pub(crate) fn detect_features() -> cache::Initializer {
    let mut value = cache::Initializer::default();
    let mut features = 0u32;
    // SAFETY: the call returns after `processor_features` did, so `features` outlives its use.
    unsafe { __mac_blue_call(processor_features, (&raw mut features).cast()) };
    if bit::test(features as usize, HAS_VECTOR_INSTRUCTIONS) {
        value.set(Feature::altivec as u32);
    }
    value
}
