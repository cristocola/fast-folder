//! The machine-readable shape of a project — what `--json` prints.
//!
//! Deliberately its own types rather than `Serialize` on `core`'s: the JSON is
//! a promise to whatever parses it, and the library's structs are free to move
//! without breaking that promise. Paths go through `util::paths::display_path`,
//! so what a script reads is what every other command prints.

use serde::Serialize;

use crate::core::library::{self, Project};

#[derive(Serialize)]
pub struct ProjectJson {
    pub id: String,
    pub number: Option<u64>,
    pub name: String,
    pub path: String,
    pub base: String,
    pub base_label: String,
    pub template: String,
    pub template_name: String,
    pub created: String,
    /// When the project was last written (`library::touched`): the newer of
    /// its file's and its folder's modification time, as `created` is
    /// written. `null` where neither could be read.
    pub touched: Option<String>,
    /// The one line that says what the project is; empty when none.
    pub description: String,
    pub tags: Vec<String>,
    /// Whether the folder is still there. A cached project whose folder went
    /// away is dropped before it reaches here, so this is normally `true`.
    pub exists: bool,
}

impl ProjectJson {
    pub fn of(project: &Project) -> Self {
        Self {
            id: project.id.clone(),
            number: project.number(),
            name: project.name.clone(),
            path: crate::util::paths::display_path(&project.path),
            base: crate::util::paths::display_path(&project.base),
            base_label: library::base_label(&project.base),
            template: project.template.clone(),
            template_name: project.template_name.clone(),
            created: project.created.clone(),
            touched: library::touched(project),
            description: crate::core::validated::Description::one_line(&project.description),
            tags: project.tags.clone(),
            exists: project.path.exists(),
        }
    }
}

/// One note: what `fastf show --json` lists under `notes` and `fastf notes
/// --json` prints, one shape for both.
#[derive(Serialize)]
pub struct NoteJson {
    pub timestamp: Option<String>,
    pub text: String,
}

impl NoteJson {
    pub fn of(note: &crate::core::body::Note) -> Self {
        NoteJson {
            timestamp: note.timestamp.clone(),
            text: note.text.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct TodoJson {
    /// The number `fastf todo` takes, counted from one: the todo's place in
    /// the file.
    pub number: usize,
    pub done: bool,
    pub text: String,
    pub phase: Option<String>,
    /// Who it is assigned to, without the `@`; `null` when nobody is.
    pub owner: Option<String>,
    /// When it was added, as its line says; `null` when the line does not.
    pub added: Option<String>,
    /// When it was ticked, the same way.
    pub done_at: Option<String>,
}

impl TodoJson {
    /// The todo at `ordinal` in its file, from zero.
    pub fn of(ordinal: usize, todo: &crate::core::body::Todo) -> Self {
        Self {
            number: ordinal + 1,
            done: todo.done,
            text: todo.text.clone(),
            phase: todo.phase.clone(),
            owner: todo.owner.clone(),
            added: todo.added.clone(),
            done_at: todo.done_at.clone(),
        }
    }
}

/// One entry of the journal across projects: what `fastf journal --json`
/// prints, newest first — a dated note, or with `--todos` a todo's event.
#[derive(Serialize)]
pub struct JournalEntryJson {
    pub id: String,
    pub name: String,
    pub path: String,
    pub timestamp: String,
    pub text: String,
    /// `note`, `done` or `added`: what the entry is. A row an older fastf
    /// printed was always a note.
    pub kind: &'static str,
}

/// One project, whole: what `fastf show --json` prints.
#[derive(Serialize)]
pub struct ProjectDetailJson {
    #[serde(flatten)]
    pub project: ProjectJson,
    /// The timestamp of the newest dated note, or `null` with none: when
    /// somebody last *said* something happened here, as distinct from
    /// `touched`, which is when anything wrote the file.
    pub last_note: Option<String>,
    pub variables: std::collections::BTreeMap<String, String>,
    pub notes: Vec<NoteJson>,
    pub todos: Vec<TodoJson>,
}

/// Print `value` as pretty JSON on stdout. Pretty because a person reads it
/// too, and no parser minds the whitespace.
pub fn print<T: Serialize>(value: &T) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// The list shape: a bare array, so `fastf recent --json | jq '.[].id'` is the
/// obvious thing and stays the obvious thing.
pub fn print_projects(projects: &[&Project]) -> anyhow::Result<()> {
    let rows: Vec<ProjectJson> = projects.iter().map(|p| ProjectJson::of(p)).collect();
    print(&rows)
}
