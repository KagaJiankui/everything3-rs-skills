//! FFI behavior smoke tests for Everything3 string retrieval APIs.
//!
//! ## Purpose
//!
//! The current Rust wrappers (`get_path`, `get_name`, `get_extension`) use a
//! **two-call pattern**: first call with `bufsize=0` to learn the required
//! length, allocate a `Vec<u16>`, then call again to fill it.
//!
//! However, the official SDK C examples use a **single-call pattern** with a
//! fixed `MAX_PATH` (260) buffer and rely on truncation detection:
//!
//! ```c
//! wchar_t filename[MAX_PATH];
//! Everything3_GetResultFullPathNameW(result_list, index, filename, MAX_PATH);
//! ```
//!
//! The SDK documentation states:
//! - "If bufsize is 0, the required size in characters including the NULL
//!   terminator is returned."
//! - "The output can be truncated."
//! - "If the output is truncated, the returned length will be equal to
//!   bufsize - 1."
//! - "If the returned length is < bufsize - 1, no truncation occurred."
//!
//! These tests verify:
//! 1. Whether the single-call-with-fixed-buffer pattern works reliably
//! 2. Whether `bufsize=0` returns consistent/correct lengths
//! 3. Whether truncation detection is reliable
//! 4. Whether repeated calls with the same index return identical results
//!    (stability across calls)
//! 5. Whether a reusable buffer strategy is viable
//!
//! All tests require a live Everything 1.5a instance and are skipped
//! automatically when Everything is not running.

use std::path::PathBuf;

use everything_mcp_rs::{
    ffi,
    search::{search, SearchState},
    EverythingClient,
};

// =========================================================================
// Helpers
// =========================================================================

/// Windows MAX_PATH constant (260 wide chars).
const MAX_PATH: usize = 260;

/// A larger buffer for long path testing.
const LONG_PATH_BUF: usize = 32768;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Connect + search for workspace files. Returns None when Everything is
/// unavailable.
fn setup_search() -> Option<(
    EverythingClient,
    SearchState,
    everything_mcp_rs::search::ResultList,
)> {
    let client = EverythingClient::connect().ok()?;
    let mut state = SearchState::new().ok()?;

    let src_dir = workspace_root().join("src");
    let query = format!("\"{}\" ext:rs", src_dir.display());
    state.set_text(&query).ok()?;
    state.set_match_path(true).ok()?;
    // NOTE: set_viewport_count returns FALSE on SDK 1.5.0.1396 even though it
    // works correctly.  The official C example never checks this return value,
    // and the bin/ files already use `let _ =` to ignore it.
    let _ = state.set_viewport_count(32);

    let results = search(&client, &state).ok()?;
    if results.count() == 0 {
        return None;
    }
    Some((client, state, results))
}

// =========================================================================
// Test 0: Connection diagnostic — always runs, prints detailed error info
// =========================================================================
#[test]
fn smoke_00_connection_diagnostic() {
    eprintln!("--- Connection Diagnostic ---");

    // Step 1: try connect_instance("1.5a")
    match EverythingClient::connect_instance("1.5a") {
        Ok(client) => {
            eprintln!("[1.5a] Connected OK");
            match client.version() {
                Ok(v) => eprintln!("[1.5a] Version: {}.{}.{}.{}", v.major, v.minor, v.revision, v.build),
                Err(e) => eprintln!("[1.5a] version() error: {:?}", e),
            }
        }
        Err(e) => eprintln!("[1.5a] connect_instance failed: {:?}", e),
    }

    // Step 2: try connect_instance("")
    match EverythingClient::connect_instance("") {
        Ok(client) => {
            eprintln!("[default] Connected OK");
            match client.version() {
                Ok(v) => eprintln!("[default] Version: {}.{}.{}.{}", v.major, v.minor, v.revision, v.build),
                Err(e) => eprintln!("[default] version() error: {:?}", e),
            }
        }
        Err(e) => eprintln!("[default] connect_instance failed: {:?}", e),
    }

    // Step 3: try connect() (the wrapper used in tests)
    match EverythingClient::connect() {
        Ok(_) => eprintln!("[connect()] OK"),
        Err(e) => eprintln!("[connect()] failed: {:?}", e),
    }

    // Step 4: try SearchState::new()
    match SearchState::new() {
        Ok(_) => eprintln!("[SearchState::new()] OK"),
        Err(e) => eprintln!("[SearchState::new()] failed: {:?}", e),
    }

    // Step 5: Manually reproduce setup_search() with detailed error reporting
    {
        let client = match EverythingClient::connect() {
            Ok(c) => { eprintln!("[step5] connect: OK"); c }
            Err(e) => { eprintln!("[step5] connect: FAILED {:?}", e); return; }
        };

        // Check GetLastError RIGHT AFTER connect (before SearchState::new)
        let err_after_connect = unsafe { ffi::Everything3_GetLastError() };
        eprintln!("[step5] GetLastError after connect: {} (0x{:08X})", err_after_connect, err_after_connect);

        let mut state = match SearchState::new() {
            Ok(s) => { eprintln!("[step5] SearchState::new: OK"); s }
            Err(e) => { eprintln!("[step5] SearchState::new: FAILED {:?}", e); return; }
        };

        // Check GetLastError RIGHT AFTER SearchState::new (which calls request_default_properties)
        let err_after_new = unsafe { ffi::Everything3_GetLastError() };
        eprintln!("[step5] GetLastError after SearchState::new: {} (0x{:08X})", err_after_new, err_after_new);

        let src_dir = workspace_root().join("src");
        let query = format!("\"{}\" ext:rs", src_dir.display());
        eprintln!("[step5] query = {}", query);
        state.set_text(&query).ok();
        state.set_match_path(true).ok();

        // Direct FFI: SetSearchViewportCount
        let raw_ret = unsafe {
            ffi::Everything3_SetSearchViewportCount(state.as_ptr(), 32)
        };
        let raw_err = unsafe { ffi::Everything3_GetLastError() };
        eprintln!("[step5] SetSearchViewportCount(32): ret={}, GetLastError={} (0x{:08X})", raw_ret, raw_err, raw_err);
        eprintln!("[step5] NOTE: Official C example does NOT check return value of SetSearchViewportCount!");

        // Try a minimal SearchState (no request_default_properties) to compare
        {
            let raw_ss = unsafe { ffi::Everything3_CreateSearchState() };
            if !raw_ss.is_null() {
                let err_bare = unsafe { ffi::Everything3_GetLastError() };
                eprintln!("[step5] bare CreateSearchState: GetLastError={} (0x{:08X})", err_bare, err_bare);
                let ret_bare = unsafe {
                    ffi::Everything3_SetSearchViewportCount(raw_ss, 32)
                };
                let err_bare2 = unsafe { ffi::Everything3_GetLastError() };
                eprintln!("[step5] bare SetSearchViewportCount(32): ret={}, GetLastError={} (0x{:08X})", ret_bare, err_bare2, err_bare2);
                unsafe { ffi::Everything3_DestroySearchState(raw_ss) };
            }
        }

        // Search anyway (viewport count might not have been set, but search should still work)
        match search(&client, &state) {
            Ok(results) => {
                let count = results.count();
                let vp = results.viewport_count();
                eprintln!("[step5] search: OK, count={}, viewport_count={}", count, vp);
            }
            Err(e) => {
                eprintln!("[step5] search: FAILED {:?}", e);
            }
        }
    }

    eprintln!("--- End diagnostic ---");
}

// =========================================================================
// Test 1: Single-call with MAX_PATH buffer works for normal paths
// =========================================================================

/// Verify that calling `GetResultFullPathNameW` with a fixed MAX_PATH buffer
/// returns the same result as the two-call pattern (no truncation expected
/// for workspace files).
#[test]
fn smoke_single_call_max_path_matches_two_call() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    assert!(vp > 0);

    for i in 0..vp {
        // --- Two-call pattern (current implementation) ---
        let two_call_result = results.get_path(i).expect("get_path should succeed");

        // --- Single-call pattern (SDK example style) ---
        let mut buf = vec![0u16; MAX_PATH];
        let returned_len = unsafe {
            ffi::Everything3_GetResultFullPathNameW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                MAX_PATH,
            )
        };

        assert!(returned_len > 0, "single-call should return non-zero for index {}", i);

        // Check for truncation
        let truncated = returned_len == MAX_PATH - 1;
        if truncated {
            eprintln!("  index {}: path was truncated at MAX_PATH, skipping comparison", i);
            continue;
        }

        let single_call_result = String::from_utf16(&buf[..returned_len])
            .expect("valid UTF-16");

        assert_eq!(
            two_call_result, single_call_result,
            "Single-call and two-call should produce identical results for index {}",
            i
        );
    }
    eprintln!("All {} paths match between single-call and two-call patterns", vp);
}

// =========================================================================
// Test 2: bufsize=0 returns correct required size
// =========================================================================

/// Verify that calling with bufsize=0 returns the correct required buffer
/// size (including NULL terminator per docs).
#[test]
fn smoke_bufsize_zero_returns_correct_length() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();

    for i in 0..vp {
        // Call 1: bufsize=0 → should return required size INCLUDING null terminator
        let required_len = unsafe {
            ffi::Everything3_GetResultFullPathNameW(
                results.as_ptr() as *mut _,
                i,
                std::ptr::null_mut(),
                0,
            )
        };

        assert!(
            required_len > 0,
            "bufsize=0 should return required size for index {}",
            i
        );

        // Call 2: use a large buffer to get actual content
        let mut buf = vec![0u16; LONG_PATH_BUF];
        let actual_len = unsafe {
            ffi::Everything3_GetResultFullPathNameW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                LONG_PATH_BUF,
            )
        };

        // Per docs: bufsize=0 returns "required size including NULL terminator"
        // Normal call returns "length excluding NULL terminator"
        // So: required_len should == actual_len + 1
        assert_eq!(
            required_len,
            actual_len + 1,
            "bufsize=0 ({}) should equal actual_len+1 ({}) for index {}",
            required_len,
            actual_len + 1,
            i
        );
    }
    eprintln!("bufsize=0 length check passed for {} results", vp);
}

// =========================================================================
// Test 3: Repeated calls return identical results (stability)
// =========================================================================

/// Verify that calling the same getter multiple times on the same index
/// returns identical results. This rules out any per-call instability
/// in the IPC layer.
#[test]
fn smoke_repeated_calls_are_stable() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count().min(10); // test first 10

    for i in 0..vp {
        let path1 = results.get_path(i).expect("get_path call 1");
        let path2 = results.get_path(i).expect("get_path call 2");
        let path3 = results.get_path(i).expect("get_path call 3");

        assert_eq!(path1, path2, "get_path({}) unstable between call 1 and 2", i);
        assert_eq!(path2, path3, "get_path({}) unstable between call 2 and 3", i);

        // Also test get_name stability
        let name1 = results.get_name(i).expect("get_name call 1");
        let name2 = results.get_name(i).expect("get_name call 2");
        assert_eq!(name1, name2, "get_name({}) unstable", i);

        // And get_extension stability
        let ext1 = results.get_extension(i).expect("get_extension call 1");
        let ext2 = results.get_extension(i).expect("get_extension call 2");
        assert_eq!(ext1, ext2, "get_extension({}) unstable", i);
    }
    eprintln!("Stability check passed for {} results × 3 methods", vp);
}

// =========================================================================
// Test 4: Reusable buffer strategy viability
// =========================================================================

/// Simulate the proposed optimization: reuse a single Vec<u16> buffer
/// across multiple get_path calls. Verify the results are correct.
#[test]
fn smoke_reusable_buffer_produces_correct_results() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let mut reusable_buf: Vec<u16> = Vec::with_capacity(MAX_PATH);

    for i in 0..vp {
        // Strategy: start with MAX_PATH, retry with exact size if truncated
        reusable_buf.resize(MAX_PATH, 0);

        let returned_len = unsafe {
            ffi::Everything3_GetResultFullPathNameW(
                results.as_ptr() as *mut _,
                i,
                reusable_buf.as_mut_ptr(),
                MAX_PATH,
            )
        };

        assert!(returned_len > 0, "should succeed for index {}", i);

        let path_from_reuse = if returned_len == MAX_PATH - 1 {
            // Truncated — fallback to exact-size call
            let required = unsafe {
                ffi::Everything3_GetResultFullPathNameW(
                    results.as_ptr() as *mut _,
                    i,
                    std::ptr::null_mut(),
                    0,
                )
            };
            reusable_buf.resize(required, 0);
            let actual = unsafe {
                ffi::Everything3_GetResultFullPathNameW(
                    results.as_ptr() as *mut _,
                    i,
                    reusable_buf.as_mut_ptr(),
                    required,
                )
            };
            String::from_utf16(&reusable_buf[..actual]).expect("valid UTF-16")
        } else {
            String::from_utf16(&reusable_buf[..returned_len]).expect("valid UTF-16")
        };

        // Compare with the existing two-call implementation
        let expected = results.get_path(i).expect("get_path should succeed");
        assert_eq!(
            path_from_reuse, expected,
            "Reusable buffer result differs from get_path for index {}",
            i
        );
    }
    eprintln!(
        "Reusable buffer strategy validated for {} results (single alloc, {} buf capacity)",
        vp,
        reusable_buf.capacity()
    );
}

// =========================================================================
// Test 5: get_name single-call with fixed buffer
// =========================================================================

/// Same as test 1 but for `GetResultNameW` — file names are typically
/// much shorter than full paths, so MAX_PATH should always suffice.
#[test]
fn smoke_get_name_single_call_works() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let mut buf = vec![0u16; MAX_PATH];

    for i in 0..vp {
        let two_call = results.get_name(i).expect("get_name should succeed");

        let returned_len = unsafe {
            ffi::Everything3_GetResultNameW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                MAX_PATH,
            )
        };

        assert!(returned_len > 0, "single-call get_name should succeed for index {}", i);

        // Names should never truncate at MAX_PATH
        assert!(
            returned_len < MAX_PATH - 1,
            "name truncated for index {} — len={}",
            i,
            returned_len
        );

        let single_call = String::from_utf16(&buf[..returned_len]).expect("valid UTF-16");
        assert_eq!(two_call, single_call, "get_name mismatch for index {}", i);
    }
    eprintln!("get_name single-call validated for {} results", vp);
}

// =========================================================================
// Test 6: get_extension single-call with small fixed buffer
// =========================================================================

/// Extensions are very short (typically 1-10 chars). Verify that even a
/// small fixed buffer (64 chars) works reliably.
#[test]
fn smoke_get_extension_small_buffer_works() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    const EXT_BUF: usize = 64; // More than enough for any extension
    let vp = results.viewport_count();
    let mut buf = vec![0u16; EXT_BUF];

    for i in 0..vp {
        let two_call = results.get_extension(i).expect("get_extension should succeed");

        // Reset buffer
        buf.iter_mut().for_each(|x| *x = 0);

        let returned_len = unsafe {
            ffi::Everything3_GetResultExtensionW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                EXT_BUF,
            )
        };

        if returned_len == 0 && two_call.is_empty() {
            continue; // Both agree there's no extension
        }

        let single_call = String::from_utf16(&buf[..returned_len]).expect("valid UTF-16");
        assert_eq!(
            two_call, single_call,
            "get_extension mismatch for index {}",
            i
        );
    }
    eprintln!("get_extension small-buffer validated for {} results", vp);
}

// =========================================================================
// Test 7: Truncation detection reliability
// =========================================================================

/// Deliberately use a very small buffer (10 chars) and verify that the
/// SDK's truncation detection works as documented:
/// "If the output is truncated, the returned length will be equal to
///  bufsize - 1"
#[test]
fn smoke_truncation_detection_works() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    const TINY_BUF: usize = 10;
    let vp = results.viewport_count();
    let mut buf = vec![0u16; TINY_BUF];
    let mut truncated_count = 0;
    let mut non_truncated_count = 0;

    for i in 0..vp {
        buf.iter_mut().for_each(|x| *x = 0);

        let returned_len = unsafe {
            ffi::Everything3_GetResultFullPathNameW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                TINY_BUF,
            )
        };

        if returned_len == TINY_BUF - 1 {
            // Truncated — verify the full path is actually longer
            let full_path = results.get_path(i).expect("get_path should work");
            assert!(
                full_path.len() >= TINY_BUF,
                "path was flagged as truncated but full path '{}' fits in {} chars",
                full_path,
                TINY_BUF
            );
            truncated_count += 1;
        } else {
            // Not truncated — path fits in tiny buffer
            non_truncated_count += 1;
        }
    }

    // With workspace .rs files having paths like "D:\mcp-servers\...\src\*.rs",
    // we expect all paths to be > 10 chars, hence truncated
    eprintln!(
        "Truncation detection: {} truncated, {} fit in {} chars",
        truncated_count, non_truncated_count, TINY_BUF
    );
    assert!(
        truncated_count > 0,
        "Expected at least some paths to be truncated with bufsize={}",
        TINY_BUF
    );
}

// =========================================================================
// Test 8: bufsize=0 with get_name and get_extension consistency
// =========================================================================

/// Verify that the bufsize=0 pattern is consistent across all three string
/// retrieval APIs, not just GetResultFullPathNameW.
#[test]
fn smoke_bufsize_zero_consistent_across_apis() {
    let (_client, _state, results) = match setup_search() {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count().min(10);

    for i in 0..vp {
        // GetResultNameW: bufsize=0
        let name_required = unsafe {
            ffi::Everything3_GetResultNameW(
                results.as_ptr() as *mut _,
                i,
                std::ptr::null_mut(),
                0,
            )
        };

        let mut buf = vec![0u16; LONG_PATH_BUF];
        let name_actual = unsafe {
            ffi::Everything3_GetResultNameW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                LONG_PATH_BUF,
            )
        };

        if name_required > 0 {
            assert_eq!(
                name_required,
                name_actual + 1,
                "GetResultNameW: bufsize=0 ({}) != actual+1 ({}) for index {}",
                name_required,
                name_actual + 1,
                i
            );
        }

        // GetResultExtensionW: bufsize=0
        let ext_required = unsafe {
            ffi::Everything3_GetResultExtensionW(
                results.as_ptr() as *mut _,
                i,
                std::ptr::null_mut(),
                0,
            )
        };

        let ext_actual = unsafe {
            ffi::Everything3_GetResultExtensionW(
                results.as_ptr() as *mut _,
                i,
                buf.as_mut_ptr(),
                LONG_PATH_BUF,
            )
        };

        if ext_required > 0 {
            assert_eq!(
                ext_required,
                ext_actual + 1,
                "GetResultExtensionW: bufsize=0 ({}) != actual+1 ({}) for index {}",
                ext_required,
                ext_actual + 1,
                i
            );
        }
    }
    eprintln!("bufsize=0 consistency across all 3 APIs verified for {} results", vp);
}
