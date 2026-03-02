---
name: everything-file-attributes
description: Query file/folder attributes, sizes, and run counts using Everything SDK. Use when you need detailed metadata about a specific path on Windows. Requires Everything 1.5.
dependencies: Everything 1.5 (voidtools)
---

# Everything File Attributes

Query file and folder attributes, sizes, and run counts using the Everything SDK.

## When to Use

- Get detailed attributes for a specific file or folder
- Check folder size quickly
- View file run count (times opened from Everything)
- Get comprehensive metadata for a path

## Prerequisites

- Everything 1.5 must be running (Download: https://www.voidtools.com/forum/viewtopic.php?f=12&t=9787)
- Binary location: `.\target\debug\file_attrs.exe` or `.\target\release\file_attrs.exe`

## Usage

```powershell
# Basic usage
.\target\debug\file_attrs.exe <PATH>

# Example
.\target\debug\file_attrs.exe "C:\Windows"
```

## Examples

```powershell
# Get attributes of a folder
.\target\debug\file_attrs.exe "C:\Windows"

# Get attributes of a file
.\target\debug\file_attrs.exe "D:\Projects\main.rs"

# Get attributes of user profile
.\target\debug\file_attrs.exe "$env:USERPROFILE"

# Check a specific document
.\target\debug\file_attrs.exe "C:\Users\$env:USERNAME\Documents\report.pdf"
```

## Output

The tool provides:

### 1. File Attributes
Raw attribute flags in hexadecimal format with decoded flags:
- `READONLY` - Read-only file
- `HIDDEN` - Hidden file
- `SYSTEM` - System file
- `DIRECTORY` - Directory/folder
- `ARCHIVE` - Archive bit set
- `COMPRESSED` - Compressed file/folder
- `ENCRYPTED` - Encrypted file/folder
- `SYMLINK/REPARSE` - Symbolic link or reparse point

### 2. Folder Size
Total size of folder contents (for directories)

### 3. Run Count
Number of times the file/folder was opened from Everything

### 4. Indexed Information
Additional metadata from Everything index:
- Path
- Type (File/Folder)
- Size (for files)
- Created date
- Modified date
- Attributes

## Example Output

```
Connecting to Everything...

Querying: C:\Windows
============================================================

File Attributes: 0x00000016
  - DIRECTORY
  - ARCHIVE
  - HIDDEN

------------------------------------------------------------
Folder Size: 45.2 GB
------------------------------------------------------------
Run Count: 42 (times opened from Everything)
============================================================
Searching for path in Everything index...

Found 1 result(s):

Path: C:\Windows
  Type: Folder
  Created: 2023-01-15 10:30:00
  Modified: 2026-02-28 15:45:22
  Attributes: 0x00000016
```

## PowerShell Piping Notes

Since this tool outputs formatted text directly:

```powershell
# Capture output to variable
$output = .\target\debug\file_attrs.exe "C:\Windows" 2>&1

# Filter specific lines
.\target\debug\file_attrs.exe "C:\Windows" | Select-String "Size"

# Export to file
.\target\debug\file_attrs.exe "C:\Windows" | Out-File "attrs.txt"
```

## Common Use Cases

### Check folder size before cleanup

```powershell
.\target\debug\file_attrs.exe "C:\Temp"
.\target\debug\file_attrs.exe "$env:LOCALAPPDATA\Temp"
```

### Check file attributes

```powershell
.\target\debug\file_attrs.exe "D:\Secret\document.txt"
# Look for HIDDEN, SYSTEM, or ENCRYPTED flags
```

### Find frequently used files

Higher run counts indicate frequently accessed files:
```
Run Count: 156 (times opened from Everything)
```

## Error Handling

If the path is not in Everything's index:
```
Path not found in Everything index.
Note: The path might not be indexed by Everything.
```

If Everything is not running:
```
Error: Could not connect to Everything

Make sure Everything 1.5 is running.
```