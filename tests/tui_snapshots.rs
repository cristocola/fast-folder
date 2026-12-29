//! The guided app's frames, rendered through ratatui's test backend and
//! compared against the snapshots under `tests/snapshots/`.
//!
//! Every frame is drawn in the mono theme at a fixed size from a fixture with
//! fixed dates and placeholder paths, so a snapshot depends on the code and
//! nothing else. Colour is not part of a snapshot — the test backend records
//! symbols — which is why the layout is what these guard: what is on screen,
//! where, at 80×24 and at 120×40.
//!
//! When a frame changes on purpose, review the new snapshot with
//! `INSTA_UPDATE=always cargo test --test tui_snapshots` (or `cargo insta
//! review`) and commit it.

use fastf::tui::app::{App, update};
use fastf::tui::command::Key;
use fastf::tui::entry::Entry;
use fastf::tui::msg::Msg;
use fastf::tui::testing::{
    desk_fixture, desk_fixture_of, desk_records, empty_fixture, fixture, render_to_string,
    sample_projects, sample_summary,
};
use fastf::tui::theme::Theme;
use ratatui::crossterm::event::KeyCode;

fn snap(name: &str, frame: String) {
    insta::assert_snapshot!(name, frame);
}

#[test]
fn dashboard_80x24() {
    let app = fixture(12, 80, 24);
    snap("dashboard_80x24", render_to_string(&app, 80, 24));
}

#[test]
fn dashboard_120x40() {
    let mut app = fixture(12, 120, 40);
    let _ = update(
        &mut app,
        Msg::Sizes(vec![(
            sample_projects(1)[0].path.clone(),
            Some(fastf::util::tree_size::TreeFacts {
                bytes: 3_355_443,
                newest: None,
            }),
        )]),
    );
    snap("dashboard_120x40", render_to_string(&app, 120, 40));
}

/// The ASCII alphabet, which is what the legacy Windows console gets (and
/// anyone who sets `FASTF_ASCII=1`). Every glyph has a plain-text stand-in, so
/// a frame there is the same frame with different characters — not a frame with
/// holes in it.
///
/// The **box-drawing borders stay**: they are ratatui's, not ours, and they are
/// the one non-ASCII set the legacy console has always had (they are in its own
/// code page). What has to go is the decorative alphabet — the cursor, the
/// mark, the tag dot, the search glyph, the warning, the ellipsis.
#[test]
fn dashboard_ascii_80x24() {
    use fastf::tui::theme::{Glyphs, Theme};
    let mut app = fixture(12, 80, 24);
    app.theme = Theme::mono().with_glyphs(Glyphs::ascii());
    let frame = render_to_string(&app, 80, 24);
    let unicode = Glyphs::unicode();
    for glyph in [
        unicode.cursor,
        unicode.mark,
        unicode.dot,
        unicode.search,
        unicode.warn,
        unicode.ellipsis,
        unicode.sep,
        unicode.arrow,
        unicode.check,
        unicode.cross,
    ]
    .into_iter()
    // The activity indicator's frames are part of the alphabet too: a glyph
    // kept as a constant in a view module has no ASCII spelling.
    .chain(unicode.spinner.iter().copied())
    {
        assert!(
            !frame.contains(glyph),
            "the ASCII theme still drew {glyph:?}:\n{frame}"
        );
    }
    snap("dashboard_ascii_80x24", frame);
}

#[test]
fn too_small_40x10() {
    let app = fixture(3, 40, 10);
    snap("too_small_40x10", render_to_string(&app, 40, 10));
}

#[test]
fn loading_before_discovery_answers() {
    let app = empty_fixture(80, 24);
    snap("loading_80x24", render_to_string(&app, 80, 24));
}

#[test]
fn palette_open() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('c')));
    for c in "open".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    snap("palette_open", render_to_string(&app, 100, 30));
}

// Recorded where help lists `Ctrl-z Suspend`; Windows has no job control and
// leaves that row out (`tui_commands::help_lists_suspend_only_where_there_is_job_control`),
// and is otherwise the same frame.
#[cfg(unix)]
#[test]
fn help_open() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('?')));
    snap("help_open", render_to_string(&app, 100, 30));
}

#[test]
fn search_with_a_fuzzy_term_and_a_tag() {
    let mut app = fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('/')));
    for c in "tag:draft lulla".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    snap("search_fuzzy_80x24", render_to_string(&app, 80, 24));
}

#[test]
fn sort_picker_open() {
    let mut app = fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('S')));
    snap("sort_picker_80x24", render_to_string(&app, 80, 24));
}

/// What the column order exists for: at 80 columns the folder name is still
/// there in full, whatever else had to go.
#[test]
fn narrow_keeps_the_folder_name() {
    let app = fixture(6, 80, 24);
    let frame = render_to_string(&app, 80, 24);
    for project in sample_projects(6) {
        assert!(
            frame.contains(&project.name),
            "the folder name must survive an 80-column window:\n{frame}"
        );
    }
    assert!(!frame.contains("TAGS"), "tags are the first column to go");
}

// --- the bases panel -------------------------------------------------------

/// The fixture's library over both of its bases — every fourth project in
/// the archive, which is mounted here.
fn two_bases(width: u16, height: u16) -> App {
    use fastf::util::paths::Probe;
    let archive = std::path::PathBuf::from("/media/usb/archive");
    let mut projects = sample_projects(12);
    for project in projects.iter_mut().skip(1).step_by(4) {
        project.base = archive.clone();
        project.path = archive.join(&project.name);
    }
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
    app.guide_seen = true;
    let _ = app.start();
    let mut summary = sample_summary(12);
    summary.bases[0].indexed = Some(9);
    summary.bases[1].probe = Probe::Mounted;
    summary.bases[1].indexed = Some(3);
    let _ = update(&mut app, Msg::Summary(Box::new(summary)));
    app
}

#[test]
fn bases_panel_open() {
    let mut app = two_bases(100, 30);
    press_key(&mut app, Key::ch('b'));
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("showing every base"), "{frame}");
    snap("bases_panel", frame);
}

/// The archive unticked: the panel says what is left out, and the list behind
/// it has already lost the archive's rows.
#[test]
fn bases_panel_with_a_base_unticked() {
    let mut app = two_bases(100, 30);
    press_key(&mut app, Key::ch('b'));
    press_key(&mut app, Key::plain(KeyCode::Down));
    press_key(&mut app, Key::ch(' '));
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("1 inactive left out"), "{frame}");
    snap("bases_panel_unticked", frame);
}

#[test]
fn base_menu_open() {
    let mut app = two_bases(100, 30);
    press_key(&mut app, Key::ch('b'));
    press_key(&mut app, Key::plain(KeyCode::Down));
    press_key(&mut app, Key::plain(KeyCode::Enter));
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("archive · actions"), "{frame}");
    snap("base_menu", frame);
}

/// The list showing the active bases: the header names them and counts the
/// rest, and the search bar says which view it is counting.
#[test]
fn the_active_bases_80x24() {
    let mut app = two_bases(80, 24);
    press_key(&mut app, Key::ch('b'));
    press_key(&mut app, Key::plain(KeyCode::Down));
    press_key(&mut app, Key::ch(' '));
    press_key(&mut app, Key::plain(KeyCode::Esc));
    app.status = Default::default();
    let frame = render_to_string(&app, 80, 24);
    assert!(frame.contains("1 inactive"), "{frame}");
    snap("active_bases_80x24", frame);
}

// --- single-project actions ----------------------------------------------

#[test]
fn action_menu_open() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('a')));
    snap("action_menu", render_to_string(&app, 100, 30));
}

#[test]
fn delete_typed_confirm() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('D')));
    for c in "delet".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    snap("delete_typed_confirm", render_to_string(&app, 100, 30));
}

#[test]
fn metadata_view_open() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('M')));
    let lines = vec![
        "id               ID0248".to_string(),
        "template         music-video".to_string(),
        "template_name    Music video".to_string(),
        "created          2026-08-28T10:00:00Z".to_string(),
        "folder           2026-08-28_Lullaby_Remix_ID0248".to_string(),
        "base             /mnt/projects".to_string(),
        "path             2026-08-28_Lullaby_Remix_ID0248".to_string(),
        String::new(),
        "tags:".to_string(),
        "  • draft".to_string(),
    ];
    let request = app.view_request;
    let _ = update(
        &mut app,
        Msg::ViewLoaded {
            request,
            title: "ID0248 · metadata".to_string(),
            lines,
        },
    );
    snap("metadata_view", render_to_string(&app, 100, 30));
}

/// Notes for the notes view: three dated, then a run that is long enough to
/// scroll, a lesson among them.
fn snapshot_notes(count: usize) -> Vec<fastf::core::body::Note> {
    let said = [
        "first cut sent to the label",
        "revision two uploaded",
        "lesson: a label wants the stems before the master",
        "final mix approved",
        "decision: the edit stays at 3:40\nthe label asked for the radio cut later",
    ];
    (0..count)
        .map(|i| fastf::core::body::Note {
            timestamp: Some(format!(
                "2026-{:02}-{:02}T10:00:00Z",
                8 + i / 28,
                1 + i % 28
            )),
            text: said[i % said.len()].to_string(),
        })
        .collect()
}

fn notes_view(count: usize, width: u16, height: u16) -> App {
    let mut app = fixture(12, width, height);
    let _ = update(&mut app, Msg::Key(Key::ch('J')));
    let request = app.view_request;
    let _ = update(
        &mut app,
        Msg::NotesLoaded {
            request,
            notes: Ok(snapshot_notes(count)),
        },
    );
    app
}

#[test]
fn journal_view_open() {
    let app = notes_view(3, 100, 30);
    snap("journal_view", render_to_string(&app, 100, 30));
}

#[test]
fn notes_view_filtered_80x24() {
    let mut app = notes_view(40, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('/')));
    for c in "lesson".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    snap("notes_view_filtering_80x24", render_to_string(&app, 80, 24));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    snap("notes_view_filtered_80x24", render_to_string(&app, 80, 24));
}

#[test]
fn notes_view_filtered_40x12() {
    let mut app = notes_view(40, 40, 12);
    let _ = update(&mut app, Msg::Key(Key::ch('/')));
    for c in "2026-09".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    snap("notes_view_filtering_40x12", render_to_string(&app, 40, 12));
}

/// A staged move part of the way through its copy: the steps before it
/// ticked with their counts, the copy with its bar and file, the rest dim.
fn copying_move() -> fastf::core::assets::Progress {
    use fastf::core::assets::{FinishedStep, JobPhase, Progress};
    use fastf::core::move_engine::MOVE_STEPS;

    let mut progress = Progress::new(&[]);
    progress.steps = MOVE_STEPS.to_vec();
    progress.finished = vec![
        FinishedStep {
            phase: JobPhase::Scanning,
            count: 41,
        },
        FinishedStep {
            phase: JobPhase::Probing,
            count: 0,
        },
    ];
    progress.phase = JobPhase::Copying;
    progress.total_bytes = 3_500_000;
    progress.copied_bytes = 1_200_000;
    progress.total_files = 34;
    progress.done_files = 12;
    progress.step_done = 12;
    progress.step_total = 34;
    progress.current_file = "03_Assets/raw/footage_A001.mov".to_string();
    progress
}

/// The same move removing its old copy, counted entry by entry: on a cloud
/// mount this step can take ten minutes.
fn removing_move() -> fastf::core::assets::Progress {
    use fastf::core::assets::{FinishedStep, JobPhase};

    let mut progress = copying_move();
    progress.finished = [
        (JobPhase::Scanning, 41),
        (JobPhase::Probing, 0),
        (JobPhase::Copying, 34),
        (JobPhase::Verifying, 81),
        (JobPhase::Publishing, 1),
        (JobPhase::SettingAside, 82),
        (JobPhase::Checking, 82),
    ]
    .into_iter()
    .map(|(phase, count)| FinishedStep { phase, count })
    .collect();
    progress.phase = JobPhase::Removing;
    progress.committed = true;
    progress.step_done = 17;
    progress.step_total = 41;
    progress.current_file = "03_Assets/raw".to_string();
    progress
}

#[test]
fn move_progress_modal() {
    let mut app = fixture(12, 100, 30);
    fastf::tui::testing::follow_job(&mut app, fastf::core::jobs::JobKind::Move, copying_move());
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("scanned"), "{frame}");
    snap("move_progress", frame);
}

/// Past the publish: every step so far ticked, the removal counted, and the
/// last line says a cancel is too late rather than offering one.
#[test]
fn move_progress_removing_the_old_copy() {
    let mut app = fixture(12, 100, 30);
    fastf::tui::testing::follow_job(&mut app, fastf::core::jobs::JobKind::Move, removing_move());
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("17 of 41 entries"), "{frame}");
    assert!(frame.contains("finishes by itself"), "{frame}");
    snap("move_progress_removing", frame);
}

/// A window too short for every step shows the current one, and the way out.
#[test]
fn move_progress_in_a_short_window() {
    let mut app = fixture(12, 60, 12);
    fastf::tui::testing::follow_job(&mut app, fastf::core::jobs::JobKind::Move, removing_move());
    let frame = render_to_string(&app, 60, 12);
    assert!(frame.contains("removing the old copy"), "{frame}");
    assert!(frame.contains("finishes by itself"), "{frame}");
    snap("move_progress_short", frame);
}

/// A reconcile has no plan of steps — each record needs what it needs — so
/// it shows which item it is on and that item's current step.
#[test]
fn reconcile_progress_modal() {
    use fastf::core::assets::{JobPhase, Progress};

    let mut app = fixture(12, 100, 30);
    let mut progress = Progress::new(&[]);
    progress.item = 1;
    progress.items = 2;
    progress.item_label = "ID0012_Lullaby".to_string();
    progress.phase = JobPhase::Removing;
    progress.step_done = 312;
    progress.step_total = 1473;
    progress.current_file = "node_modules/vite/dist".to_string();
    fastf::tui::testing::follow_job(&mut app, fastf::core::jobs::JobKind::Reconcile, progress);
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("1 of 2"), "{frame}");
    snap("reconcile_progress", frame);
}

// --- marks and batch jobs ------------------------------------------------

use fastf::tui::effect::{ActionOutcome, ListChange};

#[test]
fn batch_delete_confirm() {
    let mut app = fixture(12, 100, 30);
    for _ in 0..3 {
        let _ = update(&mut app, Msg::Key(Key::ch(' ')));
    }
    let _ = update(&mut app, Msg::Key(Key::ch('D')));
    snap("batch_delete_confirm", render_to_string(&app, 100, 30));
}

/// The same confirmation on a narrow window still names every folder.
///
/// Its text is measured at the width the box is drawn at, after
/// `centered_fixed` clamps it to the screen, and its height follows the names
/// rather than a fixed ceiling: six long folder names need more than eight
/// rows on any width. A destructive confirmation that hides part of what it is
/// about is the one that must not.
#[test]
fn batch_delete_confirm_on_a_narrow_window_still_names_them_all() {
    let mut app = fixture(12, 60, 20);
    let mut marked = Vec::new();
    for _ in 0..6 {
        if let Some(project) = app.library.selected() {
            marked.push(project.name.clone());
        }
        let _ = update(&mut app, Msg::Key(Key::ch(' ')));
    }
    let _ = update(&mut app, Msg::Key(Key::ch('D')));
    let frame = render_to_string(&app, 60, 20);
    for name in &marked {
        assert!(
            frame.contains(name.as_str()),
            "the confirmation must name {name}, and it drew:\n{frame}"
        );
    }
    snap("batch_delete_confirm_narrow", frame);
}

/// The message log: every status line this session set, newest first.
#[test]
fn messages_open() {
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('s')));
    let _ = update(
        &mut app,
        Msg::Diag(
            fastf::util::diag::Level::Warn,
            "the archive base is not mounted".to_string(),
        ),
    );
    let _ = update(&mut app, Msg::Key(Key::ch('L')));
    snap("messages_open", render_to_string(&app, 100, 30));
}

/// `L` once the files are read, turned to the log page: every event, newest
/// first, each with its time, level, job and process — what the messages page
/// summarises.
#[test]
fn activity_log_page() {
    use fastf::util::messages::{Level, Message};
    let mut app = fixture(12, 100, 30);
    let _ = update(&mut app, Msg::Key(Key::ch('L')));
    let message = |level, text: &str| Message {
        // Not a stamp `local_readable` can turn: a snapshot may not depend on
        // the machine's time zone.
        at: "2026-09-25 16:03".to_string(),
        level,
        source: "cli".to_string(),
        text: text.to_string(),
    };
    let _ = update(
        &mut app,
        Msg::ActivityLoaded {
            messages: vec![
                message(Level::Good, "moved ID0248 Lullaby to /mnt/projects/b"),
                message(Level::Warn, "the original is still there, whole"),
            ],
            log: vec![
                "2026-09-25T14:03:11.123Z INFO  - 4242 move ID0248 Lullaby to /mnt/projects/b: started".to_string(),
                "2026-09-25T14:03:11.200Z INFO  - 4242 move ID0248 Lullaby to /mnt/projects/b: scanned 41 entries".to_string(),
                "2026-09-25T14:03:19.004Z WARN  - 4242 the moved copy could not be re-read\n    second line of it".to_string(),
            ],
        },
    );
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("moved ID0248"), "{frame}");
    // messages, journal, jobs, log.
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("scanned 41 entries"), "{frame}");
    snap("activity_log_page", frame);
}

/// `L`, turned to the jobs page: one row a job, newest first, the cursor on
/// the one Enter opens the log of.
#[test]
fn activity_jobs_page() {
    use fastf::core::assets::{JobStatus, Progress};
    use fastf::core::jobs::JobKind;
    use fastf::tui::testing::job_view;

    let mut app = fixture(12, 100, 30);
    fastf::tui::testing::follow_job(&mut app, JobKind::Move, copying_move());
    let mut done = job_view(
        "18d8-0-0",
        JobKind::Reconcile,
        &[],
        Progress::new(&[]),
        false,
        JobStatus::Done,
    );
    done.seen = true;
    done.state.as_mut().unwrap().summary =
        "Reconciled: 0 resumed, 1 finished, 0 rolled back, 0 restored, 0 cleared".to_string();
    app.background.jobs.push(done);
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Esc)));
    let _ = update(&mut app, Msg::Key(Key::ch('L')));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let frame = render_to_string(&app, 100, 30);
    assert!(
        frame.contains("running") && frame.contains("done"),
        "{frame}"
    );
    snap("activity_jobs_page", frame);
}

/// `L`, turned to the journal page: every dated note and todo event across
/// the projects, newest first, the rule where the desk was last open.
#[test]
fn activity_journal_page() {
    let mut app = fixture(6, 100, 30);
    app.desk_seen_at = Some("2026-01-10T00:00:00Z".to_string());
    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    let _ = update(&mut app, Msg::Key(Key::ch('L')));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let frame = render_to_string(&app, 100, 30);
    assert!(
        frame.contains("journal") && frame.contains("the desk was last open"),
        "{frame}"
    );
    snap("activity_journal_page", frame);
}

/// The journal page at +14:00: the times are the offset's, a todo ticked
/// at 17:30 UTC on the 12th reads 07:30 on the 13th.
#[test]
fn activity_journal_page_east() {
    let mut app = fixture(6, 100, 30);
    app.utc_offset = 14 * 3600;
    app.desk_seen_at = Some("2026-01-10T00:00:00Z".to_string());
    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    let _ = update(&mut app, Msg::Key(Key::ch('L')));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Tab)));
    let frame = render_to_string(&app, 100, 30);
    assert!(
        frame.contains("journal") && frame.contains("2026-01-13 07:30"),
        "{frame}"
    );
    snap("activity_journal_page_east", frame);
}

/// The pane's glance: what last moved under the folder, the repository's
/// head and who is working in it, each a row once it is known, in the
/// reference section ahead of the variables.
#[test]
fn detail_pane_glance_120x40() {
    use std::time::{Duration, UNIX_EPOCH};
    let mut app = fixture(12, 120, 40);
    let project = app.library.selected().unwrap().clone();
    let mut record = a_record();
    record.head = Some(fastf::core::glance::GitHead {
        branch: Some("main".to_string()),
        sha: Some("a1b2c3d".to_string()),
        when: Some("2026-01-09T09:40:12Z".to_string()),
        subject: Some("Rough cut of the first minute".to_string()),
    });
    let _ = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(record),
        },
    );
    let _ = update(
        &mut app,
        Msg::Sizes(vec![(
            project.path.clone(),
            Some(fastf::util::tree_size::TreeFacts {
                bytes: 3_355_443,
                newest: Some((
                    UNIX_EPOCH + Duration::from_secs(1_767_951_665),
                    std::path::PathBuf::from("02_Edit/cut_v03.prproj"),
                )),
            }),
        )]),
    );
    let _ = update(
        &mut app,
        Msg::Working {
            asked: vec![project.path.clone()],
            active: [(
                project.path.clone(),
                vec!["claude".to_string(), "bash".to_string()],
            )]
            .into_iter()
            .collect(),
        },
    );
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.contains("cut_v03.prproj") && frame.contains("main @ a1b2c3d"),
        "{frame}"
    );
    // The picture is of a platform that can say who is working in a folder.
    // Where none can, the row is absent and the frame is a row shorter.
    if fastf::core::holders::WORKING_KNOWN {
        assert!(frame.contains("claude, bash"), "{frame}");
        snap("detail_pane_glance_120x40", frame);
    } else {
        assert!(!frame.contains("working"), "{frame}");
    }
}

/// The desk at the standard size: every group heading with its count, one
/// line per project (the next todo, how long since it was written in,
/// `active` or the warning), the unread project under `reading`, the pane
/// in the list's place.
#[test]
fn desk_80x24() {
    let mut app = desk_fixture(12, 80, 24);
    let path = app.desk.rows[2].path().unwrap().to_path_buf();
    app.working.insert(path, vec!["claude".to_string()]);
    let _ = update(&mut app, Msg::Tick);
    let frame = render_to_string(&app, 80, 24);
    assert!(
        frame.contains("no owner") && frame.contains("@claude ·"),
        "{frame}"
    );
    snap("desk_80x24", frame);
}

/// The desk with room for the pane beside it.
#[test]
fn desk_120x40() {
    let app = desk_fixture(12, 120, 40);
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.contains("no open todos") && frame.contains("reading"),
        "{frame}"
    );
    snap("desk_120x40", frame);
}

/// A window narrower than the folder names: the name gives way, cut with
/// the ellipsis, and every row still says what is next, how long it has
/// waited and whether it is stuck, with nothing cut by the border.
#[test]
fn a_desk_narrower_than_its_names_keeps_the_next_todo_and_the_age() {
    let app = desk_fixture(12, 60, 24);
    let frame = render_to_string(&app, 60, 24);
    let row = frame
        .lines()
        .find(|line| line.contains("ID0247"))
        .unwrap_or_else(|| panic!("{frame}"));
    assert!(row.contains("2026-08-27_Clie…"), "{frame}");
    assert!(row.contains("send the invoice"), "{frame}");
    assert!(row.contains("16 d ⚠"), "{frame}");
    assert!(!row.contains("ID0247 2026-08-27_Client"), "{frame}");
}

/// The sample projects with `names` for the first of them, each folder name
/// as the path's own.
fn named(names: &[&str]) -> Vec<fastf::core::library::Project> {
    let mut projects = sample_projects(names.len() + 1);
    for (project, name) in projects.iter_mut().zip(names) {
        project.name = (*name).to_string();
        project.path = project.base.join(name);
    }
    projects
}

/// The display column where `needle` starts in `line`.
fn column_of(line: &str, needle: &str) -> usize {
    use unicode_width::UnicodeWidthStr;
    line.find(needle)
        .map(|at| line[..at].width())
        .unwrap_or_else(|| panic!("{needle:?} in {line:?}"))
}

/// **The desk pads by display width.** A name with wide characters (CJK,
/// accents, an emoji) takes the same columns as any other, so the next todo
/// starts in one column on every row, as the library table's size column and
/// `fastf desk --plain` do.
#[test]
fn desk_rows_line_up_whatever_the_names_are_made_of() {
    let app = desk_fixture_of(
        named(&[
            "2026-12-11_Plain_Name_ID0248",
            "2026-12-11_Café_Señor_日本語_ID0247",
            "2026-12-11_Party_🎉_ID0246",
            "2026-12-11_Other_Name_ID0245",
        ]),
        120,
        40,
    );
    let frame = render_to_string(&app, 120, 40);
    let columns: Vec<usize> = [
        ("ID0248", "Main Edit"),
        ("ID0247", "send the"),
        ("ID0246", "gather"),
    ]
    .iter()
    .map(|(id, todo)| {
        let row = frame
            .lines()
            .find(|line| line.contains(&format!("{id} 2026")))
            .unwrap_or_else(|| panic!("{id} in\n{frame}"));
        column_of(row, todo)
    })
    .collect();
    assert!(
        columns.iter().all(|column| *column == columns[0]),
        "the next todo starts in one column: {columns:?}\n{frame}"
    );
}

/// **One very long name does not set the name column for every row.** The
/// column stops at its cap, so the next todo starts beside the names instead
/// of after a run of blank columns, and the list asks no more of the window
/// than it would for ordinary names: the pane still sits beside it.
#[test]
fn one_long_name_does_not_widen_every_row() {
    let long = format!("2026-12-11_{}_ID0247", "Very_Long_Name_".repeat(9));
    assert!(long.len() > 130);
    let app = desk_fixture_of(
        named(&[
            "2026-12-11_Plain_Name_ID0248",
            &long,
            "2026-12-11_Other_ID0246",
        ]),
        120,
        40,
    );
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.lines().any(|line| line.contains("┐┌ ID")),
        "the pane is beside the list:\n{frame}"
    );
    let row = frame
        .lines()
        .find(|line| line.contains("ID0248 2026"))
        .unwrap_or_else(|| panic!("{frame}"));
    assert!(
        column_of(row, "Main Edit") < 60,
        "the todo starts near the names, not after a blank run: {row:?}"
    );
    let long_row = frame
        .lines()
        .find(|line| line.contains("ID0247 2026"))
        .unwrap_or_else(|| panic!("{frame}"));
    assert!(long_row.contains("send the invoice"), "{frame}");
    assert!(long_row.contains("Very_Long_Name_"), "{frame}");
}

/// One group shown alone: the heading, its cards, the bar naming the filter.
#[test]
fn desk_group_alone_80x24() {
    let mut app = desk_fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('j')));
    let _ = update(&mut app, Msg::Key(Key::ch('j')));
    let _ = update(&mut app, Msg::Key(Key::ch('j')));
    let _ = update(&mut app, Msg::Key(Key::ch('f')));
    let frame = render_to_string(&app, 80, 24);
    assert!(
        frame.contains("@claude ·") && !frame.contains("no owner"),
        "{frame}"
    );
    snap("desk_group_alone_80x24", frame);
}

/// The desk's pane is the library's: `→` goes into it in the list's place.
#[test]
fn desk_pane_focused_80x24() {
    let mut app = desk_fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Right)));
    let frame = render_to_string(&app, 80, 24);
    assert!(frame.contains("gather the receipts"), "{frame}");
    snap("desk_pane_focused_80x24", frame);
}

/// A small window: two header lines, the pane in the list's place.
#[test]
fn dashboard_60x16() {
    let app = fixture(12, 60, 16);
    snap("dashboard_60x16", render_to_string(&app, 60, 16));
}

/// The help at 80 columns: the columns are measured from the commands, and a
/// description that does not fit continues under itself.
// Recorded where help lists `Ctrl-z Suspend`; Windows has no job control and
// leaves that row out (`tui_commands::help_lists_suspend_only_where_there_is_job_control`),
// and is otherwise the same frame.
#[cfg(unix)]
#[test]
fn help_80x24() {
    let mut app = fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('?')));
    snap("help_80x24", render_to_string(&app, 80, 24));
}

/// The settings on a 24-row terminal: the list scrolls to keep the cursor,
/// which End takes to the last row.
#[test]
fn settings_24_rows() {
    let mut app = fixture(12, 100, 24);
    let _ = update(&mut app, Msg::Key(Key::ch(',')));
    let _ = update(
        &mut app,
        Msg::SettingsLoaded(Box::new(fastf::tui::app::data::Settings {
            base_dir: "/mnt/projects".to_string(),
            date_format: "%Y-%m-%d".to_string(),
            date_preview: "2026-09-03".to_string(),
            preview_lines: 8,
            confirm_create: true,
            recent_default_limit: 20,
            register_naming_pattern: "{date}_{name}_{id}".to_string(),
            register_name_date: Default::default(),
            on_name_collision: "suffix".to_string(),
            counter_floor: 248,
            next_id: "ID0249".to_string(),
            data_dir: "/home/user/.config/fastf".to_string(),
            ..Default::default()
        })),
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::End)));
    snap("settings_24_rows", render_to_string(&app, 100, 24));
}

/// Slugs no template on disk answers to — `(registered)`, a template since
/// deleted — sit after the real ones on the templates tab, dimmed, and are
/// never the row the tab opens on.
#[test]
fn templates_tab_with_orphans() {
    let mut projects = sample_projects(12);
    for project in projects.iter_mut().take(5) {
        project.template = "(registered)".to_string();
        project.template_name = "(registered)".to_string();
    }
    for project in projects.iter_mut().skip(5).take(2) {
        project.template = "old-template".to_string();
        project.template_name = "Old template".to_string();
    }
    let mut app = App::new(
        Entry::Recent {
            preset: Default::default(),
            initial: projects,
        },
        Theme::mono(),
        (120, 40),
    );
    app.is_menu = true;
    app.clock = || "10:00:00".to_string();
    // Past the one-time guide, which otherwise takes the tab's first keys.
    app.guide_seen = true;
    let _ = app.start();
    let _ = update(&mut app, Msg::Summary(Box::new(sample_summary(12))));
    // To the templates tab, then down past the real templates to an orphan.
    let _ = update(&mut app, Msg::Key(Key::ch('T')));
    for _ in 0..3 {
        let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    }
    assert_eq!(
        app.studio.selected_slug().as_deref(),
        Some("old-template"),
        "the tab opens on a real template, and three rows down is an orphan"
    );
    snap(
        "templates_tab_with_orphans",
        render_to_string(&app, 120, 40),
    );
}

/// Folder names too long for the 60 % split: the table takes what the names
/// need, the size column stays, and the pane takes the rest.
#[test]
fn wide_names_120x40() {
    let mut projects = sample_projects(6);
    for (i, project) in projects.iter_mut().enumerate() {
        project.name = format!(
            "2026-08-2{i}_A_Very_Long_Client_Name_And_A_Longer_Project_Title_{}",
            project.id
        );
        project.path = std::path::PathBuf::from(fastf::tui::testing::BASE).join(&project.name);
    }
    let mut app = App::new(
        Entry::Recent {
            preset: Default::default(),
            initial: projects,
        },
        Theme::mono(),
        (120, 40),
    );
    app.is_menu = true;
    app.clock = || "10:00:00".to_string();
    let _ = app.start();
    let _ = update(&mut app, Msg::Summary(Box::new(sample_summary(6))));
    snap("wide_names_120x40", render_to_string(&app, 120, 40));
}

/// A running unregister batch over three marks, one item in flight.
#[test]
fn job_progress_modal() {
    let mut app = fixture(12, 100, 30);
    for _ in 0..3 {
        let _ = update(&mut app, Msg::Key(Key::ch(' ')));
    }
    let _ = update(&mut app, Msg::Key(Key::ch('u')));
    let _ = update(&mut app, Msg::Key(Key::ch('y')));
    let job = app.job.as_ref().expect("the job is running");
    assert_eq!(job.pending.len(), 2);
    assert!(job.inflight.is_some());
    snap("job_progress", render_to_string(&app, 100, 30));
}

/// A move over two marked projects is one job: the dialog names the item it
/// is on, of how many, above that item's steps.
#[test]
fn job_progress_with_bytes_modal() {
    let mut app = fixture(12, 100, 30);
    let mut progress = copying_move();
    progress.item = 1;
    progress.items = 2;
    progress.item_label = "2026-08-28_Lullaby_Remix_ID0248".to_string();
    fastf::tui::testing::follow_job(&mut app, fastf::core::jobs::JobKind::Move, progress);
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("1 of 2"), "{frame}");
    snap("job_progress_move", frame);
}

/// What a console with no `…`, `·` or `→` is shown, on the screens that
/// spelled them out: a batch's dialog with a failure counted, the status line
/// saying what the running action is doing, and the tag picker's row for a
/// new tag. Nothing the ASCII alphabet replaces is drawn.
fn assert_ascii_only(frame: &str) {
    let unicode = fastf::tui::theme::Glyphs::unicode();
    for glyph in [unicode.ellipsis, unicode.sep, unicode.arrow, unicode.cursor] {
        assert!(
            !frame.contains(glyph),
            "the ASCII theme still drew {glyph:?}:\n{frame}"
        );
    }
}

#[test]
fn job_progress_with_a_failure_ascii() {
    use fastf::tui::theme::{Glyphs, Theme};
    let mut app = fixture(12, 100, 30);
    app.theme = Theme::mono().with_glyphs(Glyphs::ascii());
    for _ in 0..3 {
        let _ = update(&mut app, Msg::Key(Key::ch(' ')));
    }
    let _ = update(&mut app, Msg::Key(Key::ch('u')));
    let effects = update(&mut app, Msg::Key(Key::ch('y')));
    let id = match effects.as_slice() {
        [fastf::tui::effect::Effect::Run(id, _)] => *id,
        other => panic!("expected one run, got {other:?}"),
    };
    let _ = update(
        &mut app,
        Msg::ActionDone {
            id,
            outcome: Err("injected fault at 'unregister:mid-copy'".to_string()),
        },
    );
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("2 of 3  -  1 failed"), "{frame}");
    assert!(frame.contains("unregistering..."), "{frame}");
    assert_ascii_only(&frame);
    snap("job_progress_with_a_failure_ascii", frame);
}

#[test]
fn tag_picker_ascii() {
    use fastf::tui::theme::{Glyphs, Theme};
    let mut app = fixture(12, 100, 30);
    app.theme = Theme::mono().with_glyphs(Glyphs::ascii());
    let _ = update(&mut app, Msg::Key(Key::ch('A')));
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("New tag..."), "{frame}");
    assert_ascii_only(&frame);
    snap("tag_picker_ascii", frame);
}

/// The report after a two-item unregister batch where one item failed: the
/// failed row is named, the clean one is not the story.
#[test]
fn job_report_with_failures() {
    let mut app = fixture(12, 100, 30);
    for _ in 0..2 {
        let _ = update(&mut app, Msg::Key(Key::ch(' ')));
    }
    let _ = update(&mut app, Msg::Key(Key::ch('u')));
    let effects = update(&mut app, Msg::Key(Key::ch('y')));
    let id1 = match effects.as_slice() {
        [fastf::tui::effect::Effect::Run(id, _)] => *id,
        other => panic!("expected one run, got {other:?}"),
    };
    // Item 1 fails; the job moves on to item 2.
    let effects = update(
        &mut app,
        Msg::ActionDone {
            id: id1,
            outcome: Err("injected fault at 'unregister:mid-copy'".to_string()),
        },
    );
    let id2 = match effects.as_slice() {
        [fastf::tui::effect::Effect::Run(id, _)] => *id,
        other => panic!("expected one run, got {other:?}"),
    };
    // Item 2 succeeds; the job finishes with a failure report.
    let second_path = app.library.row(1).unwrap().path.clone();
    let _ = update(
        &mut app,
        Msg::ActionDone {
            id: id2,
            outcome: Ok(Box::new(ActionOutcome::new(
                ListChange::Removed {
                    path: second_path.clone(),
                },
                "done",
            ))),
        },
    );
    assert!(app.job.is_none());
    snap("job_report_with_failures", render_to_string(&app, 100, 30));
    // The failed row keeps its mark for a retry.
    let failed_path = app.library.row(0).unwrap().path.clone();
    assert!(app.library.marks.contains(&failed_path));
}

// ---------------------------------------------------------------------------
// The flows: create, apply, register
// ---------------------------------------------------------------------------

mod flows {
    use super::*;
    use fastf::core::project::{DryRunReport, ResolvedValue};
    use fastf::core::template::FolderNode;
    use fastf::tui::app::data::{TemplateInfo, VarInfo};
    use fastf::tui::app::wizard::{ApplyPreview, Preview, RecursivePreview};
    use std::path::PathBuf;

    fn press(app: &mut fastf::tui::app::App, key: Key) {
        let _ = update(app, Msg::Key(key));
    }

    fn typed(app: &mut fastf::tui::app::App, text: &str) {
        for c in text.chars() {
            press(app, Key::ch(c));
        }
    }

    fn land_template(app: &mut fastf::tui::app::App, slug: &str, vars: &[(&str, &str, bool)]) {
        let _ = update(
            app,
            Msg::TemplateLoaded {
                slug: slug.to_string(),
                result: Ok(Box::new(TemplateInfo {
                    slug: slug.to_string(),
                    name: slug.to_string(),
                    naming_pattern: "{date}_{artist}_{title}_{id}".to_string(),
                    variables: vars
                        .iter()
                        .map(|(slug, label, required)| VarInfo {
                            slug: (*slug).to_string(),
                            label: (*label).to_string(),
                            required: *required,
                            options: Vec::new(),
                            default: String::new(),
                        })
                        .collect(),
                    interpolates_anything: true,
                })),
            },
        );
    }

    #[test]
    fn wizard_variables() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('n'));
        land_template(
            &mut app,
            "general",
            &[("artist", "Artist", true), ("title", "Title", true)],
        );
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "Aria");
        snap("wizard_variables", render_to_string(&app, 100, 30));
    }

    #[test]
    fn wizard_preview() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('n'));
        land_template(&mut app, "general", &[("artist", "Artist", true)]);
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "Aria");
        press(&mut app, Key::plain(KeyCode::Enter));
        let _ = update(
            &mut app,
            Msg::Previewed(Box::new(Preview::Create(Box::new(DryRunReport {
                folder_name: "2026-09-03_Aria_ID0249".to_string(),
                root_path: PathBuf::from("/mnt/projects/2026-09-03_Aria_ID0249"),
                structure: vec![
                    FolderNode {
                        name: "00_Inbox".to_string(),
                        children: vec![FolderNode {
                            name: "raw".to_string(),
                            children: Vec::new(),
                        }],
                    },
                    FolderNode {
                        name: "01_Working".to_string(),
                        children: Vec::new(),
                    },
                ],
                files: vec!["BRIEF.md".to_string()],
                values: vec![ResolvedValue {
                    slug: "artist".to_string(),
                    value: "Aria".to_string(),
                    transform: None,
                }],
                id: "ID0249".to_string(),
                counter: (248, 249),
                date: "2026-09-03".to_string(),
                date_parts: ("2026".to_string(), "09".to_string(), "03".to_string()),
                previews: Vec::new(),
            })))),
        );
        snap("wizard_preview", render_to_string(&app, 100, 30));
    }

    /// A destination wider than the box ends in `…` where it is cut, so the
    /// reader knows the name goes on.
    #[test]
    fn wizard_preview_with_a_destination_wider_than_the_box() {
        let mut app = fixture(12, 70, 24);
        press(&mut app, Key::ch('n'));
        land_template(&mut app, "general", &[("artist", "Artist", true)]);
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "Aria");
        press(&mut app, Key::plain(KeyCode::Enter));
        let _ = update(
            &mut app,
            Msg::Previewed(Box::new(Preview::Create(Box::new(DryRunReport {
                folder_name: "2026-09-03_Aria_ID0249".to_string(),
                root_path: PathBuf::from(
                    "/mnt/projects/clients/a_long_base_folder/2026-09-03_Aria_ID0249",
                ),
                structure: Vec::new(),
                files: vec!["BRIEF.md".to_string()],
                values: vec![ResolvedValue {
                    slug: "artist".to_string(),
                    value: "Aria".to_string(),
                    transform: None,
                }],
                id: "ID0249".to_string(),
                counter: (248, 249),
                date: "2026-09-03".to_string(),
                date_parts: ("2026".to_string(), "09".to_string(), "03".to_string()),
                previews: Vec::new(),
            })))),
        );
        snap(
            "wizard_preview_long_destination",
            render_to_string(&app, 70, 24),
        );
    }

    #[test]
    fn register_form() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('e'));
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "/mnt/projects/Legacy_Shoot");
        snap("register_form", render_to_string(&app, 100, 30));
    }

    #[test]
    fn register_recursive_preview() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('e'));
        press(&mut app, Key::plain(KeyCode::Right)); // scope → a whole base
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "/mnt/archive");
        press(&mut app, Key::plain(KeyCode::Enter));
        let _ = update(
            &mut app,
            Msg::Previewed(Box::new(Preview::Recursive(RecursivePreview {
                base: PathBuf::from("/mnt/archive"),
                rows: vec![
                    ("Old_Shoot".to_string(), Ok("mint new ID".to_string())),
                    (
                        "2024-02-02_Wedding_ID0042".to_string(),
                        Ok("recover ID0042".to_string()),
                    ),
                    (
                        "Side_Job".to_string(),
                        Err("its PROJECT_INFO.unregistered.md cannot be read".to_string()),
                    ),
                ],
            }))),
        );
        snap(
            "register_recursive_preview",
            render_to_string(&app, 100, 30),
        );
    }

    #[test]
    fn apply_preview() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('E'));
        land_template(&mut app, "general", &[]);
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "/mnt/projects/Existing_Folder");
        press(&mut app, Key::plain(KeyCode::Enter));
        let _ = update(
            &mut app,
            Msg::Previewed(Box::new(Preview::Apply(ApplyPreview {
                target: PathBuf::from("/mnt/projects/Existing_Folder"),
                rows: vec![
                    (true, "00_Inbox".to_string()),
                    (false, "01_Working".to_string()),
                    (true, "BRIEF.md".to_string()),
                ],
                creates: 2,
                skips: 1,
            }))),
        );
        snap("apply_preview", render_to_string(&app, 100, 30));
    }
}

// ---------------------------------------------------------------------------
// The template studio and the builder
// ---------------------------------------------------------------------------

mod studio {
    use super::*;
    use fastf::tui::app::App;

    fn press(app: &mut App, key: Key) {
        let _ = update(app, Msg::Key(key));
    }

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, Key::ch(c));
        }
    }

    /// The templates tab, with the selected template's details read.
    #[test]
    fn template_show() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::plain(KeyCode::Down));
        let _ = update(
            &mut app,
            Msg::TemplateViewLoaded {
                slug: "general".to_string(),
                lines: vec![
                    "General".to_string(),
                    "  Slug:    general".to_string(),
                    "  Pattern: {date}_{name}_{id}".to_string(),
                    "  ID:      ID0000".to_string(),
                    String::new(),
                    "Variables:".to_string(),
                    "  • name (required)".to_string(),
                    "    Label:     Project name".to_string(),
                    String::new(),
                    "Folder structure:".to_string(),
                    "└── 00_Inbox/".to_string(),
                ],
            },
        );
        snap("template_show", render_to_string(&app, 100, 30));
    }

    /// The builder's home: the five sections with what each holds.
    #[test]
    fn builder_review() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        press(&mut app, Key::plain(KeyCode::Enter)); // → Metadata
        typed(&mut app, "Music video");
        press(&mut app, Key::plain(KeyCode::Enter));
        for _ in 0..3 {
            press(&mut app, Key::plain(KeyCode::Down)); // → Structure
        }
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets");
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets/raw");
        press(&mut app, Key::ctrl('s'));
        snap("builder_review", render_to_string(&app, 100, 30));
    }

    /// A template that asks two questions its folder name never uses. The
    /// pattern is legal, the template saves, and every project made from it
    /// gets the same folder name — so the row is marked and the footer says
    /// what would happen.
    #[test]
    fn builder_pattern_ignores_the_variables() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        press(&mut app, Key::plain(KeyCode::Enter)); // → Metadata
        typed(&mut app, "Music video");
        press(&mut app, Key::plain(KeyCode::Enter)); // keep, back to the list

        // Declare a variable the suggested `{date}_{id}` cannot use.
        press(&mut app, Key::plain(KeyCode::Down));
        press(&mut app, Key::plain(KeyCode::Down)); // → Variables
        press(&mut app, Key::plain(KeyCode::Enter));
        press(&mut app, Key::ch('a'));
        typed(&mut app, "artist");
        press(&mut app, Key::plain(KeyCode::Enter));
        press(&mut app, Key::plain(KeyCode::Esc)); // back to the section list

        // Back onto Metadata, where the warning belongs.
        press(&mut app, Key::plain(KeyCode::Up));
        press(&mut app, Key::plain(KeyCode::Up));
        snap(
            "builder_pattern_ignores_the_variables",
            render_to_string(&app, 100, 30),
        );
    }

    /// Leaving a template that has been worked on asks first.
    #[test]
    fn builder_asks_before_discarding() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "Music video");
        press(&mut app, Key::plain(KeyCode::Enter));
        press(&mut app, Key::plain(KeyCode::Esc));
        snap(
            "builder_asks_before_discarding",
            render_to_string(&app, 100, 30),
        );
    }

    /// The explanation panel, on a window wide enough for it: what the
    /// highlighted part is, and what this template would actually produce.
    #[test]
    fn builder_panel_explains_the_highlighted_part() {
        let mut app = fixture(12, 120, 40);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        press(&mut app, Key::plain(KeyCode::Enter)); // → Metadata
        typed(&mut app, "Music video");
        press(&mut app, Key::plain(KeyCode::Tab));
        press(&mut app, Key::plain(KeyCode::Tab));
        press(&mut app, Key::plain(KeyCode::Tab)); // → the naming pattern
        typed(&mut app, "_{artist}");
        press(&mut app, Key::plain(KeyCode::Enter));
        snap(
            "builder_panel_explains_the_highlighted_part",
            render_to_string(&app, 120, 40),
        );
    }

    /// The same builder in a window too narrow for a panel: the list keeps the
    /// whole body and the footer carries the one-line hint, so a narrow window
    /// loses nothing.
    #[test]
    fn builder_panel_falls_back_to_the_footer_when_narrow() {
        let mut app = fixture(12, 80, 24);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        snap(
            "builder_panel_falls_back_to_the_footer_when_narrow",
            render_to_string(&app, 80, 24),
        );
    }

    /// The Save row, with the panel naming everything still worth a look.
    /// **None of it stops a save** — every one of these is a template that
    /// loads and saves perfectly well.
    #[test]
    fn builder_panel_names_what_is_still_missing() {
        let mut app = fixture(12, 120, 40);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        for _ in 0..5 {
            press(&mut app, Key::plain(KeyCode::Down)); // → Save
        }
        snap(
            "builder_panel_names_what_is_still_missing",
            render_to_string(&app, 120, 40),
        );
    }

    /// The panel in the ASCII alphabet: its live folder tree is drawn by the
    /// same `widgets::tree` the editor uses, so it has to ask the theme which
    /// characters it may draw rather than writing `├` into the prose.
    #[test]
    fn builder_panel_in_the_ascii_alphabet() {
        use fastf::tui::theme::Glyphs;

        let mut app = fixture(12, 120, 40);
        app.theme = Theme::mono().with_glyphs(Glyphs::ascii());
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        for _ in 0..3 {
            press(&mut app, Key::plain(KeyCode::Down)); // → Structure
        }
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets");
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets/Audio");
        press(&mut app, Key::ctrl('s'));
        snap(
            "builder_panel_in_the_ascii_alphabet",
            render_to_string(&app, 120, 40),
        );
    }

    /// The guide, offered unasked the first time templates come up at all.
    #[test]
    fn the_guide_offers_itself_on_the_first_visit() {
        let mut app = fastf::tui::testing::guide_fixture(12, 120, 40);
        press(&mut app, Key::ch('T'));
        snap(
            "guide_offered_on_the_first_visit",
            render_to_string(&app, 120, 40),
        );
    }

    /// The page a reader is sent to from the naming pattern, and the one the
    /// walkthrough lives on.
    #[test]
    fn the_guide_pages() {
        let mut app = fixture(12, 120, 40);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('H'));
        press(&mut app, Key::plain(KeyCode::Right));
        press(&mut app, Key::plain(KeyCode::Right));
        snap("guide_naming_page", render_to_string(&app, 120, 40));
        press(&mut app, Key::plain(KeyCode::Right));
        press(&mut app, Key::plain(KeyCode::Right));
        press(&mut app, Key::plain(KeyCode::Right));
        snap("guide_walkthrough_page", render_to_string(&app, 120, 40));
    }

    /// One variable's form, with the options line a select needs.
    #[test]
    fn builder_variable_form() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        press(&mut app, Key::plain(KeyCode::Down));
        press(&mut app, Key::plain(KeyCode::Down)); // → Variables
        press(&mut app, Key::plain(KeyCode::Enter));
        press(&mut app, Key::ch('a'));
        typed(&mut app, "tier");
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "Engagement type");
        press(&mut app, Key::plain(KeyCode::Tab));
        press(&mut app, Key::plain(KeyCode::Right)); // text → select
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "Client, Internal");
        snap("builder_variable_form", render_to_string(&app, 100, 30));
    }

    /// The structure editor: the paths on the left, the tree they make on the
    /// right, redrawn as they are typed.
    #[test]
    fn builder_structure_tree() {
        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('n'));
        for _ in 0..3 {
            press(&mut app, Key::plain(KeyCode::Down));
        }
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets");
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "01_Assets/raw");
        press(&mut app, Key::plain(KeyCode::Enter));
        typed(&mut app, "02_Edit");
        snap("builder_structure_tree", render_to_string(&app, 100, 30));
    }

    /// What generating a template from a folder picked up.
    #[test]
    fn from_folder_preview() {
        use fastf::core::template::FolderNode;
        use fastf::tui::app::wizard::{FromFolderPreview, Preview};

        let mut app = fixture(12, 100, 30);
        press(&mut app, Key::ch('T'));
        press(&mut app, Key::ch('I'));
        typed(&mut app, "/mnt/projects/Reference_Shoot");
        press(&mut app, Key::plain(KeyCode::Tab));
        typed(&mut app, "reference");
        press(&mut app, Key::plain(KeyCode::Enter));
        let _ = update(
            &mut app,
            Msg::Previewed(Box::new(Preview::FromFolder(Box::new(FromFolderPreview {
                slug: "reference".to_string(),
                structure: vec![FolderNode {
                    name: "01_Assets".to_string(),
                    children: vec![FolderNode {
                        name: "raw".to_string(),
                        children: Vec::new(),
                    }],
                }],
                files: vec!["README.md".to_string()],
                assets: vec![("01_Assets/logo.png".to_string(), 24_576)],
                folders: 2,
                skipped: 0,
                bundle_bytes: 24_576,
                bundle: true,
            })))),
        );
        snap("from_folder_preview", render_to_string(&app, 100, 30));
    }
}

// ---------------------------------------------------------------------------
// Settings, the counter, maintenance and the first run
// ---------------------------------------------------------------------------

mod settings {
    use super::*;
    use fastf::tui::app::App;
    use fastf::tui::app::data::Settings;
    use fastf::tui::app::modal::Modal;

    fn press(app: &mut App, key: Key) {
        let _ = update(app, Msg::Key(key));
    }

    fn sample() -> Settings {
        Settings {
            base_dir: "/mnt/projects".to_string(),
            bases: vec![
                "/media/usb/archive".to_string(),
                "/mnt/shared/clients".to_string(),
            ],
            editor: "nvim".to_string(),
            default_template: "music-video".to_string(),
            date_format: "%Y-%m-%d".to_string(),
            date_preview: "2026-09-03".to_string(),
            preview_lines: 20,
            prompt_open_after_create: true,
            confirm_create: true,
            recent_default_limit: 20,
            register_naming_pattern: "{date}_{name}_{id}".to_string(),
            register_name_date: Default::default(),
            on_name_collision: "suffix".to_string(),
            git_init: true,
            counter_floor: 248,
            next_id: "ID0249".to_string(),
            data_dir: "/home/user/.config/fastf   (user config dir)".to_string(),
            attention: 1,
            ..Settings::default()
        }
    }

    fn open(app: &mut App) {
        press(app, Key::ch(','));
        let _ = update(app, Msg::SettingsLoaded(Box::new(sample())));
    }

    /// **Walk to a row by name**, never by counted `Down`s: a setting added
    /// anywhere above the row silently points a snapshot at a different one.
    fn go_to(app: &mut App, label: &str) {
        for _ in 0..60 {
            let here = match app.modals.top() {
                Some(Modal::Settings(state)) => state.row().map(|row| row.label),
                other => panic!("expected the settings, got {other:?}"),
            };
            if here == Some(label) {
                return;
            }
            press(app, Key::plain(KeyCode::Down));
        }
        panic!("no settings row called {label:?}");
    }

    #[test]
    fn settings_basics() {
        let mut app = fixture(12, 100, 30);
        open(&mut app);
        snap("settings_basics", render_to_string(&app, 100, 30));
    }

    /// The base list, open as text — one folder per line.
    ///
    /// The editor is asserted on screen before the snapshot: a neighbouring
    /// row such as **Theme** cycles its value on Enter and opens nothing, and a
    /// snapshot of that frame guards nothing about this one.
    #[test]
    fn settings_bases_as_text() {
        let mut app = fixture(12, 100, 30);
        open(&mut app);
        go_to(&mut app, "Bases");
        press(&mut app, Key::plain(KeyCode::Enter));
        let frame = render_to_string(&app, 100, 30);
        assert!(
            frame.contains("one base per line"),
            "the editor has to actually be open:\n{frame}"
        );
        snap("settings_bases_as_text", frame);
    }

    /// The same editor on a short window, which must not take the app down.
    ///
    /// It opens *over* the row it belongs to and grows downward. With the
    /// cursor at the bottom of the body there is less room below it than the
    /// box's minimum height, so the box slides up (`layout::box_at_row`): a
    /// height clamped between the two would panic, since `Ord::clamp` panics on
    /// `min > max`. Any window between 16 and 23 rows tall reaches that case;
    /// 80×24 has exactly one row to spare, so a check at that size alone misses
    /// it.
    #[test]
    fn settings_bases_as_text_on_a_short_window() {
        let mut app = fixture(12, 80, 18);
        open(&mut app);
        go_to(&mut app, "Bases");
        press(&mut app, Key::plain(KeyCode::Enter));
        let frame = render_to_string(&app, 80, 18);
        assert!(
            frame.contains("one base per line"),
            "the editor has to actually be open, or this guards nothing:\n{frame}"
        );
        snap("settings_bases_as_text_short", frame);
    }

    /// The counter, with the floor it cannot go below named in the question.
    #[test]
    fn id_counter() {
        let mut app = fixture(12, 100, 30);
        open(&mut app);
        go_to(&mut app, "Counter");
        press(&mut app, Key::plain(KeyCode::Enter));
        snap("id_counter", render_to_string(&app, 100, 30));
    }

    #[test]
    fn onboarding() {
        let mut app = fixture(0, 100, 30);
        app.request_onboarding("/home/user/Projects".to_string());
        snap("onboarding", render_to_string(&app, 100, 30));
    }

    /// What `Reconcile` reports when it found something: its job ends, and
    /// the report's notes open in a dialog.
    #[test]
    fn reconcile_report() {
        use fastf::core::assets::{JobStatus, Progress};
        use fastf::core::jobs::JobKind;
        use fastf::core::provisioning::ReconcileReport;

        let mut app = fixture(12, 100, 30);
        open(&mut app);
        go_to(&mut app, "Reconcile");
        let effects = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
        assert!(
            effects.iter().any(|effect| matches!(
                effect,
                fastf::tui::effect::Effect::StartJob {
                    kind: JobKind::Reconcile,
                    ..
                }
            )),
            "{effects:?}"
        );
        let _ = update(&mut app, Msg::JobStarted(Ok("18d8-1-0".to_string())));
        let mut ended = fastf::tui::testing::job_view(
            "18d8-1-0",
            JobKind::Reconcile,
            &[],
            Progress::new(&[]),
            false,
            JobStatus::Done,
        );
        let report = ReconcileReport {
            resumed: 1,
            rolled_back: 1,
            incomplete: vec!["2026-09-01_Half_Made_ID0250".to_string()],
            ..ReconcileReport::default()
        };
        let state = ended.state.as_mut().unwrap();
        state.summary = report.summary();
        state.reconcile = Some(report);
        let _ = update(&mut app, Msg::Jobs(vec![ended]));
        snap("reconcile_report", render_to_string(&app, 100, 30));
    }
}

/// The detail pane with the focus and an edit open on a variable: the row
/// cursor, the field in place of the value, and the rest of the pane still
/// there around it.
#[test]
fn detail_pane_editing_a_variable_120x40() {
    use fastf::core::project_info::Metadata;
    use fastf::core::template::{Transform, VarType, Variable};
    use fastf::tui::app::data::ProjectDetail;
    use fastf::tui::app::pane::PaneRow;
    use std::collections::BTreeMap;

    let mut app = fixture(12, 120, 40);
    let project = app.library.selected().unwrap().clone();
    let detail = ProjectDetail {
        meta: Some(Metadata {
            id: project.id.clone(),
            id_number: project.id_number,
            template: project.template.clone(),
            template_name: project.template_name.clone(),
            description: "A Fiverr music video for Ariana Grande: treatment approved, shoot on \
                          the 28th, the label wants the chorus held longer"
                .to_string(),
            created: project.created.clone(),
            folder: project.name.clone(),
            path: String::new(),
            variables: BTreeMap::from([
                ("artist".to_string(), "Ariana_Grande".to_string()),
                ("client_type".to_string(), "Indie".to_string()),
                ("title".to_string(), "Lullaby".to_string()),
            ]),
            tags: project.tags.clone(),
            auto_tags: Vec::new(),
            provisioning: false,
        }),
        variables: vec![
            Variable {
                slug: "artist".to_string(),
                label: "Artist / Band Name".to_string(),
                var_type: VarType::Text,
                required: true,
                options: Vec::new(),
                default: String::new(),
                transform: Transform::TitleUnderscore,
            },
            Variable {
                slug: "title".to_string(),
                label: "Project Title".to_string(),
                var_type: VarType::Text,
                required: true,
                options: Vec::new(),
                default: String::new(),
                transform: Transform::TitleUnderscore,
            },
            Variable {
                slug: "client_type".to_string(),
                label: "Client Type".to_string(),
                var_type: VarType::Select,
                required: false,
                options: vec!["Indie".to_string(), "Major".to_string()],
                default: String::new(),
                transform: Transform::None,
            },
        ],
        notes: vec![
            fastf::core::body::Note {
                timestamp: None,
                text: "first cut due Friday".to_string(),
            },
            fastf::core::body::Note {
                timestamp: Some("2026-08-28T10:00:00Z".to_string()),
                text: "began the edit\nrough cut by Friday, then colour".to_string(),
            },
        ],
        todos: vec![
            fastf::core::body::Todo {
                done: true,
                text: "ingested the footage".to_string(),
                phase: None,
                ..Default::default()
            },
            fastf::core::body::Todo {
                done: false,
                text: "deliver the video".to_string(),
                phase: None,
                ..Default::default()
            },
        ],
        touched: Some("2026-09-02T18:40:00Z".to_string()),
        ..Default::default()
    };
    let _ = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Right)));
    // The description, wrapped under the name, with the touched fact below
    // it; then the line editor over it, the wrapped rows blank beneath.
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    assert!(matches!(
        app.pane_rows()[app.pane_cursor],
        PaneRow::Description(_)
    ));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::F(2))));
    assert!(app.pane_edit.is_some());
    snap(
        "detail_pane_editing_the_description_120x40",
        render_to_string(&app, 120, 40),
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Esc)));
    assert!(app.pane_edit.is_none());
    let rows = app.pane_rows();
    let at = rows
        .iter()
        .position(|r| matches!(r, PaneRow::Variable { slug, .. } if slug == "title"))
        .unwrap();
    while app.pane_cursor < at {
        let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    }
    snap(
        "detail_pane_focused_120x40",
        render_to_string(&app, 120, 40),
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    for c in "_Remix".chars() {
        let _ = update(&mut app, Msg::Key(Key::ch(c)));
    }
    assert!(app.pane_edit.is_some());
    snap(
        "detail_pane_editing_a_variable_120x40",
        render_to_string(&app, 120, 40),
    );
}

/// A todo list long enough to be grouped: the `###` labels its file carries
/// are drawn over the run each one names, and the cursor steps over them.
#[test]
fn detail_pane_groups_todos_by_phase_120x40() {
    use fastf::tui::app::data::ProjectDetail;
    use fastf::tui::app::pane::PaneRow;

    let mut app = fixture(12, 120, 40);
    let project = app.library.selected().unwrap().clone();
    let todo = |done: bool, text: &str, phase: Option<&str>| fastf::core::body::Todo {
        done,
        text: text.to_string(),
        phase: phase.map(str::to_string),
        ..Default::default()
    };
    let detail = ProjectDetail {
        todos: vec![
            todo(true, "read the order requirements", None),
            todo(
                true,
                "download the client files, untouched",
                Some("Project Setup"),
            ),
            todo(
                false,
                "copy the audio into the audio folder",
                Some("Project Setup"),
            ),
            todo(false, "listen to the full song", Some("Creative Plan")),
            todo(
                false,
                "choose mood, theme and search terms",
                Some("Creative Plan"),
            ),
            todo(
                false,
                "edit the first minute, then rewatch",
                Some("Main Edit"),
            ),
        ],
        ..Default::default()
    };
    let _ = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Right)));
    // The done ones are folded under their runs. Down from the first open
    // todo lands on its run's fold, and Down again on the next todo, not on
    // the label between them.
    let rows = app.pane_rows();
    let first = rows
        .iter()
        .position(|r| matches!(r, PaneRow::Todo { ordinal: 2, .. }))
        .unwrap();
    while app.pane_cursor < first {
        let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    }
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    assert!(
        matches!(app.pane_rows()[app.pane_cursor], PaneRow::Fold { .. }),
        "the run's fold is a row the cursor rests on"
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    assert!(
        matches!(
            app.pane_rows()[app.pane_cursor],
            PaneRow::Todo { ordinal: 3, .. }
        ),
        "the cursor steps over a phase label"
    );
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.contains("1 done") && !frame.contains("download the client files"),
        "the done ones are folded: {frame}"
    );
    snap("detail_pane_groups_todos_by_phase_120x40", frame);

    // Enter on a fold shows every run's done todos under its fold.
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Up)));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    assert!(matches!(
        app.pane_rows()[app.pane_cursor],
        PaneRow::Fold { shown: true, .. }
    ));
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.contains("download the client files")
            && frame.contains("read the order requirements"),
        "shown, in place: {frame}"
    );
    snap("detail_pane_groups_todos_by_phase_shown_120x40", frame);
}

/// A todo's owner and its day sit at the right of its row, dim, and a long
/// todo wraps short of them; a todo with neither keeps its whole row; a
/// ticked one shows the day it was ticked; the hat shows after the
/// tabs.
#[test]
fn detail_pane_shows_the_owner_and_the_day_120x40() {
    use fastf::tui::app::data::ProjectDetail;
    use fastf::tui::app::pane::PaneRow;

    let mut app = fixture(12, 120, 40);
    app.summary.as_mut().unwrap().prefs.hat = Some("sales".to_string());
    let project = app.library.selected().unwrap().clone();
    let todo = |done: bool,
                text: &str,
                owner: Option<&str>,
                added: Option<&str>,
                done_at: Option<&str>| {
        fastf::core::body::Todo {
            done,
            text: text.to_string(),
            phase: None,
            owner: owner.map(str::to_string),
            added: added.map(str::to_string),
            done_at: done_at.map(str::to_string),
        }
    };
    let detail = ProjectDetail {
        todos: vec![
            todo(
                true,
                "shoot the product close-ups",
                Some("sales"),
                Some("2026-09-20T10:00:00Z"),
                Some("2026-09-28T18:30:00Z"),
            ),
            todo(
                false,
                "cut the first minute of the edit, then rewatch it with the client's notes beside you",
                Some("claude"),
                Some("2026-10-12T14:02:11Z"),
                None,
            ),
            todo(false, "approve the storyboard", Some("acme"), None, None),
            todo(false, "deliver the masters", None, None, None),
        ],
        ..Default::default()
    };
    let _ = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Right)));
    // The ticked one is under the fold: shown, it carries the day it was
    // ticked.
    let fold = app
        .pane_rows()
        .iter()
        .position(|r| matches!(r, PaneRow::Fold { .. }))
        .unwrap();
    while app.pane_cursor < fold {
        let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Down)));
    }
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    let first = app
        .pane_rows()
        .iter()
        .position(|r| matches!(r, PaneRow::Todo { ordinal: 1, .. }))
        .unwrap();
    while app.pane_cursor > first {
        let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Up)));
    }
    let frame = render_to_string(&app, 120, 40);
    assert!(frame.contains("@claude 2026-10-12"), "{frame}");
    assert!(
        frame.contains("@sales 2026-09-28"),
        "the day it was ticked: {frame}"
    );
    assert!(frame.contains("@sales"), "the hat in the header: {frame}");
    snap(
        "detail_pane_shows_the_owner_and_the_day_120x40",
        render_to_string(&app, 120, 40),
    );
}

/// A note and a todo too wide for the pane continue on the rows under them,
/// each in its own column, instead of being cut.
#[test]
fn detail_pane_wraps_a_long_note_and_todo_120x40() {
    use fastf::tui::app::data::ProjectDetail;

    let mut app = fixture(12, 120, 40);
    let project = app.library.selected().unwrap().clone();
    let detail = ProjectDetail {
        notes: vec![fastf::core::body::Note {
            timestamp: Some("2026-09-11T10:00:00Z".to_string()),
            text: "the client wants the second verse recut around the new vocal take, \
                   with the chorus lights left as they were on Friday\nthen colour"
                .to_string(),
        }],
        todos: vec![fastf::core::body::Todo {
            done: false,
            text: "send the rough cut to the label and ask whether the lyric video is in scope"
                .to_string(),
            phase: None,
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    let frame = render_to_string(&app, 120, 40);
    assert!(
        frame.contains("Friday") && frame.contains("scope"),
        "the ends of the note and the todo are on screen, not cut:\n{frame}"
    );
    snap("detail_pane_wraps_a_long_note_and_todo_120x40", frame);
}

/// A project's record as the pane reads it: two tags come from the fixture;
/// this adds a note of more than one line and a todo list in two phases, the
/// first of them finished.
fn a_record() -> fastf::tui::app::data::ProjectDetail {
    use fastf::core::body::{Note, Todo};
    let todo = |done: bool, text: &str, phase: &str| Todo {
        done,
        text: text.to_string(),
        phase: Some(phase.to_string()),
        ..Default::default()
    };
    fastf::tui::app::data::ProjectDetail {
        notes: vec![
            Note {
                timestamp: Some("2026-01-05T09:12:00Z".to_string()),
                text: "brief signed off, shoot booked".to_string(),
            },
            Note {
                timestamp: Some("2026-01-16T18:40:00Z".to_string()),
                text: "first cut sent to Acme\nhold the logo two seconds longer".to_string(),
            },
        ],
        todos: vec![
            todo(true, "shoot the product close-ups", "Shoot"),
            todo(true, "rough cut", "Shoot"),
            todo(false, "colour and sound mix", "Deliver"),
            todo(false, "deliver the 16:9 and 9:16 masters", "Deliver"),
        ],
        ..Default::default()
    }
}

/// Hand the selected project its record, as the pane's reader would.
fn deliver_record(app: &mut App) {
    let path = app.library.selected().unwrap().path.clone();
    let _ = update(
        app,
        Msg::Detail {
            path,
            detail: Box::new(a_record()),
        },
    );
}

/// **On a standard terminal the pane takes the list's place.** No room beside
/// the list at 80 columns, none under it at 24 rows: `→` draws the pane where
/// the list was, and the table is not drawn under it.
#[test]
fn dashboard_over_80x24_pane_focused() {
    let mut app = fixture(12, 80, 24);
    press_key(&mut app, Key::ch('j'));
    deliver_record(&mut app);
    press_key(&mut app, Key::plain(KeyCode::Right));
    let frame = render_to_string(&app, 80, 24);
    let name = app.library.selected().unwrap().name.clone();
    assert!(
        frame.contains(&name),
        "the pane names its project:\n{frame}"
    );
    assert!(
        !frame.contains("PROJECT"),
        "and the table's header is not under it:\n{frame}"
    );
    snap("dashboard_over_80x24_pane_focused", frame);
}

/// **The fold's tick is the done box in the ASCII alphabet**: `[x] 2 done`,
/// under the heading where the boxes are — never the theme's `+`, which is
/// the key that adds a todo and reads as one.
#[test]
fn a_fold_is_a_done_box_in_the_ascii_alphabet() {
    use fastf::tui::theme::{Glyphs, Theme};
    let mut app = fixture(12, 80, 24);
    app.theme = Theme::mono().with_glyphs(Glyphs::ascii());
    press_key(&mut app, Key::ch('j'));
    deliver_record(&mut app);
    press_key(&mut app, Key::plain(KeyCode::Right));
    let frame = render_to_string(&app, 80, 24);
    assert!(frame.contains("│   [x] 2 done "), "{frame}");
    assert!(!frame.contains("+ 2 done"), "{frame}");
    app.theme = Theme::mono();
    let frame = render_to_string(&app, 80, 24);
    assert!(frame.contains("│   ✓ 2 done "), "{frame}");
}

/// **A tall, narrow window puts the pane under the list**, full width, and the
/// table keeps every name whole — the shape of a vertical split.
#[test]
fn dashboard_below_60x45() {
    let mut app = fixture(8, 60, 45);
    deliver_record(&mut app);
    let frame = render_to_string(&app, 60, 45);
    let regions = app.regions();
    assert_eq!(
        regions.placement,
        Some(fastf::tui::layout::Placement::Below)
    );
    for project in fastf::tui::testing::sample_projects(8) {
        assert!(
            frame.contains(&project.name),
            "{} is whole in the table:\n{frame}",
            project.name
        );
    }
    assert!(
        frame.contains("brief signed off"),
        "the pane shows the record:\n{frame}"
    );
    snap("dashboard_below_60x45", frame);
}

fn press_key(app: &mut App, key: Key) {
    let _ = update(app, Msg::Key(key));
}

/// **Every state draws at every size.** Each screen the suites can build is
/// built once, then moved through a grid of window sizes the way a person
/// dragging a corner moves it, and drawn at each. Nothing may panic, and what
/// is being worked on stays on screen: the pane's cursor inside the pane, an
/// edit's caret inside the field.
#[test]
fn every_state_draws_at_every_size() {
    use fastf::tui::app::Focus;
    use fastf::tui::app::pane::PaneRow;

    type Build = fn() -> App;
    fn go_to(app: &mut App, wanted: impl Fn(&PaneRow) -> bool) {
        press_key(app, Key::ch('g'));
        let at = app.pane_rows().iter().position(wanted).expect("the row");
        while app.pane_cursor < at {
            press_key(app, Key::ch('j'));
        }
    }
    let states: Vec<(&str, Build)> = vec![
        ("dashboard", || fixture(12, 120, 40)),
        ("pane focused", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('j'));
            deliver_record(&mut app);
            press_key(&mut app, Key::plain(KeyCode::Right));
            press_key(&mut app, Key::ch('G'));
            app
        }),
        ("a tag being edited", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('j'));
            deliver_record(&mut app);
            press_key(&mut app, Key::plain(KeyCode::Right));
            go_to(&mut app, |row| matches!(row, PaneRow::Tag(_)));
            press_key(&mut app, Key::plain(KeyCode::Enter));
            app
        }),
        ("a note being edited", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('j'));
            deliver_record(&mut app);
            press_key(&mut app, Key::plain(KeyCode::Right));
            go_to(&mut app, |row| {
                matches!(row, PaneRow::Note { ordinal: 1, .. })
            });
            press_key(&mut app, Key::plain(KeyCode::Enter));
            app
        }),
        ("help", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('?'));
            app
        }),
        ("the notes view, its filter being typed", || {
            let mut app = notes_view(40, 120, 40);
            press_key(&mut app, Key::ch('/'));
            for c in "lesson".chars() {
                press_key(&mut app, Key::ch(c));
            }
            app
        }),
        ("a job's dialog", || {
            let mut app = fixture(12, 120, 40);
            fastf::tui::testing::follow_job(
                &mut app,
                fastf::core::jobs::JobKind::Move,
                removing_move(),
            );
            app
        }),
        ("a job behind its chip", || {
            let mut app = fixture(12, 120, 40);
            fastf::tui::testing::follow_job(
                &mut app,
                fastf::core::jobs::JobKind::Move,
                copying_move(),
            );
            press_key(&mut app, Key::plain(KeyCode::Esc));
            app
        }),
        ("the jobs page", || {
            let mut app = fixture(12, 120, 40);
            fastf::tui::testing::follow_job(
                &mut app,
                fastf::core::jobs::JobKind::Move,
                copying_move(),
            );
            press_key(&mut app, Key::plain(KeyCode::Esc));
            press_key(&mut app, Key::ch('L'));
            press_key(&mut app, Key::plain(KeyCode::Tab));
            app
        }),
        ("actions", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('a'));
            app
        }),
        ("the bases panel", || {
            let mut app = two_bases(120, 40);
            press_key(&mut app, Key::ch('b'));
            app
        }),
        ("a base's menu", || {
            let mut app = two_bases(120, 40);
            press_key(&mut app, Key::ch('b'));
            press_key(&mut app, Key::plain(KeyCode::Enter));
            app
        }),
        ("the active bases", || {
            let mut app = two_bases(120, 40);
            press_key(&mut app, Key::ch('b'));
            press_key(&mut app, Key::plain(KeyCode::Down));
            press_key(&mut app, Key::ch(' '));
            press_key(&mut app, Key::plain(KeyCode::Esc));
            app
        }),
        ("palette", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('c'));
            app
        }),
        ("a query", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('/'));
            for c in "lull".chars() {
                press_key(&mut app, Key::ch(c));
            }
            app
        }),
        ("the wizard", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('n'));
            app
        }),
        ("settings", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch(','));
            app
        }),
        ("the templates tab", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('T'));
            app
        }),
        ("the desk", || desk_fixture(12, 120, 40)),
        ("the desk's pane", || {
            let mut app = desk_fixture(12, 120, 40);
            press_key(&mut app, Key::plain(KeyCode::Right));
            press_key(&mut app, Key::ch('G'));
            app
        }),
        ("a group alone", || {
            let mut app = desk_fixture(12, 120, 40);
            press_key(&mut app, Key::ch('f'));
            app
        }),
        ("the builder", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('T'));
            press_key(&mut app, Key::ch('n'));
            app
        }),
        ("a confirm", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('u'));
            app
        }),
        ("the delete prompt", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('D'));
            app
        }),
        ("the first run", || {
            let mut app = fixture(0, 120, 40);
            app.request_onboarding("/home/user/Projects".to_string());
            app
        }),
        ("the template pane", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('T'));
            press_key(&mut app, Key::plain(KeyCode::Right));
            app
        }),
        ("an add line", || {
            let mut app = fixture(12, 120, 40);
            press_key(&mut app, Key::ch('j'));
            deliver_record(&mut app);
            press_key(&mut app, Key::plain(KeyCode::Right));
            go_to(&mut app, |row| {
                matches!(row, PaneRow::Todo { ordinal: 2, .. })
            });
            press_key(&mut app, Key::ch('+'));
            assert!(app.pane_edit.as_ref().is_some_and(|e| e.is_adding()));
            app
        }),
    ];
    let widths = [40, 59, 60, 64, 72, 80, 90, 100, 110, 120, 140, 200];
    let heights = [12, 15, 16, 18, 20, 23, 24, 28, 30, 36, 45, 60];
    for (name, build) in states {
        let mut app = build();
        for &width in &widths {
            for &height in &heights {
                let _ = update(&mut app, Msg::Resize(width, height));
                let (_, caret) = fastf::tui::testing::render_with_caret(&app, width, height);
                if fastf::tui::layout::too_small(app.area()) || !app.modals.is_empty() {
                    continue;
                }
                let regions = app.regions();
                if app.focus == Focus::Detail
                    && app.detail_visible()
                    && let Some(pane) = regions.detail
                {
                    let shown = pane.height.saturating_sub(2) as usize;
                    let on = app.pane_edit.as_ref().map_or(app.pane_cursor, |e| e.row());
                    assert!(
                        on >= app.detail_scroll && on < app.detail_scroll + shown.max(1),
                        "{name} at {width}×{height}: row {on} is off the pane \
                         (scroll {}, {shown} rows)",
                        app.detail_scroll
                    );
                    if app.pane_edit.is_some() {
                        let caret = caret.unwrap_or_else(|| {
                            panic!("{name} at {width}×{height}: an edit with no caret")
                        });
                        assert!(
                            caret.x >= pane.x
                                && caret.x < pane.x + pane.width
                                && caret.y >= pane.y
                                && caret.y < pane.y + pane.height,
                            "{name} at {width}×{height}: the caret {caret:?} is outside \
                             the pane {pane:?}"
                        );
                    }
                }
            }
        }
    }
}

/// **The smallest window the app draws in**: a tmux quarter, a phone. The
/// tabs stay in the header, the count stays in the search bar, a name wider
/// than the table is cut with the ellipsis, and the way into the hidden pane
/// leads the bar.
#[test]
fn dashboard_40x12() {
    let app = fixture(12, 40, 12);
    let frame = render_to_string(&app, 40, 12);
    assert!(frame.contains("templates"), "the tabs are kept:\n{frame}");
    assert!(frame.contains("12/12"), "the count is kept:\n{frame}");
    assert!(
        frame.contains('…'),
        "a long name is cut with the ellipsis:\n{frame}"
    );
    assert!(
        frame.contains("→ details"),
        "the door leads the bar:\n{frame}"
    );
    snap("dashboard_40x12", frame);
}

/// A short, narrow window: the pane is over the list, one key away.
#[test]
fn dashboard_60x20() {
    let app = fixture(12, 60, 20);
    let frame = render_to_string(&app, 60, 20);
    assert!(frame.contains("→ details"), "{frame}");
    snap("dashboard_60x20", frame);
}

/// A wide, short window — a drop-down terminal, an IDE's panel: the pane
/// beside the list, whatever the height.
#[test]
fn dashboard_200x15() {
    let mut app = fixture(12, 200, 15);
    deliver_record(&mut app);
    let frame = render_to_string(&app, 200, 15);
    assert_eq!(
        app.regions().placement,
        Some(fastf::tui::layout::Placement::Beside)
    );
    assert!(frame.contains("todo"), "the pane is there:\n{frame}");
    snap("dashboard_200x15", frame);
}

/// The templates tab keeps the library's rule: its pane beside the card list
/// while the names fit with a pane of 36 next to them (60 columns, short
/// slugs), and in the list's place, one key away, when they do not.
#[test]
fn templates_tab_60x20() {
    use fastf::tui::layout::Placement;

    let mut app = fixture(12, 60, 20);
    press_key(&mut app, Key::ch('T'));
    assert_eq!(app.template_panes().2, Placement::Beside);
    let frame = render_to_string(&app, 60, 20);
    assert!(frame.contains("client-project"), "{frame}");
    snap("templates_tab_60x20", frame);

    update(&mut app, Msg::Resize(44, 14));
    assert_eq!(app.template_panes().2, Placement::Over);
    let frame = render_to_string(&app, 44, 14);
    assert!(
        frame.contains("→ details"),
        "the way to the template leads:\n{frame}"
    );
    snap("templates_tab_44x14", frame);
}

/// `!`: what is unfinished, what needs you first, and the selected item's
/// reason in full below the list — wide at 80×24, and still readable at
/// 40×12.
#[test]
fn attention_page_80x24_and_40x12() {
    for (width, height) in [(80, 24), (40, 12)] {
        let mut app = fixture(12, width, height);
        let _ = update(&mut app, Msg::Key(Key::ch('!')));
        let frame = render_to_string(&app, width, height);
        assert!(frame.contains("Unfinished"), "{frame}");
        assert!(frame.contains("needs you"), "{frame}");
        snap(&format!("attention_page_{width}x{height}"), frame);
    }
}

/// A move asked about a folder something uses: the wide picker, what uses
/// it in a sentence, anyway or cancel.
#[test]
fn in_use_picker_100x30() {
    let mut app = fixture(12, 100, 30);
    app.summary = Some(fastf::tui::testing::sample_summary_moveable(12));
    let _ = update(&mut app, Msg::Key(Key::ch('m')));
    let effects = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    let (request, folders) = effects
        .iter()
        .find_map(|effect| match effect {
            fastf::tui::effect::Effect::CheckInUse { request, folders } => {
                Some((*request, folders.clone()))
            }
            _ => None,
        })
        .expect("what uses the folder is asked");
    let found = folders
        .into_iter()
        .map(|(path, label)| {
            let holders = fastf::core::holders::Holders {
                root: path.clone(),
                label,
                uses: vec![fastf::core::holders::Use {
                    by: fastf::core::holders::By::Process {
                        pid: 4242,
                        program: "node".to_string(),
                    },
                    how: fastf::core::holders::How::WorkingIn {
                        at: std::path::PathBuf::from("src"),
                        shell: false,
                    },
                }],
            };
            (path, holders)
        })
        .collect();
    let _ = update(&mut app, Msg::InUse { request, found });
    let frame = render_to_string(&app, 100, 30);
    assert!(frame.contains("is in use"), "{frame}");
    assert!(frame.contains("Move anyway"), "{frame}");
    assert!(
        frame.contains("node (pid 4242) is working in src"),
        "{frame}"
    );
    snap("in_use_picker_100x30", frame);
}

/// Enter on an item that needs you: what settles it.
#[test]
fn attention_actions_80x24() {
    let mut app = fixture(12, 80, 24);
    let _ = update(&mut app, Msg::Key(Key::ch('!')));
    let _ = update(&mut app, Msg::Key(Key::plain(KeyCode::Enter)));
    let frame = render_to_string(&app, 80, 24);
    assert!(frame.contains("Put it back as the project"), "{frame}");
    assert!(frame.contains("Discard it"), "{frame}");
    snap("attention_actions_80x24", frame);
}
