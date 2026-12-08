//! The notes view (`J`): one project's notes, opened at the newest, and the
//! filter that keeps the notes whose day or text holds what is typed.

use crate::harness::*;
use fastf::core::body::Note;
use fastf::tui::app::modal::NotesView;
use fastf::tui::testing::render_to_string;

/// `count` notes, one a day from 1 Nov 2026 (the 29th is 1 Dec), every
/// fifth a lesson, the last of them two lines long.
fn notes(count: usize) -> Vec<Note> {
    (0..count)
        .map(|i| {
            let (month, day) = match i {
                0..28 => ("2026-11", i + 1),
                28..56 => ("2026-12", i - 27),
                _ => ("2027-01", i - 55),
            };
            let mut text = if i % 5 == 4 {
                format!("lesson: number {i}")
            } else {
                format!("note {i}")
            };
            if i + 1 == count {
                text.push_str("\nits second line mentions the codec");
            }
            Note {
                timestamp: Some(format!("{month}-{day:02}T10:00:00Z")),
                text,
            }
        })
        .collect()
}

/// The app with `J` pressed on the selected project and its notes read.
fn open_with(count: usize, width: u16, height: u16) -> App {
    let mut app = fixture(3, width, height);
    let effects = press(&mut app, Key::ch('J'));
    assert!(
        matches!(effects.first(), Some(Effect::LoadView { .. })),
        "the notes are read on a worker: {effects:?}"
    );
    let request = app.view_request;
    let _ = update(
        &mut app,
        Msg::NotesLoaded {
            request,
            notes: Ok(notes(count)),
        },
    );
    app
}

fn view(app: &App) -> &NotesView {
    match app.modals.top() {
        Some(Modal::Notes(view)) => view,
        other => panic!("the notes view is on top, not {other:?}"),
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        let _ = press(app, Key::ch(c));
    }
}

#[test]
fn the_notes_view_opens_with_the_newest_note_in_sight() {
    let app = open_with(60, 100, 30);
    let screen = render_to_string(&app, 100, 30);
    assert!(
        screen.contains("lesson: number 59") && screen.contains("mentions the codec"),
        "the newest note is drawn whole:\n{screen}"
    );
    assert!(
        !screen.contains("note 0 "),
        "the oldest is scrolled away:\n{screen}"
    );
    assert!(
        screen.contains("· 60"),
        "the title counts the notes:\n{screen}"
    );
}

#[test]
fn the_first_key_up_from_the_newest_moves_one_row() {
    let mut app = open_with(60, 100, 30);
    let _ = press(&mut app, Key::plain(KeyCode::Up));
    let after_up = view(&app).scroll;
    let _ = press(&mut app, Key::plain(KeyCode::Down));
    assert_eq!(
        view(&app).scroll,
        after_up + 1,
        "up then down is one row each way, from the end"
    );
    let _ = press(&mut app, Key::ch('g'));
    assert_eq!(view(&app).scroll, 0, "g is the first note");
}

#[test]
fn the_filter_narrows_as_it_is_typed_and_the_title_counts() {
    let mut app = open_with(60, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    assert!(view(&app).typing, "/ opens the filter line");
    type_text(&mut app, "LESSON:");
    assert_eq!(
        view(&app).counts(),
        Some((12, 60)),
        "case is ignored, and every fifth note is a lesson"
    );
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("12 of 60"), "{screen}");
    assert!(screen.contains("lesson: number 59") || screen.contains("lesson: number 54"));
    assert!(
        !screen.contains("note 58"),
        "what the filter drops is not drawn"
    );

    // The day is matched as well as the text: 28 of the 60 notes fall in
    // December.
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "2026-12");
    assert_eq!(view(&app).counts(), Some((28, 60)));

    // A word on a note's second line keeps the whole note.
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "codec");
    assert_eq!(view(&app).counts(), Some((1, 60)));
    let lines = view(&app).lines();
    assert!(lines[0].ends_with("lesson: number 59"), "{lines:?}");
    assert!(lines[1].ends_with("its second line mentions the codec"));
}

#[test]
fn esc_clears_the_filter_first_and_closes_second() {
    let mut app = open_with(20, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "lesson");
    let _ = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(
        !view(&app).typing,
        "Enter keeps the filter and gives the keys back"
    );
    assert_eq!(view(&app).filter.text(), "lesson");
    assert_eq!(view(&app).counts(), Some((4, 20)));

    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert_eq!(
        view(&app).filter.text(),
        "",
        "the first Esc clears the filter"
    );
    assert_eq!(view(&app).counts(), Some((20, 20)));

    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.modals.is_empty(), "the second closes the view");
}

#[test]
fn esc_on_the_filter_line_clears_it_and_keeps_the_view() {
    let mut app = open_with(20, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "less");
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(!view(&app).typing);
    assert_eq!(view(&app).filter.text(), "");
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.modals.is_empty());
}

#[test]
fn while_the_filter_is_typed_every_printable_key_is_its_text() {
    let mut app = open_with(20, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "q?/jg");
    assert_eq!(view(&app).filter.text(), "q?/jg");
    assert!(
        !app.modals.is_empty(),
        "q typed into the filter closes nothing"
    );
}

#[test]
fn an_empty_result_says_so() {
    let mut app = open_with(20, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "nothing like this");
    assert_eq!(view(&app).counts(), Some((0, 20)));
    let screen = render_to_string(&app, 100, 30);
    assert!(
        screen.contains("no note holds 'nothing like this'"),
        "{screen}"
    );
    assert!(screen.contains("0 of 20"), "{screen}");
}

#[test]
fn a_project_without_notes_says_so() {
    let mut app = open_with(0, 100, 30);
    assert_eq!(view(&app).lines(), vec!["(no notes yet)".to_string()]);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "x");
    assert_eq!(view(&app).lines(), vec!["(no notes yet)".to_string()]);
}

#[test]
fn the_view_survives_a_resize_with_its_filter() {
    let mut app = open_with(60, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "lesson");
    let _ = press(&mut app, Key::plain(KeyCode::Enter));
    for (w, h) in [(40, 12), (20, 6), (200, 60), (80, 24)] {
        let _ = update(&mut app, Msg::Resize(w, h));
        let screen = render_to_string(&app, w, h);
        assert_eq!(view(&app).filter.text(), "lesson");
        if w >= 80 {
            assert!(screen.contains("12 of 60"), "{w}x{h}:\n{screen}");
            assert!(screen.contains("lesson: number 59"), "{w}x{h}:\n{screen}");
        }
    }
    let _ = press(&mut app, Key::plain(KeyCode::Up));
    let _ = press(&mut app, Key::ch('G'));
    let _ = render_to_string(&app, 80, 24);
}

#[test]
fn a_read_for_another_view_never_fills_this_one() {
    let mut app = fixture(3, 100, 30);
    let _ = press(&mut app, Key::ch('J'));
    let stale = app.view_request - 1;
    let _ = update(
        &mut app,
        Msg::NotesLoaded {
            request: stale,
            notes: Ok(notes(5)),
        },
    );
    let waiting = format!("reading{}", app.theme.glyphs.ellipsis);
    assert_eq!(view(&app).lines(), vec![waiting]);

    let request = app.view_request;
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    let _ = update(
        &mut app,
        Msg::NotesLoaded {
            request,
            notes: Ok(notes(5)),
        },
    );
    assert!(
        app.modals.is_empty(),
        "a read that lands after Esc is dropped"
    );
}

#[test]
fn a_failed_read_is_said_in_the_view() {
    let mut app = fixture(3, 100, 30);
    let _ = press(&mut app, Key::ch('J'));
    let request = app.view_request;
    let _ = update(
        &mut app,
        Msg::NotesLoaded {
            request,
            notes: Err("reading PROJECT_INFO.md: permission denied".to_string()),
        },
    );
    let screen = render_to_string(&app, 100, 30);
    assert!(screen.contains("permission denied"), "{screen}");
}

#[test]
fn the_arrows_scroll_while_the_filter_is_typed() {
    let mut app = open_with(60, 100, 30);
    let _ = press(&mut app, Key::ch('/'));
    type_text(&mut app, "note");
    let _ = press(&mut app, Key::plain(KeyCode::Up));
    let after_up = view(&app).scroll;
    assert!(after_up < usize::MAX, "Up moved the notes off the end");
    let _ = press(&mut app, Key::plain(KeyCode::Down));
    assert_eq!(view(&app).scroll, after_up + 1);
    let _ = press(&mut app, Key::plain(KeyCode::PageUp));
    assert!(view(&app).scroll < after_up, "a page up");
    assert!(view(&app).typing, "still typing");
    assert_eq!(
        view(&app).filter.text(),
        "note",
        "the keys did not reach the text"
    );
}
