//! The app walked at random: generated key sequences from the fixtures, at
//! sizes down to the smallest the app draws in, with the effects dropped. What
//! every state must hold, whatever keys led to it, is what
//! `every_state_draws_at_every_size` holds for the states built by hand.

use crate::harness::*;
use fastf::tui::app::{Focus, Screen};
use proptest::prelude::*;

/// One thing that happens: a key, the window dragged to another size, or
/// the records of every project landing — the one worker answer a walk
/// gives, so the pane and the desk have todos and notes to walk through.
#[derive(Clone, Debug)]
enum Step {
    Key(Key),
    Resize(u16, u16),
    Records,
}

/// The window sizes a walk starts at and moves between, from the smallest
/// the app draws in.
const SIZES: [(u16, u16); 5] = [(40, 12), (60, 20), (80, 24), (100, 30), (120, 40)];

/// The keys a walk presses: movement, the tabs, Enter and Esc, the search,
/// a few verbs and views, F2 and `+`, and a few letters that land in a field
/// when one is open. No key that quits or deletes is left out on purpose:
/// their effects are dropped, so nothing happens but the state change.
fn key() -> impl Strategy<Value = Key> {
    prop_oneof![
        Just(Key::plain(KeyCode::Up)),
        Just(Key::plain(KeyCode::Down)),
        Just(Key::plain(KeyCode::Left)),
        Just(Key::plain(KeyCode::Right)),
        Just(Key::plain(KeyCode::PageUp)),
        Just(Key::plain(KeyCode::PageDown)),
        Just(Key::plain(KeyCode::Home)),
        Just(Key::plain(KeyCode::End)),
        Just(Key::plain(KeyCode::Tab)),
        Just(Key::plain(KeyCode::Enter)),
        Just(Key::plain(KeyCode::Esc)),
        Just(Key::plain(KeyCode::Backspace)),
        Just(Key::plain(KeyCode::F(2))),
        prop::sample::select(vec![
            'j', 'k', 'g', 'G', 'w', 'T', '/', '+', ' ', '<', '>', 'a', 'f', 's', 'z', 'J', 'M',
            'L', '?', 'b', 'B', 'c', 'i', 'd', 'x', 'q', 'e', 'n', 'u', 'D', 'P', 'O',
        ])
        .prop_map(Key::ch),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        18 => key().prop_map(Step::Key),
        1 => prop::sample::select(SIZES.to_vec()).prop_map(|(w, h)| Step::Resize(w, h)),
        1 => Just(Step::Records),
    ]
}

/// Draw `app` at its size and check what has to hold in any state: the
/// frame draws; a caret is inside the frame; and, with no dialog over the
/// body, the list's cursor is on one of the rows it shows, the pane's cursor
/// inside the pane and an edit's caret inside it.
fn check(app: &App, size: (u16, u16), after: &[Step]) -> Result<(), TestCaseError> {
    let (width, height) = size;
    let (_, caret) = fastf::tui::testing::render_with_caret(app, width, height);
    if let Some(caret) = caret {
        prop_assert!(
            caret.x < width && caret.y < height,
            "the caret {caret:?} is off a {width}×{height} frame after {after:?}"
        );
    }
    if fastf::tui::layout::too_small(app.area()) || !app.modals.is_empty() {
        return Ok(());
    }
    // The list's cursor is on screen: the library's row, or the desk's card,
    // never a heading.
    let rows = app.rows_on_screen();
    if rows > 0 && app.focus == Focus::Projects {
        match app.screen {
            Screen::Library => {
                if let Some(at) = app.library.selected_index() {
                    prop_assert!(
                        at < app.library.len()
                            && at >= app.library.offset
                            && at < app.library.offset + rows,
                        "the library's row {at} is off its {rows} rows from {} at \
                         {width}×{height} after {after:?}",
                        app.library.offset
                    );
                }
            }
            Screen::Desk => {
                if let Some(at) = app.desk.selected {
                    prop_assert!(
                        app.desk
                            .rows
                            .get(at)
                            .is_some_and(|row| row.card().is_some()),
                        "the desk's cursor {at} is not on a card after {after:?}"
                    );
                    prop_assert!(
                        at >= app.desk.offset && at < app.desk.offset + rows,
                        "the desk's card {at} is off its {rows} rows from {} at \
                         {width}×{height} after {after:?}",
                        app.desk.offset
                    );
                }
            }
            Screen::Templates => {}
        }
    }
    let regions = app.regions();
    if app.focus == Focus::Detail
        && app.detail_visible()
        && let Some(pane) = regions.detail
    {
        let shown = pane.height.saturating_sub(2) as usize;
        let on = app.pane_edit.as_ref().map_or(app.pane_cursor, |e| e.row());
        prop_assert!(
            on >= app.detail_scroll && on < app.detail_scroll + shown.max(1),
            "row {on} is off the pane (scroll {}, {shown} rows) at {width}×{height} after {after:?}",
            app.detail_scroll
        );
        if app.pane_edit.is_some() {
            let caret = caret.ok_or_else(|| {
                TestCaseError::fail(format!("an edit with no caret after {after:?}"))
            })?;
            prop_assert!(
                caret.x >= pane.x
                    && caret.x < pane.x + pane.width
                    && caret.y >= pane.y
                    && caret.y < pane.y + pane.height,
                "the caret {caret:?} is outside the pane {pane:?} after {after:?}"
            );
        }
    }
    Ok(())
}

/// Walk `steps` from the library or the desk at `size`, checking after
/// every one.
fn walk(desk: bool, size: (u16, u16), steps: &[Step]) -> Result<(), TestCaseError> {
    let (width, height) = size;
    let mut app = if desk {
        desk_fixture(12, width, height)
    } else {
        fixture(12, width, height)
    };
    let mut size = size;
    check(&app, size, &[])?;
    for (i, step) in steps.iter().enumerate() {
        match step {
            Step::Key(key) => {
                let _ = update(&mut app, Msg::Key(*key));
            }
            Step::Resize(w, h) => {
                size = (*w, *h);
                let _ = update(&mut app, Msg::Resize(*w, *h));
            }
            Step::Records => {
                let _ = update(&mut app, Msg::Details(desk_records(&sample_projects(12))));
            }
        }
        check(&app, size, &steps[..=i])?;
    }
    Ok(())
}

proptest! {
    // 64 walks of 40 steps: every step is an `update` and a frame drawn, a
    // few seconds in a debug build, so the Windows runners carry it too.
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// **Any keys, any size: the app draws, and what is being worked on
    /// stays in sight.**
    #[test]
    fn the_app_walked_at_random_draws_and_keeps_its_cursors_in_sight(
        desk in any::<bool>(),
        size in prop::sample::select(SIZES.to_vec()),
        steps in prop::collection::vec(step(), 1..=40),
    ) {
        walk(desk, size, &steps)?;
    }
}
