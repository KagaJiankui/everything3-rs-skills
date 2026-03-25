//! Basic search example for Everything SDK
//!
//! Usage: basic_search [OPTIONS] <search_query>
//! Example: basic_search "test"
//!          basic_search --regex ".*\.pdf"
//!          basic_search --glob "src/**/*.rs"
//!          basic_search -n "*.rs"          # snapshot: cache 100 results
//!          basic_search -n3 "*.rs"         # snapshot: cache 800 results

use clap::Parser;
use everything_mcp_rs::{
    cache::{format_size, write_paginated_cache, CacheOptions},
    glob2ev::GlobCompileOptions,
    search::search,
    EverythingClient, SearchState,
};

/// Basic search example for Everything SDK
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Search query
    #[arg(value_name = "QUERY")]
    query: String,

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
    #[arg(short, long)]
    case: bool,

    /// Match whole words only
    #[arg(long)]
    whole_words: bool,

    /// Match path instead of filename
    #[arg(long)]
    match_path: bool,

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

fn main() {
    let args = Args::parse();

    if !args.quiet {
        println!("Connecting to Everything...");
    }

    // Connect to Everything (tries "1.5a" then default instance)
    let client = match EverythingClient::connect() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {}", e);
            if e.is_not_running() {
                eprintln!("\nMake sure Everything 1.5 is running.");
                eprintln!("Download from: https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787");
            }
            return;
        }
    };

    if !args.quiet {
        // Display version info
        match client.version() {
            Ok(v) => println!("Connected to Everything {}", v),
            Err(e) => println!("Connected (version unknown: {})", e),
        }

        println!("\nSearching for: \"{}\"", args.query);
        if args.regex {
            println!("  Mode: Regex");
        }
        if args.glob {
            println!("  Mode: Glob");
        }
        if args.case {
            println!("  Case-sensitive: enabled");
        }
        if args.whole_words {
            println!("  Whole words: enabled");
        }
        if args.match_path {
            println!("  Match path: enabled");
        }
        println!(
            "  Display limit: {} results (offset: {})",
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
        println!("{}", "-".repeat(60));
    }

    // Create search state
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
    if args.regex {
        let _ = search_state.set_regex(true);
    }
    if args.case {
        let _ = search_state.set_match_case(true);
    }
    if args.whole_words {
        let _ = search_state.set_match_whole_words(true);
    }
    if args.match_path {
        let _ = search_state.set_match_path(true);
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
    println!("{}", "-".repeat(60));

    for i in 0..max.min(results.viewport_count()) {
        let is_folder = results.is_folder(i);
        let type_indicator = if is_folder { "<DIR>" } else { "      " };
        let path = results
            .get_path(i)
            .unwrap_or_else(|_| "<error>".to_string());
        let size_str = if is_folder {
            String::new()
        } else {
            let size = results.get_size(i).unwrap_or(0);
            format_size(size)
        };
        println!("{} {} {}", type_indicator, path, size_str);
    }

    println!("{}", "-".repeat(60));
    println!(
        "Total: {} files, {} folders",
        results.file_count(),
        results.folder_count()
    );
}