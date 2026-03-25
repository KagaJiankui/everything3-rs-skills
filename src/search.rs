//! Safe wrappers for search state and result list

use crate::error::{Error, Result};
use crate::ffi;
use crate::glob2ev::{glob_to_everything, GlobCompileOptions};
use crate::property_ids;
use std::cell::RefCell;
use std::ptr;

/// Search state for configuring and executing searches
pub struct SearchState {
    handle: *mut ffi::EVERYTHING3_SEARCH_STATE,
}

/// Default result limit for display output
pub const DEFAULT_RESULT_LIMIT: usize = 64;

/// Sentinel value indicating an unavailable u64 property
const UINT64_UNAVAILABLE: u64 = u64::MAX;

/// Sentinel value indicating unavailable u32 property (INVALID_FILE_ATTRIBUTES)
const DWORD_UNAVAILABLE: u32 = u32::MAX;

/// Initial capacity for the wide-char buffer (MAX_PATH).
const WIDE_BUF_INIT_CAP: usize = 260;

thread_local! {
    /// Shared wide-char buffer reused across `get_path`, `get_name`, and
    /// `get_extension` to avoid per-call heap allocation.
    static WIDE_BUF: RefCell<Vec<u16>> = RefCell::new(vec![0u16; WIDE_BUF_INIT_CAP + 1]);
}

/// Optimistic single-call FFI string getter.
///
/// Calls the FFI function once with the thread-local buffer. If the returned
/// length equals `bufsize - 1` the result was truncated: fall back to a
/// `bufsize=0` length query followed by a precise second call.
///
/// # Safety
/// `ffi_fn` must be a valid Everything3 wide-string getter that follows the
/// SDK convention: returns the number of characters written (excluding null
/// terminator), or 0 on error, and returns the *required* length when
/// `bufsize` is 0.
fn get_result_string_optimistic(
    handle: *const ffi::EVERYTHING3_RESULT_LIST,
    index: usize,
    ffi_fn: unsafe extern "system" fn(
        *const ffi::EVERYTHING3_RESULT_LIST,
        usize,
        *mut u16,
        usize,
    ) -> usize,
    allow_empty: bool,
) -> Result<String> {
    WIDE_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();

        // ── Optimistic first call ──
        let ret = unsafe { ffi_fn(handle, index, buf.as_mut_ptr(), buf.len()) };

        if ret == 0 {
            return if allow_empty {
                Ok(String::new())
            } else {
                Err(Error::from_last_error())
            };
        }

        // Check for truncation: returned_len == bufsize - 1
        if ret == buf.len() - 1 {
            // Fall back: query exact length
            let exact_len =
                unsafe { ffi_fn(handle, index, ptr::null_mut(), 0) };
            if exact_len == 0 {
                return if allow_empty {
                    Ok(String::new())
                } else {
                    Err(Error::from_last_error())
                };
            }
            buf.resize(exact_len + 1, 0);
            let actual = unsafe { ffi_fn(handle, index, buf.as_mut_ptr(), buf.len()) };
            if actual == 0 {
                return if allow_empty {
                    Ok(String::new())
                } else {
                    Err(Error::from_last_error())
                };
            }
            String::from_utf16(&buf[..actual]).map_err(|_| Error::InvalidUtf8)
        } else {
            String::from_utf16(&buf[..ret]).map_err(|_| Error::InvalidUtf8)
        }
    })
}

unsafe impl Send for SearchState {}
unsafe impl Sync for SearchState {}

impl SearchState {
    /// Create a new search state with default settings.
    ///
    /// Automatically requests common properties (SIZE, DATE_MODIFIED,
    /// DATE_CREATED, ATTRIBUTES, etc.) so that result accessors work correctly.
    /// Does NOT set a default viewport count — callers must set it explicitly.
    pub fn new() -> Result<Self> {
        let handle = unsafe { ffi::Everything3_CreateSearchState() };

        if handle.is_null() {
            return Err(Error::from_last_error());
        }

        let mut state = Self { handle };

        // Request common properties so getters work
        state.request_default_properties()?;

        Ok(state)
    }

    /// Request the standard set of properties needed by ResultItem.
    ///
    /// Without these requests, accessors like `get_size()` return error sentinels.
    pub fn request_default_properties(&mut self) -> Result<()> {
        // Order matters: these must match what ResultList accessors use.
        let props = [
            property_ids::NAME,
            property_ids::PATH,
            property_ids::SIZE,
            property_ids::EXTENSION,
            property_ids::DATE_MODIFIED,
            property_ids::DATE_CREATED,
            property_ids::DATE_ACCESSED,
            property_ids::ATTRIBUTES,
            property_ids::PATH_AND_NAME,
        ];
        for &pid in &props {
            self.add_property_request(pid)?;
        }
        Ok(())
    }

    /// Get the raw handle
    pub fn as_ptr(&self) -> *mut ffi::EVERYTHING3_SEARCH_STATE {
        self.handle
    }

    /// Set the search text
    pub fn set_text(&mut self, text: &str) -> Result<()> {
        let wide_text = ffi::string_to_wide(text);
        let result = unsafe {
            ffi::Everything3_SetSearchTextW(self.handle, wide_text.as_ptr())
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Enable or disable case matching
    pub fn set_match_case(&mut self, match_case: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchMatchCase(self.handle, match_case as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Enable or disable whole word matching
    pub fn set_match_whole_words(&mut self, match_whole_words: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchMatchWholeWords(self.handle, match_whole_words as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Enable or disable path matching
    pub fn set_match_path(&mut self, match_path: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchMatchPath(self.handle, match_path as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Set search text from a Unix glob pattern.
    ///
    /// Compiles the glob into an Everything native search expression,
    /// automatically enabling path matching and/or regex mode as needed.
    ///
    /// Accepts both `/` and `\` path separators (git bash / PowerShell).
    pub fn set_glob(
        &mut self,
        glob: &str,
        opts: &GlobCompileOptions,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let compiled = glob_to_everything(glob, opts)?;
        self.set_text(&compiled.query)?;
        if compiled.needs_match_path {
            self.set_match_path(true)?;
        }
        if compiled.uses_regex {
            self.set_regex(true)?;
        }
        Ok(())
    }

    /// Enable or disable regex mode
    pub fn set_regex(&mut self, regex: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchRegex(self.handle, regex as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Set folders first behavior
    pub fn set_folders_first(&mut self, folders_first_type: u32) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchFoldersFirst(self.handle, folders_first_type)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Set the primary sort
    pub fn set_sort(&mut self, property_id: u32, ascending: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_SetSearchSort(self.handle, property_id, ascending as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Add a secondary sort
    pub fn add_sort(&mut self, property_id: u32, ascending: bool) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_AddSearchSort(self.handle, property_id, ascending as i32)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Clear all sort settings
    pub fn clear_sorts(&mut self) -> Result<()> {
        let result = unsafe { ffi::Everything3_ClearSearchSorts(self.handle) };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Set viewport offset (for pagination).
    ///
    /// Note: the return value from the SDK is not checked because
    /// `SetSearchViewportOffset`/`SetSearchViewportCount` may return
    /// FALSE even on success (see `docs/undocumented_behaviors.md` §1).
    pub fn set_viewport_offset(&mut self, offset: usize) {
        unsafe {
            ffi::Everything3_SetSearchViewportOffset(self.handle, offset);
        }
    }

    /// Set viewport count (for pagination).
    ///
    /// Note: the return value from the SDK is not checked because
    /// `SetSearchViewportCount` always returns FALSE on SDK 1.5.0.1396
    /// even though the value is applied correctly
    /// (see `docs/undocumented_behaviors.md` §1).
    pub fn set_viewport_count(&mut self, count: usize) {
        unsafe {
            ffi::Everything3_SetSearchViewportCount(self.handle, count);
        }
    }

    /// Request a property to be included in results
    pub fn add_property_request(&mut self, property_id: u32) -> Result<()> {
        let result = unsafe {
            ffi::Everything3_AddSearchPropertyRequest(self.handle, property_id)
        };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }

    /// Clear all property requests
    pub fn clear_property_requests(&mut self) -> Result<()> {
        let result = unsafe { ffi::Everything3_ClearSearchPropertyRequests(self.handle) };

        if result == 0 {
            return Err(Error::from_last_error());
        }

        Ok(())
    }
}

impl Default for SearchState {
    fn default() -> Self {
        Self::new().expect("Failed to create search state")
    }
}

impl Drop for SearchState {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                ffi::Everything3_DestroySearchState(self.handle);
            }
        }
    }
}

/// Result list from a search
pub struct ResultList {
    handle: *mut ffi::EVERYTHING3_RESULT_LIST,
}

unsafe impl Send for ResultList {}
unsafe impl Sync for ResultList {}

impl ResultList {
    /// Create from raw handle (internal use)
    pub(crate) fn from_raw(handle: *mut ffi::EVERYTHING3_RESULT_LIST) -> Option<Self> {
        if handle.is_null() {
            None
        } else {
            Some(Self { handle })
        }
    }

    /// Get the raw handle
    pub fn as_ptr(&self) -> *const ffi::EVERYTHING3_RESULT_LIST {
        self.handle
    }

    /// Get total number of results (folders + files)
    pub fn count(&self) -> usize {
        unsafe { ffi::Everything3_GetResultListCount(self.handle) }
    }

    /// Get number of folder results
    pub fn folder_count(&self) -> usize {
        unsafe { ffi::Everything3_GetResultListFolderCount(self.handle) }
    }

    /// Get number of file results
    pub fn file_count(&self) -> usize {
        unsafe { ffi::Everything3_GetResultListFileCount(self.handle) }
    }

    /// Get number of results in the viewport
    pub fn viewport_count(&self) -> usize {
        unsafe { ffi::Everything3_GetResultListViewportCount(self.handle) }
    }

    /// Check if a result is a folder
    pub fn is_folder(&self, index: usize) -> bool {
        unsafe { ffi::Everything3_IsFolderResult(self.handle, index) != 0 }
    }

    /// Get the full path of a result
    pub fn get_path(&self, index: usize) -> Result<String> {
        get_result_string_optimistic(
            self.handle,
            index,
            ffi::Everything3_GetResultFullPathNameW,
            false,
        )
    }

    /// Get the name of a result (without path)
    pub fn get_name(&self, index: usize) -> Result<String> {
        get_result_string_optimistic(
            self.handle,
            index,
            ffi::Everything3_GetResultNameW,
            false,
        )
    }

    /// Get the size of a result in bytes.
    ///
    /// Returns `None` when the size is unavailable (property not requested
    /// or result is a folder without indexed size).
    pub fn get_size(&self, index: usize) -> Option<u64> {
        let v = unsafe { ffi::Everything3_GetResultSize(self.handle, index) };
        if v == UINT64_UNAVAILABLE { None } else { Some(v) }
    }

    /// Get the raw size value (u64::MAX on error). Prefer `get_size()`.
    pub fn get_size_raw(&self, index: usize) -> u64 {
        unsafe { ffi::Everything3_GetResultSize(self.handle, index) }
    }

    /// Get the extension of a result
    pub fn get_extension(&self, index: usize) -> Result<String> {
        get_result_string_optimistic(
            self.handle,
            index,
            ffi::Everything3_GetResultExtensionW,
            true,
        )
    }

    /// Get the date modified (as Windows FILETIME u64).
    /// Returns `None` if unavailable.
    pub fn get_date_modified(&self, index: usize) -> Option<u64> {
        let v = unsafe { ffi::Everything3_GetResultDateModified(self.handle, index) };
        if v == UINT64_UNAVAILABLE { None } else { Some(v) }
    }

    /// Get the date created (as Windows FILETIME u64).
    /// Returns `None` if unavailable.
    pub fn get_date_created(&self, index: usize) -> Option<u64> {
        let v = unsafe { ffi::Everything3_GetResultDateCreated(self.handle, index) };
        if v == UINT64_UNAVAILABLE { None } else { Some(v) }
    }

    /// Get file attributes (Win32 FILE_ATTRIBUTE_* flags).
    /// Returns `None` if unavailable.
    pub fn get_attributes(&self, index: usize) -> Option<u32> {
        let v = unsafe { ffi::Everything3_GetResultAttributes(self.handle, index) };
        if v == DWORD_UNAVAILABLE { None } else { Some(v) }
    }

    /// Iterate over all results in the viewport
    pub fn iter(&self) -> ResultIter<'_> {
        ResultIter {
            list: self,
            index: 0,
            count: self.viewport_count(),
        }
    }

    /// Iterate over all results in the viewport as lightweight
    /// [`ResultRef`] references (no eager field materialisation).
    pub fn iter_refs(&self) -> ResultRefIter<'_> {
        ResultRefIter {
            list: self,
            index: 0,
            count: self.viewport_count(),
        }
    }
}

impl Drop for ResultList {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                ffi::Everything3_DestroyResultList(self.handle);
            }
        }
    }
}

/// Iterator over results
pub struct ResultIter<'a> {
    list: &'a ResultList,
    index: usize,
    count: usize,
}

impl<'a> Iterator for ResultIter<'a> {
    type Item = Result<ResultItem>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }

        let index = self.index;
        self.index += 1;

        let path = match self.list.get_path(index) {
            Ok(p) => p,
            Err(e) => return Some(Err(e)),
        };

        Some(Ok(ResultItem {
            index,
            path,
            is_folder: self.list.is_folder(index),
            size: self.list.get_size(index).unwrap_or(0),
            date_modified: self.list.get_date_modified(index).unwrap_or(0),
            date_created: self.list.get_date_created(index).unwrap_or(0),
            attributes: self.list.get_attributes(index).unwrap_or(0),
        }))
    }
}

/// A single search result
#[derive(Debug, Clone)]
pub struct ResultItem {
    pub index: usize,
    pub path: String,
    pub is_folder: bool,
    pub size: u64,
    pub date_modified: u64,
    pub date_created: u64,
    pub attributes: u32,
}

// ────────────────────────────────────────────────────────────────
// ResultRef — lazy, zero-copy reference to a single result
// ────────────────────────────────────────────────────────────────

/// A lightweight reference to a single result in a [`ResultList`].
///
/// Unlike [`ResultItem`], which eagerly materialises every field,
/// `ResultRef` only calls into the FFI when an accessor is invoked,
/// avoiding work for fields the caller never reads.
pub struct ResultRef<'a> {
    list: &'a ResultList,
    index: usize,
}

impl<'a> ResultRef<'a> {
    /// The zero-based index within the viewport.
    #[inline]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Full path (e.g. `C:\Users\foo\bar.txt`).
    pub fn path(&self) -> Result<String> {
        self.list.get_path(self.index)
    }

    /// File/folder name without the parent path.
    pub fn name(&self) -> Result<String> {
        self.list.get_name(self.index)
    }

    /// File extension (empty for folders / extensionless files).
    pub fn extension(&self) -> Result<String> {
        self.list.get_extension(self.index)
    }

    /// Whether this result is a folder.
    #[inline]
    pub fn is_folder(&self) -> bool {
        self.list.is_folder(self.index)
    }

    /// File size in bytes, or `None` if unavailable.
    #[inline]
    pub fn size(&self) -> Option<u64> {
        self.list.get_size(self.index)
    }

    /// Date modified as Windows FILETIME, or `None`.
    #[inline]
    pub fn date_modified(&self) -> Option<u64> {
        self.list.get_date_modified(self.index)
    }

    /// Date created as Windows FILETIME, or `None`.
    #[inline]
    pub fn date_created(&self) -> Option<u64> {
        self.list.get_date_created(self.index)
    }

    /// Win32 file attributes, or `None`.
    #[inline]
    pub fn attributes(&self) -> Option<u32> {
        self.list.get_attributes(self.index)
    }
}

// ────────────────────────────────────────────────────────────────
// ResultRefIter — zero-copy iterator over ResultRef
// ────────────────────────────────────────────────────────────────

/// Iterator yielding [`ResultRef`] items without eagerly materialising fields.
pub struct ResultRefIter<'a> {
    list: &'a ResultList,
    index: usize,
    count: usize,
}

impl<'a> Iterator for ResultRefIter<'a> {
    type Item = ResultRef<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let r = ResultRef {
            list: self.list,
            index: self.index,
        };
        self.index += 1;
        Some(r)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.count - self.index;
        (remaining, Some(remaining))
    }
}

impl<'a> ExactSizeIterator for ResultRefIter<'a> {}

/// Execute a search with the given client and search state
pub fn search(client: &crate::EverythingClient, search_state: &SearchState) -> Result<ResultList> {
    let handle = unsafe {
        ffi::Everything3_Search(client.as_ptr(), search_state.as_ptr())
    };

    ResultList::from_raw(handle).ok_or_else(Error::from_last_error)
}

/// Get updated results without re-searching
pub fn get_results(client: &crate::EverythingClient, search_state: &SearchState) -> Result<ResultList> {
    let handle = unsafe {
        ffi::Everything3_GetResults(client.as_ptr(), search_state.as_ptr())
    };

    ResultList::from_raw(handle).ok_or_else(Error::from_last_error)
}

/// Re-sort the current results
pub fn sort(client: &crate::EverythingClient, search_state: &SearchState) -> Result<ResultList> {
    let handle = unsafe {
        ffi::Everything3_Sort(client.as_ptr(), search_state.as_ptr())
    };

    ResultList::from_raw(handle).ok_or_else(Error::from_last_error)
}