//! The desk tab's own state: the library's rows grouped by who each
//! project's next open todo is assigned to, the cursor over them, the group
//! shown alone and the order within a group.
//!
//! The desk is a second reading of the library, not a second library: its
//! cards are the library's rows in view — the same bases' view, the same
//! query and filters the search bar reports — each with the record the pane's
//! cache (`App.details`) holds for it, grouped by `core::desk`. A row the
//! cache has no record for yet sits under a `reading` heading until its read
//! lands, so nothing is ever claimed about a project nobody has read.
//!
//! **The desk's cursor drives the library's selection** (`App::desk_moved`),
//! so every project verb, the pane and the action menu read the desk's row
//! without a second copy of "which project is selected".
//!
//! **The card under the cursor holds its place** (`Held`): a tick, a note or
//! a reword changes the record the card is grouped and ordered by, and a card
//! that re-sorted under the cursor would carry the project being worked on to
//! another group or off the screen. It is placed by the card as it was drawn
//! while the cursor stays on it, and shows what the record says now; it goes
//! to its own place when the hold is let go — the cursor leaves it, the
//! order, the filters or the hat change, a reload, the tab entered again.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::core::desk::{self, Assignee, Card, Order};
use crate::tui::app::data::ProjectDetail;
use crate::tui::app::library::LibraryState;
use crate::tui::widgets::nav;

/// The least the next-todo column may have before the desk claims no room
/// beside its pane: a phase and a few words.
pub const NEXT_TODO_MIN: usize = 16;
/// The name column the desk asks room for, and the least it is cut to: a
/// folder name is `date_title_id`, and one very long one would otherwise set
/// the column for every row and leave each next todo the minimum beside a
/// run of blank columns. A wider window gives names up to half the row
/// (`view::desk::name_and_todo`); a longer name is cut with the ellipsis, and
/// the table and the pane still show it whole.
pub const NAME_MAX: usize = 40;
/// The age cell: `12 d`, `3 mo`, right-aligned.
pub const AGE_CELL: usize = 6;
/// The cell after the age: `active`, or the warning glyph.
pub const ACTIVE_CELL: usize = 6;

/// What a card's row takes beside its name and its next todo: the cursor
/// cell and the id, each followed by a space, the space after the name, the
/// age between two spaces, the active cell, and a column to spare before
/// the gutter. **The one sum** `App::desk_needs` asks by and the view draws
/// by: when the two disagree the list is granted less than the next todo's
/// minimum and nothing says so.
pub fn row_fixed(id_w: usize) -> usize {
    2 + id_w + 1 + 1 + 1 + AGE_CELL + 1 + ACTIVE_CELL + 1
}

/// One row of the desk: a group's heading, or a project's card under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeskRow {
    /// A group's heading with how many projects sit under it; `None` is the
    /// heading over the projects not read yet. Never selectable.
    Heading {
        group: Option<Assignee>,
        count: usize,
    },
    /// One project. `read` is false under the `reading` heading, where the
    /// card holds no todos because none have been read.
    Card { card: Box<Card>, read: bool },
}

impl DeskRow {
    pub fn card(&self) -> Option<&Card> {
        match self {
            DeskRow::Card { card, .. } => Some(card),
            DeskRow::Heading { .. } => None,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.card().map(|card| card.project.path.as_path())
    }
}

/// The card under the cursor, kept where it was drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub path: PathBuf,
    /// The card as it was when the hold was taken: what the project is
    /// grouped and ordered by while the hold lasts.
    pub drawn: Card,
    /// Whether the row shows something other than `drawn` — a newer record,
    /// or none while a verb's re-read is on its way — so letting go owes a
    /// rebuild to put the card where its record places it.
    pub displaced: bool,
}

/// What the rows were grouped under: the hat, the order and the group
/// shown alone. A hold placed under one is let go under another.
type PlacedUnder = (Option<String>, Order, Option<Assignee>);

#[derive(Debug, Default)]
pub struct DeskState {
    /// The grouped, filtered rows, headings among them.
    pub rows: Vec<DeskRow>,
    /// The index into `rows` of the card under the cursor; never a heading.
    pub selected: Option<usize>,
    pub offset: usize,
    /// The group shown alone, if one is (`f`); every group otherwise.
    pub filter: Option<Assignee>,
    pub order: Order,
    /// Whether the pass over the processes has ever been asked for.
    pub active_asked: bool,
    /// Records asked for and not landed yet, so a second discovery of the
    /// same rows asks for none of them again.
    pub pending: BTreeSet<PathBuf>,
    /// How many cards sit under a group, and how many wait to be read:
    /// the bar's count and its `reading` chip.
    pub placed: usize,
    pub unread: usize,
    /// How many times `z` has been pressed: salt for the pick, so two
    /// presses in one millisecond are two picks.
    pub picks: u64,
    /// The card under the cursor, held where it was drawn; `None` while the
    /// cursor is on a card not read yet, or on none.
    pub held: Option<Held>,
    placed_under: Option<PlacedUnder>,
}

impl DeskState {
    /// The rows from the library in view and the records read so far, the
    /// cursor kept on the card it was on and that card on the line it was
    /// drawn on; the held card placed as it was drawn. `hat` decides which
    /// group leads and is called `yours`.
    pub fn rebuild(
        &mut self,
        library: &LibraryState,
        details: &HashMap<PathBuf, ProjectDetail>,
        working: &HashMap<PathBuf, Vec<String>>,
        hat: Option<&str>,
    ) {
        let was = self.selected_path().map(Path::to_path_buf);
        let was_at = self.selected;
        // The line of the window the cursor is drawn on, kept below.
        let line = was_at.and_then(|at| at.checked_sub(self.offset));
        let under: PlacedUnder = (hat.map(str::to_string), self.order, self.filter.clone());
        if self.placed_under.as_ref() != Some(&under) {
            self.held = None;
        }
        // A hold the cursor is no longer on is let go here at the latest.
        let mut held = self
            .held
            .take()
            .filter(|held| was.as_deref() == Some(held.path.as_path()));
        // What the held card's row shows: the card its record makes now.
        let mut held_shows = None;
        let mut cards = Vec::new();
        let mut unread = Vec::new();
        for row in 0..library.len() {
            let Some(project) = library.row(row) else {
                continue;
            };
            let active = working.get(&project.path).cloned().unwrap_or_default();
            let now = details.get(&project.path).map(|detail| {
                let newest = library
                    .sizes
                    .get(&project.path)
                    .and_then(|facts| facts.as_ref())
                    .and_then(|facts| facts.newest_stamp());
                let quiet_since = quiet_since(detail.touched.as_deref(), newest);
                Card::of(project.clone(), &detail.todos, active.clone(), quiet_since)
            });
            if let Some(held) = held.as_mut().filter(|held| held.path == project.path) {
                // Placed as it was drawn. A verb that took its record away
                // to be read again leaves the card as it was read, not a
                // card under `reading` at the foot of the list.
                held.displaced = now.as_ref() != Some(&held.drawn);
                let shows = now.unwrap_or_else(|| Card {
                    project: project.clone(),
                    active,
                    ..held.drawn.clone()
                });
                cards.push(held.drawn.clone());
                held_shows = Some(shows);
                continue;
            }
            match now {
                Some(card) => cards.push(card),
                None => unread.push(Card::of(project.clone(), &[], active, None)),
            }
        }
        // A held project that left the rows in view is let go.
        if held_shows.is_none() {
            held = None;
        }
        self.placed = cards.len();
        self.unread = unread.len();
        let mut groups = desk::group(cards, hat, self.order);
        if let Some(only) = &self.filter {
            groups.retain(|group| group.assignee == *only);
        }
        self.rows.clear();
        for group in groups {
            self.rows.push(DeskRow::Heading {
                group: Some(group.assignee),
                count: group.cards.len(),
            });
            for card in group.cards {
                let card = if held.as_ref().is_some_and(|h| h.path == card.project.path) {
                    held_shows.take().unwrap_or(card)
                } else {
                    card
                };
                self.rows.push(DeskRow::Card {
                    card: Box::new(card),
                    read: true,
                });
            }
        }
        // What is not read yet is listed only when every group is: a group
        // shown alone is a claim, and an unread project is not yet in one.
        if !unread.is_empty() && self.filter.is_none() {
            self.rows.push(DeskRow::Heading {
                group: None,
                count: unread.len(),
            });
            for card in unread {
                self.rows.push(DeskRow::Card {
                    card: Box::new(card),
                    read: false,
                });
            }
        }
        self.selected = match was.as_deref().and_then(|path| self.index_of(path)) {
            Some(at) => Some(at),
            // Its card is gone: the nearest card at or after where the cursor
            // was, else the last one. With no cursor yet, the first card.
            None if was.is_some() => was_at
                .and_then(|at| self.card_at_or_after(at))
                .or_else(|| self.card_indices().last().copied()),
            None => self.card_indices().first().copied(),
        };
        // The cursor's card is drawn on the line it was on, whatever moved
        // around it; `clamp_viewport` then applies its own rules.
        if let (Some(line), Some(at)) = (line, self.selected) {
            self.offset = at.saturating_sub(line);
        }
        self.held = held;
        self.placed_under = Some(under);
        self.hold();
    }

    /// Take the hold on the card under the cursor, if it has none and the
    /// card has been read: a card under `reading` goes to its group when its
    /// record lands, with the cursor following it.
    pub fn hold(&mut self) {
        if self
            .held
            .as_ref()
            .is_some_and(|held| Some(held.path.as_path()) == self.selected_path())
        {
            return;
        }
        self.held = match self.selected_row() {
            Some(DeskRow::Card { card, read: true }) => Some(Held {
                path: card.project.path.clone(),
                drawn: (**card).clone(),
                displaced: false,
            }),
            _ => None,
        };
    }

    /// Let go of the hold. Whether the card was drawn anywhere but where its
    /// record places it, so the rows are owed a rebuild.
    pub fn release(&mut self) -> bool {
        self.held.take().is_some_and(|held| held.displaced)
    }

    /// Let go of the hold if the cursor has left the held card, and take it
    /// on the card the cursor is on. Whether the rows are owed a rebuild.
    pub fn release_if_left(&mut self) -> bool {
        let left = self
            .held
            .as_ref()
            .is_some_and(|held| Some(held.path.as_path()) != self.selected_path());
        let owed = left && self.release();
        if !owed {
            self.hold();
        }
        owed
    }

    /// A project renamed from `was` to `now`: its card and the hold on it
    /// answer to the new path, so the rebuild that follows finds the
    /// cursor's card rather than landing on its neighbour.
    pub fn renamed(&mut self, was: &Path, now: &crate::core::library::Project) {
        for row in &mut self.rows {
            if let DeskRow::Card { card, .. } = row
                && card.project.path == was
            {
                card.project = now.clone();
            }
        }
        if let Some(held) = self.held.as_mut().filter(|held| held.path == was) {
            held.path = now.path.clone();
            held.drawn.project.path = now.path.clone();
        }
    }

    fn card_indices(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, DeskRow::Card { .. }))
            .map(|(index, _)| index)
            .collect()
    }

    fn card_at_or_after(&self, at: usize) -> Option<usize> {
        (at..self.rows.len()).find(|&index| matches!(self.rows[index], DeskRow::Card { .. }))
    }

    fn index_of(&self, path: &Path) -> Option<usize> {
        self.rows.iter().position(|row| row.path() == Some(path))
    }

    pub fn selected_row(&self) -> Option<&DeskRow> {
        self.selected.and_then(|at| self.rows.get(at))
    }

    pub fn selected_card(&self) -> Option<&Card> {
        self.selected_row().and_then(DeskRow::card)
    }

    pub fn selected_path(&self) -> Option<&Path> {
        self.selected_row().and_then(DeskRow::path)
    }

    /// The group the cursor's card sits in: the heading above it.
    pub fn selected_group(&self) -> Option<Assignee> {
        let at = self.selected?;
        self.rows[..at].iter().rev().find_map(|row| match row {
            DeskRow::Heading { group, .. } => Some(group.clone()),
            DeskRow::Card { .. } => None,
        })?
    }

    /// Whether there is a card under the cursor that has been read.
    pub fn selected_is_read(&self) -> bool {
        matches!(self.selected_row(), Some(DeskRow::Card { read: true, .. }))
    }

    /// `delta` cards up or down, headings skipped, stopping at the ends.
    pub fn step(&mut self, delta: isize) {
        let cards = self.card_indices();
        if cards.is_empty() {
            self.selected = None;
            return;
        }
        let at = self
            .selected
            .and_then(|selected| cards.iter().position(|&index| index == selected));
        let next = nav::step(at, cards.len(), delta).unwrap_or(0);
        self.selected = Some(cards[next]);
    }

    pub fn select_first(&mut self) {
        self.selected = self.card_indices().first().copied();
    }

    pub fn select_last(&mut self) {
        self.selected = self.card_indices().last().copied();
    }

    pub fn select_path(&mut self, path: &Path) -> bool {
        match self.index_of(path) {
            Some(at) => {
                self.selected = Some(at);
                true
            }
            None => false,
        }
    }

    /// A card picked from the rows by `seed`, for `z`: the cursor lands on
    /// it. The seed is the app's clock in milliseconds, which is as random
    /// as a pick needs and still a number a test can set.
    pub fn select_random(&mut self, seed: u64) -> bool {
        let cards = self.card_indices();
        if cards.is_empty() {
            return false;
        }
        let at = (seed.wrapping_mul(2_654_435_761) % cards.len() as u64) as usize;
        self.selected = Some(cards[at]);
        true
    }

    /// Keep the cursor on screen for a list `rows` high — with the heading
    /// above it when the cursor is the first card under one, so a group is
    /// never scrolled to without its name.
    pub fn clamp_viewport(&mut self, rows: usize) {
        self.offset = nav::viewport_offset(self.offset, self.selected, self.rows.len(), rows);
        if let Some(at) = self.selected
            && at == self.offset
            && at > 0
            && matches!(self.rows[at - 1], DeskRow::Heading { .. })
        {
            self.offset = at - 1;
        }
    }

    /// The projects a list `rows` high shows, the cursor's first.
    pub fn visible_paths(&self, rows: usize) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(path) = self.selected_path() {
            out.push(path.to_path_buf());
        }
        for row in self.rows.iter().skip(self.offset).take(rows) {
            if let Some(path) = row.path()
                && !out.iter().any(|seen| seen == path)
            {
                out.push(path.to_path_buf());
            }
        }
        out
    }

    /// The groups the rows hold, in their order, for a picker.
    pub fn groups(&self) -> Vec<Assignee> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                DeskRow::Heading {
                    group: Some(group), ..
                } => Some(group.clone()),
                _ => None,
            })
            .collect()
    }
}

/// When a project last moved: the newer of `touched` (its record and its
/// folder) and the newest file a walk found under it, as stamps.
fn quiet_since(touched: Option<&str>, newest: Option<String>) -> Option<String> {
    match (touched, newest) {
        (Some(a), Some(b)) => Some(if b.as_str() > a { b } else { a.to_string() }),
        (Some(a), None) => Some(a.to_string()),
        (None, b) => b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(n: usize) -> LibraryState {
        let mut library = LibraryState::new();
        library.install_initial(crate::tui::testing::sample_projects(n));
        library.recompute(&Default::default(), &mut crate::tui::fuzzy::Fuzzy::new());
        library
    }

    fn record(todos: &[(bool, &str, Option<&str>)]) -> ProjectDetail {
        ProjectDetail {
            todos: todos
                .iter()
                .map(|(done, text, owner)| crate::core::body::Todo {
                    done: *done,
                    text: text.to_string(),
                    owner: owner.map(str::to_string),
                    ..Default::default()
                })
                .collect(),
            touched: Some("2026-01-10T10:00:00Z".to_string()),
            ..Default::default()
        }
    }

    /// Projects not read yet wait under their own heading at the end, and a
    /// group shown alone lists none of them.
    #[test]
    fn unread_projects_wait_under_their_own_heading() {
        let library = library(3);
        let mut details = HashMap::new();
        details.insert(
            library.row(0).unwrap().path.clone(),
            record(&[(false, "send the invoice", None)]),
        );
        let mut desk = DeskState::default();
        desk.rebuild(&library, &details, &HashMap::new(), None);
        let headings: Vec<Option<Assignee>> = desk
            .rows
            .iter()
            .filter_map(|row| match row {
                DeskRow::Heading { group, .. } => Some(group.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(headings, [Some(Assignee::NoOwner), None]);
        assert_eq!((desk.placed, desk.unread), (1, 2));

        desk.filter = Some(Assignee::NoOwner);
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert_eq!(desk.rows.len(), 2, "the heading and its one card");
    }

    /// The cursor walks cards only, over the headings. A record that would
    /// carry the cursor's card to another group leaves it where it was
    /// drawn, showing what the record says now.
    #[test]
    fn the_cursor_skips_headings_and_its_card_holds_its_place() {
        let library = library(4);
        let mut details = HashMap::new();
        for (index, owner) in [
            (0, Some("claude")),
            (1, None),
            (2, Some("claude")),
            (3, None),
        ] {
            details.insert(
                library.row(index).unwrap().path.clone(),
                record(&[(false, "do it", owner)]),
            );
        }
        let mut desk = DeskState::default();
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert!(matches!(desk.rows[0], DeskRow::Heading { .. }));
        assert_eq!(desk.selected, Some(1), "the first card, not its heading");
        desk.step(1);
        assert_eq!(desk.selected, Some(2));
        desk.step(1);
        assert_eq!(desk.selected, Some(4), "over the next heading");
        assert!(!desk.release_if_left(), "nothing was displaced");
        let on = desk.selected_path().unwrap().to_path_buf();
        let group = desk.selected_group();

        // Its todo given to sales: it stays in its group, on its row, and the
        // row names the new owner.
        details.insert(on.clone(), record(&[(false, "do it", Some("sales"))]));
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert_eq!(desk.selected, Some(4));
        assert_eq!(desk.selected_path(), Some(on.as_path()));
        assert_eq!(desk.selected_group(), group);
        assert_eq!(
            desk.selected_card().unwrap().assignee(),
            Assignee::Owner("sales".into())
        );
        assert!(desk.held.as_ref().is_some_and(|held| held.displaced));
    }

    /// Let go, the card goes where its record places it and the cursor
    /// follows it by path; a new hat re-sorts the groups and lets go too;
    /// and with its card gone the cursor lands on the nearest card left.
    #[test]
    fn a_card_let_go_goes_to_its_place_with_the_cursor_on_it() {
        let library = library(4);
        let mut details = HashMap::new();
        for index in 0..4 {
            let owner = if index % 2 == 0 { Some("claude") } else { None };
            details.insert(
                library.row(index).unwrap().path.clone(),
                record(&[(false, "do it", owner)]),
            );
        }
        let mut desk = DeskState::default();
        desk.rebuild(&library, &details, &HashMap::new(), None);
        desk.step(1);
        desk.release_if_left();
        let on = desk.selected_path().unwrap().to_path_buf();
        details.insert(on.clone(), record(&[(true, "done", None)]));
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert_ne!(desk.selected_group(), Some(Assignee::NoOpenTodo), "held");

        assert!(desk.release(), "the card was drawn out of its place");
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert_eq!(desk.selected_path(), Some(on.as_path()));
        assert_eq!(desk.selected_group(), Some(Assignee::NoOpenTodo));

        // With the hat set to claude, @claude's group comes first; the cursor
        // stays on its card.
        desk.select_path(library.row(0).unwrap().path.as_path());
        let on = desk.selected_path().unwrap().to_path_buf();
        desk.rebuild(&library, &details, &HashMap::new(), Some("claude"));
        assert_eq!(desk.selected_path(), Some(on.as_path()));
        assert_eq!(
            desk.groups().first(),
            Some(&Assignee::Owner("claude".into())),
            "yours leads now"
        );
        assert_eq!(
            desk.selected_group(),
            Some(Assignee::Owner("claude".into()))
        );

        // Its card gone, the cursor is on the nearest card that is left.
        details.remove(&on);
        let mut without = LibraryState::new();
        without.install_initial(
            crate::tui::testing::sample_projects(4)
                .into_iter()
                .filter(|p| p.path != on)
                .collect(),
        );
        without.recompute(&Default::default(), &mut crate::tui::fuzzy::Fuzzy::new());
        desk.rebuild(&without, &details, &HashMap::new(), Some("claude"));
        assert!(desk.selected_card().is_some());
        assert_ne!(desk.selected_path(), Some(on.as_path()));
        assert!(desk.held.as_ref().is_some_and(|held| held.path != on));
    }

    /// A card whose record is away for a re-read is drawn as read while it
    /// is held, and let go it waits under `reading` like any card not read.
    #[test]
    fn a_held_card_whose_record_is_away_waits_under_reading_once_let_go() {
        let library = library(2);
        let mut details = HashMap::new();
        for index in 0..2 {
            details.insert(
                library.row(index).unwrap().path.clone(),
                record(&[(false, "do it", Some("claude"))]),
            );
        }
        let mut desk = DeskState::default();
        desk.rebuild(&library, &details, &HashMap::new(), None);
        let on = desk.selected_path().unwrap().to_path_buf();
        details.remove(&on);
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert!(desk.selected_is_read(), "held, drawn as read");
        assert_eq!(desk.unread, 0);

        desk.step(1);
        assert!(
            desk.release_if_left(),
            "the card was drawn out of its place"
        );
        desk.rebuild(&library, &details, &HashMap::new(), None);
        assert!(
            desk.rows.iter().any(
                |row| matches!(row, DeskRow::Card { card, read: false } if card.project.path == on)
            ),
            "under `reading` now"
        );
    }

    /// The viewport keeps a group's heading with its first card.
    #[test]
    fn a_group_is_never_scrolled_to_without_its_heading() {
        let library = library(6);
        let mut details = HashMap::new();
        for index in 0..6 {
            let owner = if index < 3 { Some("sales") } else { None };
            details.insert(
                library.row(index).unwrap().path.clone(),
                record(&[(false, "do it", owner)]),
            );
        }
        let mut desk = DeskState::default();
        desk.rebuild(&library, &details, &HashMap::new(), None);
        // Rows: heading, 3 cards, heading, 3 cards. Move onto the first card
        // of the second group with a window of three rows.
        desk.select_last();
        desk.step(-2);
        let at = desk.selected.unwrap();
        assert!(matches!(desk.rows[at - 1], DeskRow::Heading { .. }));
        desk.clamp_viewport(3);
        assert!(
            (desk.offset..desk.offset + 3).contains(&(at - 1)),
            "the heading at {} is on screen from {}",
            at - 1,
            desk.offset
        );
        // Scrolled down past it and back up onto the first card of the
        // group, the heading comes back with the card.
        desk.select_last();
        desk.clamp_viewport(3);
        desk.step(-2);
        desk.clamp_viewport(3);
        assert_eq!(desk.offset, at - 1);
    }

    /// **The hold, over any run of changes**: random records, a random
    /// window, and a random run of record changes, re-reads on their way,
    /// cursor moves and order changes, each settled the way the app settles
    /// it. After every step the cursor is on a card; a record change moves
    /// neither the cursor's card, nor its group, nor the line it is drawn on
    /// where the window can keep it; and once the hold is let go the rows are
    /// what a fresh grouping of the records gives.
    #[test]
    fn the_card_under_the_cursor_holds_its_place_until_it_is_let_go() {
        use proptest::prelude::*;

        #[derive(Clone, Debug)]
        enum Step {
            /// Project `at`'s record becomes kind `kind`, touched on `day`.
            Record {
                at: usize,
                kind: u8,
                day: u8,
            },
            /// The cursor's record dropped for a re-read, as a tag does.
            Forget,
            Move(isize),
            Order,
        }

        fn shaped(kind: u8, day: u8) -> ProjectDetail {
            let todos: &[(bool, &str, Option<&str>)] = match kind % 4 {
                0 => &[(false, "cut", Some("claude")), (false, "grade", None)],
                1 => &[(true, "shoot", None), (false, "invoice", Some("sales"))],
                2 => &[(false, "receipts", None)],
                _ => &[(true, "everything", None)],
            };
            ProjectDetail {
                touched: Some(format!("2026-01-{:02}T10:00:00Z", 1 + day % 28)),
                ..record(todos)
            }
        }

        let step = prop_oneof![
            4 => (0..12usize, 0..4u8, 0..28u8)
                .prop_map(|(at, kind, day)| Step::Record { at, kind, day }),
            1 => Just(Step::Forget),
            3 => (-3..=3isize).prop_map(Step::Move),
            1 => Just(Step::Order),
        ];
        let config = ProptestConfig {
            cases: 256,
            ..ProptestConfig::default()
        };
        proptest!(config, |(
            n in 1..12usize,
            start in prop::collection::vec(prop::option::of((0..4u8, 0..28u8)), 12),
            window in 2..12usize,
            moves in 0..8isize,
            steps in prop::collection::vec(step, 1..40),
        )| {
            let library = library(n);
            let paths: Vec<PathBuf> =
                (0..n).map(|row| library.row(row).unwrap().path.clone()).collect();
            let mut details = HashMap::new();
            for (path, shape) in paths.iter().zip(&start) {
                if let Some((kind, day)) = shape {
                    details.insert(path.clone(), shaped(*kind, *day));
                }
            }
            let working = HashMap::new();
            let mut desk = DeskState::default();
            let settle = |desk: &mut DeskState, details: &HashMap<PathBuf, ProjectDetail>| {
                desk.rebuild(&library, details, &working, None);
                desk.clamp_viewport(window);
            };
            let fresh = |desk: &DeskState, details: &HashMap<PathBuf, ProjectDetail>| {
                let mut fresh = DeskState {
                    order: desk.order,
                    ..DeskState::default()
                };
                fresh.rebuild(&library, details, &working, None);
                fresh.rows
            };
            settle(&mut desk, &details);
            desk.step(moves);
            desk.clamp_viewport(window);
            if desk.release_if_left() {
                settle(&mut desk, &details);
            }

            for step in steps {
                let path = desk.selected_path().map(Path::to_path_buf);
                let line = desk.selected.map(|at| at - desk.offset);
                let group = desk.selected_group();
                let held = desk.held.as_ref().map(|held| held.path.clone());
                match step {
                    Step::Record { at, kind, day } => {
                        details.insert(paths[at % n].clone(), shaped(kind, day));
                        settle(&mut desk, &details);
                    }
                    Step::Forget => {
                        if let Some(path) = &path {
                            details.remove(path);
                        }
                        settle(&mut desk, &details);
                    }
                    Step::Move(delta) => {
                        desk.step(delta);
                        desk.clamp_viewport(window);
                        if desk.release_if_left() {
                            settle(&mut desk, &details);
                        }
                    }
                    Step::Order => {
                        desk.release();
                        desk.order = desk.order.next();
                        settle(&mut desk, &details);
                    }
                }

                prop_assert!(desk.selected_card().is_some(), "the cursor is on a card");
                prop_assert_eq!(
                    desk.held.is_some(),
                    desk.selected_is_read(),
                    "a card read is held, one under `reading` is not"
                );
                let moved_to_another = matches!(step, Step::Move(_))
                    && desk.selected_path() != path.as_deref();
                if moved_to_another || matches!(step, Step::Order) {
                    prop_assert_eq!(&desk.rows, &fresh(&desk, &details), "let go: natural");
                }
                if matches!(step, Step::Record { .. } | Step::Forget) {
                    prop_assert_eq!(desk.selected_path(), path.as_deref());
                    if held.is_some() {
                        prop_assert_eq!(desk.selected_group(), group.clone());
                        prop_assert!(desk.selected_is_read(), "never sent under `reading`");
                    }
                    let at = desk.selected.unwrap();
                    let line = line.unwrap();
                    let keepable = at >= line
                        && at - line <= desk.rows.len().saturating_sub(window)
                        && !(line == 0 && matches!(desk.rows[at - 1], DeskRow::Heading { .. }));
                    if keepable {
                        prop_assert_eq!(at - desk.offset, line, "on the line it was on");
                    }
                }
            }
        });
    }

    #[test]
    fn the_newer_of_touched_and_the_newest_file_is_when_it_was_quiet_since() {
        assert_eq!(
            quiet_since(
                Some("2026-01-01T00:00:00Z"),
                Some("2026-02-01T00:00:00Z".into())
            ),
            Some("2026-02-01T00:00:00Z".to_string())
        );
        assert_eq!(
            quiet_since(
                Some("2026-03-01T00:00:00Z"),
                Some("2026-02-01T00:00:00Z".into())
            ),
            Some("2026-03-01T00:00:00Z".to_string())
        );
        assert_eq!(quiet_since(None, None), None);
    }
}
