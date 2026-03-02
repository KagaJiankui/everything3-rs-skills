# Everything MCP Rust Examples

This project provides Rust bindings and command-line examples for the [Everything 1.5 SDK](https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787).

## Requirements

- Windows 10/11
- [Everything 1.5 Alpha](https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787) running
- Rust toolchain (stable)

## Setup

1. **Install Everything 1.5**: Download and install from the [official forum](https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787)
2. **Start Everything**: Make sure Everything is running (it uses named pipe IPC)
3. **Clone this repository**: The SDK is included in the `everything-sdk/` directory

## Build

```bash
cargo build
```

## Examples

### 1. Basic Search (`basic_search`)

Simple file search with results display. Now supports regex by default, viewport limiting, disk caching, and quiet mode for piping.

```bash
# Search for files containing "test"
cargo run --bin basic_search -- "test"

# Search PDF files with regex
cargo run --bin basic_search -- ".*\.pdf"

# Show help and all options
cargo run --bin basic_search -- --help

# Force caching even for small results
cargo run --bin basic_search -- --cache "test"

# Custom limit and cache threshold
cargo run --bin basic_search -- --limit=100 --cache-threshold=200 "test"

# Quiet mode: only output cache path (great for piping!)
# This works in Bash, PowerShell, or CMD
cargo run --bin basic_search -- --quiet --cache ".*" > results.txt
# Or view immediately
cargo run --bin basic_search -- --quiet --cache "test" | cat
```

Quiet mode behavior:

- All informational output goes to `stderr`
- Only the cache file path is printed to `stdout`
- Perfect for composing with other commands
- Works seamlessly across shells (Bash, PowerShell, CMD)

### 2. Advanced Search (`advanced_search`)

Advanced search with sorting, pagination, regex, and caching. Also supports quiet mode for piping.

```bash
# Search PDF files, sorted by size (descending)
cargo run --bin advanced_search -- --sort=size --desc "pdf ext:pdf"

# Regex search
cargo run --bin advanced_search -- --regex ".*\.rs$"

# Search with pagination
cargo run --bin advanced_search -- --offset=10 --limit=20 "document"

# Cache results
cargo run --bin advanced_search -- --cache "large result query"

# Quiet mode: only output cache path
cargo run --bin advanced_search -- --quiet --cache --sort=size "*.pdf" | cat

# Show help
cargo run --bin advanced_search -- --help
```

### 3. File Attributes (`file_attrs`)

Get detailed file/folder information including attributes, sizes, and run counts.

```bash
# Get info for C:\Windows
cargo run --bin file_attrs -- "C:\Windows"

# Get info for a specific file
cargo run --bin file_attrs -- "C:\Windows\notepad.exe"
```

## Key Improvements

### Performance Optimization

- **Default result limit**: 64 results per search (configurable via `--limit`)
- **Viewport pagination**: Efficient large result handling using SDK viewport API
- **No more freezing**: Prevents UI hangs with large result sets

### Disk Caching

- **Automatic caching**: Results >100 items are cached to temp files automatically
- **Manual caching**: Use `--cache` flag to force caching
- **Threshold customization**: `--cache-threshold=N` sets when caching starts
- **Shared cache module**: All three examples use the same `ResultCache` from `src/cache.rs`
- **Temporary files**: Stored in system temp directory with `everything_search_*.txt` naming

### Regex by Default

- **basic_search** has regex enabled by default
- Both search tools support `--regex` flag for explicit control

## Running Tests

```bash
# Run standard tests
cargo test

# To install and use nextest (optional):
cargo install cargo-nextest
cargo nextest run
```

## Everything Instance Names

The examples automatically try to connect to:

1. `"1.5a"` instance (Everything 1.5 Alpha default)
2. Default unnamed instance

If you're using a custom instance name, you can modify the `DEFAULT_INSTANCES` constant in `src/client.rs`.

## API Reference

The Rust bindings provide safe wrappers around the Everything3 SDK:

- **`EverythingClient`**: Manages connection to Everything
- **`SearchState`**: Configures search parameters (with default limit 64)
- **`ResultList`**: Contains search results
- **`ResultCache`**: Writes large results to temporary files
- **Error handling**: Proper error types with SDK error codes

## Everything Search Syntax

Everything supports powerful search syntax:

- `ext:pdf` - Files with .pdf extension
- `size:>10MB` - Files larger than 10MB
- `date:today` - Files modified today
- `path:documents` - Files in documents folder
- `regex:^test.*` - Regular expression matching

See the [Everything Search Syntax Guide](https://www.voidtools.com/support/everything/searching/) for more details.

## Troubleshooting

### "IPC pipe not found" error

- Make sure Everything 1.5 is running
- Check if you're using the correct instance name
- Everything 1.5 Alpha uses instance name "1.5a" by default

### Search is slow or freezes

- This is now fixed! Default limit is 64 results
- Use `--limit=N` to change the number of results displayed
- Use `--cache` to write large result sets to temp files

### Linking errors

- Ensure the correct architecture (x64 vs x86) matches your system
- The project includes static libraries for all architectures

## License

This project uses the Everything SDK which is available under the MIT license.
See the [Everything SDK GitHub](https://github.com/voidtools/everything_sdk3) for details.
