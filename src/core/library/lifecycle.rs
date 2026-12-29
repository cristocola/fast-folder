//! Unregister, delete and rename: the three mutations that are not a move.

use anyhow::{Context, Result};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::core::config::Config;
use crate::core::counter::Counters;
use crate::core::holders::{self, Folder, Guard, Verb};
use crate::core::project_info;

use super::cache::*;
use super::guard::*;
use super::model::*;
use crate::core::assets;

// ---------------------------------------------------------------------------
// Unregister / delete / rename
// ---------------------------------------------------------------------------

/// Unregister a project: set its `PROJECT_INFO.md` aside, under
/// [`project_info::SET_ASIDE_FILENAME`], so the folder stops being a project.
/// Everything else inside it is untouched.
///
/// **Mutates without holding [`crate::util::lockfile::DataLock`]**, which the
/// name is there to admit. Applications call
/// [`unregister_project_configured`]; this shape exists for library callers and
/// tests that supply their own tree.
#[doc(hidden)]
pub fn unregister_project_unlocked(project: &Project) -> Result<()> {
    let project = revalidate_recorded_project(project)?;
    unregister_project_inner(&project)
}

/// Application entry point for unregistering. Configuration and project
/// identity are reloaded while holding the mutation lock, so a stale cache or
/// configuration change cannot set another project's record aside.
pub fn unregister_project_configured(project: &Project) -> Result<()> {
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let config = Config::load()?;
    let project = revalidate_project(&config, project)?;
    // The counter learns a number from the projects it can see, and this one is
    // about to leave their sight: minted again, its record could not come back.
    if let Some(number) = project.number() {
        Counters::record(&config, &project.base, number);
    }
    unregister_project_inner(&project)
}

pub(crate) fn unregister_project_inner(project: &Project) -> Result<()> {
    let pinfo = project_info::pinfo_path(&project.path);
    if !pinfo.is_file() {
        anyhow::bail!(
            "'{}' has no PROJECT_INFO.md — already unregistered?",
            project.name
        );
    }
    project_info::set_aside(&project.path)?;
    remove_from_base_cache(project);
    Ok(())
}

/// Permanently delete a project's folder (recursive).
///
/// Guards before any removal: the folder must still contain a
/// `PROJECT_INFO.md` (never `remove_dir_all` an arbitrary path) and must be a
/// direct child of its base. Callers additionally restrict operations to
/// configured bases and confirm with the user — same convention as move.
///
/// **Mutates without holding [`crate::util::lockfile::DataLock`]**, which the
/// name is there to admit — and this one removes a tree. Applications call
/// [`delete_project_configured`].
#[doc(hidden)]
pub fn delete_project_unlocked(project: &Project) -> Result<()> {
    let project = revalidate_recorded_project(project)?;
    let housekeeping = delete_project_inner(&project)?;
    finish_delete(
        &project.name,
        housekeeping,
        crate::core::progress::Ticker::none(),
    );
    Ok(())
}

/// Application entry point for deletion with configured-base and identity
/// validation performed under the mutation lock. The folder's removal runs
/// after the lock is released. **It asks nothing about what uses the
/// folder** (`Guard::off`), like the library's other compatibility entry
/// points: the tests drive it, and the surfaces delete through a job
/// ([`delete_project_in_parts`]) or `operations::delete`.
pub fn delete_project_configured(project: &Project) -> Result<()> {
    delete_project_guarded(project, &Guard::off()).map(drop)
}

/// [`delete_project_configured`], asking what uses the folder first, as
/// `guard` says; answers what the delete went past.
pub fn delete_project_guarded(project: &Project, guard: &Guard) -> Result<Vec<String>> {
    let cancel = AtomicBool::new(false);
    let (housekeeping, notes) = delete_project_in_parts(project, guard, &cancel)?;
    finish_delete(
        &project.name,
        housekeeping,
        crate::core::progress::Ticker::none(),
    );
    Ok(notes)
}

/// Delete up to the moment the project is out of the library — one rename
/// under the data lock — and hand back the removal of its hidden folder,
/// which needs no lock and can take minutes on a cloud mount, with what the
/// delete went past (`core::holders`).
///
/// **`cancel` is honoured until the folder leaves the library**, and read
/// once what uses it has been asked: nothing before that changes anything,
/// and nothing after it can be taken back.
pub fn delete_project_in_parts(
    project: &Project,
    guard: &Guard,
    cancel: &AtomicBool,
) -> Result<(crate::core::move_cleanup::Housekeeping, Vec<String>)> {
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let config = Config::load()?;
    let project = revalidate_project(&config, project)?;
    let asked = asked_about(&config, &project, guard);
    delete_checked(&project, &asked, guard, cancel)
}

/// The folder a verb asks about: both spellings when it looks at all.
fn asked_about(config: &Config, project: &Project, guard: &Guard) -> Folder {
    if guard.look {
        Folder::of(config, project)
    } else {
        Folder::at(&project.path, &project.id)
    }
}

/// Remove a deleted project's hidden folder, and say so if any of it stays.
/// Answers whether all of it went, and why not.
pub fn finish_delete(
    name: &str,
    housekeeping: crate::core::move_cleanup::Housekeeping,
    ticker: crate::core::progress::Ticker,
) -> Option<String> {
    let retired = housekeeping.path();
    let fate = match crate::util::faults::check("delete:after-retire") {
        Err(error) => crate::core::move_cleanup::SourceFate::Leftover {
            path: retired.clone(),
            reason: format!("{error:#}"),
            redundant: true,
        },
        Ok(()) => housekeeping.run(ticker),
    };
    let crate::core::move_cleanup::SourceFate::Leftover {
        reason, redundant, ..
    } = fate
    else {
        return None;
    };
    let next = if redundant {
        "`fastf reconcile` finishes it"
    } else {
        "fastf keeps what was not part of the project when it was deleted"
    };
    let warning = format!(
        "deleted '{name}', but its folder at {} is not fully removed yet ({reason}); {next}",
        crate::util::paths::display_path(&retired)
    );
    crate::util::diag::warn(&warning);
    Some(warning)
}

pub(crate) fn delete_project_inner(
    project: &Project,
) -> Result<crate::core::move_cleanup::Housekeeping> {
    let asked = Folder::at(&project.path, &project.id);
    delete_checked(project, &asked, &Guard::off(), &AtomicBool::new(false))
        .map(|(housekeeping, _)| housekeeping)
}

fn delete_checked(
    project: &Project,
    asked: &Folder,
    guard: &Guard,
    cancel: &AtomicBool,
) -> Result<(crate::core::move_cleanup::Housekeeping, Vec<String>)> {
    let path =
        crate::util::paths::canonical(&project.path).unwrap_or_else(|_| project.path.clone());
    let base =
        crate::util::paths::canonical(&project.base).unwrap_or_else(|_| project.base.clone());
    if path.parent() != Some(base.as_path()) {
        anyhow::bail!(
            "refusing to delete: {} is not a direct child of its base {}",
            crate::util::paths::display_path(&path),
            crate::util::paths::display_path(&base)
        );
    }
    if !project_info::pinfo_path(&path).is_file() {
        anyhow::bail!(
            "refusing to delete: {} has no PROJECT_INFO.md",
            crate::util::paths::display_path(&path)
        );
    }
    // Before anything is renamed, the two things that would stop the removal
    // for good: a mount that hides links (the walk would step through one
    // into whatever it points to), and another filesystem mounted inside the
    // project (the walk keeps it, so the hidden folder would stay forever).
    if let Some(why) = crate::core::move_preflight::links_hidden_in(&base) {
        anyhow::bail!(
            "cannot delete {} safely: {why}, then delete again. Nothing was removed.",
            crate::util::paths::display_path(&path)
        );
    }
    refuse_mounts_inside(&path)?;
    // What uses the folder, before it leaves the library either way.
    let notes = holders::check(asked, Verb::Delete, guard)?.notes(Verb::Delete);
    // A cancel that came while that look ran stops it here: the next step
    // takes the project out of the library, which no cancel undoes.
    if cancel.load(Ordering::Relaxed) {
        anyhow::bail!(
            "the delete of '{}' was cancelled; nothing was removed",
            project.name
        );
    }
    if crate::core::transactions::RetireStrategy::for_base(&base)
        == crate::core::transactions::RetireStrategy::InPlace
    {
        return delete_in_place(project, &path, &base).map(|housekeeping| (housekeeping, notes));
    }
    // **Out of the library in one rename, then removed** — the same reason as
    // a move's source (`core::move_cleanup`): a removal that stops part of the
    // way through the project folder itself leaves a husk that still holds
    // `PROJECT_INFO.md` and is listed as the project, emptied.
    let retired = base.join(format!(
        "{}{}",
        crate::core::move_cleanup::DELETED_PREFIX,
        crate::core::transactions::next_operation_id()
    ));
    match crate::core::move_cleanup::retire(&path, &retired) {
        crate::core::move_cleanup::Retire::Done => {}
        crate::core::move_cleanup::Retire::KeptWhole(reason)
        | crate::core::move_cleanup::Retire::Diverged(reason) => {
            anyhow::bail!(
                "could not delete {}: {reason}. Nothing was removed.",
                crate::util::paths::display_path(&path)
            )
        }
        crate::core::move_cleanup::Retire::Unknown(reason) => {
            anyhow::bail!(
                "could not tell whether {} was deleted: {reason}. Run `fastf reconcile`.",
                crate::util::paths::display_path(&path)
            )
        }
    }
    remove_from_base_cache(project);
    Ok((
        crate::core::move_cleanup::Housekeeping::Deleted(retired),
        notes,
    ))
}

/// Refuse a project with another filesystem mounted inside it: the removal
/// keeps what is on another filesystem, so its folder would stay for good.
/// On Linux the mount table answers without a walk — a walk runs under the
/// data lock and takes minutes on a cloud mount — and only a local disk,
/// where a btrfs subvolume is a filesystem that mounts nothing, is walked,
/// which is quick there.
fn refuse_mounts_inside(path: &Path) -> Result<()> {
    let shown = crate::util::paths::display_path(path);
    let walk_for_devices = match crate::util::fs_kind::mounts_inside(path) {
        Some(mounts) => {
            if let Some(mount) = mounts.first() {
                anyhow::bail!(
                    "cannot delete {shown}: {} is a different filesystem mounted inside the \
                     project. Unmount it first. Nothing was removed.",
                    mount.strip_prefix(path).unwrap_or(mount).display()
                );
            }
            crate::util::fs_kind::of(path) == crate::util::fs_kind::FsKind::Local
        }
        None => true,
    };
    if !walk_for_devices {
        return Ok(());
    }
    let walk = crate::core::transactions::Walk::of(path, "project")?;
    if let Some(mounted) = walk
        .problems
        .iter()
        .find(|problem| problem.problem == crate::core::transactions::Problem::OtherFilesystem)
    {
        anyhow::bail!(
            "cannot delete {shown}: {} is {}. Unmount it first. Nothing was removed.",
            crate::util::paths::display_path(&mounted.path),
            mounted.problem
        );
    }
    Ok(())
}

/// A delete on a cloud mount, where renaming the folder aside is a copy and a
/// delete for every object in it: its record first, listing every entry the
/// project holds now; then its `PROJECT_INFO.md`, which takes it out of the
/// library; then — as housekeeping — only what the record lists.
fn delete_in_place(
    project: &Project,
    path: &Path,
    base: &Path,
) -> Result<crate::core::move_cleanup::Housekeeping> {
    use crate::core::move_cleanup::{DeleteRecord, DeletedInPlace, Housekeeping};
    let shown = crate::util::paths::display_path(path);
    let walk = crate::core::transactions::Walk::of(path, "project")?;
    let folder = path
        .file_name()
        .map(std::path::PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("{shown} has no folder name"))?;
    let operation = crate::core::transactions::next_operation_id();
    let record = DeleteRecord {
        version: 1,
        operation: operation.clone(),
        project_id: project.id.clone(),
        folder: folder.clone(),
        entries: walk.entries,
    };
    let record_path = crate::core::move_cleanup::deleted_record_path(base, &operation);
    crate::core::transactions::write_record_file(&record_path, &record).with_context(|| {
        format!("could not delete {shown}: writing its record. Nothing was removed")
    })?;
    crate::core::records::add(&crate::core::records::Entry {
        operation: operation.clone(),
        kind: crate::core::records::DELETE.to_string(),
        project_id: project.id.clone(),
        record: record_path.clone(),
        source_base: base.to_path_buf(),
        source_folder: folder.clone(),
        target_base: base.to_path_buf(),
        target_folder: folder,
        source_mount: crate::util::fs_kind::mount_identity(base),
        ..Default::default()
    });
    let pinfo = project_info::pinfo_path(path);
    if let Err(error) = crate::util::fs_retry::remove_file(&pinfo)
        && !crate::util::paths::presence(&pinfo).is_absent()
    {
        let _ = crate::util::fs_retry::remove_file(&record_path);
        crate::core::records::remove(&operation);
        anyhow::bail!("could not delete {shown}: {error}. Nothing was removed.");
    }
    remove_from_base_cache(project);
    Ok(Housekeeping::DeletedInPlace(Box::new(DeletedInPlace {
        folder: path.to_path_buf(),
        record_path,
        record,
    })))
}

/// Rename a project's folder in place (same base). Same-parent `fs::rename`
/// is atomic; the metadata `folder`/`path` are patched best-effort (display
/// truth only, like move) and the base cache is updated. Returns the renamed
/// [`Project`].
///
/// **Mutates without holding [`crate::util::lockfile::DataLock`]**, which the
/// name is there to admit, and asks nothing about what uses the folder.
/// Applications call [`rename_project_configured`].
#[doc(hidden)]
pub fn rename_project_unlocked(project: &Project, new_folder: &str) -> Result<Project> {
    let project = revalidate_recorded_project(project)?;
    rename_project_inner(&project, new_folder)
}

/// A renamed project, and what the rename went past (`core::holders`).
#[derive(Debug, Clone)]
pub struct Renamed {
    pub project: Project,
    pub notes: Vec<String>,
}

/// Application entry point for rename with configured-base and identity
/// validation performed under the mutation lock, asking what uses the
/// folder first, as `guard` says.
pub fn rename_project_configured(
    project: &Project,
    new_folder: &str,
    guard: &Guard,
) -> Result<Renamed> {
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let config = Config::load()?;
    let project = revalidate_project(&config, project)?;
    let asked = asked_about(&config, &project, guard);
    rename_checked(&project, new_folder, &asked, guard)
}

/// The folder in `base` whose name differs from `name` only in case, other
/// than `own` — a project's own folder, whose case a rename may change. One
/// names-only listing ([`base_names`](super::discovery::base_names)),
/// compared lowercased. `None` when there is none, or when the base cannot
/// be listed: the write that follows says why.
///
/// Windows sees the two names as one folder, and so does every drive it
/// reads, so a base it may mount must never hold both.
pub(crate) fn case_twin(base: &Path, name: &str, own: Option<&str>) -> Option<String> {
    let folded = name.to_lowercase();
    super::discovery::base_names(base)
        .ok()?
        .into_iter()
        .find(|there| {
            there != name && Some(there.as_str()) != own && there.to_lowercase() == folded
        })
}

/// The refusal of `name` beside its case twin `there`, in `base`.
pub(crate) fn case_twin_refusal(base: &Path, name: &str, there: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "'{there}' is already in {}, and '{name}' differs from it only in capitals: Windows \
         sees the two as one folder",
        crate::util::paths::display_path(base)
    )
}

/// The suffix on the folder a case-only rename passes through.
///
/// The staging name is `.<target>.fastf-case[n]`: dot-prefixed so nothing can
/// mistake it for a project while it is there, and carrying the **target** name
/// so the operation can still be finished by anything that finds it later.
/// Reconcile (`provisioning::base`) is that anything — this is spelled here,
/// beside the only writer, and read there.
pub(crate) const CASE_STAGING_SUFFIX: &str = ".fastf-case";

/// How many staging names a case-only rename tries before it says the base
/// is full of them: a filesystem that answers "taken" to every name would
/// otherwise be asked for ever.
pub(crate) const CASE_STAGING_ATTEMPTS: u32 = 32;

/// The staging folder name for a case-only rename to `target`, attempt `n`.
pub(crate) fn case_staging_name(target: &str, attempt: u32) -> String {
    if attempt == 0 {
        format!(".{target}{CASE_STAGING_SUFFIX}")
    } else {
        format!(".{target}{CASE_STAGING_SUFFIX}{attempt}")
    }
}

/// The folder name a case-only staging directory was on its way to, or `None`
/// if `name` is not one of ours.
pub(crate) fn case_staging_target(name: &str) -> Option<&str> {
    let rest = name.strip_prefix('.')?;
    let at = rest.rfind(CASE_STAGING_SUFFIX)?;
    // Whatever trails the suffix is the collision counter and must be digits —
    // otherwise `.notes.fastf-case-backup` would be read as ours.
    let (target, trailing) = rest.split_at(at);
    if !trailing[CASE_STAGING_SUFFIX.len()..]
        .chars()
        .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    (!target.is_empty()).then_some(target)
}

/// A refused rename, or who holds the folder where that can be told:
/// Windows refuses a folder with anything in it open and says only "access
/// is denied", which is no permission problem to explain.
fn held_or(error: std::io::Error, folder: &Path) -> anyhow::Error {
    match holders::held_on_windows(folder) {
        Some(held) => anyhow::anyhow!("{held}"),
        None => anyhow::Error::new(error),
    }
}

/// What to say when a case-only rename could neither commit nor be undone.
///
/// The folder is parked under a dot-prefixed staging name at this point, and
/// discovery skips dot-prefixed directories. Reporting only the rename failure
/// would be a lie by omission: the project has not stayed put, it has become
/// invisible, and nothing but this message says where it went.
pub(crate) fn stranded_rename_message(context: &str, staging: &Path, rollback: &str) -> String {
    format!(
        "{context}; the folder is left at {} and could not be put back ({rollback}) \
         — rename it back by hand to make the project visible again",
        crate::util::paths::display_path(staging)
    )
}

pub(crate) fn rename_project_inner(project: &Project, new_folder: &str) -> Result<Project> {
    let asked = Folder::at(&project.path, &project.id);
    rename_checked(project, new_folder, &asked, &Guard::off()).map(|renamed| renamed.project)
}

fn rename_checked(
    project: &Project,
    new_folder: &str,
    asked: &Folder,
    guard: &Guard,
) -> Result<Renamed> {
    let sanitized = crate::core::validated::ProjectFolderName::parse(new_folder)?.into_string();
    if sanitized == project.name {
        anyhow::bail!("'{}' is already the folder's name", sanitized);
    }

    let base =
        crate::util::paths::canonical(&project.base).unwrap_or_else(|_| project.base.clone());
    let new_path = base.join(&sanitized);
    if let Some(there) = case_twin(&base, &sanitized, Some(&project.name)) {
        return Err(case_twin_refusal(&base, &sanitized, &there));
    }

    // A rename that only changes capitalisation is legitimate — and common, when
    // tidying up a folder name. On Windows `exists()` is case-insensitive, so the
    // target "already exists": it is the source. Detect that and go through a
    // temporary name, which is the only way the OS will apply the new casing.
    //
    // **Folded over the whole string, not just its ASCII.**
    // `eq_ignore_ascii_case` sees no difference to fold in `проект` →
    // `ПРОЕКТ`, so the rename would be classified as an ordinary one,
    // `entry_exists` would answer `true` because NTFS *is* case-insensitive
    // over Cyrillic, and the verb would bail with `rename target already
    // exists` — the folder it was asked to rename.
    //
    // `to_lowercase` is full Unicode simple lowercasing rather than NTFS's own
    // uppercase table, so the two can still disagree at the margins (`ß`
    // against `SS`, say). They disagree safely: a name this calls case-only
    // that NTFS thinks is distinct merely takes the staging path and arrives
    // correctly anyway; only the reverse would refuse the rename.
    let case_only_change = sanitized.to_lowercase() == project.name.to_lowercase();
    // What uses the folder, before the first rename: a program working in
    // it follows the rename, but whatever names the path does not.
    let ask = || holders::check(asked, Verb::Rename, guard);
    let in_use;
    if case_only_change {
        in_use = ask()?;
        let mut attempt = 0;
        let mut staging = base.join(case_staging_name(&sanitized, attempt));
        while assets::entry_exists(&staging)? {
            attempt += 1;
            if attempt >= CASE_STAGING_ATTEMPTS {
                anyhow::bail!(
                    "{} names like {} are taken in {}: what interrupted renames left \
                     there; `fastf reconcile` finishes them",
                    CASE_STAGING_ATTEMPTS,
                    case_staging_name(&sanitized, 0),
                    crate::util::paths::display_path(&base)
                );
            }
            staging = base.join(case_staging_name(&sanitized, attempt));
        }
        crate::util::fs_retry::rename_dir(&project.path, &staging)
            .map_err(|error| held_or(error, &project.path))?;
        if let Err(err) = crate::util::fs_retry::rename_dir(&staging, &new_path) {
            let context = format!("renaming '{}' to '{}'", project.name, sanitized);
            // Put it back rather than leaving the project under a dot-prefixed
            // name, which discovery skips — that would make it vanish.
            if let Err(rollback) = crate::util::fs_retry::rename_dir(&staging, &project.path) {
                return Err(anyhow::anyhow!(err).context(stranded_rename_message(
                    &context,
                    &staging,
                    &rollback.to_string(),
                )));
            }
            return Err(anyhow::anyhow!(err).context(context));
        }
    } else {
        if assets::entry_exists(&new_path)? {
            anyhow::bail!(
                "rename target already exists: {}",
                crate::util::paths::display_path(&new_path)
            );
        }
        in_use = ask()?;
        crate::util::fs_retry::rename_dir(&project.path, &new_path)
            .map_err(|error| held_or(error, &project.path))?;
    }

    let mut renamed = project.clone();
    renamed.path = crate::util::paths::canonical(&new_path).unwrap_or(new_path);
    renamed.name = sanitized.clone();
    renamed.base = base.clone();

    // Keep the displayed metadata truthful; discovery never reads `folder` or
    // `path`, so a failure here is a warning, not a failed rename.
    let pinfo = project_info::pinfo_path(&renamed.path);
    if pinfo.exists()
        && let Err(err) = project_info::write_frontmatter(&pinfo, |meta| {
            meta.folder = sanitized.clone();
            meta.path = crate::util::paths::display_path(&renamed.path);
        })
    {
        crate::util::diag::warn(format!(
            "could not update PROJECT_INFO.md folder/path: {err:#}"
        ));
    }

    remove_from_base_cache(project);
    cache_upsert(&base, &renamed);
    Ok(Renamed {
        project: renamed,
        notes: in_use.notes(Verb::Rename),
    })
}

/// Drop a project's entry from its base cache, best-effort (mirrors the
/// old-side bookkeeping of a completed move).
pub(crate) fn remove_from_base_cache(project: &Project) {
    let base =
        crate::util::paths::canonical(&project.base).unwrap_or_else(|_| project.base.clone());
    let dir = project
        .path
        .strip_prefix(&base)
        .map(to_forward_slashes)
        .unwrap_or_else(|_| project.name.clone());
    cache_remove(&base, &dir);
}

#[cfg(test)]
mod case_staging_tests {
    use super::{case_staging_name, case_staging_target};

    #[test]
    fn a_staging_name_names_the_folder_it_was_going_to() {
        assert_eq!(case_staging_name("Album", 0), ".Album.fastf-case");
        assert_eq!(case_staging_name("Album", 3), ".Album.fastf-case3");
        assert_eq!(case_staging_target(".Album.fastf-case"), Some("Album"));
        assert_eq!(case_staging_target(".Album.fastf-case3"), Some("Album"));
    }

    #[test]
    fn nothing_else_is_read_as_ours() {
        // Somebody else's dot-folder, and near-misses of our own shape.
        for name in [
            ".git",
            "Album.fastf-case",
            ".fastf-case",
            ".Album.fastf-case-backup",
            ".Album.fastf-caseX",
        ] {
            assert_eq!(case_staging_target(name), None, "{name} is not ours");
        }
    }

    #[test]
    fn a_target_that_contains_the_suffix_survives_the_round_trip() {
        // `rfind`, not `find`: the last occurrence is the one we appended.
        let staged = case_staging_name("Album.fastf-case", 0);
        assert_eq!(case_staging_target(&staged), Some("Album.fastf-case"));
    }
}
