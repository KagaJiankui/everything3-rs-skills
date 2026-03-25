---
name: everything-advanced-search
description: Advanced file search with sorting, filtering, and pagination using Everything SDK. Use when you need sorted results or complex search criteria on Windows. Requires Everything 1.5.
dependencies: Everything 1.5 (voidtools)
---

# Everything Advanced Search

Advanced file search with sorting, filtering, and pagination using the Everything SDK.

## When to Use

- Search with result sorting (by name, size, date, etc.)
- Complex search with multiple filters
- Paginated results with offset
- Need sorted output for analysis

## Prerequisites

- Everything 1.5 must be running (Download: https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787)
- The `advanced_search.exe` binary must be in your PATH or current directory
  - If not available, either:
    - Add `.\target\debug\` or `.\target\release\` to your PATH, OR
    - Build from source: `cargo build --bin advanced_search`

## Usage

```powershell
# Basic advanced search
advanced_search.exe "query"

# Search with sorting and options
advanced_search.exe [OPTIONS] <QUERY>
```

### Options

| Option | Description |
|--------|-------------|
| `--sort <PROPERTY>` | Sort by: `name`, `size`, `date`, `path`, `modified`, `created`, `extension` (default: name) |
| `-d, --desc` | Sort in descending order |
| `--regex` | Enable regex search mode |
| `--glob` | Interpret QUERY as Unix glob, compile to Everything native expression |
| `--crazy-nesting` | Allow up to 4 levels of brace nesting in glob patterns (default: 2, requires `--glob`) |
| `--case` | Enable case-sensitive search |
| `--whole-words` | Match whole words only |
| `--path` | Match path instead of filename |
| `--limit <N>` | Number of results to display (default: 64) |
| `--offset <N>` | Skip first N results for pagination |
| `-n [LEVEL]` | Snapshot cache mode: `-n` = 100 results, `-n3` = 800, ..., `-n9` = 51200 |
| `-q, --quiet` | Only output cache file path (for piping) |

## Examples

```powershell
# Find largest files
advanced_search.exe --sort size --desc "*.mp4"

# Find recently modified files
advanced_search.exe --sort modified --desc "*.rs"

# Find oldest files
advanced_search.exe --sort created "*.txt"

# Sort by extension
advanced_search.exe --sort extension "download*"

# Paginated results (skip first 100, show next 50)
advanced_search.exe --offset 100 --limit 50 "*.pdf"

# Regex search sorted by size
advanced_search.exe --regex --sort size "^\d{4}.*\.pdf$"

# Glob pattern sorted by modification date
advanced_search.exe --glob --sort modified --desc "src/**/*.rs"

# Glob with brace expansion
advanced_search.exe --glob "{*.rs,*.toml}"

# Quiet mode for piping
advanced_search.exe -q --sort size --desc "*"
```

## Sorting Options

| Property | Description |
|----------|-------------|
| `name` | Sort by filename (default) |
| `size` | Sort by file size |
| `date`, `modified` | Sort by modification date |
| `created` | Sort by creation date |
| `path` | Sort by full path |
| `extension`, `ext` | Sort by file extension |

## Output Format

Tabular output with columns:
- Type (`DIR` or `FILE`)
- Size (human-readable)
- Full path

```
================================================================================
Type       Size         Path
--------------------------------------------------------------------------------
FILE       1.5 GB       D:\Videos\large_file.mp4
FILE       850.2 MB     D:\Downloads\archive.zip
--------------------------------------------------------------------------------
Summary: 150 files, 10 folders
```

## PowerShell Piping Notes

```powershell
# Get largest files and read cache
advanced_search.exe -q --sort size --desc "*" | Get-Item | Get-Content

# Process last 20 lines
advanced_search.exe -q "query" | Get-Item | Get-Content | Select-Object -Last 20

# Using busybox tail
advanced_search.exe -q "query" | Get-Item | Get-Content | tail -n 20
```

## Common Workflows

### Find large files to clean up

```powershell
advanced_search.exe --sort size --desc --limit 20 "*"
```

### Find recently changed code files

```powershell
advanced_search.exe --sort modified --desc "*.rs"
```

### Find duplicate extensions

```powershell
advanced_search.exe --sort extension "*"
```