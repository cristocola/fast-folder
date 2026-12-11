//! `fastf peek <query>`: the page to read first about one project, without
//! opening its folder.
//!
//! It prints the next open todo and its owner, the todo counts, which
//! programs are working in the folder right now, the newest file under it,
//! the repository's head when the folder is one, and how long the project has
//! been quiet; then what the journal holds that a newcomer needs first: the
//! undated note, the latest decisions, the latest lessons and the last three
//! notes, each block with the command that shows the rest. `fastf show`
//! prints everything fastf knows about the project.
//!
//! **The page is always short.** An agent tool that prints it when a session
//! starts passes on only so much (ten thousand characters, for one), so every
//! block is capped, every line is cut at [`LINE_COLUMNS`], and the page as a
//! whole stays under [`PAGE_CHARS`] characters and [`PAGE_LINES`] lines
//! whatever the project holds. [`page`] builds it as data, so that is tested
//! without a filesystem.

use std::time::Duration;

use anyhow::Result;
use colored::Colorize;

use crate::core::body::{Note, kind_of};
use crate::core::config::Config;
use crate::core::desk::{self, Card};
use crate::core::library;
use crate::core::project_info;

/// How many decisions, lessons and notes each block lists, newest first.
pub const BLOCK_NOTES: usize = 3;

/// How many lines of the undated note the page shows.
pub const UNDATED_LINES: usize = 3;

/// The widest a line of the page is, in display columns; a longer one is
/// cut and ends in `…`.
pub const LINE_COLUMNS: usize = 160;

/// The most characters the page may hold.
pub const PAGE_CHARS: usize = 6_000;

/// The most lines the page may hold.
pub const PAGE_LINES: usize = 40;

/// How long the walk under the folder may take. The newest file of a typical
/// project is found in about 10 ms and one of 85,000 files takes about a
/// second, and every agent session starts with this page.
pub const WALK_LIMIT: Duration = Duration::from_millis(500);

/// How a piece of a line is drawn in a terminal. Piped, every look is plain
/// text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Dim,
    Arrow,
    Id,
    Name,
}

/// One line of the page: pieces of text, each with its look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line(pub Vec<(Look, String)>);

impl Line {
    fn of(parts: &[(Look, &str)]) -> Self {
        Line(
            parts
                .iter()
                .map(|(look, text)| (*look, (*text).to_string()))
                .collect(),
        )
    }

    /// The line as text, with no colour.
    pub fn text(&self) -> String {
        self.0.iter().map(|(_, text)| text.as_str()).collect()
    }

    /// The line cut at `columns` display columns, the cut marked `…`. A
    /// character of no width (a combining mark) counts as one, so the cut
    /// also bounds how many characters a line holds; no cut splits a
    /// character. A control character becomes a space, so a folder name or
    /// a hand-edited file holding a line break or a carriage return cannot
    /// add a line to the page or draw over it.
    fn cut(self, columns: usize) -> Self {
        let parts = self
            .0
            .into_iter()
            .map(|(look, text)| {
                let text = crate::util::printable::printable(&text).into_owned();
                (look, text)
            })
            .collect();
        let line = Line(parts);
        let cost = |c: char| {
            unicode_width::UnicodeWidthChar::width(c)
                .unwrap_or(0)
                .max(1)
        };
        let total: usize = line.0.iter().flat_map(|(_, t)| t.chars()).map(cost).sum();
        if total <= columns {
            return line;
        }
        let mut room = columns.saturating_sub(1);
        let mut out = Vec::new();
        for (look, text) in line.0 {
            let mut kept = String::new();
            for c in text.chars() {
                if cost(c) > room {
                    room = 0;
                    break;
                }
                room -= cost(c);
                kept.push(c);
            }
            out.push((look, kept));
            if room == 0 {
                break;
            }
        }
        out.push((Look::Dim, "…".to_string()));
        Line(out)
    }

    fn print(&self) {
        let line: String = self
            .0
            .iter()
            .map(|(look, text)| match look {
                Look::Plain => text.normal().to_string(),
                Look::Dim => text.dimmed().to_string(),
                Look::Arrow => text.cyan().bold().to_string(),
                Look::Id => text.green().bold().to_string(),
                Look::Name => text.bold().to_string(),
            })
            .collect();
        println!("{line}");
    }
}

/// Everything the page is made of, already read.
pub struct Facts<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub path: &'a str,
    pub description: &'a str,
    /// The rows under the heading, in order: a label and its value.
    pub rows: Vec<(&'static str, Line)>,
    /// The project's notes, in file order.
    pub notes: &'a [Note],
}

/// The page, line by line, within its limits.
pub fn page(facts: &Facts) -> Vec<Line> {
    let mut head = vec![
        Line::of(&[
            (Look::Plain, "  "),
            (Look::Arrow, "→"),
            (Look::Plain, " "),
            (Look::Id, facts.id),
            (Look::Plain, " "),
            (Look::Name, facts.name),
        ]),
        Line::of(&[(Look::Plain, "    "), (Look::Dim, facts.path)]),
    ];
    if !facts.description.is_empty() {
        head.push(Line::of(&[
            (Look::Plain, "    "),
            (Look::Plain, facts.description),
        ]));
    }
    head.push(Line::default());
    for (label, value) in &facts.rows {
        head.push(row(label, value.clone()));
    }

    let mut blocks: Vec<Vec<Line>> = Vec::new();
    if let Some(undated) = facts.notes.iter().find(|note| note.timestamp.is_none()) {
        blocks.push(undated_block(&undated.text));
    }
    // Each block counts what the command in its heading lists, and lists
    // the newest it can without repeating the undated note above.
    for (label, kind) in [("decisions", "decision"), ("lessons", "lesson")] {
        let of_kind: Vec<&Note> = facts
            .notes
            .iter()
            .filter(|note| kind_of(&note.text).is_some_and(|k| k.eq_ignore_ascii_case(kind)))
            .collect();
        if !of_kind.is_empty() {
            let command = format!("fastf notes {} --kind {kind}", facts.id);
            blocks.push(notes_block(label, &of_kind, &command, ""));
        }
    }
    let all: Vec<&Note> = facts.notes.iter().collect();
    let mut notes: Vec<Line> = if all.iter().all(|note| note.timestamp.is_none()) {
        Vec::new()
    } else {
        let command = format!("fastf notes {}", facts.id);
        notes_block(
            "notes",
            &all,
            &command,
            "   (--grep WORD  --since DATE  --all)",
        )
        .into_iter()
        .map(|l| l.cut(LINE_COLUMNS))
        .collect()
    };

    let mut lines: Vec<Line> = head;
    let tail: Vec<Line> = blocks.into_iter().flatten().collect();
    if !tail.is_empty() || !notes.is_empty() {
        lines.push(Line::default());
    }
    lines.extend(tail);
    let mut lines: Vec<Line> = lines.into_iter().map(|l| l.cut(LINE_COLUMNS)).collect();
    // The notes block is the first to give way when a page would be over;
    // with the limits above it never is, and a test holds that.
    while !notes.is_empty() && !fits(&lines, &notes) {
        notes.pop();
    }
    lines.extend(notes);
    lines.truncate(PAGE_LINES);
    lines
}

/// Whether `lines` and `more` together keep within the page's limits.
fn fits(lines: &[Line], more: &[Line]) -> bool {
    let all = lines.iter().chain(more);
    let count = lines.len() + more.len();
    let chars: usize = all.map(|l| l.text().chars().count() + 1).sum();
    count <= PAGE_LINES && chars <= PAGE_CHARS
}

/// `  label       value`: a label column eleven wide, dimmed.
fn row(label: &str, value: Line) -> Line {
    let mut parts = vec![
        (Look::Plain, "  ".to_string()),
        (Look::Dim, format!("{label:<11}")),
        (Look::Plain, " ".to_string()),
    ];
    parts.extend(value.0);
    Line(parts)
}

/// The undated note above the first entry: its first lines under the label.
fn undated_block(text: &str) -> Vec<Line> {
    let all: Vec<&str> = text.lines().collect();
    let shown = &all[..all.len().min(UNDATED_LINES)];
    let mut out = Vec::new();
    for (i, line) in shown.iter().enumerate() {
        let more = i + 1 == shown.len() && all.len() > shown.len();
        let mut value = Line::of(&[(Look::Plain, line)]);
        if more {
            value.0.push((Look::Dim, " …".to_string()));
        }
        out.push(if i == 0 {
            row("undated", value)
        } else {
            row("", value)
        });
    }
    out
}

/// A block of notes: the label with `shown of total` and the command that
/// lists them all, then the newest few, newest first, each by its day and
/// first line.
fn notes_block(label: &str, notes: &[&Note], command: &str, hint: &str) -> Vec<Line> {
    let shown: Vec<&&Note> = notes
        .iter()
        .rev()
        .filter(|note| note.timestamp.is_some())
        .take(BLOCK_NOTES)
        .collect();
    let count = format!("{} of {}", shown.len(), notes.len());
    let mut out = vec![row(
        label,
        Line(vec![
            (Look::Dim, format!("{count:<9}")),
            (Look::Plain, " ".to_string()),
            (Look::Plain, command.to_string()),
            (Look::Dim, hint.to_string()),
        ]),
    )];
    for note in shown {
        out.push(Line(vec![
            (Look::Plain, "    ".to_string()),
            (Look::Dim, format!("{:<10}", note.day().unwrap_or(""))),
            (Look::Plain, "  ".to_string()),
            (
                Look::Plain,
                note.text.lines().next().unwrap_or("").to_string(),
            ),
        ]));
    }
    out
}

/// The "last moved" row: the newest file and when it was written. A walk the
/// time limit cut short says so, because a file it did not reach may be newer.
fn last_moved(walked: Option<&crate::util::tree_size::Walked>) -> Line {
    let cut_short = walked.is_some_and(|walked| walked.cut_short);
    let mut line = match walked.and_then(|walked| walked.facts.newest.as_ref()) {
        Some((at, path)) => Line(vec![
            (Look::Plain, crate::util::paths::display_path(path)),
            (Look::Plain, "  ".to_string()),
            (Look::Dim, crate::util::time::iso8601_of(*at)),
        ]),
        None => Line::of(&[(Look::Dim, "nothing read")]),
    };
    if cut_short {
        line.0.push((Look::Plain, "  ".to_string()));
        line.0.push((
            Look::Dim,
            format!(
                "partial: stopped after {} ms, a newer file may be unread",
                WALK_LIMIT.as_millis()
            ),
        ));
    }
    line
}

pub fn run(query: &str) -> Result<()> {
    let cfg = Config::load()?;
    let project = library::resolve(&cfg, query)?;
    if !project_info::pinfo_path(&project.path).exists() {
        anyhow::bail!(
            "{}",
            crate::cli::tag::no_metadata_message(&project.id, &project.path)
        );
    }
    let now = crate::util::time::now_iso8601();
    let todos = crate::core::body::read_todos(&project.path).unwrap_or_default();
    let notes = project_info::read_journal_entries(&project.path).unwrap_or_default();
    let description = project_info::read_metadata(&project.path)
        .ok()
        .flatten()
        .map(|meta| crate::core::validated::Description::one_line(&meta.description))
        .unwrap_or_else(|| project.description.clone());
    // Asked only where the platform can answer: elsewhere `nobody` would be
    // a guess, and the row is left out.
    let working: Option<Vec<String>> = crate::core::holders::WORKING_KNOWN
        .then(|| crate::core::holders::working_in(&project.path));
    let walked = crate::util::tree_size::directory_facts_within(&project.path, WALK_LIMIT);
    let facts = walked.as_ref().map(|walked| &walked.facts);
    let head = crate::core::glance::git_head(&project.path);
    let touched = library::touched(&project);
    // Quiet since the newest file under the folder when the walk found one
    // newer than the top level, since an edit deeper in the folder is work
    // too.
    let quiet_since = match (&touched, facts.and_then(|f| f.newest_stamp())) {
        (Some(a), Some(b)) => Some(a.clone().max(b)),
        (Some(a), None) => Some(a.clone()),
        (None, b) => b,
    };
    let card = Card::of(project.clone(), &todos, Vec::new(), quiet_since.clone());

    let mut rows: Vec<(&'static str, Line)> = Vec::new();
    let assignee = card.assignee();
    rows.push((
        "next todo",
        match &card.next_todo {
            Some(next) => {
                let mut line = Line(vec![
                    (Look::Plain, card.next_todo_line(" · ")),
                    (Look::Plain, "  ".to_string()),
                    (
                        Look::Dim,
                        format!("({})", assignee.label(cfg.resolve_hat().as_deref())),
                    ),
                ]);
                if let Some(day) = next.todo.added_day() {
                    line.0.push((Look::Plain, "  ".to_string()));
                    line.0.push((Look::Dim, format!("added {day}")));
                }
                line.0.push((Look::Plain, "  ".to_string()));
                line.0.push((Look::Dim, format!("todo {}", next.index + 1)));
                line
            }
            None => Line::of(&[(Look::Dim, "no open todos")]),
        },
    ));
    rows.push((
        "todos",
        Line(vec![(
            Look::Plain,
            format!(
                "{} open · {} done{}",
                card.open,
                card.done,
                owners_line(&todos)
            ),
        )]),
    ));
    if let Some(working) = &working {
        rows.push((
            "working",
            if working.is_empty() {
                Line::of(&[(Look::Dim, "nobody")])
            } else {
                Line(vec![(Look::Plain, working.join(", "))])
            },
        ));
    }
    rows.push(("last moved", last_moved(walked.as_ref())));
    if let Some(head) = head {
        rows.push((
            "head",
            match &head.when {
                Some(when) => Line(vec![
                    (Look::Plain, head.line()),
                    (Look::Plain, "  ".to_string()),
                    (Look::Dim, when.clone()),
                ]),
                None => Line(vec![(Look::Plain, head.line())]),
            },
        ));
    }
    rows.push((
        "quiet for",
        match &quiet_since {
            Some(since) => Line(vec![
                (Look::Plain, desk::age_label(since, &now)),
                (Look::Plain, "  ".to_string()),
                (Look::Dim, format!("since {since}")),
            ]),
            None => Line::of(&[(Look::Dim, "unknown")]),
        },
    ));

    let path = crate::util::paths::display_path(&project.path);
    for line in page(&Facts {
        id: &project.id,
        name: &project.name,
        path: &path,
        description: &description,
        rows,
        notes: &notes,
    }) {
        line.print();
    }
    Ok(())
}

/// ` · @claude 2 · no owner 1`: how many open todos each owner has, after
/// the counts.
fn owners_line(todos: &[crate::core::body::Todo]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for todo in todos.iter().filter(|t| !t.done) {
        let key = match &todo.owner {
            Some(owner) => format!("@{owner}"),
            None => "no owner".to_string(),
        };
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }
    counts
        .iter()
        .map(|(key, n)| format!(" · {key} {n}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(timestamp: Option<&str>, text: &str) -> Note {
        Note {
            timestamp: timestamp.map(str::to_string),
            text: text.to_string(),
        }
    }

    fn render(notes: &[Note]) -> Vec<String> {
        page(&Facts {
            id: "ID0047",
            name: "Lullaby",
            path: "/mnt/projects/Lullaby_ID0047",
            description: "",
            rows: vec![("next todo", Line::of(&[(Look::Plain, "cut v1")]))],
            notes,
        })
        .iter()
        .map(Line::text)
        .collect()
    }

    #[test]
    fn a_walk_cut_short_says_the_row_is_partial() {
        use crate::util::tree_size::{TreeFacts, Walked};
        let at = std::time::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let walked = |cut_short, newest| Walked {
            facts: TreeFacts { bytes: 0, newest },
            cut_short,
        };
        let newest = Some((at, std::path::PathBuf::from("src/main.rs")));

        let whole = last_moved(Some(&walked(false, newest.clone()))).text();
        assert!(whole.starts_with("src/main.rs  20") && !whole.contains("partial"));

        let cut = last_moved(Some(&walked(true, newest))).text();
        assert!(
            cut.starts_with("src/main.rs  20") && cut.contains("partial"),
            "{cut}"
        );

        assert_eq!(
            last_moved(Some(&walked(false, None))).text(),
            "nothing read"
        );
        assert!(
            last_moved(Some(&walked(true, None)))
                .text()
                .starts_with("nothing read  partial")
        );
        assert_eq!(last_moved(None).text(), "nothing read");
    }

    #[test]
    fn a_project_with_no_notes_prints_only_its_rows() {
        let lines = render(&[]);
        assert_eq!(
            lines,
            [
                "  → ID0047 Lullaby",
                "    /mnt/projects/Lullaby_ID0047",
                "",
                "  next todo   cut v1",
            ]
        );
    }

    #[test]
    fn the_blocks_list_the_newest_first_with_their_counts_and_commands() {
        let mut notes = vec![note(None, "the brief\nsecond line\nthird\nfourth")];
        for i in 1..=7 {
            notes.push(note(
                Some(&format!("2026-11-{i:02}T10:00:00Z")),
                &format!("decision: number {i}\nwhy it was"),
            ));
        }
        notes.push(note(
            Some("2026-11-20T10:00:00Z"),
            "lesson: ask for the stems",
        ));
        notes.push(note(Some("2026-11-21T10:00:00Z"), "plain note"));
        let page = render(&notes).join("\n");
        for want in [
            "  undated     the brief",
            "              second line",
            "              third …",
            "  decisions   3 of 7    fastf notes ID0047 --kind decision",
            "    2026-11-07  decision: number 7",
            "    2026-11-05  decision: number 5",
            "  lessons     1 of 1    fastf notes ID0047 --kind lesson",
            "  notes       3 of 10   fastf notes ID0047   (--grep WORD  --since DATE  --all)",
            "    2026-11-21  plain note",
        ] {
            assert!(page.contains(want), "missing {want:?} in:\n{page}");
        }
        assert!(!page.contains("number 4"), "{page}");
        assert!(!page.contains("why it was"), "first lines only:\n{page}");
        assert!(!page.contains("fourth"), "{page}");
        let decisions = page.find("decisions").unwrap();
        let lessons = page.find("lessons ").unwrap();
        let last = page.find("  notes ").unwrap();
        assert!(decisions < lessons && lessons < last, "{page}");
    }

    #[test]
    fn a_long_line_is_cut_at_its_columns_with_no_character_split() {
        let wide = "漢".repeat(200);
        let lines = render(&[note(Some("2026-11-01T10:00:00Z"), &wide)]);
        for line in &lines {
            let columns = unicode_width::UnicodeWidthStr::width(line.as_str());
            assert!(columns <= LINE_COLUMNS, "{columns}: {line}");
        }
        assert!(lines.iter().any(|l| l.ends_with('…')), "{lines:?}");
    }
}
