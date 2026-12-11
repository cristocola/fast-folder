//! What sits on top of the dashboard: the palette, help, a picker, a message.
//!
//! A stack, so a picker opened from the palette returns to the palette. Esc
//! pops one. What a picker's answer *means* is data (`Then`), not a closure,
//! so `update` stays inspectable.

use std::path::PathBuf;

use ratatui::crossterm::event::KeyCode;

use super::App;
use crate::tui::app::actions::{ActionsState, Confirm, MultiPick, NoteState, TextPrompt, TextThen};
use crate::tui::app::library::Sort;
use crate::tui::app::palette::PaletteState;
use crate::tui::app::pane;
use crate::tui::app::settings::{Onboarding, SettingsState};
use crate::tui::app::studio::{Builder, Open};
use crate::tui::app::wizard::Flow;
use crate::tui::command::{self, Context, Key};
use crate::tui::effect::{Action, Effect};
use crate::tui::fuzzy::Fuzzy;
use crate::tui::layout;
use crate::tui::validators;
use crate::tui::widgets::input::LineEdit;
use crate::tui::widgets::nav;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageLevel {
    Info,
    Warn,
    Error,
}

/// What choosing a `Pick` item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    SortPick,
    /// The picked value is the desk's order within each group.
    DeskOrder,
    TemplateFilter,
    /// The picked value is a tag to add to these projects, or `NEW_TAG` to
    /// type one.
    AddTag(crate::tui::app::actions::Targets),
    /// The picked value is a base path to move these projects into.
    MoveToBase(crate::tui::app::actions::Targets),
    /// The picked value is a tag; it goes into the search bar as `tag:x`,
    /// because that is what a tag filter *is* here — the grammar has it, and
    /// this is a way to find it without typing it.
    TagFilter,
    /// The picked value answers the named field of the open flow's form —
    /// what Space on a choice opens, so a twenty-template list is one fuzzy
    /// search rather than twenty presses of `→`.
    FormField(String),
    /// The picked value is the new value of the named variable of the
    /// selected project — a `select` variable edited from the detail pane,
    /// which offers its options and nothing else.
    PaneVariable(String),
    /// The picked value is the new owner of the selected project's todo
    /// `ordinal`, whose text was `was` when the picker opened — `NOBODY`
    /// to take the owner off, `NEW_OWNER` to type one.
    TodoOwner {
        ordinal: usize,
        was: String,
    },
    /// `!`: the picked value is an unfinished item's path, or
    /// `ATTENTION_FINISH` to finish now what fastf can.
    Attention,
    /// The picked value is what to do about the item at this path
    /// (`core::attention::Action::word`).
    AttentionAction(std::path::PathBuf),
    /// Something uses these folders: the picked value goes anyway, goes
    /// with the others, or cancels (`in_use`).
    InUse(Box<crate::tui::app::in_use::InUseChoice>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickItem {
    pub label: String,
    pub detail: String,
    /// What the item stands for (a sort name, a template slug).
    pub value: String,
}

/// A fuzzy-filtered list to choose one entry from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickState {
    pub title: String,
    pub items: Vec<PickItem>,
    pub query: LineEdit,
    /// Item indices in ranked order, with the characters the query hit.
    pub ranked: Vec<(usize, Vec<u32>)>,
    pub selected: Option<usize>,
    pub offset: usize,
    pub then: Then,
    /// Most of the window wide, each row its label alone, and the selected
    /// row's detail wrapped below the list: for rows whose detail is a
    /// sentence a person has to read (`!`), not a hint.
    pub wide: bool,
    /// The item the cursor starts on, and goes back to on every change of
    /// the query while it is among the matches: the answer that does
    /// nothing, on a question whose other rows act (`in_use`'s Cancel), so
    /// neither one Enter nor keys typed into the filter by mistake pick a
    /// verb.
    pub rest: Option<usize>,
}

impl PickState {
    pub fn new(title: impl Into<String>, items: Vec<PickItem>, then: Then) -> Self {
        let ranked = (0..items.len()).map(|i| (i, Vec::new())).collect();
        Self {
            title: title.into(),
            selected: (!items.is_empty()).then_some(0),
            items,
            query: LineEdit::new(),
            ranked,
            offset: 0,
            then,
            wide: false,
            rest: None,
        }
    }

    /// The same picker, wide ([`Self::wide`]).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// The same picker with its cursor resting on item `index`
    /// ([`Self::rest`]).
    pub fn resting_on(mut self, index: usize) -> Self {
        self.rest = Some(index);
        self.selected = self.resting_row().or(self.selected);
        self
    }

    /// Where the item the cursor rests on is ranked now, while it matches.
    fn resting_row(&self) -> Option<usize> {
        let rest = self.rest?;
        self.ranked.iter().position(|(index, _)| *index == rest)
    }

    /// The detail of the row under the cursor.
    pub fn selected_detail(&self) -> Option<&str> {
        let (index, _) = self.ranked.get(self.selected?)?;
        self.items.get(*index).map(|item| item.detail.as_str())
    }

    /// How many lines the longest detail wraps to at `width`: what a wide
    /// picker keeps room for, so moving the cursor never resizes the box.
    pub fn detail_lines(&self, width: usize) -> u16 {
        self.items
            .iter()
            .map(|item| crate::tui::command::wrap_words(&item.detail, width).len())
            .max()
            .unwrap_or(1) as u16
    }

    pub fn rank(&mut self, fuzzy: &mut Fuzzy) {
        let candidates: Vec<(usize, String)> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (i, format!("{} {}", item.label, item.detail)))
            .collect();
        self.ranked = fuzzy
            .rank(self.query.text(), candidates)
            .into_iter()
            .map(|(i, hit)| (i, hit.indices))
            .collect();
        self.selected = self
            .resting_row()
            .or((!self.ranked.is_empty()).then_some(0));
        self.offset = 0;
    }

    pub fn chosen(&self) -> Option<&PickItem> {
        self.selected
            .and_then(|at| self.ranked.get(at))
            .and_then(|(index, _)| self.items.get(*index))
    }

    pub fn step(&mut self, delta: isize) {
        self.selected = nav::step(self.selected, self.ranked.len(), delta);
    }

    pub fn clamp_viewport(&mut self, rows: usize) {
        self.offset = nav::viewport_offset(self.offset, self.selected, self.ranked.len(), rows);
    }
}

/// The template guide: which page, and how far down it.
///
/// The one surface in the app that teaches rather than does. Its words live in
/// [`crate::tui::guide`]; this is only where the reader is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuideState {
    pub page: usize,
    pub scroll: usize,
}

impl GuideState {
    pub fn at(page: usize) -> Self {
        Self {
            page: page.min(crate::tui::guide::PAGES.len().saturating_sub(1)),
            scroll: 0,
        }
    }

    /// Turn `delta` pages, stopping at either end rather than wrapping — a
    /// document has a beginning and an end, and wrapping past the last page
    /// back to the first reads as having lost your place.
    pub fn turn(&mut self, delta: isize) -> bool {
        let last = crate::tui::guide::PAGES.len().saturating_sub(1);
        let next = (self.page as isize + delta).clamp(0, last as isize) as usize;
        let moved = next != self.page;
        if moved {
            self.page = next;
            self.scroll = 0;
        }
        moved
    }

    pub fn is_last(&self) -> bool {
        self.page + 1 >= crate::tui::guide::PAGES.len()
    }
}

/// `L`: what fastf said and what it did, one page each, read from the data
/// directory so every session's are there — not only this one's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub page: ActivityPage,
    /// Newest first, drawn as they stand.
    pub messages: Vec<String>,
    /// The journal: every dated note and todo event across the projects,
    /// newest first, with the rule where the desk was last open.
    pub journal: Vec<String>,
    /// Newest first; an event of several lines is several.
    pub log: Vec<String>,
    /// One line per job, newest first, and the id of each.
    pub jobs: Vec<String>,
    pub job_ids: Vec<String>,
    /// The job Enter opens the log of.
    pub job_cursor: usize,
    /// Each page keeps its own place.
    pub scroll: [usize; 4],
    /// Whether the files have been read yet; until then the messages page
    /// holds this session's, from memory.
    pub loaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityPage {
    Messages = 0,
    Journal = 1,
    Jobs = 2,
    Log = 3,
}

impl ActivityPage {
    pub const ALL: [ActivityPage; 4] = [
        ActivityPage::Messages,
        ActivityPage::Journal,
        ActivityPage::Jobs,
        ActivityPage::Log,
    ];

    pub fn title(self) -> &'static str {
        match self {
            ActivityPage::Messages => "messages",
            ActivityPage::Journal => "journal",
            ActivityPage::Jobs => "jobs",
            ActivityPage::Log => "log",
        }
    }
}

impl Activity {
    /// The page on show.
    pub fn lines(&self) -> &[String] {
        match self.page {
            ActivityPage::Messages => &self.messages,
            ActivityPage::Journal => &self.journal,
            ActivityPage::Jobs => &self.jobs,
            ActivityPage::Log => &self.log,
        }
    }

    /// The job under the cursor on the jobs page.
    pub fn job_at_cursor(&self) -> Option<&str> {
        self.job_ids.get(self.job_cursor).map(String::as_str)
    }

    pub fn scroll_mut(&mut self) -> &mut usize {
        &mut self.scroll[self.page as usize]
    }

    pub fn turn(&mut self, delta: isize) {
        let count = ActivityPage::ALL.len() as isize;
        let next = (self.page as isize + delta).rem_euclid(count);
        self.page = ActivityPage::ALL[next as usize];
    }
}

/// The messages page's rows, newest first: when, at `utc_offset`
/// (`App.utc_offset`), how it read, what it said, and who said it when that
/// was not this app.
pub fn message_rows(
    messages: &[crate::util::messages::Message],
    glyphs: &crate::tui::theme::Glyphs,
    utc_offset: i32,
) -> Vec<String> {
    use crate::util::messages::Level;
    if messages.is_empty() {
        return vec!["No messages yet.".to_string()];
    }
    let mut rows = Vec::new();
    for message in messages.iter().rev() {
        let mark = match message.level {
            Level::Warn => format!("{} ", glyphs.warn),
            Level::Error => format!("{} ", glyphs.cross),
            Level::Good => format!("{} ", glyphs.check),
            Level::Info => String::new(),
        };
        let source = if message.source == "app" || message.source.is_empty() {
            String::new()
        } else {
            format!("   ({})", message.source)
        };
        let mut lines = message.text.lines();
        rows.push(format!(
            "{}  {mark}{}{source}",
            crate::util::time::readable_at(&message.at, utc_offset),
            lines.next().unwrap_or("")
        ));
        rows.extend(lines.map(|line| format!("{:21}{line}", "")));
    }
    rows
}

/// The jobs page's rows, newest first — when it started, at `utc_offset`
/// (`App.utc_offset`), how it stands, what it is, and its step or its
/// outcome — with the id of each.
pub fn job_rows(
    jobs: &[crate::core::jobs::JobView],
    glyphs: &crate::tui::theme::Glyphs,
    utc_offset: i32,
) -> (Vec<String>, Vec<String>) {
    use crate::core::jobs::Standing;
    if jobs.is_empty() {
        return (vec!["No jobs yet.".to_string()], Vec::new());
    }
    let mut rows = Vec::new();
    let mut ids = Vec::new();
    for job in jobs {
        let standing = job.standing();
        let word = standing.word();
        let detail = match standing {
            Standing::Stopped => {
                "its process ended before it said how it went; Reconcile finishes anything it left"
                    .to_string()
            }
            Standing::Running => crate::tui::app::background::step_of(job, glyphs),
            _ => job.summary(),
        };
        let started = job
            .state
            .as_ref()
            .map(|state| crate::util::time::readable_at(&state.started, utc_offset))
            .unwrap_or_default();
        rows.push(format!(
            "{started}  {word:<9}  {}  {detail}",
            crate::tui::app::background::short_title(job)
        ));
        ids.push(job.id.clone());
    }
    (rows, ids)
}

/// The log page's rows, newest event first, each event's own lines in order.
pub fn log_rows(events: &[String]) -> Vec<String> {
    if events.is_empty() {
        return vec!["The log is empty.".to_string()];
    }
    events
        .iter()
        .rev()
        .flat_map(|event| event.lines().map(str::to_string))
        .collect()
}

/// `J`: one project's notes, oldest first, opened with the newest in sight,
/// and a filter over them.
///
/// It holds the notes and not their lines, so the filter keeps or drops a
/// note whole: a note of several lines is one entry, and a word on its third
/// line keeps its first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesView {
    pub title: String,
    /// What the view says until the notes are read, in the theme's alphabet.
    pub waiting: String,
    /// `None` until the read lands; the error as it came if it failed.
    pub read: Option<Result<Vec<crate::core::body::Note>, String>>,
    pub filter: LineEdit,
    /// The filter line has the keys.
    pub typing: bool,
    /// Wrapped rows from the top. `usize::MAX` is the end, wherever it falls
    /// at the size the view is drawn at: the drawing and the scroll keys
    /// both clamp it.
    pub scroll: usize,
}

impl NotesView {
    /// The view before its read lands. `ellipsis` is the theme's: a string
    /// written here has no theme to ask.
    pub fn reading(title: impl Into<String>, ellipsis: &str) -> Self {
        Self {
            title: title.into(),
            waiting: format!("reading{ellipsis}"),
            read: None,
            filter: LineEdit::default(),
            typing: false,
            scroll: usize::MAX,
        }
    }

    fn needle(&self) -> String {
        self.filter.text().trim().to_lowercase()
    }

    /// The notes the filter keeps, in file order: those whose day or text
    /// holds the filter, ignoring case — the `--grep` of `fastf notes`,
    /// applied to the day as well, so `2026-11` keeps November.
    pub fn kept(&self) -> Vec<&crate::core::body::Note> {
        use crate::core::body::filter::text_contains;
        let Some(Ok(notes)) = &self.read else {
            return Vec::new();
        };
        let needle = self.needle();
        notes
            .iter()
            .filter(|note| {
                needle.is_empty()
                    || note.day().is_some_and(|day| text_contains(day, &needle))
                    || text_contains(&note.text, &needle)
            })
            .collect()
    }

    /// How many notes are shown, of how many — `None` until they are read.
    pub fn counts(&self) -> Option<(usize, usize)> {
        match &self.read {
            Some(Ok(notes)) => Some((self.kept().len(), notes.len())),
            _ => None,
        }
    }

    /// The lines drawn: each kept note under its day, its further lines
    /// indented past the day, or a sentence saying why there are none.
    pub fn lines(&self) -> Vec<String> {
        let notes = match &self.read {
            None => return vec![self.waiting.clone()],
            Some(Err(err)) => return vec![err.clone()],
            Some(Ok(notes)) => notes,
        };
        if notes.is_empty() {
            return vec!["(no notes yet)".to_string()];
        }
        let kept = self.kept();
        if kept.is_empty() {
            return vec![format!(
                "(no note holds '{}' — {} clears the filter)",
                self.filter.text().trim(),
                command::key_of(command::CommandId::Close)
            )];
        }
        kept.iter()
            .flat_map(|note| {
                let date = note.day().unwrap_or("");
                let mut lines = note.text.lines();
                let first = format!("{date:<10}  {}", lines.next().unwrap_or(""));
                std::iter::once(first)
                    .chain(lines.map(|line| format!("{:<10}  {line}", "")))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The filter, emptied; the view back at its newest note.
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.typing = false;
        self.scroll = usize::MAX;
    }
}

#[derive(Debug)]
pub enum Modal {
    Palette(PaletteState),
    Help {
        ctx: Context,
        scroll: usize,
    },
    Pick(PickState),
    /// The selected project's action menu.
    Actions(ActionsState),
    /// `b`: which bases the list shows.
    Bases(crate::tui::app::bases::BasesPanel),
    /// One base's verbs, each with its key.
    BaseMenu(crate::tui::app::bases::BaseMenu),
    /// A single-line prompt (rename, add a tag, the delete confirmation).
    TextPrompt(TextPrompt),
    /// The quick journal note: a few lines, Enter saves.
    Note(NoteState),

    /// A yes/no question; a bare `y`/`n` answers.
    Confirm(Confirm),
    /// A list where Space toggles and Enter confirms the picked set.
    MultiPick(MultiPick),
    /// A flow that builds something: create, apply, register, from-folder.
    Flow(Box<Flow>),
    /// A template being written.
    Builder(Box<Builder>),
    /// Every setting, the ID counter and maintenance.
    Settings(Box<SettingsState>),
    /// First run: where should projects live?
    Onboarding(Onboarding),
    /// How templates work, and a walkthrough that builds one.
    Guide(Box<GuideState>),
    Message {
        title: String,
        lines: Vec<String>,
        level: MessageLevel,
        scroll: usize,
    },
    /// `L`: messages, the journal, jobs and the log.
    Activity(Box<Activity>),
    /// `J`: one project's notes.
    Notes(Box<NotesView>),
}

impl Modal {
    pub fn message(title: impl Into<String>, body: impl Into<String>, level: MessageLevel) -> Self {
        Modal::Message {
            title: title.into(),
            lines: body.into().lines().map(str::to_string).collect(),
            level,
            scroll: 0,
        }
    }

    /// Which key context this modal answers in. A screen with a text field
    /// or a form open is `Modal` — the widget has the keys — and its own
    /// context only while a list has them.
    pub fn context(&self) -> Context {
        use crate::tui::app::studio::Open;
        match self {
            Modal::Palette(_) => Context::Palette,
            Modal::Actions(_) => Context::Actions,
            Modal::Bases(_) => Context::Bases,
            Modal::BaseMenu(_) => Context::BaseMenu,
            Modal::Builder(builder) if builder.pending.is_none() => match &builder.open {
                None => Context::Builder,
                Some(Open::Variables(list)) if list.editing.is_none() => Context::Builder,
                Some(Open::Files(list)) if list.editing.is_none() => Context::Builder,
                Some(_) => Context::Modal,
            },
            Modal::Settings(state) if state.editing.is_none() => Context::Settings,
            Modal::Guide(_) => Context::Guide,
            Modal::TextPrompt(_) | Modal::Note(_) | Modal::Onboarding(_) => Context::Prompt,
            // The filter line is a field with Enter under it.
            Modal::Notes(view) if view.typing => Context::Prompt,
            Modal::Pick(_) | Modal::MultiPick(_) => Context::Pick,
            _ => Context::Modal,
        }
    }
}

#[derive(Debug, Default)]
pub struct ModalStack(Vec<Modal>);

impl ModalStack {
    pub fn push(&mut self, modal: Modal) {
        self.0.push(modal);
    }

    pub fn pop(&mut self) -> Option<Modal> {
        self.0.pop()
    }

    pub fn top(&self) -> Option<&Modal> {
        self.0.last()
    }

    pub fn top_mut(&mut self) -> Option<&mut Modal> {
        self.0.last_mut()
    }

    /// Every dialog, the top last.
    pub fn iter(&self) -> impl Iterator<Item = &Modal> {
        self.0.iter()
    }

    /// Every dialog, the top last — for a fact that changed under one that
    /// is covered (the settings over the bases panel).
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Modal> {
        self.0.iter_mut()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl App {
    /// Everything printable is the query, exactly as in the palette; the rows
    /// and the way out are commands.
    pub(super) fn on_pick_key(&mut self, key: Key) -> Vec<Effect> {
        if key.typed().is_none()
            && let Some(id) = command::lookup(Context::Pick, key, self)
        {
            return self.run(id);
        }
        if let Some(Modal::Pick(pick)) = self.modals.top_mut()
            && pick.query.apply(&key)
        {
            pick.rank(&mut self.fuzzy);
        }
        Vec::new()
    }

    /// Move a picker's cursor, whichever kind it is.
    pub(super) fn step_pick(&mut self, delta: isize) -> Vec<Effect> {
        let area = self.area();
        match self.modals.top_mut() {
            Some(Modal::Pick(pick)) => {
                pick.step(delta);
                let lines = pick.detail_lines(layout::wide_pick_text_width(area));
                let rows = layout::pick_list_rows(area, pick.ranked.len(), pick.wide, lines);
                pick.clamp_viewport(rows);
            }
            // A multi-pick has no viewport of its own to keep — the box is
            // sized to its rows — so it is `step_top_modal`'s arm verbatim.
            Some(Modal::MultiPick(_)) => return self.step_top_modal(delta),
            _ => {}
        }
        Vec::new()
    }

    /// Take the row under a single picker's cursor and do what it was opened
    /// for.
    pub(super) fn choose_pick(&mut self) -> Vec<Effect> {
        let Some(Modal::Pick(pick)) = self.modals.pop() else {
            return Vec::new();
        };
        let Some(item) = pick.chosen().cloned() else {
            // A filter that matches nothing still closes the question, and
            // nothing went: it says so, as Cancel would.
            if let Then::InUse(choice) = pick.then {
                return self.nothing_went(&choice.after);
            }
            // A tag typed where no tag matches is the new tag: it goes the
            // way `New tag…` sends a typed name, so a refused name is
            // refused under its line with the text left to correct.
            if let Then::AddTag(targets) = pick.then {
                let typed = pick.query.text().trim().to_string();
                if !typed.is_empty() {
                    let mut prompt =
                        TextPrompt::new(validators::ADD_TAG_PROMPT, TextThen::AddTag(targets));
                    prompt.input = LineEdit::with_text(typed);
                    self.modals.push(Modal::TextPrompt(prompt));
                    return self.submit_text_prompt();
                }
            }
            return Vec::new();
        };
        match pick.then {
            Then::SortPick => {
                self.library.explicit_sort = Sort::from_label(&item.value);
                self.reordered()
            }
            Then::DeskOrder => {
                if let Some(order) = crate::core::desk::Order::parse(&item.value) {
                    self.desk.order = order;
                }
                self.reordered()
            }
            Then::TemplateFilter => self.set_template_filter(Some(item.value.clone())),
            // A tag filter is `tag:x` in the bar and nothing else — one
            // mechanism, so clearing it is the same Esc rung as clearing any
            // other query and the bar goes on reporting what is filtering the
            // list.
            Then::TagFilter => {
                self.search.input.set_text(format!("tag:{}", item.value));
                self.search.sync();
                let effects = self.after_query_change();
                self.pulse_selected();
                effects
            }
            Then::AddTag(targets) => {
                if item.value == crate::tui::app::actions::NEW_TAG {
                    self.modals.push(Modal::TextPrompt(TextPrompt::new(
                        validators::ADD_TAG_PROMPT,
                        TextThen::AddTag(targets.clone()),
                    )));
                    return Vec::new();
                }
                self.add_tag(item.value.clone(), &targets)
            }
            Then::MoveToBase(targets) => {
                let target = PathBuf::from(item.value.clone());
                let projects = self.still_here(&targets);
                if projects.is_empty() {
                    return self.gone_from_the_library();
                }
                self.ask_what_uses(
                    projects,
                    targets.batch,
                    crate::tui::app::in_use::After::Move(target),
                )
            }
            Then::InUse(choice) => self.on_in_use_choice(*choice, &item.value),
            Then::Attention => self.on_attention_pick(item.value.clone()),
            Then::AttentionAction(path) => {
                self.on_attention_action(path.clone(), item.value.clone())
            }
            Then::PaneVariable(slug) => {
                let Some(project) = self.library.selected().cloned() else {
                    return Vec::new();
                };
                // The picker was the edit; there is no line to keep open, so
                // the cursor's row is remembered for the pulse by the answer.
                self.pane_edit = Some(pane::PaneEdit::Line {
                    row: self.pane_cursor,
                    target: pane::EditTarget::Variable(slug.clone()),
                    input: crate::tui::widgets::input::LineEdit::with_text(item.value.clone()),
                    error: None,
                    pending: false,
                });
                self.send_pane_edit(Action::SetVariable {
                    project: Box::new(project),
                    slug,
                    value: item.value.clone(),
                })
            }
            Then::TodoOwner { ordinal, was } => {
                if item.value == crate::tui::app::pane_edit::NEW_OWNER {
                    return self.open_owner_prompt(ordinal, was);
                }
                let owner =
                    (item.value != crate::tui::app::pane_edit::NOBODY).then(|| item.value.clone());
                self.send_todo_owner(ordinal, was, owner)
            }
            Then::FormField(key) => {
                let Some(Modal::Flow(flow)) = self.modals.top_mut() else {
                    return Vec::new();
                };
                let Some(field) = flow.form.field_mut(&key) else {
                    return Vec::new();
                };
                if !field.select(&item.value) {
                    return Vec::new();
                }
                flow.form.selected = flow
                    .form
                    .fields
                    .iter()
                    .position(|field| field.key == key)
                    .unwrap_or(flow.form.selected);
                self.on_form_changed()
            }
        }
    }

    /// Help and a message: a pager. Enter and `?` close it too — `?` because
    /// the key that opened it should put it away, and it must not open a
    /// second help over the first.
    pub(super) fn on_scroll_modal_key(&mut self, key: Key) -> Vec<Effect> {
        match key.code {
            KeyCode::Enter | KeyCode::Char('?') if !key.ctrl => {
                self.modals.pop();
                Vec::new()
            }
            KeyCode::Char(' ') if !key.ctrl => self.scroll_top_modal(self.page_rows() as isize),
            _ => self.lookup_and_run(key),
        }
    }

    /// The notes view's keys. While the filter line is open everything
    /// printable is the filter, Enter and Esc are the prompt's (keep it,
    /// clear it), and the arrows and page keys scroll; otherwise it is a
    /// message, and `/` opens the line.
    pub(super) fn on_notes_key(&mut self, key: Key) -> Vec<Effect> {
        let typing = matches!(self.modals.top(), Some(Modal::Notes(view)) if view.typing);
        if !typing {
            return self.on_scroll_modal_key(key);
        }
        if key.typed().is_none()
            && let Some(id) = command::lookup(Context::Prompt, key, self)
        {
            return self.run(id);
        }
        // The arrows and the page keys still move the notes under the line,
        // as they move the library under the search bar: a one-line field
        // has no use for them, and narrowing is for looking through.
        match key {
            k if k == Key::plain(KeyCode::Up) => return self.scroll_top_modal(-1),
            k if k == Key::plain(KeyCode::Down) => return self.scroll_top_modal(1),
            k if k == Key::plain(KeyCode::PageUp) => {
                return self.scroll_top_modal(-(self.page_rows() as isize));
            }
            k if k == Key::plain(KeyCode::PageDown) => {
                return self.scroll_top_modal(self.page_rows() as isize);
            }
            _ => {}
        }
        if let Some(Modal::Notes(view)) = self.modals.top_mut()
            && view.filter.apply(&key)
        {
            // As it narrows, the newest of what is left stays in sight.
            view.scroll = usize::MAX;
        }
        Vec::new()
    }

    /// The guide's own keys.
    ///
    /// A reader owns its own left and right, which is why the guide has a
    /// `Context` to itself: `←` turns a page here and backs out of a dialog
    /// everywhere else, and both can be declared. Space is the pager's own key
    /// and stays here — `PageDown` cannot carry it, because Space is the mark
    /// on the list `PageDown` also answers on.
    pub(super) fn on_guide_key(&mut self, key: Key) -> Vec<Effect> {
        if key == Key::ch(' ') {
            return self.scroll_top_modal(self.page_rows() as isize);
        }
        self.lookup_and_run(key)
    }

    /// Turn a page of the guide. Forward from the last page leaves it: a
    /// reader who keeps pressing the same key reaches the end and is let go,
    /// rather than pressing it against the last page.
    pub(super) fn turn_guide(&mut self, delta: isize) -> Vec<Effect> {
        let last = matches!(self.modals.top(), Some(Modal::Guide(state)) if state.is_last());
        if delta > 0 && last {
            self.modals.pop();
            return Vec::new();
        }
        if let Some(Modal::Guide(state)) = self.modals.top_mut() {
            state.turn(delta);
        }
        Vec::new()
    }

    /// Scroll whatever dialog is on top by `delta` rows, clamped to its
    /// content. `isize::MIN` and `isize::MAX` are the ends.
    pub(super) fn scroll_top_modal(&mut self, delta: isize) -> Vec<Effect> {
        let area = self.area();
        let Some(top) = self.modals.top_mut() else {
            return Vec::new();
        };
        let (scroll, lines, rows) = match top {
            Modal::Help { ctx, scroll } => {
                let inner = layout::help_box(area);
                (
                    scroll,
                    command::help_line_count(
                        *ctx,
                        inner.width.saturating_sub(2) as usize,
                        &self.theme.glyphs,
                    ),
                    inner.height.saturating_sub(2) as usize,
                )
            }

            Modal::Guide(state) => {
                let box_ = layout::guide_box(area);
                (
                    &mut state.scroll,
                    crate::tui::view::modals::guide_rows(state.page, box_),
                    // The border, the footer and the key line: what
                    // `view::builder::frame_parts` takes off the top and the
                    // bottom before the body is drawn.
                    box_.height.saturating_sub(4) as usize,
                )
            }
            Modal::Message { lines, scroll, .. } => (
                scroll,
                // Wrapped rows, not entries — the paragraph wraps, and
                // `Modal::Help` above counts them the same way.
                crate::tui::view::modals::message_rows(
                    lines,
                    crate::tui::view::modals::message_text_width(area),
                ),
                layout::message_box(area).height.saturating_sub(2) as usize,
            ),
            Modal::Activity(activity) => {
                let rows = crate::tui::view::modals::message_rows(
                    activity.lines(),
                    crate::tui::view::modals::message_text_width(area),
                );
                (
                    activity.scroll_mut(),
                    rows,
                    crate::tui::view::modals::activity_body_rows(area),
                )
            }
            Modal::Notes(view) => {
                let rows = crate::tui::view::modals::message_rows(
                    &view.lines(),
                    crate::tui::view::modals::message_text_width(area),
                );
                (
                    &mut view.scroll,
                    rows,
                    crate::tui::view::modals::notes_body_rows(area, view.typing),
                )
            }
            _ => return Vec::new(),
        };
        let max = lines.saturating_sub(rows);
        // Clamped before it moves: a scroll parked past the end (the notes
        // view's "the newest note") moves a row with the first key, not
        // with whichever key brings it back under the limit.
        *scroll = (*scroll).min(max).saturating_add_signed(delta).min(max);
        Vec::new()
    }

    /// The arrows on whatever dialog is on top.
    pub(super) fn step_top_modal(&mut self, delta: isize) -> Vec<Effect> {
        if matches!(
            self.modals.top(),
            Some(Modal::Bases(_) | Modal::BaseMenu(_))
        ) {
            return self.step_bases(delta);
        }
        let area = self.area();
        let actions_len = crate::tui::app::actions::action_entries(self).len();
        match self.modals.top_mut() {
            Some(Modal::Actions(actions)) => {
                actions.step(actions_len, delta);
                actions.clamp_viewport(
                    actions_len,
                    layout::list_rows(layout::actions_box(area, actions_len), 0),
                );
                Vec::new()
            }
            Some(Modal::MultiPick(pick)) => {
                pick.selected =
                    crate::tui::widgets::nav::step(Some(pick.selected), pick.items.len(), delta)
                        .unwrap_or(0);
                Vec::new()
            }
            Some(Modal::Builder(builder)) => {
                match &mut builder.open {
                    None => builder.step(delta),
                    Some(Open::Variables(list)) => {
                        let count = builder.template.variables.len();
                        list.selected =
                            crate::tui::widgets::nav::step(Some(list.selected), count, delta)
                                .unwrap_or(0);
                    }
                    Some(Open::Files(list)) => {
                        let count = builder.template.files.len();
                        list.selected =
                            crate::tui::widgets::nav::step(Some(list.selected), count, delta)
                                .unwrap_or(0);
                    }
                    Some(_) => {}
                }
                Vec::new()
            }
            Some(Modal::Settings(state)) => {
                state.step(delta);
                state.clamp_viewport(layout::settings_rows(area));
                Vec::new()
            }
            Some(Modal::Activity(activity)) if activity.page == ActivityPage::Jobs => {
                activity.job_cursor = crate::tui::widgets::nav::step(
                    Some(activity.job_cursor),
                    activity.job_ids.len(),
                    delta,
                )
                .unwrap_or(0);
                // One row per job, so the cursor's row is its index; keep it
                // in view.
                let rows = crate::tui::view::modals::activity_body_rows(area);
                let scroll = &mut activity.scroll[ActivityPage::Jobs as usize];
                if activity.job_cursor < *scroll {
                    *scroll = activity.job_cursor;
                } else if rows > 0 && activity.job_cursor >= *scroll + rows {
                    *scroll = activity.job_cursor + 1 - rows;
                }
                Vec::new()
            }
            Some(Modal::Help { .. })
            | Some(Modal::Message { .. })
            | Some(Modal::Activity(_))
            | Some(Modal::Notes(_))
            | Some(Modal::Guide(_)) => self.scroll_top_modal(delta),
            _ => Vec::new(),
        }
    }

    /// A page, or the ends (`isize::MIN`/`isize::MAX`), on whatever dialog
    /// is on top.
    pub(super) fn page_top_modal(&mut self, delta: isize) -> Vec<Effect> {
        // `nav::step` stops at the ends, so a page and an end are a step.
        if matches!(
            self.modals.top(),
            Some(Modal::Bases(_) | Modal::BaseMenu(_))
        ) {
            return self.step_bases(delta);
        }
        let area = self.area();
        let actions_len = crate::tui::app::actions::action_entries(self).len();
        let jump = |selected: usize, len: usize| -> usize {
            crate::tui::widgets::nav::step(Some(selected), len, delta).unwrap_or(0)
        };
        match self.modals.top_mut() {
            Some(Modal::Actions(actions)) => {
                actions.selected = jump(actions.selected, actions_len);
                actions.clamp_viewport(
                    actions_len,
                    layout::list_rows(layout::actions_box(area, actions_len), 0),
                );
                Vec::new()
            }
            Some(Modal::MultiPick(pick)) => {
                pick.selected = jump(pick.selected, pick.items.len());
                Vec::new()
            }
            Some(Modal::Settings(state)) => {
                state.jump(delta);
                state.clamp_viewport(layout::settings_rows(area));
                Vec::new()
            }
            Some(Modal::Help { .. })
            | Some(Modal::Message { .. })
            | Some(Modal::Activity(_))
            | Some(Modal::Notes(_))
            | Some(Modal::Guide(_)) => self.scroll_top_modal(delta),
            _ => Vec::new(),
        }
    }

    /// Put the guide up, at `page`, and remember that it has been seen.
    ///
    /// Every door goes through here — the key, the palette and both automatic
    /// offers — so the flag is set wherever the guide is actually read, and a
    /// person who found it themselves is never offered it afterwards.
    pub(super) fn open_guide(&mut self, page: usize) -> Vec<Effect> {
        self.guide_seen = true;
        self.modals
            .push(Modal::Guide(Box::new(GuideState::at(page))));
        Vec::new()
    }

    /// The guide, offered once, the first time templates come up at all.
    ///
    /// It goes **on top of** whatever asked for it rather than instead of it,
    /// so Esc leaves the reader exactly where they were going — on the tab, or
    /// in the editor with an untouched template under the dialog.
    pub(super) fn offer_guide_once(&mut self) {
        if !self.guide_seen {
            self.open_guide(0);
        }
    }
}
