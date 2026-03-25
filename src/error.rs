//! Error types for Everything SDK

use std::fmt;
use thiserror::Error;

/// SDK error codes from Everything3_GetLastError
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ErrorCode {
    Ok = 0,
    OutOfMemory = 0xE0000001,
    IpcPipeNotFound = 0xE0000002,
    Disconnected = 0xE0000003,
    InvalidParameter = 0xE0000004,
    BadRequest = 0xE0000005,
    Cancelled = 0xE0000006,
    PropertyNotFound = 0xE0000007,
    ServerError = 0xE0000008,
    InvalidCommand = 0xE0000009,
    BadResponse = 0xE000000A,
    InsufficientBuffer = 0xE000000B,
    Shutdown = 0xE000000C,
    InvalidPropertyValueType = 0xE000000D,
    Unknown(u32),
}

impl From<u32> for ErrorCode {
    fn from(code: u32) -> Self {
        match code {
            0 => ErrorCode::Ok,
            0xE0000001 => ErrorCode::OutOfMemory,
            0xE0000002 => ErrorCode::IpcPipeNotFound,
            0xE0000003 => ErrorCode::Disconnected,
            0xE0000004 => ErrorCode::InvalidParameter,
            0xE0000005 => ErrorCode::BadRequest,
            0xE0000006 => ErrorCode::Cancelled,
            0xE0000007 => ErrorCode::PropertyNotFound,
            0xE0000008 => ErrorCode::ServerError,
            0xE0000009 => ErrorCode::InvalidCommand,
            0xE000000A => ErrorCode::BadResponse,
            0xE000000B => ErrorCode::InsufficientBuffer,
            0xE000000C => ErrorCode::Shutdown,
            0xE000000D => ErrorCode::InvalidPropertyValueType,
            other => ErrorCode::Unknown(other),
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorCode::Ok => write!(f, "No error"),
            ErrorCode::OutOfMemory => write!(f, "Out of memory"),
            ErrorCode::IpcPipeNotFound => write!(f, "IPC pipe not found (Everything not running)"),
            ErrorCode::Disconnected => write!(f, "Disconnected from pipe server"),
            ErrorCode::InvalidParameter => write!(f, "Invalid parameter"),
            ErrorCode::BadRequest => write!(f, "Bad request"),
            ErrorCode::Cancelled => write!(f, "Operation cancelled"),
            ErrorCode::PropertyNotFound => write!(f, "Property not found"),
            ErrorCode::ServerError => write!(f, "Server error"),
            ErrorCode::InvalidCommand => write!(f, "Invalid command"),
            ErrorCode::BadResponse => write!(f, "Bad response"),
            ErrorCode::InsufficientBuffer => write!(f, "Insufficient buffer"),
            ErrorCode::Shutdown => write!(f, "Shutdown"),
            ErrorCode::InvalidPropertyValueType => write!(f, "Invalid property value type"),
            ErrorCode::Unknown(code) => write!(f, "Unknown error: 0x{:08X}", code),
        }
    }
}

/// Result type for Everything SDK operations
pub type Result<T> = std::result::Result<T, Error>;

/// Error type for Everything SDK operations
#[derive(Debug, Error)]
pub enum Error {
    #[error("Everything SDK error: {0}")]
    SdkError(ErrorCode),

    #[error("Failed to connect to Everything: {0}")]
    ConnectionFailed(String),

    #[error("Search failed: {0}")]
    SearchFailed(String),

    #[error("Invalid UTF-8 in result")]
    InvalidUtf8,

    #[error("Null pointer returned")]
    NullPointer,

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
}

impl Error {
    /// Create an error from the last SDK error code
    pub fn from_last_error() -> Self {
        let code = unsafe { crate::ffi::Everything3_GetLastError() };
        Error::SdkError(ErrorCode::from(code))
    }

    /// Check if this error indicates Everything is not running
    pub fn is_not_running(&self) -> bool {
        matches!(self, Error::SdkError(ErrorCode::IpcPipeNotFound))
    }

    /// Check if this is a spurious "no error" result.
    ///
    /// Some SDK functions return FALSE / NULL even though `GetLastError`
    /// reports `EVERYTHING3_OK`.  This helper lets callers treat that
    /// situation as non-fatal.
    pub fn is_no_error(&self) -> bool {
        matches!(self, Error::SdkError(ErrorCode::Ok))
    }

    /// Create an error from the last SDK error code only if it is a real
    /// SDK error (`0xE0000000+`).  Returns `Ok(())` when `GetLastError`
    /// holds a stale non-SDK value (see `docs/undocumented_behaviors.md` §2).
    pub fn from_last_error_if_sdk() -> std::result::Result<(), Self> {
        let code = unsafe { crate::ffi::Everything3_GetLastError() };
        if code >= 0xE000_0000 {
            Err(Error::SdkError(ErrorCode::from(code)))
        } else {
            Ok(())
        }
    }
}