//! `fastf register <path>` — onboard an existing folder by writing its metadata.
//!
//! Writes a `PROJECT_INFO.md` into the folder, which is what makes it a project
//! under the filesystem-as-truth model (there is no separate index). The ID is
//! recovered from an `ID####` token in the folder name when present, else minted
//! fresh from the self-healing counter. No folders or files are otherwise created
//! on the target (unless `--apply` is given, which runs the same skip-only
//! fill-in as `fastf apply`). Optionally renames the folder to the template's
//! `naming_pattern` (`--rename`). `--recursive` onboards every metadata-less
//! direct child of a base.
//!
//! Useful for retroactively adopting pre-fastf projects so they appear in
//! `recent`, `search`, `tag`, and `note`.
//!
//! # Architecture
//! The registration itself is `core::operations::register`, which the app
//! calls too. [`run`] gathers the interactive answers (the variables, the
//! rename confirmation), calls it and prints what happened.

use anyhow::{Context, Result, bail};
use colored::Colorize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::extra::Recognized;
use crate::core::config::{Config, NameDate};
use crate::core::counter::Counters;
use crate::core::library::{Project, is_hidden_name};
use crate::core::naming::parse_id_token;
use crate::core::operations::{
    PinfoConflict, RegisterOptions, register, registered_stub_template, registration_name,
    registration_vars, require_listable, resolve_created, returning_record,
};
use crate::core::project_info;
use crate::core::template::{self, IdConfig, Template};
use crate::tui::vars::collect_vars;
use crate::util::tty;

/// Slug stored in PROJECT_INFO.md frontmatter when a folder is registered
/// without a template. Surfaces clearly in `recent` listings so the user can
/// tell "registered" projects apart from "created".
pub const REGISTERED_SLUG: &str = crate::core::operations::REGISTERED_SLUG;

/// Every flag `fastf register` declares, merged from clap's own parse and from
/// the trailing bucket, so a flag means the same thing wherever it was typed.
///
/// The constraints live here rather than only in clap's attributes because
/// `trailing_var_arg` hides everything after an undeclared token from clap:
/// `requires` and `conflicts_with` simply do not see those tokens, and
/// `register <path> --artist=X --dry-run` would write the folder for real.
#[derive(Default, Debug)]
pub struct RegisterFlags {
    pub recursive: bool,
    pub dry_run: bool,
    pub template: Option<String>,
    pub apply: bool,
    pub rename: bool,
    pub use_today: bool,
    pub created: Option<String>,
    pub yes: bool,
    pub description: Option<String>,
    pub name_date: Option<String>,
}

impl RegisterFlags {
    /// Apply the flags recovered from clap's trailing bucket. See
    /// [`crate::cli::new::apply_extra`] for why the fallback arm exists.
    pub fn apply_extra(&mut self, recognized: Vec<Recognized>) -> Result<()> {
        for flag in recognized {
            match flag.name.as_str() {
                "recursive" => self.recursive = true,
                "dry-run" => self.dry_run = true,
                "template" => self.template = flag.value,
                "apply" => self.apply = true,
                "rename" => self.rename = true,
                "use-today" => self.use_today = true,
                "created" => self.created = flag.value,
                "yes" => self.yes = true,
                "description" => self.description = flag.value,
                "name-date" => self.name_date = flag.value,
                other => bail!("flag `--{other}` is declared but not handled after the path"),
            }
        }
        Ok(())
    }

    /// Refuse a combination that cannot be honoured, naming what it would have
    /// meant. A flag that cannot be obeyed is an error, never a silent drop.
    pub fn validate(&self) -> Result<()> {
        if self.dry_run && !self.recursive {
            bail!(
                "--dry-run only applies to --recursive (a single folder has nothing to preview).\n  \
                 Registering one folder writes its PROJECT_INFO.md and nothing else."
            );
        }
        if self.apply && self.template.is_none() {
            bail!("--apply requires --template");
        }
        if self.use_today && self.created.is_some() {
            bail!("--use-today and --created are mutually exclusive");
        }
        if self.recursive && self.description.is_some() {
            bail!(
                "--description cannot be used with --recursive: one description cannot describe \
                 every folder in a base — describe each with `fastf desc` afterwards"
            );
        }
        if self.recursive {
            for (set, flag) in [
                (self.yes, "--yes"),
                (self.rename, "--rename"),
                (self.apply, "--apply"),
                (self.created.is_some(), "--created"),
                (self.name_date.is_some(), "--name-date"),
            ] {
                if set {
                    bail!(
                        "{flag} cannot be used with --recursive: bulk registration never prompts, \
                         never renames, and dates each folder by its own date (or by today, \
                         with --use-today)"
                    );
                }
            }
        }
        if let Some(word) = &self.name_date {
            if !self.rename {
                bail!(
                    "--name-date only applies with --rename: it chooses the date written into \
                     the new name"
                );
            }
            if NameDate::parse(word).is_none() {
                bail!("--name-date takes today or created; got '{word}'");
            }
        }
        Ok(())
    }
}

/// Interactive args from the CLI / TUI (`fastf register`).
pub struct RegisterArgs {
    pub path: PathBuf,
    pub template_slug: Option<String>,
    pub vars: HashMap<String, String>,
    pub apply_structure: bool,
    pub rename: bool,
    pub use_today: bool,
    pub created_override: Option<String>,
    /// The day a rename writes into the new name; `None` is the setting.
    pub name_date: Option<NameDate>,
    pub yes: bool,
    pub description: String,
}

// ---------------------------------------------------------------------------
// Print-free previews — what register *would* do
// ---------------------------------------------------------------------------

/// What registering one folder would name it, and where its ID comes from.
///
/// Print-free and terminal-free, so the CLI's rename confirmation and the
/// guided app's preview are the same computation, and the ID in the question
/// is the one the commit writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePlan {
    /// The ID this registration would carry.
    pub id: String,
    /// Whether that ID came out of an `ID####` token in the folder name rather
    /// than from the counter.
    pub recovered: bool,
    pub current_name: String,
    /// The name the pattern renders, whether or not it differs.
    pub desired: String,
}

impl RenamePlan {
    /// Whether committing would actually move the folder.
    pub fn renames(&self) -> bool {
        self.desired != self.current_name
    }
}

/// Compute [`RenamePlan`] for registering `path` as `options` ask. `tmpl` is
/// the attached template, or the registered stub when there is none. Without
/// a rename, `desired` is the folder's own name.
pub fn plan_rename(
    path: &Path,
    options: &RegisterOptions,
    tmpl: &Template,
    cfg: &Config,
) -> Result<RenamePlan> {
    let current_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // The commit's own read: a counter that cannot be read stops both.
    let counters = Counters::load()?;
    let recovered_value = parse_id_token(&current_name, &tmpl.id.prefix);
    let id_value = match recovered_value {
        Some(recovered) => recovered,
        None => Counters::next_value(cfg, &counters)?,
    };
    let id = Counters::format_id(&tmpl.id.prefix, tmpl.id.digits, id_value);
    let desired = if options.rename {
        let raw = match options.template_slug {
            Some(_) => crate::core::vars::validated_raw_values(tmpl, &options.vars)?,
            None => HashMap::new(),
        };
        let vars = registration_vars(options, tmpl, &raw, &id, &current_name)?;
        let created =
            resolve_created(path, options.use_today, options.created_override.as_deref())?;
        registration_name(options, tmpl, &vars, cfg, &created)?
    } else {
        current_name.clone()
    };
    Ok(RenamePlan {
        id,
        recovered: recovered_value.is_some(),
        current_name,
        desired,
    })
}

/// The direct children of `base` that have no `PROJECT_INFO.md`, sorted — the
/// exact set `--recursive` would write into. Dot folders are left out, as
/// discovery leaves them out, and so are links, which register refuses.
pub fn recursive_targets(base: &Path) -> Result<Vec<PathBuf>> {
    let mut targets: Vec<PathBuf> = fs::read_dir(base)
        .with_context(|| format!("reading {}", crate::util::paths::display_path(base)))?
        .flatten()
        .filter(|e| !is_hidden_name(&e.file_name().to_string_lossy()))
        // The entry's own type, so a link to a folder is not one.
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|e| e.path())
        .filter(|p| !project_info::pinfo_path(p).exists())
        .collect();
    targets.sort();
    Ok(targets)
}

/// What would happen to one bulk-registered folder's ID: put back with the
/// record an unregister left there, recovered from its name and written the way
/// the run writes it, or minted. `Err` is why the run would skip the folder.
pub fn recursive_id_note(path: &Path, name: &str, id: &IdConfig) -> Result<String, String> {
    match project_info::read_set_aside(path) {
        Ok(Some(record)) => return Ok(format!("put back {}", record.id)),
        Err(_) => {
            return Err(format!(
                "its {} cannot be read",
                project_info::SET_ASIDE_FILENAME
            ));
        }
        Ok(None) => {}
    }
    Ok(match parse_id_token(name, &id.prefix) {
        Some(v) => format!("recover {}", Counters::format_id(&id.prefix, id.digits, v)),
        None => "mint new ID".to_string(),
    })
}

/// How many folders a bulk register would take and how many it would skip, over
/// the notes [`recursive_id_note`] gave: the one count both previews end with.
pub fn recursive_summary<'a>(
    notes: impl IntoIterator<Item = &'a Result<String, String>>,
) -> String {
    let (taken, skipped) = notes
        .into_iter()
        .fold((0, 0), |(taken, skipped), note| match note {
            Ok(_) => (taken + 1, skipped),
            Err(_) => (taken, skipped + 1),
        });
    let s = crate::util::plural::s(taken);
    match skipped {
        0 => format!("{taken} folder{s} would be registered"),
        n => format!("{taken} folder{s} would be registered, {n} skipped"),
    }
}

/// The shape of the IDs a bulk registration writes, prefix and digits: the
/// template's, else the default.
pub fn recursive_id(template_slug: Option<&str>) -> IdConfig {
    template_slug
        .and_then(|s| template::find_by_slug(s).ok())
        .map(|t| t.id)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Interactive CLI shell
// ---------------------------------------------------------------------------

pub fn run(args: RegisterArgs) -> Result<()> {
    crate::util::paths::require_answer(&args.path)?;
    let canonical = crate::util::paths::canonical(&args.path).with_context(|| {
        format!(
            "path does not exist or is not accessible: {}",
            crate::util::paths::display_path(&args.path)
        )
    })?;
    // Before any question, as for a folder that is already a project.
    require_listable(&canonical)?;
    refuse_a_project(&canonical)?;

    let cfg = Config::load()?;

    let mut options = RegisterOptions {
        path: args.path,
        template_slug: args.template_slug,
        vars: args.vars,
        description: args.description,
        apply_structure: args.apply_structure,
        rename: args.rename,
        use_today: args.use_today,
        created_override: args.created_override,
        name_date: args.name_date,
        on_pinfo_conflict: PinfoConflict::Abort,
    };
    // Refused before any question, like a folder that is a project. A path
    // that is no folder is the engine's to refuse, by that name.
    if canonical.is_dir() {
        returning_record(&options, &canonical)?;
    }

    // The template and its variables are asked for here, before the engine
    // runs: it never prompts. Without a template, the registered stub.
    let tmpl = match &options.template_slug {
        Some(slug) => {
            let t = template::find_by_slug(slug)?;
            let flag = Some(std::mem::take(&mut options.description)).filter(|f| !f.is_empty());
            options.description = crate::cli::new::description_flag(&t, &mut options.vars, flag);
            crate::cli::new::warn_unknown_vars(&t, &options.vars);
            let Some(v) = collect_vars(&t, &options.vars)? else {
                crate::tui::prompt::report_cancelled("nothing was registered");
                return Ok(());
            };
            options.vars = v;
            t
        }
        None => registered_stub_template(),
    };

    if options.rename && !args.yes {
        options.rename = confirm_rename(&canonical, &options, &tmpl, &cfg)?;
    }

    if options.apply_structure {
        println!();
    }

    let outcome = register(options)?;

    for warning in outcome.warnings() {
        eprintln!("{} {warning}", "warning:".yellow().bold());
    }
    print_registered(&outcome.project, outcome.put_back);
    Ok(())
}

/// Show the new name and ask.
fn confirm_rename(
    canonical: &Path,
    options: &RegisterOptions,
    tmpl: &Template,
    cfg: &Config,
) -> Result<bool> {
    tty::require_tty(
        "confirm the rename",
        "pass --yes to rename without confirming",
    )?;
    let plan = plan_rename(canonical, options, tmpl, cfg)?;
    if !plan.renames() {
        return Ok(true);
    }
    println!();
    let answer = crate::tui::prompt::confirm(
        &format!("Rename '{}' → '{}'?", plan.current_name, plan.desired),
        true,
    )?;
    Ok(answer.unwrap_or(false))
}

/// A folder that already holds a `PROJECT_INFO.md` is a project, and that file
/// is its only record. Registering over it would replace the notes, the
/// todos and the tags, and the ID too when the folder's name holds none, so
/// it is refused before any question, with `--yes` as without, and the
/// deliberate way to start over is named: an unregister alone is not it, since
/// the next register puts the same record back. The engine refuses it again at the
/// write (`PinfoConflict::Abort`), for a file that appears in between.
fn refuse_a_project(canonical: &Path) -> Result<()> {
    let pinfo = project_info::pinfo_path(canonical);
    // A path that is no folder is the engine's to refuse, by that name.
    if !canonical.is_dir() || !crate::core::assets::entry_exists(&pinfo)? {
        return Ok(());
    }
    let shown = crate::util::paths::display_path(canonical);
    match project_info::read_metadata(canonical) {
        Ok(Some(meta)) => bail!(
            "{shown} is already a project ({id}), and nothing was written. To start its \
             record over on purpose, run `fastf unregister {id}`, delete the {aside} it leaves, \
             then register the folder again",
            id = meta.id,
            aside = project_info::SET_ASIDE_FILENAME
        ),
        _ => bail!(
            "{shown} holds a PROJECT_INFO.md fastf cannot read, and nothing was written. To \
             register the folder again, move that file aside by hand first"
        ),
    }
}

/// Success summary — mirrors `render::print_success` layout.
fn print_registered(project: &Project, put_back: bool) {
    println!("\n{}  {}", "✓".green().bold(), "Project registered".bold());
    println!("  {} {}", "Template:".dimmed(), project.template_name);
    println!("  {} {}", "ID:".dimmed(), project.id);
    println!("  {} {}", "Created:".dimmed(), project.created);
    if put_back {
        println!(
            "  {} put back, with its notes, todos and tags",
            "Record:".dimmed()
        );
    }
    println!();
    let parent_display = project
        .path
        .parent()
        .map(crate::cli::render::parent_prefix)
        .unwrap_or_default();
    println!(
        "  {} {}{}",
        "→".cyan().bold(),
        parent_display.dimmed(),
        project.name.bold().white()
    );
}

// ---------------------------------------------------------------------------
// Recursive registration
// ---------------------------------------------------------------------------

/// Args for `fastf register <base> --recursive`.
pub struct RecursiveArgs {
    pub base: PathBuf,
    pub template_slug: Option<String>,
    /// Raw variable values applied to every child. Empty is the ordinary case.
    pub vars: HashMap<String, String>,
    pub use_today: bool,
    pub dry_run: bool,
}

/// Write a `PROJECT_INFO.md` into every direct child of `base` that lacks one,
/// making them all discoverable. `--dry-run` previews without writing.
///
/// Every child gets the same template (or the registered stub) and the same
/// variable values, so a template with required variables needs them passed as
/// `--slug=value` on the command line.
pub fn run_recursive(args: RecursiveArgs) -> Result<()> {
    crate::util::paths::require_answer(&args.base)?;
    let base = crate::util::paths::canonical(&args.base).with_context(|| {
        format!(
            "path does not exist or is not accessible: {}",
            crate::util::paths::display_path(&args.base)
        )
    })?;
    if !base.is_dir() {
        bail!(
            "path is not a directory: {}",
            crate::util::paths::display_path(&base)
        );
    }

    // Direct children that are directories without a PROJECT_INFO.md.
    let targets = recursive_targets(&base)?;

    if targets.is_empty() {
        println!(
            "{}",
            "No folder here is left to register. Projects, hidden folders and links are passed over.".dimmed()
        );
        return Ok(());
    }

    if args.dry_run {
        println!(
            "\n{}",
            "Preview  ·  dry run — nothing will be written"
                .yellow()
                .bold()
        );
        println!();
        let id = recursive_id(args.template_slug.as_deref());
        let mut notes = Vec::with_capacity(targets.len());
        for path in &targets {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let id_note = recursive_id_note(path, &name, &id);
            match &id_note {
                Ok(note) => println!("  {} {}  {}", "+".green().bold(), name, note.dimmed()),
                Err(why) => println!("  {} {}  {}", "skip".yellow().bold(), name, why.dimmed()),
            }
            notes.push(id_note);
        }
        println!();
        println!("  {} {}", "Summary:".bold(), recursive_summary(&notes));
        return Ok(());
    }

    let mut registered = 0usize;
    let mut skipped = 0usize;
    for path in targets {
        match register(RegisterOptions {
            path: path.clone(),
            template_slug: args.template_slug.clone(),
            description: String::new(),
            vars: args.vars.clone(),
            apply_structure: false,
            rename: false,
            use_today: args.use_today,
            created_override: None,
            name_date: None,
            on_pinfo_conflict: PinfoConflict::Skip,
        }) {
            Ok(outcome) => {
                println!(
                    "  {} {}  {}{}",
                    "✓".green().bold(),
                    outcome.project.id.green(),
                    outcome.project.name,
                    if outcome.put_back {
                        "  put back".dimmed()
                    } else {
                        "".normal()
                    }
                );
                registered += 1;
            }
            Err(e) => {
                eprintln!(
                    "  {} {}: {}",
                    "skip".yellow().bold(),
                    crate::util::paths::display_path(&path),
                    e
                );
                skipped += 1;
            }
        }
    }
    println!();
    // **The summary counts both, and registering nothing is not a success**: a
    // base whose children were all skipped must not give a script a clean exit
    // for a run that onboarded nothing. A flag that cannot be obeyed is an
    // error, and so is a pass that did nothing it was asked to.
    println!(
        "{}  Registered {} folder{}{}.",
        if registered == 0 {
            "✗".red().bold()
        } else {
            "✓".green().bold()
        },
        registered,
        crate::util::plural::s(registered),
        match skipped {
            0 => String::new(),
            n => format!(", skipped {n}"),
        }
    );
    if registered == 0 && skipped > 0 {
        anyhow::bail!(
            "nothing was registered — see the skipped folders above for why, \
             one line each"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::operations::slugify_folder_name;

    #[test]
    fn resolve_created_explicit_date() {
        let tmp = tempfile::tempdir().unwrap();
        let r = resolve_created(tmp.path(), false, Some("2024-06-15")).unwrap();
        assert_eq!(r, "2024-06-15T00:00:00Z");
    }

    #[test]
    fn resolve_created_invalid_date_bails() {
        let tmp = tempfile::tempdir().unwrap();
        let r = resolve_created(tmp.path(), false, Some("not-a-date"));
        let said = format!("{:#}", r.unwrap_err());
        assert!(
            said.contains("--created 'not-a-date' is not a valid YYYY-MM-DD date"),
            "{said}"
        );
    }

    #[test]
    fn resolve_created_use_today_returns_iso8601() {
        let tmp = tempfile::tempdir().unwrap();
        let r = resolve_created(tmp.path(), true, None).unwrap();
        assert!(r.len() >= 20 && r.ends_with('Z'), "got: {r}");
    }

    #[test]
    fn resolve_created_default_is_iso8601() {
        let tmp = tempfile::tempdir().unwrap();
        let r = resolve_created(tmp.path(), false, None).unwrap();
        assert!(r.ends_with('Z'), "got: {r}");
    }

    #[test]
    fn slugify_folder_name_replaces_spaces() {
        assert_eq!(slugify_folder_name("random project"), "random_project");
        assert_eq!(
            slugify_folder_name("Old Project With Spaces"),
            "Old_Project_With_Spaces"
        );
        assert_eq!(slugify_folder_name("  trim  me  "), "trim_me");
        assert_eq!(slugify_folder_name("already_clean"), "already_clean");
        assert_eq!(slugify_folder_name("bad:char"), "bad_char");
    }

    #[test]
    fn a_preview_refuses_the_counter_the_commit_would_refuse() {
        let (_guard, sandbox) = crate::util::test_env::EnvGuard::sandbox();
        let counters = crate::util::paths::counters_path();
        fs::write(&counters, "value = [").unwrap();
        let folder = sandbox.path().join("Old Project");
        fs::create_dir(&folder).unwrap();

        let options = RegisterOptions {
            path: folder.clone(),
            template_slug: None,
            vars: HashMap::new(),
            apply_structure: false,
            rename: true,
            use_today: false,
            created_override: None,
            name_date: None,
            on_pinfo_conflict: PinfoConflict::Abort,
            description: String::new(),
        };
        let refused = plan_rename(
            &folder,
            &options,
            &registered_stub_template(),
            &Config::default(),
        )
        .map(|plan| plan.id)
        .expect_err("a counter that cannot be read is not a counter at zero");
        let said = format!("{refused:#}");
        assert!(
            said.contains("parsing") && said.contains("counters.toml"),
            "{said}"
        );
    }

    #[test]
    fn registered_stub_template_has_default_id_config() {
        let t = registered_stub_template();
        assert_eq!(t.slug, REGISTERED_SLUG);
        assert_eq!(t.id.prefix, "ID");
        assert_eq!(t.id.digits, 4);
        assert!(t.variables.is_empty());
    }
}
