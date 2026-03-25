//! Everything 1.5 SDK Rust Bindings
//!
//! This crate provides safe Rust bindings for the Everything 1.5 SDK,
//! enabling fast file system search on Windows.

pub mod error;
pub mod ffi;
pub mod client;
pub mod search;
pub mod cache;
pub mod glob2ev;

pub use error::{Error, Result};
pub use client::EverythingClient;
pub use search::{SearchState, ResultList, ResultRef, ResultRefIter};
pub use cache::{ResultCache, CacheOptions, CacheError, write_paginated_cache, snapshot_limit, format_size};
pub use glob2ev::{glob_to_everything, GlobCompileResult, GlobCompileError, GlobCompileOptions};

/// Property IDs for common file attributes
pub mod property_ids {
    pub const NAME: u32 = 0;
    pub const PATH: u32 = 1;
    pub const SIZE: u32 = 2;
    pub const EXTENSION: u32 = 3;
    pub const TYPE: u32 = 4;
    pub const DATE_MODIFIED: u32 = 5;
    pub const DATE_CREATED: u32 = 6;
    pub const DATE_ACCESSED: u32 = 7;
    pub const ATTRIBUTES: u32 = 8;
    pub const RUN_COUNT: u32 = 10;
    pub const PATH_AND_NAME: u32 = 240;
}