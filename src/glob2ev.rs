//! Glob-to-Everything query compiler
//!
//! Compiles Unix glob patterns (`*`, `**`, `?`, `[abc]`, `{a,b}`) into
//! Everything 1.5 native search expressions. Supports both forward slashes
//! (git bash) and backslashes (PowerShell) as input path separators.
//!
//! Everything 1.5's `*`/`**`/`?` semantics are already aligned with Unix glob,
//! so most patterns are transparently passed through with only `/` → `\`
//! normalization. Only `{a,b}` brace expansion and `[abc]` character classes
//! require compilation.

use std::fmt;

/// Maximum brace nesting depth (default).
const DEFAULT_MAX_NESTING: usize = 2;

/// Maximum brace nesting depth with `--crazy-nesting`.
const CRAZY_MAX_NESTING: usize = 4;

/// Result of compiling a glob pattern to an Everything query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobCompileResult {
    /// The compiled Everything search query string.
    pub query: String,
    /// Whether the caller should enable path matching mode
    /// (`SearchState::set_match_path`). True when the query contains `\` or `**`.
    pub needs_match_path: bool,
    /// Whether the compiled query uses `regex:` mode and the caller should
    /// enable regex on the search state.
    pub uses_regex: bool,
}

/// Errors that can occur during glob compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobCompileError {
    /// Brace nesting exceeds the allowed maximum depth.
    NestingTooDeep { depth: usize, max: usize },
    /// Unmatched opening brace `{` without closing `}`.
    UnmatchedBrace,
    /// Unmatched closing brace `}` without opening `{`.
    UnmatchedCloseBrace,
    /// Unmatched opening bracket `[` without closing `]`.
    UnmatchedBracket,
}

impl fmt::Display for GlobCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NestingTooDeep { depth, max } => {
                write!(
                    f,
                    "brace nesting depth {} exceeds maximum {} \
                     (use --crazy-nesting for up to 4 levels)",
                    depth, max
                )
            }
            Self::UnmatchedBrace => write!(f, "unmatched opening brace '{{' in glob pattern"),
            Self::UnmatchedCloseBrace => write!(f, "unmatched closing brace '}}' in glob pattern"),
            Self::UnmatchedBracket => write!(f, "unmatched opening bracket '[' in glob pattern"),
        }
    }
}

impl std::error::Error for GlobCompileError {}

/// Options for glob compilation.
#[derive(Debug, Clone)]
pub struct GlobCompileOptions {
    /// Maximum allowed brace nesting depth.
    pub max_nesting: usize,
}

impl Default for GlobCompileOptions {
    fn default() -> Self {
        Self {
            max_nesting: DEFAULT_MAX_NESTING,
        }
    }
}

impl GlobCompileOptions {
    /// Create options with crazy nesting enabled (4 levels).
    pub fn crazy_nesting() -> Self {
        Self {
            max_nesting: CRAZY_MAX_NESTING,
        }
    }
}

/// Compile a Unix glob pattern into an Everything 1.5 native search expression.
///
/// Accepts both `/` and `\` as path separators (for git bash and PowerShell
/// compatibility). All separators are normalized to `\` in the output.
///
/// # Compilation rules
///
/// | Glob pattern    | Everything query      | Strategy                  |
/// |-----------------|-----------------------|---------------------------|
/// | `*.ext`         | `*.ext`               | Direct pass-through       |
/// | `dir/*.ext`     | `dir\*.ext`           | `/` → `\` normalization   |
/// | `dir/**/*.ext`  | `dir\**\*.ext`        | `/` → `\` normalization   |
/// | `test?.txt`     | `test?.txt`           | Direct pass-through       |
/// | `{*.a,*.b}`     | `*.a \| *.b`          | Brace expansion → OR      |
/// | `[A-Z]*.rs`     | `wildcards:[A-Z]*.rs` | `wildcards:` modifier     |
/// | `[A-Z]?.rs`     | `regex:^[A-Z].\.rs$`  | PCRE fallback (? conflict)|
///
/// # Errors
///
/// Returns `GlobCompileError` for malformed patterns or excessive nesting.
pub fn glob_to_everything(
    glob: &str,
    opts: &GlobCompileOptions,
) -> Result<GlobCompileResult, GlobCompileError> {
    // Validate brackets first
    validate_brackets(glob)?;

    // Check brace nesting depth and validate braces
    let max_depth = measure_brace_depth(glob)?;
    if max_depth > opts.max_nesting {
        return Err(GlobCompileError::NestingTooDeep {
            depth: max_depth,
            max: opts.max_nesting,
        });
    }

    // Expand braces → multiple alternative patterns
    let patterns = expand_braces(glob)?;

    let has_char_class = patterns.iter().any(|p| contains_char_class(p));
    // In wildcards: mode, `?` matches `\` and `/` which differs from default.
    // If both [class] and ? are present, fall back to regex.
    let has_question = patterns.iter().any(|p| contains_question_outside_class(p));
    let needs_regex_fallback = has_char_class && has_question;

    let converted: Vec<String> = patterns
        .iter()
        .map(|p| {
            // Normalize path separators: / → backslash
            let q = normalize_separators(p);

            if needs_regex_fallback {
                // Convert glob → PCRE regex
                format!("regex:{}", glob_to_regex(&q))
            } else if has_char_class {
                format!("wildcards:{}", q)
            } else {
                q
            }
        })
        .collect();

    // Determine if path matching is needed
    let needs_match_path = converted
        .iter()
        .any(|q| q.contains('\\') || q.contains("**"));

    let query = converted.join(" | ");

    Ok(GlobCompileResult {
        query,
        needs_match_path,
        uses_regex: needs_regex_fallback,
    })
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Normalize `/` and `\\` to `\` for Everything path separators.
fn normalize_separators(s: &str) -> String {
    s.replace('/', "\\")
}

/// Check whether a pattern contains a character class `[...]` outside of
/// any brace group (for simplicity we scan the whole string).
fn contains_char_class(s: &str) -> bool {
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // skip escaped char
            chars.next();
        } else if c == '[' {
            return true;
        }
    }
    false
}

/// Check whether a pattern contains `?` outside of `[...]` character classes.
fn contains_question_outside_class(s: &str) -> bool {
    let mut in_class = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next(); // skip escaped
            }
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '?' if !in_class => return true,
            _ => {}
        }
    }
    false
}

/// Validate that all `[` brackets are properly closed.
fn validate_brackets(s: &str) -> Result<(), GlobCompileError> {
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            chars.next(); // skip escaped
        } else if c == '[' {
            // Find matching ]
            let mut found = false;
            while let Some(inner) = chars.next() {
                if inner == '\\' {
                    chars.next();
                } else if inner == ']' {
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(GlobCompileError::UnmatchedBracket);
            }
        }
    }
    Ok(())
}

/// Measure maximum brace nesting depth (e.g. `{a,{b,c}}` = 2).
/// Also validates matching braces.
fn measure_brace_depth(s: &str) -> Result<usize, GlobCompileError> {
    let mut depth: usize = 0;
    let mut max_depth: usize = 0;
    let mut chars = s.chars();

    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next(); // skip escaped
            }
            '[' => {
                // Skip until ] — brackets don't count for brace depth
                while let Some(inner) = chars.next() {
                    if inner == '\\' {
                        chars.next();
                    } else if inner == ']' {
                        break;
                    }
                }
            }
            '{' => {
                depth += 1;
                max_depth = max_depth.max(depth);
            }
            '}' => {
                if depth == 0 {
                    return Err(GlobCompileError::UnmatchedCloseBrace);
                }
                depth -= 1;
            }
            _ => {}
        }
    }

    if depth != 0 {
        return Err(GlobCompileError::UnmatchedBrace);
    }

    Ok(max_depth)
}

/// Expand brace alternatives: `{a,b,c}` → `["a", "b", "c"]`.
/// Supports nesting: `{src/{main,lib}.rs,*.toml}` → `["src/main.rs", "src/lib.rs", "*.toml"]`.
fn expand_braces(s: &str) -> Result<Vec<String>, GlobCompileError> {
    // Fast path: no braces
    if !s.contains('{') {
        return Ok(vec![s.to_string()]);
    }

    // Find the first top-level `{…}` group
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();

    // Find matching { } at top level (not inside [...])
    let mut brace_start = None;
    let mut depth = 0;
    let mut in_bracket = false;
    let mut i = 0;

    while i < len {
        match chars[i] {
            '\\' => {
                i += 1; // skip next
            }
            '[' if !in_bracket => in_bracket = true,
            ']' if in_bracket => in_bracket = false,
            '{' if !in_bracket => {
                if depth == 0 {
                    brace_start = Some(i);
                }
                depth += 1;
            }
            '}' if !in_bracket => {
                depth -= 1;
                if depth == 0 {
                    // Found matching pair: brace_start..=i
                    let start = brace_start.unwrap();
                    let prefix = &chars[..start];
                    let suffix = &chars[i + 1..];
                    let inner = &chars[start + 1..i];

                    // Split inner by top-level commas
                    let alternatives = split_top_level_commas(inner);

                    // For each alternative, form prefix + alt + suffix, then recurse
                    let mut results = Vec::new();
                    for alt in &alternatives {
                        let combined: String = prefix
                            .iter()
                            .chain(alt.iter())
                            .chain(suffix.iter())
                            .collect();
                        results.extend(expand_braces(&combined)?);
                    }
                    return Ok(results);
                }
            }
            _ => {}
        }
        i += 1;
    }

    // No complete brace group found (shouldn't happen if validate passed)
    Ok(vec![s.to_string()])
}

/// Split a char slice by commas at depth 0 (not inside nested `{}`  or `[]`).
fn split_top_level_commas(chars: &[char]) -> Vec<Vec<char>> {
    let mut parts: Vec<Vec<char>> = Vec::new();
    let mut current: Vec<char> = Vec::new();
    let mut depth = 0;
    let mut in_bracket = false;
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '\\' => {
                current.push(chars[i]);
                if i + 1 < chars.len() {
                    i += 1;
                    current.push(chars[i]);
                }
            }
            '[' if !in_bracket => {
                in_bracket = true;
                current.push(chars[i]);
            }
            ']' if in_bracket => {
                in_bracket = false;
                current.push(chars[i]);
            }
            '{' if !in_bracket => {
                depth += 1;
                current.push(chars[i]);
            }
            '}' if !in_bracket => {
                depth -= 1;
                current.push(chars[i]);
            }
            ',' if depth == 0 && !in_bracket => {
                parts.push(std::mem::take(&mut current));
            }
            _ => {
                current.push(chars[i]);
            }
        }
        i += 1;
    }
    parts.push(current);
    parts
}

/// Convert a glob pattern (already with `\` separators) to a PCRE regex string.
/// Used as fallback when `[class]` and `?` co-exist.
fn glob_to_regex(glob: &str) -> String {
    let mut regex = String::with_capacity(glob.len() * 2);
    regex.push('^');

    let chars: Vec<char> = glob.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            '\\' if i + 1 < len && chars[i + 1] == '\\' => {
                // Escaped backslash → literal path separator
                regex.push_str(r"[/\\]");
                i += 1;
            }
            '\\' if i + 1 < len && is_glob_meta(chars[i + 1]) => {
                // Escaped glob metacharacter → literal
                regex_escape_char(chars[i + 1], &mut regex);
                i += 1;
            }
            '\\' => {
                // Path separator
                regex.push_str(r"[/\\]");
            }
            '*' if i + 1 < len && chars[i + 1] == '*' => {
                // ** = match anything including path separators
                regex.push_str(".*");
                i += 1;
                // Skip trailing separator after **
                if i + 1 < len && (chars[i + 1] == '\\' || chars[i + 1] == '/') {
                    i += 1;
                }
            }
            '*' => {
                // * = match anything except path separator
                regex.push_str(r"[^/\\]*");
            }
            '?' => {
                // ? = match single char except path separator
                regex.push_str(r"[^/\\]");
            }
            '[' => {
                // Character class — pass through mostly as-is
                regex.push('[');
                i += 1;
                // Handle negation: [! → [^
                if i < len && chars[i] == '!' {
                    regex.push('^');
                    i += 1;
                }
                while i < len && chars[i] != ']' {
                    regex.push(chars[i]);
                    i += 1;
                }
                if i < len {
                    regex.push(']');
                }
            }
            '.' => regex.push_str(r"\."),
            '+' | '(' | ')' | '|' | '^' | '$' | '@' | '%' => {
                regex.push('\\');
                regex.push(chars[i]);
            }
            _ => regex.push(chars[i]),
        }
        i += 1;
    }

    regex.push('$');
    regex
}

fn is_glob_meta(c: char) -> bool {
    matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | ',')
}

fn regex_escape_char(c: char, out: &mut String) {
    if ".*+?()[]{}|^$\\".contains(c) {
        out.push('\\');
    }
    out.push(c);
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(glob: &str) -> GlobCompileResult {
        glob_to_everything(glob, &GlobCompileOptions::default()).unwrap()
    }

    fn compile_crazy(glob: &str) -> GlobCompileResult {
        glob_to_everything(glob, &GlobCompileOptions::crazy_nesting()).unwrap()
    }

    // ---- Direct pass-through (no conversion needed) ----

    #[test]
    fn passthrough_star_ext() {
        let r = compile("*.rs");
        assert_eq!(r.query, "*.rs");
        assert!(!r.needs_match_path);
        assert!(!r.uses_regex);
    }

    #[test]
    fn passthrough_question_mark() {
        let r = compile("test?.txt");
        assert_eq!(r.query, "test?.txt");
        assert!(!r.needs_match_path);
        assert!(!r.uses_regex);
    }

    // ---- Path separator normalization ----

    #[test]
    fn forward_slash_to_backslash() {
        let r = compile("src/**/*.rs");
        assert_eq!(r.query, "src\\**\\*.rs");
        assert!(r.needs_match_path);
        assert!(!r.uses_regex);
    }

    #[test]
    fn backslash_preserved() {
        let r = compile("src\\**\\*.rs");
        assert_eq!(r.query, "src\\**\\*.rs");
        assert!(r.needs_match_path);
    }

    #[test]
    fn mixed_separators() {
        let r = compile("src/sub\\dir/*.rs");
        assert_eq!(r.query, "src\\sub\\dir\\*.rs");
        assert!(r.needs_match_path);
    }

    #[test]
    fn single_dir_star() {
        let r = compile("dir/*");
        assert_eq!(r.query, "dir\\*");
        assert!(r.needs_match_path);
    }

    #[test]
    fn double_star_prefix() {
        let r = compile("**/config.json");
        assert_eq!(r.query, "**\\config.json");
        assert!(r.needs_match_path);
    }

    #[test]
    fn trailing_slash() {
        let r = compile("dir/");
        assert_eq!(r.query, "dir\\");
        assert!(r.needs_match_path);
    }

    // ---- Brace expansion ----

    #[test]
    fn brace_expansion_simple() {
        let r = compile("{*.rs,*.toml}");
        assert_eq!(r.query, "*.rs | *.toml");
        assert!(!r.needs_match_path);
    }

    #[test]
    fn brace_expansion_three() {
        let r = compile("{*.rs,*.toml,*.md}");
        assert_eq!(r.query, "*.rs | *.toml | *.md");
    }

    #[test]
    fn brace_expansion_with_prefix() {
        let r = compile("src/{main,lib}.rs");
        assert_eq!(r.query, "src\\main.rs | src\\lib.rs");
        assert!(r.needs_match_path);
    }

    #[test]
    fn brace_expansion_nested_2_levels() {
        let r = compile("{src/{main,lib}.rs,*.toml}");
        assert_eq!(r.query, "src\\main.rs | src\\lib.rs | *.toml");
    }

    #[test]
    fn brace_nesting_3_levels_default_fails() {
        let result = glob_to_everything("{a,{b,{c,d}}}", &GlobCompileOptions::default());
        assert!(matches!(
            result,
            Err(GlobCompileError::NestingTooDeep { depth: 3, max: 2 })
        ));
    }

    #[test]
    fn brace_nesting_4_levels_crazy() {
        let r = compile_crazy("{a,{b,{c,{d,e}}}}");
        // Should expand to: a | b | c | d | e
        assert_eq!(r.query, "a | b | c | d | e");
    }

    #[test]
    fn brace_nesting_5_levels_crazy_fails() {
        let result = glob_to_everything("{a,{b,{c,{d,{e,f}}}}}", &GlobCompileOptions::crazy_nesting());
        assert!(matches!(
            result,
            Err(GlobCompileError::NestingTooDeep { depth: 5, max: 4 })
        ));
    }

    // ---- Character classes ----

    #[test]
    fn char_class_wildcards_modifier() {
        let r = compile("[A-Z]*.rs");
        assert_eq!(r.query, "wildcards:[A-Z]*.rs");
        assert!(!r.uses_regex);
    }

    #[test]
    fn char_class_with_question_regex_fallback() {
        let r = compile("[A-Z]?.rs");
        assert!(r.uses_regex);
        assert!(r.query.starts_with("regex:"));
    }

    // ---- needs_match_path detection ----

    #[test]
    fn no_path_for_simple_pattern() {
        let r = compile("*.rs");
        assert!(!r.needs_match_path);
    }

    #[test]
    fn path_for_directory_pattern() {
        let r = compile("src/*.rs");
        assert!(r.needs_match_path);
    }

    #[test]
    fn path_for_double_star() {
        let r = compile("**/*.rs");
        assert!(r.needs_match_path);
    }

    // ---- Error cases ----

    #[test]
    fn unmatched_brace() {
        let result = glob_to_everything("{*.rs,*.toml", &GlobCompileOptions::default());
        assert!(matches!(result, Err(GlobCompileError::UnmatchedBrace)));
    }

    #[test]
    fn unmatched_close_brace() {
        let result = glob_to_everything("*.rs}", &GlobCompileOptions::default());
        assert!(matches!(result, Err(GlobCompileError::UnmatchedCloseBrace)));
    }

    #[test]
    fn unmatched_bracket() {
        let result = glob_to_everything("[A-Z", &GlobCompileOptions::default());
        assert!(matches!(result, Err(GlobCompileError::UnmatchedBracket)));
    }

    // ---- Regex fallback content ----

    #[test]
    fn regex_fallback_generates_valid_pattern() {
        let r = compile("[A-Z]?.rs");
        // Should be something like regex:^[A-Z][^/\\]\.rs$
        assert!(r.query.contains("[A-Z]"));
        assert!(r.query.contains(r"\.rs"));
        assert!(r.query.starts_with("regex:^"));
        assert!(r.query.ends_with('$'));
    }

    // ---- Docs/glob2eparser.md mapping table ----

    #[test]
    fn docs_mapping_star_rs() {
        assert_eq!(compile("*.rs").query, "*.rs");
    }

    #[test]
    fn docs_mapping_src_recursive() {
        assert_eq!(compile("src/**/*.rs").query, "src\\**\\*.rs");
    }

    #[test]
    fn docs_mapping_question() {
        assert_eq!(compile("test?.txt").query, "test?.txt");
    }

    #[test]
    fn docs_mapping_src_single_dir() {
        assert_eq!(compile("src/*.rs").query, "src\\*.rs");
    }

    #[test]
    fn docs_mapping_brace_rs_toml() {
        assert_eq!(compile("{*.rs,*.toml}").query, "*.rs | *.toml");
    }

    #[test]
    fn docs_mapping_docs_recursive_md() {
        assert_eq!(compile("docs/**/*.md").query, "docs\\**\\*.md");
    }

    #[test]
    fn docs_mapping_double_star_config() {
        assert_eq!(compile("**/config.json").query, "**\\config.json");
    }

    #[test]
    fn docs_mapping_char_class_upper() {
        assert_eq!(compile("[A-Z]*.rs").query, "wildcards:[A-Z]*.rs");
    }
}
