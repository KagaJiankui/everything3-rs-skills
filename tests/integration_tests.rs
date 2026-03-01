//! Comprehensive tests for everything-mcp-rs
//!
//! ## Test categories
//!
//! 1. **Unit tests** – no Everything process needed (cache logic, pure helpers).
//! 2. **SDK unit tests** – Exercise `SearchState` creation / configuration
//!    (DLL must be loadable but no IPC connection is used).
//! 3. **Integration tests** – require a live Everything 1.5a instance.
//!    Skipped automatically when Everything is not running.
//!
//! The integration tests use workspace files under `src/` as a small
//! (16-64 file) test dataset and cross-validate file properties against
//! the Windows system API (`GetFileAttributesExW`).

// =========================================================================
// Imports
// =========================================================================

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use everything_mcp_rs::{
    cache::{format_size, snapshot_limit, CacheOptions, ResultCache},
    search::SearchState,
};

// =========================================================================
// Helpers
// =========================================================================

use std::path::PathBuf;

/// Workspace root (compile-time).
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Try to connect to Everything; returns `None` when unavailable.
fn try_connect() -> Option<everything_mcp_rs::EverythingClient> {
    everything_mcp_rs::EverythingClient::connect().ok()
}

/// Windows-API file info for cross-validation.
#[cfg(windows)]
#[derive(Debug)]
struct WinFileInfo {
    size: u64,
    date_created: u64,   // FILETIME as u64
    date_modified: u64,  // FILETIME as u64
    attributes: u32,
}

#[cfg(windows)]
fn win_file_info(path: &Path) -> Option<WinFileInfo> {
    use std::os::windows::ffi::OsStrExt;
    use std::mem::MaybeUninit;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct FILETIME {
        dwLowDateTime: u32,
        dwHighDateTime: u32,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    struct WIN32_FILE_ATTRIBUTE_DATA {
        dwFileAttributes: u32,
        ftCreationTime: FILETIME,
        ftLastAccessTime: FILETIME,
        ftLastWriteTime: FILETIME,
        nFileSizeHigh: u32,
        nFileSizeLow: u32,
    }

    const GET_FILEEX_INFO_STANDARD: i32 = 0;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileAttributesExW(
            lpFileName: *const u16,
            fInfoLevelId: i32,
            lpFileInformation: *mut WIN32_FILE_ATTRIBUTE_DATA,
        ) -> i32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut info = MaybeUninit::<WIN32_FILE_ATTRIBUTE_DATA>::uninit();

    unsafe {
        if GetFileAttributesExW(wide.as_ptr(), GET_FILEEX_INFO_STANDARD, info.as_mut_ptr()) == 0 {
            return None;
        }
        let info = info.assume_init();
        let ft_to_u64 = |ft: &FILETIME| ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;

        Some(WinFileInfo {
            size: ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64,
            date_created: ft_to_u64(&info.ftCreationTime),
            date_modified: ft_to_u64(&info.ftLastWriteTime),
            attributes: info.dwFileAttributes,
        })
    }
}

// =========================================================================
// 1. Unit tests – cache logic
// =========================================================================

mod cache_tests {
    use super::*;

    // ── snapshot_limit ──

    #[test]
    fn snapshot_limit_none_means_all() {
        assert_eq!(snapshot_limit(None), usize::MAX);
    }

    #[test]
    fn snapshot_limit_zero() {
        assert_eq!(snapshot_limit(Some(0)), 100);
    }

    #[test]
    fn snapshot_limit_1_through_9() {
        let expected = [200, 400, 800, 1600, 3200, 6400, 12800, 25600, 51200];
        for (i, &exp) in expected.iter().enumerate() {
            assert_eq!(
                snapshot_limit(Some((i + 1) as u32)),
                exp,
                "snapshot_limit(Some({})) should be {}",
                i + 1,
                exp
            );
        }
    }

    #[test]
    fn snapshot_limit_clamps_above_9() {
        assert_eq!(snapshot_limit(Some(10)), 51200);
        assert_eq!(snapshot_limit(Some(255)), 51200);
    }

    // ── CacheOptions ──

    #[test]
    fn cache_options_default_caches_all() {
        let opts = CacheOptions::default();
        assert_eq!(opts.max_results, usize::MAX);
        assert!(opts.batch_size > 0);
    }

    #[test]
    fn cache_options_from_snapshot_none() {
        let opts = CacheOptions::from_snapshot(None);
        assert_eq!(opts.max_results, usize::MAX);
    }

    #[test]
    fn cache_options_from_snapshot_levels() {
        for level in 0..=9u32 {
            let opts = CacheOptions::from_snapshot(Some(level));
            assert_eq!(opts.max_results, snapshot_limit(Some(level)));
        }
    }

    // ── format_size ──

    #[test]
    fn format_size_bytes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1), "1 B");
        assert_eq!(format_size(1023), "1023 B");
    }

    #[test]
    fn format_size_kb() {
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1536), "1.50 KB");
    }

    #[test]
    fn format_size_mb() {
        assert_eq!(format_size(1024 * 1024), "1.00 MB");
        assert_eq!(format_size(5 * 1024 * 1024 + 512 * 1024), "5.50 MB");
    }

    #[test]
    fn format_size_gb() {
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_size(10 * 1024 * 1024 * 1024), "10.00 GB");
    }

    #[test]
    fn format_size_large() {
        // 1 TB displayed in GB
        let tb = 1024u64 * 1024 * 1024 * 1024;
        assert_eq!(format_size(tb), "1024.00 GB");
    }

    // ── ResultCache I/O ──

    #[test]
    fn cache_create_and_finish() {
        let cache = ResultCache::new().unwrap();
        let path = cache.finish().unwrap();
        assert!(path.exists());
        fs::remove_file(path).ok();
    }

    #[test]
    fn cache_write_items_counted() {
        let mut cache = ResultCache::new().unwrap();
        cache.write_header("test").unwrap();
        cache.write_item(false, "a.txt", 100).unwrap();
        cache.write_item(true, "b_dir", 0).unwrap();
        cache.write_item(false, "c.rs", 9999).unwrap();
        assert_eq!(cache.item_count(), 3);
        cache.write_footer(2, 1).unwrap();
        let path = cache.finish().unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("a.txt"));
        assert!(content.contains("b_dir"));
        assert!(content.contains("c.rs"));
        assert!(content.contains("3 cached"));
        fs::remove_file(path).ok();
    }

    #[test]
    fn cache_header_and_footer_format() {
        let mut cache = ResultCache::new().unwrap();
        cache.write_header("My Search").unwrap();
        cache.write_footer(10, 5).unwrap();
        let path = cache.finish().unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("My Search"));
        assert!(content.contains("10 files"));
        assert!(content.contains("5 folders"));
        fs::remove_file(path).ok();
    }

    #[test]
    fn cache_dir_item_no_size() {
        let mut cache = ResultCache::new().unwrap();
        cache.write_item(true, "D:\\folder", 0).unwrap();
        let path = cache.finish().unwrap();
        let content = fs::read_to_string(&path).unwrap();
        // Folder items should use <DIR> indicator and no size suffix
        assert!(content.contains("<DIR>"));
        assert!(content.contains("D:\\folder"));
        fs::remove_file(path).ok();
    }

    #[test]
    fn cache_file_item_with_size() {
        let mut cache = ResultCache::new().unwrap();
        cache.write_item(false, "C:\\readme.md", 2048).unwrap();
        let path = cache.finish().unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("readme.md"));
        assert!(content.contains("2.00 KB")); // format_size(2048)
        fs::remove_file(path).ok();
    }

    #[test]
    fn cache_path_persists_after_finish() {
        let cache = ResultCache::new().unwrap();
        let path = cache.path().clone();
        let finished_path = cache.finish().unwrap();
        assert_eq!(path, finished_path);
        fs::remove_file(finished_path).ok();
    }
}

// =========================================================================
// 2. SDK unit tests – SearchState configuration
// =========================================================================

mod search_state_tests {
    use super::*;

    #[test]
    fn create_search_state() {
        let state = SearchState::new();
        assert!(state.is_ok(), "SearchState::new() should succeed");
    }

    #[test]
    fn set_text() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_text("hello").is_ok());
    }

    #[test]
    fn set_text_unicode() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_text("你好世界").is_ok());
    }

    #[test]
    fn set_regex() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_regex(true).is_ok());
        assert!(state.set_regex(false).is_ok());
    }

    #[test]
    fn set_match_case() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_match_case(true).is_ok());
        assert!(state.set_match_case(false).is_ok());
    }

    #[test]
    fn set_match_whole_words() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_match_whole_words(true).is_ok());
        assert!(state.set_match_whole_words(false).is_ok());
    }

    #[test]
    fn set_match_path() {
        let mut state = SearchState::new().unwrap();
        assert!(state.set_match_path(true).is_ok());
        assert!(state.set_match_path(false).is_ok());
    }

    #[test]
    fn set_viewport() {
        let mut state = SearchState::new().unwrap();
        // NOTE: set_viewport_count/set_viewport_offset may return Err on some
        // SDK builds depending on internal state.  Production code uses
        // `let _ =` to ignore this.  We just verify it doesn't panic.
        let _ = state.set_viewport_count(100);
        let _ = state.set_viewport_offset(50);
    }

    #[test]
    fn set_sort() {
        let mut state = SearchState::new().unwrap();
        assert!(state
            .set_sort(everything_mcp_rs::property_ids::NAME, true)
            .is_ok());
        assert!(state
            .set_sort(everything_mcp_rs::property_ids::SIZE, false)
            .is_ok());
    }

    #[test]
    fn add_and_clear_sorts() {
        let mut state = SearchState::new().unwrap();
        let _ = state.set_sort(everything_mcp_rs::property_ids::NAME, true);
        assert!(state
            .add_sort(everything_mcp_rs::property_ids::SIZE, false)
            .is_ok());
        assert!(state.clear_sorts().is_ok());
    }

    #[test]
    fn add_property_request() {
        let mut state = SearchState::new().unwrap();
        // Re-adding should be harmless
        assert!(state
            .add_property_request(everything_mcp_rs::property_ids::SIZE)
            .is_ok());
    }

    #[test]
    fn set_folders_first() {
        let mut state = SearchState::new().unwrap();
        assert!(state
            .set_folders_first(everything_mcp_rs::ffi::folders_first::ASCENDING)
            .is_ok());
        assert!(state
            .set_folders_first(everything_mcp_rs::ffi::folders_first::DESCENDING)
            .is_ok());
    }

    #[test]
    fn default_impl() {
        // SearchState implements Default via new()
        let _state: SearchState = SearchState::default();
    }
}

// =========================================================================
// 3. Integration tests – require a live Everything 1.5a instance
// =========================================================================

/// Helper: search for files under `src/` in the workspace using Everything.
/// Returns (client, search_state, results).
fn search_workspace_src(
    limit: usize,
) -> Option<(
    everything_mcp_rs::EverythingClient,
    SearchState,
    everything_mcp_rs::search::ResultList,
)> {
    use everything_mcp_rs::search::search;

    let client = try_connect()?;
    let mut state = SearchState::new().ok()?;

    // Use path-match regex targeting the workspace src/ folder, limit to .rs files
    let root = workspace_root();
    let src_dir = root.join("src");
    let query = format!(
        "\"{}\" ext:rs;h;c;toml;txt;md;json",
        src_dir.display()
    );
    state.set_text(&query).ok()?;
    state.set_match_path(true).ok()?;
    state.set_viewport_count(limit).ok()?;

    let results = search(&client, &state).ok()?;
    if results.count() == 0 {
        return None;
    }
    Some((client, state, results))
}

// ── File property tests ──

/// Verify that file sizes returned by Everything are not the error sentinel.
#[test]
fn integration_file_size_not_sentinel() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    assert!(vp > 0, "should have results");

    let mut checked = 0;
    for i in 0..vp {
        if !results.is_folder(i) {
            let size = results.get_size(i);
            assert!(
                size.is_some(),
                "get_size({}) should not be None (u64::MAX sentinel)",
                i,
            );
            let sz = size.unwrap();
            // Source files should be < 1 GB
            assert!(
                sz < 1024 * 1024 * 1024,
                "size {} for index {} is suspiciously large",
                sz,
                i,
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "should have checked at least one file");
    eprintln!("Checked {} file sizes – all valid.", checked);
}

/// Verify that date_modified values are plausible FILETIME values.
#[test]
fn integration_file_dates_valid() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    // Year 2000 as FILETIME: roughly 125911584000000000
    const FT_YEAR_2000: u64 = 125_911_584_000_000_000;
    // Year 2100 as FILETIME: roughly 157_766_016_000_000_000
    const FT_YEAR_2100: u64 = 157_766_016_000_000_000;

    let vp = results.viewport_count();
    let mut checked = 0;
    for i in 0..vp {
        if let Some(dm) = results.get_date_modified(i) {
            assert!(
                dm > FT_YEAR_2000 && dm < FT_YEAR_2100,
                "date_modified({}) = {} is outside 2000-2100 range",
                i,
                dm,
            );
            checked += 1;
        }

        if let Some(dc) = results.get_date_created(i) {
            assert!(
                dc > FT_YEAR_2000 && dc < FT_YEAR_2100,
                "date_created({}) = {} is outside 2000-2100 range",
                i,
                dc,
            );
        }
    }
    assert!(checked > 0, "should have checked at least one date");
    eprintln!("Checked {} dates – all plausible.", checked);
}

/// Verify that file attributes are non-zero and plausible flags.
#[test]
fn integration_file_attributes_valid() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

    let vp = results.viewport_count();
    for i in 0..vp {
        let attrs = results.get_attributes(i);
        assert!(attrs.is_some(), "get_attributes({}) should not be None", i);
        let a = attrs.unwrap();

        let is_folder = results.is_folder(i);
        if is_folder {
            assert!(
                a & FILE_ATTRIBUTE_DIRECTORY != 0,
                "folder result {} should have DIRECTORY attr (attrs=0x{:08X})",
                i,
                a,
            );
        } else {
            // Files usually don't have DIRECTORY flag
            assert!(
                a & FILE_ATTRIBUTE_DIRECTORY == 0,
                "file result {} should NOT have DIRECTORY attr (attrs=0x{:08X})",
                i,
                a,
            );
        }
    }
    eprintln!("Checked {} attribute values.", vp);
}

/// Cross-validate Everything properties against `GetFileAttributesExW`.
#[cfg(windows)]
#[test]
fn integration_properties_match_system_api() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let mut matched = 0;

    for i in 0..vp {
        let path_str = match results.get_path(i) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let path = Path::new(&path_str);
        if !path.exists() {
            continue;
        }

        let win = match win_file_info(path) {
            Some(w) => w,
            None => continue,
        };

        // Size (files only)
        if !results.is_folder(i) {
            let ev_size = results.get_size(i).unwrap_or(u64::MAX);
            assert_eq!(
                ev_size, win.size,
                "[{}] size mismatch: Everything={} vs Win32={}",
                path_str, ev_size, win.size,
            );
        }

        // Attributes
        let ev_attrs = results.get_attributes(i).unwrap_or(0);
        assert_eq!(
            ev_attrs, win.attributes,
            "[{}] attributes mismatch: Everything=0x{:08X} vs Win32=0x{:08X}",
            path_str, ev_attrs, win.attributes,
        );

        // Date modified – allow 2-second tolerance (FAT precision)
        let ev_dm = results.get_date_modified(i).unwrap_or(0);
        let diff_dm = (ev_dm as i64 - win.date_modified as i64).unsigned_abs();
        assert!(
            diff_dm <= 20_000_000, // 2 seconds in 100ns units
            "[{}] date_modified diff too large: Everything={} vs Win32={} (diff={})",
            path_str,
            ev_dm,
            win.date_modified,
            diff_dm,
        );

        // Date created – same tolerance
        let ev_dc = results.get_date_created(i).unwrap_or(0);
        let diff_dc = (ev_dc as i64 - win.date_created as i64).unsigned_abs();
        assert!(
            diff_dc <= 20_000_000,
            "[{}] date_created diff too large: Everything={} vs Win32={} (diff={})",
            path_str,
            ev_dc,
            win.date_created,
            diff_dc,
        );

        matched += 1;
    }

    assert!(
        matched >= 3,
        "expected to cross-validate at least 3 files, matched={}",
        matched,
    );
    eprintln!(
        "Cross-validated {} files against Win32 API – all match.",
        matched
    );
}

/// Verify that paths returned by Everything contain valid file names that exist.
#[test]
fn integration_paths_exist() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let mut found = 0;
    for i in 0..vp {
        let path_str = match results.get_path(i) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let path = Path::new(&path_str);
        assert!(
            path.exists(),
            "path at index {} should exist: {}",
            i,
            path_str,
        );
        found += 1;
    }
    assert!(found > 0, "should have verified at least one path");
    eprintln!("Verified {} paths exist on disk.", found);
}

/// Verify `get_name()` and `get_extension()` are consistent with `get_path()`.
#[test]
fn integration_name_extension_consistency() {
    let (_client, _state, results) = match search_workspace_src(32) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    for i in 0..vp {
        let full_path = match results.get_path(i) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let name = match results.get_name(i) {
            Ok(n) => n,
            Err(_) => continue,
        };
        let ext = results.get_extension(i).unwrap_or_default();

        // The full path should end with the name
        assert!(
            full_path.ends_with(&name),
            "full path '{}' should end with name '{}'",
            full_path,
            name,
        );

        // For files with extension, name should contain the extension
        if !ext.is_empty() && !results.is_folder(i) {
            assert!(
                name.ends_with(&format!(".{}", ext)),
                "name '{}' should end with '.{}'",
                name,
                ext,
            );
        }
    }
}

// ── Advanced search tests ──

/// Helper that performs a search and returns results.
fn do_search(
    query: &str,
    setup: impl FnOnce(&mut SearchState),
) -> Option<(
    everything_mcp_rs::EverythingClient,
    SearchState,
    everything_mcp_rs::search::ResultList,
)> {
    use everything_mcp_rs::search::search;

    let client = try_connect()?;
    let mut state = SearchState::new().ok()?;
    state.set_text(query).ok()?;
    setup(&mut state);
    state.set_viewport_count(64).ok()?;
    let results = search(&client, &state).ok()?;
    Some((client, state, results))
}

/// Test sorting by name ascending – results should be in alphabetical order.
#[test]
fn integration_sort_by_name_asc() {
    let root = workspace_root();
    let query = format!("\"{}\" ext:rs", root.join("src").display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_sort(everything_mcp_rs::property_ids::NAME, true).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    if vp < 2 {
        return;
    }

    let names: Vec<String> = (0..vp)
        .filter_map(|i| results.get_name(i).ok())
        .collect();

    for w in names.windows(2) {
        assert!(
            w[0].to_lowercase() <= w[1].to_lowercase(),
            "name sort ascending violated: '{}' > '{}'",
            w[0],
            w[1],
        );
    }
    eprintln!("Sort by name ASC verified for {} results.", names.len());
}

/// Test sorting by size descending – larger files first.
#[test]
fn integration_sort_by_size_desc() {
    let root = workspace_root();
    let query = format!("\"{}\" ext:rs", root.join("src").display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_sort(everything_mcp_rs::property_ids::SIZE, false).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let sizes: Vec<u64> = (0..vp)
        .filter(|&i| !results.is_folder(i))
        .filter_map(|i| results.get_size(i))
        .collect();

    if sizes.len() < 2 {
        return;
    }

    for w in sizes.windows(2) {
        assert!(
            w[0] >= w[1],
            "size sort descending violated: {} < {}",
            w[0],
            w[1],
        );
    }
    eprintln!("Sort by size DESC verified for {} files.", sizes.len());
}

/// Test sorting by date_modified descending.
#[test]
fn integration_sort_by_date_modified_desc() {
    let root = workspace_root();
    let query = format!("\"{}\" ext:rs", root.join("src").display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_sort(everything_mcp_rs::property_ids::DATE_MODIFIED, false)
            .ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let dates: Vec<u64> = (0..vp)
        .filter_map(|i| results.get_date_modified(i))
        .collect();

    if dates.len() < 2 {
        return;
    }

    for w in dates.windows(2) {
        assert!(
            w[0] >= w[1],
            "date_modified sort descending violated: {} < {}",
            w[0],
            w[1],
        );
    }
    eprintln!(
        "Sort by date_modified DESC verified for {} results.",
        dates.len()
    );
}

/// Test regex search mode.
#[test]
fn integration_regex_search() {
    // Regex: files matching "lib.rs" exactly
    let root = workspace_root();
    let query = format!("\"{}\" ^lib\\.rs$", root.join("src").display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_regex(true).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let count = results.count();
    assert!(
        count > 0,
        "regex search for 'lib.rs' should find at least 1 result"
    );

    for i in 0..results.viewport_count() {
        let name = results.get_name(i).unwrap_or_default();
        assert_eq!(
            name, "lib.rs",
            "regex '^lib\\.rs$' should only match 'lib.rs', got '{}'",
            name,
        );
    }
    eprintln!("Regex search matched {} result(s).", count);
}

/// Test case-sensitive search.
#[test]
fn integration_case_sensitive_search() {
    let root = workspace_root();
    // case-sensitive: "Cargo" should match "Cargo.toml" but not "cargo.toml"
    let query = format!("\"{}\" Cargo", root.display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_match_case(true).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    for i in 0..results.viewport_count() {
        let path = results.get_path(i).unwrap_or_default();
        // Every returned path must contain "Cargo" (exact case)
        let name = results.get_name(i).unwrap_or_default();
        assert!(
            name.contains("Cargo") || path.contains("Cargo"),
            "case-sensitive search should only match 'Cargo': got path='{}'",
            path,
        );
    }
    eprintln!(
        "Case-sensitive search returned {} matches.",
        results.count()
    );
}

/// Test viewport pagination: offset + count produce correct windows.
#[test]
fn integration_viewport_pagination() {
    let root = workspace_root();
    let query = format!("\"{}\"", root.join("src").display());

    // First page: offset=0, count=4
    let (client, mut state, first_page) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_sort(everything_mcp_rs::property_ids::NAME, true).ok();
        s.set_viewport_count(4).ok();
        s.set_viewport_offset(0).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let total_count = first_page.count();
    if total_count < 8 {
        eprintln!("SKIP: not enough results for pagination test");
        return;
    }

    let first_names: Vec<String> = (0..first_page.viewport_count())
        .filter_map(|i| first_page.get_name(i).ok())
        .collect();

    assert_eq!(first_names.len(), 4, "first page should have 4 results");

    // Second page: offset=4, count=4
    state.set_viewport_offset(4).ok();
    state.set_viewport_count(4).ok();
    let second_page =
        everything_mcp_rs::search::get_results(&client, &state).unwrap();

    let second_names: Vec<String> = (0..second_page.viewport_count())
        .filter_map(|i| second_page.get_name(i).ok())
        .collect();

    assert_eq!(second_names.len(), 4, "second page should have 4 results");

    // Pages should not overlap
    let first_set: HashSet<&str> = first_names.iter().map(|s| s.as_str()).collect();
    let second_set: HashSet<&str> = second_names.iter().map(|s| s.as_str()).collect();
    let overlap: HashSet<&&str> = first_set.intersection(&second_set).collect();
    assert!(
        overlap.is_empty(),
        "pages should not overlap: got {:?}",
        overlap,
    );

    eprintln!(
        "Pagination: page1={:?}, page2={:?}",
        first_names, second_names
    );
}

/// Test that folders_first puts directories before files in ascending sort.
#[test]
fn integration_folders_first() {
    let root = workspace_root();
    let query = format!("\"{}\"", root.join("src").display());

    let (_c, _s, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_sort(everything_mcp_rs::property_ids::NAME, true).ok();
        s.set_folders_first(everything_mcp_rs::ffi::folders_first::ASCENDING)
            .ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let vp = results.viewport_count();
    let mut seen_file = false;

    for i in 0..vp {
        let is_folder = results.is_folder(i);
        if !is_folder {
            seen_file = true;
        }
        if seen_file && is_folder {
            let name = results.get_name(i).unwrap_or_default();
            panic!(
                "folders_first ASCENDING violated: folder '{}' appeared after a file at index {}",
                name, i,
            );
        }
    }
    eprintln!("Folders-first verified for {} results.", vp);
}

/// Test whole-word matching.
#[test]
fn integration_whole_word_search() {
    let root = workspace_root();
    // "mod" is a whole word in mod.rs but also appears as substring in "modified", "module" etc.
    let query = format!("\"{}\" mod", root.join("src").display());

    let (_, _, results_whole) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_match_whole_words(true).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let (_, _, results_partial) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_match_whole_words(false).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    // Whole-word match should return ≤ partial match count
    assert!(
        results_whole.count() <= results_partial.count(),
        "whole-word count ({}) should be <= partial count ({})",
        results_whole.count(),
        results_partial.count(),
    );
    eprintln!(
        "whole_word={}, partial={}",
        results_whole.count(),
        results_partial.count()
    );
}

// ── Paginated cache integration test ──

/// Test that `write_paginated_cache` produces a file with the expected content.
#[test]
fn integration_paginated_cache() {
    use everything_mcp_rs::cache::write_paginated_cache;

    let root = workspace_root();
    let query = format!("\"{}\" ext:rs", root.join("src").display());

    let (client, mut state, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        // Small viewport to force pagination
        s.set_viewport_count(4).ok();
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let total = results.count();
    if total == 0 {
        eprintln!("SKIP: no results for cache test");
        return;
    }

    // Cache with snapshot level 0 = 100 results maximum
    let opts = CacheOptions::from_snapshot(Some(0));
    let (path, items_written) =
        write_paginated_cache(&client, &mut state, &results, "test_query", &opts)
            .expect("write_paginated_cache should succeed");

    // items_written should be min(total, 100)
    let expected = total.min(100);
    assert_eq!(
        items_written, expected,
        "expected {} cached items but got {}",
        expected, items_written,
    );

    // File should exist and contain content
    let content = fs::read_to_string(&path).unwrap();
    assert!(content.contains("test_query"));
    assert!(content.contains("cached"));

    eprintln!(
        "Paginated cache test: total={}, written={}, file={}",
        total,
        items_written,
        path.display()
    );
    fs::remove_file(path).ok();
}

/// Test that full cache (no snapshot limit) writes all results.
#[test]
fn integration_full_cache() {
    use everything_mcp_rs::cache::write_paginated_cache;

    let root = workspace_root();
    let query = format!("\"{}\" ext:rs", root.join("src").display());

    let (client, mut state, results) = match do_search(&query, |s| {
        s.set_match_path(true).ok();
        s.set_viewport_count(4).ok(); // small viewport to force pagination
    }) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let total = results.count();
    if total == 0 {
        return;
    }

    // Default = cache ALL
    let opts = CacheOptions::from_snapshot(None);
    let (path, items_written) =
        write_paginated_cache(&client, &mut state, &results, "full_test", &opts)
            .expect("write_paginated_cache should succeed");

    // All results should be written
    assert_eq!(
        items_written, total,
        "full cache should write all {} results, got {}",
        total, items_written,
    );

    fs::remove_file(path).ok();
    eprintln!("Full cache: wrote all {} results.", items_written);
}

/// Test ResultItem iterator yields correct data.
#[test]
fn integration_result_iterator() {
    let (_c, _s, results) = match search_workspace_src(16) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    let items: Vec<_> = results.iter().collect::<Vec<_>>();
    assert!(!items.is_empty(), "iterator should yield results");

    for item_result in &items {
        let item = item_result.as_ref().unwrap();
        assert!(!item.path.is_empty(), "path should not be empty");
        // size was unwrap_or(0) in iterator, so 0 is valid for folders
    }
    eprintln!("Iterator yielded {} items.", items.len());
}

/// Verify that a search scoped to the workspace returns expected files.
#[test]
fn integration_workspace_files_found() {
    let (_client, _state, results) = match search_workspace_src(64) {
        Some(v) => v,
        None => {
            eprintln!("SKIP: Everything not available");
            return;
        }
    };

    // Collect names from Everything
    let vp = results.viewport_count();
    let everything_names: HashSet<String> = (0..vp)
        .filter_map(|i| results.get_name(i).ok())
        .collect();

    // Known files that must exist in the workspace src/
    let must_exist = [
        "lib.rs",
        "search.rs",
        "cache.rs",
        "client.rs",
        "error.rs",
    ];

    for expected in &must_exist {
        assert!(
            everything_names.contains(*expected),
            "expected '{}' in Everything results, got: {:?}",
            expected,
            everything_names,
        );
    }
    eprintln!(
        "Found all expected files. Total: {} unique names.",
        everything_names.len()
    );
}