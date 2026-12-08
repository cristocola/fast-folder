//! `docs/features.md`: every command and flag, every key of the app and every
//! setting, built from the declarations themselves — clap's command tree, the
//! app's registry (`tui::command::COMMANDS`) and the settings list
//! (`cli::config::KEYS`) — so the map cannot fall behind the code.
//!
//! `fastf feature-map` prints it (hidden: the test and the release read it),
//! and `tests/feature_map.rs` compares it with the tracked file. The text
//! must be the same on every platform: nothing here may read the machine.

use std::fmt::Write as _;

use crate::tui::command::{COMMANDS, Category, Command, Context};

/// The whole map, from the command tree `main` declares.
pub fn render(cli: &clap::Command) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push_str("\n## Commands\n");
    for sub in visible_subcommands(cli) {
        command_section(&mut out, &format!("fastf {}", sub.get_name()), sub);
    }
    out.push_str("\n## The app\n\n");
    out.push_str(
        "Every command of the guided app, by category, with its keys and where\n\
         they work. A command with no key is in the command palette.\n",
    );
    for category in CATEGORIES {
        let commands: Vec<&Command> = COMMANDS
            .iter()
            .filter(|command| command.category == category)
            .collect();
        if commands.is_empty() {
            continue;
        }
        let _ = write!(out, "\n### {}\n\n", category.label());
        for command in commands {
            app_line(&mut out, command);
        }
    }
    out.push_str("\n## Settings\n\n");
    out.push_str(
        "What `fastf config set <key> <value>` takes; `config.toml` holds the\n\
         same keys with `_` for `-`.\n\n",
    );
    for (key, what) in crate::cli::config::KEYS {
        let _ = writeln!(out, "- `{key}` — {}", one_line(what));
    }
    out
}

const HEADER: &str = "# Feature map

Every command and flag of `fastf`, every key of the guided app, and every
setting, **generated from the code** — the command-line declarations, the
app's command registry and the list of settings — so it lists exactly what
the release does. It is the index; the guides explain:
[cli.md](cli.md), [app.md](app.md), [config.md](config.md).

Do not edit it by hand: `tests/feature_map.rs` fails when it differs from the
code, and `FASTF_UPDATE_FEATURES=1 cargo test --test feature_map` rewrites it.
";

/// Every category, in the order the help overlay shows them.
const CATEGORIES: [Category; 7] = [
    Category::Navigate,
    Category::Search,
    Category::Project,
    Category::Library,
    Category::Templates,
    Category::Settings,
    Category::Help,
];

fn visible_subcommands(command: &clap::Command) -> impl Iterator<Item = &clap::Command> {
    command
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set() && sub.get_name() != "help")
}

/// One command: its heading, its one-line help, its flags; then each of its
/// own subcommands the same way.
fn command_section(out: &mut String, path: &str, command: &clap::Command) {
    let _ = write!(out, "\n### `{path}`\n\n");
    if let Some(about) = command.get_about() {
        let _ = writeln!(out, "{}", one_line(&about.to_string()));
    }
    let flags: Vec<&clap::Arg> = command
        .get_arguments()
        .filter(|arg| !arg.is_hide_set() && arg.get_long().is_some())
        .filter(|arg| !matches!(arg.get_id().as_str(), "help" | "version"))
        .collect();
    if !flags.is_empty() {
        out.push('\n');
    }
    for arg in flags {
        let _ = writeln!(out, "- {} — {}", flag_name(arg), arg_help(arg));
    }
    for sub in visible_subcommands(command) {
        command_section(out, &format!("{path} {}", sub.get_name()), sub);
    }
}

/// `` `-n`, `--limit <N>` ``: the short spelling, the long one, and the
/// value it takes.
fn flag_name(arg: &clap::Arg) -> String {
    let long = arg.get_long().unwrap_or_default();
    let value = if arg.get_action().takes_values() {
        let names: Vec<String> = arg
            .get_value_names()
            .map(|names| names.iter().map(|name| format!("<{name}>")).collect())
            .unwrap_or_else(|| vec![format!("<{}>", arg.get_id().as_str().to_uppercase())]);
        format!(" {}", names.join(" "))
    } else {
        String::new()
    };
    match arg.get_short() {
        Some(short) => format!("`-{short}`, `--{long}{value}`"),
        None => format!("`--{long}{value}`"),
    }
}

fn arg_help(arg: &clap::Arg) -> String {
    arg.get_help()
        .map(|help| one_line(&help.to_string()))
        .unwrap_or_default()
}

/// One app command: its title, its keys in the contexts it answers in, and
/// what it does.
fn app_line(out: &mut String, command: &Command) {
    let keys: Vec<String> = command
        .keys
        .iter()
        .map(|key| format!("`{}`", key.label()))
        .collect();
    let keys = if keys.is_empty() {
        "palette".to_string()
    } else {
        keys.join(", ")
    };
    let _ = writeln!(
        out,
        "- **{}** — {} — {} ({})",
        command.title,
        keys,
        one_line(command.description),
        contexts(command.contexts)
    );
}

/// Where a command's keys work, in `Context::ALL`'s order, by each
/// context's own label.
fn contexts(of: &[Context]) -> String {
    Context::ALL
        .iter()
        .filter(|ctx| of.contains(ctx))
        .map(|ctx| ctx.label())
        .collect::<Vec<_>>()
        .join(", ")
}

/// A help text as one line: its first paragraph, its lines joined, so a
/// list item stays one item.
fn one_line(text: &str) -> String {
    text.split("\n\n")
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A help text keeps its first paragraph, on one line.
    #[test]
    fn a_help_text_is_one_line_of_its_first_paragraph() {
        assert_eq!(one_line("one\n  two\n\nthree"), "one two");
        assert_eq!(one_line(""), "");
    }

    /// Every category the registry uses is drawn, so no command is left
    /// out of the map.
    #[test]
    fn every_command_is_in_a_category_the_map_draws() {
        for command in COMMANDS {
            assert!(
                CATEGORIES.contains(&command.category),
                "{:?} is in a category the map skips",
                command.id
            );
        }
    }
}
