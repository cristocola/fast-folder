//! Shared application mutations.
//!
//! Interfaces gather prompts or JSON, then call these free functions. Every
//! mutating operation validates input, takes the coarse cross-process lock,
//! reloads authoritative state beneath it, performs the mutation, and refreshes
//! disposable caches before returning.

use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use crate::core::assets::{self, Progress};
use crate::core::body;
use crate::core::config::{Config, NameDate};
use crate::core::counter::Counters;
use crate::core::library::{self, MoveOutcome, Project};
use crate::core::naming::{
    RenderContext, check_register_pattern, interpolate_name_with, parse_id_token, sanitize_name,
};
use crate::core::project::{self, ApplyAction, ProjectPlan};
use crate::core::project_info;
use crate::core::template::{self, IdConfig, Template};
use crate::core::validated::Tag;
use crate::util::lockfile::DataLock;

pub const REGISTERED_SLUG: &str = "(registered)";

// ---------------------------------------------------------------------------
// Create
// ---------------------------------------------------------------------------

pub struct CreateOptions {
    pub template_slug: String,
    pub variables: HashMap<String, String>,
    pub base_dir_override: Option<String>,
    /// The project's one line; empty for none. Validated here, so every
    /// surface that creates gets the same refusal.
    pub description: String,
}

/// A create result carries the mutation lock so the caller can drop it before
/// running post-create actions, which spawn the user's editor and shell
/// commands and must not hold the data lock while they run.
pub struct CreateOutcome {
    pub template: Template,
    pub config: Config,
    pub plan: ProjectPlan,
    mutation_lock: Option<DataLock>,
}

impl CreateOutcome {
    pub fn take_mutation_lock(&mut self) -> Option<DataLock> {
        self.mutation_lock.take()
    }
}

pub fn create(options: CreateOptions) -> Result<CreateOutcome> {
    let mutation_lock = DataLock::acquire()?;
    let mut config = Config::load()?;
    if let Some(raw) = options
        .base_dir_override
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        config.base_dir = crate::util::paths::storable(
            &crate::core::config::resolve_base_dir_input(raw)?,
            "the base directory",
        )?;
    }
    let template = template::find_by_slug(&options.template_slug)?;
    let description = description_for(&options.description)?;
    crate::core::vars::validated_raw_values(&template, &options.variables)?;
    let mut counters = Counters::load()?;
    let mut planned = project::plan(&template, &options.variables, &config, &counters)?;
    planned.description = description;
    let plan = project::create(&planned, &template, &mut counters, &config)?;
    Ok(CreateOutcome {
        template,
        config,
        plan,
        mutation_lock: Some(mutation_lock),
    })
}

/// The description a create or a register writes: the one rule, applied
/// before anything is claimed. A template variable that happens to be called
/// `description` is a different thing — a value the template interpolates —
/// and the two coexist here; which one `--description` on the command line
/// means is `cli::new`'s question (`description_flag`).
fn description_for(raw: &str) -> Result<String> {
    Ok(crate::core::validated::Description::parse(raw)?.into_string())
}

// ---------------------------------------------------------------------------
// Apply
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct ApplyOutcome {
    pub actions: Vec<ApplyAction>,
}

pub fn preview_apply(
    template_slug: &str,
    target: &Path,
    variables: &HashMap<String, String>,
) -> Result<ApplyOutcome> {
    let config = Config::load()?;
    let template = template::find_by_slug(template_slug)?;
    crate::util::paths::require_answer(target)?;
    crate::util::paths::require_drive(target)?;
    crate::util::paths::require_real_directory(target, "apply target")?;
    let actions = project::apply_plan(&template, target, variables, &config.date_format)?;
    Ok(ApplyOutcome { actions })
}

pub fn apply(
    template_slug: &str,
    target: &Path,
    variables: &HashMap<String, String>,
) -> Result<ApplyOutcome> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let template = template::find_by_slug(template_slug)?;
    crate::util::paths::require_answer(target)?;
    crate::util::paths::require_drive(target)?;
    crate::util::paths::require_real_directory(target, "apply target")?;
    // The authoritative occupancy plan is computed only after the lock is held.
    let actions = project::apply_plan(&template, target, variables, &config.date_format)?;
    project::apply(&template, target, variables, &config)?;
    if project_info::pinfo_path(target).is_file() {
        library::refresh_cache(target);
    }
    Ok(ApplyOutcome { actions })
}

// ---------------------------------------------------------------------------
// Register
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinfoConflict {
    Skip,
    Abort,
}

pub struct RegisterOptions {
    pub path: PathBuf,
    pub template_slug: Option<String>,
    pub vars: HashMap<String, String>,
    pub apply_structure: bool,
    pub rename: bool,
    pub use_today: bool,
    pub created_override: Option<String>,
    /// The day a rename writes into the new name; `None` is the setting.
    pub name_date: Option<NameDate>,
    pub on_pinfo_conflict: PinfoConflict,
    /// The project's one line; empty for none.
    pub description: String,
}

#[derive(Debug)]
pub struct RegisterOutcome {
    pub project: Project,
    pub renamed_to: Option<String>,
    pub pinfo_written: bool,
    /// The record is the one an unregister set aside, not a new one.
    pub put_back: bool,
    pub applied: bool,
    /// A registration is already committed when either optional follow-up
    /// fails, so partial outcomes are returned rather than disguised as total
    /// failure or total success.
    pub rename_error: Option<String>,
    pub apply_error: Option<String>,
}

impl RegisterOutcome {
    /// What failed after the record was written, in the words both surfaces
    /// say it in.
    pub fn warnings(&self) -> Vec<String> {
        [
            ("rename failed", &self.rename_error),
            ("template apply was incomplete", &self.apply_error),
        ]
        .into_iter()
        .filter_map(|(what, error)| {
            let error = error.as_ref()?;
            Some(format!("project registered, but {what}: {error}"))
        })
        .collect()
    }
}

pub fn register(options: RegisterOptions) -> Result<RegisterOutcome> {
    let canonical = registration_target(&options.path)?;
    // What the options themselves rule out, before the lock and before a
    // folder that is skipped could answer for them.
    if options.apply_structure && options.template_slug.is_none() {
        bail!("--apply requires --template");
    }
    if options.use_today && options.created_override.is_some() {
        bail!("--use-today and --created are mutually exclusive");
    }

    let (registered, template, desired_rename) = {
        let _mutation_lock = DataLock::acquire()?;
        let config = Config::load()?;
        let base = configured_parent(&config, &canonical)?;
        if let Some(skipped) = existing_registration(options.on_pinfo_conflict, &base, &canonical)?
        {
            return Ok(skipped);
        }

        let counters = Counters::load()?;
        if let Some(record) = returning_record(&options, &canonical)? {
            return put_back_registration(&config, &counters, base, canonical, record);
        }
        let (template, raw_values) = registration_template(&options)?;
        let description = description_for(&options.description)?;

        let folder_name = canonical
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "registered".to_string());
        let (id_value, id) =
            registration_id(&config, &counters, &template, &folder_name, &canonical)?;

        let plan_vars = registration_vars(&options, &template, &raw_values, &id, &folder_name)?;
        let plan = ProjectPlan {
            folder_name,
            root_path: canonical.clone(),
            vars: plan_vars,
            id_str: id.clone(),
            counter_value: id_value,
            description,
            ctx: RenderContext::now(&config.date_format),
        };
        let created = resolve_created(
            &canonical,
            options.use_today,
            options.created_override.as_deref(),
        )?;
        let tags = derived_tags(&template, &plan.vars);
        // Before the write: a name that is refused must not leave a
        // registered folder reported as a failure.
        let desired = registration_rename(&options, &template, &plan, &config, &created)?;
        write_registration_metadata(&plan, &template, &tags, &created)?;
        if id_value > counters.get() {
            Counters::record(&config, &base, id_value);
        }
        let project = Project {
            id,
            // The number this register recovered from the folder name, or
            // minted; recovering a low one never lowers the counter.
            id_number: Some(id_value),
            template: template.slug.clone(),
            template_name: template.name.clone(),
            name: plan.folder_name.clone(),
            path: canonical.clone(),
            base,
            created,
            description: plan.description.clone(),
            tags,
            exists: true,
        };
        library::cache_upsert(&project.base, &project);
        (project, template, desired)
    };

    Ok(registration_follow_ups(
        &options,
        registered,
        &template,
        desired_rename,
    ))
}

/// The folder a register is about, canonical: a real directory, not a link.
fn registration_target(path: &Path) -> Result<PathBuf> {
    crate::util::paths::require_answer(path)?;
    crate::util::paths::require_drive(path)?;
    let original_metadata = fs::symlink_metadata(path).with_context(|| {
        format!(
            "path does not exist or is not accessible: {}",
            crate::util::paths::display_path(path)
        )
    })?;
    if crate::util::paths::names_another_path(&original_metadata.file_type())
        || !original_metadata.file_type().is_dir()
    {
        bail!(
            "path is not a directory (or is a link): {}",
            crate::util::paths::display_path(path)
        );
    }
    let canonical = crate::util::paths::canonical(path).with_context(|| {
        format!(
            "path does not exist or is not accessible: {}",
            crate::util::paths::display_path(path)
        )
    })?;
    require_listable(&canonical)?;
    Ok(canonical)
}

/// A folder discovery would never list is not registered: the record would
/// be written and the project never seen.
pub fn require_listable(canonical: &Path) -> Result<()> {
    let hidden = canonical
        .file_name()
        .is_some_and(|name| library::is_hidden_name(&name.to_string_lossy()));
    if hidden {
        bail!(
            "{} has a name that starts with a dot, so fastf would never list it. Rename it \
             without the dot, then register it",
            crate::util::paths::display_path(canonical)
        );
    }
    Ok(())
}

/// A folder that already holds a `PROJECT_INFO.md`, as `conflict` says:
/// `Abort` refuses and `Skip` answers with the project there.
fn existing_registration(
    conflict: PinfoConflict,
    base: &Path,
    canonical: &Path,
) -> Result<Option<RegisterOutcome>> {
    let pinfo = project_info::pinfo_path(canonical);
    let pinfo_exists = assets::entry_exists(&pinfo)?;
    if pinfo_exists {
        match conflict {
            PinfoConflict::Abort => bail!(
                "{} already exists — this folder is already a project",
                crate::util::paths::display_path(&pinfo)
            ),
            PinfoConflict::Skip => {
                let project = library::scan_base(base)
                    .into_iter()
                    .find(|project| project.path == canonical)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "{} exists but has no readable project identity",
                            crate::util::paths::display_path(&pinfo)
                        )
                    })?;
                return Ok(Some(RegisterOutcome {
                    project,
                    renamed_to: None,
                    pinfo_written: false,
                    put_back: false,
                    applied: false,
                    rename_error: None,
                    apply_error: None,
                }));
            }
        }
    }
    Ok(None)
}

/// The record this register puts back: the one an unregister left in the
/// folder, or `None` when there is none.
///
/// It comes back as it was, so what would write another record is refused
/// rather than dropped. A bulk register (`Skip`) asks for every folder at
/// once, and there the options are for the folders with no record of their own.
pub fn returning_record(
    options: &RegisterOptions,
    canonical: &Path,
) -> Result<Option<project_info::Metadata>> {
    let Some(record) = project_info::read_set_aside(canonical)? else {
        return Ok(None);
    };
    let asks_for_another = options.template_slug.is_some()
        || !options.vars.is_empty()
        || !options.description.trim().is_empty()
        || options.rename
        || options.use_today
        || options.created_override.is_some();
    if asks_for_another && options.on_pinfo_conflict == PinfoConflict::Abort {
        bail!(
            "this folder was {id} before it was unregistered, and registering it puts that \
             record back as it was. Register it with no template, variables, description, date \
             or rename, and change the project afterwards. To start a new record instead, \
             delete {path} first",
            id = record.id,
            path = crate::util::paths::display_path(&project_info::set_aside_path(canonical))
        );
    }
    Ok(Some(record))
}

/// Give the folder back the record its unregister set aside.
fn put_back_registration(
    config: &Config,
    counters: &Counters,
    base: PathBuf,
    canonical: PathBuf,
    record: project_info::Metadata,
) -> Result<RegisterOutcome> {
    // The set-aside file is what asks for this ID, so the refusal names it.
    if let Some(holder) = id_holder(config, &record.id, &canonical) {
        bail!(
            "this folder was {id} before it was unregistered, and that ID is already used by \
             {holder}, so its record was not put back. To register this folder as a project of \
             its own, move or delete {aside} first",
            id = record.id,
            holder = crate::util::paths::display_path(&holder),
            aside = crate::util::paths::display_path(&project_info::set_aside_path(&canonical))
        );
    }
    let pinfo = project_info::pinfo_path(&canonical);
    let (folder, path) = (
        record.folder.clone(),
        crate::util::paths::display_path(&canonical),
    );
    let moved = record.path != path;
    let project = library::project_from_meta(record, &base, &canonical);
    project_info::put_back(&canonical)?;
    // Discovery never reads `folder` or `path`, so a failure here is a
    // warning: the project is already back.
    if (moved || folder != project.name)
        && let Err(error) = project_info::write_frontmatter(&pinfo, |meta| {
            meta.folder = project.name.clone();
            meta.path = path;
        })
    {
        crate::util::diag::warn(format!(
            "could not update PROJECT_INFO.md folder/path: {error:#}"
        ));
    }
    if let Some(number) = project.number()
        && number > counters.get()
    {
        Counters::record(config, &base, number);
    }
    library::cache_upsert(&base, &project);
    Ok(RegisterOutcome {
        project,
        renamed_to: None,
        pinfo_written: true,
        put_back: true,
        applied: false,
        rename_error: None,
        apply_error: None,
    })
}

/// The template a register uses — the stub without `--template` — and the
/// values checked against it.
fn registration_template(options: &RegisterOptions) -> Result<(Template, HashMap<String, String>)> {
    let template = match &options.template_slug {
        Some(slug) => template::find_by_slug(slug)?,
        None => registered_stub_template(),
    };
    let raw_values = if options.template_slug.is_some() {
        crate::core::vars::validated_raw_values(&template, &options.vars)?
    } else {
        HashMap::new()
    };
    Ok((template, raw_values))
}

/// The id a register takes — the folder name's `ID####` token, or the next
/// from the floor — refused when another project already holds it.
fn registration_id(
    config: &Config,
    counters: &Counters,
    template: &Template,
    folder_name: &str,
    canonical: &Path,
) -> Result<(u64, String)> {
    let id_value = match parse_id_token(folder_name, &template.id.prefix) {
        Some(recovered) => recovered,
        None => Counters::next_value(config, counters)?,
    };
    let id = Counters::format_id(&template.id.prefix, template.id.digits, id_value);
    if let Some(holder) = id_holder(config, &id, canonical) {
        bail!(
            "project ID {} is already used by {}; refusing duplicate registration",
            id,
            crate::util::paths::display_path(&holder)
        );
    }
    Ok((id_value, id))
}

/// The other project that holds `id`, in any base that answers.
fn id_holder(config: &Config, id: &str, canonical: &Path) -> Option<PathBuf> {
    for configured in config.answering_bases() {
        let Ok(configured) = crate::util::paths::canonical(&configured) else {
            continue;
        };
        for existing in library::scan_base(&configured) {
            if existing.id == id && existing.path != canonical {
                return Some(existing.path);
            }
        }
    }
    None
}

/// The plan's variables: the template's rendered values — or, without one,
/// the folder name as `{name}` — and the id.
pub(crate) fn registration_vars(
    options: &RegisterOptions,
    template: &Template,
    raw_values: &HashMap<String, String>,
    id: &str,
    folder_name: &str,
) -> Result<HashMap<String, String>> {
    let mut plan_vars = if options.template_slug.is_some() {
        crate::core::vars::rendered_values(template, raw_values)?
    } else {
        HashMap::new()
    };
    plan_vars.insert("id".to_string(), id.to_string());
    if options.template_slug.is_none() {
        plan_vars.insert("name".to_string(), slugify_folder_name(folder_name));
    }
    Ok(plan_vars)
}

/// The name `--rename` asks for, when it differs from the folder's own.
fn registration_rename(
    options: &RegisterOptions,
    template: &Template,
    plan: &ProjectPlan,
    config: &Config,
    created: &str,
) -> Result<Option<String>> {
    if !options.rename {
        return Ok(None);
    }
    let desired = registration_name(options, template, &plan.vars, config, created)?;
    Ok(Some(desired).filter(|name| name != &plan.folder_name))
}

/// What a rename calls a folder being registered: the template's
/// `naming_pattern`, or `register_naming_pattern` without one. The preview
/// asks this and so does the commit. `created` is the record's, whose day the
/// date tokens take when `name_date` asks for it.
pub fn registration_name(
    options: &RegisterOptions,
    template: &Template,
    variables: &HashMap<String, String>,
    config: &Config,
    created: &str,
) -> Result<String> {
    let (pattern, source) = if options.template_slug.is_some() {
        (template.naming_pattern.as_str(), "template naming_pattern")
    } else {
        check_register_pattern(&config.register_naming_pattern)?;
        (
            config.register_naming_pattern.as_str(),
            "register_naming_pattern",
        )
    };
    let ctx = match options.name_date.unwrap_or(config.register_name_date) {
        NameDate::Today => RenderContext::now(&config.date_format),
        NameDate::Created => RenderContext::at(
            created_moment(created, options.created_override.as_deref())?,
            &config.date_format,
        ),
    };
    let rendered = interpolate_name_with(pattern, variables, &ctx);
    Ok(crate::core::validated::ProjectFolderName::parse(&rendered)
        .with_context(|| format!("{source} resolved to '{rendered}'"))?
        .into_string())
}

/// The local moment a record's `created` stands for. A date that was typed is
/// that day here, whatever the zone, though the record holds it as UTC
/// midnight; a time fastf read is converted to local.
fn created_moment(created: &str, typed: Option<&str>) -> Result<DateTime<Local>> {
    let Some(typed) = typed else {
        let at = DateTime::parse_from_rfc3339(created)
            .with_context(|| format!("reading the date in '{created}'"))?;
        return Ok(at.with_timezone(&Local));
    };
    let day = parse_created(typed)?;
    // Some zones skip midnight when the clocks go forward; noon is there.
    let noon = NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
    [NaiveTime::MIN, noon]
        .into_iter()
        .find_map(|time| Local.from_local_datetime(&day.and_time(time)).earliest())
        .with_context(|| format!("{day} is not a day in this time zone"))
}

fn parse_created(value: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .with_context(|| format!("--created '{value}' is not a valid YYYY-MM-DD date"))
}

/// The rename and the apply, after the lock: each keeps its failure in the
/// outcome, since the registration is already committed.
fn registration_follow_ups(
    options: &RegisterOptions,
    registered: Project,
    template: &Template,
    desired_rename: Option<String>,
) -> RegisterOutcome {
    let mut outcome = RegisterOutcome {
        project: registered,
        renamed_to: None,
        pinfo_written: true,
        put_back: false,
        applied: false,
        rename_error: None,
        apply_error: None,
    };
    if let Some(desired) = desired_rename {
        // Asked as this process, so the shell that typed the command is not
        // what keeps its folder from being renamed.
        match rename(
            &outcome.project,
            &desired,
            &crate::core::holders::Guard::here(false),
        ) {
            Ok(renamed) => {
                outcome.renamed_to = Some(desired);
                outcome.project = renamed.project;
            }
            Err(error) => outcome.rename_error = Some(format!("{error:#}")),
        }
    }
    if options.apply_structure {
        match apply(&template.slug, &outcome.project.path, &options.vars) {
            Ok(_) => outcome.applied = true,
            Err(error) => outcome.apply_error = Some(format!("{error:#}")),
        }
    }
    outcome
}

fn configured_parent(config: &Config, canonical: &Path) -> Result<PathBuf> {
    let parent = canonical
        .parent()
        .context("registration target has no parent directory")?;
    for configured in config.answering_bases() {
        let Ok(configured) = crate::util::paths::canonical(&configured) else {
            continue;
        };
        if configured == parent {
            crate::util::paths::require_real_directory(&configured, "configured base")?;
            return Ok(configured);
        }
    }
    bail!(
        "registration target must be a direct child of a configured base: {}",
        crate::util::paths::display_path(canonical)
    )
}

/// A template's literal tags followed by the ones it derives — the full list a
/// new project starts with. The derivation itself is `Template::auto_tags`, the
/// one definition; this only says what order they go in.
fn derived_tags(template: &Template, variables: &HashMap<String, String>) -> Vec<String> {
    let mut tags = template.tags.clone();
    tags.extend(template.auto_tags(|slug| variables.get(slug).map(String::as_str)));
    tags
}

/// The template a register without one uses: the basics
/// `Metadata::from_plan_at` and `project_info::render` need, and nothing else.
pub fn registered_stub_template() -> Template {
    Template {
        name: "Registered project".to_string(),
        slug: REGISTERED_SLUG.to_string(),
        description: "Registered (not created) from an existing folder".to_string(),
        version: "1".to_string(),
        naming_pattern: "{id}".to_string(),
        id: IdConfig::default(),
        ..Template::default()
    }
}

fn write_registration_metadata(
    plan: &ProjectPlan,
    template: &Template,
    tags: &[String],
    created: &str,
) -> Result<()> {
    // One write, `created` already in it: a second write to patch the date
    // would leave the identity file briefly holding the wrong one.
    project_info::write_at(plan, template, tags, created.to_string())
        .context("writing project metadata")
}

pub fn resolve_created(
    path: &Path,
    use_today: bool,
    override_date: Option<&str>,
) -> Result<String> {
    if let Some(value) = override_date {
        let parsed = parse_created(value)?;
        return Ok(format!("{parsed}T00:00:00Z"));
    }
    if use_today {
        return Ok(crate::util::time::now_iso8601());
    }
    let metadata = fs::metadata(path).with_context(|| {
        format!(
            "reading metadata of {}",
            crate::util::paths::display_path(path)
        )
    })?;
    match metadata.created().or_else(|_| metadata.modified()) {
        Ok(value) => Ok(crate::util::time::iso8601_of(value)),
        Err(_) => Ok(crate::util::time::now_iso8601()),
    }
}

/// Turn an existing folder basename into the `{name}` token used by
/// `config.register_naming_pattern`. Collapses any run of whitespace to a
/// single `_` and then runs `sanitize_name` to strip filesystem-illegal chars.
/// Case is preserved.
pub fn slugify_folder_name(name: &str) -> String {
    sanitize_name(&name.split_whitespace().collect::<Vec<_>>().join("_"))
}

// ---------------------------------------------------------------------------
// Project metadata and destructive operations
// ---------------------------------------------------------------------------

/// Add tags, each checked by `validated::Tag` **before** the lock: the one
/// door every tag comes through, so the command line, the app's prompt and
/// the pane refuse the same things with the same sentence.
pub fn add_tags(project: &Project, tags: &[String]) -> Result<Vec<String>> {
    let tags = tags
        .iter()
        .map(|tag| crate::core::validated::Tag::parse(tag).map(Tag::into_string))
        .collect::<Result<Vec<String>>>()?;
    mutate_tags(project, |current| {
        for tag in tags {
            if !current.contains(&tag) {
                current.push(tag);
            }
        }
    })
}

/// Replace one tag with another — or with nothing, when `to` is `None`, which
/// is what a tag edited down to empty means. The pane's one edit on a tag row.
/// A tag that is not there is nothing to replace, and says so.
pub fn replace_tag(
    project: &Project,
    from: &str,
    to: Option<&crate::core::validated::Tag>,
) -> Result<Vec<String>> {
    let to = to.map(|tag| tag.as_str().to_string());
    let mut found = false;
    let tags = mutate_tags(project, |current| {
        let Some(at) = current.iter().position(|tag| tag == from) else {
            return;
        };
        found = true;
        match to {
            Some(tag) if current.contains(&tag) && tag != from => {
                // Renaming onto a tag already there: one of them goes.
                current.remove(at);
            }
            Some(tag) => current[at] = tag,
            None => {
                current.remove(at);
            }
        }
    })?;
    if !found {
        bail!(
            "{} has no tag '{from}' — it may have been removed meanwhile",
            project.id
        );
    }
    Ok(tags)
}

/// Set — or, with an empty `text`, clear — the project's one-line description.
///
/// Checked by `validated::Description` **before** the lock, like a tag, so the
/// command line, the pane and the wizard refuse the same things with the same
/// sentence. Empty removes the key: a project nobody described and a project
/// whose description was cleared write the same bytes.
pub fn set_description(project: &Project, text: &str) -> Result<project_info::Metadata> {
    let description = crate::core::validated::Description::parse(text)?;
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    let pinfo = project_info::pinfo_path(&project.path);
    project_info::write_frontmatter(&pinfo, |metadata| {
        metadata.description = description.into_string();
    })?;
    library::refresh_cache(&project.path);
    project_info::read_metadata(&project.path)?
        .ok_or_else(|| anyhow!("{} has no readable metadata after the write", project.id))
}

pub fn remove_tags(project: &Project, tags: &[String]) -> Result<Vec<String>> {
    mutate_tags(project, |current| current.retain(|tag| !tags.contains(tag)))
}

fn mutate_tags(project: &Project, mutate: impl FnOnce(&mut Vec<String>)) -> Result<Vec<String>> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    let pinfo = project_info::pinfo_path(&project.path);
    project_info::write_frontmatter(&pinfo, |metadata| {
        mutate(&mut metadata.tags);
        // The record says which tags fastf derived, so it may not keep naming
        // one the user has just removed — `tag reauto` would otherwise treat a
        // tag that is no longer there as its own to delete when it comes back.
        metadata.auto_tags.retain(|tag| metadata.tags.contains(tag));
    })?;
    library::refresh_cache(&project.path);
    Ok(project_info::read_metadata(&project.path)?
        .map(|metadata| metadata.tags)
        .unwrap_or_default())
}

/// Re-derive this project's auto-tags, replacing **only** the tags fastf
/// derived last time.
///
/// Every tag under a `tag_from` slug's namespace is a wider set than the one it
/// wrote: it holds a template's literal `tier/legacy` and a hand-typed
/// `tier/manual` too. Re-deriving is a refresh, not a reset — nothing it did
/// not write is its to delete.
///
/// A derived tag that has not changed keeps its place in the list, so a reauto
/// that changes nothing rewrites nothing.
pub fn replace_auto_tags(project: &Project) -> Result<Vec<String>> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    if project.template == REGISTERED_SLUG {
        bail!("registered projects have no auto-derived tags");
    }
    let template = template::find_by_slug(&project.template)?;
    if project_info::read_metadata(&project.path)?.is_none() {
        bail!("project has no readable metadata");
    }
    let pinfo = project_info::pinfo_path(&project.path);
    // Derived from the frontmatter the write is about to replace, not from a
    // separate read: the variables the tags come from live in the same file.
    let mut derived = Vec::new();
    project_info::write_frontmatter(&pinfo, |metadata| {
        derived = rederive_auto_tags(metadata, &template);
    })?;
    library::refresh_cache(&project.path);
    Ok(derived)
}

/// Re-derive `metadata`'s auto-tags from its variables in place, replacing
/// only the tags fastf derived last time, and record what it derived. The one
/// body `replace_auto_tags` and `set_variable` share, so a variable changed in
/// the app keeps its `slug/value` tag as honest as `tag reauto` would.
fn rederive_auto_tags(metadata: &mut project_info::Metadata, template: &Template) -> Vec<String> {
    let fresh = template.auto_tags(|slug| metadata.variables.get(slug).map(String::as_str));
    let previous = metadata.previous_auto_tags();
    let namespace = |tag: &str| tag.split_once('/').map(|(slug, _)| slug.to_string());
    // A derived tag whose value changed takes the place of the one it
    // replaces, rather than leaving from the middle of the list and arriving
    // at the end: `client/Indie` becoming `client/Major` is one tag changing,
    // and the file should read that way.
    let mut tags = Vec::with_capacity(metadata.tags.len() + fresh.len());
    let mut placed: Vec<&String> = Vec::new();
    for tag in &metadata.tags {
        if fresh.contains(tag) || !previous.contains(tag) {
            tags.push(tag.clone());
            continue;
        }
        if let Some(replacement) = fresh.iter().find(|candidate| {
            !placed.contains(candidate)
                && !metadata.tags.contains(candidate)
                && namespace(candidate) == namespace(tag)
        }) {
            tags.push(replacement.clone());
            placed.push(replacement);
        }
    }
    for tag in &fresh {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    metadata.tags = tags;
    metadata.auto_tags = fresh.clone();
    fresh
}

/// Set one template variable of a project, as the pane's edit does.
///
/// The value lands the way a create would have stored it: through
/// `vars::validated_raw_values` (required, a `select`'s options) and
/// `rendered_values` (the variable's transform, then the filesystem
/// sanitizer) over the project's current variables with this one replaced —
/// so the file cannot hold a value the template would have refused, and a
/// `select` cannot hold anything outside its options. A variable the template
/// no longer declares, or any variable of a registered project (which has no
/// template), is free text: one line, trimmed.
///
/// One atomic write does three things that must agree: the variable in the
/// frontmatter, the `slug/value` auto-tag derived from it, and the variables
/// table in the body — rewritten only while it is still the table fastf wrote
/// (`project_info::sync_variables_table`). Returns the metadata as written.
pub fn set_variable(project: &Project, slug: &str, value: &str) -> Result<project_info::Metadata> {
    if value.contains(['\n', '\r']) {
        bail!("a variable is one line");
    }
    let value = value.trim();
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    let template = if project.template == REGISTERED_SLUG {
        None
    } else {
        Some(template::find_by_slug(&project.template)?)
    };
    let current = project_info::read_metadata(&project.path)?
        .ok_or_else(|| anyhow::anyhow!("project has no readable metadata"))?;
    let declared = template
        .as_ref()
        .filter(|t| t.variables.iter().any(|v| v.slug == slug));
    let stored = match declared {
        Some(template) => {
            let mut supplied: HashMap<String, String> = current.variables.into_iter().collect();
            supplied.insert(slug.to_string(), value.to_string());
            let rendered = crate::core::vars::rendered_values(template, &supplied)?;
            rendered.get(slug).cloned().unwrap_or_default()
        }
        None => value.to_string(),
    };
    let pinfo = project_info::pinfo_path(&project.path);
    project_info::write_document(&pinfo, |metadata, body| {
        metadata.variables.insert(slug.to_string(), stored.clone());
        if let Some(template) = &template {
            rederive_auto_tags(metadata, template);
            project_info::sync_variables_table(body, template, &metadata.variables);
        }
    })?;
    library::refresh_cache(&project.path);
    project_info::read_metadata(&project.path)?
        .ok_or_else(|| anyhow::anyhow!("project has no readable metadata"))
}

/// Append a note, dated now. The text may span lines; every line is kept.
/// No cache refresh: the index stores no notes.
pub fn append_note(project: &Project, message: &str) -> Result<()> {
    let message = message.trim();
    if message.is_empty() {
        bail!("the note is empty — nothing written");
    }
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::append_journal_entry(&project_info::pinfo_path(&project.path), message)
}

/// Rewrite note `ordinal` — its index in `body::notes_in`'s order — as
/// `text`, or remove it when `text` is empty. `expected` is the text the
/// caller last read; a note that changed meanwhile is refused, not
/// overwritten (`body::replace_note`).
pub fn replace_note(project: &Project, ordinal: usize, expected: &str, text: &str) -> Result<()> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::replace_note(
        &project_info::pinfo_path(&project.path),
        ordinal,
        expected,
        text,
    )
}

/// Flip todo `ordinal` between open and done; returns whether it is done
/// now. `expected` is the text the caller last read (`body::toggle_todo`).
pub fn toggle_todo(project: &Project, ordinal: usize, expected: &str) -> Result<bool> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::toggle_todo(&project_info::pinfo_path(&project.path), ordinal, expected)
}

/// Reword todo `ordinal` — its index in `body::todos_in`'s order — as
/// `text`, keeping its indent, list marker and brackets, or remove its line
/// when `text` is empty. `expected` is the text the caller last read; a todo
/// that changed meanwhile is refused, not overwritten (`body::replace_todo`).
pub fn replace_todo(project: &Project, ordinal: usize, expected: &str, text: &str) -> Result<()> {
    if text.contains(['\n', '\r']) {
        bail!("a todo is one line");
    }
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::replace_todo(
        &project_info::pinfo_path(&project.path),
        ordinal,
        expected,
        text,
    )
}

/// Give todo `ordinal` to `owner` — one word, as a tag is — or to nobody
/// with `None`, rewriting its tail and nothing else (`body::set_owner`).
/// `expected` is the text the caller last read.
pub fn set_todo_owner(
    project: &Project,
    ordinal: usize,
    expected: &str,
    owner: Option<&str>,
) -> Result<Option<String>> {
    let owner = owner
        .map(crate::core::validated::Owner::parse)
        .transpose()?
        .map(crate::core::validated::Owner::into_string);
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::set_owner(
        &project_info::pinfo_path(&project.path),
        ordinal,
        expected,
        owner.as_deref(),
    )?;
    Ok(owner)
}

/// Add an open todo, one line, at the end of `## Todo` — opening the
/// section when there is none (`body::add_todo`).
pub fn add_todo(project: &Project, text: &str) -> Result<()> {
    add_todo_in(project, text, None)
}

/// Add one open todo as somebody typed it, with `owner` over whatever its
/// text named — the command line's `--owner` — under `phase` or at the end
/// (`body::add_todos_with`). Answers the owner it was written with.
pub fn add_todo_owned(
    project: &Project,
    text: &str,
    owner: Option<&str>,
    phase: Option<&str>,
) -> Result<Option<String>> {
    if text.contains(['\n', '\r']) {
        bail!("a todo is one line");
    }
    let owner = owner
        .map(crate::core::validated::Owner::parse)
        .transpose()?
        .map(crate::core::validated::Owner::into_string);
    let todo = body::NewTodo::owned(text, owner.as_deref());
    if todo.text.is_empty() {
        bail!("the todo is empty — nothing written");
    }
    let place = match phase.map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => body::TodoPlace::Phase(name.to_string()),
        None => body::TodoPlace::End,
    };
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::add_todos_with(
        &project_info::pinfo_path(&project.path),
        std::slice::from_ref(&todo),
        &place,
    )?;
    Ok(todo.owner)
}

/// Add an open todo under a `### phase` label, opening the label and the
/// section as needed (`body::add_todo_in`). `None` is the plain append.
pub fn add_todo_in(project: &Project, text: &str, phase: Option<&str>) -> Result<()> {
    add_todos_in(project, &[text.to_string()], phase)
}

/// Add several open todos, in order, where `add_todo_in` would put one, in
/// one write — a pasted list lands whole or not at all
/// (`body::add_todos_in`). Empty texts are skipped; one with a line break
/// refuses the lot.
pub fn add_todos_in(project: &Project, texts: &[String], phase: Option<&str>) -> Result<()> {
    let place = match phase.map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => body::TodoPlace::Phase(name.to_string()),
        None => body::TodoPlace::End,
    };
    add_todos_at(project, texts, &place).map(|_| ())
}

/// Add several open todos at `place`, in one write, answering the ordinal
/// the first of them got (`body::add_todos_at`).
pub fn add_todos_at(project: &Project, texts: &[String], place: &body::TodoPlace) -> Result<usize> {
    if texts.iter().any(|text| text.contains(['\n', '\r'])) {
        bail!("a todo is one line");
    }
    if texts.iter().all(|text| text.trim().is_empty()) {
        bail!("the todo is empty — nothing written");
    }
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let project = library::revalidate_project(&config, project)?;
    body::add_todos_at(&project_info::pinfo_path(&project.path), texts, place)
}

/// Rename a project's folder, asking first what uses it, as `guard` says
/// (`core::holders`).
pub fn rename(
    project: &Project,
    folder: &str,
    guard: &crate::core::holders::Guard,
) -> Result<library::Renamed> {
    library::rename_project_configured(project, folder, guard)
}

pub fn unregister(project: &Project) -> Result<()> {
    library::unregister_project_configured(project)
}

/// Delete a project, asking first what uses it, as `guard` says; answers
/// what the delete went past.
pub fn delete(project: &Project, guard: &crate::core::holders::Guard) -> Result<Vec<String>> {
    library::delete_project_guarded(project, guard)
}

/// Move a project, asking first what uses it, as `guard` says.
pub fn move_project(
    project: &Project,
    target: &Path,
    guard: &crate::core::holders::Guard,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<MoveOutcome> {
    crate::core::move_engine::move_project_with_outcome(project, target, guard, progress, cancel)
}

/// Copy a project to a folder outside the library, keeping its id.
///
/// The application entry point, like `move_project`: `copy_engine` takes the
/// lock, reloads the configuration under it, revalidates the source and checks
/// the destination against that fresh snapshot.
pub fn copy_project(
    project: &Project,
    destination: &Path,
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<crate::core::copy_engine::CopyOutcome> {
    crate::core::copy_engine::copy_project_configured(project, destination, progress, cancel)
}

/// Recover scoped v2 work and report what could not be settled automatically.
///
/// The configuration is loaded before the pass rather than defaulted: which
/// bases get walked is the whole question, and answering it with defaults would
/// report a clean library because it looked in the wrong place.
pub fn reconcile() -> Result<crate::core::provisioning::ReconcileReport> {
    // Loaded here only to fail loudly; the pass itself reloads it beneath the
    // lock.
    Config::load()?;
    Ok(crate::core::provisioning::reconcile_locked())
}

/// Settle an item that needs a person (`core::attention`), as they chose,
/// under the data lock and against freshly loaded configuration.
pub fn resolve_attention(
    path: &std::path::Path,
    action: crate::core::attention::Action,
) -> Result<String> {
    let _data_lock = crate::util::lockfile::DataLock::acquire()?;
    let config = Config::load()?;
    crate::core::attention::resolve(&config, path, action)
}

/// [`reconcile`], saying how far it has got and stopping between items, or
/// inside a removal, when `cancel` is set. A cancelled pass still returns its
/// report — what it finished is finished — with `cancelled` set. A paused
/// move it would resume is asked about what uses its folder first, leaving
/// out `asking` — whoever asked for the reconcile.
pub fn reconcile_with(
    asking: &[crate::core::holders::Asking],
    progress: &Mutex<Progress>,
    cancel: &AtomicBool,
) -> Result<crate::core::provisioning::ReconcileReport> {
    let result = Config::load().map(|_| {
        crate::core::provisioning::reconcile_locked_with(
            crate::core::progress::Ticker::new(progress, cancel),
            asking,
        )
    });
    crate::core::progress::settle(progress, cancel, &result);
    if let Ok(report) = &result
        && report.cancelled
    {
        progress.lock().unwrap_or_else(|e| e.into_inner()).status =
            crate::core::assets::JobStatus::Cancelled;
    }
    result
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

pub fn update_config(mutator: impl FnOnce(&mut Config) -> Result<()>) -> Result<Config> {
    let _mutation_lock = DataLock::acquire()?;
    let mut config = Config::load()?;
    mutator(&mut config)?;
    config.save()?;
    Ok(config)
}

#[derive(Debug)]
pub struct CounterOutcome {
    pub config: Config,
    pub value: u64,
}

pub fn converge_counter() -> Result<CounterOutcome> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let value = Counters::converge(&config);
    Ok(CounterOutcome { config, value })
}

pub fn set_counter(value: u64) -> Result<CounterOutcome> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    let floor = Counters::floor(&config);
    if value <= floor {
        bail!("the counter cannot go below {floor}; pass a value above {floor} to raise it");
    }
    if value > Counters::MAX_VALUE {
        bail!(
            "the counter cannot go above {}; the next create would have no ID to mint",
            Counters::MAX_VALUE
        );
    }
    Counters::record(&config, &config.resolve_base_dir(), value);
    Ok(CounterOutcome {
        value: Counters::floor(&config),
        config,
    })
}

pub fn reindex() -> Result<(Config, usize)> {
    let _mutation_lock = DataLock::acquire()?;
    let config = Config::load()?;
    backfill_id_numbers(&config);
    let total = library::reindex(&config);
    Ok((config, total))
}

/// Record the number behind each project's id, for projects written before
/// `Metadata::id_number` existed.
///
/// **Here and not on the counter's path**, which runs on every create and
/// preview and would load a template per row, with no answer for a project
/// whose template is gone or never was — and a guess that reads too *low*
/// mints a duplicate id (`src/core/CLAUDE.md` › Create, apply, register).
/// Reindex already holds the lock, and a project it cannot resolve keeps the
/// parse fallback.
fn backfill_id_numbers(config: &Config) {
    for project in library::discover(config) {
        if project.id_number.is_some() {
            continue;
        }
        // Only a template that still exists and whose prefix really does
        // prefix this id can say where the digits begin.
        let Ok(template) = crate::core::template::find_by_slug(&project.template) else {
            continue;
        };
        let prefix = &template.id.prefix;
        let Some(digits) = project.id.strip_prefix(prefix.as_str()) else {
            continue;
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(value) = digits.parse::<u64>() else {
            continue;
        };
        let pinfo = crate::core::project_info::pinfo_path(&project.path);
        if !pinfo.is_file() {
            continue;
        }
        if let Err(err) = crate::core::project_info::write_frontmatter(&pinfo, |meta| {
            meta.id_number = Some(value);
        }) {
            crate::util::diag::warn(format!(
                "could not record the id number for {}: {err:#}",
                project.id
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

/// Persist a template, optionally renaming its directory first.
///
/// The one way to write a template. `Template::save_to_file` is `pub(crate)`
/// so that stays true: a surface that writes a manifest itself writes it with
/// no lock held, and a create running in another terminal can read half of it.
///
/// `original_slug` is the slug the template was **loaded** under. When it
/// differs from `template.slug` the directory is renamed before the manifest is
/// written — the builder's edit mode can change a slug, and without the rename
/// the new manifest lands in a fresh directory while the old one stays behind
/// as a second, stale template with the same contents.
///
/// Returns the manifest path.
pub fn save_template(template: &Template, original_slug: Option<&str>) -> Result<PathBuf> {
    let _mutation_lock = DataLock::acquire()?;

    // Validate before anything moves. `save_to_file` validates too, but a
    // rename that happened first would have to be undone.
    template.validate()?;
    let slug = crate::core::validated::TemplateSlug::parse(&template.slug)?;
    let dir = crate::util::paths::template_dir(slug.as_str());

    // **A save may land on a directory that already exists only when the
    // template was loaded from that very slug** — that, and only that, is an
    // edit in place. Everything else is a collision reached by one door or the
    // other: a rename onto an occupied slug, or a *new* template typed onto
    // one. A new template carries `None`, so a check that lives inside
    // `if let Some(original)` lets `general` typed as a new slug overwrite the
    // bundled template whole.
    let manifest = crate::util::paths::template_manifest(slug.as_str());
    let loaded_here = match original_slug {
        Some(original) => {
            crate::core::validated::TemplateSlug::parse(original)?.as_str() == slug.as_str()
        }
        None => false,
    };
    // **A manifest, not a directory**: `load_all` reads only subdirectories
    // that hold a `template.yaml`, so that file is what makes a template a
    // template. A bare directory is a leftover — a `from-folder` that failed
    // part way, or one somebody made by hand — and refusing to save into it
    // would leave a slug nothing could ever claim.
    if manifest.exists() && !loaded_here {
        match original_slug {
            Some(original) => {
                bail!("template '{slug}' already exists — rename '{original}' to something else")
            }
            None => bail!(
                "template '{slug}' already exists — edit it with `fastf template edit {slug}`, \
                 or give the new template another slug"
            ),
        }
    }

    if let Some(original) = original_slug {
        let original = crate::core::validated::TemplateSlug::parse(original)?;
        if original.as_str() != slug.as_str() {
            let from = crate::util::paths::template_dir(original.as_str());
            if from.exists() {
                // The destination has no manifest or we would have bailed
                // above, but the rename still needs the path itself free.
                if dir.exists() {
                    bail!(
                        "template '{slug}' already exists — rename '{original}' to something else"
                    );
                }
                crate::util::fs_retry::rename_dir(&from, &dir)
                    .with_context(|| format!("renaming template '{original}' to '{slug}'"))?;
            }
        }
    }

    template.save_to_file(&manifest)?;
    Ok(manifest)
}

/// Remove a template directory and everything bundled in it.
///
/// The caller confirms first, outside the lock — `DataLock` is not reentrant
/// and must never be held across a prompt.
pub fn delete_template(slug: &str) -> Result<()> {
    let _mutation_lock = DataLock::acquire()?;

    let slug = crate::core::validated::TemplateSlug::parse(slug)?;
    let dir = crate::util::paths::template_dir(slug.as_str());

    // A recursive delete follows what it is pointed at. The template directory
    // must be a real directory sitting directly under the templates directory —
    // never a link, whose target is somewhere this has no business removing.
    crate::util::paths::require_real_directory(&dir, "template directory")?;
    if dir.parent() != Some(crate::util::paths::templates_dir().as_path()) {
        bail!(
            "refusing to delete {}: it is not directly inside the templates directory",
            crate::util::paths::display_path(&dir)
        );
    }

    crate::util::fs_retry::remove_dir_all(&dir)
        .with_context(|| format!("deleting template '{slug}'"))?;
    Ok(())
}

pub fn template_from_folder(
    source: &Path,
    slug: &str,
    force: bool,
    bundle_assets: bool,
) -> Result<crate::core::template_import::FromFolderReport> {
    let _mutation_lock = DataLock::acquire()?;
    crate::core::template_import::from_folder(source, slug, force, bundle_assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Renaming a template waits for a folder held for a moment.** Its folder
    /// is the template, so a new slug is a folder rename, and Windows renames
    /// no folder while a file in it is open; 0.8 s is past the file rename's
    /// schedule and inside the folder one.
    #[cfg(windows)]
    #[test]
    fn a_templates_rename_waits_for_a_folder_held_for_a_moment() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        let (_guard, _sandbox) = crate::util::test_env::EnvGuard::sandbox();
        let mut template = Template {
            name: "Album".to_string(),
            slug: "album".to_string(),
            naming_pattern: "{id}".to_string(),
            ..Template::default()
        };
        save_template(&template, None).unwrap();
        let bundled = crate::util::paths::template_dir("album").join("files");
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("cover.psd"), vec![5_u8; 4096]).unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(bundled.join("cover.psd"))
            .unwrap();
        let letting_go = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(800));
            drop(held);
        });

        template.slug = "record".to_string();
        let saved = save_template(&template, Some("album"));
        letting_go.join().unwrap();

        saved.expect("the folder was let go inside the folder schedule");
        let renamed = crate::util::paths::template_dir("record");
        assert!(renamed.join("files").join("cover.psd").is_file());
        assert!(renamed.join("template.yaml").is_file());
        assert!(!crate::util::paths::template_dir("album").exists());
    }

    #[test]
    fn resolve_created_rejects_invalid_dates() {
        let temp = tempfile::tempdir().unwrap();
        assert!(resolve_created(temp.path(), false, Some("not-a-date")).is_err());
        assert_eq!(
            resolve_created(temp.path(), false, Some("2026-05-13")).unwrap(),
            "2026-05-13T00:00:00Z"
        );
    }
}
