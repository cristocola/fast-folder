//! Moving a project into another base.
//!
//! Its own module, next to `transactions`, because it depends on a different
//! world from the rest of the library: staged copies, manifests, retries,
//! failpoints and a progress handle. `library::move_project*` delegates here.
//!
//! **The invariant, restated because it is the whole point: the source is never
//! removed until the destination is fully copied and verified** — and then it
//! leaves the library in one step, renamed aside or, on a cloud mount, its
//! `PROJECT_INFO.md` removed first, never by being deleted where it stands
//! (`move_cleanup`).

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::core::assets::{JobPhase, Progress};
use crate::core::config::Config;
use crate::core::holders::{self, Folder, Guard, Holders, Verb};
use crate::core::library::{
    Project, cache_remove, cache_upsert, project_from_meta, revalidate_project,
    revalidate_recorded_project, to_forward_slashes,
};
use crate::core::move_cleanup::{self, Cleanup, SourceFate};
use crate::core::progress::Ticker;
use crate::core::project_info;
use crate::core::transactions::{self, MoveManifest, MovePhase, MoveTransaction, Operation};

/// What became of the original once the destination was published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceOutcome {
    /// Gone: renamed on the same filesystem, or retired and removed.
    Removed,
    /// Out of the library in one step — the move is done — and its old
    /// copy at `path` is being removed, as housekeeping after the data lock
    /// is released. What a move says the moment it is done; the removal's
    /// own outcome replaces it ([`finish_housekeeping`]).
    SetAside { path: PathBuf },
    /// Out of the library — the project is the moved copy — but its old copy
    /// at `path` could not be removed yet. When `redundant`, everything in it
    /// is in the moved copy too and `fastf reconcile` removes it; otherwise
    /// what is left differs from the moved copy, and stays with the move's
    /// record until the user decides.
    Leftover {
        path: PathBuf,
        reason: String,
        redundant: bool,
    },
    /// Still at its path, whole: nothing in it was removed. `fastf reconcile`
    /// finishes the move once the reason is gone.
    KeptWhole { reason: String },
    /// Whether it left could not be told; `fastf reconcile` settles it.
    Unknown { reason: String },
}

impl SourceOutcome {
    /// What a cleanup's fate means for the original. A record that could not
    /// be cleared is a warning of its own, not a fact about the original.
    pub(crate) fn from_fate(fate: SourceFate) -> Self {
        match fate {
            SourceFate::Removed { record_kept } => {
                if let Some(reason) = record_kept {
                    crate::util::diag::warn(format!(
                        "the move is complete, but its record could not be cleared \
                         ({reason}); `fastf reconcile` clears it"
                    ));
                }
                SourceOutcome::Removed
            }
            SourceFate::Leftover {
                path,
                reason,
                redundant,
            } => SourceOutcome::Leftover {
                path,
                reason,
                redundant,
            },
            SourceFate::KeptWhole { reason } => SourceOutcome::KeptWhole { reason },
            SourceFate::Unknown { reason } => SourceOutcome::Unknown { reason },
            // Removed; the record only waits out the settle.
            SourceFate::Settling => SourceOutcome::Removed,
        }
    }

    /// What to tell the user about the original, when there is anything to
    /// tell. The command line and the app both say it this way.
    pub fn warning(&self, original: &Path) -> Option<String> {
        let shown = |path: &Path| crate::util::paths::display_path(path);
        match self {
            Self::Removed | Self::SetAside { .. } => None,
            Self::Leftover {
                path,
                reason,
                redundant: true,
            } => Some(format!(
                "the original is out of the library, but its old copy at {} is not \
                 removed yet ({reason}). Everything in it is in the moved copy; \
                 `fastf reconcile` removes it.",
                shown(path)
            )),
            Self::Leftover {
                path,
                reason,
                redundant: false,
            } => Some(format!(
                "the original is out of the library; what is left of it at {} differs \
                 from the moved copy, so fastf keeps it, with the move's record, until \
                 you decide: {reason}",
                shown(path)
            )),
            Self::KeptWhole { reason } => Some(format!(
                "the original at {} is still there, whole, and fastf removed nothing: \
                 {reason}. `fastf reconcile` finishes the move once that is resolved; \
                 until then both copies are listed.",
                shown(original)
            )),
            Self::Unknown { reason } => Some(format!(
                "fastf could not tell whether the original at {} was set aside \
                 ({reason}); nothing was removed. Run `fastf reconcile` to settle it.",
                shown(original)
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MoveOutcome {
    pub project: Project,
    /// What became of the original.
    pub source: SourceOutcome,
    /// Whether the move copied. `false` is the same-filesystem rename, which
    /// is instant however large the folder is; `true` staged, verified and
    /// published. The caller has to say which, because a move that finishes
    /// before a frame can be drawn is indistinguishable from one that did
    /// nothing — and the folder may be two hundred gigabytes.
    pub staged: bool,
    /// What was copied, when it staged: files and bytes.
    pub copied: Option<(usize, u64)>,
    /// Links carried as links, when it staged.
    pub links: usize,
    /// What a person should know about the moved project: links whose
    /// meaning the new place may change (`MoveManifest::link_notes`), and
    /// what used the old folder (`core::holders`) — a shell's prompt, or
    /// whatever a forced move went past.
    pub notes: Vec<String>,
}

impl MoveOutcome {
    /// Whether the move left work for `fastf reconcile`.
    pub fn cleanup_pending(&self) -> bool {
        !matches!(
            self.source,
            SourceOutcome::Removed | SourceOutcome::SetAside { .. }
        )
    }
}

/// Move a project folder into another base directory, keeping its folder name.
///
/// The compatibility shape, kept for library callers: it holds the
/// coarse data lock, revalidates the recorded source base and identity beneath
/// it, and runs with throwaway progress/cancel handles. Applications use
/// [`move_project_with_outcome`] (`operations::move_project`) or, as a job,
/// [`move_project_in_parts`], each with a [`Guard`], and each revalidating the
/// target against freshly loaded configuration. **It asks nothing about what
/// uses the folder** (`Guard::off`): the tests drive it, and no surface
/// reaches it.
///
/// **Safety invariant: the source is never removed until the destination is
/// fully copied AND verified.** Same-filesystem moves take an instant, atomic
/// `fs::rename`. Cross-filesystem / network moves keep a record below the
/// target base, copy to the final path with `PROJECT_INFO.md` last, settle
/// the copy against the original and verify exact path/type/size topology,
/// publish by writing that one file, and only then retire the source.
pub fn move_project(project: &Project, new_base: &Path) -> Result<Project> {
    let progress = Mutex::new(Progress::new(&[]));
    let cancel = AtomicBool::new(false);
    let (outcome, housekeeping) = {
        let _data_lock = crate::util::lockfile::DataLock::acquire()?;
        let revalidated = revalidate_recorded_project(project)?;
        let folder = Folder::at(&revalidated.path, &revalidated.id);
        move_project_unlocked_in_parts(
            &revalidated,
            new_base,
            &folder,
            &Guard::off(),
            &progress,
            &cancel,
        )?
    };
    let outcome = finish_housekeeping(outcome, housekeeping, Ticker::none());
    report_cleanup_pending(&outcome, &project.path);
    Ok(outcome.project)
}

/// The compatibility shape of [`move_project_with_outcome`], asking nothing
/// about what uses the folder (`Guard::off`), like [`move_project`]: the
/// tests and library callers drive it, and no surface reaches it.
pub fn move_project_configured_with_outcome(
    project: &Project,
    new_base: &Path,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<MoveOutcome> {
    move_project_with_outcome(project, new_base, &Guard::off(), progress, cancel)
}

/// Application move entry point (`operations::move_project`). It reloads
/// configuration under the coarse mutation lock, revalidates both source and
/// target against that fresh snapshot before touching either path, and asks
/// what uses the folder first, as `guard` says. Removing the old copy runs
/// after the lock is released ([`move_project_in_parts`],
/// [`finish_housekeeping`]), and the progress is settled at the end.
pub fn move_project_with_outcome(
    project: &Project,
    new_base: &Path,
    guard: &Guard,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<MoveOutcome> {
    let result = move_project_in_parts(project, new_base, guard, progress, cancel).map(
        |(outcome, housekeeping)| {
            finish_housekeeping(
                outcome,
                housekeeping,
                Ticker::new(progress, cancel).uncancellable(),
            )
        },
    );
    crate::core::progress::settle(progress, cancel, &result);
    result
}

/// The move, under the data lock, up to the moment it is done — the moved
/// copy published, the original set aside, the books kept — and what is left
/// after it: removing the old copy, which needs no lock and may take ten
/// minutes on a cloud mount. **The lock is released when this returns**, so
/// every other fastf can get on while the old copy goes. A job keeps the
/// housekeeping's operation among its own, so no reconcile touches it while
/// the job is alive; a job killed part of the way leaves a hidden, redundant
/// copy the next reconcile finishes.
///
/// The progress is not settled here: the caller does that, after the
/// housekeeping, or when it hands it on.
///
/// **What uses the folder is asked first, under the lock** (`guard`), and
/// refuses the move before anything changes unless the guard goes past it.
pub fn move_project_in_parts(
    project: &Project,
    new_base: &Path,
    guard: &Guard,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
    let ticker = Ticker::new(progress, cancel);
    ticker.subject(format!(
        "move {} {} to {}",
        project.id,
        project.name,
        crate::util::paths::display_path(new_base)
    ));
    let _data_lock = crate::util::lockfile::DataLock::acquire_then(|| {
        ticker.phase(JobPhase::Waiting, 0);
    })?;
    ticker.update(|state| state.holds_lock = true);
    let moved = (|| {
        let cfg = Config::load()?;
        let project = revalidate_project(&cfg, project)?;
        // A base whose drive is away is left out of the answering ones; say
        // that rather than that it is not configured.
        crate::util::paths::require_answer(new_base)?;
        crate::util::paths::require_drive(new_base)?;
        let wanted = crate::util::paths::canonical_in_time(new_base).with_context(|| {
            format!(
                "resolving target base {}",
                crate::util::paths::display_path(new_base)
            )
        })?;
        let target = cfg
            .answering_bases()
            .into_iter()
            .filter_map(|base| crate::util::paths::canonical(&base).ok())
            .find(|base| *base == wanted)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "'{}' is not a currently configured base",
                    crate::util::paths::display_path(new_base)
                )
            })?;
        let folder = if guard.look {
            Folder::of(&cfg, &project)
        } else {
            Folder::at(&project.path, &project.id)
        };
        move_project_unlocked_in_parts(&project, &target, &folder, guard, progress, cancel)
    })();
    ticker.update(|state| state.holds_lock = false);
    moved
}

/// Remove the old copy a move set aside, if it left one, and say what became
/// of the original.
pub fn finish_housekeeping(
    mut outcome: MoveOutcome,
    housekeeping: Option<move_cleanup::Housekeeping>,
    ticker: Ticker,
) -> MoveOutcome {
    if let Some(housekeeping) = housekeeping {
        outcome.source = SourceOutcome::from_fate(housekeeping.run(ticker));
    }
    outcome
}

/// Exercise the private copy transaction even when the test's two bases share
/// a filesystem. This is intentionally absent from release builds; production
/// always lets the OS rename first and stages only after `EXDEV`.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn move_project_staged_for_test(project: &Project, new_base: &Path) -> Result<MoveOutcome> {
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let cfg = Config::load()?;
    let project = revalidate_project(&cfg, project)?;
    let wanted = crate::util::paths::canonical_in_time(new_base).with_context(|| {
        format!(
            "resolving target base {}",
            crate::util::paths::display_path(new_base)
        )
    })?;
    let target = cfg
        .answering_bases()
        .into_iter()
        .filter_map(|base| crate::util::paths::canonical(&base).ok())
        .find(|base| *base == wanted)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "'{}' is not a configured base",
                crate::util::paths::display_path(new_base)
            )
        })?;
    let old_base = crate::util::paths::canonical(&project.base).with_context(|| {
        format!(
            "resolving source base {}",
            crate::util::paths::display_path(&project.base)
        )
    })?;
    if target == old_base {
        anyhow::bail!("move target is the source base");
    }
    let folder = project
        .path
        .file_name()
        .map(PathBuf::from)
        .context("move source has no folder name")?;
    let new_path = target.join(&folder);
    transactions::clear_target(&new_path)?;
    let progress = Mutex::new(Progress::new(&[]));
    let cancel = AtomicBool::new(false);
    staged_copy_verify_commit(&project, &target, &new_path, &progress, &cancel)
}

fn move_project_unlocked_in_parts(
    project: &Project,
    new_base: &Path,
    asked: &Folder,
    guard: &Guard,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
    crate::util::paths::require_real_directory(new_base, "target base")?;
    let new_base = crate::util::paths::canonical(new_base).with_context(|| {
        format!(
            "resolving target base {}",
            crate::util::paths::display_path(new_base)
        )
    })?;
    let old_base = crate::util::paths::canonical(&project.base).with_context(|| {
        format!(
            "resolving source base {}",
            crate::util::paths::display_path(&project.base)
        )
    })?;
    if new_base == old_base {
        anyhow::bail!(
            "'{}' is already in base {}",
            project.name,
            crate::util::paths::display_path(&new_base)
        );
    }

    let folder_os = project.path.file_name().ok_or_else(|| {
        anyhow::anyhow!(
            "project path has no folder name: {}",
            crate::util::paths::display_path(&project.path)
        )
    })?;
    let folder = PathBuf::from(folder_os);
    let new_path = new_base.join(&folder);
    // What uses the folder, before anything changes — the rename on one
    // filesystem included: a program working in the folder follows a
    // rename, but a service, a container or a script that names the path
    // does not, and makes the old folder again empty. The staged path and a
    // resumed one take this answer rather than asking again.
    let in_use = if holders::BEFORE_THE_RENAME && guard.look {
        Ticker::new(progress, cancel).phase(JobPhase::Asking, 0);
        Some(holders::check(asked, Verb::Move, guard)?)
    } else {
        None
    };
    let in_use = in_use.as_ref();
    // A cancel that came while that look ran is read here, before anything
    // changes: the next step on one filesystem is the rename, which no
    // cancel can undo. The look itself is never cut short.
    if cancel.load(Ordering::Relaxed) {
        anyhow::bail!("move of '{}' cancelled", project.name);
    }
    // The same move, paused before its publish: it goes on from its copy.
    if let Some(transaction) = paused_move(project, &new_base) {
        let found = ask_before_resuming(asked, guard, in_use)?;
        return resume_in_parts(
            project,
            &new_base,
            &new_path,
            transaction,
            Asked {
                in_use: Some(&found),
                folder: asked,
                guard,
            },
            progress,
            cancel,
        );
    }
    transactions::clear_target(&new_path)?;
    let asked = Asked {
        in_use,
        folder: asked,
        guard,
    };

    // Fast path: same-filesystem rename is atomic and instant — no staging,
    // no verification needed (there is no window in which data is half-there).
    // It also preserves links perfectly, because nothing is copied, so the
    // scan's refusals (a link it cannot carry, a special entry) deliberately
    // apply only to the staged fallback.
    // Deliberately NOT `fs_retry::rename`: this call is *expected* to fail on a
    // cross-device move, and that failure is the signal to take the staged path.
    // Retrying would add the full backoff to every cross-drive move for nothing.
    //
    // `FASTF_FAULT=move:force-staged` skips the rename entirely: the staged
    // path is what a test is about, and a same-volume rename would succeed and
    // never reach it. The arm is a decision, not a failure to propagate, which
    // is why the engine asks `is_armed` rather than letting `check` trip.
    let rename_notes = in_use
        .map(|found| found.notes(Verb::Move))
        .unwrap_or_default();
    let outcome = if crate::util::faults::is_armed("move:force-staged") {
        staged_copy_verify_commit_in_parts(project, &new_base, &new_path, asked, progress, cancel)?
    } else {
        match fs::rename(&project.path, &new_path) {
            Ok(()) => {
                let moved = finish_move_bookkeeping(project, &old_base, &new_base, &new_path);
                (
                    MoveOutcome {
                        project: moved,
                        source: SourceOutcome::Removed,
                        staged: false,
                        copied: None,
                        links: 0,
                        notes: rename_notes,
                    },
                    None,
                )
            }
            Err(error) if is_cross_device_error(&error) => {
                return staged_copy_verify_commit_in_parts(
                    project, &new_base, &new_path, asked, progress, cancel,
                );
            }
            Err(error) => {
                // Windows refuses a folder with anything in it open, and
                // says only "access is denied": say who. The sentence is
                // the error, so nothing explains it as a permission.
                if let Some(held) = holders::held_on_windows(&project.path) {
                    anyhow::bail!("{held}");
                }
                return Err(error).with_context(|| {
                    format!(
                        "renaming project {} to {}",
                        crate::util::paths::display_path(&project.path),
                        crate::util::paths::display_path(&new_path)
                    )
                });
            }
        }
    };
    Ok(outcome)
}

pub(crate) fn is_cross_device_error(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(libc::EXDEV)
    }
    #[cfg(windows)]
    {
        // ERROR_NOT_SAME_DEVICE
        error.raw_os_error() == Some(17)
    }
    #[cfg(not(any(unix, windows)))]
    {
        error.kind() == std::io::ErrorKind::CrossesDevices
    }
}

/// The compatibility shape returns only the project, so this is the one place
/// a move says what became of its source through `diag` rather than its
/// outcome.
fn report_cleanup_pending(outcome: &MoveOutcome, source: &Path) {
    match &outcome.source {
        SourceOutcome::Removed | SourceOutcome::SetAside { .. } => {}
        SourceOutcome::Leftover { path, reason, .. } => crate::util::diag::warn(format!(
            "moved to {}; the original's retired copy at {} is not removed yet ({reason})",
            crate::util::paths::display_path(&outcome.project.path),
            crate::util::paths::display_path(path)
        )),
        SourceOutcome::KeptWhole { reason } | SourceOutcome::Unknown { reason } => {
            crate::util::diag::warn(format!(
                "moved to {}, but the original at {} is still there ({reason})",
                crate::util::paths::display_path(&outcome.project.path),
                crate::util::paths::display_path(source)
            ))
        }
    }
}

/// The steps a staged move passes through, in order.
pub const MOVE_STEPS: &[JobPhase] = &[
    JobPhase::Scanning,
    JobPhase::Probing,
    JobPhase::Copying,
    JobPhase::Verifying,
    JobPhase::Publishing,
    JobPhase::SettingAside,
    JobPhase::Checking,
    JobPhase::Removing,
    JobPhase::Clearing,
];

/// What a move asked about its folder before it staged, and how to ask when
/// it did not ([`holders::check`]).
#[derive(Clone, Copy)]
pub(crate) struct Asked<'a> {
    /// The answer asked before the rename; `None` where nothing was asked
    /// then, and the staged path asks after its scan.
    pub(crate) in_use: Option<&'a Holders>,
    pub(crate) folder: &'a Folder,
    pub(crate) guard: &'a Guard,
}

/// The whole staged move in one call, for the tests and the test-only entry
/// point that force the staged path. It asks what uses the folder after its
/// scan, as this process.
#[cfg(any(test, debug_assertions))]
pub(crate) fn staged_copy_verify_commit(
    project: &Project,
    new_base: &Path,
    new_path: &Path,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<MoveOutcome> {
    let folder = Folder::at(&project.path, &project.id);
    let guard = Guard::here(false);
    let asked = Asked {
        in_use: None,
        folder: &folder,
        guard: &guard,
    };
    let (outcome, housekeeping) =
        staged_copy_verify_commit_in_parts(project, new_base, new_path, asked, progress, cancel)?;
    Ok(finish_housekeeping(
        outcome,
        housekeeping,
        Ticker::new(progress, cancel).uncancellable(),
    ))
}

/// [`staged_copy_verify_commit`] up to the original being set aside; the
/// old copy's removal is handed back.
pub(crate) fn staged_copy_verify_commit_in_parts(
    project: &Project,
    new_base: &Path,
    new_path: &Path,
    asked: Asked<'_>,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
    let ticker = Ticker::new(progress, cancel);
    ticker.plan(MOVE_STEPS);
    let old_base = crate::util::paths::canonical(&project.base).with_context(|| {
        format!(
            "resolving source base {}",
            crate::util::paths::display_path(&project.base)
        )
    })?;
    let folder = project
        .path
        .file_name()
        .map(PathBuf::from)
        .context("move source has no folder name")?;
    crate::util::faults::check("move:before-marker-write")?;
    let transaction = MoveTransaction::begin(
        &old_base,
        &folder,
        new_base,
        &folder,
        &project.id,
        Operation::Move,
    )?;
    staged_in_parts(
        project,
        new_base,
        new_path,
        transaction,
        false,
        asked,
        progress,
        cancel,
    )
}

/// A move that stopped before its publish because a mount did not answer for
/// longer than fastf waits ([`crate::util::fs_retry::MOUNT_WAIT`]): its record
/// and the copy made so far are kept, and the move goes on from there when it
/// is run again, or by `fastf reconcile` once the mount is back. Not a
/// failure, and not done.
#[derive(Debug)]
pub struct Paused(pub String);

impl std::fmt::Display for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Paused {}

/// A paused move of `project` into `new_base`, if one is waiting there
/// ([`Paused`]).
pub(crate) fn paused_move(project: &Project, new_base: &Path) -> Option<MoveTransaction> {
    let root = transactions::transaction_root(new_base);
    let old_base = crate::util::paths::canonical(&project.base).ok()?;
    let folder = project.path.file_name()?;
    fs::read_dir(root).ok()?.flatten().find_map(|entry| {
        let journal = transactions::read_journal(&entry.path()).ok()?;
        let transaction =
            transactions::transaction_from_journal(new_base, &entry.path(), journal.clone());
        (journal.operation == Operation::Move
            && journal.phase == MovePhase::Copying
            && journal.project_id == project.id
            && journal.source_base == old_base
            && journal.source_folder.as_os_str() == folder
            && journal.is_from_this_host()
            && transaction.is_paused())
        .then_some(transaction)
    })
}

/// What uses a paused move's folder, asked **before** its copy is adopted:
/// a refusal after that would be a failure before the publish, which throws
/// the copy away. The answer from before the rename when there is one; where
/// nothing is asked then, Windows' holds. `attention` asks this too, so what
/// `!` calls waiting is exactly what a resume would refuse.
pub(crate) fn ask_before_resuming(
    folder: &Folder,
    guard: &Guard,
    in_use: Option<&Holders>,
) -> Result<Holders> {
    if let Some(found) = in_use {
        return Ok(found.clone());
    }
    if holders::BEFORE_THE_RENAME {
        return holders::check(folder, Verb::Move, guard);
    }
    match holders::held_on_windows(&folder.path) {
        Some(held) => anyhow::bail!("{held}"),
        None => Ok(Holders::nothing(folder)),
    }
}

/// Resume a paused move: the same steps as a new one, taking over the copy
/// it made ([`transactions::adopt_staging`]) instead of starting one.
///
/// **What uses the folder is asked before this** ([`ask_before_resuming`]),
/// and `asked` carries the answer.
pub(crate) fn resume_in_parts(
    project: &Project,
    new_base: &Path,
    new_path: &Path,
    transaction: MoveTransaction,
    asked: Asked<'_>,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
    crate::util::log::info(format!(
        "resuming the paused move {} of {}",
        transaction.journal.operation_id, project.id
    ));
    staged_in_parts(
        project,
        new_base,
        new_path,
        transaction,
        true,
        asked,
        progress,
        cancel,
    )
}

/// The staged move's body, from a record just begun — or, when `adopt`, from
/// a paused one whose copy is taken over. Before publication there is only
/// the record, one exclusively created operation directory, and the
/// unpublished copy at its final path; a cancellation or an ordinary error
/// before publication removes exactly those and leaves the source untouched.
///
/// **Cancel is honoured up to the publish and not after it** — not even by
/// the publish's own one-file copy, which is handed a flag nobody sets: a
/// stop there would interrupt the moment that makes the copy the project.
/// From there on the moved copy is the project; setting the original aside
/// and removing it are housekeeping, run with a ticker that cannot cancel,
/// and a surface answers a late cancel with "too late"
/// ([`Progress::committed`]).
#[allow(clippy::too_many_arguments)]
fn staged_in_parts(
    project: &Project,
    new_base: &Path,
    new_path: &Path,
    transaction: MoveTransaction,
    adopt: bool,
    asked: Asked<'_>,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
    let ticker = Ticker::new(progress, cancel);
    ticker.plan(MOVE_STEPS);
    let old_base = crate::util::paths::canonical(&project.base).with_context(|| {
        format!(
            "resolving source base {}",
            crate::util::paths::display_path(&project.base)
        )
    })?;
    ticker.update(|state| state.operation = Some(transaction.journal.operation_id.clone()));
    let staged = Staged {
        project,
        old_base: &old_base,
        new_base,
        new_path,
        asked,
        progress,
        cancel,
        ticker,
    };
    let mut reached = Reached::default();
    let pre_publication = staged.copy_and_publish(&transaction, adopt, &mut reached);

    // A publish that reported an error but left its file behind is a publish:
    // rolling it back would remove a folder that is already the project, and
    // clearing the record would leave both copies listed with nothing tying
    // them together. The record stays, and the move ends as published.
    if !reached.published
        && reached.publishing
        && !crate::util::paths::presence(&new_path.join(project_info::RESERVED_FILENAME))
            .is_absent()
    {
        reached.published = true;
    }
    match pre_publication {
        Ok((manifest, published_record)) => {
            staged.retire(transaction, &manifest, &published_record, &reached.holders)
        }
        Err(error) => staged.after_a_failure(transaction, &reached, error),
    }
}

/// One staged move: what is moved, where to, and whom it tells.
#[derive(Clone, Copy)]
struct Staged<'a> {
    project: &'a Project,
    old_base: &'a Path,
    new_base: &'a Path,
    new_path: &'a Path,
    asked: Asked<'a>,
    progress: &'a Mutex<Progress>,
    cancel: &'a AtomicBool,
    ticker: Ticker<'a>,
}

/// How far a staged move has come, which decides what a failure undoes.
#[derive(Default)]
struct Reached {
    /// What uses the folder: asked before the rename where that is asked
    /// (Linux), or after the scan, which Windows needs — it asks about each
    /// file and folder the scan found.
    holders: Holders,
    /// Set once the copy is there to keep: a mount that stops answering from
    /// then on pauses the move instead of throwing the copy away.
    claimed: bool,
    /// Set the moment the publish starts writing. A publish whose write then
    /// reports an error may still have landed — a `sync_all` that fails after
    /// the bytes did — and a `PROJECT_INFO.md` at the destination makes that
    /// folder the project, whatever the error said.
    publishing: bool,
    published: bool,
}

impl Staged<'_> {
    /// Everything up to and including the publish: scan, probe, copy, settle
    /// and verify, then `PROJECT_INFO.md`. Answers the original's manifest and
    /// the record of what was published.
    fn copy_and_publish(
        &self,
        transaction: &MoveTransaction,
        adopt: bool,
        reached: &mut Reached,
    ) -> Result<(MoveManifest, MoveManifest)> {
        let Self {
            project,
            old_base,
            new_base,
            asked,
            progress,
            cancel,
            ticker,
            ..
        } = *self;
        ticker.phase(JobPhase::Scanning, 0);
        ticker.working_in(&project.path);
        let manifest = MoveManifest::scan_with(&project.path, ticker)?;
        ticker.phase(JobPhase::Probing, 0);
        // Before a byte is copied: what uses it — its writes would land in
        // the old copy, which then goes — or, on Windows, what holds anything
        // in it, which keeps the old copy from ever being set aside. Asked
        // before the rename already where that is asked at all.
        reached.holders = match asked.in_use {
            Some(found) => found.clone(),
            None => holders::check_scanned(asked.folder, &manifest, Verb::Move, asked.guard)?,
        };
        // Can the original be taken out of its base afterwards, and does the
        // target have the room?
        crate::core::move_preflight::probe_source_base(
            old_base,
            &project.path,
            &transaction.journal.operation_id,
        )?;
        crate::core::move_preflight::check_space(new_base, manifest.total_bytes())?;
        if ticker.cancelled() {
            anyhow::bail!("move of '{}' cancelled", project.name);
        }
        // Everything but `PROJECT_INFO.md`, which the publish writes: the
        // step counts what it copies, so its bar reaches its end.
        let mut body = manifest.without_root_metadata();
        ticker.phase(JobPhase::Copying, body.total_files());
        ticker.working_in(new_base);
        ticker.update(|state| {
            state.total_bytes = manifest.total_bytes();
            state.total_files = manifest.total_files();
            state.done_files = 0;
            state.copied_bytes = 0;
        });
        // The copy is made at its final path, everything but the root
        // `PROJECT_INFO.md`: until that lands the folder is not a project. A
        // resumed move takes over what its paused copy already holds.
        let (staging, kept) = if adopt {
            let staging = transaction.staging_path();
            let kept = transactions::adopt_staging(&body, &staging)?;
            (staging, kept)
        } else {
            (transaction.claim_staging()?, Vec::new())
        };
        reached.claimed = true;
        let kept_paths: std::collections::HashSet<PathBuf> =
            kept.iter().map(|entry| entry.path.clone()).collect();
        let to_copy = body.without_paths(&kept_paths);
        match transactions::copy_to_staging(&to_copy, &project.path, &staging, progress, cancel) {
            Ok(copied) => body = body.with_copied(kept.into_iter().chain(copied).collect()),
            Err(_) if cancel.load(Ordering::Relaxed) => {
                anyhow::bail!("move of '{}' cancelled", project.name);
            }
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "copying '{}' into {}",
                        project.name,
                        crate::util::paths::display_path(new_base)
                    )
                });
            }
        }
        crate::util::faults::check("move:after-staging")?;
        // The original again, as often as it takes to hold still — what
        // changed while it was copied is copied too — then the copy.
        ticker.phase(
            JobPhase::Verifying,
            body.entries.len() + manifest.entries.len(),
        );
        ticker.working_in(&project.path);
        let verified = transactions::settle_record_verify(
            transaction,
            &mut body,
            &project.path,
            &staging,
            progress,
            cancel,
            ticker,
        );
        if verified.is_err() && ticker.cancelled() {
            anyhow::bail!("move of '{}' cancelled", project.name);
        }
        let (manifest, mut staged) = verified?;
        crate::util::faults::check("move:after-verify")?;
        crate::util::faults::check("move:post-verification")?;

        crate::util::faults::check("move:before-commit-rename")?;
        // The last moment a cancel undoes the move.
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("move of '{}' cancelled", project.name);
        }
        ticker.phase(JobPhase::Publishing, 0);
        ticker.update(|state| state.committed = true);
        reached.publishing = true;
        transactions::publish(&manifest, &project.path, &staging, progress).with_context(|| {
            format!(
                "publishing '{}' in {}",
                project.name,
                crate::util::paths::display_path(new_base)
            )
        })?;
        crate::util::faults::check("move:after-publish-write")?;
        reached.published = true;
        let metadata_path = Path::new(project_info::RESERVED_FILENAME);
        // The file was written a moment ago; a mount that fails one lstat may
        // answer the next. Without the entry, the checks before the old
        // copy's removal measure it against the original's time instead.
        use crate::util::fs_retry::{Next, Retry, schedule};
        let read_back = Retry::on(schedule::READ_BACK).run(
            |_: &()| Next::Again,
            |_, _| {},
            |_| Ok(()),
            || {
                transactions::examine(&staging.join(metadata_path), metadata_path)
                    .ok()
                    .flatten()
                    .ok_or(())
            },
        );
        if let Ok(entry) = read_back {
            staged.entries.push(entry);
            staged
                .entries
                .sort_by(|left, right| left.path.cmp(&right.path));
        }
        let published_record = transaction.write_published(&staged)?;
        Ok((manifest, published_record))
    }

    /// What a failure undoes: nothing once the copy is published, the owned
    /// transaction before that — or, when the mount stopped answering with a
    /// copy there to keep, nothing but a pause.
    fn after_a_failure(
        &self,
        transaction: MoveTransaction,
        reached: &Reached,
        error: anyhow::Error,
    ) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
        let Self {
            project,
            new_base,
            new_path,
            progress,
            cancel,
            ..
        } = *self;
        let gone = (!reached.published && !cancel.load(Ordering::Relaxed))
            .then(|| crate::util::paths::drive_went_away(&project.path, new_base))
            .flatten();
        let target_lost = gone.is_some() && crate::util::paths::drive_lost(new_base).is_some();
        // With the target still there, a source that stopped answering is what
        // a pause is for.
        let pausable = reached.claimed
            && crate::util::fs_retry::class_of(&error)
                == Some(crate::util::fs_retry::ErrorClass::NotConnected);
        match error {
            // A drive under one side is lost. Nothing is cleared on a lost
            // target: the record on it is what reconcile finds. A target that
            // is there gives up its half-made copy as for any other failure,
            // and reconcile finds what that leaves.
            error if gone.is_some() && (target_lost || !pausable) => {
                if !target_lost && let Err(cleanup) = transaction.remove() {
                    crate::util::log::info(format!(
                        "could not remove the owned transaction: {cleanup:#}"
                    ));
                }
                Err(match gone {
                    Some(why) => error.context(why),
                    None => error,
                })
            }
            // A mount that stopped answering for longer than fastf waits, once
            // there is a copy to keep: paused, not thrown away.
            error
                if !reached.published
                    && reached.claimed
                    && !cancel.load(Ordering::Relaxed)
                    && crate::util::fs_retry::class_of(&error)
                        == Some(crate::util::fs_retry::ErrorClass::NotConnected) =>
            {
                let paused = transaction.mark_paused();
                let why = format!(
                    "paused: the move of {} stopped hearing from its filesystem for {} minutes \
                 ({error:#}); what it copied is kept, and it goes on from there when you \
                 move it again, or with `fastf reconcile` once the mount is back",
                    project.id,
                    crate::util::fs_retry::MOUNT_WAIT.as_secs() / 60
                );
                match paused {
                    Ok(()) => Err(anyhow::Error::new(Paused(why))),
                    Err(marker) => match transaction.remove() {
                        Ok(()) => Err(error).context(format!(
                            "and the pause could not be recorded ({marker:#}), so the copy was \
                         discarded"
                        )),
                        Err(cleanup) => Err(error).context(format!(
                            "also could not remove the owned transaction: {cleanup:#}"
                        )),
                    },
                }
            }
            error if !reached.published => match transaction.remove() {
                Ok(()) => Err(error),
                Err(cleanup) => Err(error).context(format!(
                    "also could not remove the owned transaction: {cleanup:#}"
                )),
            },
            error => {
                // Publication is a point of no return. Preserve the transaction and
                // return a truthful successful outcome: the source is untouched.
                let moved = moved_view(project, new_base, new_path);
                let copied = {
                    let state = progress.lock().unwrap_or_else(|error| error.into_inner());
                    (state.total_files, state.total_bytes)
                };
                Ok((
                    MoveOutcome {
                        project: moved,
                        source: SourceOutcome::KeptWhole {
                            reason: format!("{error:#}"),
                        },
                        staged: true,
                        copied: Some(copied),
                        links: 0,
                        notes: Vec::new(),
                    },
                    None,
                ))
            }
        }
    }

    /// The copy is published: the original leaves the library, and what is
    /// left of it is the caller's housekeeping.
    fn retire(
        &self,
        mut transaction: MoveTransaction,
        manifest: &MoveManifest,
        published_record: &MoveManifest,
        holders: &Holders,
    ) -> Result<(MoveOutcome, Option<move_cleanup::Housekeeping>)> {
        let Self {
            project,
            old_base,
            new_base,
            new_path,
            progress,
            ticker,
            ..
        } = *self;

        // A power loss must not keep the retire below and lose the publish above:
        // they are on different filesystems, and each one's new entry is only
        // durable once its folder is. The copy's own folders are synced where the
        // original is set aside (`move_cleanup::set_aside`).
        move_cleanup::sync_dir(new_base);
        transactions::keep_folder_attributes(manifest, &project.path, new_path);
        let mut moved: Option<Project> = None;
        let mut housekeeping = None;
        let fate = if let Err(error) = crate::util::faults::check("move:after-publication")
            .and_then(|()| crate::util::faults::check("move:after-commit-before-source-removal"))
        {
            SourceFate::KeptWhole {
                reason: format!("{error:#}"),
            }
        } else if let Err(error) = transaction.set_phase(MovePhase::CleanupPending) {
            SourceFate::KeptWhole {
                reason: format!("the cleanup could not be recorded ({error:#})"),
            }
        } else if let Err(error) = crate::util::faults::check("move:before-source-cleanup")
            .and_then(|()| revalidate_recorded_project(project).map(drop))
        {
            SourceFate::KeptWhole {
                reason: format!("{error:#}"),
            }
        } else {
            let cleanup = Cleanup {
                manifest,
                published: Some(published_record),
                source: &project.path,
                final_path: new_path,
                project_id: &project.id,
                residue_allowed: false,
                split: false,
                reappeared: false,
                ticker: ticker.uncancellable(),
            };
            match move_cleanup::set_aside(transaction, &cleanup, || {
                moved = Some(finish_move_bookkeeping(
                    project, old_base, new_base, new_path,
                ));
            }) {
                move_cleanup::SetAside::Settled(fate) => fate,
                move_cleanup::SetAside::Retired(transaction) => {
                    let old = move_cleanup::Housekeeping::old_copy(*transaction, &cleanup);
                    let path = old.path();
                    housekeeping = Some(old);
                    // Not a fate the cleanup reached: the move is done, and the
                    // old copy's removal is the caller's to run.
                    SourceFate::Leftover {
                        path,
                        reason: String::new(),
                        redundant: true,
                    }
                }
            }
        };

        let source = match (&housekeeping, fate) {
            (Some(_), SourceFate::Leftover { path, .. }) => SourceOutcome::SetAside { path },
            (_, fate) => SourceOutcome::from_fate(fate),
        };
        let moved = moved.unwrap_or_else(|| moved_view(project, new_base, new_path));
        let copied = {
            let state = progress.lock().unwrap_or_else(|error| error.into_inner());
            (state.total_files, state.total_bytes)
        };
        Ok((
            MoveOutcome {
                project: moved,
                source,
                staged: true,
                copied: Some(copied),
                links: manifest.total_links(),
                notes: manifest
                    .link_notes(&project.path)
                    .into_iter()
                    .chain(holders.notes(Verb::Move))
                    .collect(),
            },
            housekeeping,
        ))
    }
}

fn finish_move_bookkeeping(
    project: &Project,
    old_base: &Path,
    new_base: &Path,
    new_path: &Path,
) -> Project {
    let moved = moved_view(project, new_base, new_path);

    let pinfo = project_info::pinfo_path(&moved.path);
    if let Err(error) = project_info::write_frontmatter(&pinfo, |metadata| {
        metadata.path = crate::util::paths::display_path(&moved.path);
        metadata.folder = moved.name.clone();
    }) {
        crate::util::diag::warn(format!(
            "could not update PROJECT_INFO.md after move: {error:#}"
        ));
    }

    // Another project at the original's path now is read again rather than
    // forgotten: dropping its row would hide a real project until the next
    // reindex. This project there is its old copy — being emptied in place,
    // or its `PROJECT_INFO.md` put back by a cloud mount — and the moved
    // copy is the project: its row goes, or the id is listed twice.
    let another_there = project_info::read_metadata(&project.path)
        .ok()
        .flatten()
        .is_some_and(|there| there.id != project.id);
    if another_there {
        crate::core::library::refresh_cache(&project.path);
    } else {
        let old_dir = project
            .path
            .strip_prefix(old_base)
            .map(to_forward_slashes)
            .unwrap_or_else(|_| project.name.clone());
        cache_remove(old_base, &old_dir);
    }
    cache_upsert(new_base, &moved);
    moved
}

fn moved_view(project: &Project, new_base: &Path, new_path: &Path) -> Project {
    let mut moved = project.clone();
    moved.path = crate::util::paths::canonical(new_path).unwrap_or_else(|_| new_path.to_path_buf());
    moved.base = new_base.to_path_buf();
    moved
}

/// Complete bookkeeping for a move recovered from a v2 transaction.
pub(crate) fn finish_recovered_move(
    source_base: &Path,
    source_folder: &Path,
    target_base: &Path,
    final_path: &Path,
) -> Result<()> {
    let metadata = project_info::read_metadata(final_path)?
        .ok_or_else(|| anyhow::anyhow!("recovered destination has no readable metadata"))?;
    let original = project_from_meta(metadata, source_base, &source_base.join(source_folder));
    finish_move_bookkeeping(&original, source_base, target_base, final_path);
    Ok(())
}
