---
name: everything-search-syntax
description: Everything 1.5a native search syntax quick reference. Use when constructing search queries for Everything file search — includes modifiers, operators, wildcards, path matching rules, and sorting syntax.
dependencies: Everything 1.5 (voidtools)
---

# Everything 1.5a Search Syntax Quick Reference

Comprehensive reference for Everything 1.5a native search expression syntax.

## When to Use

- Constructing search queries for Everything file search
- Understanding wildcard behavior differences between Everything 1.4 and 1.5
- Using search modifiers for filtering (extension, path, regex)
- Combining multiple search conditions with operators
- Troubleshooting search results or unexpected matching behavior

## Modifiers

| Modifier | Description | Example |
|----------|-------------|---------|
| `ext:rs` | Filter by file extension | `ext:rs` → all `.rs` files |
| `path:dir\` | Limit to path prefix | `path:src\` → files under `src\` |
| `parent:dir` | Limit to **direct** parent directory | `parent:src ext:rs` → `.rs` files directly in `src\` |
| `regex:pattern` | PCRE regex matching | `regex:^test.*\.rs$` |
| `wildcards:pattern` | Enable content wildcards (adds `[set]`, `#`, `\` escape) | `wildcards:[A-Z]*.rs` |
| `wfn:pattern` | FindFirstFile wildcards (filename-level only) | `wfn:*.pdf` |
| `case:` | Enable case-sensitive matching | `case:README` |
| `nocase:` | Force case-insensitive matching | `nocase:readme` |
| `wholeword:` | Match whole words only | `wholeword:test` |

## Operators

| Operator | Description | Example |
|----------|-------------|---------|
| ` ` (space) | AND (implicit) | `ext:rs test` → `.rs` files containing "test" |
| `\|` | OR | `ext:rs \| ext:toml` |
| `!` | NOT | `ext:rs !test` → `.rs` files NOT matching "test" |
| `""` | Exact phrase | `"hello world"` |

## Wildcards (Default Search — Filename Wildcards)

> **Important**: Everything 1.5 changed `*` behavior from 1.4.

| Wildcard | Matches | Note |
|----------|---------|------|
| `*` | Any characters **except** `\` path separator | Changed in 1.5 (1.4: matched `\` too) |
| `**` | Any characters **including** `\`, auto-enables path matching | New semantic in 1.5 |
| `?` | Single character **except** `\` | Consistent across versions |

### Wildcards Under `wildcards:` Modifier (Content Wildcards)

| Wildcard | Matches |
|----------|---------|
| `*` | Any characters zero or more times |
| `?` | Single character **including** `/` and `\` |
| `#` | Single digit (0-9) |
| `[set]` | Character in set (e.g. `[a-z]`, `[ABC]`) |
| `[!set]` | Character NOT in set |
| `\` | Escape character (C-style, e.g. `\x0D`) |

> ⚠️ Under `wildcards:`, `?` matches path separators — different from default! If you need `[class]` and `?` together without crossing separators, use `regex:` instead.

## Path Matching

### Auto-Trigger Rules

Path matching (matching against full path instead of just filename) is **automatically** activated when:

1. Query contains `\` — e.g. `src\*.rs`
2. Query uses `**` — e.g. `**\config.json`
3. Manually enabled via SDK: `Everything3_SetSearchMatchPath`

### Trailing `\` Behavior

A query ending with `\` auto-appends `**`:
```
dir\   →  dir\**   (matches all files/folders under dir)
```

## Glob-to-Everything Compilation

The `--glob` CLI option compiles Unix glob patterns to Everything native expressions:

| Glob Pattern | Everything Query | Strategy |
|-------------|-----------------|----------|
| `*.rs` | `*.rs` | Direct pass-through |
| `src/**/*.rs` | `src\**\*.rs` | `/` → `\` normalization |
| `test?.txt` | `test?.txt` | Direct pass-through |
| `dir/*` | `dir\*` | `/` → `\` normalization |
| `{*.rs,*.toml}` | `*.rs \| *.toml` | Brace expansion → OR |
| `[A-Z]*.rs` | `wildcards:[A-Z]*.rs` | `wildcards:` modifier |
| `[A-Z]?.rs` | `regex:^[A-Z][^/\\]\.rs$` | PCRE fallback (? conflict) |

### Brace Nesting Limits

- Default: 2 levels (e.g. `{src/{main,lib}.rs,*.toml}`)
- With `--crazy-nesting`: 4 levels
- Beyond max: error with descriptive message

## Sorting

| Sort Value | Description |
|-----------|-------------|
| `sort:name` | By filename |
| `sort:size` | By file size |
| `sort:dm` | By date modified |
| `sort:dc` | By date created |
| `sort:path` | By full path |

## INI Settings (Advanced)

| Setting | Default | Description |
|---------|---------|-------------|
| `wildcards_star_all=true` | `false` | Restore 1.4 behavior: `*` matches `\` |

## Examples

```
# Find all Rust source files
ext:rs

# Find files in src/ directory (direct children)
parent:src ext:rs

# Find files anywhere under src/
path:src\ ext:rs

# Find large PDF files (combine with sorting)
ext:pdf sort:size

# Case-sensitive search for README
case:README

# Find config files across all directories
**\config.json

# Multiple extensions
ext:rs | ext:toml | ext:md

# Exclude test files
ext:rs !test

# PCRE regex for complex patterns
regex:^[A-Z][a-z]+\.rs$

# Wildcards with character classes
wildcards:[A-Z]*.rs
```

## Sources

- [voidtools forum t=9795](https://www.voidtools.com/forum/viewtopic.php?t=9795) — `*` behavior change in 1.5
- [voidtools forum t=16915](https://www.voidtools.com/forum/viewtopic.php?t=16915) — Path matching trigger rules
- [voidtools forum t=9994](https://www.voidtools.com/forum/viewtopic.php?t=9994) — INI settings reference
- [voidtools forum t=10860](https://www.voidtools.com/forum/viewtopic.php?t=10860) — Search modifiers reference
