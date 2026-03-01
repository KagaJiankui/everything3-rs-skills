//! Raw FFI bindings to Everything3 SDK
//!
//! These are direct translations of the C API functions.
//! Use the safe wrappers in `client` and `search` modules instead.

use std::ffi::c_void;
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;

// Opaque handle types (using c_void for opaque pointers)
pub type EVERYTHING3_CLIENT = c_void;
pub type EVERYTHING3_RESULT_LIST = c_void;
pub type EVERYTHING3_SEARCH_STATE = c_void;
pub type EVERYTHING3_FIND_HANDLE = c_void;

// Type aliases matching SDK definitions
pub type EVERYTHING3_DWORD = u32;
pub type EVERYTHING3_SIZE_T = usize;
pub type EVERYTHING3_UINT64 = u64;
pub type EVERYTHING3_BOOL = i32; // Win32 BOOL
pub type EVERYTHING3_WCHAR = u16;

// Error codes
pub const EVERYTHING3_OK: EVERYTHING3_DWORD = 0;
pub const EVERYTHING3_ERROR_IPC_PIPE_NOT_FOUND: EVERYTHING3_DWORD = 0xE0000002;

// Property IDs
pub const EVERYTHING3_PROPERTY_ID_NAME: EVERYTHING3_DWORD = 0;
pub const EVERYTHING3_PROPERTY_ID_PATH: EVERYTHING3_DWORD = 1;
pub const EVERYTHING3_PROPERTY_ID_SIZE: EVERYTHING3_DWORD = 2;
pub const EVERYTHING3_PROPERTY_ID_EXTENSION: EVERYTHING3_DWORD = 3;
pub const EVERYTHING3_PROPERTY_ID_DATE_MODIFIED: EVERYTHING3_DWORD = 5;
pub const EVERYTHING3_PROPERTY_ID_DATE_CREATED: EVERYTHING3_DWORD = 6;
pub const EVERYTHING3_PROPERTY_ID_PATH_AND_NAME: EVERYTHING3_DWORD = 240;
pub const EVERYTHING3_INVALID_PROPERTY_ID: EVERYTHING3_DWORD = 0xFFFFFFFF;

// Target machine types
pub const EVERYTHING3_TARGET_MACHINE_X64: EVERYTHING3_DWORD = 2;

extern "system" {
    // === General Functions ===

    /// Retrieve the last error code for the current thread
    pub fn Everything3_GetLastError() -> EVERYTHING3_DWORD;

    /// Connect to Everything IPC server
    pub fn Everything3_ConnectW(
        instance_name: *const EVERYTHING3_WCHAR
    ) -> *mut EVERYTHING3_CLIENT;

    /// Destroy an Everything client
    pub fn Everything3_DestroyClient(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_BOOL;

    /// Shutdown client (cancel all pending operations)
    pub fn Everything3_ShutdownClient(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_BOOL;

    /// Get IPC pipe version
    pub fn Everything3_GetIPCPipeVersion(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Get major version
    pub fn Everything3_GetMajorVersion(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Get minor version
    pub fn Everything3_GetMinorVersion(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Get revision
    pub fn Everything3_GetRevision(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Get build number
    pub fn Everything3_GetBuildNumber(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Get target machine
    pub fn Everything3_GetTargetMachine(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_DWORD;

    /// Check if database is loaded
    pub fn Everything3_IsDBLoaded(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_BOOL;

    // === Search State Functions ===

    /// Create a new search state
    pub fn Everything3_CreateSearchState() -> *mut EVERYTHING3_SEARCH_STATE;

    /// Destroy a search state
    pub fn Everything3_DestroySearchState(
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> EVERYTHING3_BOOL;

    /// Set search text (wide char)
    pub fn Everything3_SetSearchTextW(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        search: *const EVERYTHING3_WCHAR
    ) -> EVERYTHING3_BOOL;

    /// Set match case option
    pub fn Everything3_SetSearchMatchCase(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        match_case: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Set match whole words option
    pub fn Everything3_SetSearchMatchWholeWords(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        match_whole_words: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Set match path option
    pub fn Everything3_SetSearchMatchPath(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        match_path: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Set regex option
    pub fn Everything3_SetSearchRegex(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        match_regex: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Set folders first type
    pub fn Everything3_SetSearchFoldersFirst(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        folders_first_type: EVERYTHING3_DWORD
    ) -> EVERYTHING3_BOOL;

    /// Set sort
    pub fn Everything3_SetSearchSort(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        property_id: EVERYTHING3_DWORD,
        ascending: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Add search sort
    pub fn Everything3_AddSearchSort(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        property_id: EVERYTHING3_DWORD,
        ascending: EVERYTHING3_BOOL
    ) -> EVERYTHING3_BOOL;

    /// Clear search sorts
    pub fn Everything3_ClearSearchSorts(
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> EVERYTHING3_BOOL;

    /// Set viewport offset
    pub fn Everything3_SetSearchViewportOffset(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        offset: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_BOOL;

    /// Set viewport count
    pub fn Everything3_SetSearchViewportCount(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        count: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_BOOL;

    /// Add search property request
    pub fn Everything3_AddSearchPropertyRequest(
        search_state: *mut EVERYTHING3_SEARCH_STATE,
        property_id: EVERYTHING3_DWORD
    ) -> EVERYTHING3_BOOL;

    /// Clear search property requests
    pub fn Everything3_ClearSearchPropertyRequests(
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> EVERYTHING3_BOOL;

    // === Search Execution Functions ===

    /// Execute a search
    pub fn Everything3_Search(
        client: *mut EVERYTHING3_CLIENT,
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> *mut EVERYTHING3_RESULT_LIST;

    /// Get latest results (without re-searching)
    pub fn Everything3_GetResults(
        client: *mut EVERYTHING3_CLIENT,
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> *mut EVERYTHING3_RESULT_LIST;

    /// Sort results
    pub fn Everything3_Sort(
        client: *mut EVERYTHING3_CLIENT,
        search_state: *mut EVERYTHING3_SEARCH_STATE
    ) -> *mut EVERYTHING3_RESULT_LIST;

    /// Check if result list changed
    pub fn Everything3_IsResultListChange(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_BOOL;

    /// Wait for result list change
    pub fn Everything3_WaitForResultListChange(
        client: *mut EVERYTHING3_CLIENT
    ) -> EVERYTHING3_BOOL;

    /// Destroy result list
    pub fn Everything3_DestroyResultList(
        result_list: *mut EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_BOOL;

    // === Result List Functions ===

    /// Get total folder count
    pub fn Everything3_GetResultListFolderCount(
        result_list: *const EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_SIZE_T;

    /// Get total file count
    pub fn Everything3_GetResultListFileCount(
        result_list: *const EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_SIZE_T;

    /// Get total result count
    pub fn Everything3_GetResultListCount(
        result_list: *const EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_SIZE_T;

    /// Get viewport offset
    pub fn Everything3_GetResultListViewportOffset(
        result_list: *const EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_SIZE_T;

    /// Get viewport count
    pub fn Everything3_GetResultListViewportCount(
        result_list: *const EVERYTHING3_RESULT_LIST
    ) -> EVERYTHING3_SIZE_T;

    /// Check if result is a folder
    pub fn Everything3_IsFolderResult(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_BOOL;

    /// Get result full path name (wide char)
    pub fn Everything3_GetResultFullPathNameW(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T,
        out_buf: *mut EVERYTHING3_WCHAR,
        bufsize: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_SIZE_T;

    /// Get result name (wide char)
    pub fn Everything3_GetResultNameW(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T,
        out_buf: *mut EVERYTHING3_WCHAR,
        bufsize: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_SIZE_T;

    /// Get result path (wide char)
    pub fn Everything3_GetResultPathW(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T,
        out_buf: *mut EVERYTHING3_WCHAR,
        bufsize: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_SIZE_T;

    /// Get result size
    pub fn Everything3_GetResultSize(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_UINT64;

    /// Get result extension (wide char)
    pub fn Everything3_GetResultExtensionW(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T,
        out_buf: *mut EVERYTHING3_WCHAR,
        bufsize: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_SIZE_T;

    /// Get result date modified
    pub fn Everything3_GetResultDateModified(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_UINT64;

    /// Get result date created
    pub fn Everything3_GetResultDateCreated(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_UINT64;

    /// Get result attributes
    pub fn Everything3_GetResultAttributes(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_DWORD;

    /// Get result property text (wide char)
    pub fn Everything3_GetResultPropertyTextW(
        result_list: *const EVERYTHING3_RESULT_LIST,
        result_index: EVERYTHING3_SIZE_T,
        property_id: EVERYTHING3_DWORD,
        out_buf: *mut EVERYTHING3_WCHAR,
        bufsize: EVERYTHING3_SIZE_T
    ) -> EVERYTHING3_SIZE_T;

    // === File Attribute Functions ===

    /// Get file attributes (wide char)
    pub fn Everything3_GetFileAttributesW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR
    ) -> EVERYTHING3_DWORD;

    /// Get file attributes extended (wide char)
    pub fn Everything3_GetFileAttributesExW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR,
        out_pfd: *mut WIN32_FIND_DATAW
    ) -> EVERYTHING3_BOOL;

    /// Get folder size from filename (wide char)
    pub fn Everything3_GetFolderSizeFromFilenameW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR
    ) -> EVERYTHING3_UINT64;

    /// Get run count from filename (wide char)
    pub fn Everything3_GetRunCountFromFilenameW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR
    ) -> EVERYTHING3_DWORD;

    /// Increment run count from filename (wide char)
    pub fn Everything3_IncRunCountFromFilenameW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR
    ) -> EVERYTHING3_DWORD;

    // === Find File Functions ===

    /// Find first file (wide char)
    pub fn Everything3_FindFirstFileW(
        client: *mut EVERYTHING3_CLIENT,
        filename: *const EVERYTHING3_WCHAR,
        out_pfd: *mut WIN32_FIND_DATAW
    ) -> *mut EVERYTHING3_FIND_HANDLE;

    /// Find next file (wide char)
    pub fn Everything3_FindNextFileW(
        find_handle: *mut EVERYTHING3_FIND_HANDLE,
        out_pfd: *mut WIN32_FIND_DATAW
    ) -> EVERYTHING3_BOOL;

    /// Find close
    pub fn Everything3_FindClose(
        find_handle: *mut EVERYTHING3_FIND_HANDLE
    ) -> EVERYTHING3_BOOL;
}

/// Convert a wide string to a Rust String
pub unsafe fn wide_to_string(wide: *const EVERYTHING3_WCHAR, len: usize) -> Option<String> {
    if wide.is_null() || len == 0 {
        return None;
    }

    let slice = std::slice::from_raw_parts(wide, len);
    String::from_utf16(slice).ok()
}

/// Convert a Rust string to a wide string buffer
pub fn string_to_wide(s: &str) -> Vec<EVERYTHING3_WCHAR> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}