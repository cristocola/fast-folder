//! The template guide, and the panel that explains the editor.

use crate::harness::*;
use fastf::tui::app::studio::Section;
use fastf::tui::guide;
use fastf::tui::testing::guide_fixture;

fn page(app: &App) -> Option<usize> {
    match app.modals.top() {
        Some(Modal::Guide(state)) => Some(state.page),
        _ => None,
    }
}

/// The offer, the first time templates come up at all — and it goes **on
/// top of** what asked for it, so Esc leaves you where you were going.
#[test]
fn the_guide_offers_itself_once_and_then_never_again() {
    let mut app = guide_fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    assert_eq!(page(&app), Some(0), "it opens at the beginning");
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.modals.is_empty(), "Esc leaves the tab underneath");
    assert_eq!(app.screen, fastf::tui::app::Screen::Templates);

    // Back to the library and in again: it has been read.
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('T'));
    assert!(app.modals.is_empty(), "asked once, not once per visit");
}

/// **One flag for both doors.** Two would show it twice in one afternoon
/// to the person who looked at the tab and then pressed new — which is
/// exactly the reader it is trying not to annoy.
#[test]
fn the_tab_and_the_editor_share_one_offer() {
    let mut app = guide_fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    assert!(matches!(app.modals.top(), Some(Modal::Guide(_))));
    let _ = press(&mut app, Key::plain(KeyCode::Esc));

    let _ = press(&mut app, Key::ch('n'));
    assert!(
        matches!(app.modals.top(), Some(Modal::Builder(_))),
        "the editor opens with no second welcome"
    );
}

/// Opened from the editor it lands on the page for the row under the
/// cursor. A guide that always opens at page one is a guide nobody opens
/// twice.
#[test]
fn the_guide_opens_on_the_page_for_what_is_highlighted() {
    let mut app = fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('n'));
    let _ = press(&mut app, Key::plain(KeyCode::Down)); // → ID
    let _ = press(&mut app, Key::plain(KeyCode::Down)); // → Variables
    let _ = press(&mut app, Key::ch('H'));
    assert_eq!(page(&app), Some(guide::page_for(Section::Variables)));
    let _ = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(
        matches!(app.modals.top(), Some(Modal::Builder(_))),
        "and Esc goes back to the template, not out of it"
    );
}

/// A document has a beginning and an end: turning past either stays put
/// rather than wrapping, which reads as having lost your place. Forward
/// off the end is the one direction that leaves.
#[test]
fn the_pages_stop_at_both_ends_and_enter_walks_out_of_the_last() {
    let mut app = fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('H'));
    let _ = press(&mut app, Key::plain(KeyCode::Left));
    assert_eq!(
        page(&app),
        Some(0),
        "the first page does not wrap to the last"
    );

    for _ in 0..guide::PAGES.len() - 1 {
        let _ = press(&mut app, Key::plain(KeyCode::Right));
    }
    assert_eq!(page(&app), Some(guide::PAGES.len() - 1));
    // Forward off the last page lets the reader go, whichever key they
    // have been pressing — `→` is Enter's twin here as everywhere else,
    // and the alternative is pressing a key against the end of a document.
    let _ = press(&mut app, Key::plain(KeyCode::Right));
    assert!(
        app.modals.is_empty(),
        "a reader who keeps pressing the same key is let go at the end"
    );
}

/// Enter is the other half of the same command, and leaves the same way.
#[test]
fn enter_walks_forward_and_out_of_the_last_page() {
    let mut app = fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('H'));
    for _ in 0..guide::PAGES.len() - 1 {
        let _ = press(&mut app, Key::plain(KeyCode::Enter));
    }
    assert_eq!(page(&app), Some(guide::PAGES.len() - 1));
    let _ = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(app.modals.is_empty());
}

/// Scrolling stops where the page does, at the width the view draws it —
/// the ceiling `update` and `view` have to agree about.
#[test]
fn the_scroll_stops_at_the_end_of_the_page() {
    // 80x24, where the first page is longer than its box: at 120x40 it fits
    // and a scroll that never moved would pass for one that stopped.
    let mut app = fixture(3, 80, 24);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('H'));
    for _ in 0..200 {
        let _ = press(&mut app, Key::plain(KeyCode::Down));
    }
    let scrolled = match app.modals.top() {
        Some(Modal::Guide(state)) => state.scroll,
        _ => panic!("the guide should still be open"),
    };
    let room = fastf::tui::layout::guide_box(app.area())
        .height
        .saturating_sub(4) as usize;
    let rows = guide::note_rows(
        &guide::page_notes(0),
        fastf::tui::layout::guide_box(app.area())
            .width
            .saturating_sub(4) as usize,
    );
    assert!(scrolled > 0, "the page is cut, so it scrolls");
    assert_eq!(scrolled, rows.saturating_sub(room));
    // And back up lands exactly at the top rather than under it.
    for _ in 0..200 {
        let _ = press(&mut app, Key::plain(KeyCode::Up));
    }
    assert!(matches!(app.modals.top(), Some(Modal::Guide(s)) if s.scroll == 0));
}

/// The key line says `↑↓ scroll`, so the arrows (and `j` and `k`) scroll a
/// page the box cuts off. The walkthrough is the longest page, and at 80x24
/// it stops in step 2.
#[test]
fn the_arrows_scroll_a_page_the_box_cuts_off() {
    use fastf::tui::testing::render_to_string;

    let mut app = fixture(3, 80, 24);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('H'));
    for _ in 0..5 {
        let _ = press(&mut app, Key::plain(KeyCode::Right));
    }
    let scroll = |app: &App| match app.modals.top() {
        Some(Modal::Guide(state)) => state.scroll,
        _ => panic!("the guide should still be open"),
    };
    assert_eq!(guide::page_title(5), "Build your first template");
    assert_eq!(scroll(&app), 0);

    let _ = press(&mut app, Key::plain(KeyCode::Down));
    assert_eq!(scroll(&app), 1, "Down scrolls one row");
    let _ = press(&mut app, Key::ch('j'));
    assert_eq!(scroll(&app), 2, "j is Down");
    let _ = press(&mut app, Key::plain(KeyCode::Up));
    let _ = press(&mut app, Key::ch('k'));
    assert_eq!(scroll(&app), 0, "Up and k scroll back");
    let _ = press(&mut app, Key::plain(KeyCode::Up));
    assert_eq!(scroll(&app), 0, "and stop at the top");

    let _ = press(&mut app, Key::plain(KeyCode::Down));
    let frame = render_to_string(&app, 80, 24);
    assert!(
        !frame.contains("A complete template, from nothing"),
        "the first row has scrolled out of the box:\n{frame}"
    );
}

/// A page the box cuts says so, and says it no longer at the end of the page
/// or on a page that fits.
#[test]
fn a_page_that_is_cut_says_there_is_more_below() {
    use fastf::tui::testing::render_to_string;

    let mut app = fixture(3, 80, 24);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('H'));
    for _ in 0..5 {
        let _ = press(&mut app, Key::plain(KeyCode::Right));
    }
    let frame = render_to_string(&app, 80, 24);
    assert!(
        frame.contains("more below"),
        "page cut at the top:\n{frame}"
    );

    let _ = press(&mut app, Key::plain(KeyCode::End));
    let frame = render_to_string(&app, 80, 24);
    assert!(
        !frame.contains("more below"),
        "nothing is below the last row:\n{frame}"
    );

    let mut tall = fixture(3, 120, 80);
    let _ = press(&mut tall, Key::ch('T'));
    let _ = press(&mut tall, Key::ch('H'));
    for _ in 0..5 {
        let _ = press(&mut tall, Key::plain(KeyCode::Right));
    }
    let frame = render_to_string(&tall, 120, 80);
    assert!(
        !frame.contains("more below"),
        "a page that fits shows no mark:\n{frame}"
    );
}

/// The walkthrough's slug is typed into the same templates folder as the
/// gallery's, so it may not be one a person who adopted the gallery already
/// has: saving a second `music-video` is refused.
#[test]
fn the_walkthrough_slug_is_not_a_gallery_template() {
    let gallery: Vec<String> =
        std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/templates"))
            .expect("the gallery is in the repository")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
    assert!(
        gallery.iter().any(|slug| slug == "music-video"),
        "{gallery:?}"
    );

    let page = guide::PAGES
        .iter()
        .find(|page| page.title == "Build your first template")
        .expect("the walkthrough page");
    let slug_lines: Vec<&str> = page
        .body
        .iter()
        .filter_map(|block| match block {
            guide::Block::Code(lines) => Some(lines.iter().copied()),
            _ => None,
        })
        .flatten()
        .filter(|line| line.starts_with("Slug"))
        .collect();
    assert_eq!(slug_lines.len(), 1, "{slug_lines:?}");
    let slug = slug_lines[0].trim_start_matches("Slug").trim();
    assert!(
        !gallery.iter().any(|name| name == slug),
        "'{slug}' is a gallery template: saving it is refused"
    );
}

/// Followed to the letter, the walkthrough ends with no warning on the
/// Metadata row: its step 3 says the warning clears, so every variable it
/// has the reader add must be in the pattern it has them type.
#[test]
fn the_walkthrough_leaves_no_pattern_warning() {
    let page = guide::PAGES
        .iter()
        .find(|page| page.title == "Build your first template")
        .expect("the walkthrough page");
    let code: Vec<&str> = page
        .body
        .iter()
        .filter_map(|block| match block {
            guide::Block::Code(lines) => Some(lines.iter().copied()),
            _ => None,
        })
        .flatten()
        .collect();
    let pattern = code
        .iter()
        .find_map(|line| line.strip_prefix("Naming pattern"))
        .expect("the pattern line")
        .trim();
    // The variable lines start in the first column and name a slug; their
    // transform and options lines are indented under them.
    let declared: Vec<&str> = code
        .iter()
        .filter(|line| line.contains("text") || line.contains("select"))
        .filter(|line| !line.starts_with(' '))
        .filter(|line| !line.starts_with("path") && !line.starts_with("text"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(declared.len() >= 3, "{declared:?}");
    assert_eq!(
        fastf::tui::app::studio::pattern_warning_of(pattern, &declared),
        None,
        "{pattern} with {declared:?}"
    );
}

/// The panel is on until it is turned off, and the choice is remembered.
#[test]
fn the_explanation_panel_toggles_and_is_remembered() {
    use fastf::tui::session::Session;

    let mut app = fixture(3, 120, 40);
    assert!(app.explain_open, "on by default");
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('n'));
    let _ = press(&mut app, Key::ch('i'));
    assert!(!app.explain_open);
    assert!(
        matches!(app.modals.top(), Some(Modal::Builder(_))),
        "i is not a way out"
    );

    let kept = Session::capture(&app, &Session::default());
    assert_eq!(kept.explain_open, Some(false));
    assert_eq!(kept.guide_seen, Some(true), "the fixture has read it");

    let mut next = fixture(3, 120, 40);
    next.apply_session(&kept);
    assert!(!next.explain_open, "the next run opens the way it was left");
}

/// The coach is **advice and never a refusal**: it names what is missing
/// and the template still saves.
#[test]
fn the_coach_names_what_is_missing_without_refusing_anything() {
    let mut app = fixture(3, 120, 40);
    let _ = press(&mut app, Key::ch('T'));
    let _ = press(&mut app, Key::ch('n'));
    let Some(Modal::Builder(builder)) = app.modals.top() else {
        panic!("the editor should be open");
    };
    let gaps = guide::gaps(&builder.template);
    assert!(!gaps.is_empty(), "a blank template has plenty to say");
    assert_eq!(guide::next_step(&builder.template).as_ref(), gaps.first());
}
