//! Data-dir resolution, bootstrap, and unknown-key preservation.

#![allow(clippy::field_reassign_with_default)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use fastf::core::{config::Config, counter::Counters, library, project, project_info, template};

mod common;

use common::env::{EnvGuard, with_fresh_install};
use common::fixtures::{minimal_template_yaml, write_template};

/// This binary's lock over the process environment — see `common::env`.
static SERIAL: Mutex<()> = Mutex::new(());

fn sandboxed<R>(body: impl FnOnce(&Path) -> R) -> R {
    with_fresh_install(&SERIAL, body)
}

// ---------------------------------------------------------------------------
// Data-dir resolution: portable mode + user config dir fallback
// ---------------------------------------------------------------------------

/// Serialize + point the user-config-dir fallback at a tempdir, with
/// `FASTF_INSTALL_DIR` unset — simulating a binary installed to a read-only
/// system path (e.g. /usr/bin via a package manager). The test binary lives in
/// `target/debug/deps/` with no `config.toml`/`templates/` beside it, so
/// portable mode cannot trigger and resolution must land in the user dir.
fn with_user_dir_env<R>(body: impl FnOnce(&Path, &mut EnvGuard<'_>) -> R) -> R {
    let tmp = tempfile::tempdir().expect("tempdir");
    #[cfg(not(windows))]
    let var = "XDG_CONFIG_HOME";
    #[cfg(windows)]
    let var = "APPDATA";

    // Through the shared guard, so the restore happens on unwind and there is
    // still exactly one lock over environment mutation in this binary.
    let mut guard = EnvGuard::apply(
        &SERIAL,
        &[
            ("FASTF_INSTALL_DIR", None),
            (var, Some(tmp.path())),
            (common::env::home_var(), Some(tmp.path())),
        ],
    );
    body(tmp.path(), &mut guard)
}

#[test]
fn data_dir_falls_back_to_user_config_dir() {
    with_user_dir_env(|tmp, _guard| {
        let (dir, mode) = fastf::util::paths::try_install_dir().expect("must resolve");
        assert_eq!(dir, tmp.join("fastf"));
        assert_eq!(mode, fastf::util::paths::DirMode::UserDir);
    });
}

#[test]
fn env_override_beats_user_config_dir() {
    with_user_dir_env(|_tmp, guard| {
        let other = tempfile::tempdir().expect("tempdir");
        guard.set("FASTF_INSTALL_DIR", other.path());
        let (dir, mode) = fastf::util::paths::try_install_dir().expect("must resolve");
        assert_eq!(dir, other.path());
        assert_eq!(mode, fastf::util::paths::DirMode::EnvOverride);
        guard.remove("FASTF_INSTALL_DIR");
    });
}

#[test]
fn bootstrap_lands_in_user_dir_for_system_install() {
    with_user_dir_env(|tmp, _guard| {
        fastf::bootstrap::ensure_bootstrapped().expect("bootstrap must succeed");
        let data = tmp.join("fastf");
        assert!(data.join("config.toml").is_file(), "config.toml written");
        for slug in ["general", "client-project"] {
            assert!(
                data.join("templates")
                    .join(slug)
                    .join("template.yaml")
                    .is_file(),
                "bundled template {slug} written"
            );
        }
        // Idempotent on a second run.
        fastf::bootstrap::ensure_bootstrapped().expect("second bootstrap is a no-op");
    });
}

/// A first run that failed between the two bundled templates is finished by the
/// next one.
///
/// Bootstrap asks after each bundled template, not whether the templates
/// directory is empty: a failure after the first — a full disk, a permission,
/// a Ctrl-C — leaves the directory non-empty, and a guard on emptiness would
/// leave the user with one of the two templates the README promises and
/// nothing anywhere saying so.
#[test]
fn a_half_written_first_run_is_finished_by_the_next_one() {
    with_user_dir_env(|tmp, _guard| {
        let templates = tmp.join("fastf").join("templates");
        // Exactly what the interrupted run leaves: one template, and a
        // directory that is no longer empty.
        fs::create_dir_all(templates.join("general").join("files")).unwrap();
        fs::write(
            templates.join("general").join("template.yaml"),
            "name: General\nnaming_pattern: \"{id}\"\n",
        )
        .unwrap();

        fastf::bootstrap::ensure_bootstrapped().expect("bootstrap must succeed");

        assert!(
            templates
                .join("client-project")
                .join("template.yaml")
                .is_file(),
            "the template that was never written must be written now"
        );
        assert!(
            templates
                .join("client-project")
                .join("files")
                .join("BRIEF.md")
                .is_file(),
            "and the file it ships with it"
        );
        // And the one that was already there is the user's, untouched.
        let kept = fs::read_to_string(templates.join("general").join("template.yaml")).unwrap();
        assert!(
            kept.contains("naming_pattern: \"{id}\""),
            "an existing manifest is never overwritten:\n{kept}"
        );
    });
}

#[test]
fn mangen_writes_man_pages() {
    // Drives the real binary (mangen lives in main.rs, not the lib). The env
    // override is explicit so the child never touches real user data — though
    // mangen also skips bootstrap entirely by design.
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = common::fastf_command()
        .arg("mangen")
        .arg(tmp.path())
        .env("FASTF_INSTALL_DIR", tmp.path())
        .output()
        .expect("spawn fastf mangen");
    assert!(out.status.success(), "mangen failed: {out:?}");
    let main_page = tmp.path().join("fastf.1");
    assert!(main_page.is_file(), "fastf.1 must be generated");
    assert!(fs::metadata(&main_page).unwrap().len() > 0);
    // Bootstrap must NOT have run (no config.toml written next to the pages).
    assert!(!tmp.path().join("config.toml").exists());
}

/// The man page fills its paragraphs, so "Getting started" has to be written so
/// that every example starts its own line: a line that begins with a space ends
/// the line before it. Without that the whole block runs together as one
/// paragraph (`man fastf`), which the terminal's `--help` never showed.
#[test]
fn the_getting_started_block_keeps_one_example_to_a_line_in_the_man_page() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = common::fastf_command()
        .arg("mangen")
        .arg(tmp.path())
        .env("FASTF_INSTALL_DIR", tmp.path())
        .output()
        .expect("spawn fastf mangen");
    assert!(out.status.success(), "mangen failed: {out:?}");
    let page = fs::read_to_string(tmp.path().join("fastf.1")).unwrap();
    let block: Vec<&str> = page
        .lines()
        .skip_while(|line| !line.starts_with("Getting started:"))
        .skip(1)
        .take_while(|line| !line.starts_with('.'))
        .collect();
    assert!(block.len() > 5, "the block was not found:\n{page}");
    for line in block {
        assert!(
            line.starts_with(' '),
            "a line of the block starts flush left, so roff joins it to the one before: {line:?}"
        );
    }
}

#[test]
fn init_base_dir_shared_onboarding_core() {
    sandboxed(|install| {
        use fastf::core::config;

        // Suggestion is <home>/Projects (home is sandboxed to `install`).
        let suggested = config::suggested_base_dir().unwrap();
        assert_eq!(suggested, install.join("Projects"));

        // `~` expands against home; the folder is created and persisted.
        let chosen = config::init_base_dir("~/Client Work").unwrap();
        assert_eq!(chosen.kept, None, "the home folder holds no project");
        let resolved = chosen.path;
        assert!(resolved.is_dir());
        assert_eq!(
            Config::load().unwrap().base_dir,
            resolved.display().to_string()
        );

        // Relative and empty paths are rejected.
        assert!(config::init_base_dir("relative/path").is_err());
        assert!(config::init_base_dir("   ").is_err());
    });
}

// ---------------------------------------------------------------------------
// Unknown YAML keys — fastf must not destroy what it does not own
// ---------------------------------------------------------------------------

/// Frontmatter keys fastf knows nothing about must survive every mutation that
/// rewrites the file, with their values *and their positions* intact.
///
/// The realistic trigger is two fastf versions over one library: a newer build
/// writes a key an older build has never heard of, and the older build then runs
/// `tag add` on Windows. Parsing into `Metadata` and re-serialising would
/// silently delete every such key.
///
/// The unquoted `year: 2026` is not decoration. It is the value shape that a
/// `#[serde(flatten)]` catch-all would reject, which would make the project
/// invisible to discovery.
#[test]
fn unknown_frontmatter_keys_survive_every_mutation() {
    sandboxed(|install| {
        write_template(install, "test", &minimal_template_yaml("test"));

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();
        cfg.save().unwrap();

        let tmpl = template::find_by_slug("test").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "keys".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();

        // Plant three things fastf has no field for: a scalar, a nested map, and
        // an unquoted number. Insert them *between* known keys so a merge that
        // appends rather than preserving position is visible.
        let pinfo = project_info::pinfo_path(&plan.root_path);
        let original = fs::read_to_string(&pinfo).unwrap();
        let (frontmatter, body) = project_info::split_frontmatter_body(&original).unwrap();
        let patched: String = frontmatter
            .lines()
            .flat_map(|line| {
                if line.starts_with("template:") {
                    vec![
                        "obsidian_folder: Clients/Acme".to_string(),
                        line.to_string(),
                        "year: 2026".to_string(),
                        "sync:".to_string(),
                        "  provider: dropbox".to_string(),
                        "  last: never".to_string(),
                    ]
                } else {
                    vec![line.to_string()]
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&pinfo, format!("---\n{patched}\n---\n{body}")).unwrap();

        let expect_intact = |stage: &str| {
            let content = fs::read_to_string(&pinfo).unwrap();
            let (fm, _) = project_info::split_frontmatter_body(&content)
                .unwrap_or_else(|| panic!("[{stage}] frontmatter must still parse:\n{content}"));
            let lines: Vec<&str> = fm.lines().collect();
            for key in [
                "obsidian_folder: Clients/Acme",
                "year: 2026",
                "sync:",
                "  provider: dropbox",
                "  last: never",
            ] {
                assert!(lines.contains(&key), "[{stage}] lost `{key}`:\n{fm}");
            }
            // Position, not just presence: the unknown scalar stays immediately
            // before the `template:` key it was written next to.
            let unknown = lines
                .iter()
                .position(|l| l.starts_with("obsidian_folder:"))
                .unwrap();
            let template = lines
                .iter()
                .position(|l| l.starts_with("template:"))
                .unwrap();
            assert_eq!(
                unknown + 1,
                template,
                "[{stage}] unknown key moved out of position:\n{fm}"
            );
            // And the project is still readable — an unquoted number in a
            // `String` field must not make it vanish from discovery.
            let meta = project_info::read_metadata(&plan.root_path)
                .unwrap_or_else(|e| panic!("[{stage}] metadata unreadable: {e:#}"))
                .unwrap_or_else(|| panic!("[{stage}] metadata has no frontmatter"));
            assert_eq!(meta.id, plan.id_str);
        };

        expect_intact("planted");

        let project = library::discover(&cfg)
            .into_iter()
            .find(|p| p.path == plan.root_path.canonicalize().unwrap())
            .expect("project must be discoverable");

        fastf::core::operations::add_tags(&project, &["urgent".to_string()]).unwrap();
        expect_intact("after tag add");

        fastf::core::operations::remove_tags(&project, &["urgent".to_string()]).unwrap();
        expect_intact("after tag remove");

        fastf::core::operations::set_description(&project, "one line").unwrap();
        expect_intact("after desc");
        fastf::core::operations::set_description(&project, "").unwrap();
        expect_intact("after desc --clear");

        let renamed = fastf::core::operations::rename(
            &project,
            "renamed_by_test",
            &fastf::core::holders::Guard::here(false),
        )
        .unwrap();
        let pinfo = project_info::pinfo_path(&renamed.project.path);
        let content = fs::read_to_string(&pinfo).unwrap();
        for key in ["obsidian_folder: Clients/Acme", "year: 2026", "sync:"] {
            assert!(
                content.contains(key),
                "[after rename] lost `{key}`:\n{content}"
            );
        }
        assert!(
            content.contains("folder: renamed_by_test"),
            "[after rename] the known key must still be updated:\n{content}"
        );
    });
}

/// A no-op frontmatter mutation must leave the frontmatter bytes untouched.
///
/// The body has the same guarantee. Without it a rewrite can quietly reorder
/// or drop keys with nothing failing.
#[test]
fn write_frontmatter_bytes_preserved_on_no_op() {
    sandboxed(|install| {
        write_template(install, "test", &minimal_template_yaml("test"));

        let mut cfg = Config::default();
        cfg.base_dir = install.join("projects").display().to_string();
        fs::create_dir_all(&cfg.base_dir).unwrap();

        let tmpl = template::find_by_slug("test").unwrap();
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "noop".to_string());
        let counters = Counters::load().unwrap();
        let plan = project::plan(&tmpl, &vars, &cfg, &counters).unwrap();
        let mut counters = counters;
        project::create(&plan, &tmpl, &mut counters, &cfg, false).unwrap();

        let pinfo = project_info::pinfo_path(&plan.root_path);
        let before = fs::read(&pinfo).unwrap();
        project_info::write_frontmatter(&pinfo, |_| {}).unwrap();
        let after = fs::read(&pinfo).unwrap();

        assert_eq!(
            String::from_utf8_lossy(&before),
            String::from_utf8_lossy(&after),
            "a no-op mutation must not rewrite a single byte"
        );

        // A description set and then written back unchanged: the same
        // guarantee, with the one key a hand edit would most likely sit next
        // to. And cleared, the file is the one the create wrote.
        project_info::write_frontmatter(&pinfo, |meta| {
            meta.description = "one line".to_string();
        })
        .unwrap();
        let described = fs::read(&pinfo).unwrap();
        assert!(
            String::from_utf8_lossy(&described).contains("\ndescription: one line\n"),
            "{}",
            String::from_utf8_lossy(&described)
        );
        project_info::write_frontmatter(&pinfo, |_| {}).unwrap();
        assert_eq!(fs::read(&pinfo).unwrap(), described);
        project_info::write_frontmatter(&pinfo, |meta| meta.description.clear()).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&fs::read(&pinfo).unwrap()),
            String::from_utf8_lossy(&before),
            "cleared, the key is gone and nothing else moved"
        );
    });
}

/// A template key fastf does not own survives an editor save; a legacy flat
/// `files:` block still does not.
///
/// `template.yaml` is user-owned and rewritten wholesale by the guided app's
/// builder and `template from-folder --force`. The `files:` half of this is the
/// reason preservation cannot be blanket: the `files/` directory is the spec,
/// and a flat `files:` block is a pre-v0.8 leftover that must keep being
/// dropped rather than newly resurrected.
#[test]
fn unknown_template_keys_survive_a_save_but_legacy_files_do_not() {
    sandboxed(|install| {
        write_template(install, "test", &minimal_template_yaml("test"));
        let manifest = install.join("templates/test/template.yaml");

        let raw = fs::read_to_string(&manifest).unwrap();
        fs::write(
            &manifest,
            raw.replace(
                "description: fixture",
                "description: fixture\nauthor_email: someone@example.com\nfuture:\n  nested: kept",
            ),
        )
        .unwrap();

        let tmpl = template::find_by_slug("test").unwrap();
        // Loaded from `test` and written back to `test`: an edit in place, and
        // it says so. `None` would claim to be creating a new template, which
        // is refused rather than overwriting one.
        fastf::core::operations::save_template(&tmpl, Some("test")).unwrap();

        let saved = fs::read_to_string(&manifest).unwrap();
        assert!(
            saved.contains("author_email: someone@example.com"),
            "unknown scalar dropped:\n{saved}"
        );
        assert!(
            saved.contains("nested: kept"),
            "unknown nested map dropped:\n{saved}"
        );
        assert!(
            !saved.contains("\nfiles:"),
            "a pre-v0.8 flat files: block must stay dropped:\n{saved}"
        );
        // Still a valid template afterwards.
        template::find_by_slug("test").unwrap();
    });
}

#[test]
fn config_ignores_removed_project_info_keys() {
    // The `project_info_*` / `pinfo_*` config knobs are gone (metadata is now
    // mandatory and always named PROJECT_INFO.md). Old configs that still carry
    // those keys must keep parsing — serde ignores unknown fields — and the
    // surviving fields must load normally.
    let raw = r#"
base_dir = "/tmp/x"
editor = ""
default_template = ""
date_format = "%Y-%m-%d"
pinfo_enabled = false
pinfo_filename = ".legacy-info.md"
project_info_enabled = false
project_info_filename = ".fastf-info.md"
"#;
    let cfg: Config = toml::from_str(raw).expect("config with removed keys should still parse");
    assert_eq!(cfg.base_dir, "/tmp/x");
    assert!(cfg.confirm_create);
}

#[test]
fn config_defaults_are_backwards_compatible() {
    // An old config.toml that predates the new fields must still parse,
    // and the new fields must take their defaults.
    // `show_banner` and `show_frame` were retired at v3.0.0 with the menu they
    // drew: `Config` has no `deny_unknown_fields`, so a file that still names
    // them parses and they are ignored.
    let raw = r#"
base_dir = ""
editor = ""
default_template = ""
date_format = "%Y-%m-%d"
show_banner = true
show_frame = false
"#;
    let cfg: Config = toml::from_str(raw).expect("old config should still parse");
    assert!(cfg.prompt_open_after_create, "default should be true");
    assert_eq!(cfg.recent_default_limit, 20);
    assert!(cfg.confirm_create);
    assert!(cfg.bases.is_empty());
}

/// The harness restores the environment on **unwind**, not merely on a clean
/// return.
///
/// A restore on a line after `body()` is skipped by a panicking test, and the
/// next test in the binary inherits a deleted tempdir as its `HOME` — and an
/// unconfigured `base_dir` falls back to the home directory, so that next test
/// scans a directory that no longer exists. The failure lands on whichever
/// test runs next, never on the one that caused it.
#[test]
fn a_panicking_test_body_still_restores_the_environment() {
    // This binary's own `SERIAL`, not a private one. A second mutex over the
    // same process-global variables looks like isolation and provides none.
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

    // Read under the lock: another test in this binary has its own sandbox
    // installed while it runs, so an unguarded read sees whatever happens to be
    // in flight. Every test restores what it found, so the value observed with
    // the lock held is the stable one.
    let before = {
        let _guard = EnvGuard::apply(&SERIAL, &[]);
        (
            std::env::var_os(home_var),
            std::env::var_os("FASTF_INSTALL_DIR"),
        )
    };

    let panicked = std::panic::catch_unwind(|| {
        with_fresh_install(&SERIAL, |_| panic!("the body of a test that fails"))
    });
    assert!(panicked.is_err(), "the fixture must actually panic");

    let _guard = EnvGuard::apply(&SERIAL, &[]);
    assert_eq!(
        std::env::var_os(home_var),
        before.0,
        "HOME must be back to what it was"
    );
    assert_eq!(
        std::env::var_os("FASTF_INSTALL_DIR"),
        before.1,
        "the sandbox data dir must not outlive the test that made it"
    );
}
