//! Fixtures for the app's tests: an `App` with a known library, and a way to
//! render it to text. Public because the integration suites under `tests/`
//! are separate crates.

use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::core::library::Project;
use crate::tui::app::App;
use crate::tui::app::data::{BaseInfo, Summary, TemplateCard};
use crate::tui::entry::Entry;
use crate::tui::theme::Theme;
use crate::util::paths::Probe;

/// A base path no real machine has, so a snapshot never names one.
pub const BASE: &str = "/mnt/projects";

/// `n` projects, newest first, with fixed dates and a mix of templates.
pub fn sample_projects(n: usize) -> Vec<Project> {
    let templates = [
        ("music-video", "Music video"),
        ("general", "General"),
        ("client-project", "Client project"),
    ];
    let names = [
        "Lullaby_Remix",
        "Client_Onboarding_Acme",
        "Old_Shoot",
        "Test_Run",
        "Spring_Campaign",
        "Live_Session",
    ];
    (0..n)
        .map(|i| {
            let (slug, name) = templates[i % templates.len()];
            let id = format!("ID{:04}", 248 - i);
            let day = 28 - (i % 27) as u32;
            let folder = format!("2026-08-{day:02}_{}_{id}", names[i % names.len()]);
            Project {
                id,
                id_number: Some(248 - i as u64),
                template: slug.to_string(),
                template_name: name.to_string(),
                path: PathBuf::from(BASE).join(&folder),
                name: folder,
                base: PathBuf::from(BASE),
                created: format!("2026-08-{day:02}T10:00:00Z"),
                description: match i % 4 {
                    0 => "A Fiverr music video: treatment approved, shoot booked".to_string(),
                    2 => {
                        "Lookbook for the spring line, delivery at the end of the month".to_string()
                    }
                    _ => String::new(),
                },
                tags: match i % 3 {
                    0 => vec!["draft".to_string()],
                    1 => vec!["client/Acme".to_string(), "draft".to_string()],
                    _ => Vec::new(),
                },
                exists: true,
            }
        })
        .collect()
}

pub fn sample_summary(projects: usize) -> Summary {
    Summary {
        bases: vec![
            BaseInfo {
                path: PathBuf::from(BASE),
                configured: PathBuf::from(BASE),
                label: "projects".to_string(),
                probe: Probe::Mounted,
                indexed: Some(projects),
                is_default: true,
            },
            BaseInfo {
                path: PathBuf::from("/media/usb/archive"),
                configured: PathBuf::from("/media/usb/archive"),
                label: "archive".to_string(),
                probe: Probe::Absent,
                indexed: None,
                is_default: false,
            },
        ],
        projects,
        max_id: Some("ID0248".to_string()),
        newest: Some((
            "ID0248".to_string(),
            "2026-08-28_Lullaby_Remix_ID0248".to_string(),
        )),
        templates: vec![
            TemplateCard {
                slug: "general".to_string(),
                name: "General".to_string(),
                description: "a dated, numbered folder with an inbox".to_string(),
                variables: 1,
                folders: 1,
                naming_pattern: "{date}_{name}_{id}".to_string(),
                on_disk: true,
            },
            TemplateCard {
                slug: "music-video".to_string(),
                name: "Music video".to_string(),
                description: "pre-production to delivery".to_string(),
                variables: 4,
                folders: 6,
                naming_pattern: "{date}_{artist}_{title}_{id}".to_string(),
                on_disk: true,
            },
            TemplateCard {
                slug: "client-project".to_string(),
                name: "Client project".to_string(),
                description: "working and delivery folders plus a brief".to_string(),
                variables: 2,
                folders: 3,
                naming_pattern: "{date}_{client}_{id}".to_string(),
                on_disk: true,
            },
        ],
        attention: crate::core::attention::Attention {
            items: vec![crate::core::attention::Item {
                state: crate::core::attention::State::NeedsYou,
                what: "an old copy".to_string(),
                path: std::path::PathBuf::from("/srv/projects/.fastf-moved-1-1-0"),
                project: None,
                reason: "an old copy with no record of its move, whose project fastf cannot \
                         find: it may be the only copy."
                    .to_string(),
                actions: vec![
                    crate::core::attention::Action::PutBack,
                    crate::core::attention::Action::Discard,
                ],
            }],
        },
        prefs: crate::tui::app::data::Prefs {
            default_template: String::new(),
            confirm_create: true,
            register_naming_pattern: "{date}_{name}_{id}".to_string(),
            register_name_date: Default::default(),
            hat: None,
            agent: None,
        },
        probing: false,
    }
}

/// An app at `width`×`height` with `n` projects installed and a summary
/// loaded, in the mono theme so a snapshot never depends on the environment.
pub fn fixture(n: usize, width: u16, height: u16) -> App {
    fixture_of(sample_projects(n), width, height)
}

/// [`fixture`] over the projects given, for a test about what a name or a
/// record is made of.
pub fn fixture_of(projects: Vec<Project>, width: u16, height: u16) -> App {
    let n = projects.len();
    let mut app = App::new(
        Entry::Recent {
            preset: Default::default(),
            initial: projects,
        },
        Theme::mono(),
        (width, height),
    );
    app.is_menu = true;
    app.clock = || "10:00:00".to_string();
    app.now = || "2026-01-20T10:00:00Z".to_string();
    // **Past the one-time guide.** It offers itself the first time templates
    // come up at all, so without this a fixture that opens the tab gets the
    // guide on top and every key after it turns a page instead of driving the
    // thing under test. `guide_fixture` is the one that meets the offer.
    app.guide_seen = true;
    let _ = app.start();

    let _ = crate::tui::app::update(
        &mut app,
        crate::tui::msg::Msg::Summary(Box::new(sample_summary(n))),
    );
    app
}

/// The records the desk's fixture hands every project but the last: a mix
/// of assignees, so every heading the desk can show is on it (an agent's todo
/// with a phase, a colleague's, one with no owner, no open todo), each with
/// a `touched` of its own, so the ages differ. The last project stays unread.
pub fn desk_records(projects: &[Project]) -> Vec<(PathBuf, crate::tui::app::data::ProjectDetail)> {
    use crate::core::body::{Note, Todo};
    let todo = |done: bool, text: &str, phase: Option<&str>, owner: Option<&str>| Todo {
        done,
        text: text.to_string(),
        phase: phase.map(str::to_string),
        owner: owner.map(str::to_string),
        added: Some("2026-01-02T09:00:00Z".to_string()),
        done_at: done.then(|| "2026-01-12T17:30:00Z".to_string()),
    };
    projects
        .iter()
        .enumerate()
        .take(projects.len().saturating_sub(1))
        .map(|(i, project)| {
            let todos = match i % 4 {
                0 => vec![
                    todo(true, "treatment", Some("Prep"), Some("sales")),
                    todo(
                        false,
                        "cut the first minute",
                        Some("Main Edit"),
                        Some("claude"),
                    ),
                    todo(false, "colour grade", Some("Main Edit"), None),
                ],
                1 => vec![todo(false, "send the invoice", None, Some("sales"))],
                2 => vec![todo(false, "gather the receipts", None, None)],
                _ => vec![todo(true, "everything", None, None)],
            };
            let detail = crate::tui::app::data::ProjectDetail {
                todos,
                notes: vec![Note {
                    timestamp: Some(format!("2026-01-{:02}T11:00:00Z", 3 + i % 9)),
                    text: "brief signed off".to_string(),
                }],
                touched: Some(format!("2026-01-{:02}T10:00:00Z", 1 + (i * 3) % 19)),
                ..Default::default()
            };
            (project.path.clone(), detail)
        })
        .collect()
}

/// `fixture`, with the desk's records delivered and the desk tab on screen:
/// every heading, one project still `reading`.
pub fn desk_fixture(n: usize, width: u16, height: u16) -> App {
    desk_fixture_of(sample_projects(n), width, height)
}

/// [`desk_fixture`] over the projects given.
pub fn desk_fixture_of(projects: Vec<Project>, width: u16, height: u16) -> App {
    let records = desk_records(&projects);
    let mut app = fixture_of(projects, width, height);
    let _ = crate::tui::app::update(&mut app, crate::tui::msg::Msg::Details(records));
    let _ = crate::tui::app::update(
        &mut app,
        crate::tui::msg::Msg::Key(crate::tui::command::Key::ch('w')),
    );
    app
}

/// An app whose discovery is still in flight.
pub fn empty_fixture(width: u16, height: u16) -> App {
    let mut app = App::new(Entry::Menu, Theme::mono(), (width, height));
    app.guide_seen = true;
    app
}

/// A fixture that has **not** read the template guide, for the one thing that
/// is about meeting it: the offer the first time templates come up.
pub fn guide_fixture(n: usize, width: u16, height: u16) -> App {
    let mut app = fixture(n, width, height);
    app.guide_seen = false;
    app
}

/// `sample_summary` with the second base mounted, so `Move` is available: the
/// `archive` base becomes a target the selected project can move into.
pub fn sample_summary_moveable(projects: usize) -> Summary {
    let mut summary = sample_summary(projects);
    summary.bases[1].probe = Probe::Mounted;
    summary.bases[1].indexed = Some(0);
    summary
}

/// The frame with its colours, for the one thing `render_to_string` cannot
/// show: motion is a style and the test backend records symbols. A snapshot
/// stays a snapshot of the layout; this is how a pulse is asserted.
pub fn render_to_buffer(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("a test terminal");
    terminal
        .draw(|frame| crate::tui::view::view(app, frame))
        .expect("a frame");
    terminal.backend().buffer().clone()
}

/// The frame with its colours, and where it left the terminal's cursor —
/// `None` when no field is being typed into. Where the caret is, is what says
/// which field the next key will land in.
#[allow(
    clippy::disallowed_methods,
    reason = "a test backend answers from memory; no terminal is asked"
)]
pub fn render_with_caret(
    app: &App,
    width: u16,
    height: u16,
) -> (ratatui::buffer::Buffer, Option<ratatui::layout::Position>) {
    use ratatui::backend::Backend;
    use ratatui::layout::Position;

    // The frame's own cursor is private to ratatui, so it is read back from
    // the backend: parked somewhere no frame can put it before the draw, a
    // frame that asks for no caret leaves it there.
    const PARKED: Position = Position::new(u16::MAX, u16::MAX);
    let mut backend = TestBackend::new(width, height);
    backend
        .set_cursor_position(PARKED)
        .expect("a test backend cannot fail");
    let mut terminal = Terminal::new(backend).expect("a test terminal");
    terminal
        .draw(|frame| crate::tui::view::view(app, frame))
        .expect("a frame");
    let at = terminal
        .backend_mut()
        .get_cursor_position()
        .expect("a test backend cannot fail");
    (
        terminal.backend().buffer().clone(),
        (at != PARKED).then_some(at),
    )
}

/// One frame, as the text a terminal would show.
pub fn render_to_string(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("a test terminal");
    terminal
        .draw(|frame| crate::tui::view::view(app, frame))
        .expect("a frame");
    format!("{}", terminal.backend())
}

/// A job as a read of `jobs/` would hand it: one of `kind` over `items` (id,
/// folder name), at `progress`, alive or not, in `status`.
pub fn job_view(
    id: &str,
    kind: crate::core::jobs::JobKind,
    items: &[(&str, &str)],
    progress: crate::core::assets::Progress,
    alive: bool,
    status: crate::core::assets::JobStatus,
) -> crate::core::jobs::JobView {
    use crate::core::jobs::{ItemReport, JobItem, JobRequest, JobState, JobView};
    JobView {
        id: id.to_string(),
        request: Some(JobRequest {
            version: 1,
            kind,
            items: items
                .iter()
                .map(|(id, name)| JobItem {
                    id: id.to_string(),
                    name: name.to_string(),
                    path: format!("/mnt/projects/{name}"),
                    base: "/mnt/projects".to_string(),
                    target: "/media/usb/archive".to_string(),
                })
                .collect(),
            auto: false,
            force: false,
            asking: Vec::new(),
        }),
        state: Some(JobState {
            version: 1,
            id: id.to_string(),
            kind: Some(kind),
            pid: 4242,
            started: "2026-09-25 16:03".to_string(),
            updated: "2026-09-25 16:03".to_string(),
            status,
            progress,
            items: vec![ItemReport::default(); items.len()],
            ..JobState::default()
        }),
        alive,
        young: false,
        seen: false,
        cancel_asked: false,
    }
}

/// Make the app follow a running move of the fixture's newest project, at
/// `progress` — what it looks like the moment the dialog is up.
pub fn follow_job(
    app: &mut App,
    kind: crate::core::jobs::JobKind,
    progress: crate::core::assets::Progress,
) -> String {
    let id = "18d8983cdf094ce9-1092-0".to_string();
    let items: &[(&str, &str)] = if kind == crate::core::jobs::JobKind::Reconcile {
        &[]
    } else {
        &[("ID0248", "2026-08-28_Lullaby_Remix_ID0248")]
    };
    let job = job_view(
        &id,
        kind,
        items,
        progress,
        true,
        crate::core::assets::JobStatus::Running,
    );
    app.background.jobs = vec![job];
    app.background.following = Some(id.clone());
    app.background.started_here.insert(id.clone());
    app.background.looked = true;
    app.background.hidden = false;
    id
}
