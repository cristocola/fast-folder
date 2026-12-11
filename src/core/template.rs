use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::validated::{SafeRelativePath, TemplateSlug};
use crate::util::paths;

// ---------------------------------------------------------------------------
// Template structs
// ---------------------------------------------------------------------------

// `PartialEq`/`Eq` because the guided app's builder holds a scratch template
// and the runtime is handed one to save: an `Effect` is compared in the update
// tests, so everything an effect can carry has to be.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,

    /// Pattern for the project folder name.
    /// Tokens: {date} {YYYY} {MM} {DD} {id} + any variable slug.
    pub naming_pattern: String,

    #[serde(default)]
    pub id: IdConfig,

    #[serde(default)]
    pub variables: Vec<Variable>,

    #[serde(default)]
    pub structure: Vec<FolderNode>,

    /// Glob patterns (relative to `files/`) whose files are copied **verbatim**
    /// even when they look like text — use this to preserve literal `{braces}`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verbatim: Vec<String>,

    /// Glob patterns (relative to `files/`) that are **never** copied
    /// (e.g. `.DS_Store`, `*.tmp`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,

    /// In-memory snapshot of the template's UTF-8 text files, loaded from the
    /// `files/` subtree. **Not** serialized into `template.yaml` — the `files/`
    /// directory on disk is the single source of truth. This buffer exists only
    /// so the editors/previews can show and round-trip text files; the copy
    /// engine (`core::assets`) always walks the real directory.
    #[serde(skip)]
    pub files: Vec<FileEntry>,

    /// The template's own directory (`templates/<slug>/`). Set at load time so
    /// callers can find the `files/` subtree. Not serialized.
    #[serde(skip)]
    pub dir: PathBuf,

    /// What the manifest's `slug:` said, when the directory it sits in is
    /// called something else and won.
    ///
    /// `None` in every ordinary case, which is every template fastf has ever
    /// written. Kept so `template show` can say the two disagree, at the one
    /// moment a person is looking at that template — see [`Self::load_with`].
    #[serde(skip)]
    pub declared_slug: Option<String>,

    /// Optional per-template post-create actions (override the global config).
    /// `None` = fall back to `config.toml`'s `post_create` block.
    #[serde(default)]
    pub post_create: Option<crate::core::post_create::PostCreate>,

    /// Literal tags every project from this template receives automatically.
    /// Free-form strings (e.g. `"creative"`, `"music-video"`).
    #[serde(default)]
    pub tags: Vec<String>,

    /// Variable slugs whose resolved values should become hierarchical tags of
    /// the form `slug/value` (e.g. `tag_from: [client_type]` → `client_type/Indie`).
    /// Values that are empty after variable collection are skipped.
    #[serde(default)]
    pub tag_from: Vec<String>,

    /// The task list every project from this template starts with, written
    /// into `## Todo` at create time. Empty for a template that hands out no
    /// tasks, which is every template that does not say otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todo: Vec<TodoBlock>,
}

/// One phase of a template's starter task list.
///
/// A block with no `phase` writes its tasks bare, which a list keeps above
/// its first label; a block with no `tasks` writes the label alone, which is
/// how a template hands out an empty `### Other` for whatever comes up.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct TodoBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<String>,
}

fn default_version() -> String {
    "1".to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct IdConfig {
    #[serde(default = "default_id_prefix")]
    pub prefix: String,
    #[serde(default = "default_id_digits")]
    pub digits: usize,
}

/// The widest zero-padding an `id.digits` may ask for.
///
/// Twelve, because that is the number of digits in `Counters::MAX_VALUE`: every
/// value the counter can reach renders inside its own template's width, so a
/// project's ID never grows a column late in the library's life.
pub const MAX_ID_DIGITS: usize = 12;

fn default_id_prefix() -> String {
    "ID".to_string()
}
fn default_id_digits() -> usize {
    4
}

impl Default for IdConfig {
    fn default() -> Self {
        Self {
            prefix: default_id_prefix(),
            digits: default_id_digits(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Variable {
    pub slug: String,
    pub label: String,
    #[serde(rename = "type", default = "default_var_type")]
    pub var_type: VarType,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub transform: Transform,
}

fn default_var_type() -> VarType {
    VarType::Text
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VarType {
    Text,
    Select,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Transform {
    #[default]
    None,
    TitleUnderscore,
    UpperUnderscore,
    LowerUnderscore,
}

// `PartialEq`/`Eq` so a `DryRunReport` can be compared in a test: a preview is
// data, and comparing two of them is how the interpolation is checked.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FolderNode {
    pub name: String,
    #[serde(default)]
    pub children: Vec<FolderNode>,
}

/// Whether loading a template should read the text under `files/` into memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileBuffer {
    /// Read every UTF-8 file up to `TEXT_MAX_BYTES` into `Template::files`.
    /// Needed by the editors, the previews and `apply`'s variable detection.
    Load,
    /// Leave `Template::files` empty. `files/` on disk is the create spec, and
    /// the copy engine always walks the real directory, so a skipped buffer
    /// changes nothing about what a create produces.
    Skip,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    /// Inline template content with {token} interpolation.
    #[serde(default)]
    pub template: String,
    /// Raw content (no interpolation).
    #[serde(default)]
    pub content: String,
}

// ---------------------------------------------------------------------------
// Load / save / list
// ---------------------------------------------------------------------------

impl Template {
    /// The `slug/value` tags this template derives from a project's variables.
    ///
    /// **The one definition**: a create, a register and a `tag reauto` all
    /// derive through it, so re-deriving replaces exactly the set a create
    /// wrote — never "every tag under a `tag_from` namespace", which is wider.
    ///
    /// `lookup` answers with the project's value for a slug. A slug with no
    /// value, or an empty one, derives nothing: a bare `slug/` is not a tag.
    pub fn auto_tags<'a>(&self, lookup: impl Fn(&str) -> Option<&'a str>) -> Vec<String> {
        self.tag_from
            .iter()
            .filter_map(|slug| {
                let value = lookup(slug)?;
                (!value.is_empty()).then(|| format!("{slug}/{value}"))
            })
            .collect()
    }

    /// Every top-level `template.yaml` key this struct is authoritative for.
    ///
    /// Two of them are never serialized and are listed anyway. `files` is a
    /// pre-v0.8 flat block: since the `files/` directory became the spec, such a
    /// block is ignored on load, and it must keep being *dropped* on save rather
    /// than surviving as an unknown key that no longer means anything. `dir` is
    /// an in-memory convenience that never belonged in a manifest. Kept honest by
    /// `owned_keys_covers_every_serialized_field`.
    pub const OWNED_KEYS: &'static [&'static str] = &[
        "name",
        "slug",
        "description",
        "version",
        "naming_pattern",
        "id",
        "variables",
        "structure",
        "verbatim",
        "exclude",
        "post_create",
        "tags",
        "tag_from",
        "todo",
        "files",
        "dir",
    ];

    /// The `files/` subtree of this template (the spec reproduced into projects).
    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }

    /// Whether applying this template has any question to ask.
    ///
    /// **A file that will not be interpolated cannot need a variable**: an
    /// `exclude`d `.DS_Store`, a `verbatim` file whose `{braces}` are meant
    /// literally, or a plain README with no token in it asks nothing, since no
    /// answer would be used.
    ///
    /// Three things can carry a token: a folder in `structure`, a file's name,
    /// and an interpolated file's body. This asks about exactly those.
    pub fn interpolates_anything(&self) -> bool {
        self.interpolates("{")
    }

    /// Whether `token` is anywhere this template would render it: the same
    /// three places, by the same rules. `{id}` in a file the template
    /// excludes, or in the body of one it copies verbatim, is never written.
    pub fn interpolates(&self, token: &str) -> bool {
        fn in_structure(nodes: &[FolderNode], token: &str) -> bool {
            nodes
                .iter()
                .any(|n| n.name.contains(token) || in_structure(&n.children, token))
        }
        in_structure(&self.structure, token)
            || self.files.iter().any(|f| {
                if crate::core::assets::is_excluded(&f.path, &self.exclude) {
                    return false;
                }
                // A name token is substituted whatever the body's fate is:
                // `verbatim` is about contents, not about where a file lands.
                f.path.contains(token)
                    || (!crate::core::assets::is_verbatim(&f.path, &self.verbatim)
                        && f.template.contains(token))
            })
    }

    /// Load a template from its `template.yaml` manifest. The manifest holds
    /// metadata only; the sibling `files/` directory holds the actual spec. The
    /// UTF-8 text files under `files/` are scanned into the in-memory `files`
    /// buffer (for editors/previews); binaries stay on disk only.
    pub fn load_from_file(path: &Path) -> Result<Self> {
        Self::load_with(path, FileBuffer::Load)
    }

    /// [`load_from_file`](Self::load_from_file), choosing whether to read the
    /// text files under `files/` into the in-memory buffer.
    ///
    /// Listing templates does not need their contents: `fastf template list`,
    /// `fastf id show` and the template picker print a name and a description,
    /// and reading every UTF-8 file of every template for that is work nobody
    /// asked for.
    pub fn load_with(path: &Path, buffer: FileBuffer) -> Result<Self> {
        crate::util::trace::hit("template_load");
        let raw = fs::read_to_string(path).with_context(|| {
            format!(
                "reading template {}",
                crate::util::paths::display_path(path)
            )
        })?;
        // Strip a UTF-8 BOM. Notepad, PowerShell's `Out-File -Encoding utf8`,
        // and plenty of other Windows editors add one by default, and the parser
        // then fails with a thoroughly misleading `missing field \`slug\``
        // pointing at line 1 column 2 — while `slug` is sitting right there.
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let mut t: Self = crate::util::yaml::from_str(raw).with_context(|| {
            format!(
                "parsing template {}\n  (if you edited this file on Windows, \
                 check it is saved as UTF-8 without a BOM)",
                crate::util::paths::display_path(path)
            )
        })?;
        t.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        // **The directory is the template's identity.** Every lookup in the
        // crate builds `templates/<slug>/template.yaml` from the slug —
        // `find_by_slug` is the only door — so a manifest whose `slug:`
        // disagrees with the folder it sits in would name a template `fastf
        // template list` prints and no command can open.
        //
        // Worse, a manifest field cannot be unique: two folders both declaring
        // `slug: general` would both list and both open as whichever came
        // first, creating from the wrong files with no error anywhere. A
        // directory name is unique by construction.
        //
        // fastf never writes this state: `save_template` writes to
        // `template_dir(slug)` and renames the old directory first, and
        // `from-folder` builds both from the slug. It arises through the door
        // the docs deliberately leave open — `cp -r templates/general
        // templates/my-kit` and edit half of it — so the repair keeps that
        // template working under the name every command accepts, and saving it
        // through fastf rewrites the manifest to agree.
        //
        // A directory name that is not a valid slug is unaddressable by
        // definition, so `validate()` below refuses it and `load_all` reports
        // it the way it reports any other unloadable manifest.
        if let Some(name) = t.dir.file_name().and_then(|n| n.to_str())
            && name != t.slug
        {
            t.declared_slug = Some(std::mem::replace(&mut t.slug, name.to_string()));
        }
        if buffer == FileBuffer::Load {
            t.scan_files();
        }
        // Silently strip file entries colliding with the reserved auto-gen
        // filename. fastf always owns PROJECT_INFO.md.
        t.strip_reserved_files();
        // The slug is the folder's name by now, so a refusal is the folder's:
        // say whose name it is, or the manifest's own (valid) `slug:` is blamed.
        TemplateSlug::parse(&t.slug).map_err(|error| {
            anyhow::anyhow!("the template folder's name is its slug, and {error}")
        })?;
        t.validate()?;
        Ok(t)
    }

    /// Read the UTF-8 text files under `files/` into the `files` buffer. Binary
    /// or oversize files are left on disk only (the copy engine handles them).
    fn scan_files(&mut self) {
        crate::util::trace::hit("template_file_scan");
        self.files.clear();
        let files_dir = self.files_dir();
        let entries = match crate::core::assets::walk(&files_dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries {
            // Only plain files carry editable text; dirs, links and special
            // files have nothing to scan into the buffer.
            if !entry.is_file() || entry.size > crate::core::assets::TEXT_MAX_BYTES {
                continue;
            }
            if let Ok(text) = fs::read_to_string(files_dir.join(&entry.os_rel)) {
                self.files.push(FileEntry {
                    path: entry.rel,
                    template: text,
                    content: String::new(),
                });
            }
        }
    }

    /// Persist a template in folder form: write `template.yaml` (metadata only)
    /// at `path` and flush the in-memory text `files` buffer into the sibling
    /// `files/` directory. Binaries already on disk are untouched.
    pub(crate) fn save_to_file(&self, path: &Path) -> Result<()> {
        // Defense in depth: never persist a reserved-name file entry.
        let mut snapshot = self.clone();
        snapshot.strip_reserved_files();
        // Validation must precede even directory creation. A caller commonly
        // derives `path` from the slug, so creating its parent first would let
        // an invalid `../slug` cause a filesystem side effect before rejection.
        snapshot.validate()?;

        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        fs::create_dir_all(&dir)
            .with_context(|| format!("creating {}", crate::util::paths::display_path(&dir)))?;

        // `template.yaml` is a file the user owns and may have keys in it that
        // this build knows nothing about. Merge onto what is already there so an
        // editor save is an edit, not a rewrite that silently deletes them.
        let raw = match fs::read_to_string(path) {
            Ok(existing) => crate::util::yaml::to_string_preserving_unknown(
                &snapshot,
                &existing,
                Template::OWNED_KEYS,
            )
            .context("serializing template")?,
            // No manifest yet: a new template, with nothing to preserve.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                crate::util::yaml::to_string(&snapshot).context("serializing template")?
            }
            // Anything else — EACCES, EIO, a directory where the manifest
            // should be, invalid UTF-8 — is a manifest that exists and could
            // not be read. Treating that as "new template" would write a fresh
            // file over it, discarding every unknown key the user owns. Refuse
            // instead: the failure is recoverable, the overwrite is not.
            Err(err) => {
                return Err(err).with_context(|| {
                    format!(
                        "refusing to replace an unreadable manifest at {}",
                        crate::util::paths::display_path(path)
                    )
                });
            }
        };
        // Atomic: a manifest truncated by a crash is a template that no longer
        // loads, and `load_all` is what every create reads.
        crate::util::atomic::write(path, raw)
            .with_context(|| format!("writing {}", crate::util::paths::display_path(path)))?;
        crate::util::faults::check("template:mid-save")?;

        // Flush text files into files/. Uses `path`'s parent (authoritative)
        // rather than `self.dir`, which may be unset on an in-memory template.
        let files_dir = dir.join("files");
        if !snapshot.files.is_empty() {
            fs::create_dir_all(&files_dir).with_context(|| {
                format!("creating {}", crate::util::paths::display_path(&files_dir))
            })?;
        }
        for f in &snapshot.files {
            let rel = crate::core::validated::SafeRelativePath::parse(&f.path)?;
            // Lexically safe above; physically checked here, right before the
            // write, so an existing `files/docs -> /outside` is refused rather
            // than written through.
            let dest = crate::util::paths::contained_destination(&files_dir, &rel.to_path_buf())?;
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("creating {}", crate::util::paths::display_path(parent))
                })?;
            }
            let content = if !f.template.is_empty() {
                &f.template
            } else {
                &f.content
            };
            crate::util::atomic::write(&dest, content)
                .with_context(|| format!("writing {}", crate::util::paths::display_path(&dest)))?;
        }
        Ok(())
    }

    /// Remove file entries whose path collides with the reserved auto-gen
    /// metadata filename (PROJECT_INFO.md at the project root, case-insensitive).
    /// Called from `load_from_file` and `save_to_file` — fastf always owns that
    /// file, so a template-defined version would just get overwritten.
    pub(crate) fn strip_reserved_files(&mut self) {
        self.files
            .retain(|f| !crate::core::project_info::path_is_reserved(&f.path));
    }

    pub fn validate(&self) -> Result<()> {
        TemplateSlug::parse(&self.slug).context("template has invalid slug")?;
        if self.name.is_empty() {
            bail!("template 'name' is required");
        }
        if self.naming_pattern.is_empty() {
            bail!("template 'naming_pattern' is required");
        }
        // A pattern beginning with '.' renders a dot-prefixed folder name, and
        // discovery skips those. `ProjectFolderName` catches it at create time
        // too, but catching it here means the template is refused when it is
        // saved — before any project has been built from it.
        if self.naming_pattern.starts_with('.') {
            bail!(
                "template 'naming_pattern' may not start with '.' (got '{}'): \
                 fastf would not see the projects it names",
                self.naming_pattern
            );
        }
        // Register recovers a project's ID from a folder name by looking for
        // `<prefix><digits>` (`naming::parse_id_token`). With an empty prefix
        // that match degenerates to "any trailing digits", so `Album_2024` would
        // register as ID 2024.
        if self.id.prefix.is_empty() {
            bail!("template 'id.prefix' is required — it is what makes an ID token recognizable");
        }
        // Upper bound is `Counters::MAX_VALUE`'s width: past it a rendered ID is
        // wider than its own template says, and the zero-padding stops meaning
        // anything.
        if self.id.digits < 1 || self.id.digits > MAX_ID_DIGITS {
            bail!(
                "template 'id.digits' must be between 1 and {MAX_ID_DIGITS} (got {})",
                self.id.digits
            );
        }
        // Check for duplicate variable slugs
        let mut seen = std::collections::HashSet::new();
        for v in &self.variables {
            if !seen.insert(&v.slug) {
                bail!("duplicate variable slug '{}'", v.slug);
            }
        }
        // Reject file paths that escape the project root (absolute, `..`, etc.).
        let mut file_paths = std::collections::HashSet::new();
        for f in &self.files {
            SafeRelativePath::parse(&f.path)
                .with_context(|| format!("template '{}' has invalid file path", self.slug))?;
            if !file_paths.insert(&f.path) {
                bail!(
                    "duplicate file path '{}' in template '{}'",
                    f.path,
                    self.slug
                );
            }
        }
        validate_structure(&self.structure, &self.slug)?;
        // The same rules `body::add_todo_in` enforces, enforced when the
        // template is saved rather than when a project is created from it.
        for block in &self.todo {
            if block
                .phase
                .as_ref()
                .is_some_and(|p| p.trim().is_empty() || p.contains(['\n', '\r']))
            {
                bail!(
                    "template '{}' has a todo phase that is empty or more than one line",
                    self.slug
                );
            }
            for task in &block.tasks {
                if task.trim().is_empty() || task.contains(['\n', '\r']) {
                    bail!(
                        "template '{}' has a todo that is empty or more than one line",
                        self.slug
                    );
                }
            }
        }
        // tag_from entries must reference declared variable slugs.
        let var_slugs: std::collections::HashSet<&str> =
            self.variables.iter().map(|v| v.slug.as_str()).collect();
        for slug in &self.tag_from {
            if !var_slugs.contains(slug.as_str()) {
                bail!(
                    "tag_from slug '{}' is not a declared variable in template '{}'",
                    slug,
                    self.slug
                );
            }
        }
        Ok(())
    }
}

/// Load all templates from the templates directory. Each template is a folder
/// `templates/<slug>/` containing a `template.yaml` manifest.
pub fn load_all() -> Result<Vec<Template>> {
    let dir = paths::templates_dir();
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut templates = Vec::new();
    for entry in fs::read_dir(&dir).with_context(|| {
        format!(
            "reading templates dir {}",
            crate::util::paths::display_path(&dir)
        )
    })? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest = path.join("template.yaml");
        if !manifest.exists() {
            continue;
        }
        // Names and descriptions only: `load_all`'s callers list, pick and
        // count templates. Anything that edits or previews one loads it again.
        match Template::load_with(&manifest, FileBuffer::Skip) {
            Ok(t) => templates.push(t),
            Err(e) => crate::util::diag::warn(format!(
                "skipping {}: {}",
                crate::util::paths::display_path(&manifest),
                e
            )),
        }
    }
    templates.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(templates)
}

/// Find a template by slug.
pub fn find_by_slug(slug: &str) -> Result<Template> {
    let slug = TemplateSlug::parse(slug)?;
    let path = paths::template_manifest(slug.as_str());
    if !path.exists() {
        bail!(
            "template '{}' not found — run `fastf template list` to see available templates",
            slug
        );
    }
    Template::load_from_file(&path)
}

/// **The one bound on how deep a template's `structure:` may go**, and the
/// reason the five recursions over it elsewhere need none of their own.
///
/// `Template::load_with` and `save_to_file` both run `validate()`, so a
/// structure that gets past here is the only kind that exists in memory —
/// `structure_has_tokens`, `project::interpolated_structure`, `walk_structure`
/// and `create_structure` then walk something already known to be shallow
/// enough. Bounding it here rather than in each of them keeps the limit in one
/// place and refuses the manifest with a sentence instead of failing halfway
/// through a create.
///
/// The limit is `paths::MAX_WALK_DEPTH`, because these nodes become real
/// directories: a structure deeper than fastf's own walks could measure is one
/// it should not be creating. The check is made **as it descends**, so a
/// manifest deep enough to overflow the stack is refused rather than being
/// counted first.
fn validate_structure(nodes: &[FolderNode], template_slug: &str) -> Result<()> {
    validate_structure_at(nodes, template_slug, 0)
}

fn validate_structure_at(nodes: &[FolderNode], template_slug: &str, depth: usize) -> Result<()> {
    if depth >= crate::util::paths::MAX_WALK_DEPTH {
        bail!(
            "template '{}' nests its structure more than {} folders deep",
            template_slug,
            crate::util::paths::MAX_WALK_DEPTH
        );
    }
    for node in nodes {
        SafeRelativePath::parse(&node.name).with_context(|| {
            format!(
                "template '{}' has invalid structure path '{}'",
                template_slug, node.name
            )
        })?;
        validate_structure_at(&node.children, template_slug, depth + 1)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Transforms
// ---------------------------------------------------------------------------
//
// These live beside `Transform` rather than in `naming`, so `naming` never
// imports `template` for the enum and the two modules cannot come to need
// each other.

/// Apply a transform to a raw string value.
pub fn apply_transform(value: &str, transform: &Transform) -> String {
    match transform {
        Transform::None => value.to_string(),
        Transform::TitleUnderscore => to_title_underscore(value),
        Transform::UpperUnderscore => value.replace(' ', "_").to_uppercase(),
        Transform::LowerUnderscore => value.replace(' ', "_").to_lowercase(),
    }
}

/// "ariana grande" or "Ariana Grande" → "Ariana_Grande"
fn to_title_underscore(s: &str) -> String {
    s.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().to_string() + &chars.as_str().to_lowercase(),
            }
        })
        .collect::<Vec<_>>()
        .join("_")
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_title_underscore() {
        assert_eq!(super::to_title_underscore("ariana grande"), "Ariana_Grande");
        assert_eq!(super::to_title_underscore("Ariana Grande"), "Ariana_Grande");
        assert_eq!(super::to_title_underscore("ARIANA GRANDE"), "Ariana_Grande");
        assert_eq!(super::to_title_underscore("single"), "Single");
    }

    use super::*;

    fn minimal(slug: &str) -> Template {
        Template {
            name: "Minimal".to_string(),
            slug: slug.to_string(),
            naming_pattern: "{id}".to_string(),
            ..Template::default()
        }
    }

    /// A manifest that exists but cannot be **decoded** is never replaced:
    /// `read_to_string` fails with `InvalidData`, and a save that took that for
    /// a new template would write straight through it — taking every unknown
    /// key the user owns with it.
    ///
    /// Invalid UTF-8 is the honest fixture for that. No permissions to arrange,
    /// no root-runner exemption, and the file is genuinely replaceable, so the
    /// test can only pass because the code refuses.
    #[test]
    fn a_manifest_that_cannot_be_decoded_is_never_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = tmp.path().join("template.yaml");
        // Valid YAML shape, one invalid UTF-8 byte inside it.
        let original = b"name: Mine\nslug: mine\nnaming_pattern: \"{id}\"\nmy_own_key: \xff\n";
        std::fs::write(&manifest, original).unwrap();

        let error = minimal("mine")
            .save_to_file(&manifest)
            .expect_err("an undecodable manifest must not be overwritten")
            .to_string();
        assert!(
            error.contains("refusing to replace an unreadable manifest"),
            "unexpected error: {error}"
        );
        assert_eq!(
            std::fs::read(&manifest).unwrap(),
            original,
            "the manifest must be byte-identical after a refused save"
        );
    }

    /// The other shape of unreadable: something that is not a file at all.
    #[test]
    fn a_manifest_path_that_is_a_directory_is_never_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = tmp.path().join("template.yaml");
        std::fs::create_dir_all(&manifest).unwrap();
        std::fs::write(manifest.join("sentinel"), b"still here").unwrap();

        let error = minimal("blocked")
            .save_to_file(&manifest)
            .expect_err("an unreadable manifest must not be overwritten")
            .to_string();
        assert!(
            error.contains("refusing to replace an unreadable manifest"),
            "unexpected error: {error}"
        );
        assert!(manifest.is_dir(), "the existing entry must be left alone");
        assert!(manifest.join("sentinel").exists());
    }

    /// A pattern beginning with `.` renders an invisible folder. Refusing it at
    /// save time means no project is ever built from it.
    #[test]
    fn a_dot_prefixed_naming_pattern_is_refused() {
        let mut template = minimal("hidden");
        template.naming_pattern = ".{id}".to_string();
        let error = template.validate().unwrap_err().to_string();
        assert!(error.contains("may not start with '.'"), "{error}");
    }

    #[test]
    fn an_id_block_must_be_recognizable_and_renderable() {
        let mut template = minimal("ids");
        template.id.prefix = String::new();
        assert!(
            template
                .validate()
                .unwrap_err()
                .to_string()
                .contains("id.prefix"),
            "an empty prefix makes any trailing digits look like an ID token"
        );

        for digits in [0, MAX_ID_DIGITS + 1] {
            let mut template = minimal("ids");
            template.id.digits = digits;
            let error = template.validate().unwrap_err().to_string();
            assert!(error.contains("id.digits"), "digits {digits} gave: {error}");
        }

        for digits in [1, 4, MAX_ID_DIGITS] {
            let mut template = minimal("ids");
            template.id.digits = digits;
            template
                .validate()
                .unwrap_or_else(|error| panic!("digits {digits} should be accepted, got: {error}"));
        }
    }

    /// A token counts where the template would render it, and nowhere else.
    #[test]
    fn a_token_in_a_file_that_is_never_rendered_is_not_mentioned() {
        let file = |path: &str, body: &str| FileEntry {
            path: path.to_string(),
            template: body.to_string(),
            content: String::new(),
        };
        let mut template = Template {
            name: "T".to_string(),
            slug: "t".to_string(),
            naming_pattern: "{name}".to_string(),
            exclude: vec!["*.tmp".to_string()],
            verbatim: vec!["*.j2".to_string()],
            files: vec![
                file("scratch.tmp", "made for {id}"),
                file("layout.j2", "{id} is the engine's own token here"),
            ],
            ..Template::default()
        };
        assert!(!template.interpolates("{id}"));
        assert!(!template.interpolates_anything());

        template
            .files
            .push(file("{id}_notes.j2", "kept as written"));
        assert!(
            template.interpolates("{id}"),
            "a verbatim file's name is rendered"
        );
        template.files.pop();

        template.files.push(file("README.md", "Project {id}"));
        assert!(template.interpolates("{id}"));
    }

    /// A save that empties the starter todos takes the block out of the
    /// manifest, and a key fastf does not own stays where it was.
    #[test]
    fn a_save_without_todos_takes_the_block_out_of_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("template.yaml");
        let mut template = Template {
            name: "Edit".to_string(),
            slug: "edit".to_string(),
            naming_pattern: "{id}".to_string(),
            todo: vec![TodoBlock {
                phase: Some("Edit".to_string()),
                tasks: vec!["Rough cut".to_string()],
            }],
            ..Template::default()
        };
        template.save_to_file(&manifest).unwrap();
        let mut written = fs::read_to_string(&manifest).unwrap();
        assert!(written.contains("Rough cut"), "{written}");
        written.push_str("studio_note: keep me\n");
        fs::write(&manifest, written).unwrap();

        template.todo.clear();
        template.save_to_file(&manifest).unwrap();
        let written = fs::read_to_string(&manifest).unwrap();
        assert!(!written.contains("todo"), "{written}");
        assert!(!written.contains("Rough cut"), "{written}");
        assert!(written.contains("studio_note: keep me"), "{written}");
    }

    /// A field added to `Template` without being added to `OWNED_KEYS` would be
    /// preserved from the old manifest instead of updated, so an edit made in the
    /// TUI builder would appear to save and change nothing.
    #[test]
    fn owned_keys_covers_every_serialized_field() {
        // Populated so nothing is skipped: `verbatim`, `exclude` and `todo`
        // are omitted when empty, and the two `#[serde(skip)]` fields never
        // appear at all.
        let tmpl = Template {
            name: "T".to_string(),
            slug: "t".to_string(),
            naming_pattern: "{id}".to_string(),
            verbatim: vec!["*.png".to_string()],
            exclude: vec!["*.tmp".to_string()],
            todo: vec![TodoBlock {
                phase: Some("Edit".to_string()),
                tasks: vec!["Rough cut".to_string()],
            }],
            ..Template::default()
        };
        let serialized = crate::util::yaml::serialized_keys(&tmpl);
        for key in &serialized {
            assert!(
                Template::OWNED_KEYS.contains(&key.as_str()),
                "`{key}` is serialized into template.yaml but missing from OWNED_KEYS"
            );
        }
        // The two deliberately unserialized keys, listed so that a stale flat
        // `files:` block keeps being dropped rather than preserved.
        for key in ["files", "dir"] {
            assert!(Template::OWNED_KEYS.contains(&key));
            assert!(!serialized.contains(&key.to_string()));
        }
    }
}
