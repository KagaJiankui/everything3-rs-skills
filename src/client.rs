//! Safe wrapper for Everything client connection

use crate::error::{Error, Result};
use crate::ffi;

/// Default instance names to try when connecting
const DEFAULT_INSTANCES: &[&str] = &["1.5a", ""];

/// A connected Everything client
pub struct EverythingClient {
    handle: *mut ffi::EVERYTHING3_CLIENT,
}

unsafe impl Send for EverythingClient {}
unsafe impl Sync for EverythingClient {}

impl EverythingClient {
    /// Connect to Everything with default instance names
    ///
    /// Tries "1.5a" instance first (Everything 1.5 alpha),
    /// then tries the default unnamed instance.
    pub fn connect() -> Result<Self> {
        Self::connect_with_instances(DEFAULT_INSTANCES)
    }

    /// Connect to Everything with specific instance name
    pub fn connect_instance(instance_name: &str) -> Result<Self> {
        let wide_name = ffi::string_to_wide(instance_name);

        let handle = unsafe {
            ffi::Everything3_ConnectW(wide_name.as_ptr())
        };

        if handle.is_null() {
            return Err(Error::from_last_error());
        }

        Ok(Self { handle })
    }

    /// Try connecting with multiple instance names
    pub fn connect_with_instances(instances: &[&str]) -> Result<Self> {
        let mut last_error = None;

        for instance in instances {
            match Self::connect_instance(instance) {
                Ok(client) => return Ok(client),
                Err(e) => {
                    last_error = Some(e);
                    continue;
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            Error::ConnectionFailed("Failed to connect to any Everything instance".into())
        }))
    }

    /// Get the raw handle
    pub fn as_ptr(&self) -> *mut ffi::EVERYTHING3_CLIENT {
        self.handle
    }

    /// Get Everything version information
    pub fn version(&self) -> Result<Version> {
        Ok(Version {
            major: unsafe { ffi::Everything3_GetMajorVersion(self.handle) },
            minor: unsafe { ffi::Everything3_GetMinorVersion(self.handle) },
            revision: unsafe { ffi::Everything3_GetRevision(self.handle) },
            build: unsafe { ffi::Everything3_GetBuildNumber(self.handle) },
        })
    }

    /// Check if the database is loaded
    pub fn is_db_loaded(&self) -> Result<bool> {
        let result = unsafe { ffi::Everything3_IsDBLoaded(self.handle) };
        Ok(result != 0)
    }

    /// Get file attributes for a file/folder
    pub fn get_file_attributes(&self, path: &str) -> Result<u32> {
        let wide_path = ffi::string_to_wide(path);

        let attrs = unsafe {
            ffi::Everything3_GetFileAttributesW(self.handle, wide_path.as_ptr())
        };

        // INVALID_FILE_ATTRIBUTES = 0xFFFFFFFF
        if attrs == 0xFFFFFFFF {
            return Err(Error::from_last_error());
        }

        Ok(attrs)
    }

    /// Get folder size
    pub fn get_folder_size(&self, path: &str) -> Result<u64> {
        let wide_path = ffi::string_to_wide(path);

        let size = unsafe {
            ffi::Everything3_GetFolderSizeFromFilenameW(self.handle, wide_path.as_ptr())
        };

        // EVERYTHING3_UINT64_MAX indicates error or unknown
        if size == u64::MAX {
            return Err(Error::from_last_error());
        }

        Ok(size)
    }

    /// Get run count for a file
    pub fn get_run_count(&self, path: &str) -> Result<u32> {
        let wide_path = ffi::string_to_wide(path);

        let count = unsafe {
            ffi::Everything3_GetRunCountFromFilenameW(self.handle, wide_path.as_ptr())
        };

        if count == 0 {
            let error = Error::from_last_error();
            if !matches!(error, Error::SdkError(crate::error::ErrorCode::Ok)) {
                return Err(error);
            }
        }

        Ok(count)
    }

    /// Increment run count for a file
    pub fn increment_run_count(&self, path: &str) -> Result<u32> {
        let wide_path = ffi::string_to_wide(path);

        let count = unsafe {
            ffi::Everything3_IncRunCountFromFilenameW(self.handle, wide_path.as_ptr())
        };

        if count == 0 {
            let error = Error::from_last_error();
            if !matches!(error, Error::SdkError(crate::error::ErrorCode::Ok)) {
                return Err(error);
            }
        }

        Ok(count)
    }

    /// Shutdown the client (cancel all pending operations)
    pub fn shutdown(&self) -> Result<()> {
        let result = unsafe { ffi::Everything3_ShutdownClient(self.handle) };
        if result == 0 {
            return Err(Error::from_last_error());
        }
        Ok(())
    }
}

impl Drop for EverythingClient {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                ffi::Everything3_DestroyClient(self.handle);
            }
        }
    }
}

/// Version information for Everything
#[derive(Debug, Clone, Copy)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub revision: u32,
    pub build: u32,
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}.{}", self.major, self.minor, self.revision, self.build)
    }
}