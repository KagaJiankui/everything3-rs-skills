//! Disk cache module for storing search results.
//!
//! Supports complete result caching with paginated fetching, and snapshot
//! mode that limits how many results are persisted.
//!
//! ## Snapshot levels
//!
//! | Flag    | Max cached results |
//! |---------|--------------------|
//! | (none)  | **all**            |
//! | `-n`    | 100                |
//! | `-n1`   | 200                |
//! | `-n2`   | 400                |
//! | …       | 100 × 2^n         |
//! | `-n9`   | 51 200             |

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use tempfile::Builder;

use crate::search::{get_results, ResultList, SearchState};
use crate::EverythingClient;

// ────────────────────────────────────────────────────────────────
// Snapshot limit helpers
// ────────────────────────────────────────────────────────────────

/// Base number of results for snapshot mode.
const SNAPSHOT_BASE: usize = 100;

/// Default batch size for paginated fetching.
const FETCH_BATCH_SIZE: usize = 10_000;

/// Compute the maximum number of results to cache given a snapshot level.
///
/// * `None`    → cache **all** results (returns `usize::MAX`).
/// * `Some(0)` → 100
/// * `Some(n)` → `100 × 2^n`   (n = 1..9)
pub fn snapshot_limit(level: Option<u32>) -> usize {
    match level {
        None => usize::MAX, // cache everything
        Some(n) => {
            let n = n.min(9) as u32;
            SNAPSHOT_BASE * (1usize << n)
        }
    }
}

// ────────────────────────────────────────────────────────────────
// ResultCache writer
// ────────────────────────────────────────────────────────────────

/// Result cache writer for writing search results to disk.
pub struct ResultCache {
    file: BufWriter<File>,
    path: PathBuf,
    item_count: usize,
}

impl ResultCache {
    /// Create a new result cache in the system temp directory.
    pub fn new() -> io::Result<Self> {
        let temp_file = Builder::new()
            .prefix("everything_search_")
            .suffix(".txt")
            .tempfile()?;

        let (file, path) = temp_file.keep()?;

        Ok(Self {
            file: BufWriter::new(file),
            path,
            item_count: 0,
        })
    }

    /// Get the path to the cache file.
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Get the number of items written so far.
    pub fn item_count(&self) -> usize {
        self.item_count
    }

    /// Write a header line to the cache.
    pub fn write_header(&mut self, header: &str) -> io::Result<()> {
        writeln!(self.file, "{}", header)?;
        writeln!(self.file, "{}", "=".repeat(header.len()))?;
        Ok(())
    }

    /// Write a single result item.
    pub fn write_item(&mut self, is_folder: bool, path: &str, size: u64) -> io::Result<()> {
        if is_folder {
            self.file.write_all(b"<DIR> ")?;
        } else {
            self.file.write_all(b"      ")?;
        }
        self.file.write_all(path.as_bytes())?;
        if !is_folder {
            self.file.write_all(b" (")?;
            write_size(&mut self.file, size)?;
            self.file.write_all(b")")?;
        }
        self.file.write_all(b"\n")?;
        self.item_count += 1;
        Ok(())
    }

    /// Write a footer with summary.
    pub fn write_footer(&mut self, total_files: usize, total_folders: usize) -> io::Result<()> {
        writeln!(self.file)?;
        writeln!(self.file, "{}", "-".repeat(60))?;
        writeln!(
            self.file,
            "Summary: {} files, {} folders ({} cached)",
            total_files, total_folders, self.item_count
        )?;
        Ok(())
    }

    /// Finish writing and return the path to the cache file.
    pub fn finish(mut self) -> io::Result<PathBuf> {
        self.file.flush()?;
        Ok(self.path)
    }
}

// ────────────────────────────────────────────────────────────────
// Paginated cache writing
// ────────────────────────────────────────────────────────────────

/// Options controlling how many results to cache.
#[derive(Debug, Clone)]
pub struct CacheOptions {
    /// Maximum results to write (use `snapshot_limit()` to compute).
    pub max_results: usize,
    /// Batch size for viewport pagination.
    pub batch_size: usize,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            max_results: usize::MAX,
            batch_size: FETCH_BATCH_SIZE,
        }
    }
}

impl CacheOptions {
    /// Create options from a snapshot level.
    pub fn from_snapshot(level: Option<u32>) -> Self {
        Self {
            max_results: snapshot_limit(level),
            ..Default::default()
        }
    }
}

/// Write search results to a cache file, paginating through the full result
/// set as needed.
///
/// Returns `(cache_path, items_written)` on success.
pub fn write_paginated_cache(
    client: &EverythingClient,
    search_state: &mut SearchState,
    initial_results: &ResultList,
    query: &str,
    opts: &CacheOptions,
) -> std::result::Result<(PathBuf, usize), CacheError> {
    let total_count = initial_results.count();
    let to_cache = total_count.min(opts.max_results);

    let mut cache = ResultCache::new().map_err(CacheError::Io)?;
    cache
        .write_header(&format!(
            "Search Results: {} ({} of {} total)",
            query, to_cache, total_count
        ))
        .map_err(CacheError::Io)?;

    // ── Write the first batch (already fetched) ──
    let first_vp = initial_results.viewport_count();
    let first_batch = first_vp.min(to_cache);
    write_result_items(&mut cache, initial_results, first_batch).map_err(CacheError::Io)?;

    let mut written = first_batch;

    // ── Paginate remaining batches ──
    if written < to_cache {
        let batch_size = opts.batch_size;
        let mut offset = first_vp;

        while written < to_cache {
            let remaining = to_cache - written;
            let this_batch = remaining.min(batch_size);

            // NOTE: The SDK viewport setters do not return Result;
            // the SDK always returns FALSE for these but they work correctly
            // (see docs/undocumented_behaviors.md §1).
            search_state.set_viewport_offset(offset);
            search_state.set_viewport_count(this_batch);

            // get_results may return NULL when the viewport is beyond
            // the result set.  Treat this as "no more results", not a
            // fatal error, unless GetLastError indicates a real problem.
            let page = match get_results(client, search_state) {
                Ok(p) => p,
                Err(e) if e.is_no_error() => break,
                Err(e) => return Err(CacheError::Sdk(e)),
            };
            let page_count = page.viewport_count().min(remaining);

            if page_count == 0 {
                break; // no more results
            }

            write_result_items(&mut cache, &page, page_count).map_err(CacheError::Io)?;

            written += page_count;
            offset += page_count;
        }
    }

    cache
        .write_footer(
            initial_results.file_count(),
            initial_results.folder_count(),
        )
        .map_err(CacheError::Io)?;

    let path = cache.finish().map_err(CacheError::Io)?;
    Ok((path, written))
}

/// Helper: write `count` items from a result list into the cache.
fn write_result_items(
    cache: &mut ResultCache,
    results: &ResultList,
    count: usize,
) -> io::Result<()> {
    for i in 0..count {
        let is_folder = results.is_folder(i);
        let path = results
            .get_path(i)
            .unwrap_or_else(|_| "<error>".to_string());
        let size = results.get_size(i).unwrap_or(0);
        cache.write_item(is_folder, &path, size)?;
    }
    Ok(())
}

// ────────────────────────────────────────────────────────────────
// CacheError
// ────────────────────────────────────────────────────────────────

/// Errors that can occur during cache writing.
#[derive(Debug)]
pub enum CacheError {
    Io(io::Error),
    Sdk(crate::error::Error),
}

impl std::fmt::Display for CacheError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CacheError::Io(e) => write!(f, "I/O error: {}", e),
            CacheError::Sdk(e) => write!(f, "SDK error: {}", e),
        }
    }
}

impl std::error::Error for CacheError {}

// ────────────────────────────────────────────────────────────────
// format_size helper (public for reuse)
// ────────────────────────────────────────────────────────────────

/// Format file size in human-readable format.
pub fn format_size(size: u64) -> String {
    let mut buf = Vec::with_capacity(16);
    write_size(&mut buf, size).expect("write to Vec never fails");
    // SAFETY: write_size only writes valid ASCII/UTF-8
    unsafe { String::from_utf8_unchecked(buf) }
}

/// Write a human-readable file size directly into a writer, avoiding
/// the intermediate `String` allocation of `format_size()`.
fn write_size(w: &mut impl Write, size: u64) -> io::Result<()> {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if size >= GB {
        write!(w, "{:.2} GB", size as f64 / GB as f64)
    } else if size >= MB {
        write!(w, "{:.2} MB", size as f64 / MB as f64)
    } else if size >= KB {
        write!(w, "{:.2} KB", size as f64 / KB as f64)
    } else {
        write!(w, "{} B", size)
    }
}

// ────────────────────────────────────────────────────────────────
// Tests
// ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::read_to_string;

    #[test]
    fn test_snapshot_limit_none() {
        assert_eq!(snapshot_limit(None), usize::MAX);
    }

    #[test]
    fn test_snapshot_limit_zero() {
        assert_eq!(snapshot_limit(Some(0)), 100);
    }

    #[test]
    fn test_snapshot_limit_values() {
        assert_eq!(snapshot_limit(Some(1)), 200);
        assert_eq!(snapshot_limit(Some(2)), 400);
        assert_eq!(snapshot_limit(Some(3)), 800);
        assert_eq!(snapshot_limit(Some(4)), 1600);
        assert_eq!(snapshot_limit(Some(5)), 3200);
        assert_eq!(snapshot_limit(Some(6)), 6400);
        assert_eq!(snapshot_limit(Some(7)), 12800);
        assert_eq!(snapshot_limit(Some(8)), 25600);
        assert_eq!(snapshot_limit(Some(9)), 51200);
    }

    #[test]
    fn test_snapshot_limit_clamp() {
        // values > 9 are clamped to 9
        assert_eq!(snapshot_limit(Some(10)), 51200);
        assert_eq!(snapshot_limit(Some(99)), 51200);
    }

    #[test]
    fn test_cache_creation() {
        let cache = ResultCache::new();
        assert!(cache.is_ok());
    }

    #[test]
    fn test_cache_writing() {
        let mut cache = ResultCache::new().unwrap();

        cache.write_header("Test Results").unwrap();
        cache.write_item(false, "C:\\test.txt", 1024).unwrap();
        cache.write_item(true, "C:\\testdir", 0).unwrap();
        cache.write_footer(1, 1).unwrap();

        assert_eq!(cache.item_count(), 2);

        let path = cache.finish().unwrap();

        let content = read_to_string(&path).unwrap();
        assert!(content.contains("Test Results"));
        assert!(content.contains("C:\\test.txt"));
        assert!(content.contains("C:\\testdir"));
        assert!(content.contains("2 cached"));

        std::fs::remove_file(path).ok();
    }

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(500), "500 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1024 * 1024), "1.00 MB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
    }

    #[test]
    fn test_cache_options_default() {
        let opts = CacheOptions::default();
        assert_eq!(opts.max_results, usize::MAX);
        assert_eq!(opts.batch_size, 10_000);
    }

    #[test]
    fn test_cache_options_from_snapshot() {
        let opts = CacheOptions::from_snapshot(Some(3));
        assert_eq!(opts.max_results, 800);

        let opts = CacheOptions::from_snapshot(None);
        assert_eq!(opts.max_results, usize::MAX);
    }
}