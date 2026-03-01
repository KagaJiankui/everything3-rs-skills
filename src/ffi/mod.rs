//! FFI module for Everything3 SDK

mod bindings;

pub use bindings::*;

/// Property value types returned by Everything3_GetResultListPropertyRequestValueType
pub mod property_value_type {
    pub const NULL: u32 = 0;
    pub const BYTE: u32 = 1;
    pub const WORD: u32 = 2;
    pub const DWORD: u32 = 3;
    pub const UINT64: u32 = 5;
    pub const PSTRING: u32 = 8;
    pub const SIZE_T: u32 = 11;
}

/// Folders first types for Everything3_SetSearchFoldersFirst
pub mod folders_first {
    pub const ASCENDING: u32 = 0;
    pub const ALWAYS: u32 = 1;
    pub const NEVER: u32 = 2;
    pub const DESCENDING: u32 = 3;
}