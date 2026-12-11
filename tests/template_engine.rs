//! The template engine: reserved names, the gallery, the `files/` subtree.

#![allow(clippy::field_reassign_with_default)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use fastf::core::{config::Config, counter::Counters, project, template};

mod common;

use common::env::with_fresh_install;
use common::fixtures::write_template;

/// This binary's lock over the process environment — see `common::env`.
static SERIAL: Mutex<()> = Mutex::new(());

fn sandboxed<R>(body: impl FnOnce(&Path) -> R) -> R {
    with_fresh_install(&SERIAL, body)
}

// ---------------------------------------------------------------------------
// PROJECT_INFO.md is a reserved fastf-managed filename.  Templates may declare
// it (e.g. old user-built templates from before the safety net), but the
// entry is silently stripped on load and save so the auto-gen always wins
// at write time.
// ---------------------------------------------------------------------------

#[test]
fn template_load_strips_reserved_project_info_entry() {
    sandboxed(|install| {
        // A `general.yaml` as an older builder wrote it: a real template with
        // a `PROJECT_INFO.md` file entry in it.
        let yaml = r#"name: General
slug: general
naming_pattern: "{id}_{title}"
id:
  prefix: ID
  digits: 4
variables:
  - slug: title
    label: Title
    type: text
    required: true
files:
  - path: PROJECT_INFO.md
    template: |
      Notes
  - path: NOTES.md
    content: |
      hand-edited
"#;
        write_template(install, "general", yaml);

        let t = template::find_by_slug("general").unwrap();
        // The reserved entry is gone; the NOTES.md entry survives.
        assert_eq!(
            t.files.len(),
            1,
            "expected only NOTES.md, got {:?}",
            t.files
        );
        assert_eq!(t.files[0].path, "NOTES.md");
    });
}

#[test]
fn template_save_strips_reserved_project_info_entry() {
    sandboxed(|install| {
        // Build a template in memory with a reserved entry and save it.
        // Save-time strip should rewrite the YAML without that entry.
        let mut t = template::Template::default();
        t.name = "x".to_string();
        t.slug = "x".to_string();
        t.naming_pattern = "{id}".to_string();
        t.files = vec![
            template::FileEntry {
                path: "PROJECT_INFO.md".to_string(),
                template: "ignored\n".to_string(),
                content: String::new(),
            },
            template::FileEntry {
                path: "KEEP.md".to_string(),
                template: String::new(),
                content: "yes\n".to_string(),
            },
        ];

        let dir = install.join("templates").join("x");
        let path = fastf::core::operations::save_template(&t, None).unwrap();
        assert_eq!(path, dir.join("template.yaml"));

        // Files live on disk now: the reserved root entry must not be flushed,
        // while KEEP.md is written into files/.
        assert!(
            !dir.join("files").join("PROJECT_INFO.md").exists(),
            "reserved PROJECT_INFO.md was written to files/"
        );
        assert!(
            dir.join("files").join("KEEP.md").exists(),
            "expected KEEP.md to be flushed into files/"
        );
    });
}

#[test]
fn template_file_content_interpolates_multiple_custom_variables() {
    // End-to-end: a placeholder file with three `{token}` markers (one used
    // twice) should produce the fully-substituted text in the created project.
    // Mirrors the user-facing example exactly.
    sandboxed(|install| {
        let yaml = r#"name: Greeting
slug: greeting
naming_pattern: "{id}_{project_name}"
id:
  prefix: ID
  digits: 4
variables:
  - slug: client_name
    label: Client name
    type: text
    required: true
  - slug: project_name
    label: Project name
    type: text
    required: true
  - slug: producer
    label: Producer
    type: text
    required: true
files:
  - path: NOTES.md
    template: |
      This is a project for {client_name}. Thank you {client_name} for working with us on {project_name}. Also thank you {producer}.
"#;
        write_template(install, "greeting", yaml);

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("greeting").unwrap();
        let mut vars = HashMap::new();
        vars.insert("client_name".to_string(), "John Doe".to_string());
        vars.insert("project_name".to_string(), "Amazing Project".to_string());
        vars.insert("producer".to_string(), "Steven Spielberg".to_string());

        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();

        let notes = fs::read_to_string(plan.root_path.join("NOTES.md")).unwrap();
        let expected = "This is a project for John Doe. Thank you John Doe for working with us on Amazing Project. Also thank you Steven Spielberg.\n";
        assert_eq!(notes, expected, "interpolation produced unexpected output");
    });
}

/// **The preview names the file the create writes.**
///
/// A template file called `pkg/__init__.py` carries no token, so there is no
/// vanished variable and nothing to clean up: a preview that runs each path
/// segment through the separator collapse anyway lists `pkg/init_.py` while
/// the copy writes `pkg/__init__.py`. A `structure:` entry named `__pycache__`
/// is the same case.
#[test]
fn a_literal_dunder_is_previewed_as_the_name_it_will_be_written_as() {
    sandboxed(|install| {
        let yaml = r#"name: Dunder
slug: dunder
naming_pattern: "{id}_{name}"
id:
  prefix: D
  digits: 3
variables:
  - slug: name
    label: Name
    type: text
    required: true
structure:
  - name: "__pycache__"
"#;
        let tdir = install.join("templates").join("dunder");
        fs::create_dir_all(tdir.join("files").join("pkg")).unwrap();
        fs::write(tdir.join("template.yaml"), yaml).unwrap();
        fs::write(tdir.join("files/pkg/__init__.py"), "# {name}\n").unwrap();

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("dunder").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "Aurora".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();

        // What the preview promises...
        let report = project::plan_report(&plan, &tmpl, &cfg);
        assert!(
            report.files.iter().any(|f| f == "pkg/__init__.py"),
            "the preview must name the real file, got {:?}",
            report.files
        );
        assert_eq!(
            report.structure.first().map(|n| n.name.as_str()),
            Some("__pycache__"),
            "and the real folder"
        );

        // ...is what the create delivers.
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();
        let root = &plan.root_path;
        assert!(
            root.join("pkg/__init__.py").is_file(),
            "the written file is the previewed one"
        );
        assert!(root.join("__pycache__").is_dir());
        assert!(
            !root.join("pkg/init_.py").exists(),
            "and the collapsed spelling was never a real path"
        );
    });
}

#[test]
fn copy_engine_handles_binary_verbatim_and_globs() {
    // The files/ subtree: interpolated text, byte-identical binaries, a
    // `verbatim` glob that preserves literal braces, and `exclude` globs.
    sandboxed(|install| {
        let yaml = r#"name: Assets
slug: assets
naming_pattern: "{id}_{name}"
id:
  prefix: A
  digits: 3
variables:
  - slug: name
    label: Name
    type: text
    required: true
    transform: title_underscore
verbatim: ["*.tmpl"]
exclude: [".DS_Store", "*.tmp"]
"#;
        let tdir = install.join("templates").join("assets");
        fs::create_dir_all(tdir.join("files")).unwrap();
        fs::write(tdir.join("template.yaml"), yaml).unwrap();
        fs::write(
            tdir.join("files").join("Note_{name}.md"),
            "Hello {name} ({id})\n",
        )
        .unwrap();
        let blob: [u8; 5] = [0x00, 0xFF, 0x10, 0x80, 0x07];
        fs::write(tdir.join("files").join("logo.bin"), blob).unwrap();
        fs::write(tdir.join("files").join("raw.tmpl"), "literal {name}\n").unwrap();
        fs::write(tdir.join("files").join(".DS_Store"), "junk").unwrap();
        fs::write(tdir.join("files").join("scratch.tmp"), "junk").unwrap();

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("assets").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "aurora".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();

        let root = &plan.root_path;
        // Name + contents interpolated (title_underscore → Aurora).
        assert_eq!(
            fs::read_to_string(root.join("Note_Aurora.md")).unwrap(),
            "Hello Aurora (A001)\n"
        );
        // Binary copied byte-for-byte.
        assert_eq!(fs::read(root.join("logo.bin")).unwrap(), blob);
        // verbatim glob: braces left literal.
        assert_eq!(
            fs::read_to_string(root.join("raw.tmpl")).unwrap(),
            "literal {name}\n"
        );
        // exclude globs: never copied.
        assert!(!root.join(".DS_Store").exists());
        assert!(!root.join("scratch.tmp").exists());
    });
}

#[test]
fn template_keeps_subfolder_project_info() {
    sandboxed(|install| {
        // PROJECT_INFO.md *in a subfolder* doesn't collide with the auto-gen
        // (which lives at the project root) — the reservation is leaf-only.
        let yaml = r#"name: subdoc
slug: subdoc
naming_pattern: "{id}"
files:
  - path: docs/PROJECT_INFO.md
    content: |
      sub-doc
"#;
        write_template(install, "subdoc", yaml);
        let t = template::find_by_slug("subdoc").unwrap();
        assert_eq!(t.files.len(), 1);
        assert_eq!(t.files[0].path, "docs/PROJECT_INFO.md");
    });
}

// ---------------------------------------------------------------------------
// Template writes go through core::operations, under the data lock
// ---------------------------------------------------------------------------

fn in_memory(slug: &str) -> template::Template {
    template::Template {
        name: "Fixture".to_string(),
        slug: slug.to_string(),
        naming_pattern: "{id}".to_string(),
        ..Default::default()
    }
}

/// The builder's edit mode can change a slug. A new manifest written into a
/// fresh directory leaves the old one behind — a second template with the same
/// contents under the old name — so `original_slug` renames instead.
#[test]
fn renaming_a_templates_slug_moves_its_directory_rather_than_duplicating_it() {
    sandboxed(|install| {
        use fastf::core::operations;

        let mut tmpl = in_memory("before");
        operations::save_template(&tmpl, None).unwrap();
        // A bundled file, so the rename has to carry the whole directory.
        let files = install.join("templates").join("before").join("files");
        fs::create_dir_all(&files).unwrap();
        fs::write(files.join("NOTES.md"), b"kept").unwrap();

        tmpl.slug = "after".to_string();
        let manifest = operations::save_template(&tmpl, Some("before")).unwrap();

        assert_eq!(manifest, install.join("templates/after/template.yaml"));
        assert!(
            !install.join("templates/before").exists(),
            "the old directory must be gone"
        );
        assert_eq!(
            fs::read_to_string(install.join("templates/after/files/NOTES.md")).unwrap(),
            "kept",
            "bundled files travel with the rename"
        );
        assert_eq!(
            template::load_all().unwrap().len(),
            1,
            "exactly one template"
        );
    });
}

/// Renaming onto a slug that already exists would silently merge two templates.
#[test]
fn renaming_a_template_onto_an_existing_slug_is_refused() {
    sandboxed(|install| {
        use fastf::core::operations;

        operations::save_template(&in_memory("keep"), None).unwrap();
        let mut moving = in_memory("moving");
        operations::save_template(&moving, None).unwrap();
        fs::write(install.join("templates/keep/sentinel"), b"untouched").unwrap();

        moving.slug = "keep".to_string();
        let error = operations::save_template(&moving, Some("moving"))
            .expect_err("the collision must be refused")
            .to_string();
        assert!(
            error.contains("already exists"),
            "unexpected error: {error}"
        );

        assert!(
            install.join("templates/moving").is_dir(),
            "the source stays put"
        );
        assert_eq!(
            fs::read_to_string(install.join("templates/keep/sentinel")).unwrap(),
            "untouched"
        );
    });
}

/// Saving a **new** template onto a slug that already exists is refused: a new
/// template has no `original_slug`, so the rename guard above never looks, and
/// typing `general` as the slug of a new template would replace the bundled
/// one — its variables, its structure and its naming pattern gone, with a
/// `✓ Saved` on the status line. Creating onto an occupied slug is the same
/// collision as renaming onto one, reached by the other door.
#[test]
fn a_new_template_may_not_overwrite_one_that_already_exists() {
    sandboxed(|install| {
        use fastf::core::operations;

        let mut existing = in_memory("general");
        existing.name = "The original".to_string();
        operations::save_template(&existing, None).unwrap();
        fs::create_dir_all(install.join("templates/general/files")).unwrap();
        fs::write(install.join("templates/general/files/BRIEF.md"), b"kept").unwrap();

        let mut newcomer = in_memory("general");
        newcomer.name = "The impostor".to_string();
        let error = operations::save_template(&newcomer, None)
            .expect_err("a new template must not land on an occupied slug")
            .to_string();
        assert!(
            error.contains("already exists"),
            "the refusal must name the collision: {error}"
        );

        assert_eq!(
            template::find_by_slug("general").unwrap().name,
            "The original",
            "the template on disk is untouched"
        );
        assert_eq!(
            fs::read_to_string(install.join("templates/general/files/BRIEF.md")).unwrap(),
            "kept",
            "and so are its bundled files"
        );
    });
}

/// Editing a template and saving it under its own slug is not a collision —
/// it is the ordinary case, and the guard above must not refuse it.
#[test]
fn editing_a_template_in_place_still_saves() {
    sandboxed(|_install| {
        use fastf::core::operations;

        let mut tmpl = in_memory("keeper");
        operations::save_template(&tmpl, None).unwrap();
        tmpl.name = "Renamed in place".to_string();
        operations::save_template(&tmpl, Some("keeper")).unwrap();

        assert_eq!(
            template::find_by_slug("keeper").unwrap().name,
            "Renamed in place"
        );
    });
}

#[test]
fn deleting_a_template_removes_its_directory_and_nothing_else() {
    sandboxed(|install| {
        use fastf::core::operations;

        operations::save_template(&in_memory("doomed"), None).unwrap();
        operations::save_template(&in_memory("spared"), None).unwrap();

        operations::delete_template("doomed").unwrap();
        assert!(!install.join("templates/doomed").exists());
        assert!(install.join("templates/spared").is_dir());

        // A slug that is not a template is refused, not silently ignored.
        assert!(operations::delete_template("doomed").is_err());
        // And a slug that is not a slug never becomes a path at all.
        assert!(operations::delete_template("../../etc").is_err());
    });
}

/// `remove_dir_all` follows what it is pointed at. A template directory that is
/// really a link to somewhere else must be refused, not walked into.
#[cfg(unix)]
#[test]
fn a_template_directory_that_is_a_link_is_never_deleted_through() {
    sandboxed(|install| {
        use fastf::core::operations;
        use std::os::unix::fs::symlink;

        let outside = install.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("precious.txt"), b"do not delete").unwrap();

        let linked = install.join("templates").join("linked");
        fs::create_dir_all(install.join("templates")).unwrap();
        symlink(&outside, &linked).unwrap();

        let error = operations::delete_template("linked")
            .expect_err("a linked template directory must be refused")
            .to_string();
        assert!(
            error.contains("not a real directory"),
            "unexpected error: {error}"
        );

        assert!(
            outside.join("precious.txt").exists(),
            "the link target must be untouched"
        );
        assert!(
            linked.exists(),
            "the link itself is left for its owner to remove"
        );
    });
}

/// **A dry run promises exactly what the create writes — previews included.**
///
/// The in-memory text buffer is every UTF-8 file under `files/` regardless of
/// any glob, because its job is to feed the editors. Previews read from it
/// answer "what will be written?" differently from "Files:": an excluded file
/// previewed with a body it will never have, and a `verbatim` file previewed
/// with its `{braces}` filled in — the opposite of what lands.
#[test]
fn a_dry_run_previews_only_the_files_the_create_writes() {
    sandboxed(|install| {
        let yaml = r#"name: Assets
slug: assets
naming_pattern: "{id}_{name}"
id:
  prefix: A
  digits: 3
variables:
  - slug: name
    label: Name
    type: text
    required: true
    transform: title_underscore
verbatim: ["*.tmpl"]
exclude: [".DS_Store", "*.tmp"]
"#;
        let tdir = install.join("templates").join("assets");
        fs::create_dir_all(tdir.join("files")).unwrap();
        fs::write(tdir.join("template.yaml"), yaml).unwrap();
        fs::write(
            tdir.join("files").join("Note_{name}.md"),
            "Hello {name} ({id})\n",
        )
        .unwrap();
        fs::write(tdir.join("files").join("raw.tmpl"), "literal {name}\n").unwrap();
        fs::write(tdir.join("files").join(".DS_Store"), "junk\n").unwrap();
        fs::write(tdir.join("files").join("scratch.tmp"), "junk\n").unwrap();

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("assets").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "aurora".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();

        let report = project::plan_report(&plan, &tmpl, &cfg);

        // Nothing excluded is promised, in either list.
        for junk in [".DS_Store", "scratch.tmp"] {
            assert!(
                !report.files.iter().any(|f| f == junk),
                "an excluded file is not written, so it is not listed: {:?}",
                report.files
            );
            assert!(
                !report.previews.iter().any(|p| p.path == junk),
                "nor previewed: {:?}",
                report.previews.iter().map(|p| &p.path).collect::<Vec<_>>()
            );
        }

        // A verbatim file reaches the project with its braces intact, and the
        // preview says so rather than showing a substitution that will not
        // happen.
        let raw = report
            .previews
            .iter()
            .find(|p| p.path == "raw.tmpl")
            .expect("the verbatim file is previewed");
        assert!(raw.verbatim, "and is marked as verbatim");
        assert_eq!(raw.lines, vec!["literal {name}".to_string()]);

        // An interpolated one is previewed as it will be written.
        let note = report
            .previews
            .iter()
            .find(|p| p.path == "Note_Aurora.md")
            .expect("the interpolated file is previewed under its rendered name");
        assert!(!note.verbatim);
        assert_eq!(note.lines, vec!["Hello Aurora (A001)".to_string()]);

        // Every previewed file is a file the create was going to write...
        for preview in &report.previews {
            assert!(
                report.files.contains(&preview.path),
                "{} was previewed but not listed: {:?}",
                preview.path,
                report.files
            );
        }

        // ...and the create writes exactly the list, byte for byte where the
        // preview showed bytes.
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();
        let root = &plan.root_path;
        for file in &report.files {
            assert!(
                root.join(file).is_file(),
                "promised but not written: {file}"
            );
        }
        assert_eq!(
            fs::read_to_string(root.join("raw.tmpl")).unwrap(),
            "literal {name}\n",
            "the verbatim file is what its preview showed"
        );
        assert!(!root.join(".DS_Store").exists());
        assert!(!root.join("scratch.tmp").exists());
    });
}

/// **A design guard, not a regression:** one file, one spelling, in both lists
/// of one report.
///
/// `assets::interp_rel_with` per segment and `naming::interpolate` over the
/// whole path agree for this template and disagree for others, so both lists
/// come from one list and one rendering, and this says so out loud.
#[test]
fn a_preview_path_is_spelled_the_way_the_file_list_spells_it() {
    sandboxed(|install| {
        let yaml = r#"name: Optional
slug: optional
naming_pattern: "{id}_{name}"
id:
  prefix: O
  digits: 3
variables:
  - slug: name
    label: Name
    type: text
    required: true
  - slug: maybe
    label: Maybe
    type: text
    required: false
"#;
        let tdir = install.join("templates").join("optional");
        fs::create_dir_all(tdir.join("files").join("pkg")).unwrap();
        fs::write(tdir.join("template.yaml"), yaml).unwrap();
        fs::write(tdir.join("files/Note_{maybe}.md"), "for {name}\n").unwrap();
        fs::write(tdir.join("files/pkg/__init__.py"), "# {name}\n").unwrap();

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("optional").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "Aurora".to_string());
        vars.insert("maybe".to_string(), String::new());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let report = project::plan_report(&plan, &tmpl, &cfg);

        let mut previewed: Vec<&str> = report.previews.iter().map(|p| p.path.as_str()).collect();
        previewed.sort_unstable();
        let mut listed: Vec<&str> = report.files.iter().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(
            previewed, listed,
            "one file, one spelling, in both lists of one report"
        );

        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();
        for file in &report.files {
            assert!(
                plan.root_path.join(file).is_file(),
                "and it is the name on disk: {file}"
            );
        }
    });
}

/// **A design guard.** The `Resolved:` rows come from the plan's own context,
/// not a second sample of the clock: a create spanning midnight must not name
/// one day in its summary and write another into every folder name. It is the
/// kind of defect a test can only pin, never catch — the two samples agree
/// every night but one.
#[test]
fn a_preview_reports_the_date_the_create_writes() {
    sandboxed(|install| {
        common::fixtures::write_minimal_template(install, "dated");
        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("dated").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "Aurora".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let report = project::plan_report(&plan, &tmpl, &cfg);

        assert_eq!(report.date, plan.ctx.date);
        assert_eq!(
            report.date_parts,
            (
                plan.ctx.yyyy.clone(),
                plan.ctx.mm.clone(),
                plan.ctx.dd.clone()
            )
        );
    });
}

/// **`apply` asks only when there is something an answer could change.**
///
/// A text file with a body is not reason enough: a template whose only text is
/// an `exclude`d `.DS_Store`, or a `verbatim` file whose `{braces}` are meant
/// literally, or a plain README with no token in it, would put a prompt in
/// front of a user whose answer nothing could use.
#[test]
fn a_template_that_interpolates_nothing_has_nothing_to_ask() {
    sandboxed(|install| {
        let yaml = r#"name: Quiet
slug: quiet
naming_pattern: "{id}_{name}"
id:
  prefix: Q
  digits: 3
variables:
  - slug: name
    label: Name
    type: text
    required: true
verbatim: ["*.tmpl"]
exclude: [".DS_Store"]
structure:
  - name: "00_Inbox"
"#;
        let tdir = install.join("templates").join("quiet");
        fs::create_dir_all(tdir.join("files")).unwrap();
        fs::write(tdir.join("template.yaml"), yaml).unwrap();
        // Text, but nothing an answer reaches: a plain file with no token, one
        // held literal, and one that is never copied at all.
        fs::write(tdir.join("files/README.md"), "no tokens here\n").unwrap();
        fs::write(tdir.join("files/raw.tmpl"), "literal {name}\n").unwrap();
        fs::write(tdir.join("files/.DS_Store"), "{name}\n").unwrap();

        let tmpl = template::find_by_slug("quiet").unwrap();
        assert!(
            !tmpl.interpolates_anything(),
            "nothing here is interpolated, so `apply` has no question to ask"
        );

        // One token anywhere it is honoured, and the question is real again.
        for (path, body) in [("USES.md", "for {name}\n"), ("Note_{name}.md", "plain\n")] {
            fs::write(tdir.join("files").join(path), body).unwrap();
            let tmpl = template::find_by_slug("quiet").unwrap();
            assert!(
                tmpl.interpolates_anything(),
                "{path} carries a token that a create substitutes"
            );
            fs::remove_file(tdir.join("files").join(path)).unwrap();
        }

        // And a `{token}` in the folder structure alone is enough.
        let structured = install.join("templates").join("structured");
        fs::create_dir_all(structured.join("files")).unwrap();
        fs::write(
            structured.join("template.yaml"),
            yaml.replace("slug: quiet", "slug: structured")
                .replace(r#"- name: "00_Inbox""#, r#"- name: "{name}_Inbox""#),
        )
        .unwrap();
        assert!(
            template::find_by_slug("structured")
                .unwrap()
                .interpolates_anything()
        );
    });
}

/// **A template is addressed by the folder it lives in.**
///
/// Every lookup builds `templates/<slug>/template.yaml` from the slug, so a
/// manifest's `slug:` that disagrees with its directory names a template no
/// command can open: listed by it, `template show` answers "not found — run
/// `fastf template list`", pointing at the list that has just named it.
#[test]
fn a_template_is_addressed_by_the_directory_it_lives_in() {
    sandboxed(|install| {
        // The `cp -r` case: the folder was renamed, the manifest was not.
        common::fixtures::write_template(
            install,
            "renamed",
            &common::fixtures::minimal_template_yaml("general"),
        );

        let listed = template::load_all().unwrap();
        assert_eq!(
            listed.iter().map(|t| t.slug.as_str()).collect::<Vec<_>>(),
            vec!["renamed"],
            "the list names the folder, which is the name every command accepts"
        );
        assert_eq!(listed[0].declared_slug.as_deref(), Some("general"));

        let found = template::find_by_slug("renamed").unwrap();
        assert_eq!(found.slug, "renamed");
        assert!(
            template::find_by_slug("general").is_err(),
            "and the name in the manifest addresses nothing"
        );

        // `template show` says the two disagree, where a person is looking at
        // that one template.
        let shown = fastf::cli::template::describe(&found).join("\n");
        assert!(
            shown.contains("renamed") && shown.contains("general"),
            "the slug line names both: {shown}"
        );
    });
}

/// **Two templates cannot answer to one slug.**
///
/// A manifest field cannot be unique. Two folders both declaring `slug:
/// general`, resolved by that field, both answer to whichever is read first —
/// so picking the second previews and creates the *first* template, with the
/// right ID and the wrong files, and no error anywhere. A directory name is
/// unique by construction.
#[test]
fn two_templates_cannot_answer_to_one_slug() {
    sandboxed(|install| {
        for dir in ["alpha", "beta"] {
            let yaml = common::fixtures::minimal_template_yaml("shared").replace(
                r#"naming_pattern: "{id}_{name}""#,
                &format!("naming_pattern: \"{dir}_{{id}}\""),
            );
            common::fixtures::write_template(install, dir, &yaml);
        }

        let mut slugs: Vec<String> = template::load_all()
            .unwrap()
            .into_iter()
            .map(|t| t.slug)
            .collect();
        slugs.sort();
        assert_eq!(slugs, vec!["alpha".to_string(), "beta".to_string()]);

        // Each resolves to its own template, not to whichever was read first.
        assert_eq!(
            template::find_by_slug("beta").unwrap().naming_pattern,
            "beta_{id}",
            "picking beta must not create alpha"
        );
        assert_eq!(
            template::find_by_slug("alpha").unwrap().naming_pattern,
            "alpha_{id}"
        );
    });
}

/// A folder whose name is not a valid slug cannot be addressed by any command,
/// so listing it would be the same lie in a different place. `validate` refuses
/// it and `load_all` reports it as it reports any unloadable manifest.
#[test]
fn a_template_folder_that_cannot_be_addressed_is_skipped() {
    sandboxed(|install| {
        common::fixtures::write_template(
            install,
            "my template",
            &common::fixtures::minimal_template_yaml("fine"),
        );
        common::fixtures::write_minimal_template(install, "ordinary");

        let slugs: Vec<String> = template::load_all()
            .unwrap()
            .into_iter()
            .map(|t| t.slug)
            .collect();
        assert_eq!(slugs, vec!["ordinary".to_string()]);
    });
}

/// Saving a mismatched template through fastf repairs its manifest in place —
/// no repair command, no migration, and no second copy left behind.
#[test]
fn editing_a_mismatched_template_repairs_its_manifest() {
    sandboxed(|install| {
        common::fixtures::write_template(
            install,
            "renamed",
            &common::fixtures::minimal_template_yaml("general"),
        );

        let loaded = template::find_by_slug("renamed").unwrap();
        fastf::core::operations::save_template(&loaded, Some("renamed")).unwrap();

        let manifest = install.join("templates/renamed/template.yaml");
        let raw = fs::read_to_string(&manifest).unwrap();
        assert!(
            raw.contains("slug: renamed"),
            "the manifest agrees with its folder now:\n{raw}"
        );
        assert!(
            !install.join("templates/general").exists(),
            "and nothing was written under the name it used to claim"
        );
    });
}

/// A manifest that nests its `structure:` past the walk limit is refused when
/// it loads, rather than recursed over five more times.
///
/// `structure:` becomes real directories, and `Template::validate` is the one
/// gate every load and every save goes through — so bounding it here is what
/// lets `structure_has_tokens`, `interpolated_structure`, `walk_structure` and
/// `create_structure` walk it with no bound of their own, and
/// `template from-folder` generates a tree as deep as the folder it reads.
///
/// The refusal has to come from the descent rather than from a count taken
/// first, or the stack is already gone by the time anybody says so.
#[test]
fn a_structure_nested_past_the_walk_limit_is_refused_on_load() {
    sandboxed(|install| {
        let depth = fastf::util::paths::MAX_WALK_DEPTH + 5;
        // `structure:` as nested `- name:` / `children:` blocks.
        let mut yaml =
            String::from("name: Deep\nslug: deep\nnaming_pattern: \"{id}\"\nstructure:\n");
        for level in 0..depth {
            let indent = "  ".repeat(level * 2);
            yaml.push_str(&format!("{indent}  - name: l{level}\n"));
            if level + 1 < depth {
                yaml.push_str(&format!("{indent}    children:\n"));
            }
        }
        let dir = install.join("templates").join("deep");
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(dir.join("template.yaml"), yaml).unwrap();

        let loaded = template::find_by_slug("deep");
        assert!(loaded.is_err(), "a structure that deep must not load");
        let message = format!("{:#}", loaded.unwrap_err());
        assert!(
            message.contains("deep"),
            "the refusal should name the template and the limit: {message}"
        );
    });
}

/// And one just inside the limit still loads, so the bound is the one that is
/// written down rather than something stricter.
#[test]
fn a_structure_just_inside_the_walk_limit_still_loads() {
    sandboxed(|install| {
        let depth = fastf::util::paths::MAX_WALK_DEPTH - 2;
        let mut yaml = String::from("name: Deep\nslug: ok\nnaming_pattern: \"{id}\"\nstructure:\n");
        for level in 0..depth {
            let indent = "  ".repeat(level * 2);
            yaml.push_str(&format!("{indent}  - name: l{level}\n"));
            if level + 1 < depth {
                yaml.push_str(&format!("{indent}    children:\n"));
            }
        }
        let dir = install.join("templates").join("ok");
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(dir.join("template.yaml"), yaml).unwrap();

        let loaded = template::find_by_slug("ok").expect("a structure inside the limit loads");
        let mut levels = 0;
        let mut nodes = &loaded.structure;
        while let Some(node) = nodes.first() {
            levels += 1;
            nodes = &node.children;
        }
        assert_eq!(levels, depth, "and every level of it is there");
    });
}

/// The gallery's three templates for code write files their own tools read: a
/// Rust `main.rs` whose `{name}` sits inside `fn main() { … }`, a
/// `package.json` that is one JSON object, and a `pyproject.toml` whose
/// `authors` is an inline table. A placeholder after an ordinary `{` is filled
/// wherever it stands, or the first template a developer tries does not build.
#[test]
fn the_gallery_code_templates_write_files_their_tools_read() {
    let gallery = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("templates");
    let answers: [(&str, &[(&str, &str)]); 3] = [
        (
            "rust-project",
            &[("name", "demo crate"), ("author", "Jo"), ("license", "MIT")],
        ),
        (
            "web-project",
            &[("name", "demo web"), ("author", "Jo"), ("runtime", "pnpm")],
        ),
        (
            "python-project",
            &[
                ("name", "demo py"),
                ("author", "Jo"),
                ("python_version", "3.12"),
            ],
        ),
    ];
    for (slug, pairs) in answers {
        sandboxed(|install| {
            let tmpl =
                template::Template::load_from_file(&gallery.join(slug).join("template.yaml"))
                    .unwrap_or_else(|e| panic!("{slug}: {e}"));
            let mut cfg = Config::default();
            cfg.base_dir = install.join("projects").display().to_string();
            fs::create_dir_all(&cfg.base_dir).unwrap();
            let vars: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let mut counters = Counters::load().unwrap();
            let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
            project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();
            let read = |file: &str| fs::read_to_string(plan.root_path.join(file)).unwrap();
            match slug {
                "rust-project" => {
                    let main = read("src/main.rs");
                    assert!(
                        main.contains("println!(\"Hello from demo_crate!\");"),
                        "{slug}'s main.rs:\n{main}"
                    );
                }
                "web-project" => {
                    let text = read("package.json");
                    let json: serde_json::Value = serde_json::from_str(&text)
                        .unwrap_or_else(|e| panic!("{slug}'s package.json: {e}\n{text}"));
                    assert_eq!(json["author"], "Jo", "{text}");
                    assert_eq!(json["scripts"]["dev"], "pnpm run dev", "{text}");
                }
                _ => {
                    let text = read("pyproject.toml");
                    let toml: toml::Value = toml::from_str(&text)
                        .unwrap_or_else(|e| panic!("{slug}'s pyproject.toml: {e}\n{text}"));
                    assert_eq!(
                        toml["project"]["authors"][0]["name"].as_str(),
                        Some("Jo"),
                        "{text}"
                    );
                }
            }
        });
    }
}
