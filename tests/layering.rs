//! The layering rule, enforced by reading the source.
//!
//! `core` and `util` are the parts of fastf that both surfaces — the CLI and the
//! guided TUI — sit on top of. A prompt inside one of them is a prompt a
//! non-interactive caller cannot answer, and a scripted run blocks on it.
//!
//! A source scan is the only check that holds here: an import is not something a
//! runtime test can observe, and the rule has to fail the build the moment it is
//! broken rather than the next time somebody reads the module list.

use std::fs;
use std::path::{Path, PathBuf};

/// Every `.rs` file under `src/<layer>`.
fn sources(layer: &str) -> Vec<PathBuf> {
    fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }

    let mut found = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join(layer),
        &mut found,
    );
    assert!(
        !found.is_empty(),
        "no sources found under src/{layer} — the scan would pass vacuously"
    );
    found
}

/// A file that holds only unit tests: one named `tests.rs`, or anything in a
/// `tests/` folder beside the module it tests. Judged on the path below `src/`,
/// so a checkout that happens to sit under a folder named `tests` exempts
/// nothing.
fn is_test_file(path: &Path) -> bool {
    let below = path
        .strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
        .unwrap_or(path);
    below.file_name().is_some_and(|name| name == "tests.rs")
        || below
            .parent()
            .is_some_and(|dir| dir.components().any(|part| part.as_os_str() == "tests"))
}

/// The lines of a source file that are production code, numbered from one:
/// not a comment, and not inside a module behind `cfg(test)` — **wherever in
/// the file that module is**. A scan that stops at the first test module reads
/// nothing below it.
///
/// A module's end is found by its indentation, the way rustfmt writes it (a
/// `}` alone at the indentation of its `mod` line): counting braces would
/// count the ones in strings and in `'{'`.
fn production_lines(text: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut gated = false;
    let mut closing: Option<String> = None;
    for (index, line) in text.lines().enumerate() {
        if let Some(end) = &closing {
            if line == end {
                closing = None;
            }
            continue;
        }
        let trimmed = line.trim_start();
        let is_mod = trimmed.starts_with("mod ")
            || trimmed.starts_with("pub mod ")
            || trimmed.starts_with("pub(crate) mod ")
            || trimmed.starts_with("pub(super) mod ");
        if gated && is_mod {
            gated = false;
            // `mod tests;` is a file of its own, which `is_test_file` knows.
            if trimmed.ends_with('{') {
                let indent = &line[..line.len() - trimmed.len()];
                closing = Some(format!("{indent}}}"));
            }
            continue;
        }
        // An attribute may sit between the gate and its module.
        if !trimmed.starts_with("#[") {
            gated = false;
        }
        if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test") {
            gated = true;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        lines.push((index + 1, line));
    }
    lines
}

/// The scans read what is below a test module too, and nothing inside one.
#[test]
fn a_scan_reads_the_code_below_a_test_module() {
    let text = "\
fn above() {}
// a comment
#[cfg(test)]
mod tests {
    fn inside() {
        let brace = '{';
    }
}

impl Below {
    #[cfg(test)]
    #[allow(dead_code)]
    mod nested {
        fn also_inside() {}
    }
    fn below() {}
}
#[cfg(test)]
mod elsewhere;
fn last() {}
";
    let read: Vec<&str> = production_lines(text)
        .into_iter()
        .map(|(_, line)| line.trim())
        .filter(|line| line.starts_with("fn "))
        .collect();
    assert_eq!(read, ["fn above() {}", "fn below() {}", "fn last() {}"]);
    assert_eq!(production_lines(text)[0], (1, "fn above() {}"));
}

/// Nothing under `core/` may ask a question. The same functions serve scripted,
/// non-interactive runs, where there is no terminal to prompt on and no user
/// watching one — so a prompt there is a hang no caller can avoid.
#[test]
fn core_does_not_prompt() {
    let mut offenders = Vec::new();
    for path in sources("core") {
        let text = fs::read_to_string(&path).unwrap();
        if text.contains("tui::prompt") || text.contains("tui::inline") {
            offenders.push(path.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "core must not prompt — move the interactive part to src/tui/:\n  {}",
        offenders.join("\n  ")
    );
}

/// `dialoguer` is gone. Every prompt fastf draws — the app's modals and the
/// command line's inline ones — is ratatui on crossterm, which is what makes
/// `fastf copy lullaby`'s picker and the guided app look like one tool.
///
/// A scan, because the point is that nothing reintroduces it: a second prompt
/// library is a second set of cancel semantics, and Esc has to back out of
/// every prompt the same way.
#[test]
fn dialoguer_is_gone() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let declared: Vec<&str> = manifest
        .lines()
        .filter(|line| line.trim_start().starts_with("dialoguer"))
        .collect();
    assert!(
        declared.is_empty(),
        "dialoguer is back in Cargo.toml — remove it: the command line prompts through \
         `tui::prompt`, the app through its modals:\n  {}",
        declared.join("\n  ")
    );

    let mut offenders = Vec::new();
    let mut files: Vec<PathBuf> = ["core", "util", "cli", "tui"]
        .into_iter()
        .flat_map(sources)
        .collect();
    files.push(root.join("src").join("main.rs"));
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            if line.contains("dialoguer") {
                offenders.push(format!("{}:{}", path.display(), number + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these still name dialoguer — prompt through `tui::prompt` on the command line, or \
         a modal in the app:\n  {}",
        offenders.join("\n  ")
    );
}

/// `core` and `util` produce data; `cli` and `tui` render it.
///
/// Both surfaces render the same operations, so a `println!` inside `core` is
/// output neither can suppress, redirect or translate — and `colored` inside
/// `core` is ANSI in a stdout a script is piping. The exceptions are named here
/// rather than left to judgement: `util::diag` is the one warning sink, and
/// `util::trace` writes its counts by design.
#[test]
fn core_and_util_do_not_render() {
    const RENDERING: [&str; 5] = ["use colored", "println!", "eprintln!", "print!", "eprint!"];
    // Matched on the file name, not a `"util/diag.rs"` suffix: `Path::display`
    // uses the platform separator, so a `/` suffix never matches on Windows
    // and the list would flag `util::diag` itself there.
    const ALLOWED: [&str; 2] = ["diag.rs", "trace.rs"];

    let mut offenders = Vec::new();
    for layer in ["core", "util"] {
        for path in sources(layer) {
            let shown = path.display().to_string();
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            // A unit test may print: it is describing a failure to a human
            // who is already looking at a terminal.
            if ALLOWED.contains(&file_name.as_str()) || is_test_file(&path) {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            // A comment may name a macro without calling it.
            for (number, line) in production_lines(&text) {
                if RENDERING.iter().any(|marker| line.contains(marker)) {
                    offenders.push(format!("{shown}:{number}  {}", line.trim()));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "core and util must not render — return the data, or warn through \
         `util::diag`:\n  {}",
        offenders.join("\n  ")
    );
}

/// The layers below never reach up into the ones above.
#[test]
fn core_and_util_do_not_import_the_surfaces() {
    const UPWARD: [&str; 2] = ["crate::cli", "crate::tui"];

    let mut offenders = Vec::new();
    for layer in ["core", "util"] {
        for path in sources(layer) {
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                // A doc link is not a dependency: `[crate::tui::runtime]` in a
                // comment tells a reader where something is used, and removing
                // it would make the documentation worse to satisfy a rule about
                // code.
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if UPWARD.iter().any(|marker| line.contains(marker)) {
                    offenders.push(format!(
                        "{}:{}  {}",
                        path.display(),
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "core and util must not depend on a surface — return the data and let the surface \
         act on it, or move the code to src/cli or src/tui:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Two modules take the terminal**, and nothing else may: Esc has to back
/// out of every prompt the same way, and that cannot be kept by remembering.
///
/// `tui::runtime` owns the alternate screen for the guided app; `tui::inline`
/// owns the last few rows for a command-line prompt. A third owner is two
/// unsynchronised writers on one tty, which is how a frame comes back with
/// somebody else's line in the middle of it.
#[test]
fn only_the_runtime_touches_the_terminal() {
    const TAKING: [&str; 5] = [
        "enable_raw_mode",
        "EnterAlternateScreen",
        "Terminal::with_options",
        "Terminal::new",
        "event::read",
    ];

    let mut offenders = Vec::new();
    for layer in ["tui", "cli"] {
        for path in sources(layer) {
            // The two modules themselves, by their place: the files of
            // `tui/runtime/` and `tui/inline.rs`. A `runtime` folder or an
            // `inline.rs` anywhere else is not one of them.
            let in_runtime = path
                .parent()
                .is_some_and(|folder| folder.ends_with(Path::new("tui").join("runtime")));
            // `tui::testing` builds its `Terminal` on a `TestBackend`, in
            // memory: no terminal is taken.
            if in_runtime
                || path.ends_with(Path::new("tui").join("inline.rs"))
                || path.ends_with(Path::new("tui").join("testing.rs"))
            {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if TAKING.iter().any(|marker| line.contains(marker)) {
                    offenders.push(format!(
                        "{}:{}  {}",
                        path.display(),
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "only tui::runtime and tui::inline may take the terminal — ask the runtime for it \
         with an `Effect`, or draw the rows with `tui::inline`:\n  {}",
        offenders.join("\n  ")
    );
}

/// The same rule one layer down. `util` is under `core`.
///
/// The one thing `util` may do about a terminal is ask whether there *is* one
/// (`util::tty`) and put the cursor back after a signal (`util::interrupt`).
#[test]
fn util_does_not_prompt() {
    let mut offenders = Vec::new();
    for path in sources("util") {
        let text = fs::read_to_string(&path).unwrap();
        if text.contains("tui::prompt") || text.contains("tui::inline") {
            offenders.push(path.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "util must not prompt — return what is needed and let the caller ask through \
         `tui::prompt`:\n  {}",
        offenders.join("\n  ")
    );
}

/// The guided app's terminal library stays inside `tui`.
///
/// `ratatui` and `crossterm` are how the dashboard is drawn and how its keys
/// are read. Nothing below `tui` may know about either: `core` and `util` serve
/// scripted runs with no terminal, and `cli` prints — a key read or a frame
/// drawn from there would be a second, unsynchronised owner of the screen.
#[test]
fn ratatui_and_crossterm_stay_under_tui() {
    const TERMINAL: [&str; 2] = ["ratatui", "crossterm"];

    let mut offenders = Vec::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<PathBuf> = ["core", "util", "cli"]
        .into_iter()
        .flat_map(sources)
        .collect();
    files.push(root.join("src").join("main.rs"));
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            // Asking how wide the terminal is, is not drawing on it. `cli`
            // prints progress lines that must not soft-wrap, and one width
            // query is the honest way to know.
            if line.contains("crossterm::terminal::size") {
                continue;
            }
            if TERMINAL.iter().any(|marker| line.contains(marker)) {
                offenders.push(format!(
                    "{}:{}  {}",
                    path.display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "only src/tui may name ratatui or crossterm — move the code under src/tui, or ask \
         `crossterm::terminal::size` if all it needs is the width:\n  {}",
        offenders.join("\n  ")
    );
}

/// Every mutation of the templates directory goes through `core::operations`,
/// which holds `DataLock`.
///
/// A manifest written with no lock held can be read half-finished by a
/// `fastf new` in another terminal — `load_all` is what every create reads —
/// and a `remove_dir_all` racing a create removes files out from under it.
///
/// A source scan is the only check that holds: the rule is about which function
/// is called, and a runtime test would only catch the race it happened to
/// schedule.
#[test]
fn the_surfaces_do_not_write_templates_themselves() {
    const FORBIDDEN: [&str; 2] = ["save_to_file(", "remove_dir_all("];

    let mut offenders = Vec::new();
    for layer in ["cli", "tui"] {
        for path in sources(layer) {
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                for call in FORBIDDEN {
                    if trimmed.contains(call) {
                        offenders.push(format!("{}:{}: {}", path.display(), number + 1, trimmed));
                    }
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a surface must call core::operations::{{save_template, delete_template}}, \
         which take the data lock:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Paths are canonicalized through `util::paths::canonical`**, never
/// `Path::canonicalize`. On Windows the std call fails for every path on a
/// drive the mount manager does not know — an rclone or other WinFsp mount, a
/// RAM disk — and one direct call left in a mutation is a verb that works
/// everywhere except there. Test modules may compare against std's answer.
#[test]
fn every_canonicalization_goes_through_the_helper() {
    let mut offenders = Vec::new();
    for layer in ["cli", "core", "tui", "util"] {
        for path in sources(layer) {
            if is_test_file(&path) {
                continue;
            }
            // The helper's own call is the one allowed.
            let helper = path.ends_with(Path::new("util").join("paths.rs"));
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in production_lines(&text) {
                let trimmed = line.trim_start();
                if helper && trimmed == "match path.canonicalize() {" {
                    continue;
                }
                if trimmed.contains(".canonicalize()") || trimmed.contains("fs::canonicalize(") {
                    offenders.push(format!("{}:{number}: {trimmed}", path.display()));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "call util::paths::canonical instead:\n  {}",
        offenders.join("\n  ")
    );
}

/// **One mechanism asks a filesystem again**: `util::fs_retry`, whose schedules
/// are the only pauses `core` takes for it. A `sleep` anywhere else under
/// `src/core` is a retry loop written by hand, on a schedule nobody else knows.
/// The pauses that are not retries are named here, with what each waits for.
#[test]
fn core_asks_again_only_through_fs_retry() {
    const ALLOWED: [(&str, usize, &str); 2] = [
        ("jobs.rs", 2, "a worker process saying it has started"),
        (
            "removal.rs",
            1,
            "a listing catching up, between two listings of one folder",
        ),
    ];

    let mut offenders = Vec::new();
    for path in sources("core") {
        if is_test_file(&path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(&path).unwrap();
        let mut found = Vec::new();
        for (number, line) in production_lines(&text) {
            let trimmed = line.trim_start();
            if trimmed.contains("sleep(") {
                found.push(format!("{}:{}: {trimmed}", path.display(), number));
            }
        }
        let allowed = ALLOWED
            .iter()
            .find(|(file, ..)| *file == name)
            .map_or(0, |(_, count, _)| *count);
        if found.len() != allowed {
            offenders.push(format!(
                "{name}: {} pause(s) where {allowed} are accounted for\n    {}",
                found.len(),
                found.join("\n    ")
            ));
        }
    }
    assert!(
        offenders.is_empty(),
        "ask again through `util::fs_retry` (a `Retry` on one of its schedules), or name \
         what the pause waits for in this test:\n  {}",
        offenders.join("\n  ")
    );
}

/// **A folder is renamed through `fs_retry::rename_dir`**, whose schedule
/// outlasts a program holding a file in it for a moment; the file rename's is a
/// third of a second, and a bare `fs::rename` does not ask again at all.
/// Nothing in a call says which of the two it renames, so every other rename
/// under `src/core` is named here with what it renames.
#[test]
fn core_renames_a_folder_through_rename_dir() {
    const NOT_A_FOLDER: [(&str, &str, &str); 5] = [
        (
            "project_info.rs",
            "fs_retry::rename(",
            "the record file, set aside and put back",
        ),
        (
            "assets.rs",
            "fs_retry::rename(",
            "a copied file, from its temporary name",
        ),
        (
            "transaction.rs",
            "fs_retry::rename(",
            "a file an old staging folder held",
        ),
        (
            "move_engine.rs",
            "fs::rename(",
            "the rename whose refusal is the signal to stage",
        ),
        (
            "move_preflight.rs",
            "fs::rename(",
            "the probe's own folder, asked again by class",
        ),
    ];

    let mut offenders = Vec::new();
    for path in sources("core") {
        if is_test_file(&path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in production_lines(&text) {
            let trimmed = line.trim_start();
            for call in ["fs_retry::rename(", "fs::rename("] {
                let named = NOT_A_FOLDER
                    .iter()
                    .any(|(file, allowed, _)| *file == name && *allowed == call);
                if trimmed.contains(call) && !named {
                    offenders.push(format!("{}:{}: {trimmed}", path.display(), number));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "rename a folder through `fs_retry::rename_dir`, or name what this renames in \
         this test:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Core removes through `util::fs_retry`**, which on Windows waits out the
/// handle an indexer or a scanner holds on what was just written and sets
/// the read-only attribute aside, and is the call itself everywhere else. A
/// bare `fs::remove_*` fails there on what a moment would have let go. The
/// ones that are meant to fail at once are named here.
#[test]
fn core_removes_through_fs_retry() {
    const AT_ONCE: [(&str, usize, &str); 1] = [(
        "transaction.rs",
        2,
        "a staging folder that may still hold something, which is then meant to stay",
    )];

    let mut offenders = Vec::new();
    for path in sources("core") {
        if is_test_file(&path) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(&path).unwrap();
        let mut found = Vec::new();
        for (number, line) in production_lines(&text) {
            let trimmed = line.trim_start();
            if ["fs::remove_file(", "fs::remove_dir(", "fs::remove_dir_all("]
                .iter()
                .any(|call| trimmed.contains(call))
            {
                found.push(format!("{}:{}: {trimmed}", path.display(), number));
            }
        }
        let allowed = AT_ONCE
            .iter()
            .find(|(file, ..)| *file == name)
            .map_or(0, |(_, count, _)| *count);
        if found.len() != allowed {
            offenders.push(format!(
                "{name}: {} bare removal(s) where {allowed} are accounted for\n    {}",
                found.len(),
                found.join("\n    ")
            ));
        }
    }
    assert!(
        offenders.is_empty(),
        "remove through `util::fs_retry`, or name in this test why this one fails at \
         once:\n  {}",
        offenders.join("\n  ")
    );
}

/// **A path is shown through `util::paths::display_path`.** On Windows a path
/// that has been canonicalized carries the `\\?\` prefix, which is what makes
/// long paths work and is not for reading: `Path::display` prints it, in a
/// message, an error or the log. What is left of `.display()` is a path that
/// is kept as text (`.display().to_string()`, where a stored path needs the
/// prefix it came with) and a path relative to something, which has none.
#[test]
fn a_path_is_shown_through_display_path() {
    const RELATIVE: [(&str, usize, &str); 1] =
        [("lifecycle.rs", 1, "a mount's path inside the project")];

    let mut offenders = Vec::new();
    for layer in ["core", "cli", "tui", "util"] {
        for path in sources(layer) {
            if is_test_file(&path) || path.ends_with(Path::new("util").join("paths.rs")) {
                continue;
            }
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = fs::read_to_string(&path).unwrap();
            let mut found = Vec::new();
            for (number, line) in production_lines(&text) {
                let trimmed = line.trim_start();
                let shown = trimmed.matches(".display()").count();
                let kept = trimmed.matches(".display().to_string()").count();
                // `.display()` alone on its line is followed by `.to_string()`
                // on the next, where rustfmt broke the chain.
                if shown > kept && trimmed != ".display()" {
                    found.push(format!("{}:{}: {trimmed}", path.display(), number));
                }
            }
            let allowed = RELATIVE
                .iter()
                .find(|(file, ..)| *file == name)
                .map_or(0, |(_, count, _)| *count);
            if found.len() != allowed {
                offenders.push(format!(
                    "{name}: {} shown with `.display()` where {allowed} are accounted for\n    {}",
                    found.len(),
                    found.join("\n    ")
                ));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "show a path with `util::paths::display_path`:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Environment mutation lives in exactly one place per binary.**
///
/// `setenv` is not thread-safe at the libc level, so two mutexes over the same
/// process-global variables is one lock too many: they race each other and every
/// `env::var` in the binary.
///
/// Under `src/`, the one place is `util::test_env`. Under `tests/`, it is
/// `common::env`. A helper that reaches for `set_var` itself looks like
/// isolation and provides none.
#[test]
fn environment_mutation_goes_through_one_guard_per_binary() {
    fn offenders_in(root: &Path, allowed: &Path) -> Vec<String> {
        let mut offenders = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                // Compared component-wise, never as a `/`-suffixed string:
                // `Path::display` uses the platform separator, so a `"a/b.rs"`
                // suffix silently matches nothing on Windows.
                if path.ends_with(allowed) {
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap();
                for (number, line) in text.lines().enumerate() {
                    let trimmed = line.trim_start();
                    if trimmed.starts_with("//") {
                        continue;
                    }
                    // Split so the scanner does not match its own needles.
                    if trimmed.contains(concat!("set_", "var("))
                        || trimmed.contains(concat!("remove_", "var("))
                    {
                        offenders.push(format!("{}:{}", path.display(), number + 1));
                    }
                }
            }
        }
        offenders
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut offenders = offenders_in(&root.join("src"), Path::new("util/test_env.rs"));
    offenders.extend(offenders_in(
        &root.join("tests"),
        Path::new("common/env.rs"),
    ));

    assert!(
        offenders.is_empty(),
        "environment mutation belongs in util::test_env (src) or common::env (tests):\n  {}",
        offenders.join("\n  ")
    );
}

/// **The arrows are spelled in one place, and the hint bar spells nothing.**
///
/// A key line written by hand is correct on the day it is written and drifts
/// from the registry after, and a runtime test cannot see a string literal.
///
/// Two rules, and they differ because the surfaces do:
///
/// - **No view module writes an arrow as a key.** An arrow is always a
///   command, so `command::movement_pair` and `command::key_of` can always
///   answer for it.
/// - **`view/dashboard.rs` writes no key label at all.** It draws the hint
///   bar, which is the one place a key is advertised, and every pair on it is
///   a command.
///
/// The key lines a widget draws inside its own frame keep their literals:
/// `Ctrl-S` in a text area and `Tab` in a form are the widget's, not the
/// registry's, and naming them where they are consumed is the exception
/// `src/tui/CLAUDE.md` makes for them.
#[test]
fn no_key_line_is_written_by_hand() {
    const ARROWS: [&str; 5] = ["↑↓", "↑ ↓", "\"↑\"", "\"↓\"", "\"←\""];
    // What `Key::label()` can produce for a key no widget consumes.
    const LABELS: [&str; 8] = [
        "\"Esc", "\"Enter", "\"Space", "\"PgUp", "\"PgDn", "\"Home", "\"End", "\"Ctrl-",
    ];

    let mut offenders = Vec::new();
    for path in sources("tui") {
        // Anywhere under `view/`, a folder of its own included.
        let in_view = path
            .strip_prefix(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join("tui"),
            )
            .is_ok_and(|below| below.starts_with("view"));
        if !in_view {
            continue;
        }
        let dashboard = path.file_name().is_some_and(|n| n == "dashboard.rs");
        let text = fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with("///") {
                continue;
            }
            let banned = ARROWS
                .iter()
                .chain(dashboard.then_some(LABELS.iter()).into_iter().flatten());
            for needle in banned {
                if line.contains(needle) {
                    offenders.push(format!("{}:{}  {}", path.display(), n + 1, code.trim()));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a key line is written by hand — read it from `tui::command` instead:\n  {}",
        offenders.join("\n  ")
    );
}

/// Every `fn <name>` in `text`: the attributes right above it, and its lines
/// from the signature to the `}` at the signature's indentation — found the
/// way `production_lines` finds a module's end.
fn functions_named<'a>(text: &'a str, name: &str) -> Vec<(Vec<&'a str>, Vec<&'a str>)> {
    let lines: Vec<&str> = text.lines().collect();
    let signature = format!("fn {name}(");
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || !trimmed.contains(&signature) {
            continue;
        }
        let indent = &line[..line.len() - trimmed.len()];
        let close = format!("{indent}}}");
        let end = if trimmed.ends_with('}') {
            at
        } else {
            (at..lines.len())
                .find(|&i| lines[i] == close)
                .unwrap_or_else(|| panic!("no end found for `{trimmed}`"))
        };
        let attributes = lines[..at]
            .iter()
            .rev()
            .map(|line| line.trim())
            .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
            .filter(|line| line.starts_with("#["))
            .collect();
        found.push((attributes, lines[at..=end].to_vec()));
    }
    found
}

/// **A second signal leaves through `_exit`, never `std::process::exit`, on
/// unix.** The handler runs on whatever thread the signal lands on, and
/// `exit` flushes stdout under a lock that thread may hold inside
/// `println!` — a panic in the handler — and an exit started inside the
/// exit `main` makes after the first interrupt waits on itself for ever. No
/// test can choose where a signal lands, so the path is read: every function
/// the unix handler reaches, and each restore registered for it, names no
/// `process::exit`; the unix `exit_now` is `_exit`; and `process::exit`
/// appears in `util/interrupt.rs` only in the exit for other platforms.
#[test]
fn the_second_signal_exits_through_underscore_exit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    // Split so the scanner does not match its own needle.
    let exit = concat!("process", "::exit");
    let interrupt = read("util/interrupt.rs");

    let on_the_path: [(&str, &str); 10] = [
        ("util/interrupt.rs", "install_platform"),
        ("util/interrupt.rs", "ctrl_c"),
        ("util/interrupt.rs", "hang_up"),
        ("util/interrupt.rs", "flag"),
        ("util/interrupt.rs", "on_second_signal"),
        ("util/interrupt.rs", "restore_terminal"),
        ("tui/runtime/mod.rs", "restore_on_signal"),
        ("tui/inline.rs", "restore_inline"),
        ("util/tty.rs", "restore_cooked_mode"),
        ("util/tty.rs", "write_raw"),
    ];
    for (file, name) in on_the_path {
        let text = read(file);
        let found = functions_named(&text, name);
        assert!(!found.is_empty(), "no `fn {name}` in src/{file}");
        for (attributes, body) in found {
            if attributes.iter().any(|a| a.contains("windows")) {
                continue;
            }
            let named = body.iter().find(|line| {
                let code = line.trim_start();
                !code.starts_with("//") && code.contains(exit)
            });
            assert!(
                named.is_none(),
                "`{name}` in src/{file} is on the signal handler's path and names `{exit}`: {}",
                named.unwrap().trim()
            );
        }
    }

    let flag = functions_named(&interrupt, "flag");
    assert!(
        flag.iter()
            .all(|(_, body)| body.iter().any(|line| line.contains("exit_now("))),
        "the second signal leaves through `exit_now`"
    );

    let exits = functions_named(&interrupt, "exit_now");
    let unix = exits
        .iter()
        .find(|(attributes, _)| attributes.contains(&"#[cfg(unix)]"))
        .expect("an `exit_now` for unix");
    assert!(
        unix.1.iter().any(|line| line.contains("libc::_exit(")),
        "the unix `exit_now` is `_exit`:\n{}",
        unix.1.join("\n")
    );
    let elsewhere: Vec<&str> = exits
        .iter()
        .filter(|(attributes, _)| attributes.contains(&"#[cfg(not(unix))]"))
        .flat_map(|(_, body)| body.iter().copied())
        .collect();
    for (number, line) in production_lines(&interrupt) {
        if line.contains(exit) {
            assert!(
                elsewhere.contains(&line),
                "src/util/interrupt.rs:{number} names `{exit}` outside the exit for other \
                 platforms: {}",
                line.trim()
            );
        }
    }
}

/// The production lines of every source file under `layers`, with its path,
/// test files left out.
fn production_sources(layers: &[&str]) -> Vec<(PathBuf, String)> {
    layers
        .iter()
        .flat_map(|layer| sources(layer))
        .filter(|path| !is_test_file(path))
        .map(|path| {
            let text = fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect()
}

/// **`Config::load()` is never defaulted.** It already answers `Ok(default)`
/// for a file that is not there, so a fallback only hides a file that does
/// not parse — and the configuration says which folders are the library.
#[test]
fn a_configuration_that_does_not_load_is_never_defaulted() {
    let mut offenders = Vec::new();
    for (path, text) in production_sources(&["cli", "core", "tui", "util"]) {
        let code: String = production_lines(&text)
            .into_iter()
            .map(|(_, line)| format!("{}\n", line.trim()))
            .collect();
        for (at, _) in code.match_indices("Config::load()") {
            let statement = code[at..].split(';').next().unwrap_or_default();
            let defaulted = statement.contains("unwrap_or_default()")
                || (["unwrap_or_else(", "unwrap_or("]
                    .iter()
                    .any(|call| statement.contains(call))
                    && statement.contains("default("));
            if defaulted {
                offenders.push(format!(
                    "{}: {}",
                    path.display(),
                    statement.replace('\n', " ")
                ));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "propagate the error with `?` instead, whose `hint:` names the file:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Where fastf keeps its things is asked fresh, and never panics**:
/// `install_dir` exits with a sentence rather than `.expect`ing, and neither
/// it nor `try_install_dir` memoizes, since the suites swap
/// `FASTF_INSTALL_DIR` inside one process. And the counter's floor and its
/// propagation never read an unreadable data-dir counter as zero, which
/// would restart the numbering an unplugged base remembers.
#[test]
fn the_data_dir_and_the_counter_floor_are_read_as_they_are() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let paths = fs::read_to_string(src.join("util").join("paths.rs")).unwrap();
    let counter = fs::read_to_string(src.join("core").join("counter.rs")).unwrap();
    let checks: [(&str, &str, &[&str], &str); 4] = [
        (
            "util/paths.rs",
            "install_dir",
            &[
                ".expect(",
                "OnceLock",
                "LazyLock",
                "static ",
                "thread_local",
            ],
            "exit with the sentence `try_install_dir` gives, and resolve it on every call",
        ),
        (
            "util/paths.rs",
            "try_install_dir",
            &["OnceLock", "LazyLock", "static ", "thread_local"],
            "resolve it on every call",
        ),
        (
            "core/counter.rs",
            "propagate",
            &["unwrap_or_default()"],
            "read the data-dir counter with `Counters::load_or_report`",
        ),
        (
            "core/counter.rs",
            "floor",
            &["unwrap_or_default()"],
            "read the data-dir counter with `Counters::load_or_report`",
        ),
    ];
    for (file, name, banned, fix) in checks {
        let text = if file.starts_with("util") {
            &paths
        } else {
            &counter
        };
        let found = functions_named(text, name);
        assert!(!found.is_empty(), "no `fn {name}` in src/{file}");
        for (_, body) in found {
            for line in body {
                let code = line.trim();
                if code.starts_with("//") {
                    continue;
                }
                if let Some(word) = banned.iter().find(|word| code.contains(**word)) {
                    panic!("`{name}` in src/{file} holds `{word}`: {code}\n{fix}");
                }
            }
        }
    }
}

/// **In a test build the data dir is the guarded thread's own.** A gate
/// that asks the environment whether a unit test is sandboxed lets every
/// thread in the binary through while any one test is: a log line from a
/// test beside it lands in that sandbox, even while it is being removed, and
/// makes it again in the builder's temporary folder. So `FASTF_INSTALL_DIR`
/// is read from the environment in two places only, the resolution in
/// `util::paths` and the gate in `util::test_env`; a child is still handed
/// it with `.env(`.
#[test]
fn a_test_build_asks_the_thread_for_its_data_dir() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let allowed = [
        src.join("util").join("paths.rs"),
        src.join("util").join("test_env.rs"),
    ];
    let mut offenders = Vec::new();
    for path in sources("") {
        if allowed.contains(&path) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            let code = line.trim();
            if code.starts_with("//") || !code.contains("\"FASTF_INSTALL_DIR\"") {
                continue;
            }
            if code.contains(".env(") {
                continue;
            }
            offenders.push(format!("{}:{}: {code}", path.display(), number + 1));
        }
    }
    assert!(
        offenders.is_empty(),
        "gate a test build with `#[cfg(test)] if !crate::util::test_env::owns_the_data_dir()`, \
         which asks whether this thread holds the sandbox, not whether some test does:\n  {}",
        offenders.join("\n  ")
    );
}

/// **`#[serde(flatten)]` is for the one type that is only ever written**
/// (`fastf show --json`'s, in `src/cli/json.rs`). A flattened field that is
/// read back turns every unknown key into data and loses the file's own
/// order, which is why `util::yaml` keeps unknown keys another way.
#[test]
fn only_a_type_that_is_never_read_is_flattened() {
    let mut offenders = Vec::new();
    for (path, text) in production_sources(&["cli", "core", "tui", "util"]) {
        let lines = production_lines(&text);
        for (at, (number, line)) in lines.iter().enumerate() {
            if !line.contains("serde(flatten)") {
                continue;
            }
            let derive = lines[..at]
                .iter()
                .rev()
                .map(|(_, line)| line.trim())
                .find(|line| line.starts_with("#[derive("))
                .unwrap_or_default();
            let json = path.ends_with(Path::new("cli").join("json.rs"));
            if !json || derive.contains("Deserialize") {
                offenders.push(format!("{}:{number}  {derive}", path.display()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "keep unknown keys through `util::yaml::to_string_preserving_unknown` instead of \
         `#[serde(flatten)]`; it is only for a type in src/cli/json.rs that derives no \
         `Deserialize`:\n  {}",
        offenders.join("\n  ")
    );
}

/// **A failpoint's answer is never dropped.** One that is armed and thrown
/// away is a test that injects a failure and then watches nothing happen.
#[test]
fn a_failpoint_is_never_asked_and_ignored() {
    let mut offenders = Vec::new();
    for (path, text) in production_sources(&["cli", "core", "tui", "util"]) {
        for (number, line) in production_lines(&text) {
            let code = line.trim();
            let asked = code.contains("faults::check") || code.contains("faults::is_armed");
            if (asked && code.contains(").ok()")) || (code.contains("let _ =") && asked) {
                offenders.push(format!("{}:{number}  {code}", path.display()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "return the failpoint's error with `?`, or act on its answer:\n  {}",
        offenders.join("\n  ")
    );
}

/// **A test starts the fastf it built through the harness**
/// (`common::fastf_command`, or a `Sandbox`), which drops what the builder's
/// own environment would hand it — the display first, or a run opens
/// windows on the screen of whoever builds.
#[test]
fn a_test_starts_fastf_only_through_the_harness() {
    // Split so the scan does not find its own needles.
    let needles = [
        concat!("CARGO_BIN_", "EXE_fastf"),
        concat!("Command::new(", "FASTF"),
        concat!("Command::new(", "common::FASTF"),
    ];
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut offenders = Vec::new();
    let mut stack = vec![tests.clone()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path != tests.join("common") {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            for (number, line) in text.lines().enumerate() {
                let code = line.trim();
                if !code.starts_with("//") && needles.iter().any(|n| code.contains(n)) {
                    offenders.push(format!("{}:{}  {code}", path.display(), number + 1));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "start fastf with `common::fastf_command()`, or a `Sandbox`'s `command`:\n  {}",
        offenders.join("\n  ")
    );
}

/// **Two places say an interactive surface ran**: `require_tty`'s success and
/// `tui::runtime`'s start. `main` reads it to decide whether a window fastf
/// opened for itself pauses before it closes, and a third caller would make
/// a window close on output nobody had time to read.
#[test]
fn an_interactive_surface_is_marked_in_two_places() {
    let mut calls = Vec::new();
    for (path, text) in production_sources(&["cli", "core", "tui", "util"]) {
        for (number, line) in production_lines(&text) {
            let code = line.trim();
            if code.contains("mark_interactive_surface()") && !code.contains("fn ") {
                calls.push(format!("{}:{number}", path.display()));
            }
        }
    }
    assert_eq!(
        calls.len(),
        2,
        "mark an interactive surface by succeeding in `util::tty::require_tty`, or by \
         starting `tui::runtime`, never by a third call:\n  {}",
        calls.join("\n  ")
    );
}

/// **The app's state machine stays a state machine.** Under `src/tui/`, the
/// focus moves only through `App::set_focus`, which stamps the moment the
/// eye is led from; only the command line's prompts print, besides the two
/// places that print while the app has given the screen back; and nothing
/// under `src/tui/app/` does I/O or reads a clock — `update` asks for those
/// with an `Effect`, and the clock is handed in.
#[test]
fn the_app_moves_focus_prints_and_reads_the_world_only_where_it_may() {
    const PRINTS: [&str; 4] = ["println!", "eprintln!", "print!(", "eprint!("];
    // Each file that may print, and why.
    const MAY_PRINT: [(&str, &str); 4] = [
        ("inline.rs", "the command line's prompts, rows in the shell"),
        ("prompt.rs", "the contract over them"),
        (
            "mod.rs",
            "`tui::run`'s goodbye, after the app gave the screen back",
        ),
        (
            "runtime",
            "what a program started from the app says, while the screen is given back",
        ),
    ];
    const WORLD: [&str; 9] = [
        "std::fs",
        "fs::",
        "process::Command",
        "Command::new(",
        "Config::load",
        "env::var",
        "::now()",
        "now_hms()",
        "now_iso8601()",
    ];
    let tui = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("tui");
    let mut offenders = Vec::new();
    let mut focus_moves = Vec::new();
    for (path, text) in production_sources(&["tui"]) {
        let below = path.strip_prefix(&tui).unwrap_or(&path).to_path_buf();
        let shown = path.display().to_string();
        let in_app = below.starts_with("app");
        let may_print = MAY_PRINT.iter().any(|(name, _)| {
            below == Path::new(name) || (*name == "runtime" && below.starts_with("runtime"))
        });
        for (number, line) in production_lines(&text) {
            let code = line.trim();
            if code.contains(".focus = ") {
                focus_moves.push(format!("{shown}:{number}  {code}"));
            }
            if !may_print && PRINTS.iter().any(|m| code.contains(m)) {
                offenders.push(format!(
                    "{shown}:{number}  {code}\n    show it in the app (a status, a dialog) \
                     or return it for the command line to print"
                ));
            }
            if in_app && let Some(word) = WORLD.iter().find(|w| code.contains(**w)) {
                offenders.push(format!(
                    "{shown}:{number}  {code}\n    `{word}` is the world: ask for it with \
                     an `Effect`, or take it as an argument"
                ));
            }
        }
    }
    let run = fs::read_to_string(tui.join("app").join("run.rs")).unwrap();
    let mover: Vec<String> = functions_named(&run, "set_focus")
        .into_iter()
        .flat_map(|(_, body)| body)
        .map(|line| line.trim().to_string())
        .collect();
    for found in &focus_moves {
        let in_mover = found.contains("run.rs") && mover.iter().any(|line| found.ends_with(line));
        if !in_mover {
            offenders.push(format!("{found}\n    move the focus with `App::set_focus`"));
        }
    }
    assert!(!focus_moves.is_empty(), "`App::set_focus` was not found");
    assert!(offenders.is_empty(), "{}", offenders.join("\n"));
}

/// **Every `render_widget(Clear, …)` is a dialog's `view::clear`**, which
/// lays the theme's surface under the box: a bare `Clear` leaves a hole in
/// Doom One's painted canvas the shape of the dialog. The one other is the
/// pane's note editor, which edits a row in place and keeps the pane's own
/// background. Clippy's `disallowed-types` sees a type, not a unit struct
/// used as a value, so this is read.
#[test]
fn a_dialog_blanks_its_box_through_view_clear() {
    // Each file that names `Clear`, how often, and why.
    const OWNERS: [(&str, usize, &str); 2] = [
        ("mod.rs", 1, "`view::clear` itself"),
        (
            "projects.rs",
            2,
            "the pane's note editor, in place on its row: not a dialog",
        ),
    ];
    let view = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("tui")
        .join("view");
    let mut offenders = Vec::new();
    for (path, text) in production_sources(&["tui"]) {
        let found: Vec<String> = production_lines(&text)
            .into_iter()
            .filter(|(_, line)| line.contains("widgets::Clear"))
            .map(|(number, line)| format!("{}:{number}  {}", path.display(), line.trim()))
            .collect();
        let owner = path.parent() == Some(view.as_path());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let allowed = OWNERS
            .iter()
            .find(|(file, ..)| owner && *file == name)
            .map_or(0, |(_, count, _)| *count);
        if found.len() != allowed {
            offenders.push(format!(
                "{name}: {} where {allowed} are accounted for\n    {}",
                found.len(),
                found.join("\n    ")
            ));
        }
    }
    assert!(
        offenders.is_empty(),
        "blank a dialog's box with `view::clear(frame, area, theme)`:\n  {}",
        offenders.join("\n  ")
    );
}
