use anyhow::{Result, bail};
use colored::Colorize;
use std::collections::HashMap;

use crate::cli::extra::Recognized;
use crate::cli::render;
use crate::core::config::Config;
use crate::core::counter::Counters;
use crate::core::project;
use crate::core::template::{self, Template};
use crate::tui::vars::collect_vars;
use crate::util::tty;

/// Arguments passed to `fastf new`.
pub struct NewArgs {
    pub template_slug: Option<String>,
    pub vars: HashMap<String, String>,
    pub dry_run: bool,
    pub base_dir_override: Option<String>,
    pub no_preview: bool,
    pub no_post: bool,
    pub yes: bool,
    /// `--description`: the project's one line, or none.
    pub description: Option<String>,
}

/// Which thing `--description=X` means on this template.
///
/// Before the project had a description of its own, the flag was a template
/// variable like any other, and a template that declares a variable called
/// `description` has scripts that pass it this way. A declared flag now takes
/// that spelling first, so for such a template the value goes where it always
/// went — the variable — and the project's line stays empty, said once on
/// stderr. Any other template gets the project description.
pub(crate) fn description_flag(
    template: &crate::core::template::Template,
    vars: &mut HashMap<String, String>,
    flag: Option<String>,
) -> String {
    let Some(value) = flag else {
        return String::new();
    };
    let shadows = template
        .variables
        .iter()
        .any(|variable| variable.slug == "description");
    if !shadows {
        return value;
    }
    vars.entry("description".to_string()).or_insert(value);
    eprintln!(
        "{} template '{}' has a variable named 'description', so --description filled it; \
         the project's own line is set with `fastf desc`",
        "note:".cyan().bold(),
        template.slug
    );
    String::new()
}

/// Warn about a `--slug=value` that names no variable of the template.
pub(crate) fn warn_unknown_vars(tmpl: &Template, vars: &HashMap<String, String>) {
    for key in vars.keys() {
        if !tmpl.variables.iter().any(|v| v.slug == *key) {
            eprintln!(
                "{} unknown variable '--{}' — not defined in template '{}'",
                "warning:".yellow().bold(),
                key,
                tmpl.slug
            );
        }
    }
}

pub fn run(mut args: NewArgs) -> Result<()> {
    let mut config = Config::load()?;
    // Set when `--base-dir` names a folder the library does not read: the
    // project made there is not found again, which the create says after it.
    let mut outside_the_bases = None;
    if let Some(ref dir) = args.base_dir_override {
        let resolved = crate::core::config::resolve_base_dir_input(dir)?;
        if !config.effective_bases().contains(&resolved) {
            outside_the_bases = Some(config.bases.clone());
        }
        config.base_dir = crate::util::paths::storable(&resolved, "the base directory")?;
    }
    if args.no_preview {
        config.preview_lines = 0;
    }

    // Resolve template. `None` is Esc at the picker: a cancel, like Esc at any
    // of the variable prompts below it, and not an error.
    let Some(tmpl) = resolve_template(args.template_slug.as_deref(), &config)? else {
        crate::tui::prompt::report_cancelled("nothing was created");
        return Ok(());
    };

    let description = description_flag(&tmpl, &mut args.vars, args.description.take());

    warn_unknown_vars(&tmpl, &args.vars);

    // Collect variable values (flags → interactive fallback). Esc at any
    // variable cancels the whole create: no folder, no ID.
    let Some(raw_vars) = collect_vars(&tmpl, &args.vars)? else {
        crate::tui::prompt::report_cancelled("nothing was created");
        return Ok(());
    };

    // Preview plan — read-only, so no lock is taken. The ID shown here is
    // advisory: the committed one is allocated under the lock below, and only
    // differs if another fastf creates a project while the prompt is open.
    let counters = Counters::load()?;
    let plan = project::plan(&tmpl, &raw_vars, &config, &counters)?;

    if args.dry_run {
        render::print_dry_run(&plan, &tmpl, &config, render::PreviewKind::DryRun);
        return Ok(());
    }

    // Show preview and confirm (unless --yes or confirm_create disabled globally)
    render::print_dry_run(&plan, &tmpl, &config, render::PreviewKind::BeforeCommit);
    if !args.yes && config.confirm_create {
        tty::require_tty(
            "confirm",
            "pass --yes to create without confirming\n  \
             (or set `fastf config set confirm-create false` to stop asking)",
        )?;
        println!();
        // Esc is a No here: the question is whether to create, and cancelling
        // it means not creating.
        let ok = crate::tui::prompt::confirm("Create this project?", true)?.unwrap_or(false);

        if !ok {
            crate::tui::prompt::report_cancelled("nothing was created");
            return Ok(());
        }
    }

    // Allocate the ID and claim the folder under the cross-process data lock.
    // The counter is re-read and the plan recomputed inside the lock: another
    // fastf may have taken an ID while the confirmation prompt was open, and
    // reusing the previewed value would mint a duplicate.
    // Post-create runs after the lock is released — see `run_post_create`.
    let mut created = crate::core::operations::create(crate::core::operations::CreateOptions {
        template_slug: tmpl.slug.clone(),
        variables: raw_vars,
        base_dir_override: args.base_dir_override.clone(),
        description,
    })?;
    drop(created.take_mutation_lock());
    let plan = created.plan;
    let tmpl = created.template;
    let config = created.config;
    render::print_success(&plan, &tmpl);
    say_where_it_went(&config);
    if let Some(listed) = outside_the_bases
        && let Some(folder) = plan.root_path.parent()
    {
        print_outside_the_bases(folder, listed);
    }

    if !args.no_post {
        let root = crate::util::paths::canonical(&plan.root_path)
            .unwrap_or_else(|_| plan.root_path.clone());
        let notes = project::run_post_create(&root, &tmpl, &config);
        crate::cli::render::print_post_create_notes(&notes);
    }

    // "Open project folder?" prompt — skip in non-interactive / headless modes
    // and when `reveal` would already run as a post-create action (avoid double-open).
    if should_prompt_open(&args, &tmpl, &config) {
        let abs_path = crate::util::paths::canonical(&plan.root_path)
            .unwrap_or_else(|_| plan.root_path.clone());
        println!();
        if let Err(e) = prompt_and_reveal(&abs_path) {
            eprintln!(
                "{} could not open folder: {}",
                "warning:".yellow().bold(),
                e
            );
        }
    }

    Ok(())
}

/// A create made before any base was set lands in the home folder
/// (`Config::resolve_base_dir`), and nothing else on the screen says so. The
/// first base chosen afterwards keeps the home folder listed
/// (`config::choose_base_dir`), which the note says too.
fn say_where_it_went(config: &Config) {
    if !config.base_dir.is_empty() {
        return;
    }
    eprintln!(
        "{} no base is set yet, so this project was made in your home folder.\n  \
         Choose one with `fastf config set base-dir <folder>` or by opening `fastf`; \
         your home folder then stays in the list of bases while it holds projects.",
        "note:".cyan().bold()
    );
}

/// The one stderr line after a create in a folder that is not a base. `bases`
/// replaces the whole list, so the command it names carries the ones already set.
fn print_outside_the_bases(folder: &std::path::Path, mut listed: Vec<String>) {
    let folder = crate::util::paths::display_path(folder);
    listed.push(folder.clone());
    eprintln!(
        "{} {folder} is not one of your bases, so fastf will not list this project; \
         add the folder with `fastf config set bases \"{}\"`",
        "note:".cyan().bold(),
        listed.join(","),
    );
}

fn should_prompt_open(args: &NewArgs, tmpl: &Template, config: &Config) -> bool {
    if args.yes || args.no_post {
        return false;
    }
    if !config.prompt_open_after_create {
        return false;
    }
    if !tty::prompt_available() {
        return false;
    }
    // Asked only where a file manager could open: over ssh with no display the
    // answer could only be "cannot".
    if !tty::has_display() {
        return false;
    }
    // If reveal will already run as a post-create action, don't double-open.
    !project::resolve_post_create(tmpl, config).reveal
}

fn resolve_template(slug: Option<&str>, config: &Config) -> Result<Option<Template>> {
    // If slug provided directly, use it
    if let Some(s) = slug {
        return template::find_by_slug(s).map(Some);
    }

    // If default_template is configured, use it
    if !config.default_template.is_empty() {
        return template::find_by_slug(&config.default_template).map(Some);
    }

    // Otherwise prompt. `None` means Esc.
    pick_template_interactively()
}

/// `Ok(None)` is Esc — cancelled, not failed, as at every prompt after it.
/// `docs/cli.md` states the rule: "Esc cancels, says so, and exits 0, because
/// deciding not to act is not a failure".
pub fn pick_template_interactively() -> Result<Option<Template>> {
    crate::tui::pickers::pick_template(
        "Select template",
        "name it instead: `fastf new <slug>`\n  \
         (or set one with `fastf config set default-template <slug>`)",
    )
}

// ---------------------------------------------------------------------------
// Flags lifted out of clap's trailing bucket
// ---------------------------------------------------------------------------

/// Apply the flags [`crate::cli::extra::classify_extra`] recovered for `new`.
///
/// The `_ =>` arm is the guard: a flag declared in clap but not handled here
/// fails the suite rather than silently stopping working when typed after the
/// slug. `main.rs`'s exhaustiveness test calls this with every long `new`
/// declares.
pub fn apply_extra(args: &mut NewArgs, recognized: Vec<Recognized>) -> Result<()> {
    for flag in recognized {
        match flag.name.as_str() {
            "yes" => args.yes = true,
            "dry-run" => args.dry_run = true,
            "no-preview" => args.no_preview = true,
            "no-post" => args.no_post = true,
            "base-dir" => args.base_dir_override = flag.value,
            "description" => args.description = flag.value,
            other => bail!("flag `--{other}` is declared but not handled after the slug"),
        }
    }
    Ok(())
}

/// Ask "Open project folder? [Y/n]" and reveal on Yes.
///
/// The caller has already filtered out the cases where the prompt should not
/// fire (`--yes`, `--no-post`, `prompt_open_after_create=false`, a resolved
/// `post_create` that already reveals, no terminal). This owns the prompt and
/// the reveal call, and it lives here rather than in `core::post_create`
/// because `core` may not prompt: the same module runs where there is nobody at
/// a terminal to answer.
fn prompt_and_reveal(path: &std::path::Path) -> Result<()> {
    let open = crate::tui::prompt::confirm("Open project folder?", true)?.unwrap_or(false);
    if open {
        crate::core::post_create::reveal_folder(path)?;
    }
    Ok(())
}
