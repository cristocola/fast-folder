//! `fastf note add` and `fastf notes` — a project's dated notes.
//!
//! A note is a dated entry in the `## Notes` section of `PROJECT_INFO.md`
//! (the `## Journal` section of a project written before v3.6.0), one
//! `- <timestamp> — <text>` line and as many indented lines under it as the
//! note has. The command line appends and lists; the app's detail pane is
//! where a note is edited.
//!
//! # Adding a note
//! ```bash
//! fastf note add ID0047 "finished final mix"    # inline message
//! fastf note add ID0047 -                        # read from stdin
//! fastf note add ID0047                          # open $EDITOR
//! ```
//!
//! # Listing the notes
//! ```bash
//! fastf notes ID0047                             # the newest 30
//! fastf notes ID0047 --all                       # every note
//! fastf notes ID0047 --since 2026-04-01          # notes on/after a date
//! fastf notes ID0047 --kind decision             # what was decided
//! fastf notes . --grep codec                     # the project this folder is in
//! ```

use anyhow::{Context, Result, bail};
use colored::Colorize;
use std::io::{self, Read};
use std::path::Path;

use crate::cli::json::NoteJson;
use crate::core::body::{Note, NoteFilter};
use crate::core::library;
use crate::core::{config::Config, project_info};
use crate::util::printable::printable;

// ---------------------------------------------------------------------------
// Add a note
// ---------------------------------------------------------------------------

pub struct NoteAddArgs {
    /// Project ID, prefix, or name substring.
    pub query: String,
    /// Inline message text, `-` to read from stdin, or `None` to open $EDITOR.
    pub message: Option<String>,
}

pub fn add(args: NoteAddArgs) -> Result<()> {
    let cfg = Config::load()?;
    let candidate = library::resolve(&cfg, &args.query)?;
    let pinfo = project_info::pinfo_path(&candidate.path);

    if !pinfo.exists() {
        // The same sentence `fastf tag` says about the same condition.
        bail!(
            "{}",
            crate::cli::tag::no_metadata_message(&candidate.id, &candidate.path)
        );
    }

    // `resolve_editor()`, not the raw field: an unset `editor` (the default)
    // must fall back to $EDITOR, exactly as post-create does, or the documented
    // "omit the message to open your editor" mode fails with `launching editor
    // ''` on every default install.
    let message = resolve_message(
        args.message.as_deref(),
        &cfg.resolve_editor(),
        Some(&candidate.path),
    )?;
    let message = message.trim().to_string();

    if message.is_empty() {
        bail!("the note is empty — nothing written");
    }

    crate::core::operations::append_note(&candidate, &message).with_context(|| {
        format!(
            "appending a note to {}",
            crate::util::paths::display_path(&pinfo)
        )
    })?;

    println!(
        "{}  Note added to {}",
        "✓".green().bold(),
        candidate.id.green().bold()
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// List the notes
// ---------------------------------------------------------------------------

pub struct NotesArgs {
    /// Project ID, prefix, name substring, or a path inside the project.
    pub query: String,
    /// Which notes: the dates, a word in them, their kind.
    pub filter: NoteFilter,
    /// How many of the newest notes that match. `None` is
    /// [`DEFAULT_LIMIT`]; `--all` is `Some(usize::MAX)`.
    pub limit: Option<usize>,
    pub json: bool,
}

/// The newest notes `fastf notes` shows when not told how many: the same
/// thirty `fastf journal` shows, since a project's whole journal can run to
/// hundreds of notes and a reader wants the end of it.
pub use crate::cli::journal::DEFAULT_LIMIT;

pub fn notes(args: NotesArgs) -> Result<()> {
    // The same refusal `recent --since` gives, for the same reason: the
    // comparison is on the text, so a date fastf never wrote hides a year.
    if let Some(since) = &args.filter.since {
        crate::cli::recent::check_date("--since", since)?;
    }
    if let Some(until) = &args.filter.until {
        crate::cli::recent::check_date("--until", until)?;
    }
    if args.limit == Some(0) {
        bail!("--limit must be at least 1");
    }
    let limit = args.limit.unwrap_or(DEFAULT_LIMIT);
    let cfg = Config::load()?;
    let project = library::resolve(&cfg, &args.query)?;

    let notes = project_info::read_journal_entries(&project.path)?;
    let matching: Vec<&Note> = notes
        .iter()
        .filter(|note| args.filter.keeps(note))
        .collect();
    let total = matching.len();
    // The newest, in file order: the last `limit` of them, oldest first, as
    // `tail` shows the end of a file.
    let shown = &matching[total.saturating_sub(limit)..];

    if args.json {
        let rows: Vec<NoteJson> = shown.iter().map(|note| NoteJson::of(note)).collect();
        return crate::cli::json::print(&rows);
    }

    println!(
        "  {} {} {}",
        "→".cyan().bold(),
        project.id.green().bold(),
        project.name.bold()
    );

    if shown.is_empty() {
        let line = if args.filter.is_narrowing() {
            "(no notes match those filters)"
        } else {
            "(no notes yet — use `fastf note add` to add one)"
        };
        println!("    {}", line.dimmed());
        return Ok(());
    }

    println!();
    for note in shown {
        print_note(note);
    }
    println!();
    let footer = if shown.len() < total {
        format!("{} of {total} notes — --all for every one", shown.len())
    } else {
        format!("{total} note{}", crate::util::plural::s(total))
    };
    println!("  {}", footer.dimmed());
    Ok(())
}

/// One note as `fastf notes` prints it: a bullet, the day, the first line,
/// and the rest of the note under its text.
fn print_note(note: &Note) {
    let mut lines = note.text.lines();
    println!(
        "  {} {:<10}  {}",
        "•".dimmed(),
        note.day().unwrap_or("").dimmed(),
        printable(lines.next().unwrap_or(""))
    );
    for line in lines {
        println!("  {:<12}  {}", "", printable(line));
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Resolve the message text from the three input modes. `cwd` is the project's
/// folder, where the editor is started.
fn resolve_message(raw: Option<&str>, editor: &str, cwd: Option<&Path>) -> Result<String> {
    match raw {
        // stdin sentinel
        Some("-") => {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .context("reading from stdin")?;
            Ok(buf)
        }
        // inline text
        Some(text) => Ok(text.to_string()),
        // open editor
        None => open_in_editor(editor, cwd),
    }
}

/// A scratch file that removes itself however the function exits, an editor
/// that exits non-zero included.
struct ScratchFile(std::path::PathBuf);

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Create a scratch file that did not exist a moment ago, seed it with the
/// prompt comment, and **close it** before it is handed to an editor.
///
/// `create_new` is the load-bearing part: it opens with `O_CREAT | O_EXCL`,
/// which refuses an existing path and does **not** follow a symlink — so a
/// pre-planted link cannot redirect the write. The name only has to be unlikely
/// enough to avoid honest collisions; the exclusivity is what provides safety,
/// and a collision just means trying again.
///
/// The handle is dropped here rather than returned. Exclusivity is decided at
/// the moment of creation, and on Windows a handle open for writing forbids any
/// later open that does not grant `FILE_SHARE_WRITE`: Notepad, like most Win32
/// editors, saves by reopening the file for writing with `FILE_SHARE_READ`
/// alone, so every save would fail and the note never reach the journal.
fn create_scratch_file() -> Result<ScratchFile> {
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    let dir = std::env::temp_dir();
    for attempt in 0..8u32 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(attempt);
        let path = dir.join(format!(
            "fastf-note-{}-{}-{}.txt",
            std::process::id(),
            nanos,
            attempt
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                // The guard first, so a failed seed write still removes the
                // file it created.
                let scratch = ScratchFile(path);
                // A prompt comment so the editor opens with some context.
                file.write_all(b"# Enter your note. Lines starting with # are ignored.\n")
                    .context("writing editor temp file")?;
                file.flush().context("writing editor temp file")?;
                drop(file);
                return Ok(scratch);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("creating {}", crate::util::paths::display_path(&path))
                });
            }
        }
    }
    bail!(
        "could not create a scratch file in {}",
        crate::util::paths::display_path(&dir)
    )
}

/// Open the configured editor and return what the user wrote.
///
/// The TUI's "New note" action reaches the same scratch-file + editor flow
/// through `note_from_editor` while suspended on the main screen. `cwd` is
/// the project's folder — see `open_in_editor`.
pub(crate) fn note_from_editor(editor: &str, cwd: Option<&Path>) -> Result<String> {
    open_in_editor(editor, cwd)
}

/// Open the configured editor on a scratch file and return what the user
/// wrote.
///
/// The editor is started in `cwd`, the project's folder, so whatever it does
/// relative to its working directory — a Save As dialog, a plugin looking for
/// a workspace — begins in the project rather than wherever fastf happened to
/// be started, which from a desktop shortcut is the install folder. The same
/// rule post-create's editor and commands follow.
fn open_in_editor(editor: &str, cwd: Option<&Path>) -> Result<String> {
    let scratch = create_scratch_file()?;

    // `code --wait` is one editor: the program and its arguments, read as
    // post-create's editor is (`config::editor_words`).
    let words = crate::core::config::editor_words(editor);
    let (program, args) = words
        .split_first()
        .map_or((editor, &[][..]), |(program, args)| {
            (program.as_str(), args)
        });
    let mut command = std::process::Command::new(program);
    command.args(args).arg(&scratch.0);
    if let Some(path) = crate::util::login_path::path_for_program(program) {
        command.env("PATH", path);
    }
    // Only a folder that is there: a project that vanished between the
    // listing and the keypress should fail on the journal write, in its own
    // words, not on an editor that could not start.
    if let Some(dir) = cwd.filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    let status = command.status().with_context(|| {
        format!(
            "launching editor '{editor}'. Set one with `fastf config set editor <cmd>` \
             or $EDITOR, or pass the message inline: fastf note add <id> \"...\""
        )
    })?;

    if !status.success() {
        bail!("editor exited with non-zero status — nothing written");
    }

    let raw = match std::fs::read_to_string(&scratch.0) {
        Ok(raw) => raw,
        // An editor that saves by writing a new file and renaming it over the
        // old one leaves a file at the path; one that deleted it wrote nothing
        // anybody can read.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => bail!(
            "the editor left no file at {} — nothing written",
            crate::util::paths::display_path(&scratch.0)
        ),
        Err(err) => return Err(err).context("reading editor temp file"),
    };

    // Strip comment lines
    Ok(raw
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n"))
}
