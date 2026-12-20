//! Synchronous C interface for the iOS app. A caller reserves, copies input,
//! executes and copies output on the same thread. Rust owns all allocations.
use std::{cell::RefCell, ptr};
thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

const MAX_INPUT: usize = 16 * 1024 * 1024;

#[unsafe(no_mangle)]
pub extern "C" fn ac_reserve(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_INPUT {
        return ptr::null_mut();
    }
    BUFFER.with_borrow_mut(|buffer| {
        buffer.resize(len, 0);
        buffer.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn ac_execute() -> *const u8 {
    BUFFER.with_borrow_mut(|buffer| {
        let value = canvas_cloud::execute(buffer)
            .unwrap_or_else(|error| serde_json::json!({"error":error}));
        buffer.clear();
        if serde_json::to_writer(&mut *buffer, &value).is_err() {
            buffer.clear();
            return ptr::null();
        }
        buffer.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn ac_count() -> usize {
    BUFFER.with_borrow(Vec::len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn call(request: Value) -> Value {
        let bytes = serde_json::to_vec(&request).unwrap();
        let destination = ac_reserve(bytes.len());
        assert!(!destination.is_null());
        // SAFETY: ac_reserve allocated bytes.len() on this thread. No buffer
        // accesses interleave either copy with the corresponding FFI call.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), destination, bytes.len());
            let out = ac_execute();
            assert!(!out.is_null());
            serde_json::from_slice(std::slice::from_raw_parts(out, ac_count())).unwrap()
        }
    }

    #[test]
    fn native_round_trip_and_errors() {
        assert!(ac_reserve(0).is_null());
        assert!(ac_reserve(MAX_INPUT + 1).is_null());
        assert!(call(json!({"invalid":true}))["error"].is_string());
        let output = call(json!({"action":{"type":"new","sample":true}}));
        let doc = &output["document"];
        let result = call(
            json!({"document":doc,"action":{"type":"studio","page":1,"selection":[20],"commands":[{"op":"translate","by":{"x":17,"y":6}}]}}),
        );
        let view = call(json!({"document":result["document"],"action":{"type":"view","page":1}}));
        assert_eq!(
            view["page"]["children"][2]["bounds"]["x"].as_f64(),
            Some(17.)
        );
    }
}

#[cfg(target_os = "ios")]
pub use canvas_rune::ios;
