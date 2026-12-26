//! The reads the workers perform: the summary, a discovery, one project's
//! detail. Plain functions returning data, so a worker is a thread that calls
//! one and sends the answer.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::core::config::Config;
use crate::core::library::{self, Project};
use crate::core::project_info::{self, Metadata};
use crate::core::{provisioning, template};
use crate::tui::app::data::{
    BaseInfo, Entry, Prefs, ProjectDetail, Stamp, SummaryPart, TemplateCard, TemplateInfo, VarInfo,
};
use crate::tui::app::wizard::{
    ApplyPreview, FromFolderPreview, Preview, RecursivePreview, RegisterPreview,
};
use crate::tui::effect::{ApplyRequest, CreateRequest, Request};
use crate::util::paths;

/// The activity screen's two pages: every message kept, the last of the log.
/// Both oldest first; the screen turns them round.
pub fn activity() -> (Vec<crate::util::messages::Message>, Vec<String>) {
    const SHOWN: usize = 2000;
    let messages = crate::util::messages::last(SHOWN);
    let log = crate::util::log::path()
        .map(|path| crate::util::log::tail(&path, SHOWN))
        .unwrap_or_default();
    (messages, log)
}

/// The summary's first part: the templates and the configuration the screens
/// ask about, from the data directory alone — no base is touched, so they
/// are there at once whatever the bases are doing.
pub fn summary_local(cfg: &Config) -> SummaryPart {
    let templates = match template::load_all() {
        Ok(templates) => templates.iter().map(template_card).collect(),
        Err(err) => {
            crate::util::diag::warn(format!("templates could not be listed: {err:#}"));
            Vec::new()
        }
    };
    SummaryPart::Local {
        templates,
        prefs: Prefs {
            default_template: cfg.default_template.clone(),
            confirm_create: cfg.confirm_create,
            register_naming_pattern: cfg.register_naming_pattern.clone(),
            register_name_date: cfg.register_name_date,
            hat: cfg.resolve_hat(),
            agent: cfg.resolve_agent(),
        },
    }
}

/// The header's bases, from the indexes: no base is scanned to draw it.
/// **Every base is asked at once, under one deadline** — its canonical form,
/// whether it is a folder, what its index says — so a base on a mount that
/// stopped answering costs `PROBE_TIMEOUT` once and is called unresponsive.
/// Also answers each base's probe, which the attention part reads.
pub fn summary_bases(cfg: &Config) -> (SummaryPart, Vec<(PathBuf, paths::Probe)>) {
    let candidates = cfg.base_candidates();
    let answers = paths::answer_within(&candidates, paths::PROBE_TIMEOUT, |configured| {
        let base = paths::canonical(configured).unwrap_or_else(|_| configured.to_path_buf());
        let probe = paths::probe_blocking(&base);
        let index = probe
            .usable()
            .then(|| library::index_summary(&base))
            .flatten();
        (base, probe, index)
    });

    let mut bases: Vec<BaseInfo> = Vec::new();
    let mut probed = Vec::new();
    let (mut projects, mut max_id, mut newest) = (0, None::<String>, None);
    for (at, (configured, answer)) in candidates.into_iter().zip(answers).enumerate() {
        let (base, probe, index) =
            answer.unwrap_or_else(|| (configured.clone(), paths::Probe::Unresponsive, None));
        if bases.iter().any(|known| known.path == base) {
            continue;
        }
        if let Some(index) = &index {
            projects += index.projects;
            if let Some(id) = &index.max_id
                && max_id.as_ref().is_none_or(|held| {
                    crate::core::naming::id_value(held) < crate::core::naming::id_value(id)
                })
            {
                max_id = Some(id.clone());
            }
            if newest.is_none() {
                newest = index.newest.clone();
            }
        }
        probed.push((base.clone(), probe));
        bases.push(BaseInfo {
            configured,
            label: library::base_label(&base),
            // `base_dir` is the first candidate, however it is spelled.
            is_default: at == 0,
            indexed: index.map(|i| i.projects),
            path: base,
            probe,
        });
    }
    (
        SummaryPart::Bases {
            bases,
            projects,
            max_id,
            newest,
        },
        probed,
    )
}

/// What is unfinished, over the bases [`summary_bases`] found answering.
pub fn summary_attention(cfg: &Config, probed: Vec<(PathBuf, paths::Probe)>) -> SummaryPart {
    SummaryPart::Attention(crate::core::attention::attention_probed(cfg, probed))
}

/// Everything the settings screen shows. Read on a worker: the counter floor
/// consults every mounted base, and `list_incomplete` walks the transactions.
pub fn settings() -> Result<crate::tui::app::data::Settings> {
    use crate::core::counter::Counters;

    let cfg = Config::load()?;
    // A counter file that cannot be read is an error to read, not a floor
    // of zero: the number it holds is what stops an unplugged base from
    // restarting the numbering.
    let counters = Counters::load()?;
    let floor = Counters::floor(&cfg);
    let next = Counters::next_value(&cfg, &counters).unwrap_or(floor);
    let (data_dir, mode) = paths::try_install_dir()?;
    Ok(crate::tui::app::data::Settings {
        base_dir: cfg.base_dir.clone(),
        bases: cfg.bases.clone(),
        editor: cfg.editor.clone(),
        terminal: cfg.terminal.clone(),
        hat: cfg.hat.clone(),
        agent: cfg.agent.clone(),
        theme: cfg.theme.clone(),
        motion: cfg.motion.clone(),
        log_level: cfg.log_level.clone(),
        default_template: cfg.default_template.clone(),
        date_preview: crate::core::naming::RenderContext::now(&cfg.date_format).date,
        date_format: cfg.date_format.clone(),
        preview_lines: cfg.preview_lines,
        prompt_open_after_create: cfg.prompt_open_after_create,
        confirm_create: cfg.confirm_create,
        recent_default_limit: cfg.recent_default_limit,
        register_naming_pattern: cfg.register_naming_pattern.clone(),
        register_name_date: cfg.register_name_date.as_str().to_string(),
        on_name_collision: cfg.on_name_collision.to_string(),
        git_init: cfg.post_create.git_init,
        reveal: cfg.post_create.reveal,
        open_in_editor: cfg.post_create.open_in_editor,
        print_path: cfg.post_create.print_path,
        counter_floor: floor,
        next_id: Counters::format_id("ID", 4, next),
        data_dir: format!("{}   ({})", paths::display_path(&data_dir), mode.label()),
        attention: provisioning::list_incomplete(&cfg).len(),
    })
}

/// One template's details as `fastf template show` prints them, as lines.
pub fn template_view(slug: &str) -> Vec<String> {
    match template::find_by_slug(slug) {
        Ok(template) => crate::cli::template::describe(&template),
        Err(err) => vec![format!("{err:#}")],
    }
}

/// One template read in full, for the form that asks for its variables.
pub fn template_info(slug: &str) -> Result<TemplateInfo> {
    let template = template::find_by_slug(slug)?;
    Ok(TemplateInfo {
        slug: template.slug.clone(),
        name: template.name.clone(),
        naming_pattern: template.naming_pattern.clone(),
        variables: template
            .variables
            .iter()
            .map(|var| VarInfo {
                slug: var.slug.clone(),
                label: var.label.clone(),
                required: var.required,
                options: match var.var_type {
                    template::VarType::Select => var.options.clone(),
                    template::VarType::Text => Vec::new(),
                },
                default: var.default.clone(),
            })
            .collect(),
        interpolates_anything: template.interpolates_anything(),
    })
}

// ---------------------------------------------------------------------------
// Previews — what a flow's answers would do
// ---------------------------------------------------------------------------

/// A refusal that belongs to one answer. `field` is the form key, so the
/// message lands on the line that caused it instead of under the whole form.
pub struct PreviewRefusal {
    pub field: Option<&'static str>,
    pub error: String,
}

impl PreviewRefusal {
    fn on(field: &'static str, error: impl std::fmt::Display) -> Self {
        Self {
            field: Some(field),
            error: error.to_string(),
        }
    }

    fn anywhere(error: impl std::fmt::Display) -> Self {
        Self {
            field: None,
            error: error.to_string(),
        }
    }
}

/// Build what a flow would do. Writes nothing: `project::plan` is read-only by
/// contract (its counter floor goes through `library::max_id`), `apply_plan`
/// only probes for occupancy, and register's preview is `plan_rename`.
pub fn preview(request: &Request) -> Result<Preview, PreviewRefusal> {
    match request {
        Request::Create(create) => preview_create(create),
        Request::Apply(apply) => preview_apply(apply),
        Request::Register(register) if register.recursive => preview_recursive(register),
        Request::Register(register) => preview_register(register),
        Request::FromFolder(request) => preview_from_folder(request),
    }
}

fn preview_from_folder(
    request: &crate::tui::effect::FromFolderRequest,
) -> Result<Preview, PreviewRefusal> {
    use crate::cli::template as tpl;
    use crate::tui::app::wizard::{FIELD_SLUG, FIELD_SOURCE};

    let root = existing_directory(&request.source, FIELD_SOURCE)?;
    crate::core::validated::TemplateSlug::parse(request.slug.trim())
        .map_err(|error| PreviewRefusal::on(FIELD_SLUG, format!("{error:#}")))?;
    // The same refusal the real run makes: a preview that stays silent about
    // the overwrite it needs is not a preview of anything.
    tpl::ensure_slug_available(&request.slug, request.force).map_err(|error| {
        PreviewRefusal::on(crate::tui::app::wizard::FIELD_FORCE, format!("{error:#}"))
    })?;
    let scan = crate::core::template_import::scan(&root, request.bundle_assets)
        .map_err(|error| PreviewRefusal::on(FIELD_SOURCE, format!("{error:#}")))?;
    Ok(Preview::FromFolder(Box::new(FromFolderPreview {
        slug: request.slug.clone(),
        structure: scan.structure,
        files: scan.text_files,
        assets: scan.assets,
        folders: scan.folders,
        skipped: scan.skipped,
        bundle_bytes: scan.bundle_bytes,
        bundle: request.bundle_assets,
    })))
}

fn preview_create(request: &CreateRequest) -> Result<Preview, PreviewRefusal> {
    let mut config = Config::load().map_err(PreviewRefusal::anywhere)?;
    if let Some(raw) = request
        .base_dir_override
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        let resolved = crate::core::config::resolve_base_dir_input(raw)
            .and_then(|path| paths::storable(&path, "the base directory"))
            .map_err(|error| {
                PreviewRefusal::on(crate::tui::app::wizard::FIELD_BASE, format!("{error:#}"))
            })?;
        config.base_dir = resolved;
    }
    let template = template::find_by_slug(&request.template_slug).map_err(|error| {
        PreviewRefusal::on(
            crate::tui::app::wizard::FIELD_TEMPLATE,
            format!("{error:#}"),
        )
    })?;
    let raw_vars = crate::core::vars::validated_raw_values(&template, &request.vars)
        .map_err(|error| PreviewRefusal::anywhere(format!("{error:#}")))?;
    let counters = crate::core::counter::Counters::load().map_err(PreviewRefusal::anywhere)?;
    let plan = crate::core::project::plan(&template, &raw_vars, &config, &counters)
        .map_err(|error| PreviewRefusal::anywhere(format!("{error:#}")))?;
    Ok(Preview::Create(Box::new(
        crate::core::project::plan_report(&plan, &template, &config),
    )))
}

fn preview_apply(request: &ApplyRequest) -> Result<Preview, PreviewRefusal> {
    // Checked here, and with the same words register uses, rather than left to
    // `require_real_directory` deep inside the plan: the answer has to name the
    // field it belongs to, and a person reads "no such folder" faster than an
    // error chain ending in `os error 2`.
    let target = &existing_directory(&request.target, crate::tui::app::wizard::FIELD_TARGET)?;
    let outcome =
        crate::core::operations::preview_apply(&request.template_slug, target, &request.vars)
            .map_err(|error| {
                PreviewRefusal::on(crate::tui::app::wizard::FIELD_TARGET, format!("{error:#}"))
            })?;
    let mut creates = 0;
    let mut skips = 0;
    let rows = outcome
        .actions
        .iter()
        .map(|action| {
            use crate::core::project::ApplyAction::*;
            let (new, path) = match action {
                CreateFolder(path) => (true, path),
                CreateFile(path) => (true, path),
                SkipFolder(path) => (false, path),
                SkipFile(path) => (false, path),
            };
            if new {
                creates += 1;
            } else {
                skips += 1;
            }
            let shown = path
                .strip_prefix(target)
                .unwrap_or(path)
                .display()
                .to_string();
            (new, shown)
        })
        .collect();
    Ok(Preview::Apply(ApplyPreview {
        target: target.clone(),
        rows,
        creates,
        skips,
    }))
}

fn preview_register(
    request: &crate::tui::app::register::Request,
) -> Result<Preview, PreviewRefusal> {
    use crate::cli::register as reg;

    let canonical = existing_directory(&request.path, REGISTER_PATH)?;
    crate::core::operations::require_listable(&canonical)
        .map_err(|error| PreviewRefusal::on(REGISTER_PATH, format!("{error:#}")))?;
    // A project's `PROJECT_INFO.md` is its only record, so a folder that
    // already holds one is refused where its path was typed, as the command
    // line refuses it.
    if crate::core::project_info::pinfo_path(&canonical).exists() {
        return Err(PreviewRefusal::on(
            REGISTER_PATH,
            "this folder is already a project".to_string(),
        ));
    }
    if let Some(record) =
        crate::core::operations::returning_record(&request.options(&canonical), &canonical)
            .map_err(|error| PreviewRefusal::on(REGISTER_PATH, format!("{error:#}")))?
    {
        return Ok(Preview::Register(Box::new(RegisterPreview {
            template: if record.template_name.is_empty() {
                record.template
            } else {
                record.template_name
            },
            id: record.id,
            id_note: "put back, with its notes, todos and tags",
            created: record
                .created
                .get(..10)
                .unwrap_or(&record.created)
                .to_string(),
            rename: None,
            apply_structure: false,
            path: canonical,
        })));
    }
    let cfg = Config::load().map_err(PreviewRefusal::anywhere)?;
    let (template, has_template) = match &request.template_slug {
        Some(slug) => (
            template::find_by_slug(slug).map_err(|error| {
                PreviewRefusal::on(
                    crate::tui::app::wizard::FIELD_TEMPLATE,
                    format!("{error:#}"),
                )
            })?,
            true,
        ),
        None => (crate::core::operations::registered_stub_template(), false),
    };
    if has_template {
        crate::core::vars::validated_raw_values(&template, &request.vars)
            .map_err(|error| PreviewRefusal::anywhere(format!("{error:#}")))?;
    }
    let plan = reg::plan_rename(&canonical, &request.options(&canonical), &template, &cfg)
        .map_err(|error| PreviewRefusal::anywhere(format!("{error:#}")))?;
    let created = crate::core::operations::resolve_created(
        &canonical,
        request.use_today,
        request.created_override.as_deref(),
    )
    .map_err(|error| {
        PreviewRefusal::on(
            crate::tui::app::register::FIELD_CREATED_DATE,
            format!("{error:#}"),
        )
    })?;

    Ok(Preview::Register(Box::new(RegisterPreview {
        template: if has_template {
            template.name.clone()
        } else {
            reg::REGISTERED_SLUG.to_string()
        },
        id: plan.id.clone(),
        id_note: if plan.recovered {
            "recovered from the folder name"
        } else {
            "minted from the counter"
        },
        created: created.get(..10).unwrap_or(&created).to_string(),
        rename: (request.rename && plan.renames())
            .then(|| (plan.current_name.clone(), plan.desired.clone())),
        apply_structure: request.apply_structure && has_template,
        path: canonical,
    })))
}

fn preview_recursive(
    request: &crate::tui::app::register::Request,
) -> Result<Preview, PreviewRefusal> {
    use crate::cli::register as reg;

    let base = existing_directory(&request.path, REGISTER_PATH)?;
    let targets = reg::recursive_targets(&base)
        .map_err(|error| PreviewRefusal::on(REGISTER_PATH, format!("{error:#}")))?;
    let id = reg::recursive_id(request.template_slug.as_deref());
    let rows = targets
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let note = reg::recursive_id_note(path, &name, &id);
            (name, note)
        })
        .collect();
    Ok(Preview::Recursive(RecursivePreview { base, rows }))
}

/// The register form's path field, named once so a refusal can point at it.
const REGISTER_PATH: &str = crate::tui::app::register::FIELD_PATH;

/// A folder an answer names, checked where it was typed, so the refusal lands
/// on its own field before any other answer is at stake.
fn existing_directory(
    path: &std::path::Path,
    field: &'static str,
) -> Result<PathBuf, PreviewRefusal> {
    if path.as_os_str().is_empty() {
        return Err(PreviewRefusal::on(field, "enter a folder path"));
    }
    paths::require_answer(path).map_err(|error| PreviewRefusal::on(field, format!("{error}")))?;
    if !path.exists() {
        return Err(PreviewRefusal::on(
            field,
            format!("no such folder: {}", paths::display_path(path)),
        ));
    }
    if !path.is_dir() {
        return Err(PreviewRefusal::on(
            field,
            format!("not a folder: {}", paths::display_path(path)),
        ));
    }
    paths::canonical(path).map_err(|error| PreviewRefusal::on(field, format!("{error}")))
}

fn template_card(t: &template::Template) -> TemplateCard {
    fn count(nodes: &[template::FolderNode]) -> usize {
        nodes.iter().map(|n| 1 + count(&n.children)).sum()
    }
    TemplateCard {
        slug: t.slug.clone(),
        name: t.name.clone(),
        description: t.description.clone(),
        variables: t.variables.len(),
        folders: count(&t.structure),
        naming_pattern: t.naming_pattern.clone(),
        on_disk: true,
    }
}

/// One base's rows for a discovery: `cached` gets what its index holds as
/// soon as that is read, and the answer is what the base holds. A base that
/// is not there is empty — the header says why. `configured` is the base as
/// the configuration spells it.
pub fn discover_base(configured: &Path, cached: impl FnOnce(Vec<Project>)) -> Vec<Project> {
    let base = paths::canonical(configured).unwrap_or_else(|_| configured.to_path_buf());
    if !paths::probe_blocking(&base).usable() {
        return Vec::new();
    }
    library::discover_base_staged(&base, cached)
}

/// Read one project's `PROJECT_INFO.md` for a query that needs its variables.
/// A file that cannot be read drops out of the query — it has no variables
/// to answer with — and says so, once, rather than vanishing.
pub fn metadata(paths: &[PathBuf]) -> Vec<(PathBuf, Option<Metadata>)> {
    paths
        .iter()
        .map(|path| {
            let meta = match project_info::read_metadata(path) {
                Ok(meta) => meta,
                Err(err) => {
                    crate::util::diag::warn(format!("{}: {err:#}", paths::display_path(path)));
                    None
                }
            };
            (path.clone(), meta)
        })
        .collect()
}

/// How many entries of a folder the pane lists.
const LISTING_LIMIT: usize = 200;

/// A read-only view's content, as lines for a scrollable dialog. The notes
/// are read by [`notes`], for the view that filters them.
pub fn view(path: &Path, kind: crate::tui::effect::ViewKind) -> Vec<String> {
    match kind {
        crate::tui::effect::ViewKind::Metadata => metadata_view(path),
        crate::tui::effect::ViewKind::Journal => notes_lines(path),
        crate::tui::effect::ViewKind::DataLocations => data_locations(),
    }
}

/// Every note of the project, oldest first, for the notes view.
pub fn notes(path: &Path) -> Result<Vec<crate::core::body::Note>, String> {
    project_info::read_journal_entries(path).map_err(|err| format!("{err:#}"))
}

/// Where fastf keeps its things, and how that was decided — `fastf paths` as
/// lines. The one view that is about the installation, not a project.
fn data_locations() -> Vec<String> {
    let (dir, mode) = match paths::try_install_dir() {
        Ok(resolved) => resolved,
        Err(err) => return vec![format!("{err:#}")],
    };
    vec![
        format!("Data dir      {}", paths::display_path(&dir)),
        format!("Resolved via  {}", mode.label()),
        String::new(),
        format!(
            "Config        {}",
            paths::display_path(&paths::config_path())
        ),
        format!(
            "Counter       {}",
            paths::display_path(&paths::counters_path())
        ),
        "              this machine's copy — each base also carries".to_string(),
        "              .fastf-counter.toml, which is the number both".to_string(),
        "              operating systems read".to_string(),
        format!(
            "Templates     {}",
            paths::display_path(&paths::templates_dir())
        ),
    ]
}

/// The full frontmatter, aligned `key  value` lines — the whole metadata, not
/// the detail pane's truncated summary.
fn metadata_view(path: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    match project_info::read_metadata(path) {
        Ok(Some(meta)) => {
            let base = path
                .parent()
                .map(|b| b.display().to_string())
                .unwrap_or_default();
            let scalars: [(&str, &str); 7] = [
                ("id", &meta.id),
                ("template", &meta.template),
                ("template_name", &meta.template_name),
                ("created", &meta.created),
                ("folder", &meta.folder),
                ("base", &base),
                ("path", &meta.path),
            ];
            let scalar_w = scalars
                .iter()
                .map(|(k, _)| k.len())
                .chain(std::iter::once("variables".len()))
                .chain(std::iter::once("tags".len()))
                .max()
                .unwrap_or(8);
            for (key, value) in scalars {
                lines.push(format!("{key:<scalar_w$}  {value}"));
            }
            if !meta.tags.is_empty() {
                lines.push(String::new());
                lines.push("tags:".to_string());
                for tag in &meta.tags {
                    lines.push(format!("  • {tag}"));
                }
            }
            if !meta.variables.is_empty() {
                lines.push(String::new());
                lines.push("variables:".to_string());
                let var_w = meta.variables.keys().map(|k| k.len()).max().unwrap_or(8);
                for (key, value) in &meta.variables {
                    let shown = if value.is_empty() {
                        "(empty)"
                    } else {
                        value.as_str()
                    };
                    lines.push(format!("  {key:<var_w$}  {shown}"));
                }
            }
        }
        Ok(None) => match project_info::read(path) {
            Ok(raw) => {
                lines.push("(no YAML frontmatter — showing raw file contents)".to_string());
                lines.push(String::new());
                lines.extend(raw.lines().map(str::to_string));
            }
            Err(err) => lines.push(format!("{err:#}")),
        },
        Err(err) => lines.push(format!("{err:#}")),
    }
    lines
}

/// Every note, oldest first, `date  text` — a note's further lines under
/// its first, in the text column; an undated note with the column blank.
fn notes_lines(path: &Path) -> Vec<String> {
    // Read already, so the waiting word is never shown.
    let mut view = crate::tui::app::modal::NotesView::reading("", "...");
    view.read = Some(notes(path));
    view.lines()
}

/// What the project's file and folder look like right now, for the pane's
/// cache to compare against. `None` when the metadata file cannot be
/// stat'ed — a folder that vanished reads as changed, and the read that
/// follows says so in the pane.
pub fn stamp_of(path: &Path) -> Option<Stamp> {
    let info = std::fs::metadata(project_info::pinfo_path(path)).ok()?;
    let dir = std::fs::metadata(path).ok();
    Some(Stamp {
        info_modified: info.modified().ok(),
        info_len: info.len(),
        dir_modified: dir.and_then(|meta| meta.modified().ok()),
    })
}

/// The detail pane's reads for one project — and the desk's, which reads
/// every project through it once, and again only when its stamp moved.
pub fn detail(path: &Path) -> ProjectDetail {
    crate::util::trace::hit("detail");
    paths::stall_if_marked(path);
    // The stamp before the reads: a write that lands between the two is
    // caught by the next check rather than hidden behind a newer stamp.
    let stamp = stamp_of(path);
    let mut detail = ProjectDetail {
        stamp,
        touched: stamp.and_then(|stamp| {
            crate::core::library::touched_from(stamp.info_modified, stamp.dir_modified)
        }),
        ..ProjectDetail::default()
    };

    // Every read that fails says so in the pane; the first failure is the
    // one shown, and the rest of the pane is whatever could be read.
    let mut problems: Vec<String> = Vec::new();
    match project_info::read_metadata(path) {
        Ok(meta) => detail.meta = meta,
        Err(err) => problems.push(format!("{err:#}")),
    }
    // The template's variables give the pane's variable rows their type. A
    // template that cannot be read is not a problem worth a warning here —
    // the project is whole without it — every variable is simply free text.
    if let Some(meta) = &detail.meta
        && meta.template != crate::core::operations::REGISTERED_SLUG
        && let Ok(template) = crate::core::template::find_by_slug(&meta.template)
    {
        detail.variables = template.variables;
    }

    match project_info::read_journal_entries(path) {
        Ok(notes) => detail.notes = notes,
        Err(err) => problems.push(format!("notes: {err:#}")),
    }
    match crate::core::body::read_todo_list(path) {
        Ok((todos, phases)) => {
            detail.todos = todos;
            detail.phases = phases;
        }
        Err(err) => problems.push(format!("todos: {err:#}")),
    }

    match listing(path) {
        Ok(entries) => detail.listing = entries,
        Err(err) => problems.push(format!("folder: {err}")),
    }
    // The repository's head, from `.git` as files: absent when the folder
    // is not a repository, which is no problem to report.
    detail.head = crate::core::glance::git_head(path);
    detail.error = problems.into_iter().next();
    detail
}

/// Directories first, then files, both sorted; the metadata file hidden. A
/// folder that cannot be listed is an error, not an empty folder.
fn listing(path: &Path) -> std::io::Result<Vec<Entry>> {
    let read = std::fs::read_dir(path)?;
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == project_info::RESERVED_FILENAME {
                return None;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            Some(Entry { name, is_dir })
        })
        .collect();
    // Sorted, then cut: cut first, a folder of more than the limit shows
    // whichever entries the filesystem happened to list first.
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    entries.truncate(LISTING_LIMIT);
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of more entries than the pane lists shows the first of them
    /// in the pane's own order, folders first: sorted, then cut.
    #[test]
    fn a_long_listing_is_sorted_before_it_is_cut() {
        let temp = tempfile::tempdir().unwrap();
        for n in 0..LISTING_LIMIT + 50 {
            std::fs::write(temp.path().join(format!("take_{n:04}.wav")), "x").unwrap();
        }
        std::fs::create_dir(temp.path().join("zz_renders")).unwrap();

        let listed = listing(temp.path()).unwrap();
        assert_eq!(listed.len(), LISTING_LIMIT);
        assert_eq!(listed[0].name, "zz_renders", "folders first");
        let files: Vec<&str> = listed[1..]
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        let wanted: Vec<String> = (0..LISTING_LIMIT - 1)
            .map(|n| format!("take_{n:04}.wav"))
            .collect();
        assert_eq!(files, wanted, "then the first files by name");
    }

    /// A folder that already is a project is refused on the line its path
    /// was typed on, before a template or a config is read, so its record
    /// is never offered to be written over.
    #[test]
    fn a_register_of_a_project_is_refused_at_its_path() {
        let temp = tempfile::tempdir().unwrap();
        // A temporary folder's own name starts with a dot, which register
        // refuses first.
        let folder = temp.path().join("Old_Shoot");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join(crate::core::project_info::RESERVED_FILENAME),
            "---\nid: ID0001\ntemplate: general\n---\n",
        )
        .unwrap();
        let request = Request::Register(crate::tui::app::register::Request {
            path: folder,
            template_slug: None,
            vars: Default::default(),
            apply_structure: false,
            rename: false,
            use_today: false,
            created_override: None,
            name_date: None,
            recursive: false,
            description: String::new(),
        });
        let Err(refusal) = preview(&request) else {
            panic!("a project was offered to be registered again");
        };
        assert_eq!(refusal.field, Some(REGISTER_PATH));
        assert!(
            refusal.error.contains("already a project"),
            "{}",
            refusal.error
        );
    }

    /// The preview shows the name the commit would give, its date included.
    #[test]
    fn a_register_preview_dates_the_name_as_asked() {
        let (_guard, sandbox) = crate::util::test_env::EnvGuard::sandbox();
        let folder = sandbox.path().join("Old_Shoot");
        std::fs::create_dir(&folder).unwrap();
        crate::core::config::Config {
            base_dir: sandbox.path().display().to_string(),
            register_naming_pattern: "{date}_{id}".to_string(),
            ..Default::default()
        }
        .save()
        .unwrap();
        let request = Request::Register(crate::tui::app::register::Request {
            path: folder,
            template_slug: None,
            vars: Default::default(),
            apply_structure: false,
            rename: true,
            use_today: false,
            created_override: Some("2024-06-15".to_string()),
            name_date: Some(crate::core::config::NameDate::Created),
            recursive: false,
            description: String::new(),
        });
        let Ok(Preview::Register(preview)) = preview(&request) else {
            panic!("a preview");
        };
        let (_, desired) = preview.rename.expect("a rename");
        assert_eq!(desired, "2024-06-15_ID0001");
    }

    /// A folder whose record an unregister set aside previews that record, not
    /// one a register would write new, and an answer that asks for another is
    /// refused where the path was typed.
    #[test]
    fn a_register_preview_shows_the_record_it_puts_back() {
        let (_guard, sandbox) = crate::util::test_env::EnvGuard::sandbox();
        let folder = sandbox.path().join("Old_Shoot");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join(crate::core::project_info::SET_ASIDE_FILENAME),
            "---\nid: ID0042\ntemplate: general\ntemplate_name: General\n\
             created: 2025-03-04T00:00:00Z\n---\n",
        )
        .unwrap();
        let mut request = crate::tui::app::register::Request {
            path: folder,
            template_slug: None,
            vars: Default::default(),
            apply_structure: false,
            rename: false,
            use_today: false,
            created_override: None,
            name_date: None,
            recursive: false,
            description: String::new(),
        };
        let Ok(Preview::Register(shown)) = preview(&Request::Register(request.clone())) else {
            panic!("a preview");
        };
        assert_eq!(
            (shown.id.as_str(), shown.template.as_str()),
            ("ID0042", "General")
        );
        assert_eq!(shown.created, "2025-03-04");

        request.rename = true;
        let Err(refusal) = preview(&Request::Register(request)) else {
            panic!("a rename was offered for a record that comes back as it was");
        };
        assert_eq!(refusal.field, Some(REGISTER_PATH));
    }
}
