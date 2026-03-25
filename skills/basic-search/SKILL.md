---
name: everything-basic-search
description: Fast file search using Everything SDK. Use when searching for files by name, extension, or pattern on Windows. Requires Everything 1.5 to be running.
dependencies: Everything 1.5 (voidtools)
---

# Everything Basic Search

Fast file search using the Everything SDK for Windows.

## When to Use

- Search for files by name, extension, or pattern
- Quick file lookup without complex sorting
- Need to cache search results for later processing

## Prerequisites

- Everything 1.5 must be running (Download: https://www.voidtools.com/forum/viewterm.php?f=12&t=9787)
- The `basic_search.exe` binary must be in your PATH or current directory
  - If not available, either:
    - Add `.\target\debug\` or `.\target\release\` to your PATH, OR
    - Build from source: `cargo build --bin basic_search`

## Usage

```powershell
# Basic search
basic_search.exe "query"

# Search with options
basic_search.exe [OPTIONS] <QUERY>
```

### Options

| Option | Description |
|--------|-------------|
| `--regex` | Enable regex search mode (default: false) |
| `--glob` | Interpret QUERY as Unix glob, compile to Everything native expression |
| `--crazy-nesting` | Allow up to 4 levels of brace nesting in glob patterns (default: 2, requires `--glob`) |
| `--case` | Enable case-sensitive search |
| `--whole-words` | Match whole words only |
| `--match-path` | Match path instead of filename |
| `--limit <N>` | Number of results to display (default: 64) |
| `--offset <N>` | Skip first N results for pagination |
| `-n [LEVEL]` | Snapshot cache mode: `-n` = 100 results, `-n3` = 800, ..., `-n9` = 51200 |
| `-q, --quiet` | Only output cache file path (for piping) |

## Examples

```powershell
# Search for PDF files
basic_search.exe "pdf"

# Search for Rust source files with glob pattern
basic_search.exe --glob "src/**/*.rs"

# Glob with brace expansion
basic_search.exe --glob "{*.rs,*.toml}"

# Explicit regex search
basic_search.exe --regex ".*\.rs$"

# Case-sensitive search
basic_search.exe --case "Config"

# Whole word match
basic_search.exe --whole-words "test"

# Get cache path for piping (quiet mode)
basic_search.exe -q "pdf"

# Read cached results in PowerShell
basic_search.exe -q "pdf" | Get-Item | Get-Content | Select-Object -Last 10
```

## Output

Returns a list of matching files with:
- Type indicator (`<DIR>` for folders)
- Full path
- File size (for files)

Results are cached to a temp file for further processing.

## PowerShell Piping Notes

When piping the output path to PowerShell cmdlets:

```powershell
# Correct: Pipe to Get-Item first, then to content cmdlets
basic_search.exe -q "query" | Get-Item | Get-Content

# For tail/head (busybox commands accept stdin directly)
basic_search.exe -q "query" | Get-Item | Get-Content | tail -n 10
```

## Error Handling

If Everything is not running:
```
Error: Could not connect to Everything

Make sure Everything 1.5 is running.
Download from: https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787
```