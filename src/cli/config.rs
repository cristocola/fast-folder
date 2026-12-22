use anyhow::{Result, bail};
use colored::Colorize;

use crate::core::config::Config;
use crate::util::paths;

pub fn show() -> Result<()> {
    let config = Config::load()?;
    let base = config.resolve_base_dir();
    let editor = config.resolve_editor();

    println!("{}", "fastf config:".bold());
    print_data_dir();
    println!();
    print_base_and_programs(&config, base, editor);
    print_look_and_defaults(&config);
    println!();
    print_prompts_and_library(&config);
    println!();
    print_post_create(&config);

    Ok(())
}

fn print_data_dir() {
    if let Ok((_, mode)) = paths::try_install_dir() {
        println!("  {:<26} {}", "Data dir mode:".dimmed(), mode.label());
    }
    println!(
        "  {:<26} {}",
        "Config file:".dimmed(),
        crate::util::paths::display_path(&paths::config_path())
    );
    println!(
        "  {:<26} {}",
        "Templates dir:".dimmed(),
        crate::util::paths::display_path(&paths::templates_dir())
    );
    // The data-dir counter is a backup input, not the record — each base carries
    // its own `.fastf-counter.toml`. `fastf id show` lists them.
    println!(
        "  {:<26} {}",
        "Counter (this machine):".dimmed(),
        crate::util::paths::display_path(&paths::counters_path())
    );
    println!(
        "  {:<26} {}",
        "Counter (per base):".dimmed(),
        "<base>/.fastf-counter.toml  — see `fastf id show`".dimmed()
    );
}

/// Where the editor row says an unset `editor` key got its program from.
fn editor_source(editor: &str, variable_set: bool, windows: bool) -> String {
    let variable = Config::editor_variable(windows);
    if variable_set {
        format!("{editor} (from {variable})")
    } else {
        format!("{editor} ({variable} is not set)")
    }
}

/// The terminal row when nothing names one: what fastf would try on this
/// platform, not the Linux emulators on Windows, where it opens Windows
/// Terminal or a cmd console.
fn terminal_probe(windows: bool) -> String {
    if windows {
        "(Windows Terminal if it is installed, else a cmd console)".to_string()
    } else {
        "(probe: konsole, gnome-terminal, kitty, …)".to_string()
    }
}

fn print_base_and_programs(config: &Config, base: std::path::PathBuf, editor: String) {
    println!(
        "  {:<26} {}",
        "base_dir:".green(),
        if config.base_dir.is_empty() {
            format!(
                "{} (home directory — not configured)",
                crate::util::paths::display_path(&base)
            )
        } else {
            crate::util::paths::display_path(&base)
        }
    );
    println!(
        "  {:<26} {}",
        "editor:".green(),
        if !config.editor.is_empty() {
            editor
        } else {
            editor_source(&editor, std::env::var_os("EDITOR").is_some(), cfg!(windows))
        }
    );
    println!(
        "  {:<26} {}",
        "terminal:".green(),
        match config.resolve_terminal() {
            crate::core::config::TerminalPreference::Disabled =>
                "none (never opens a window)".to_string(),
            crate::core::config::TerminalPreference::Named(name) =>
                if config.terminal.trim().is_empty() {
                    format!("{name} (from $TERMINAL)")
                } else {
                    name
                },
            crate::core::config::TerminalPreference::Probe => terminal_probe(cfg!(windows)),
        }
    );
    println!(
        "  {:<26} {}",
        "agent:".green(),
        match config.resolve_agent() {
            Some(line) => line,
            None => "(none — `fastf config set agent claude` names one)".to_string(),
        }
    );
    println!(
        "  {:<26} {}",
        "hat:".green(),
        match (
            config.resolve_hat(),
            std::env::var_os("FASTF_HAT").is_some()
        ) {
            (Some(hat), true) => format!("@{hat} (from $FASTF_HAT)"),
            (Some(hat), false) => format!("@{hat}"),
            (None, _) => "(none: `fastf hat <name>` sets one)".to_string(),
        }
    );
}

fn print_look_and_defaults(config: &Config) {
    println!(
        "  {:<26} {}",
        "theme:".green(),
        match crate::tui::theme::ThemeChoice::parse(&config.theme) {
            Some(crate::tui::theme::ThemeChoice::Auto) | None =>
                "auto (follows the terminal; FASTF_THEME overrides)".to_string(),
            Some(choice) => choice.name().to_string(),
        }
    );
    println!(
        "  {:<26} {}",
        "motion:".green(),
        crate::tui::motion::Motion::parse(&config.motion)
            .unwrap_or_default()
            .name()
    );
    println!(
        "  {:<26} {}",
        "log_level:".green(),
        crate::util::log::Level::parse(&config.log_level)
            .unwrap_or(crate::util::log::Level::Info)
            .name()
    );
    println!(
        "  {:<26} {}",
        "default_template:".green(),
        if config.default_template.is_empty() {
            "(always prompt)".to_string()
        } else {
            config.default_template.clone()
        }
    );

    println!("  {:<26} {}", "date_format:".green(), config.date_format);
    println!(
        "  {:<26} {}",
        "preview_lines:".green(),
        config.preview_lines
    );
}

fn print_prompts_and_library(config: &Config) {
    println!(
        "  {:<26} {}",
        "prompt_open_after_create:".green(),
        bool_label(config.prompt_open_after_create)
    );
    println!(
        "  {:<26} {}",
        "confirm_create:".green(),
        bool_label(config.confirm_create)
    );
    println!(
        "  {:<26} {}",
        "recent_limit:".green(),
        config.resolve_recent_limit()
    );
    println!(
        "  {:<26} {}",
        "bases:".green(),
        if config.bases.is_empty() {
            "(none)".dimmed().to_string()
        } else {
            config.bases.join(", ")
        }
    );
    println!(
        "  {:<26} {}",
        "register_naming_pattern:".green(),
        config.register_naming_pattern
    );
    println!(
        "  {:<26} {}",
        "register_name_date:".green(),
        config.register_name_date.as_str()
    );
    println!(
        "  {:<26} {}  {}",
        "on_name_collision:".green(),
        config.on_name_collision,
        if config.suffix_on_name_collision() {
            "(a taken folder name gets _2, _3, …)".dimmed()
        } else {
            "(a taken folder name is refused)".dimmed()
        }
    );
}

fn print_post_create(config: &Config) {
    println!("  {}", "post_create defaults:".bold());
    println!(
        "    {:<24} {}",
        "git_init".dimmed(),
        bool_label(config.post_create.git_init)
    );
    println!(
        "    {:<24} {}",
        "reveal".dimmed(),
        bool_label(config.post_create.reveal)
    );
    println!(
        "    {:<24} {}",
        "open_in_editor".dimmed(),
        bool_label(config.post_create.open_in_editor)
    );
    println!(
        "    {:<24} {}",
        "print_path".dimmed(),
        bool_label(config.post_create.print_path)
    );
    let cmd_count = config.post_create.commands.len();
    println!(
        "    {:<24} {} command{}",
        "commands".dimmed(),
        cmd_count,
        crate::util::plural::s(cmd_count)
    );
}

fn bool_label(b: bool) -> colored::ColoredString {
    if b { "on".green() } else { "off".dimmed() }
}

fn parse_bool(value: &str) -> Result<bool> {
    match value.trim().to_lowercase().as_str() {
        "true" | "on" | "yes" | "y" | "1" => Ok(true),
        "false" | "off" | "no" | "n" | "0" => Ok(false),
        other => bail!(
            "expected a boolean (true/false, on/off, yes/no, 1/0); got '{}'",
            other
        ),
    }
}

fn parse_usize(value: &str) -> Result<usize> {
    value
        .trim()
        .parse::<usize>()
        .map_err(|_| anyhow::anyhow!("expected a non-negative integer; got '{}'", value))
}

/// Validate one extra base directory and return the string to store.
///
/// Each entry gets the same `~`-expansion and absolute-path check as `base_dir`
/// (`config::expand_base_path`), but an entry that does not *exist* is only a
/// note: an unmounted drive is a legitimate base, and discovery already treats
/// an absent one as honestly empty. `expand_base_path` deliberately creates
/// nothing — conjuring a missing base would plant an empty directory over a
/// mount point and shadow the drive it stands for.
///
/// Shared with the settings screen's library bases so there is one validator
/// rather than two that can drift.
pub fn normalize_base_entry(raw: &str) -> Result<String> {
    let expanded = crate::core::config::expand_base_path(raw)?;
    if !expanded.is_dir() {
        // Through `diag`, not `eprintln!`: the guided app owns the screen when
        // it changes a setting, and a stray line from here would land in the
        // middle of a frame.
        crate::util::diag::note(format!(
            "{} is not mounted right now — keeping it; it will be indexed when it appears",
            crate::util::paths::display_path(&expanded)
        ));
    }
    crate::util::paths::storable(&expanded, "the base directory")
}

/// Every key `config set` takes, as it is typed, with what it sets: the one
/// list `config set --help`, the refusal of an unknown key and the feature
/// map (`docs/features.md`) are read from. A key added to `apply` and not
/// here is a key nobody can find.
pub const KEYS: &[(&str, &str)] = &[
    (
        "base-dir",
        "Directory where new projects are created (default: home directory)",
    ),
    (
        "bases",
        "Extra project folders to index, comma-separated (empty value clears the list)",
    ),
    (
        "editor",
        "Editor command for opening templates (default: $EDITOR)",
    ),
    (
        "terminal",
        "Terminal emulator to open when launched without one (default: $TERMINAL, else probe; \"none\" disables)",
    ),
    (
        "agent",
        "The agent `fastf agent` starts in a project's folder, as one shell line (default: none)",
    ),
    (
        "hat",
        "The owner name for your own todos; the desk lists them as yours (default: none; FASTF_HAT sets one for a shell)",
    ),
    (
        "theme",
        "The app's palette: auto, doom-one, rich, ansi or mono (default: auto — Doom One where the terminal draws 24-bit colour)",
    ),
    (
        "motion",
        "Whether the app moves: on or off (default: on; a palette with no colour is always off)",
    ),
    (
        "log-level",
        "How much the log keeps: trace, debug, info, warn, error or off (default: info)",
    ),
    (
        "default-template",
        "Slug of template to use without prompting (e.g. music-video)",
    ),
    (
        "date-format",
        "strftime format for the {date} token (default: %Y-%m-%d)",
    ),
    (
        "preview-lines",
        "Lines per file in dry-run preview (default: 8, 0 = none)",
    ),
    (
        "prompt-open-after-create",
        "Ask 'Open project folder?' after `fastf new` (default: true)",
    ),
    (
        "confirm-create",
        "Ask 'Create this project?' in `fastf new` (default: true)",
    ),
    (
        "recent-limit",
        "Default `fastf recent --limit` (default: 20)",
    ),
    (
        "register-naming-pattern",
        "Pattern for `fastf register --rename` w/o a template (default: \"{date}_{name}_{id}\")",
    ),
    (
        "register-name-date",
        "The date `fastf register --rename` writes in the new name: today or created (default: today)",
    ),
    (
        "on-name-collision",
        "What to do when the folder name is taken: suffix (add _2, _3…) or error (default: suffix)",
    ),
    (
        "post_create.git_init",
        "Run `git init` automatically (default: false)",
    ),
    (
        "post_create.reveal",
        "Open folder in file manager automatically (default: false)",
    ),
    (
        "post_create.open_in_editor",
        "Open folder in $EDITOR automatically (default: false)",
    ),
    (
        "post_create.print_path",
        "Print absolute path on stdout (default: false)",
    ),
];

/// The keys as `config set --help` lists them: one a line, the key in a
/// column of its own.
pub fn keys_help() -> String {
    KEYS.iter()
        .map(|(key, what)| format!("  {key:<28}{what}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `fastf config set <key> <value>` — the same write the guided app performs,
/// with its answer printed.
pub fn set(key: &str, value: &str) -> Result<()> {
    let said = set_quietly(key, value)?;
    println!("{said}");
    Ok(())
}

/// The write `set` makes, answering its sentence instead of printing it, for
/// a command that is one key's own door (`fastf hat`).
pub fn set_quietly(key: &str, value: &str) -> Result<String> {
    // Load-mutate-save is a read-modify-write, so it needs the same
    // cross-process lock as ID allocation. Without it, two concurrent
    // `config set` calls each write back their own copy of the whole file and
    // one update is silently lost.
    let mut said = String::new();
    crate::core::operations::update_config(|config| {
        said = apply(config, key, value)?;
        Ok(())
    })?;
    Ok(said)
}

/// What a setting says when it dropped the quotes around the whole value.
const WHOLE_QUOTES: &str =
    "(without the outer quotes: a shell would look for one program named all of it)";

/// Apply one setting to a `Config` already in hand, and say what happened.
///
/// Print-free, so the guided app — which owns the screen and cannot let a
/// `println!` through — writes settings by the same expression the command line
/// does. Every refusal here is the refusal `config set` has always made.
pub fn apply(config: &mut Config, key: &str, value: &str) -> Result<String> {
    let normalized = key.replace('-', "_");
    Ok(match normalized.as_str() {
        "base_dir" => set_base_dir(config, value)?,
        "editor" => match crate::core::config::unwrap_whole_quotes(value) {
            Some(inside) => {
                config.editor = inside.to_string();
                format!("Set editor = {inside}  {}", WHOLE_QUOTES)
            }
            None => {
                config.editor = value.to_string();
                format!("Set editor = {}", value)
            }
        },
        "terminal" => {
            config.terminal = value.to_string();
            format!("Set terminal = {}", value)
        }
        "hat" => set_hat(config, value)?,
        "agent" => {
            let unwrapped = crate::core::config::unwrap_whole_quotes(value);
            config.agent = unwrapped.unwrap_or(value).trim().to_string();
            if unwrapped.is_some() {
                format!("Set agent = {}  {}", config.agent, WHOLE_QUOTES)
            } else if config.agent.is_empty() {
                "Set agent = (none)  — `fastf agent` is off until one is named".to_string()
            } else {
                format!(
                    "Set agent = {}  (`fastf agent <project>` runs it in the project's folder)",
                    config.agent
                )
            }
        }
        "motion" => set_motion(config, value)?,
        "log_level" => set_log_level(config, value)?,
        // A retired key: the app never takes the mouse. Accepted and
        // ignored for the reason `show_banner` and `show_frame` are.
        "mouse" => format!(
            "{normalized} is no longer used — the app never takes the mouse, so text selects as usual and the wheel scrolls"
        ),
        "theme" => set_theme(config, value)?,
        "default_template" => {
            config.default_template = value.to_string();
            format!("Set default_template = {}", value)
        }
        "date_format" => set_date_format(config, value)?,
        "preview_lines" => {
            config.preview_lines = parse_usize(value)?;
            format!("Set preview_lines = {}", config.preview_lines)
        }
        "prompt_open_after_create" => {
            config.prompt_open_after_create = parse_bool(value)?;
            format!(
                "Set prompt_open_after_create = {}",
                config.prompt_open_after_create
            )
        }
        "confirm_create" => {
            config.confirm_create = parse_bool(value)?;
            format!("Set confirm_create = {}", config.confirm_create)
        }
        // Retired keys. Accepted and ignored rather than refused: a
        // config file or a script that still sets one must not start
        // failing.
        "show_banner" | "show_frame" => {
            format!("{normalized} is no longer used — the guided app has no banner and no frame")
        }
        "bases" => set_bases(config, value)?,
        // `recent-default-limit` is the key's older name. It keeps
        // parsing: a config file that names it must not start failing.
        "recent_limit" | "recent_default_limit" => set_recent_limit(config, value)?,
        "register_naming_pattern" => set_register_naming_pattern(config, value)?,
        "register_name_date" => set_register_name_date(config, value)?,
        "on_name_collision" => set_on_name_collision(config, value)?,
        "post_create.git_init" => {
            config.post_create.git_init = parse_bool(value)?;
            format!("Set post_create.git_init = {}", config.post_create.git_init)
        }
        "post_create.reveal" => {
            config.post_create.reveal = parse_bool(value)?;
            format!("Set post_create.reveal = {}", config.post_create.reveal)
        }
        "post_create.open_in_editor" => {
            config.post_create.open_in_editor = parse_bool(value)?;
            format!(
                "Set post_create.open_in_editor = {}",
                config.post_create.open_in_editor
            )
        }
        "post_create.print_path" => {
            config.post_create.print_path = parse_bool(value)?;
            format!(
                "Set post_create.print_path = {}",
                config.post_create.print_path
            )
        }
        _ => bail!(
            "unknown config key '{}'. Valid keys: {}",
            key,
            KEYS.iter()
                .map(|(key, _)| *key)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    })
}

/// Same validation as first-run onboarding — see
/// `config::resolve_base_dir_input`. A raw string would make a quoted
/// `~/Projects` a literal directory named `~`, and a relative path would
/// scatter projects wherever the command ran.
fn set_base_dir(config: &mut Config, value: &str) -> Result<String> {
    let resolved = crate::core::config::resolve_base_dir_input(value)?;
    let chosen = crate::core::config::choose_base_dir(config, &resolved)?;
    let mut said = format!(
        "Set base_dir = {}",
        crate::util::paths::display_path(&chosen.path)
    );
    if let Some(kept) = &chosen.kept {
        said.push('\n');
        said.push_str(&kept_sentence(kept));
    }
    Ok(said)
}

/// What a first base says when it kept the home folder listed.
pub fn kept_sentence(kept: &crate::core::config::KeptFallback) -> String {
    format!(
        "Kept {} in bases: it holds {} project{}, made before a base was set.",
        crate::util::paths::display_path(&kept.path),
        kept.projects,
        crate::util::plural::s(kept.projects)
    )
}

/// The hat is an owner's name, by the owner's rule; empty takes it off.
fn set_hat(config: &mut Config, value: &str) -> Result<String> {
    let value = value.trim();
    let value = value.strip_prefix('@').unwrap_or(value);
    if value.is_empty() {
        config.hat = String::new();
        return Ok("Set hat = (none)  — no todo counts as yours until a hat is set".to_string());
    }
    let owner = crate::core::validated::Owner::parse(value)?;
    config.hat = owner.into_string();
    Ok(format!(
        "Set hat = {}  (`fastf todo add --mine` now gives new todos the owner @{})",
        config.hat, config.hat
    ))
}

fn set_motion(config: &mut Config, value: &str) -> Result<String> {
    let Some(choice) = crate::tui::motion::Motion::parse(value) else {
        bail!("expected on or off; got '{}'", value.trim());
    };
    config.motion = choice.name().to_string();
    Ok(format!(
        "Set motion = {}  ({})",
        choice.name(),
        match choice {
            crate::tui::motion::Motion::On =>
                "a row that changed lights up and fades, the focus eases between the panes",
            crate::tui::motion::Motion::Off => "every frame is a hard cut",
        }
    ))
}

fn set_log_level(config: &mut Config, value: &str) -> Result<String> {
    let Some(level) = crate::util::log::Level::parse(value) else {
        bail!(
            "expected one of {}; got '{}'",
            crate::util::log::Level::NAMES.join(", "),
            value.trim()
        );
    };
    config.log_level = level.name().to_string();
    Ok(format!(
        "Set log_level = {}  ({})",
        level.name(),
        match level {
            crate::util::log::Level::Trace =>
                "every step, and every entry a move or a reconcile touches",
            crate::util::log::Level::Debug => "every step, with what each decided",
            crate::util::log::Level::Info => "every step of every job, and every warning",
            crate::util::log::Level::Warn => "warnings and errors",
            crate::util::log::Level::Error => "errors only",
            crate::util::log::Level::Off => "nothing; a job's own log still keeps its story",
        }
    ))
}

fn set_theme(config: &mut Config, value: &str) -> Result<String> {
    let Some(choice) = crate::tui::theme::ThemeChoice::parse(value) else {
        bail!(
            "expected {}; got '{}'",
            crate::tui::theme::ThemeChoice::NAMES.join(", "),
            value.trim()
        );
    };
    config.theme = choice.name().to_string();
    Ok(format!(
        "Set theme = {}  ({})",
        choice.name(),
        match choice {
            crate::tui::theme::ThemeChoice::Auto => "follows what the terminal announces",
            crate::tui::theme::ThemeChoice::Kind(crate::tui::theme::ThemeKind::Mono) =>
                "no colour, bold and reverse video only",
            crate::tui::theme::ThemeChoice::Kind(crate::tui::theme::ThemeKind::Ansi) =>
                "the terminal's sixteen colours",
            crate::tui::theme::ThemeChoice::Kind(crate::tui::theme::ThemeKind::Rich) =>
                "24-bit colour, muted, on the terminal's own background",
            crate::tui::theme::ThemeChoice::Kind(crate::tui::theme::ThemeKind::DoomOne) =>
                "Doom One: 24-bit colour on its own dark background",
        }
    ))
}

fn set_date_format(config: &mut Config, value: &str) -> Result<String> {
    let preview = crate::util::time::local_date(value).unwrap_or_default();
    if preview.is_empty() {
        bail!(
            "invalid date format '{}' — must be a valid strftime string (e.g. %Y-%m-%d)",
            value
        );
    }
    config.date_format = value.to_string();
    Ok(format!("Set date_format = {}  (today: {})", value, preview))
}

/// Comma-separated list of extra base directories to index. Empty value clears
/// the list.
fn set_bases(config: &mut Config, value: &str) -> Result<String> {
    let mut resolved = Vec::new();
    for raw in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        resolved.push(normalize_base_entry(raw)?);
    }
    config.bases = resolved;
    Ok(if config.bases.is_empty() {
        "Cleared bases".to_string()
    } else {
        format!("Set bases = {}", config.bases.join(", "))
    })
}

fn set_recent_limit(config: &mut Config, value: &str) -> Result<String> {
    let n = parse_usize(value)?;
    if n == 0 {
        bail!("recent_limit must be at least 1");
    }
    config.recent_default_limit = n;
    Ok(format!(
        "Set recent_limit = {}",
        config.recent_default_limit
    ))
}

fn set_register_naming_pattern(config: &mut Config, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("register_naming_pattern cannot be empty");
    }
    crate::core::naming::check_register_pattern(trimmed)?;
    // `{id}` is the safety net — without it the pattern would silently rename
    // several registered folders to the same path.
    if !trimmed.contains("{id}") {
        bail!(
            "register_naming_pattern must contain {{id}} so registered folders get unique names; got '{}'",
            trimmed
        );
    }
    config.register_naming_pattern = trimmed.to_string();
    Ok(format!(
        "Set register_naming_pattern = {}",
        config.register_naming_pattern
    ))
}

fn set_register_name_date(config: &mut Config, value: &str) -> Result<String> {
    let Some(choice) = crate::core::config::NameDate::parse(value) else {
        bail!("expected 'today' or 'created'; got '{}'", value.trim());
    };
    config.register_name_date = choice;
    Ok(format!(
        "Set register_name_date = {}  ({})",
        choice.as_str(),
        match choice {
            crate::core::config::NameDate::Today => "a renamed folder carries today's date",
            crate::core::config::NameDate::Created =>
                "a renamed folder carries its record's created date",
        }
    ))
}

fn set_on_name_collision(config: &mut Config, value: &str) -> Result<String> {
    config.on_name_collision = match value.trim().to_lowercase().as_str() {
        "suffix" => crate::core::config::NameCollision::Suffix,
        "error" => crate::core::config::NameCollision::Error,
        // The *setter* is still strict: a typo typed at the command line is a
        // mistake to report, where a typo already sitting in a config file
        // must not stop every command.
        other => bail!("expected 'suffix' or 'error'; got '{other}'"),
    };
    Ok(format!(
        "Set on_name_collision = {}  ({})",
        config.on_name_collision,
        if config.suffix_on_name_collision() {
            "a taken folder name gets _2, _3, …"
        } else {
            "a taken folder name is refused"
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `$EDITOR` is shell syntax, and the row's own "from" words name the
    /// variable the way the platform's people say it.
    #[test]
    fn the_editor_row_names_the_variable_the_way_the_platform_does() {
        assert_eq!(editor_source("nano", true, false), "nano (from $EDITOR)");
        assert_eq!(
            editor_source("nano", false, false),
            "nano ($EDITOR is not set)"
        );
        assert_eq!(
            editor_source("notepad", true, true),
            "notepad (from the EDITOR variable)"
        );
        assert_eq!(
            editor_source("notepad", false, true),
            "notepad (the EDITOR variable is not set)"
        );
    }

    /// Windows has no konsole to probe: the row says what it would do there.
    #[test]
    fn the_terminal_row_lists_no_linux_emulator_on_windows() {
        let linux = terminal_probe(false);
        assert!(linux.contains("konsole"), "{linux}");
        let windows = terminal_probe(true);
        for linux_only in ["konsole", "gnome-terminal", "kitty"] {
            assert!(!windows.contains(linux_only), "{windows}");
        }
        assert!(windows.contains("Windows Terminal"), "{windows}");
    }
}
