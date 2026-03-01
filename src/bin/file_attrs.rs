//! File attributes example for Everything SDK
//!
//! Demonstrates:
//! - Getting file/folder attributes
//! - Getting folder sizes
//! - Getting run counts
//!
//! Usage: file_attrs <path>
//! Example: file_attrs "C:\Windows"

use everything_mcp_rs::{EverythingClient, SearchState, search::search};
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        println!("File Attributes Example");
        println!("");
        println!("Usage: {} <path>", args[0]);
        println!("Example: {} \"C:\\Windows\"", args[0]);
        println!("\nDisplays file/folder attributes using Everything SDK.");
        return;
    }

    let path = &args[1];

    println!("Connecting to Everything...");

    let client = match EverythingClient::connect() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {}", e);
            if e.is_not_running() {
                eprintln!("\nMake sure Everything 1.5 is running.");
            }
            return;
        }
    };

    println!("\nQuerying: {}", path);
    println!("{}", "=".repeat(60));

    // Get file attributes
    match client.get_file_attributes(path) {
        Ok(attrs) => {
            println!("\nFile Attributes: 0x{:08X}", attrs);
            print_attribute_flags(attrs);
        }
        Err(e) => {
            println!("\nCould not get attributes: {}", e);
        }
    }

    // Try to get folder size
    println!("\n{}", "-".repeat(60));
    match client.get_folder_size(path) {
        Ok(size) => {
            println!("Folder Size: {}", format_size(size));
        }
        Err(e) => {
            println!("Folder Size: Not available ({})", e);
        }
    }

    // Get run count
    println!("\n{}", "-".repeat(60));
    match client.get_run_count(path) {
        Ok(count) => {
            println!("Run Count: {} (times opened from Everything)", count);
        }
        Err(e) => {
            println!("Run Count: Not available ({})", e);
        }
    }

    // Search for the path to get more info
    println!("\n{}", "=".repeat(60));
    println!("Searching for path in Everything index...\n");

    // Create search state for exact path match
    let mut search_state = match SearchState::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create search state: {}", e);
            return;
        }
    };

    // Use exact path search
    let search_query = format!("\"{}\"", path);
    if let Err(e) = search_state.set_text(&search_query) {
        eprintln!("Failed to set search text: {}", e);
        return;
    }

    // Execute search
    let results = match search(&client, &search_state) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Search failed: {}", e);
            return;
        }
    };

    if results.count() == 0 {
        println!("Path not found in Everything index.");
        println!("Note: The path might not be indexed by Everything.");
    } else {
        println!("Found {} result(s):\n", results.count());

        for item in results.iter().take(5) {
            match item {
                Ok(result) => {
                    println!("Path: {}", result.path);
                    println!("  Type: {}", if result.is_folder { "Folder" } else { "File" });
                    if !result.is_folder {
                        println!("  Size: {}", format_size(result.size));
                    }
                    println!("  Created: {}", format_filetime(result.date_created));
                    println!("  Modified: {}", format_filetime(result.date_modified));
                    println!("  Attributes: 0x{:08X}", result.attributes);
                    println!();
                }
                Err(e) => {
                    eprintln!("Error reading result: {}", e);
                }
            }
        }

        if results.count() > 5 {
            println!("... and {} more results", results.count() - 5);
        }
    }
}

/// Print attribute flags in human-readable format
fn print_attribute_flags(attrs: u32) {
    const FILE_ATTRIBUTE_READONLY: u32 = 0x00000001;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x00000002;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x00000004;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x00000010;
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x00000020;
    const FILE_ATTRIBUTE_COMPRESSED: u32 = 0x00000800;
    const FILE_ATTRIBUTE_ENCRYPTED: u32 = 0x00004000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x00000400;

    let mut flags = Vec::new();

    if attrs & FILE_ATTRIBUTE_READONLY != 0 { flags.push("READONLY"); }
    if attrs & FILE_ATTRIBUTE_HIDDEN != 0 { flags.push("HIDDEN"); }
    if attrs & FILE_ATTRIBUTE_SYSTEM != 0 { flags.push("SYSTEM"); }
    if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 { flags.push("DIRECTORY"); }
    if attrs & FILE_ATTRIBUTE_ARCHIVE != 0 { flags.push("ARCHIVE"); }
    if attrs & FILE_ATTRIBUTE_COMPRESSED != 0 { flags.push("COMPRESSED"); }
    if attrs & FILE_ATTRIBUTE_ENCRYPTED != 0 { flags.push("ENCRYPTED"); }
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 { flags.push("SYMLINK/REPARSE"); }

    if flags.is_empty() {
        println!("  (no special attributes)");
    } else {
        for flag in flags {
            println!("  - {}", flag);
        }
    }
}

/// Format Windows filetime to human-readable string
fn format_filetime(filetime: u64) -> String {
    if filetime == 0 || filetime == u64::MAX {
        return "Unknown".to_string();
    }

    // Windows filetime is 100-nanosecond intervals since January 1, 1601
    // Convert to Unix timestamp (seconds since 1970)
    const FILETIME_UNIX_DIFF: u64 = 11644473600_000_000_000; // 100ns intervals between 1601 and 1970

    if filetime < FILETIME_UNIX_DIFF {
        return "Invalid date".to_string();
    }

    let unix_ns = filetime - FILETIME_UNIX_DIFF;
    let unix_secs = unix_ns / 10_000_000;

    // Use chrono-like formatting manually
    // This is a simplified conversion
    let days = unix_secs / 86400;
    let secs = unix_secs % 86400;
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;

    // Calculate date from days since 1970-01-01
    let (year, month, day) = days_to_date(days as i32);

    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, hours, minutes, seconds)
}

/// Convert days since 1970-01-01 to (year, month, day)
fn days_to_date(days: i32) -> (i32, u32, u32) {
    // Simplified date calculation
    let mut year = 1970;
    let mut remaining_days = days;

    fn is_leap_year(y: i32) -> bool {
        (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
    }

    fn days_in_year(y: i32) -> i32 {
        if is_leap_year(y) { 366 } else { 365 }
    }

    fn days_in_month(year: i32, month: u32) -> i32 {
        match month {
            1|3|5|7|8|10|12 => 31,
            4|6|9|11 => 30,
            2 => if is_leap_year(year) { 29 } else { 28 },
            _ => 0,
        }
    }

    while remaining_days >= days_in_year(year) {
        remaining_days -= days_in_year(year);
        year += 1;
    }

    let mut month = 1;
    while remaining_days >= days_in_month(year, month) {
        remaining_days -= days_in_month(year, month);
        month += 1;
    }

    let day = remaining_days + 1;

    (year, month, day as u32)
}

/// Format file size in human-readable format
fn format_size(size: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if size >= GB {
        format!("{:.2} GB", size as f64 / GB as f64)
    } else if size >= MB {
        format!("{:.2} MB", size as f64 / MB as f64)
    } else if size >= KB {
        format!("{:.2} KB", size as f64 / KB as f64)
    } else {
        format!("{} B", size)
    }
}