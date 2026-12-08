//! The list as the app keeps it: what discovery brings, what a change does to
//! the rows, and the selection and pane that follow.

use super::*;

impl App {
    /// Rows landed — a whole library, or one base's.
    pub(super) fn rows_arrived(&mut self) -> Vec<Effect> {
        self.recompute();
        let mut effects = self.refresh_templates();
        // A create or a register asked for its new project to be selected;
        // it exists only once discovery has seen it.
        if let Some(path) = self.select_when_found.clone()
            && (self.library.select_path(&path) || self.show_its_base_alone(&path))
        {
            self.select_when_found = None;
        }
        // The remembered row, as soon as the base that holds it answers.
        if let Some(id) = self.select_id_when_found.clone()
            && self.library.select_id(&id)
        {
            self.select_id_when_found = None;
        }
        effects.extend(self.after_rows_changed());
        effects
    }

    /// A discovery ended. The remembered row is looked for no longer: a
    /// later discovery is a reload, and the cursor is wherever the user has
    /// since put it. A change made meanwhile asks for one more.
    pub(super) fn discovery_over(&mut self) -> Vec<Effect> {
        self.select_id_when_found = None;
        if self.library.dirty {
            self.library.dirty = false;
            return vec![self.discover()];
        }
        Vec::new()
    }

    /// **One part of the summary** (`SummaryPart`), unless a later read's
    /// part is already in: a slow read answering after a newer one must not
    /// put an older template list or base list back.
    pub(super) fn install_summary_part(
        &mut self,
        generation: u64,
        part: SummaryPart,
    ) -> Vec<Effect> {
        let slot = part.slot();
        if generation < self.summary_seen[slot] {
            return Vec::new();
        }
        self.summary_seen[slot] = generation;
        self.summary_error = None;
        let summary = self.summary.get_or_insert_with(|| Summary {
            probing: true,
            ..Summary::default()
        });
        match part {
            SummaryPart::Local { templates, prefs } => {
                summary.templates = templates;
                summary.prefs = prefs;
                // A template written or deleted is a change to the templates
                // tab's list, whether or not that tab is the one on screen.
                self.refresh_templates()
            }
            SummaryPart::Bases {
                bases,
                projects,
                max_id,
                newest,
            } => {
                let spellings: Vec<(PathBuf, PathBuf)> = bases
                    .iter()
                    .map(|base| (base.path.clone(), base.configured.clone()))
                    .collect();
                // What may stay marked inactive: a base still configured, and
                // never the default — new projects land there, and one marked
                // before it became the default would hide every project made
                // from now on. A base dropped from the configuration is
                // forgotten, and comes back active if it is added again.
                let markable: Vec<PathBuf> = bases
                    .iter()
                    .filter(|base| !base.is_default)
                    .flat_map(|base| [base.configured.clone(), base.path.clone()])
                    .collect();
                summary.bases = bases;
                summary.projects = projects;
                summary.max_id = max_id;
                summary.newest = newest;
                summary.probing = false;
                self.library.learn_spellings(spellings);
                // The panel's rows are these bases: one removed under it —
                // the settings it opened, over it, changed the list — leaves
                // its cursor on the last that is left.
                let count = summary.bases.len();
                for modal in self.modals.iter_mut() {
                    if let Modal::Bases(panel) = modal {
                        panel.selected = panel.selected.min(count.saturating_sub(1));
                    }
                }
                let before = self.library.inactive.len();
                self.library
                    .inactive
                    .retain(|marked| markable.contains(marked));
                let unhid = self.library.inactive.len() != before;
                // With nothing left inactive the two views are one list, and
                // the one shown is the one that says nothing is left out.
                if self.library.inactive.is_empty() {
                    self.library.view = library::BasesView::Every;
                }
                if unhid || self.library.view_narrows() {
                    self.recompute();
                    return self.after_rows_changed();
                }
                Vec::new()
            }
            SummaryPart::Attention(attention) => {
                summary.attention = attention;
                self.maybe_finish_leftovers()
            }
        }
    }

    pub(super) fn discover(&mut self) -> Effect {
        self.next_generation += 1;
        self.library.inflight = Some(self.next_generation);
        Effect::Discover {
            generation: self.next_generation,
        }
    }

    pub(super) fn recompute(&mut self) {
        self.library.recompute(&self.search.query, &mut self.fuzzy);
    }

    /// After anything that changed which rows are shown.
    pub(super) fn after_rows_changed(&mut self) -> Vec<Effect> {
        // The desk's rows are the library's, grouped by assignee: rebuilt first,
        // so the selection the rest of this follows is the desk's.
        if self.screen == Screen::Desk {
            self.rebuild_desk();
        }
        // Long names can close the pane (`layout::regions`); the focus cannot
        // stay on a pane that is not drawn.
        if self.focus == Focus::Detail && !self.pane_present() {
            self.set_focus(Focus::Projects);
        }
        let rows = self.rows_on_screen();
        self.library.clamp_viewport(rows);
        if self.screen == Screen::Desk {
            self.desk.clamp_viewport(rows);
        }
        // Another project under the cursor starts the pane afresh; the same
        // one keeps its place, found again among rows that may have changed.
        if !self.sync_pane() {
            self.refind_pane();
        }

        let mut effects = self.selection_effects();
        if self.search.query.needs_metadata() {
            let missing = self.library.paths_without_meta();
            if !missing.is_empty() {
                effects.push(Effect::LoadMeta(missing));
            }
        }
        if self.desk_watching() {
            effects.extend(self.desk_read_effects());
        }
        effects
    }

    /// After the selection moved.
    pub(super) fn after_selection_change(&mut self) -> Vec<Effect> {
        let rows = self.rows_on_screen();
        self.library.clamp_viewport(rows);
        if !self.sync_pane() {
            self.refind_pane();
        }
        self.selection_effects()
    }

    /// Start the pane afresh when the selection is another project than the
    /// one its cursor, scroll, pulses and open edit belong to. Returns
    /// whether it did. An edit belongs to its project: moving off it leaves
    /// the row as it was.
    fn sync_pane(&mut self) -> bool {
        let now = self.library.selected().map(|p| p.path.clone());
        if now == self.pane_for {
            return false;
        }
        self.pane_for = now;
        if let Some(pane::PaneEdit::Line {
            target: pane::EditTarget::NewTodo { queued, .. },
            ..
        }) = &self.pane_edit
            && !queued.is_empty()
        {
            let unsent = queued.join(", ");
            self.warn(format!("not added: {unsent}"));
        }
        self.detail_scroll = 0;
        self.pane_cursor = 0;
        self.pane_anchor = None;
        self.pane_edit = None;
        self.pane_return = None;
        self.pane_pending = None;
        self.pane_seek = None;
        self.pane_pulses.clear();
        // Holds are one visit's: on the next, a todo ticked here is a done
        // todo like any other, in its fold.
        self.pane_held.clear();
        true
    }

    /// The window changed size. Everything that is measured moves with it —
    /// the table's viewport, the templates list's, the pane's wrapping — and
    /// nothing that was being done is lost: the pane's cursor and an open edit
    /// are found again by what they are on. The focus leaves the pane only if
    /// there is no pane left to be in.
    ///
    /// A resize to the size the app already has is nothing at all: one comes
    /// back from every `$EDITOR` note and every `fg`.
    pub(super) fn on_resize(&mut self, width: u16, height: u16) -> Vec<Effect> {
        if (width, height) == self.size {
            return Vec::new();
        }
        self.size = (width, height);
        if self.focus == Focus::Detail && !self.pane_present() {
            self.set_focus(Focus::Projects);
        }
        // Pulses are keyed by row index, and the rows are about to re-wrap.
        self.pane_pulses.clear();
        let rows = self.rows_on_screen();
        self.library.clamp_viewport(rows);
        if self.screen == Screen::Desk {
            self.desk.clamp_viewport(rows);
        }
        if self.screen == Screen::Templates {
            let rows = self.studio.rows(self.search.input.text());
            self.studio.clamp_viewport(&rows, self.template_rows());
            self.studio.scroll = self.studio.scroll.min(self.studio_scroll_max());
        }
        self.refind_pane();
        self.selection_effects()
    }

    /// Measure what is on screen, selected row first, and read the selected
    /// project's detail if the pane will show it.
    fn selection_effects(&self) -> Vec<Effect> {
        let mut effects = Vec::new();
        // The desk's rows are measured too: the walk's newest file is the
        // honest "quiet for", and it lands the way a size does.
        let wanted = if self.screen == Screen::Desk {
            self.desk.visible_paths(self.rows_on_screen())
        } else {
            self.library.visible_paths(self.rows_on_screen())
        };
        if !wanted.is_empty() {
            effects.push(Effect::RequestSizes(wanted));
        }
        if self.pane_live()
            && let Some(project) = self.library.selected()
        {
            effects.push(self.detail_effect(&project.path));
            // Who is working in it, the first time the pane shows it; the
            // runtime keeps the answer fresh once a second after that.
            if crate::core::holders::WORKING_KNOWN && !self.working.contains_key(&project.path) {
                effects.push(Effect::LoadWorking(vec![project.path.clone()]));
            }
        }
        effects
    }

    /// Read the project's detail, or — when one is cached — check it is
    /// still what is on disk: a stat, and a read only if the file changed. A
    /// cache that only a verb inside the app drops never shows a line added
    /// to `PROJECT_INFO.md` in an editor.
    pub(super) fn detail_effect(&self, path: &Path) -> Effect {
        match self.details.get(path) {
            Some(detail) => Effect::RefreshDetail {
                path: path.to_path_buf(),
                stamp: detail.stamp,
            },
            None => Effect::LoadDetail(path.to_path_buf()),
        }
    }

    pub(super) fn after_query_change(&mut self) -> Vec<Effect> {
        // On the templates tab the bar filters the template list, which is a
        // plain substring over a handful of slugs — no grammar, no metadata
        // reads, and the cursor kept on a row the query still keeps.
        if self.screen == Screen::Templates {
            let rows = self.studio.rows(self.search.input.text());
            self.studio.reselect(&rows);
            self.studio.clamp_viewport(&rows, self.template_rows());
            return self
                .studio
                .selected_slug()
                .filter(|slug| self.studio.shown.as_deref() != Some(slug.as_str()))
                .map(|slug| vec![Effect::LoadTemplateView { slug }])
                .unwrap_or_default();
        }
        if !self.search.sync() {
            return Vec::new();
        }
        // A query the grammar cannot mean anything by is said so while it is
        // being typed, not answered with an empty list.
        if let Some(problem) = self.search.query.diagnose() {
            self.warn(problem);
        } else if self.status.level == StatusLevel::Warn && self.status.expires_at.is_some() {
            self.status = Status::default();
        }
        // A query is a filter: the desk's card under the cursor goes where
        // the narrowed rows place it.
        self.desk.release();
        self.recompute();
        self.after_rows_changed()
    }

    /// Rebuild what is known about the templates and hand the tab its list.
    ///
    /// One call, so the tab takes exactly the cards built from the summary
    /// *and* the library's per-template counts: from the summary alone, a
    /// slug projects still name that no template answers to is missing.
    pub(super) fn refresh_templates(&mut self) -> Vec<Effect> {
        self.templates
            .rebuild(self.summary.as_ref(), self.library.per_template());
        let cards = self.templates.cards.clone();
        self.studio.install(cards)
    }

    pub(super) fn set_template_filter(&mut self, slug: Option<String>) -> Vec<Effect> {
        self.library.template_filter = slug;
        self.reordered()
    }

    pub(super) fn set_base_filter(&mut self, base: Option<PathBuf>) -> Vec<Effect> {
        self.library.base_filter = base;
        self.reordered()
    }

    /// Both row filters off. `F` is one key because they are one question —
    /// "why am I not seeing everything" — and answering half of it leaves the
    /// list still short with no hint which half is left.
    pub(super) fn clear_filters(&mut self) -> Vec<Effect> {
        self.library.template_filter = None;
        self.library.base_filter = None;
        // On the desk the group shown alone is a filter like the other two.
        if self.screen == Screen::Desk {
            self.desk.filter = None;
        }
        self.reordered()
    }

    /// After a sort or a filter changed the order of the rows. **Find my
    /// row:** the selection is kept by path, so the row you were on is
    /// somewhere else on the screen now, and it pulses so the eye finds
    /// where it went. Not in `after_rows_changed`, which discovery, the size
    /// reports and every search keystroke run through: those change what is
    /// on screen without anyone having asked for a reorder.
    pub(super) fn reordered(&mut self) -> Vec<Effect> {
        // The desk's card under the cursor goes where the new order or
        // filter places it, the cursor following it by path.
        self.desk.release();
        self.recompute();
        self.pulse_selected();
        self.after_rows_changed()
    }

    pub(super) fn pulse_selected(&mut self) {
        if let Some(project) = self.library.selected() {
            self.pulses.start(project.path.clone(), self.elapsed_ms);
        }
    }

    /// What a finished verb does to the list, without the worker that finished
    /// it. Public because it is the one step a test about the *list* wants to
    /// drive — and **not** behind `cfg(debug_assertions)`: the suites are
    /// separate crates, so a seam hidden that way is missing from
    /// `cargo test --release`, which is a gate.
    pub fn apply_change(&mut self, change: ListChange) -> Vec<Effect> {
        let mut effects = Vec::new();
        match change {
            ListChange::Patched {
                project,
                was,
                stale,
            } => {
                // **What changed, said on the row it changed.** A batch tags
                // ten rows and the cursor is on one of them; without this the
                // frame after is identical to the frame before except for ten
                // cells nobody was looking at.
                self.pulses.start(project.path.clone(), self.elapsed_ms);
                // A rename: the desk's cursor stays on the card at its new
                // path rather than falling to its neighbour.
                if was != project.path {
                    self.desk.renamed(&was, &project);
                }
                if !self.library.patch(&was, *project) {
                    effects.push(self.discover());
                }
                for path in &stale {
                    self.library.sizes.remove(path);
                    self.details.remove(path);
                }
                self.rescanning.extend(stale.iter().cloned());
                effects.push(Effect::ForgetSizes(stale));
            }
            ListChange::Removed { path } => {
                self.library.remove(&path);
                self.details.remove(&path);
                self.rescanning.remove(&path);
                self.working.remove(&path);
                effects.push(Effect::ForgetSizes(vec![path]));
            }
            // Nothing on the row changed, so nothing on the row lights up
            // and the cursor stays where it is. The pane keeps what it shows
            // until the re-read lands — dropping the detail first would put a
            // `reading…` frame between the keypress and the answer — and the
            // pane's own pulse says what landed.
            ListChange::DetailOnly { path } => {
                if self.pane_live() && self.library.selected().is_some_and(|p| p.path == path) {
                    effects.push(Effect::LoadDetail(path));
                } else if self.desk_watching() {
                    // The desk's card is the record: read it again rather
                    // than drop it, or the card would go back to `reading`.
                    self.desk.pending.insert(path.clone());
                    effects.push(Effect::LoadDetails(vec![path]));
                } else {
                    self.details.remove(&path);
                }
                return effects;
            }
            ListChange::Reload => {
                effects.push(self.discover());
                effects.push(Effect::LoadSummary);
            }
            ListChange::SummaryOnly => effects.push(Effect::LoadSummary),
            ListChange::None => {}
        }
        self.recompute();
        effects.extend(self.refresh_templates());
        effects.extend(self.after_rows_changed());
        effects
    }
}
