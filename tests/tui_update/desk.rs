//! The desk tab: the library grouped by the owner of each project's next
//! open todo.

use crate::harness::*;
use fastf::core::desk::{Assignee, Order};
use fastf::tui::app::Screen;
use fastf::tui::app::desk::DeskRow;

fn headings(app: &App) -> Vec<Option<Assignee>> {
    app.desk
        .rows
        .iter()
        .filter_map(|row| match row {
            DeskRow::Heading { group, .. } => Some(group.clone()),
            DeskRow::Card { .. } => None,
        })
        .collect()
}

/// `w` opens the desk on the library's rows: the groups in the desk's
/// order (no owner first when no hat is set, the owners by how many projects
/// each has, no open todos) and the projects not read yet under `reading`.
/// The cursor is on a card, never a heading, and the library's selection is
/// that card's project.
#[test]
fn w_opens_the_desk_grouped_by_assignee() {
    let app = desk_fixture(12, 120, 40);
    assert_eq!(app.screen, Screen::Desk);
    assert_eq!(
        headings(&app),
        [
            Some(Assignee::NoOwner),
            Some(Assignee::Owner("claude".into())),
            Some(Assignee::Owner("sales".into())),
            Some(Assignee::NoOpenTodo),
            None,
        ]
    );
    assert_eq!((app.desk.placed, app.desk.unread), (11, 1));
    let on = app.desk.selected_path().expect("a card under the cursor");
    assert_eq!(
        app.library.selected().map(|p| p.path.as_path()),
        Some(on),
        "the library's selection is the desk's row"
    );
}

/// Opening the desk asks for every record the pane's cache lacks, one
/// request per base, and once for who is working where; a second discovery
/// of the same rows asks for none of them again.
#[test]
fn the_desk_asks_once_for_every_record_it_lacks() {
    let mut app = fixture(6, 120, 40);
    let effects = press(&mut app, Key::ch('w'));
    let asked: Vec<&PathBuf> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::LoadDetails(paths) => Some(paths),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(asked.len(), 6, "every project once: {effects:?}");
    assert!(
        effects.iter().any(|e| matches!(e, Effect::LoadWorking(_))),
        "and who is working where: {effects:?}"
    );
    let again = update(
        &mut app,
        Msg::Discovered {
            generation: 2,
            projects: sample_projects(6),
        },
    );
    assert!(
        !again.iter().any(|e| matches!(e, Effect::LoadDetails(_))),
        "the reads are on their way; nothing is asked twice: {again:?}"
    );
    // The records land: the cards are placed, and nothing is pending.
    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    assert_eq!(app.desk.placed, 5);
    assert_eq!(app.desk.pending.len(), 1, "the one record not delivered");
}

/// The cursor walks cards, headings skipped, and the pane follows it as it
/// follows the library's cursor; `<` and `>` in the pane walk the desk's
/// rows too.
#[test]
fn the_cursor_walks_the_cards_and_the_pane_follows() {
    let mut app = desk_fixture(12, 120, 40);
    let first = app.desk.selected_path().unwrap().to_path_buf();
    let effects = press(&mut app, Key::ch('j'));
    let second = app.desk.selected_path().unwrap().to_path_buf();
    assert_ne!(first, second);
    assert_eq!(app.library.selected().unwrap().path, second);
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::LoadDetail(path) | Effect::RefreshDetail { path, .. } if *path == second
        )),
        "the pane reads the project under the desk's cursor: {effects:?}"
    );
    // Over a heading: `j` lands on the next group's first card.
    press(&mut app, Key::ch('G'));
    let last = app.desk.selected.unwrap();
    assert!(matches!(app.desk.rows[last], DeskRow::Card { .. }));
    press(&mut app, Key::ch('g'));
    assert_eq!(
        app.desk.selected,
        Some(1),
        "the first card, under the first heading"
    );
    // From the pane, `>` is the next card.
    press(&mut app, Key::plain(KeyCode::Right));
    assert_eq!(app.focus, Focus::Detail);
    press(&mut app, Key::ch('>'));
    assert_eq!(app.desk.selected_path().unwrap(), second.as_path());
}

/// `f` shows the cursor's group alone and `F` (or Esc) shows every group
/// again; `s` cycles the order within a group; the search bar narrows the
/// desk as it narrows the library.
#[test]
fn the_filters_narrow_the_desk_and_esc_takes_them_off_in_order() {
    let mut app = desk_fixture(12, 120, 40);
    // The cursor opens on the first card with no owner.
    press(&mut app, Key::ch('f'));
    assert_eq!(app.desk.filter, Some(Assignee::NoOwner));
    assert_eq!(headings(&app), [Some(Assignee::NoOwner)]);
    assert!(
        app.desk.selected_card().is_some(),
        "the cursor stays on a card"
    );

    press(&mut app, Key::ch('s'));
    assert_eq!(app.desk.order, Order::Recent);
    press(&mut app, Key::ch('S'));
    assert!(matches!(app.modals.top(), Some(Modal::Pick(_))));
    press(&mut app, Key::plain(KeyCode::Down));
    press(&mut app, Key::plain(KeyCode::Down));
    press(&mut app, Key::plain(KeyCode::Enter));
    assert_eq!(app.desk.order, Order::Name);

    press(&mut app, Key::ch('/'));
    type_text(&mut app, "Lullaby");
    press(&mut app, Key::plain(KeyCode::Enter));
    assert!(
        app.desk
            .rows
            .iter()
            .filter_map(DeskRow::card)
            .all(|c| c.project.name.contains("Lullaby")),
        "the query narrows the desk's rows"
    );
    // Esc's order: the query, then the group filter, then the library.
    press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.search.input.is_empty());
    assert_eq!(app.screen, Screen::Desk);
    press(&mut app, Key::plain(KeyCode::Esc));
    assert_eq!(app.desk.filter, None);
    assert_eq!(app.screen, Screen::Desk);
    press(&mut app, Key::plain(KeyCode::Esc));
    assert_eq!(app.screen, Screen::Library);

    // `F` is the same clearing, from the desk.
    press(&mut app, Key::ch('w'));
    press(&mut app, Key::ch('f'));
    press(&mut app, Key::ch('F'));
    assert_eq!(app.desk.filter, None);
}

/// `z` lands the cursor on a card, and the row lights.
#[test]
fn z_picks_a_card() {
    let mut app = desk_fixture(12, 120, 40);
    app.elapsed_ms = 4_321;
    press(&mut app, Key::ch('z'));
    let picked = app.desk.selected_path().unwrap().to_path_buf();
    assert!(app.desk.selected_card().is_some());
    assert!(!app.pulses.is_empty(), "the pick is lit");
    assert_eq!(app.library.selected().unwrap().path, picked);
}

/// A record landing after the cursor moved keeps the cursor on its card,
/// by path; a todo ticked in the desk's pane re-reads the card rather than
/// dropping it.
#[test]
fn a_record_landing_keeps_the_cursor_and_a_tick_rereads_the_card() {
    let mut app = fixture(6, 120, 40);
    press(&mut app, Key::ch('w'));
    let projects = sample_projects(6);
    let mut records = desk_records(&projects);
    let late = records.pop().unwrap();
    let _ = update(&mut app, Msg::Details(records));
    press(&mut app, Key::ch('j'));
    press(&mut app, Key::ch('j'));
    let on = app.desk.selected_path().unwrap().to_path_buf();
    let _ = update(&mut app, Msg::Details(vec![late]));
    assert_eq!(app.desk.selected_path().unwrap(), on.as_path());

    // The pane is off: a todo verb's `DetailOnly` is a re-read for the desk.
    app.detail_open = false;
    let effects = app.apply_change(ListChange::DetailOnly { path: on.clone() });
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::LoadDetails(paths) if paths == &vec![on.clone()])),
        "{effects:?}"
    );
    assert!(
        app.details.contains_key(&on),
        "the card stays until the read lands"
    );
}

/// A verb on the desk acts on the row under the cursor alone: the marks are
/// the library's, and the desk shows none of them.
#[test]
fn a_verb_on_the_desk_acts_on_the_cursor_alone() {
    let mut app = fixture(6, 120, 40);
    press(&mut app, Key::ch(' '));
    press(&mut app, Key::ch(' '));
    assert_eq!(app.library.marks.len(), 2);
    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    press(&mut app, Key::ch('w'));
    press(&mut app, Key::ch('u'));
    let Some(Modal::Confirm(confirm)) = app.modals.top() else {
        panic!("u asks before unregistering");
    };
    let on = app.library.selected().unwrap().name.clone();
    assert!(confirm.prompt.contains(&on), "{}", confirm.prompt);
    assert!(
        !confirm.prompt.contains("2 "),
        "one project, not the two marks: {}",
        confirm.prompt
    );
}

/// `T` from the desk goes to the templates tab, and `w` from there to the
/// desk; the header's tabs list all three.
#[test]
fn the_tabs_lead_to_one_another() {
    let mut app = desk_fixture(6, 120, 40);
    press(&mut app, Key::ch('T'));
    assert_eq!(app.screen, Screen::Templates);
    press(&mut app, Key::ch('w'));
    assert_eq!(app.screen, Screen::Desk);
    press(&mut app, Key::ch('w'));
    assert_eq!(app.screen, Screen::Library);
    assert_eq!(Screen::ALL.len(), 3);
}

/// The session remembers the desk: the tab, the group shown alone, the
/// order, and when the desk was last open; `fastf desk` opens on it with
/// its flags.
#[test]
fn the_session_and_the_entry_bring_the_desk_back() {
    use fastf::tui::session::Session;
    let mut app = desk_fixture(6, 120, 40);
    press(&mut app, Key::ch('f'));
    press(&mut app, Key::ch('s'));
    let session = Session::capture(&app, &Session::default());
    assert_eq!(session.tab.as_deref(), Some("desk"));
    assert_eq!(session.desk_group.as_deref(), Some("no owner"));
    assert_eq!(session.desk_order.as_deref(), Some("recent"));
    assert!(session.desk_seen_at.is_some(), "the desk was looked at");

    let mut next = empty_fixture(120, 40);
    next.apply_session(&session);
    let _ = next.start();
    let _ = update(
        &mut next,
        Msg::Discovered {
            generation: 1,
            projects: sample_projects(6),
        },
    );
    assert_eq!(next.screen, Screen::Desk);
    assert_eq!(next.desk.filter, Some(Assignee::NoOwner));
    assert_eq!(next.desk.order, Order::Recent);
    assert_eq!(next.desk_seen_at, session.desk_seen_at);

    let mut entered = App::new(
        Entry::Desk {
            group: Some(Assignee::Owner("claude".into())),
            order: Some(Order::Name),
            hat: Some("sales".into()),
            random: false,
        },
        Theme::mono(),
        (120, 40),
    );
    let _ = entered.start();
    assert_eq!(entered.screen, Screen::Desk);
    assert_eq!(entered.desk.filter, Some(Assignee::Owner("claude".into())));
    assert_eq!(entered.hat().as_deref(), Some("sales"));
}

/// `L`'s journal page: every dated note and todo event across the records,
/// newest first, with the rule where the desk was last open; it fills in as
/// records land.
#[test]
fn the_journal_page_lists_what_happened_with_a_rule_where_you_last_looked() {
    use fastf::tui::app::modal::ActivityPage;
    let mut app = fixture(6, 120, 40);
    app.desk_seen_at = Some("2026-01-10T00:00:00Z".to_string());
    let effects = press(&mut app, Key::ch('L'));
    assert!(
        effects.iter().any(|e| matches!(e, Effect::LoadDetails(_))),
        "the page asks for the records it lacks: {effects:?}"
    );
    press(&mut app, Key::plain(KeyCode::Tab));
    let Some(Modal::Activity(activity)) = app.modals.top() else {
        panic!("L opens the activity screen");
    };
    assert_eq!(activity.page, ActivityPage::Journal);
    assert_eq!(activity.journal, ["reading…"]);

    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    let Some(Modal::Activity(activity)) = app.modals.top() else {
        panic!("still open");
    };
    let rows = &activity.journal;
    assert!(
        rows[0].starts_with("2026-01-12 17:30"),
        "newest first: {rows:?}"
    );
    assert!(rows[0].contains("done "), "{rows:?}");
    let rule = rows
        .iter()
        .position(|row| row.contains("the desk was last open"))
        .expect("the rule");
    assert!(
        rows[rule - 1] > rows[rule + 1],
        "older entries read below the rule: {rows:?}"
    );
    assert!(rows[rule + 1].starts_with("2026-01-0"), "{rows:?}");

    // A day written by hand has no time; its row keeps the columns.
    let mut records = desk_records(&sample_projects(6));
    records[0].1.todos[0].done_at = Some("2026-01-13".to_string());
    let _ = update(&mut app, Msg::Details(records));
    let Some(Modal::Activity(activity)) = app.modals.top() else {
        panic!("still open");
    };
    let rows = &activity.journal;
    assert!(rows[0].starts_with("2026-01-13  "), "{rows:?}");
    assert_eq!(rows[0].find("ID0"), rows[1].find("ID0"), "{rows:?}");
}

/// The group the card at `path` sits under, read from the rows.
fn group_of(app: &App, path: &Path) -> Option<Assignee> {
    let at = app
        .desk
        .rows
        .iter()
        .position(|row| row.path() == Some(path))?;
    app.desk.rows[..at].iter().rev().find_map(|row| match row {
        DeskRow::Heading { group, .. } => Some(group.clone()),
        DeskRow::Card { .. } => None,
    })?
}

/// The cursor's line in the window: what the eye sees as "where it is".
fn line(app: &App) -> usize {
    app.desk.selected.unwrap() - app.desk.offset
}

/// The card under the cursor with every todo ticked and its record just
/// written, as a re-read after a tick, or the ten-second check, lands it.
fn ticked_record(app: &App) -> (PathBuf, fastf::tui::app::data::ProjectDetail) {
    let path = app.desk.selected_path().unwrap().to_path_buf();
    let mut rec = app.details[&path].clone();
    rec.todos.iter_mut().for_each(|t| t.done = true);
    rec.touched = Some("2026-01-20T09:59:00Z".into());
    (path, rec)
}

/// The rows a fresh grouping of the current records gives, as paths under
/// headings: what the desk shows once nothing is held.
fn natural_rows(app: &App) -> Vec<Option<PathBuf>> {
    let mut fresh = fastf::tui::app::desk::DeskState::default();
    fresh.order = app.desk.order;
    fresh.filter = app.desk.filter.clone();
    fresh.rebuild(
        &app.library,
        &app.details,
        &app.working,
        app.hat().as_deref(),
    );
    fresh
        .rows
        .iter()
        .map(|row| row.path().map(Path::to_path_buf))
        .collect()
}

fn rows_as_paths(app: &App) -> Vec<Option<PathBuf>> {
    app.desk
        .rows
        .iter()
        .map(|row| row.path().map(Path::to_path_buf))
        .collect()
}

/// **A record change to the cursor's card moves neither the card nor the
/// cursor**: the tick that made it "no open todos" and "just touched" would
/// re-sort it into another group, and the project being worked on would
/// leave the line it was read on.
#[test]
fn a_record_change_to_the_cursors_card_leaves_it_where_it_is() {
    let mut app = desk_fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    let (at, off) = (app.desk.selected, app.desk.offset);
    let group = app.desk.selected_group();
    let (path, rec) = ticked_record(&app);
    let _ = update(&mut app, Msg::Details(vec![(path.clone(), rec)]));
    assert_eq!((app.desk.selected, app.desk.offset), (at, off));
    assert_eq!(app.desk.selected_path(), Some(path.as_path()));
    assert_eq!(
        app.desk.selected_group(),
        group,
        "the card stays in its group"
    );
    // The row says what the record says now: nothing left to do.
    let card = app.desk.selected_card().unwrap();
    assert_eq!((card.open, card.next_todo.is_none()), (0, true));
}

/// The same through the keys: into the pane, Enter on the first todo, the
/// tick's answer and its re-read landing. The card stays on its line, in its
/// group, and its row shows the next todo the record has now.
#[test]
fn a_todo_ticked_in_the_pane_keeps_the_card_on_its_line() {
    use crate::pane_editor::{go_to, sent};
    use fastf::tui::app::pane::PaneRow;
    let mut app = desk_fixture(12, 80, 16);
    // The first card of @claude: its next todo is the agent's, the one after
    // it nobody's, so the tick would carry it to `no owner`.
    while app.desk.selected_group() != Some(Assignee::Owner("claude".into())) {
        press(&mut app, Key::ch('j'));
    }
    press(&mut app, Key::ch('j'));
    let (at, off) = (app.desk.selected, app.desk.offset);
    let path = app.desk.selected_path().unwrap().to_path_buf();
    press(&mut app, Key::plain(KeyCode::Right));
    assert_eq!(app.focus, Focus::Detail);
    go_to(&mut app, |row| {
        matches!(row, PaneRow::Todo { ordinal: 2, .. })
    });
    let effects = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(
        matches!(sent(&effects), Some(Action::ToggleTodo { ordinal: 2, .. })),
        "{effects:?}"
    );
    let id = app.busy_id.expect("the tick is running");
    let effects = update(
        &mut app,
        Msg::ActionDone {
            id,
            outcome: Ok(Box::new(fastf::tui::effect::ActionOutcome::new(
                ListChange::DetailOnly { path: path.clone() },
                "Todo done.",
            ))),
        },
    );
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::LoadDetail(p) | Effect::RefreshDetail { path: p, .. } if *p == path
        )),
        "the pane reads the record again: {effects:?}"
    );
    let mut rec = app.details[&path].clone();
    rec.todos[1].done = true;
    rec.touched = Some("2026-01-20T09:59:00Z".into());
    let _ = update(
        &mut app,
        Msg::Detail {
            path: path.clone(),
            detail: Box::new(rec),
        },
    );
    assert_eq!((app.desk.selected, app.desk.offset), (at, off));
    assert_eq!(app.desk.selected_path(), Some(path.as_path()));
    assert_eq!(
        app.desk.selected_group(),
        Some(Assignee::Owner("claude".into())),
        "still under the group it was in"
    );
    let card = app.desk.selected_card().unwrap();
    assert_eq!(
        card.next_todo.as_ref().map(|next| next.todo.text.as_str()),
        Some("colour grade"),
        "the row shows the next todo the record has now"
    );
    assert_eq!(app.library.selected().unwrap().path, path);
}

/// A change made outside — another program gives the cursor's todo to
/// someone else, and the desk's periodic check reads it — moves neither the
/// card nor the cursor.
#[test]
fn a_change_the_periodic_check_finds_does_not_move_the_cursors_card() {
    let mut app = desk_fixture(12, 80, 16);
    press(&mut app, Key::ch('j'));
    let (at, off) = (app.desk.selected, app.desk.offset);
    let path = app.desk.selected_path().unwrap().to_path_buf();
    let group = app.desk.selected_group();
    assert!(
        app.desk_refresh_effects().iter().any(
            |e| matches!(e, Effect::CheckDetails(stamps) if stamps.iter().any(|(p, _)| *p == path))
        ),
        "the check covers the cursor's record"
    );
    let mut rec = app.details[&path].clone();
    let next = rec.todos.iter_mut().find(|t| !t.done).unwrap();
    next.owner = Some("acme".into());
    rec.touched = Some("2026-01-20T09:00:00Z".into());
    let _ = update(&mut app, Msg::Details(vec![(path.clone(), rec)]));
    assert_eq!((app.desk.selected, app.desk.offset), (at, off));
    assert_eq!(app.desk.selected_group(), group);
    assert_eq!(
        app.desk.selected_card().unwrap().assignee(),
        Assignee::Owner("acme".into()),
        "the row names the new owner"
    );
}

/// **Moving off the card lets it go**: it goes where its record places it,
/// and the card the cursor moved to is drawn on the line it was reached on,
/// though the card let go was above it.
#[test]
fn moving_the_cursor_away_lets_the_held_card_go() {
    let mut app = desk_fixture(12, 80, 16);
    while app.desk.selected_group() != Some(Assignee::Owner("sales".into())) {
        press(&mut app, Key::ch('j'));
    }
    let (path, rec) = ticked_record(&app);
    let _ = update(&mut app, Msg::Details(vec![(path.clone(), rec)]));
    assert_eq!(
        group_of(&app, &path),
        Some(Assignee::Owner("sales".into())),
        "held"
    );

    // The group's second card, and the line `j` reaches it on while the
    // card above it is still held.
    let next_at = app.desk.selected.unwrap() + 1;
    let want_line = next_at
        - fastf::tui::widgets::nav::viewport_offset(
            app.desk.offset,
            Some(next_at),
            app.desk.rows.len(),
            app.rows_on_screen(),
        );
    press(&mut app, Key::ch('j'));
    let next = app.desk.selected_path().unwrap().to_path_buf();
    assert_eq!(group_of(&app, &next), Some(Assignee::Owner("sales".into())));
    assert!(
        app.desk.offset > 0,
        "a window scrolled, so the line can be kept"
    );
    assert_eq!(line(&app), want_line, "the card moved to, on its line");
    assert_eq!(app.library.selected().unwrap().path, next);
    assert_eq!(
        group_of(&app, &path),
        Some(Assignee::NoOpenTodo),
        "the card let go is where its record places it"
    );
    assert_eq!(rows_as_paths(&app), natural_rows(&app));
}

/// A verb that re-reads the record — a tag, the description — never sends
/// the cursor's card under `reading` while the read is on its way.
#[test]
fn a_tag_added_from_the_desk_never_sends_the_card_under_reading() {
    let mut app = desk_fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    let (at, off) = (app.desk.selected, app.desk.offset);
    let group = app.desk.selected_group();
    let mut project = app.library.selected().unwrap().clone();
    project.tags.push("delivered".to_string());
    let path = project.path.clone();
    let effects = app.apply_change(ListChange::Patched {
        project: Box::new(project),
        was: path.clone(),
        stale: vec![path.clone()],
    });
    assert!(!app.details.contains_key(&path), "the record is read again");
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::LoadDetails(paths) if paths.contains(&path)
        ) || matches!(e, Effect::LoadDetail(p) if *p == path)),
        "{effects:?}"
    );
    assert_eq!((app.desk.selected, app.desk.offset), (at, off));
    assert!(app.desk.selected_is_read(), "drawn as read, not `reading`");
    assert_eq!(app.desk.selected_group(), group);
    assert!(
        app.desk
            .selected_card()
            .unwrap()
            .project
            .tags
            .contains(&"delivered".to_string()),
        "the row is the project as it is now"
    );
}

/// `s` lets the hold go: the card goes where the new order places it and
/// the cursor follows it by path.
#[test]
fn s_lets_the_held_card_go_and_the_cursor_follows_it() {
    let mut app = desk_fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    let (path, rec) = ticked_record(&app);
    let _ = update(&mut app, Msg::Details(vec![(path.clone(), rec)]));
    assert_eq!(group_of(&app, &path), Some(Assignee::NoOwner));
    press(&mut app, Key::ch('s'));
    assert_eq!(app.desk.selected_path(), Some(path.as_path()));
    assert_eq!(app.desk.selected_group(), Some(Assignee::NoOpenTodo));
    assert_eq!(rows_as_paths(&app), natural_rows(&app));
}

/// A rename keeps the cursor on the renamed card, not on its neighbour.
#[test]
fn a_rename_keeps_the_cursor_on_the_renamed_card() {
    let mut app = desk_fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    let (at, off) = (app.desk.selected, app.desk.offset);
    let was = app.library.selected().unwrap().clone();
    let mut renamed = was.clone();
    renamed.name = format!("{}_Final", was.name);
    renamed.path = was.path.with_file_name(&renamed.name);
    let _ = app.apply_change(ListChange::Patched {
        project: Box::new(renamed.clone()),
        was: was.path.clone(),
        stale: vec![was.path.clone(), renamed.path.clone()],
    });
    assert_eq!(app.desk.selected_path(), Some(renamed.path.as_path()));
    assert_eq!(app.library.selected().unwrap().path, renamed.path);
    assert_eq!((app.desk.selected, app.desk.offset), (at, off));
    assert!(app.desk.selected_is_read());
}

/// A project picked from the palette on the desk is the desk's cursor too,
/// not only the library's selection under it.
#[test]
fn a_palette_jump_on_the_desk_moves_the_desks_cursor() {
    let mut app = desk_fixture(12, 120, 40);
    let target = app
        .desk
        .rows
        .iter()
        .rev()
        .find_map(|row| match row {
            DeskRow::Card { card, read: true } => Some(card.project.clone()),
            _ => None,
        })
        .unwrap();
    assert_ne!(app.desk.selected_path(), Some(target.path.as_path()));
    press(&mut app, Key::ch(':'));
    type_text(&mut app, &target.id);
    press(&mut app, Key::plain(KeyCode::Enter));
    assert_eq!(app.library.selected().unwrap().path, target.path);
    assert_eq!(app.desk.selected_path(), Some(target.path.as_path()));
}

/// The journal page reads its times at the offset the app was handed: at
/// +14:00 a todo ticked at 17:30 UTC was ticked at 07:30 the next morning,
/// and the rule where the desk was last open moves with it. The order is
/// the stamps' own, whatever the offset.
#[test]
fn the_journal_page_reads_its_times_at_the_apps_offset() {
    let mut app = fixture(6, 120, 40);
    app.utc_offset = 14 * 3600;
    app.desk_seen_at = Some("2026-01-10T00:00:00Z".to_string());
    let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(6))));
    press(&mut app, Key::ch('L'));
    press(&mut app, Key::plain(KeyCode::Tab));
    let Some(Modal::Activity(activity)) = app.modals.top() else {
        panic!("L opens the activity screen");
    };
    let rows = &activity.journal;
    assert!(rows[0].starts_with("2026-01-13 07:30"), "{rows:?}");
    assert!(
        rows.iter()
            .any(|row| row.contains("the desk was last open 2026-01-10 14:00")),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|row| row.starts_with("2026-01-04 01:00")),
        "a note written at 11:00 UTC: {rows:?}"
    );
}
