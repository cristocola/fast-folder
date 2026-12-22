//! `fastf move <query> [base]` — move a project folder into another
//! configured base.
//!
//! Targets are restricted to the effective bases (`base_dir` + config `bases`)
//! so a moved project always stays discoverable. Only a cross-device rename
//! (EXDEV, Windows's `ERROR_NOT_SAME_DEVICE`) takes the staged copy
//! transaction, which copies, verifies and publishes before the original is set
//! aside (`src/core/CLAUDE.md` › Moving projects). What uses the folder is
//! asked before the confirmation (`cli::in_use`).

use anyhow::Result;
use colored::Colorize;
use std::path::PathBuf;

use crate::cli::in_use::{Go, shell_word};
use crate::core::config::Config;
use crate::core::holders::Verb;
use crate::core::library;

pub struct MoveArgs {
    /// Project query — exact ID, ID prefix, or name substring.
    pub query: String,
    /// Target base directory. Omit on a TTY to pick interactively.
    pub base: Option<String>,
    /// Skip the confirmation prompt.
    pub yes: bool,
    /// Move it even when something uses the folder (`cli::in_use`).
    pub force: bool,
    /// Start the move and return; `fastf jobs` follows it.
    pub detach: bool,
}

pub fn run(args: MoveArgs) -> Result<()> {
    let cfg = Config::load()?;
    let project = library::resolve(&cfg, &args.query)?;

    let current =
        crate::util::paths::canonical(&project.base).unwrap_or_else(|_| project.base.clone());
    // Mounted configured bases the project could move to. Probed rather than
    // `is_dir`-ed: a dead network mount answers `is_dir()` only after the
    // operating system's own timeout, and nothing on screen says why.
    let (mounted, unusable) = crate::util::paths::mounted_bases(&cfg.effective_bases());
    for (path, probe) in &unusable {
        eprintln!(
            "{} skipping base {}{}",
            "note:".yellow(),
            crate::util::paths::display_path(path),
            probe.note()
        );
    }
    let candidates: Vec<PathBuf> = mounted.into_iter().filter(|b| *b != current).collect();
    // A drive that is away is named before anything else is said about the
    // target, which was left out of the candidates for it.
    let unusable: Vec<PathBuf> = unusable.into_iter().map(|(path, _)| path).collect();
    match &args.base {
        Some(raw) => {
            let typed = PathBuf::from(raw);
            if typed.is_absolute() {
                crate::util::paths::require_answer(&typed)?;
                crate::util::paths::require_drive(&typed)?;
            } else if matches!(
                library::name_base(&candidates, raw),
                library::NamedBase::Nothing
            ) && let library::NamedBase::One(base) = library::name_base(&unusable, raw)
            {
                crate::util::paths::require_drive(&base)?;
            }
        }
        None if candidates.is_empty() => {
            for base in &unusable {
                crate::util::paths::require_drive(base)?;
            }
        }
        None => {}
    }

    if candidates.is_empty() {
        anyhow::bail!(
            "no other bases configured — add one with `fastf config set bases <dir,...>` \
             or in Settings → Library bases"
        );
    }

    let target = match &args.base {
        Some(raw) => {
            let wanted = PathBuf::from(raw);
            crate::util::paths::require_answer(&wanted)?;
            let wanted = crate::util::paths::canonical(&wanted).unwrap_or(wanted);
            if wanted == current {
                anyhow::bail!(
                    "'{}' is already in base {}",
                    project.name,
                    crate::util::paths::display_path(&current)
                );
            }
            // Accept a full path or a base's short label, in any case; a label
            // two bases share is refused, never settled by list order.
            match candidates.iter().find(|b| **b == wanted) {
                Some(base) => base.clone(),
                None => match library::name_base(&candidates, raw) {
                    library::NamedBase::One(base) => base,
                    library::NamedBase::Several(found) => {
                        anyhow::bail!("{}", library::several_bases_message(raw, &found))
                    }
                    library::NamedBase::Nothing => {
                        let list = candidates
                            .iter()
                            .map(|b| format!("  {}", crate::util::paths::display_path(b)))
                            .collect::<Vec<_>>()
                            .join("\n");
                        anyhow::bail!(
                            "'{}' is not a configured base. Valid targets:\n{}",
                            raw,
                            list
                        )
                    }
                },
            }
        }
        None => {
            let default_base = cfg.effective_bases().first().cloned();
            let picked = crate::tui::pickers::pick_base(
                &format!("Move '{}' to which base?", project.name),
                &candidates,
                default_base.as_deref(),
                "name the target instead: `fastf move <query> <base>`",
                true,
            )?;
            match picked {
                Some(base) => base,
                None => {
                    println!("{}", "Cancelled — nothing moved.".dimmed());
                    return Ok(());
                }
            }
        }
    };

    let heading = || {
        println!(
            "  {} {}  {} {}",
            "move".dimmed(),
            project.name.bold(),
            "→".cyan(),
            crate::util::paths::display_path(&target)
        )
    };
    let again = format!(
        "fastf move {} {} --yes --force",
        shell_word(&project.id),
        shell_word(
            &args
                .base
                .clone()
                .unwrap_or_else(|| crate::util::paths::display_path(&target))
        )
    );
    // What uses the folder, before the question: a list and `Move anyway?`
    // in its place, or a refusal under `--yes`.
    let force = match crate::cli::in_use::before(
        &cfg,
        &project,
        Verb::Move,
        args.yes,
        args.force,
        &again,
        heading,
    )? {
        Go::Cancelled => return Ok(()),
        Go::Ahead { asked: true, force } => force,
        Go::Ahead { force, .. } => {
            // Confirm before touching anything. Deliberately no size figure:
            // getting one means walking the whole tree, which is wasted on the
            // same-filesystem rename that handles most moves, and slow over
            // NTFS. The job's progress reports real numbers once there is
            // actually something to copy.
            if !args.yes {
                // A confirmation that cannot be shown is not a confirmation:
                // without a terminal, only `--yes` answers it.
                crate::util::tty::require_tty("confirm", "pass --yes to move without confirming")?;
                heading();
                let ok = crate::tui::prompt::confirm("Move this project?", true)?.unwrap_or(false);
                if !ok {
                    crate::tui::prompt::report_cancelled("nothing moved");
                    return Ok(());
                }
            }
            force
        }
    };

    // A job of its own: this terminal follows it, and closing it or killing
    // this process leaves the move to finish (`cli::jobs`).
    let item = crate::core::jobs::JobItem::of(&project, Some(&target))?;
    match crate::cli::jobs::start(
        crate::core::jobs::JobKind::Move,
        vec![item],
        force,
        args.detach,
    )? {
        crate::cli::jobs::Followed::Ended(state) => {
            crate::cli::jobs::finish(&state, Some((Verb::Move, &again)))
        }
        _ => Ok(()),
    }
}
