use std::collections::HashMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Local};

use crate::core::config::DEFAULT_DATE_FORMAT;
use crate::util::fs_kind::Format;

/// The values every `{token}` in one operation resolves to.
///
/// Built **once per operation** and threaded through every interpolation it
/// does. Two reasons, and the first is correctness rather than speed:
/// interpolation runs per path segment and per file, so a clock sampled there
/// lets a create that spans midnight name the folder with one date and the
/// files inside it with another, and the plan a user approved differ from the
/// plan that is committed.
///
/// The second is that formatting four date strings per file, on a template with
/// a hundred of them, is a hundred times more work than the answer needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderContext {
    /// `{date}`, as `config.date_format` renders it.
    pub date: String,
    pub yyyy: String,
    pub mm: String,
    pub dd: String,
    /// `{id}`, when there is a project to take one from — the ID a create is
    /// about to mint, or the one an apply target already carries. `None`
    /// leaves `{id}` literal, because an apply target need not be a project
    /// and inventing a number there would be worse than leaving the token.
    pub id: Option<String>,
}

impl RenderContext {
    /// Sample the clock once.
    pub fn now(date_format: &str) -> Self {
        Self::at(Local::now(), date_format)
    }

    /// The date tokens of one given moment.
    ///
    /// A `date_format` written into `config.toml` by hand that no date fills
    /// in renders as [`DEFAULT_DATE_FORMAT`], said once per process: the
    /// file is read leniently, and a create must not die on one bad setting.
    /// `config set` refuses such a format before it is stored.
    pub fn at(now: DateTime<Local>, date_format: &str) -> Self {
        let date = crate::util::time::format_date(&now, date_format).unwrap_or_else(|| {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                crate::util::diag::warn(format!(
                    "date_format '{date_format}' in config.toml is not a format fastf can \
                     render, so {{date}} is written as {DEFAULT_DATE_FORMAT}; \
                     `fastf config set date-format` sets one it can"
                ));
            });
            now.format(DEFAULT_DATE_FORMAT).to_string()
        });
        Self {
            date,
            yyyy: now.format("%Y").to_string(),
            mm: now.format("%m").to_string(),
            dd: now.format("%d").to_string(),
            id: None,
        }
    }

    /// The same context, resolving `{id}` to `id`.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The built-in token `name` resolves to, if it is one.
    fn builtin(&self, name: &str) -> Option<&str> {
        match name {
            "date" => Some(&self.date),
            "YYYY" => Some(&self.yyyy),
            "MM" => Some(&self.mm),
            "DD" => Some(&self.dd),
            "id" => self.id.as_deref(),
            _ => None,
        }
    }
}

/// Substitute `{token}` placeholders in `pattern`. Built-in tokens
/// (`{date}`, `{YYYY}`, `{MM}`, `{DD}`, and `{id}` when the context has one)
/// resolve from `ctx`; everything else comes from `vars`. Unrecognized tokens
/// are left literal.
///
/// This is the raw form, used for file contents where `__` sequences (e.g.
/// Python's `__init__`, `__version__`) must be preserved exactly.
///
/// **One left-to-right pass, and a substituted value is never re-scanned.** A
/// `String::replace` per variable, in `HashMap` order, would expand a value
/// that happens to contain `{another_token}` or not depending on which order
/// the map iterates in — different runs of the same create could produce
/// different names.
pub fn interpolate_with(
    pattern: &str,
    vars: &HashMap<String, String>,
    ctx: &RenderContext,
) -> String {
    let mut out = String::with_capacity(pattern.len());
    let bytes = pattern.as_bytes();
    let mut i = 0;

    while i < pattern.len() {
        if bytes[i] != b'{' {
            // Copy through to the next `{`, or to the end.
            let next = pattern[i..]
                .find('{')
                .map(|at| i + at)
                .unwrap_or(pattern.len());
            out.push_str(&pattern[i..next]);
            i = next;
            continue;
        }
        // `{` with no `}` after it is literal text, not an unterminated token.
        let Some(close) = pattern[i..].find('}').map(|at| i + at) else {
            out.push_str(&pattern[i..]);
            break;
        };
        let name = &pattern[i + 1..close];
        match ctx
            .builtin(name)
            .or_else(|| vars.get(name).map(String::as_str))
        {
            Some(value) => {
                out.push_str(value);
                i = close + 1;
            }
            // An unrecognized span is not a token: its `{` is literal text,
            // and the scan goes on from the next character, so a `{name}`
            // inside `fn main() { … {name} … }` is still found.
            None => match pattern[i + 1..close].rfind('{') {
                // Only the last `{` before this `}` can open a token, so
                // everything up to it is text, copied in one step.
                Some(at) => {
                    let inner = i + 1 + at;
                    let name = &pattern[inner + 1..close];
                    let known = ctx.builtin(name).is_some() || vars.contains_key(name);
                    // `{{name}}` is another language's own syntax (Mustache,
                    // Jinja, a format string's escaped braces) and stays as
                    // written, as it always has.
                    let doubled = bytes[inner - 1] == b'{' && bytes.get(close + 1) == Some(&b'}');
                    if known && doubled {
                        out.push_str(&pattern[i..=close]);
                        i = close + 1;
                    } else {
                        out.push_str(&pattern[i..inner]);
                        i = inner;
                    }
                }
                // No `{` inside: an unrecognized token, left exactly as
                // written.
                None => {
                    out.push_str(&pattern[i..=close]);
                    i = close + 1;
                }
            },
        }
    }

    out
}

/// [`interpolate_with`], sampling the clock itself.
///
/// For the callers that render one string and have no operation to hang a
/// context on. Anything that renders more than one string should build a
/// [`RenderContext`] and use `interpolate_with`, or its outputs can disagree
/// about what day it is.
pub fn interpolate(pattern: &str, vars: &HashMap<String, String>, date_format: &str) -> String {
    interpolate_with(pattern, vars, &RenderContext::now(date_format))
}

/// Refuse a `{token}` in `register_naming_pattern` that nothing fills: it is
/// written into the folder's name as it stands, in the place of what was
/// meant. `config set` asks, and so does a rename, for a file written by hand.
pub fn check_register_pattern(pattern: &str) -> Result<()> {
    const KNOWN: [&str; 6] = ["date", "YYYY", "MM", "DD", "id", "name"];
    let mut rest = pattern;
    while let Some(close) = rest.find('}') {
        if let Some(open) = rest[..close].rfind('{') {
            let token = &rest[open..=close];
            if !KNOWN.contains(&&rest[open + 1..close]) {
                bail!(
                    "register_naming_pattern holds {token}, which fastf does not fill. The \
                     tokens are {{date}}, {{YYYY}}, {{MM}}, {{DD}}, {{id}} and {{name}}"
                );
            }
            // Doubled braces stay as written (`interpolate_with`).
            if rest[..open].ends_with('{') && rest[close + 1..].starts_with('}') {
                bail!(
                    "register_naming_pattern holds {{{token}}}, which fastf writes as it \
                     stands. Write {token} to have it filled"
                );
            }
        }
        rest = &rest[close + 1..];
    }
    Ok(())
}

/// Characters that act as separators in a name.
///
/// An empty variable leaves the separators on *both* sides of it stranded, so
/// these are the characters a collapse has to consider. Kept deliberately small:
/// a dot is not included, because collapsing one would eat file extensions.
const NAME_SEPARATORS: [char; 2] = ['_', '-'];

fn is_name_separator(c: char) -> bool {
    NAME_SEPARATORS.contains(&c)
}

/// A name as a query compares it: lowercase, with a space, `_` or `-` all the
/// same separator. A transform writes `Cloud_One` for the `Cloud One` that was
/// typed, and typing it again has to find it, by name and in free text alike.
pub fn loose_name(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c == ' ' || c == '-' { '_' } else { c })
        .collect()
}

/// Interpolate a *name* — identical to [`interpolate`], then tidy the separators
/// an empty variable leaves behind. Use this for folder and file *names*, never
/// for file contents.
///
/// A run of two or more separators collapses to the **last** one, and runs at
/// either end are dropped entirely. "Last wins" is what makes a mixed run come
/// out right: in `{user}_{artist}-{title}` with no artist, the `_` belonged to
/// the variable that vanished and the `-` is the one the author meant to sit
/// between the surviving parts, so `french_-Seeping` becomes `french-Seeping`.
///
/// Single separators are never touched, so a date like `2026-07-28` passes
/// through unchanged.
pub fn interpolate_name(
    pattern: &str,
    vars: &HashMap<String, String>,
    date_format: &str,
) -> String {
    interpolate_name_with(pattern, vars, &RenderContext::now(date_format))
}

/// [`interpolate_name`] against a prepared context.
pub fn interpolate_name_with(
    pattern: &str,
    vars: &HashMap<String, String>,
    ctx: &RenderContext,
) -> String {
    let raw = interpolate_with(pattern, vars, ctx);

    let mut out = String::with_capacity(raw.len());
    let mut pending: Option<char> = None;
    for c in raw.chars() {
        if is_name_separator(c) {
            // Remember only the most recent separator of the run.
            pending = Some(c);
        } else {
            if let Some(sep) = pending.take() {
                // A run before any real content is a leading run — drop it.
                if !out.is_empty() {
                    out.push(sep);
                }
            }
            out.push(c);
        }
    }
    // `pending` still set here means the name ended in separators; dropping it
    // trims the trailing run.
    out
}

/// Recover a numeric ID from a folder name by locating a `<prefix><digits>`
/// token (e.g. `parse_id_token("2026-04-19_Foo_ID0030", "ID")` → `Some(30)`).
///
/// Zero-padding is ignored — the value is what matters, so `ID007` and `ID0030`
/// yield `7` and `30`. Scans left-to-right and returns the first occurrence of
/// the prefix that is immediately followed by at least one ASCII digit. Returns
/// `None` when the prefix is empty or no digit-bearing token is found.
///
/// This is the **only** place folder names still influence identity — used by
/// `fastf register` to seed a metadata-less folder's ID. Discovery never calls it.
pub fn parse_id_token(name: &str, prefix: &str) -> Option<u64> {
    if prefix.is_empty() {
        return None;
    }
    let mut search_start = 0;
    while let Some(rel) = name[search_start..].find(prefix) {
        let after = search_start + rel + prefix.len();
        let digits: String = name[after..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !digits.is_empty() {
            return digits.parse::<u64>().ok();
        }
        // Prefix without trailing digits — keep scanning past this occurrence.
        search_start = after;
        if search_start >= name.len() {
            break;
        }
    }
    None
}

/// Extract the numeric value from a formatted ID string by reading its trailing
/// run of ASCII digits (e.g. `id_value("ID0030")` → `Some(30)`). Prefix-agnostic
/// so it works across templates with different ID prefixes — used to compute the
/// counter self-heal floor (`library::max_id`). Returns `None` when the string
/// has no trailing digits.
///
/// **Ids containing a hyphen are rejected outright**, so the trailing digits of a
/// UUID-shaped id can never be read as a number and raise the counter floor.
pub fn id_value(id: &str) -> Option<u64> {
    if id.contains('-') {
        return None;
    }
    let bytes = id.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == bytes.len() {
        return None;
    }
    id[i..].parse::<u64>().ok()
}

/// MS-DOS device names, still reserved by Win32 today. A file or folder called
/// any of these — with or without an extension — cannot be created, and the
/// error Windows returns says nothing useful about why.
const RESERVED_DEVICE_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "CONIN$",
    "CONOUT$",
];

// **The Windows rules for one name, written once.** `sanitize_name` repairs a
// name by them and `windows_refuses` refuses one by them; a second list
// anywhere would let the two drift, and a name fastf repairs one way it would
// then refuse another.

/// A character no Windows file or folder name may hold: the separators and
/// wildcards Win32 reserves, and the control characters.
fn illegal_on_windows(c: char) -> bool {
    matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20
}

/// The characters Windows strips from the end of a name, so a name ending in
/// one lands on disk as another name.
const STRIPPED_AT_THE_END: [char; 2] = [' ', '.'];

/// The part of `name` before its first dot, when that is a reserved device
/// name: Windows reserves `AUX` and `aux.md` alike.
fn reserved_stem(name: &str) -> Option<&str> {
    let stem = name.split('.').next().unwrap_or(name);
    RESERVED_DEVICE_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
        .then_some(stem)
}

/// Why Windows cannot hold `name` as a file or folder name, in words, or
/// `None` when it can. `name` is one component, never a path.
///
/// Asked on every platform: a base is often a drive Windows reads too, and
/// a name it cannot open there is a file nobody on Windows can open, copy
/// or delete.
pub fn windows_refuses(name: &str) -> Option<String> {
    if let Some(c) = name.chars().find(|&c| illegal_on_windows(c)) {
        return Some(if (c as u32) < 0x20 {
            "it holds a control character, which Windows does not allow in a name".to_string()
        } else {
            format!("it holds '{c}', which Windows does not allow in a name")
        });
    }
    if name.ends_with(STRIPPED_AT_THE_END) {
        return Some(
            "it ends in a dot or a space, which Windows strips, so it would land as another name"
                .to_string(),
        );
    }
    reserved_stem(name).map(|stem| {
        format!("'{stem}' is a device name Windows reserves, with or without an extension")
    })
}

/// Why a FAT or an exFAT volume cannot keep `name` as it is, in words, or
/// `None` when it can. Both refuse what Windows refuses in a name's
/// characters (`illegal_on_windows`). The end of a name is the driver's
/// doing: Linux drops a dot there on both and a space on FAT, while Windows
/// keeps both, written by the exact path fastf uses (tried on a real stick).
/// A device name is not asked, since only Windows reserves one. `name` is one
/// component, never a path.
pub fn fat_refuses(name: &str, format: Format) -> Option<String> {
    if let Some(c) = name.chars().find(|&c| illegal_on_windows(c)) {
        return Some(if (c as u32) < 0x20 {
            "the filesystem there does not allow a control character in a name".to_string()
        } else {
            format!("the filesystem there does not allow '{c}' in a name")
        });
    }
    match name.chars().last() {
        _ if cfg!(windows) => None,
        Some('.') => Some(
            "the filesystem there drops a dot at the end of a name, so it would land as \
             another name"
                .to_string(),
        ),
        Some(' ') if format == Format::Fat => {
            Some("the filesystem there does not keep a space at the end of a name".to_string())
        }
        _ => None,
    }
}

/// Sanitize a string for use as a folder/file name component.
///
/// Beyond the outright-illegal characters, this covers the two Windows
/// behaviours that corrupt a name silently rather than failing loudly:
///
/// - **Trailing dots and spaces** are stripped by the filesystem itself, so
///   `"Draft ."` lands on disk as `"Draft"`. fastf would then have recorded a
///   folder name that does not match reality, and every later lookup, rename or
///   move against it would miss.
/// - **Reserved device names** (`CON`, `NUL`, `COM1`, …) cannot be used at all,
///   extension or not, so an underscore is appended.
///
/// Applied on every platform, not only Windows: a project created on Linux and
/// later opened on Windows needs a name that works in both places, and a
/// template should not produce different folder names depending on where it runs.
/// What it returns, when not empty, is a name [`windows_refuses`] accepts.
pub fn sanitize_name(s: &str) -> String {
    let replaced: String = s
        .chars()
        .map(|c| if illegal_on_windows(c) { '_' } else { c })
        .collect();

    // Doing the trim here keeps the recorded name and the name on disk
    // identical. It also reduces ".." to the empty string, which callers such as
    // `rename_project_inner` already reject.
    let trimmed = replaced.trim_end_matches(STRIPPED_AT_THE_END);

    if let Some(stem) = reserved_stem(trimmed) {
        // `CON` → `CON_`, `CON.txt` → `CON_.txt`.
        return format!("{}_{}", stem, &trimmed[stem.len()..]);
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_after_a_literal_brace_is_still_filled() {
        let vars = vars_of(&[("name", "demo"), ("author", "Jo")]);
        let ctx = RenderContext::now("%Y-%m-%d");
        assert_eq!(
            interpolate_with(
                "fn main() {\n    println!(\"Hello from {name}!\");\n}\n",
                &vars,
                &ctx
            ),
            "fn main() {\n    println!(\"Hello from demo!\");\n}\n"
        );
        assert_eq!(
            interpolate_with("authors = [{name = \"{author}\"}]", &vars, &ctx),
            "authors = [{name = \"Jo\"}]"
        );
        assert_eq!(interpolate_with("{{name}}", &vars, &ctx), "{{name}}");
        assert_eq!(
            interpolate_with("x {{{name}}} y", &vars, &ctx),
            "x {{{name}}} y"
        );
        assert_eq!(interpolate_with("{{name} }", &vars, &ctx), "{demo }");
        assert_eq!(
            interpolate_with("{a {nope} b}", &vars, &ctx),
            "{a {nope} b}"
        );
        let wide = "{".repeat(60_000) + "}";
        let started = std::time::Instant::now();
        assert_eq!(interpolate_with(&wide, &vars, &ctx), wide);
        assert!(started.elapsed() < std::time::Duration::from_millis(200));
    }

    /// Build a var map from `(slug, value)` pairs.
    fn vars_of(pairs: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn test_empty_token_collapses_underscores() {
        let vars = vars_of(&[("name", "Project"), ("title", ""), ("id", "001")]);
        let result = interpolate_name("{name}_{title}_{id}", &vars, "%Y-%m-%d");
        assert_eq!(result, "Project_001");
    }

    /// A pattern whose separators are not all underscores: `{artist}` is
    /// empty, so the `_` in front of it is orphaned and the `-` the author put
    /// between artist and title is the one that should survive.
    #[test]
    fn empty_variable_collapses_a_mixed_separator_run() {
        let vars = vars_of(&[("username", "french"), ("artist", ""), ("title", "Seeping")]);
        assert_eq!(
            interpolate_name("{date}_{username}_{artist}-{title}", &vars, "%Y-%m-%d"),
            format!("{}_french-Seeping", chrono::Local::now().format("%Y-%m-%d"))
        );
    }

    /// A date is full of single hyphens and must survive untouched — only runs
    /// of two or more separators are collapsed.
    #[test]
    fn single_separators_are_never_collapsed() {
        let vars = vars_of(&[("a", "one"), ("b", "two")]);
        assert_eq!(interpolate_name("{a}-{b}", &vars, "%Y-%m-%d"), "one-two");
        assert_eq!(interpolate_name("{a}_{b}", &vars, "%Y-%m-%d"), "one_two");
        assert_eq!(
            interpolate_name("2026-07-28_{a}", &vars, "%Y-%m-%d"),
            "2026-07-28_one"
        );
    }

    #[test]
    fn empty_variables_at_either_end_leave_no_stray_separator() {
        let vars = vars_of(&[("lead", ""), ("mid", "Body"), ("tail", "")]);
        // Leading and trailing runs are dropped whatever the separator is.
        assert_eq!(
            interpolate_name("{lead}_{mid}_{tail}", &vars, "%Y-%m-%d"),
            "Body"
        );
        assert_eq!(
            interpolate_name("{lead}-{mid}-{tail}", &vars, "%Y-%m-%d"),
            "Body"
        );
        assert_eq!(
            interpolate_name("-_{mid}_-", &vars, "%Y-%m-%d"),
            "Body",
            "a leading dash would be actively hostile in a shell"
        );
    }

    #[test]
    fn several_empty_variables_in_a_row_collapse_to_one_separator() {
        let vars = vars_of(&[("a", "One"), ("b", ""), ("c", ""), ("d", "Two")]);
        assert_eq!(
            interpolate_name("{a}_{b}_{c}-{d}", &vars, "%Y-%m-%d"),
            "One-Two"
        );
    }

    #[test]
    fn test_interpolate_preserves_double_underscores() {
        // File content must preserve `__` sequences so Python's __version__,
        // __init__ etc. don't get mangled.
        use std::collections::HashMap;
        let vars = HashMap::new();
        let result = interpolate("__version__ = \"0.1.0\"", &vars, "%Y-%m-%d");
        assert_eq!(result, "__version__ = \"0.1.0\"");
    }

    #[test]
    fn parse_id_token_ignores_padding() {
        assert_eq!(parse_id_token("2026-04-19_Foo_ID0030", "ID"), Some(30));
        assert_eq!(parse_id_token("ID007_bar", "ID"), Some(7));
        assert_eq!(parse_id_token("proj_ID0068_final", "ID"), Some(68));
    }

    #[test]
    fn parse_id_token_none_when_absent() {
        assert_eq!(parse_id_token("no_id_here", "ID"), None);
        // Prefix present but no trailing digits.
        assert_eq!(parse_id_token("this_is_IDentity", "ID"), None);
        assert_eq!(parse_id_token("anything", ""), None);
    }

    #[test]
    fn parse_id_token_skips_prefix_without_digits() {
        // First "ID" has no digits; the second one does.
        assert_eq!(parse_id_token("IDeas_then_ID0042", "ID"), Some(42));
    }

    #[test]
    fn id_value_reads_trailing_digits() {
        assert_eq!(id_value("ID0030"), Some(30));
        assert_eq!(id_value("ID007"), Some(7));
        assert_eq!(id_value("T042"), Some(42));
        assert_eq!(id_value("no-digits"), None);
        assert_eq!(id_value(""), None);
    }

    /// A UUID or a word-handle id contributes nothing to the counter floor.
    #[test]
    fn id_value_rejects_uuid_and_word_handles() {
        assert_eq!(id_value("019fa635-876f-7f41-8831-74a0bcb20044"), None);
        assert_eq!(id_value("simple-panda-fennec"), None);
        assert_eq!(id_value("compass-newt-mayfly"), None);
    }

    #[test]
    fn test_sanitize() {
        assert_eq!(sanitize_name("hello/world"), "hello_world");
        assert_eq!(sanitize_name("a:b*c"), "a_b_c");
        // Ordinary names are untouched — including interior dots.
        assert_eq!(sanitize_name("Release v1.2.3"), "Release v1.2.3");
        assert_eq!(sanitize_name("Ariana_Grande"), "Ariana_Grande");
    }

    #[test]
    fn sanitize_defuses_reserved_device_names() {
        // Windows cannot create any of these, with or without an extension.
        assert_eq!(sanitize_name("CON"), "CON_");
        assert_eq!(sanitize_name("nul"), "nul_");
        assert_eq!(sanitize_name("COM1"), "COM1_");
        assert_eq!(sanitize_name("LPT9"), "LPT9_");
        assert_eq!(sanitize_name("CON.txt"), "CON_.txt");
        assert_eq!(sanitize_name("aux.tar.gz"), "aux_.tar.gz");
        // Names that merely start with a reserved word are fine.
        assert_eq!(sanitize_name("CONTENT"), "CONTENT");
        assert_eq!(sanitize_name("COM10"), "COM10");
        assert_eq!(sanitize_name("console"), "console");
    }

    #[test]
    fn sanitize_strips_trailing_dots_and_spaces() {
        // Windows drops these silently, so the name fastf records would not
        // match the folder that actually appears on disk.
        assert_eq!(sanitize_name("Draft."), "Draft");
        assert_eq!(sanitize_name("Draft "), "Draft");
        assert_eq!(sanitize_name("Draft . . "), "Draft");
        // Leading whitespace is legal and left alone.
        assert_eq!(sanitize_name(" Draft"), " Draft");
        // Dot-only names collapse to empty; callers reject that explicitly.
        assert_eq!(sanitize_name(".."), "");
        assert_eq!(sanitize_name("..."), "");
    }

    #[test]
    fn sanitize_removes_control_characters() {
        assert_eq!(sanitize_name("bad\u{0}name"), "bad_name");
        assert_eq!(sanitize_name("tab\tname"), "tab_name");
        assert_eq!(sanitize_name("nl\nname"), "nl_name");
    }

    /// The repair and the refusal read one set of rules: what `sanitize_name`
    /// leaves is never refused, and what it changes was.
    #[test]
    fn windows_refuses_exactly_what_sanitize_repairs() {
        for input in [
            "aux.md",
            "a:b.txt",
            "notes.",
            "notes ",
            "COM1",
            "con",
            "CONOUT$",
            "tab\tname",
            "what?",
            "pipe|name",
            "Release v1.2.3",
            "CONTENT",
            "COM10",
            " Draft",
            "Ünïcödé",
        ] {
            let repaired = sanitize_name(input);
            assert_eq!(
                windows_refuses(&repaired),
                None,
                "{input:?} -> {repaired:?}"
            );
            assert_eq!(
                windows_refuses(input).is_some(),
                repaired != input,
                "{input:?}"
            );
        }
        assert!(windows_refuses("aux.md").unwrap().contains("'aux'"));
        assert!(windows_refuses("a:b.txt").unwrap().contains("':'"));
        assert!(windows_refuses("notes.").unwrap().contains("ends in a dot"));
    }

    /// A FAT or exFAT volume refuses the characters Windows does. Under Linux
    /// both drop a dot at the end and FAT a space, which Windows keeps. A
    /// device name is Windows's alone, and whatever `sanitize_name` leaves is
    /// never refused.
    #[test]
    fn fat_refuses_what_a_stick_cannot_keep() {
        for format in [Format::Fat, Format::ExFat] {
            assert!(fat_refuses("a:b.txt", format).unwrap().contains("':'"));
            assert!(fat_refuses("what?", format).unwrap().contains("'?'"));
            assert!(
                fat_refuses("tab\tname", format)
                    .unwrap()
                    .contains("control")
            );
            assert_eq!(
                fat_refuses("notes.", format).is_some_and(|why| why.contains("drops a dot")),
                !cfg!(windows)
            );
            for kept in [
                "aux.md",
                "CON",
                ".hidden",
                "a b.txt",
                "two.dots.in",
                " Draft",
                "Ünïcödé",
            ] {
                assert_eq!(fat_refuses(kept, format), None, "{kept:?}");
            }
            for input in ["a:b.txt", "notes.", "notes ", "pipe|name", "Draft ."] {
                assert_eq!(
                    fat_refuses(&sanitize_name(input), format),
                    None,
                    "{input:?}"
                );
            }
        }
        assert_eq!(
            fat_refuses("notes ", Format::Fat).is_some_and(|why| why.contains("space")),
            !cfg!(windows)
        );
        assert_eq!(fat_refuses("notes ", Format::ExFat), None);
    }

    #[test]
    fn sanitize_is_idempotent() {
        // plan() sanitizes each variable and then the assembled folder name, so
        // applying it twice must not keep changing the result.
        for input in [
            "CON",
            "Draft.",
            "a:b*c",
            "..",
            "Release v1.2.3",
            "CON.txt",
            "tab\tname",
        ] {
            let once = sanitize_name(input);
            assert_eq!(sanitize_name(&once), once, "not idempotent for {input:?}");
        }
    }
}
