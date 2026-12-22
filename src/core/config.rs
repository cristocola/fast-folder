use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;

use crate::util::paths;

/// `config.toml` is there and does not parse: what `Config::load` answers,
/// with the TOML error as its source. **Its own type, so a caller asks the
/// error's chain and never its text** — every file fastf parses fails as
/// `parsing <path>`, a create journal in a folder whose name holds
/// `config.toml` included, and the hint `main` gives for this one (fix it
/// or delete it) is ruinous advice about any other. The message is the one
/// `with_context` wrote, `parsing <path>`, which the suites assert. The TOML
/// error is boxed: it is large, and a `Result` carries its error inline.
#[derive(Debug)]
pub struct ConfigUnreadable {
    pub path: std::path::PathBuf,
    source: Box<toml::de::Error>,
}

impl std::fmt::Display for ConfigUnreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "parsing {}", paths::display_path(&self.path))
    }
}

impl std::error::Error for ConfigUnreadable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.source)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    /// Base directory for new projects. Empty = the user's home directory.
    #[serde(default)]
    pub base_dir: String,

    /// Additional directories to index for the project library (beyond
    /// `base_dir`). Each holds project folders whose `PROJECT_INFO.md` makes
    /// them discoverable. `effective_bases()` unions these with `base_dir`.
    /// An unmounted/absent base is simply skipped at scan time.
    #[serde(default)]
    pub bases: Vec<String>,

    /// Editor to use for `fastf template edit`. Empty = $EDITOR env var.
    #[serde(default)]
    pub editor: String,

    /// Slug of the default template to use. Empty = always prompt.
    #[serde(default)]
    pub default_template: String,

    /// strftime format for the {date} token. Default: %Y-%m-%d
    #[serde(default = "default_date_format")]
    pub date_format: String,

    /// How many lines of each templated file to show in the rich dry-run preview.
    /// Set to 0 to suppress file-content previews entirely.
    #[serde(default = "default_preview_lines")]
    pub preview_lines: usize,

    /// Default post-create actions applied to every project unless a template
    /// overrides them with its own `post_create` block.
    #[serde(default)]
    pub post_create: crate::core::post_create::PostCreate,

    /// Show the "Open project folder?" prompt after a successful `fastf new`.
    /// Independent of `post_create.reveal` (which runs unconditionally when set);
    /// the prompt auto-skips when reveal is already enabled to avoid double-open.
    #[serde(default = "default_true")]
    pub prompt_open_after_create: bool,

    /// Page size for the guided TUI's Projects browser and default `--limit`
    /// for `fastf recent`.
    ///
    /// **Stored as `recent_limit`, which is what every surface calls it.**
    /// Without the `rename` a hand-written `recent_limit = 50` is silently
    /// ignored, because `Config` has no `deny_unknown_fields`. The `alias`
    /// reads a `config.toml` an older fastf wrote as `recent_default_limit`.
    /// The Rust field name is not a key: only the serde name reaches a file.
    #[serde(
        rename = "recent_limit",
        alias = "recent_default_limit",
        default = "default_recent_limit"
    )]
    pub recent_default_limit: usize,

    /// Show the "Create this project?" confirm prompt in `fastf new`.
    /// When `false`, behaves as if `--yes` were always passed.
    #[serde(default = "default_true")]
    pub confirm_create: bool,

    /// Memoized `effective_bases()`, with the inputs it was computed from.
    ///
    /// The key is checked on every read, so a `Config` whose `base_dir` was
    /// mutated after the first call (which `fastf new --base-dir` does) simply
    /// misses and recomputes — the memo can save work but cannot answer the
    /// wrong question. Never serialized.
    ///
    /// `pub` only because integration tests build `Config { .., ..Default::default() }`
    /// and functional record update cannot see a private field from another
    /// crate. Nothing outside this module should touch it.
    #[doc(hidden)]
    #[serde(skip)]
    pub bases_cache: std::sync::OnceLock<BasesMemo>,

    /// Pattern used by `fastf register --rename` when no `--template` is set.
    /// Tokens: `{date}` (uses `date_format`), `{YYYY}`, `{MM}`, `{DD}`, `{id}`,
    /// and `{name}` — the sanitized basename of the existing folder.
    /// Default `"{date}_{name}_{id}"` produces names like
    /// `2026-05-11_my_video_ID0048`. With `--template`, the template's
    /// `naming_pattern` is used instead and this setting is ignored.
    #[serde(default = "default_register_naming_pattern")]
    pub register_naming_pattern: String,

    /// Which day `fastf register --rename` writes into the new name. Not
    /// written to the file while it is the default.
    #[serde(default, skip_serializing_if = "NameDate::is_today")]
    pub register_name_date: NameDate,

    /// Terminal emulator to open when fastf is asked for something interactive
    /// with no terminal to do it in — a desktop launcher. Empty = `$TERMINAL`
    /// if set, otherwise probe the known emulators. `"none"` turns the whole
    /// relaunch off. Names a *program*, not a command line.
    ///
    /// Never read raw — see [`Config::resolve_terminal`].
    #[serde(default)]
    pub terminal: String,

    /// The agent to start in a project's folder — `fastf agent`, `x` in
    /// the app: one shell line, the shape a `post_create` command has
    /// (`claude`, `codex --full-auto`, `claude '{path}'`), run with the
    /// project as its working folder and `FASTF_PROJECT_PATH` set. Empty =
    /// none configured, which `fastf agent` refuses by name.
    ///
    /// Never read raw — see [`Config::resolve_agent`].
    #[serde(default)]
    pub agent: String,

    /// The hat: the owner name for the user's own todos; the desk lists them
    /// as yours and `fastf todo add --mine` uses it. Empty = none. Shown in the app's header;
    /// `FASTF_HAT` sets it for one shell. It never changes what a file says.
    ///
    /// Never read raw — see [`Config::resolve_hat`].
    #[serde(default)]
    pub hat: String,

    /// The guided app's palette: `auto` (follow what the terminal announces:
    /// Doom One where it draws 24-bit colour), `doom-one`, `rich`, `ansi` or
    /// `mono`. Empty = `auto`. `FASTF_THEME` overrides it
    /// for one session; `NO_COLOR` still wins over it. Parsed leniently — an
    /// unknown word here reads as `auto`, because a typo sitting in a config
    /// file must not stop every command — while `config set theme` refuses it.
    #[serde(default)]
    pub theme: String,

    /// Whether the guided app moves: `on` (default) or `off`. Empty reads as
    /// `on`. `FASTF_MOTION=0` turns it off for one session, and a theme with
    /// no colour turns it off whatever this says — a colour wash on a mono
    /// terminal is a flicker rather than a cue.
    ///
    /// Parsed leniently for the reason `theme` is: a typo sitting in a config
    /// file must not stop every command.
    #[serde(default)]
    pub motion: String,

    /// How much the log (`<data dir>/logs/fastf.log`) keeps: `trace` (every
    /// entry a job touches), `debug`, `info` (default: every step, every
    /// warning), `warn`, `error` or `off`. A job's own log keeps debug and
    /// above whatever this says. Parsed leniently for the reason `theme` is.
    #[serde(default)]
    pub log_level: String,

    /// What to do when the resolved folder name is already taken:
    /// `"suffix"` (default) appends `_2`, `_3`… , `"error"` refuses.
    ///
    /// Rarely reached with the bundled patterns, which end in a unique
    /// `{id}` — but a pattern need not contain one, and then two projects
    /// created the same day from the same answers collide for real. Appending a
    /// suffix is what every file manager does. `"error"` refuses a duplicate
    /// instead, for anyone who would rather be stopped.
    #[serde(default)]
    pub on_name_collision: NameCollision,
}

/// What `{date}` renders as when nothing else is set, and in place of a
/// `date_format` no date fills in (`naming::RenderContext::now`).
pub const DEFAULT_DATE_FORMAT: &str = "%Y-%m-%d";

fn default_date_format() -> String {
    DEFAULT_DATE_FORMAT.to_string()
}

/// One memoized `effective_bases()` answer and the configuration it came from.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct BasesMemo {
    key: (String, Vec<String>),
    value: Vec<std::path::PathBuf>,
}

fn default_preview_lines() -> usize {
    8
}
fn default_true() -> bool {
    true
}
fn default_recent_limit() -> usize {
    20
}
fn default_register_naming_pattern() -> String {
    "{date}_{name}_{id}".to_string()
}
/// What a create does when the folder name it computed already exists.
///
/// *Anything* but `error` — a typo included — means "add a suffix". A
/// stricter reading would turn somebody's `on_name_collision = "sufix"` into a
/// config that no longer parses, which is a worse answer than the one they
/// meant. `error` is read whatever its case and the space around it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NameCollision {
    /// Refuse the create.
    Error,
    /// Try `name_2`, `name_3`, … Each is a single atomic claim. Also what any
    /// unrecognized value means.
    #[default]
    Suffix,
}

impl<'de> Deserialize<'de> for NameCollision {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let written = String::deserialize(deserializer)?;
        Ok(if written.trim().eq_ignore_ascii_case("error") {
            NameCollision::Error
        } else {
            NameCollision::Suffix
        })
    }
}

impl NameCollision {
    pub fn as_str(self) -> &'static str {
        match self {
            NameCollision::Error => "error",
            NameCollision::Suffix => "suffix",
        }
    }
}

impl std::fmt::Display for NameCollision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

/// The day a register's rename writes into the new name. Read leniently, as
/// [`NameCollision`] is: any word but `created` means today.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NameDate {
    #[default]
    Today,
    /// The record's `created` date.
    Created,
}

impl<'de> Deserialize<'de> for NameDate {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let written = String::deserialize(deserializer)?;
        Ok(NameDate::parse(&written).unwrap_or_default())
    }
}

impl NameDate {
    /// The two words, as `config set` and `--name-date` take them.
    pub const NAMES: [&str; 2] = ["today", "created"];

    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "today" => Some(NameDate::Today),
            "created" => Some(NameDate::Created),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            NameDate::Today => "today",
            NameDate::Created => "created",
        }
    }

    fn is_today(&self) -> bool {
        *self == NameDate::Today
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_dir: String::new(),
            bases: Vec::new(),
            editor: String::new(),
            terminal: String::new(),
            hat: String::new(),
            agent: String::new(),
            theme: String::new(),
            motion: String::new(),
            log_level: String::new(),
            default_template: String::new(),
            date_format: default_date_format(),
            preview_lines: default_preview_lines(),
            post_create: Default::default(),
            prompt_open_after_create: true,
            recent_default_limit: default_recent_limit(),
            confirm_create: true,
            bases_cache: std::sync::OnceLock::new(),
            register_naming_pattern: default_register_naming_pattern(),
            register_name_date: NameDate::default(),
            on_name_collision: NameCollision::default(),
        }
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = paths::config_path();
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("reading {}", crate::util::paths::display_path(&path)))?;
        Ok(Self::parse(&path, &raw)?)
    }

    /// `raw`, read as the configuration file at `path`.
    pub fn parse(path: &std::path::Path, raw: &str) -> Result<Self, ConfigUnreadable> {
        toml::from_str(raw).map_err(|source| ConfigUnreadable {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    /// Persist the config atomically — a crash mid-write must never truncate it.
    pub fn save(&self) -> Result<()> {
        let path = paths::config_path();
        let raw = toml::to_string_pretty(self).context("serializing config")?;
        crate::util::atomic::write(&path, raw)
            .with_context(|| format!("writing {}", crate::util::paths::display_path(&path)))
    }

    /// Whether a taken folder name should get a `_2` suffix rather than fail.
    ///
    /// Anything other than an explicit `"error"` means suffix, so a typo in the
    /// config leaves creates working instead of blocking them.
    pub fn suffix_on_name_collision(&self) -> bool {
        self.on_name_collision == NameCollision::Suffix
    }

    /// How many projects `fastf recent` lists when it is not told. A limit of
    /// zero, which only a hand can write, is read as the default: the flag and
    /// `config set` refuse it, and no list is nobody's wish.
    pub fn resolve_recent_limit(&self) -> usize {
        match self.recent_default_limit {
            0 => default_recent_limit(),
            limit => limit,
        }
    }

    /// Resolve base directory: configured path, or the user's home directory.
    /// Home (not the cwd) is the unconfigured fallback so an empty `base_dir`
    /// never scatters projects or `.fastf-index.json` caches into whatever
    /// directory a command happens to run from. The cwd remains only as a
    /// last resort when the home env var itself is missing.
    pub fn resolve_base_dir(&self) -> std::path::PathBuf {
        if self.base_dir.is_empty() {
            paths::home_dir()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("."))
        } else {
            std::path::PathBuf::from(&self.base_dir)
        }
    }

    /// The full set of directories the project library indexes: `base_dir`
    /// unioned with `bases`, each normalized (canonicalized when it exists) and
    /// de-duplicated. Order is stable: `base_dir` first, then `bases` as listed.
    /// Non-existent paths are kept (not canonicalizable) so callers can decide
    /// to skip them — discovery does, treating an absent base as honestly empty.
    pub fn effective_bases(&self) -> Vec<std::path::PathBuf> {
        // Memoized per `Config` instance: one create asks six to eight times,
        // and each answer canonicalizes every base — which on a network share
        // is a round trip, not an arithmetic operation. The cell lives and
        // dies with the loaded config, so a `config set` elsewhere is picked
        // up by the next load.
        let key = (self.base_dir.clone(), self.bases.clone());
        if let Some(memo) = self.bases_cache.get()
            && memo.key == key
        {
            return memo.value.clone();
        }
        let resolved = self.resolve_effective_bases();
        // A racing `set` would store the same answer, so ignoring the loser is
        // correct rather than merely tolerable.
        let _ = self.bases_cache.set(BasesMemo {
            key,
            value: resolved.clone(),
        });
        resolved
    }

    /// **The bases that answer**, of [`Self::effective_bases`]: each a folder
    /// that answered inside the deadline, every one asked at once. What a read
    /// or a mutation walks. One that does not answer is left out, never waited
    /// for — a call into a mount that stopped answering blocks for the
    /// kernel's own timeout — and an unplugged one is not there to read.
    pub fn answering_bases(&self) -> Vec<std::path::PathBuf> {
        paths::mounted_bases(&self.effective_bases()).0
    }

    /// The bases as configured — `base_dir` (or its fallback) first, then
    /// `bases` as listed, each once — before anything is asked of them: no
    /// filesystem call, so a base that does not answer cannot hold this up.
    /// What a surface that reads each base on its own worker starts from.
    pub fn base_candidates(&self) -> Vec<std::path::PathBuf> {
        let mut candidates = vec![self.resolve_base_dir()];
        for b in &self.bases {
            if !b.trim().is_empty() {
                candidates.push(std::path::PathBuf::from(b));
            }
        }
        let mut seen = std::collections::HashSet::new();
        candidates.retain(|candidate| seen.insert(candidate.clone()));
        candidates
    }

    fn resolve_effective_bases(&self) -> Vec<std::path::PathBuf> {
        // All at once, under one deadline: `canonicalize` on a mount that
        // stopped answering blocks for the kernel's own timeout, and one such
        // base would hold every command — and the app's first rows — behind
        // it. A base that has not answered keeps the path as configured.
        let candidates = self.base_candidates();
        let canonical = paths::answer_within(&candidates, paths::PROBE_TIMEOUT, |path| {
            paths::canonical(path).ok()
        });

        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (candidate, canonical) in candidates.into_iter().zip(canonical) {
            let norm = canonical.flatten().unwrap_or(candidate);
            if seen.insert(norm.clone()) {
                out.push(norm);
            }
        }
        out
    }

    /// What the `terminal` key means, with `$TERMINAL` folded in.
    ///
    /// The three answers are genuinely different — do not collapse `Disabled`
    /// into "empty name": `"none"` is a user saying *never open a window*, and
    /// an empty value is a user who has not thought about it and should get the
    /// probe.
    pub fn resolve_terminal(&self) -> TerminalPreference {
        let configured = self.terminal.trim();
        if configured.eq_ignore_ascii_case("none") {
            return TerminalPreference::Disabled;
        }
        if !configured.is_empty() {
            return TerminalPreference::Named(configured.to_string());
        }
        match std::env::var("TERMINAL") {
            Ok(name) if !name.trim().is_empty() => TerminalPreference::Named(name.trim().into()),
            _ => TerminalPreference::Probe,
        }
    }

    /// The agent's shell line, or `None` with none configured.
    pub fn resolve_agent(&self) -> Option<String> {
        let line = self.agent.trim();
        let line = unwrap_whole_quotes(line).unwrap_or(line);
        (!line.is_empty()).then(|| line.to_string())
    }

    /// The hat: `FASTF_HAT` for this shell, else the `hat` key, else none.
    /// A `@` typed in front of the name is not part of it.
    pub fn resolve_hat(&self) -> Option<String> {
        let hat = match std::env::var("FASTF_HAT") {
            Ok(hat) => hat,
            Err(_) => self.hat.clone(),
        };
        let hat = hat.trim();
        let hat = hat.strip_prefix('@').unwrap_or(hat).trim();
        (!hat.is_empty()).then(|| hat.to_string())
    }

    /// What a sentence calls the variable the editor comes from when the
    /// `editor` key is empty: `$EDITOR` is shell syntax a Windows user does
    /// not type, so there it is named in words.
    pub fn editor_variable(windows: bool) -> &'static str {
        if windows {
            "the EDITOR variable"
        } else {
            "$EDITOR"
        }
    }

    /// The editor to start: the `editor` key, else `$EDITOR`, else a fallback.
    pub fn resolve_editor(&self) -> String {
        if !self.editor.is_empty() {
            return unwrap_whole_quotes(&self.editor)
                .map_or_else(|| self.editor.clone(), str::to_string);
        }
        std::env::var("EDITOR").unwrap_or_else(|_| {
            if cfg!(windows) {
                "notepad".to_string()
            } else {
                "nano".to_string()
            }
        })
    }
}

/// The editor setting as a program and its arguments, the one way both the
/// note editor and post-create's read it.
///
/// `code --wait` is the program `code` and the argument `--wait`. A value that
/// is an absolute path naming a file is one program whatever spaces it holds,
/// and quotes group words as a shell's do (`"/opt/My Editor/editor" --wait`),
/// so an editor installed under a folder with a space in its name can be named
/// at all: split at every space, its path was two words that name nothing.
/// A quote opens only at the start of a word, and a value that leaves one open
/// is split at its spaces as it always was, so an apostrophe inside a name
/// (`D:\Tools\O'Brien\…`) stays a letter. Nothing escapes, so a Windows path
/// keeps its backslashes.
pub fn editor_words(editor: &str) -> Vec<String> {
    let editor = editor.trim();
    let path = std::path::Path::new(editor);
    if path.is_absolute() && path.is_file() {
        return vec![editor.to_string()];
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    for c in editor.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.push(c),
            None if !started && (c == '"' || c == '\'') => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            None => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return editor.split_whitespace().map(str::to_string).collect();
    }
    if started {
        words.push(word);
    }
    words
}

/// A command typed with quotes around the whole of it — `"claude --flag"` —
/// as what is inside them, or `None` when it is not that.
///
/// The shell would read the quoted whole as **one program name**, spaces
/// included, which nobody installs. Only a value that cannot be anything else
/// is unwrapped: one pair of matching quotes around all of it, no other such
/// quote inside, a space inside, and a first word that is a plain name — so
/// `"/opt/My Agent/agent"` and `"$HOME/My Tools/x"` stay the paths they are.
pub fn unwrap_whole_quotes(value: &str) -> Option<&str> {
    let value = value.trim();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let inside = value.strip_prefix(quote)?.strip_suffix(quote)?.trim();
    let first = inside.split_whitespace().next()?;
    let plain = !inside.contains(quote)
        && inside.contains(char::is_whitespace)
        && !first.contains(['/', '\\', '$', '`']);
    plain.then_some(inside)
}

/// Which terminal emulator the headless-GUI relaunch should use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalPreference {
    /// `terminal = "none"` — never open a window.
    Disabled,
    /// A program named by the config or by `$TERMINAL`.
    Named(String),
    /// Nothing configured: try the known emulators in order.
    Probe,
}

impl TerminalPreference {
    /// The program name to hand `util::relaunch`, or `None` to probe.
    /// `Disabled` never reaches it — the caller checks for that first.
    pub fn name(&self) -> Option<&str> {
        match self {
            TerminalPreference::Named(name) => Some(name),
            _ => None,
        }
    }
}

/// The conventional default projects base offered by first-run onboarding:
/// `<home>/Projects` (`C:\Users\<user>\Projects` on Windows).
pub fn suggested_base_dir() -> Option<std::path::PathBuf> {
    paths::home_dir().map(|home| home.join("Projects"))
}

/// Expand a leading `~` and require an absolute path. Creates nothing.
///
/// **Takes no lock and saves nothing** — that split is mandatory, not cosmetic.
/// `DataLock` is not reentrant, so a validator that locked could not be called
/// from `config::set`, which already holds it. Every entry point for a base path
/// goes through here or [`resolve_base_dir_input`]: onboarding, `fastf config
/// set base-dir` / `bases`, and the same keys in TUI Settings. One that skips
/// both stores a literal `~`, or a relative path that scatters projects, index
/// caches and a counter file into whatever directory a command runs from.
pub fn expand_base_path(raw: &str) -> Result<std::path::PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        bail!("Choose a folder for your projects first");
    }
    let expanded = if raw == "~" {
        paths::home_dir().context("cannot expand '~': no home directory found")?
    } else if let Some(rest) = raw
        .strip_prefix("~/")
        .or_else(|| raw.strip_prefix("~\\"))
        .filter(|rest| !rest.is_empty())
    {
        paths::home_dir()
            .context("cannot expand '~': no home directory found")?
            .join(rest)
    } else {
        std::path::PathBuf::from(raw)
    };
    if !expanded.is_absolute() {
        bail!(
            "The base folder must be an absolute path (got '{raw}').\n  \
             A relative path would depend on where the command was run, scattering \
             projects across directories."
        );
    }
    Ok(expanded)
}

/// [`expand_base_path`] plus "make it exist": creates the folder if missing and
/// returns the canonical path. This is for `base_dir`, the one folder new
/// projects are written into.
///
/// Extra bases deliberately do **not** go through here. Creating a missing one
/// would plant an empty directory at an unmounted mount point, shadowing the
/// drive it stands for — an absent base is meant to be skipped, not conjured.
pub fn resolve_base_dir_input(raw: &str) -> Result<std::path::PathBuf> {
    let expanded = expand_base_path(raw)?;
    // A drive that is away may still be set, and nothing is made at its empty
    // mount point.
    if paths::drive_away(&expanded).is_none() {
        fs::create_dir_all(&expanded)
            .with_context(|| format!("creating {}", paths::display_path(&expanded)))?;
    }
    // Stored canonical, rendered readable at the display sites. Keeping the
    // verbatim form is what preserves long-path support when this base is later
    // used for filesystem work.
    Ok(paths::canonical(&expanded).unwrap_or(expanded))
}

/// The folder projects went to before any base was set, kept as a base when
/// the first one is chosen: the home folder, while it holds projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptFallback {
    pub path: std::path::PathBuf,
    pub projects: usize,
}

/// A base chosen for the first time, and the home folder it kept listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenBase {
    pub path: std::path::PathBuf,
    pub kept: Option<KeptFallback>,
}

/// Set `base_dir` to `resolved`, an answer [`resolve_base_dir_input`] gave.
///
/// **A first base keeps the home folder listed when projects are already
/// there.** Until a base is set every create lands in the home folder
/// ([`Config::resolve_base_dir`]), so the first project a newcomer makes from
/// the command line is there; a `base_dir` that replaced the home folder
/// silently would drop it out of the library. The home folder joins `bases`
/// only then: when no `base_dir` was set, it holds a project, it is not the
/// folder chosen, and `bases` does not hold it already.
pub fn choose_base_dir(config: &mut Config, resolved: &std::path::Path) -> Result<ChosenBase> {
    let kept = if config.base_dir.is_empty() {
        keep_the_fallback(config, resolved)
    } else {
        None
    };
    config.base_dir = paths::storable(resolved, "the base directory")?;
    Ok(ChosenBase {
        path: resolved.to_path_buf(),
        kept,
    })
}

fn keep_the_fallback(config: &mut Config, chosen: &std::path::Path) -> Option<KeptFallback> {
    let fallback = paths::home_dir()?;
    let fallback = paths::canonical(&fallback).unwrap_or(fallback);
    let same = |base: &std::path::Path| {
        paths::canonical(base).unwrap_or_else(|_| base.to_path_buf()) == fallback
    };
    if same(chosen)
        || config
            .bases
            .iter()
            .any(|base| same(std::path::Path::new(base)))
    {
        return None;
    }
    let projects = crate::core::library::scan_base(&fallback).len();
    if projects == 0 {
        return None;
    }
    config
        .bases
        .push(paths::storable(&fallback, "the home folder").ok()?);
    Some(KeptFallback {
        path: fallback,
        projects,
    })
}

/// First-run onboarding core: validate via [`resolve_base_dir_input`] and
/// persist the result as `base_dir`, keeping the home folder listed as
/// [`choose_base_dir`] says.
pub fn init_base_dir(raw: &str) -> Result<ChosenBase> {
    let resolved = resolve_base_dir_input(raw)?;
    // A load-mutate-save, so it takes the same cross-process lock as
    // `config set`. No caller holds the lock already (the lock is not
    // reentrant): the TUI's onboarding runs before anything else.
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let mut config = Config::load()?;
    let chosen = choose_base_dir(&mut config, &resolved)?;
    config.save()?;
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::{Config, NameCollision, unwrap_whole_quotes};

    /// A config that does not parse reads, error chain and all, exactly as it
    /// did when the failure was a `with_context("parsing <path>")`: the
    /// suites, and anyone who scripted around the message, match on it.
    #[test]
    fn an_unreadable_config_says_parsing_its_path_then_why() {
        let path = std::path::Path::new("/home/user/.config/fastf/config.toml");
        let raw = "this is = not [valid toml\n";
        let why = toml::from_str::<Config>(raw).unwrap_err();
        let err = anyhow::Error::from(Config::parse(path, raw).unwrap_err());
        assert_eq!(
            format!("{err:#}"),
            format!("parsing {}: {why}", crate::util::paths::display_path(path))
        );
        assert!(Config::parse(path, "base_dir = \"/srv\"\n").is_ok());
    }

    /// `"claude --flag"` typed with its quotes is the command inside them; a
    /// quoted path with a space in it is still that path.
    #[test]
    fn only_a_command_quoted_whole_loses_its_quotes() {
        assert_eq!(
            unwrap_whole_quotes(r#" "claude --dangerously-skip-permissions" "#),
            Some("claude --dangerously-skip-permissions")
        );
        assert_eq!(unwrap_whole_quotes("'code --wait'"), Some("code --wait"));
        for kept in [
            "claude --x",
            r#""claude""#,
            r#""/opt/My Agent/agent""#,
            r#""$HOME/My Tools/x" --y"#,
            r#""$HOME/My Tools/x""#,
            r#""a "b" c""#,
            r#""claude --x' "#,
            r#""""#,
            r#"""#,
            "",
        ] {
            assert_eq!(unwrap_whole_quotes(kept), None, "{kept:?}");
        }
    }

    /// A value an older fastf stored with its quotes runs as the command
    /// inside them.
    #[test]
    fn an_agent_stored_quoted_whole_reads_as_the_command_inside() {
        let config = Config {
            agent: r#""claude --dangerously-skip-permissions""#.into(),
            editor: "'code --wait'".into(),
            ..Config::default()
        };
        assert_eq!(
            config.resolve_agent().as_deref(),
            Some("claude --dangerously-skip-permissions")
        );
        assert_eq!(config.resolve_editor(), "code --wait");
    }

    /// `code --wait` keeps its argument, and an editor under a folder with a
    /// space in its name is one program, quoted or named whole.
    #[test]
    fn an_editor_is_a_program_and_its_arguments() {
        let words = |editor: &str| super::editor_words(editor);
        assert_eq!(words("code --wait"), ["code", "--wait"]);
        assert_eq!(words("  nvim  "), ["nvim"]);
        assert!(words("   ").is_empty());
        assert_eq!(
            words(r#""/opt/My Editor/editor" --wait"#),
            ["/opt/My Editor/editor", "--wait"]
        );
        assert_eq!(words("'/opt/My Editor/editor'"), ["/opt/My Editor/editor"]);
        assert_eq!(words(r#"code "" -n"#), ["code", "", "-n"]);
        assert_eq!(
            words(r#"'C:\Program Files\Ed\ed.exe'"#),
            [r"C:\Program Files\Ed\ed.exe"]
        );
        // A path that names nothing is split as it always was, and so is a
        // value whose apostrophe is a letter or whose quote never closes.
        assert_eq!(words("/nowhere/My Editor"), ["/nowhere/My", "Editor"]);
        assert_eq!(
            words("/home/user/bin/it's-ed -f"),
            ["/home/user/bin/it's-ed", "-f"]
        );
        assert_eq!(
            words(r"D:\Tools\O'Brien\hx.exe --wait"),
            [r"D:\Tools\O'Brien\hx.exe", "--wait"]
        );
        assert_eq!(words("'open --wait"), ["'open", "--wait"]);
        assert_eq!(words(r#"vim -c 'set tw=72'"#), ["vim", "-c", "set tw=72"]);

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("My Editor");
        std::fs::create_dir_all(&folder).unwrap();
        let editor = folder.join("editor");
        std::fs::write(&editor, "").unwrap();
        let whole = editor.display().to_string();
        assert_eq!(words(&whole), std::slice::from_ref(&whole));
        assert_eq!(words(&format!("  {whole} ")), [whole]);
    }

    /// `on_name_collision` writes the strings a `config.toml` holds
    /// (`"suffix"`, `"error"`), and reads anything else as suffix.
    ///
    /// The `#[serde(other)]` case is the load-bearing one: a config file
    /// holding a typo keeps working. A stricter enum would refuse to parse it,
    /// and a config that will not parse is how every command stops.
    /// A value written by hand is read by what it says, whatever its case and
    /// the space around it: `"Error"` is `error`, not a typo that means
    /// `suffix`.
    #[test]
    fn name_collision_is_read_whatever_its_case() {
        for written in ["error", "Error", "ERROR", " error "] {
            let config: Config =
                toml::from_str(&format!("on_name_collision = \"{written}\"")).unwrap();
            assert_eq!(
                config.on_name_collision,
                NameCollision::Error,
                "{written:?}"
            );
        }
        for written in ["suffix", "Suffix", "sufix", ""] {
            let config: Config =
                toml::from_str(&format!("on_name_collision = \"{written}\"")).unwrap();
            assert_eq!(
                config.on_name_collision,
                NameCollision::Suffix,
                "{written:?}"
            );
        }
    }

    /// A limit of nothing is no limit anybody means: read as the default, the
    /// way every value that cannot be meant is.
    #[test]
    fn a_recent_limit_of_zero_is_read_as_the_default() {
        let config: Config = toml::from_str("recent_limit = 0").unwrap();
        assert_eq!(config.resolve_recent_limit(), 20);
        let config: Config = toml::from_str("recent_limit = 5").unwrap();
        assert_eq!(config.resolve_recent_limit(), 5);
    }

    #[test]
    fn name_collision_round_trips_and_tolerates_a_typo() {
        // Serialized as part of a whole config: TOML has no representation for
        // a bare value at the root.
        let mut config = Config::default();
        assert!(
            toml::to_string(&config)
                .unwrap()
                .contains("on_name_collision = \"suffix\""),
            "the default must still write the byte the old String wrote"
        );
        config.on_name_collision = NameCollision::Error;
        assert!(
            toml::to_string(&config)
                .unwrap()
                .contains("on_name_collision = \"error\"")
        );

        let parsed: Config = toml::from_str("on_name_collision = \"error\"").unwrap();
        assert_eq!(parsed.on_name_collision, NameCollision::Error);
        assert!(!parsed.suffix_on_name_collision());

        let typo: Config = toml::from_str("on_name_collision = \"sufix\"").unwrap();
        assert_eq!(typo.on_name_collision, NameCollision::Suffix);
        assert!(
            typo.suffix_on_name_collision(),
            "an unrecognized value must keep meaning what it meant"
        );

        let absent: Config = toml::from_str("").unwrap();
        assert_eq!(absent.on_name_collision, NameCollision::Suffix);
    }

    /// A base on a mount that stopped answering keeps its configured path,
    /// within the deadline, and holds up none of the others.
    #[cfg(debug_assertions)]
    #[test]
    fn a_base_that_does_not_answer_keeps_its_path_and_holds_nothing_up() {
        use crate::util::paths;
        let dir = tempfile::tempdir().unwrap();
        let healthy = dir.path().join("healthy");
        let stalled = dir.path().join("stalled");
        std::fs::create_dir_all(&healthy).unwrap();
        std::fs::create_dir_all(&stalled).unwrap();
        std::fs::write(stalled.join(paths::STALL_MARKER), "").unwrap();
        let config = Config {
            base_dir: stalled.display().to_string(),
            bases: vec![healthy.display().to_string()],
            ..Config::default()
        };
        crate::util::faults::with_thread_fault("paths:stall-base", || {
            let started = std::time::Instant::now();
            let bases = config.effective_bases();
            assert!(
                started.elapsed() < paths::PROBE_TIMEOUT + std::time::Duration::from_secs(1),
                "one deadline, not the mount's: {:?}",
                started.elapsed()
            );
            assert_eq!(
                bases,
                vec![stalled.clone(), paths::canonical(&healthy).unwrap()]
            );
        });
        std::fs::remove_file(stalled.join(paths::STALL_MARKER)).unwrap();
    }

    /// `expand_base_path` is one half of "the only way in" for a base path.
    /// It expands `~` and requires an absolute path —
    /// and, crucially, **creates nothing**: extra `bases` use it precisely so a
    /// missing one is not conjured into existence at an unmounted mount point,
    /// shadowing the drive it stands for.
    #[test]
    fn expand_base_path_expands_home_requires_absolute_and_creates_nothing() {
        use super::expand_base_path;

        assert!(
            expand_base_path("relative/path").is_err(),
            "a relative path is not a base"
        );
        assert!(expand_base_path("   ").is_err(), "empty is not a base");

        let absolute = if cfg!(windows) {
            "C:\\Projects"
        } else {
            "/srv/projects"
        };
        let expanded = expand_base_path(absolute).unwrap();
        assert!(expanded.is_absolute());
        assert!(
            !expanded.exists(),
            "expansion must not create the directory: {}",
            expanded.display()
        );
    }

    /// The other half: `resolve_base_dir_input` *does* create and canonicalize,
    /// because it is what a user typed as the place their projects should live.
    #[test]
    fn resolve_base_dir_input_creates_and_canonicalizes() {
        use super::resolve_base_dir_input;

        let tmp = tempfile::tempdir().unwrap();
        let wanted = tmp.path().join("nested").join("projects");
        let resolved = resolve_base_dir_input(&wanted.display().to_string()).unwrap();

        assert!(resolved.is_dir(), "it must exist afterwards");
        assert_eq!(
            resolved,
            wanted.canonicalize().unwrap(),
            "and be the canonical form"
        );
    }
}
