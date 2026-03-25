//! Advanced search example for Everything SDK
//!
//! Demonstrates:
//! - Sorting results by different properties
//! - Using viewport for pagination
//! - Regex search mode
//! - Various search options
//! - Paginated caching with snapshot support
//!
//! Usage: advanced_search [OPTIONS] <search_query>
//! Options:
//!   --sort=<property>    Sort by: name, size, date, path (default: name)
//!   --desc               Sort in descending order
//!   --regex              Enable regex search mode
//!   --case               Enable case-sensitive search
//!   --whole-words        Match whole words only
//!   --path               Match path instead of filename
//!   --limit=<n>          Display limit (default: 64)
//!   --offset=<n>         Skip first n results
//!   -n [LEVEL]           Snapshot cache: -n=100, -n3=800, …; omit for all

use clap::Parser;
use everything_mcp_rs::{
    cache::{format_size, write_paginated_cache, CacheOptions},
    ffi::folders_first,
    glob2ev::GlobCompileOptions,
    property_ids,
    search::search,
    EverythingClient, SearchState,
};

/// Advanced search example for Everything SDK
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Search query
    #[arg(value_name = "QUERY")]
    query: String,

    /// Sort by property: name, size, date, path, modified, created, extension
    #[arg(long, default_value = "name")]
    sort: String,

    /// Sort in descending order
    #[arg(long, short = 'd')]
    desc: bool,

    /// Enable regex search mode
    #[arg(long)]
    regex: bool,

    /// Interpret QUERY as a Unix glob pattern and compile to Everything native expression
    #[arg(long, conflicts_with = "regex")]
    glob: bool,

    /// Allow up to 4 levels of brace nesting in glob patterns (default: 2)
    #[arg(long, requires = "glob")]
    crazy_nesting: bool,

    /// Enable case-sensitive search
    #[arg(long)]
    case: bool,

    /// Match whole words only
    #[arg(long)]
    whole_words: bool,

    /// Match path instead of filename
    #[arg(long)]
    path: bool,

    /// Number of results to show on stdout (default: 64)
    #[arg(long, default_value_t = 64)]
    limit: usize,

    /// Offset for pagination
    #[arg(long, default_value_t = 0)]
    offset: usize,

    /// Snapshot cache mode: -n = 100 results, -n=1 = 200, …, -n=9 = 51200.
    /// Without this flag ALL results are cached.
    #[arg(short = 'n', long = "snapshot", num_args = 0..=1, require_equals = true, default_missing_value = "0", value_name = "LEVEL")]
    snapshot: Option<u32>,

    /// Only output the cache file path (for piping)
    #[arg(long, short = 'q')]
    quiet: bool,
}

fn get_sort_property_id(sort_by: &str) -> u32 {
    match sort_by {
        "name" => property_ids::NAME,
        "path" => property_ids::PATH,
        "size" => property_ids::SIZE,
        "date" | "modified" => property_ids::DATE_MODIFIED,
        "created" => property_ids::DATE_CREATED,
        "extension" | "ext" => property_ids::EXTENSION,
        _ => property_ids::NAME,
    }
}

fn main() {
    let args = Args::parse();

    if !args.quiet {
        println!("Connecting to Everything...");
    }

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

    if !args.quiet {
        // Display search options
        println!("\nSearch Options:");
        println!("  Query: \"{}\"", args.query);
        println!(
            "  Sort: {} ({})",
            args.sort,
            if args.desc { "descending" } else { "ascending" }
        );
        if args.regex {
            println!("  Mode: Regex");
        }
        if args.glob {
            println!("  Mode: Glob");
        }
        if args.case {
            println!("  Case sensitive: enabled");
        }
        if args.whole_words {
            println!("  Whole words: enabled");
        }
        if args.path {
            println!("  Match path: enabled");
        }
        println!(
            "  Display limit: {} (offset: {})",
            args.limit, args.offset
        );
        match args.snapshot {
            None => println!("  Cache: all results"),
            Some(n) => println!(
                "  Cache: snapshot level {} ({} results)",
                n,
                everything_mcp_rs::snapshot_limit(Some(n))
            ),
        }
        println!();
    }

    // Create and configure search state
    let mut search_state = match SearchState::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create search state: {}", e);
            return;
        }
    };

    // Set search text
    if args.glob {
        let glob_opts = if args.crazy_nesting {
            GlobCompileOptions::crazy_nesting()
        } else {
            GlobCompileOptions::default()
        };
        if let Err(e) = search_state.set_glob(&args.query, &glob_opts) {
            eprintln!("Failed to compile glob pattern: {}", e);
            return;
        }
    } else {
        if let Err(e) = search_state.set_text(&args.query) {
            eprintln!("Failed to set search text: {}", e);
            return;
        }
    }

    // Configure search options
    if args.case {
        let _ = search_state.set_match_case(true);
    }
    if args.whole_words {
        let _ = search_state.set_match_whole_words(true);
    }
    if args.path {
        let _ = search_state.set_match_path(true);
    }
    if args.regex {
        let _ = search_state.set_regex(true);
    }

    // Set sorting
    let property_id = get_sort_property_id(&args.sort);
    if let Err(e) = search_state.set_sort(property_id, !args.desc) {
        eprintln!("Failed to set sort: {}", e);
        return;
    }

    // Set folders first (for name sorting)
    if args.sort == "name" {
        let _ = search_state.set_folders_first(if args.desc {
            folders_first::DESCENDING
        } else {
            folders_first::ASCENDING
        });
    }

    // Set initial viewport for display + first cache batch
    let initial_viewport = args.limit.max(
        CacheOptions::from_snapshot(args.snapshot)
            .batch_size
            .min(args.limit * 2),
    );
    search_state.set_viewport_offset(args.offset);
    search_state.set_viewport_count(initial_viewport);

    // Execute search
    if !args.quiet {
        println!("Searching...");
    }
    let results = match search(&client, &search_state) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Search failed: {}", e);
            return;
        }
    };

    // Display results to stdout (up to --limit)
    let total_count = results.count();
    let viewport_count = results.viewport_count();
    let display_count = viewport_count.min(args.limit);

    if !args.quiet {
        println!("{}", "=".repeat(80));
        println!(
            "Found {} results (showing {}-{})",
            total_count,
            args.offset + 1,
            args.offset + display_count
        );
        display_results(&results, display_count);
    }

    // Always cache results (paginated)
    let cache_opts = CacheOptions::from_snapshot(args.snapshot);

    if total_count > 0 {
        if !args.quiet {
            let limit_desc = if cache_opts.max_results == usize::MAX {
                "all".to_string()
            } else {
                format!("up to {}", cache_opts.max_results)
            };
            println!(
                "\nCaching {} of {} results...",
                limit_desc, total_count
            );
        }

        match write_paginated_cache(
            &client,
            &mut search_state,
            &results,
            &args.query,
            &cache_opts,
        ) {
            Ok((cache_path, items_written)) => {
                if args.quiet {
                    println!("{}", cache_path.display());
                } else {
                    println!(
                        "Cached {} results to:\n{}",
                        items_written,
                        cache_path.display()
                    );
                }
            }
            Err(e) => {
                eprintln!("Failed to write cache: {}", e);
            }
        }
    }
}

/// Display search results to console
fn display_results(results: &everything_mcp_rs::search::ResultList, max: usize) {
    // Print header
    println!("{}", "=".repeat(80));
    println!("{:<10} {:<12} {}", "Type", "Size", "Path");
    println!("{}", "-".repeat(80));

    for i in 0..max.min(results.viewport_count()) {
        let is_folder = results.is_folder(i);
        let type_str = if is_folder { "DIR" } else { "FILE" };
        let path = results
            .get_path(i)
            .unwrap_or_else(|_| "<error>".to_string());
        let size_str = if is_folder {
            "-".to_string()
        } else {
            let size = results.get_size(i).unwrap_or(0);
            format_size(size)
        };
        println!("{:<10} {:<12} {}", type_str, size_str, path);
    }

    println!("{}", "-".repeat(80));
    println!(
        "Summary: {} files, {} folders",
        results.file_count(),
        results.folder_count()
    );

    // Show pagination hint
    let viewport_count = results.viewport_count();
    let total_count = results.count();
    if viewport_count < total_count {
        println!("\nTip: Use --limit=N --offset=M to see more results");
    }
}