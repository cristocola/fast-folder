use anyhow::{Context, Result};
use colored::Colorize;
use std::io::IsTerminal;

use crate::core::config::Config;
use crate::core::library::{self, Project};
use crate::tui::rows::{RowWidths, date_cell};

pub struct RecentArgs {
    /// None = use the configured `recent-limit`.
    pub limit: Option<usize>,
    pub template: Option<String>,
    pub since: Option<String>,
    /// Only show projects that have this tag.
    pub tag: Option<String>,
    /// Only show projects in this base, named by its label or its full path.
    pub base: Option<String>,
    /// Force the plain (non-interactive) list output. Auto-engages when stdout
    /// is not a TTY.
    pub plain: bool,
    /// Print the matches as JSON instead — never interactive.
    pub json: bool,
}

pub fn run(args: RecentArgs) -> Result<()> {
    let cfg = Config::load()?;
    let limit = args
        .limit
        .unwrap_or_else(|| cfg.resolve_recent_limit())
        .max(1);

    // Nothing below this line can be read from a desktop launcher: stdout and
    // stderr are journald sockets there, and the picker has no terminal to draw
    // on. Rather than working into the void, open a terminal and run this again
    // inside it. In every other context — a shell, a pipe, cron, CI — this is
    // false and nothing changes.
    if crate::cli::terminal::hand_off_to_a_terminal(&cfg, args.plain) {
        return Ok(());
    }

    // Every refusal is **below** the hand-off, for the reason `cli::search`
    // spells out: from a desktop launcher this message would go to a journald
    // socket nobody reads, and the relaunched process asks the same question
    // again in the window it opened.
    //
    // `--limit 0` is refused, not clamped: nobody means a zero-length list.
    if args.limit == Some(0) {
        anyhow::bail!("--limit must be at least 1");
    }
    let mut args = args;
    args.base = validate_filters(&cfg, &args)?;

    // Filesystem-as-truth: discover projects from their PROJECT_INFO.md across
    // all bases (cache-accelerated). Already sorted newest-first.
    let projects = library::discover(&cfg);

    if projects.is_empty() {
        println!(
            "{}",
            "No projects yet — create one with `fastf new`.".dimmed()
        );
        return Ok(());
    }

    let matching = filter_projects(
        &projects,
        &args.template,
        &args.since,
        &args.tag,
        &args.base,
        usize::MAX,
    );

    if matching.is_empty() {
        println!("{}", "No projects match those filters.".dimmed());
        return Ok(());
    }
    let shown = &matching[..limit.min(matching.len())];

    // Two questions, both of which must say yes: stdout decides the *format*
    // (a pipe gets the plain list), and stderr decides whether the picker can
    // be drawn and answered at all. Without the second, `2>/dev/null` would
    // launch a picker nobody can see and wait for a key.
    if args.json {
        return crate::cli::json::print_projects(shown);
    }

    let interactive =
        !args.plain && std::io::stdout().is_terminal() && crate::util::tty::prompt_available();

    if interactive {
        // Every match, and the app cuts the list to the limit itself — after
        // the bases' view, which only it knows, so an inactive base's newest
        // projects never take the places of active ones.
        crate::tui::run(crate::tui::Entry::Recent {
            preset: crate::tui::Preset {
                template: args.template.clone(),
                since: args.since.clone(),
                tag: args.tag.clone(),
                base: args.base.clone(),
                limit: args.limit,
                default_limit: Some(limit),
            },
            initial: matching.into_iter().cloned().collect(),
        })
    } else {
        print_plain(shown);
        Ok(())
    }
}

/// Refuse a `--since` that is not a date fastf writes. **The one sentence**,
/// for `recent` and for `notes`: both compare the value as text against an
/// ISO-8601 timestamp, so `2026-6-1` sorts after every `2026-0…` and silently
/// hides the year.
pub(crate) fn check_since(since: &str) -> Result<()> {
    check_date("--since", since)
}

/// [`check_since`] for any flag that takes a date: `--until` too.
pub(crate) fn check_date(flag: &str, value: &str) -> Result<()> {
    if !crate::core::query::looks_like_a_date(value) {
        anyhow::bail!(
            "{flag} needs a date like 2026-01-01, not '{value}'\n\
             hint: months and days are two digits, and a prefix works too (2026, 2026-05)."
        );
    }
    Ok(())
}

/// Refuse a filter that can only ever match nothing.
///
/// **"No projects match those filters" is an answer, and must never be given
/// to a question fastf has not understood.** `--since` is the sharp one,
/// because it is compared as text: `--since 2026-6-1` is not a date fastf
/// writes, so it sorts *after* every `2026-0…` project and silently hides the
/// whole year.
///
/// Every message names what was wrong and what the real answers are. A filter
/// that matches nothing because the library is empty is still a legitimate
/// empty list — this refuses only what cannot match by construction.
fn validate_filters(cfg: &Config, args: &RecentArgs) -> Result<Option<String>> {
    if let Some(since) = &args.since {
        check_since(since)?;
    }
    validate_scope(cfg, args.template.as_deref(), args.base.as_deref())
}

/// The two filters that name something the library may not have — a
/// template, a base — refused by name with the real answers listed. Shared
/// by `recent`, `journal` and `desk`, so the sentence is the same whichever
/// asked. Answers the base filter to use: the named base's full path, so
/// every project is then asked about that one base, whatever its label
/// shares with another's.
pub(crate) fn validate_scope(
    cfg: &Config,
    template: Option<&str>,
    base: Option<&str>,
) -> Result<Option<String>> {
    if let Some(slug) = template {
        let known = crate::core::template::load_all().unwrap_or_default();
        if !known.iter().any(|t| t.slug == slug) {
            let names: Vec<&str> = known.iter().map(|t| t.slug.as_str()).collect();
            anyhow::bail!(
                "--template '{slug}' is not a template{}",
                if names.is_empty() {
                    " — run `fastf template list`".to_string()
                } else {
                    format!(" — try one of: {}", names.join(", "))
                }
            );
        }
    }

    if let Some(want) = base {
        let bases = cfg.effective_bases();
        match library::name_base(&bases, want) {
            library::NamedBase::One(base) => {
                return Ok(Some(crate::util::paths::display_path(&base)));
            }
            library::NamedBase::Several(found) => {
                anyhow::bail!("--base {}", library::several_bases_message(want, &found));
            }
            library::NamedBase::Nothing => {
                let labels: Vec<String> = bases.iter().map(|b| library::base_label(b)).collect();
                anyhow::bail!(
                    "--base '{want}' is not a configured base{}",
                    if labels.is_empty() {
                        " — run `fastf config set base-dir <path>`".to_string()
                    } else {
                        format!(" — try one of: {}", labels.join(", "))
                    }
                );
            }
        }
    }

    Ok(None)
}

pub(crate) fn filter_projects<'a>(
    projects: &'a [Project],
    template: &Option<String>,
    since: &Option<String>,
    tag: &Option<String>,
    base: &Option<String>,
    limit: usize,
) -> Vec<&'a Project> {
    // `discover` already returns newest-first; just filter + take.
    let mut filtered: Vec<&Project> = projects
        .iter()
        .filter(|p| {
            if let Some(slug) = template
                && &p.template != slug
            {
                return false;
            }
            if let Some(since) = since
                && p.created.as_str() < since.as_str()
            {
                return false;
            }
            if let Some(want_tag) = tag
                && !p.tags.iter().any(|t| t == want_tag)
            {
                return false;
            }
            if let Some(want_base) = base
                && !base_matches(&p.base, want_base)
            {
                return false;
            }
            true
        })
        .collect();

    filtered.truncate(limit);
    filtered
}

/// A base named on the command line: its short label, as every list prints it
/// (in any case), or its full path, as `fastf paths` prints it. The commands
/// resolve the name once (`validate_scope`, [`library::name_base`]) and filter
/// by the full path it answers, so a label two bases share never matches
/// both.
///
/// **Takes the base itself, not a project in it**, because the same question is
/// asked twice: once of every project while filtering, and once of the
/// configured bases before filtering starts, so a `--base` that names nothing
/// is refused rather than answered with "No projects match those filters",
/// which is true of a typo and of an empty base alike. Two spellings of one
/// rule would drift.
pub fn base_matches(base: &std::path::Path, want: &str) -> bool {
    let want = want.trim_end_matches(['/', '\\']);
    library::label_matches(base, want)
        || base == std::path::Path::new(want)
        || crate::util::paths::display_path(base) == want
}

/// Plain (non-interactive) list output. Shared by `fastf recent` and
/// `fastf search` — keep the two commands' output identical.
///
/// **The `•` row and the `→` row keep their shape**: whoever parses this
/// output reads the id and the name off the one and the path off the other.
/// Anything new is a cell on the first row, or a row of its own between
/// them that starts with neither marker — the description, when there is
/// one, shown on one line whatever the file holds.
pub fn print_plain(filtered: &[&Project]) {
    let widths = RowWidths::measure(filtered.iter().copied());

    for p in filtered {
        let path_str = crate::util::paths::display_path(&p.path);
        let missing = !p.path.exists();
        let marker = if missing { "✗".red() } else { "•".cyan() };
        // Ten blanks when nothing could be stat'ed, so the columns never shift.
        let touched = library::touched(p)
            .map(|at| date_cell(&at).to_string())
            .unwrap_or_else(|| " ".repeat(10));
        println!(
            "  {} {:<id_w$}  {:<tmpl_w$}  {}  {}  {:<base_w$}  {}",
            marker,
            p.id.green().bold(),
            p.template.dimmed(),
            date_cell(&p.created).dimmed(),
            touched.dimmed(),
            library::base_label(&p.base).cyan(),
            if missing {
                format!("{} {}", p.name, "(missing)".red())
            } else {
                p.name.clone()
            },
            id_w = widths.id,
            tmpl_w = widths.template,
            base_w = widths.base,
        );
        let description = crate::core::validated::Description::one_line(&p.description);
        if !description.is_empty() {
            println!("      {description}");
        }
        println!("      {} {}", "→".dimmed(), path_str.dimmed());
    }
}

/// `fastf open <query>` — resolve a project and reveal it in the file manager.
pub fn open(query: &str) -> Result<()> {
    let cfg = Config::load()?;
    // Ambiguity on a terminal is a question, not a failure — and the answer
    // opens the project, rather than dropping into the action menu.
    let project = match crate::cli::target::one_project(
        &cfg,
        query,
        "Which project?",
        &crate::cli::target::full_id_hint("open"),
    )? {
        crate::cli::target::Target::Project(project) => *project,
        crate::cli::target::Target::Cancelled => {
            crate::tui::prompt::report_cancelled("nothing was opened");
            return Ok(());
        }
        // A terminal is running this again; it will open the project.
        crate::cli::target::Target::HandedOff => return Ok(()),
    };

    // `resolve` may have answered from a cache, and a cache is a file that
    // travels with the projects — a synced folder or an unpacked archive can
    // bring one along. Check what the path names before spawning the system
    // file manager on it.
    library::revalidate_for_read(&project)
        .with_context(|| format!("project '{}' cannot be opened", project.id))?;
    println!(
        "{} Opening {} ({})",
        "→".cyan().bold(),
        project.name.bold(),
        crate::util::paths::display_path(&project.path).dimmed()
    );
    crate::core::post_create::reveal_folder(&project.path)
}
