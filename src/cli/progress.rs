//! The command line's side of a long job: a live line naming the step and its
//! count, with a line of record for every step as it finishes.
//!
//! `move`, `copy-to`, `delete` and `reconcile` all follow their job through a
//! [`Printer`] (`cli::jobs`), so a step is worded the same by each
//! ([`JobPhase::as_str`], [`JobPhase::past`]) and the same as the app says it.

use colored::Colorize;
use std::io::{IsTerminal, Write};

use crate::core::assets::{FinishedStep, JobPhase, Progress, count_text};
use crate::core::jobs::JobKind;

/// What the command line shows of a job's progress: a line of record for
/// every step as it finishes, and a live line for the one under way — which
/// only a terminal gets. Fed snapshots, however they arrive: from the worker's
/// state file, a few times a second.
pub(crate) struct Printer {
    live: bool,
    printed: usize,
    drew: bool,
    /// A stall has been said, on a line of its own, since the job last moved.
    stall_said: bool,
    /// The item the finished steps counted belong to.
    item: (usize, String),
}

impl Printer {
    pub(crate) fn new() -> Self {
        Self {
            live: std::io::stdout().is_terminal(),
            printed: 0,
            drew: false,
            stall_said: false,
            item: (0, String::new()),
        }
    }

    pub(crate) fn show(&mut self, kind: Option<JobKind>, snapshot: &Progress) {
        let item = (snapshot.item, snapshot.item_label.clone());
        if item != self.item {
            // A new item starts its steps over. A move that is one item
            // keeps the steps it finished when it turns to removing the old
            // copy, and only its label changes: what was printed stays printed.
            if item.0 != self.item.0 || snapshot.finished.len() < self.printed {
                self.printed = 0;
            }
            self.item = item;
            if snapshot.items > 1 || !snapshot.item_label.is_empty() && snapshot.item > 0 {
                self.clear();
                println!(
                    "  {} {}",
                    snapshot.item_text().dimmed(),
                    snapshot.item_label.bold()
                );
            }
        }
        if snapshot.finished.len() > self.printed {
            self.clear();
            for step in &snapshot.finished[self.printed..] {
                println!("  {} {}", "✓".green(), finished_line(kind, step));
            }
            self.printed = snapshot.finished.len();
        }
        if self.live
            && !matches!(snapshot.phase, JobPhase::Starting | JobPhase::Done)
            && snapshot.status == crate::core::assets::JobStatus::Running
        {
            draw(kind, snapshot);
            self.drew = true;
        } else if !self.live {
            // No live line to put it on: a stall is a line of record, once.
            match snapshot.stall_text() {
                Some(stall) if !self.stall_said => {
                    println!("  {stall}");
                    self.stall_said = true;
                }
                None => self.stall_said = false,
                Some(_) => {}
            }
        }
    }

    /// Say something on a line of its own, above the live line.
    pub(crate) fn say(&mut self, text: &str) {
        self.clear();
        println!("{text}");
    }

    pub(crate) fn clear(&mut self) {
        clear_line(self.live && self.drew);
        self.drew = false;
    }
}

fn clear_line(drew: bool) {
    if drew {
        print!("\r\x1b[K");
        let _ = std::io::stdout().flush();
    }
}

/// What a step is called in this job. A delete removes the project's own
/// folder, so "the old copy", which a move leaves behind, is not what it
/// removes.
fn phase_text(kind: Option<JobKind>, phase: JobPhase, past: bool) -> &'static str {
    match (kind, phase, past) {
        (Some(JobKind::Delete), JobPhase::Removing, true) => "removed the folder",
        (Some(JobKind::Delete), JobPhase::Removing, false) => "removing the folder",
        (_, _, true) => phase.past(),
        (_, _, false) => phase.as_str(),
    }
}

/// `scanned 1473 entries`.
pub(crate) fn finished_line(kind: Option<JobKind>, step: &FinishedStep) -> String {
    let count = count_text(step.phase, step.count, 0);
    let said = phase_text(kind, step.phase, true);
    if count.is_empty() {
        said.to_string()
    } else {
        format!("{said} {count}")
    }
}

/// The live line: which item, the step, its count, and bytes while copying.
///
/// One carriage-returned line, single and ANSI-free for the same reason
/// `tui::rows::clamp_label` exists — the legacy Windows console miscounts
/// wrapped rows and leaves ghosted characters behind when a redraw spans more
/// than one — and never wider than `tui::rows::print_columns`, which keeps
/// clear of the last column for the same console.
pub(crate) fn draw(kind: Option<JobKind>, p: &Progress) {
    let line = format!("  {}", live_line(kind, p));
    let clamped = crate::tui::view::fit(&line, crate::tui::rows::print_columns(), "…");
    print!("\r{clamped}\x1b[K");
    let _ = std::io::stdout().flush();
}

/// What the live line says, without its indent.
pub(crate) fn live_line(kind: Option<JobKind>, p: &Progress) -> String {
    let mut line = String::new();
    let item = p.item_text();
    if !item.is_empty() {
        line.push_str(&item);
        if !p.item_label.is_empty() {
            line.push_str(&format!(" {}", p.item_label));
        }
        line.push_str(": ");
    }
    line.push_str(phase_text(kind, p.phase, false));
    let count = p.count_text();
    if !count.is_empty() {
        line.push_str(&format!("  {count}"));
    }
    if p.phase == JobPhase::Copying && p.total_bytes > 0 {
        line.push_str(&format!(
            "  {} of {}",
            crate::util::human_bytes::human_bytes(p.copied_bytes),
            crate::util::human_bytes::human_bytes(p.total_bytes)
        ));
    }
    if let Some(stall) = p.stall_text() {
        line.push_str(&format!("  — {stall}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_line_names_the_item_the_step_and_its_count() {
        let mut p = Progress::new(&[]);
        p.phase = JobPhase::Removing;
        p.step_done = 312;
        p.step_total = 1473;
        assert_eq!(
            live_line(Some(JobKind::Move), &p),
            "removing the old copy  312 of 1473 entries"
        );
        p.item = 1;
        p.items = 2;
        p.item_label = "Lullaby".to_string();
        assert_eq!(
            live_line(Some(JobKind::Move), &p),
            "1 of 2 Lullaby: removing the old copy  312 of 1473 entries"
        );
    }

    #[test]
    fn a_finished_step_says_what_it_did() {
        assert_eq!(
            finished_line(
                Some(JobKind::Move),
                &FinishedStep {
                    phase: JobPhase::Scanning,
                    count: 1473
                }
            ),
            "scanned 1473 entries"
        );
        assert_eq!(
            finished_line(
                None,
                &FinishedStep {
                    phase: JobPhase::Publishing,
                    count: 1
                }
            ),
            "published PROJECT_INFO.md"
        );
    }

    /// A delete removes the folder itself: "the old copy" is what a move
    /// leaves behind, and what a reconcile clears.
    #[test]
    fn a_delete_does_not_say_it_removed_an_old_copy() {
        let step = FinishedStep {
            phase: JobPhase::Removing,
            count: 4,
        };
        assert_eq!(
            finished_line(Some(JobKind::Delete), &step),
            "removed the folder 4 entries"
        );
        assert_eq!(
            finished_line(Some(JobKind::Move), &step),
            "removed the old copy 4 entries"
        );
        let mut p = Progress::new(&[]);
        p.phase = JobPhase::Removing;
        p.step_done = 1;
        p.step_total = 4;
        assert_eq!(
            live_line(Some(JobKind::Delete), &p),
            "removing the folder  1 of 4 entries"
        );
    }
}
