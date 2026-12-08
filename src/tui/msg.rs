//! Everything that can happen to the app: a key, a worker's answer, a tick.
//!
//! `update` is a function of the app and one of these, and nothing else. That
//! is what makes the state machine testable without a terminal — a test builds
//! an `App`, feeds it messages, and asserts on the effects that come back.

use std::path::PathBuf;

use crate::core::library::Project;
use crate::core::project_info::Metadata;
use crate::tui::app::data::{ProjectDetail, Summary, SummaryPart, TemplateInfo};
use crate::tui::app::wizard::Preview;
use crate::tui::command::Key;
use crate::tui::effect::{ActionId, ActionOutcome, SpawnKind};
use crate::util::diag::Level;

#[derive(Debug)]
pub enum Msg {
    /// A key press (or repeat — never a release).
    Key(Key),
    /// Bracketed paste, straight into whichever text field has the caret.
    Paste(String),
    Resize(u16, u16),
    /// A wake with nothing to say, sent only while `App::tick_interval` says
    /// something on screen is moving.
    ///
    /// It carries no clock: `App.elapsed_ms` is stamped by the runtime before
    /// **every** message, not only this one (`Runtime::dispatch` says why).
    Tick,
    /// Folder sizes that landed since the last tick.
    Sizes(Vec<(PathBuf, Option<crate::util::tree_size::TreeFacts>)>),
    /// The whole summary at once — a fixture's, or a test's.
    Summary(Box<Summary>),
    /// One part of the summary, as soon as it is read (`SummaryPart`).
    SummaryPart {
        generation: u64,
        part: Box<SummaryPart>,
    },
    SummaryFailed(String),
    /// The whole library at once — a fixture's, or a test's; the runtime
    /// answers a discovery base by base.
    Discovered {
        generation: u64,
        projects: Vec<Project>,
    },
    /// The bases a discovery asks, as configured, each on a worker of its own.
    DiscoveryPlanned {
        generation: u64,
        bases: Vec<PathBuf>,
    },
    /// One base's rows: what its index holds, then what the base holds.
    DiscoveredBase {
        generation: u64,
        base: PathBuf,
        projects: Vec<Project>,
    },
    /// Every base has answered, or the deadline passed: `silent` had not.
    DiscoverySettled {
        generation: u64,
        silent: Vec<PathBuf>,
    },
    DiscoverFailed {
        generation: u64,
        error: String,
    },
    Detail {
        path: PathBuf,
        detail: Box<ProjectDetail>,
    },
    /// Metadata read on demand, for a query that needs template variables.
    MetaLoaded(Vec<(PathBuf, Option<Metadata>)>),
    /// Records read for the desk and the journal page, a chunk at a time.
    Details(Vec<(PathBuf, ProjectDetail)>),
    /// Who is working in the projects `asked` about, by name.
    Working {
        asked: Vec<PathBuf>,
        active: std::collections::HashMap<PathBuf, Vec<String>>,
    },
    /// What uses each folder `Effect::CheckInUse` numbered `request` asked
    /// about, by path.
    InUse {
        request: u64,
        found: Vec<(PathBuf, crate::core::holders::Holders)>,
    },
    /// A read of `jobs/`: every job, newest first.
    Jobs(Vec<crate::core::jobs::JobView>),
    /// A job's worker answered that it runs — or why it could not start.
    JobStarted(Result<String, String>),
    /// The app's own reconcile started (`Effect::StartAutoReconcile`), or not.
    AutoReconcileStarted(Result<String, String>),
    /// One template was read in full for the open flow.
    TemplateLoaded {
        slug: String,
        result: Result<Box<TemplateInfo>, String>,
    },
    /// One template's whole document, for the builder to edit.
    TemplateSourceLoaded {
        slug: String,
        result: Result<Box<crate::core::template::Template>, String>,
    },
    /// One template's details, for the studio to show.
    TemplateViewLoaded {
        slug: String,
        lines: Vec<String>,
    },
    /// The settings, read back.
    SettingsLoaded(Box<crate::tui::app::data::Settings>),
    /// The palette and the motion chosen for the settings just read back.
    /// They travel together because they are resolved together — both are a
    /// pure function of the environment and one config key, and both must
    /// take effect on the frame that shows they were written.
    Themed {
        theme: Box<crate::tui::theme::Theme>,
        motion: crate::tui::motion::Motion,
    },
    SettingsFailed(String),
    /// A flow's preview is ready.
    Previewed(Box<Preview>),
    /// A flow's preview could not be built. `field` names the answer that was
    /// wrong, so the refusal lands on the line that caused it and the rest of
    /// the form stays exactly as it was typed.
    PreviewFailed {
        field: Option<String>,
        error: String,
    },
    /// The activity screen's files were read: every message kept, and the
    /// log's last events, both oldest first.
    ActivityLoaded {
        messages: Vec<crate::util::messages::Message>,
        log: Vec<String>,
    },
    /// A project's notes were read for the notes view, the read `request`
    /// numbers; the error as a sentence if they could not be.
    NotesLoaded {
        request: u64,
        notes: Result<Vec<crate::core::body::Note>, String>,
    },
    /// A read-only view's content landed, for the read `request` numbers.
    ViewLoaded {
        request: u64,
        title: String,
        lines: Vec<String>,
    },
    ActionDone {
        id: ActionId,
        outcome: Result<Box<ActionOutcome>, String>,
    },
    /// A program was started on the user's behalf (or could not be).
    Spawned {
        what: SpawnKind,
        outcome: Result<String, String>,
    },
    /// The terminal is ours again after a suspended flow.
    Resumed(Resumed),
    /// A warning from `core`/`util` that would otherwise have hit stderr.
    Diag(Level, String),
    /// An external SIGINT/SIGTERM was observed.
    Interrupted,
}

/// What a suspended flow left behind.
#[derive(Debug)]
pub enum Resumed {
    /// The editor closed. `text` is `None` when nothing worth appending was
    /// written (the editor was cancelled, or left the scratch empty).
    Note {
        project: Box<Project>,
        text: Option<String>,
    },
    /// A new project's post-create actions ran on the main screen.
    PostCreate,
    /// The agent started on the main screen exited; `ok` says whether it
    /// exited cleanly, for the status line.
    Agent { project: Box<Project>, ok: bool },
    /// `fg` after Ctrl-Z: the screen is retaken, at whatever size it has now.
    Shell,
    /// The shell `$` opened in the project's folder exited.
    ProjectShell { project: Box<Project> },
}
