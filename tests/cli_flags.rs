//! The command surface: Flags, variables, and the argument layer between clap and the core.
//!
//! Driven as a **real process** — see `common::mod`'s preamble for why.

mod common;

use common::Sandbox;
use std::fs;

/// `--dry-run` outside `--recursive` is refused, not dropped, or the folder is
/// written for real — wherever the flag is typed, including after the path,
/// where `trailing_var_arg` swallows it.
#[test]
fn register_dry_run_is_refused_and_writes_nothing() {
    let sb = Sandbox::new();
    let folder = sb.base.join("legacy");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.display().to_string();

    for args in [
        vec!["register", &path, "--dry-run"],
        vec!["register", "--dry-run", &path],
    ] {
        sb.fails(&args);
        assert!(
            !folder.join("PROJECT_INFO.md").exists(),
            "--dry-run wrote metadata anyway (args: {args:?})"
        );
    }
}

/// `--recursive` refuses `--rename`, `--created` and `--yes` by name, and
/// registers nothing: bulk registration never prompts, renames or back-dates.
#[test]
fn recursive_register_refuses_the_flags_it_cannot_honour() {
    let sb = Sandbox::new();
    let child = sb.base.join("child");
    fs::create_dir_all(&child).unwrap();
    let base = sb.base.display().to_string();

    for flag in [
        vec!["--rename"],
        vec!["--created", "2020-01-01"],
        vec!["--yes"],
    ] {
        let mut args = vec!["register", &base, "--recursive"];
        args.extend(flag.iter().copied());
        let refused = sb.fails(&args);
        assert!(
            refused.contains("--recursive") && refused.contains(flag[0]),
            "the refusal names both flags ({flag:?}):\n{refused}"
        );
        assert!(
            child.is_dir() && !child.join("PROJECT_INFO.md").exists(),
            "and nothing was registered ({flag:?})"
        );
    }
}

/// The name the rename prompt offers is the name the folder lands as: its
/// preview ID comes from the floor the commit uses, or you approve one name
/// and get another.
///
/// This has to go through a pty — `--yes` skips the prompt, and the prompt *is*
/// what is under test.
#[cfg(unix)]
#[test]
fn register_rename_preview_matches_the_committed_name() {
    use common::pty;
    use std::time::Duration;

    let sb = Sandbox::new();
    // A base well ahead of this machine's data-dir counter — the ordinary state
    // on a second machine, a fresh install, or the other half of a dual boot.
    sb.plant_project(&sb.base, "existing", "ID0042");
    let folder = sb.base.join("my old folder");
    fs::create_dir_all(&folder).unwrap();

    let (output, code) = pty::run(
        common::FASTF,
        &["register", &folder.display().to_string(), "--rename"],
        &[
            ("FASTF_INSTALL_DIR", sb.install.as_path()),
            ("HOME", sb.tmp.path()),
        ],
        &pty::Script::new().line("y").build(),
        Duration::from_secs(20),
    );
    assert_eq!(code, 0, "register failed under a pty:\n{output}");

    // The name the prompt offered.
    let offered = output
        .split("→ '")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .unwrap_or_else(|| panic!("no rename prompt in output:\n{output}"))
        .to_string();

    // The name on disk.
    let landed = fs::read_dir(&sb.base)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.contains("my_old_folder"))
        .unwrap_or_else(|| panic!("nothing was renamed:\n{output}"));

    assert_eq!(
        offered, landed,
        "the prompt offered a different name than it committed"
    );
    assert!(
        landed.ends_with("ID0043"),
        "expected the floor (42) + 1, got {landed}"
    );
}

/// `register` honours a flag after the path as it does before it: `--rename`
/// there renames the folder.
#[test]
fn register_honours_every_flag_after_the_path() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let folder = sb.base.join("legacy");
    fs::create_dir_all(&folder).unwrap();

    let out = sb.run(&[
        "register",
        &folder.display().to_string(),
        "--template=race",
        "--name=Legacy",
        "--rename",
        "--yes",
    ]);
    assert!(out.status.success(), "register failed: {out:?}");

    let names: Vec<String> = fs::read_dir(&sb.base)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().any(|n| n == "R0001_Legacy"),
        "--rename after the path must rename the folder, got {names:?}"
    );
}

/// A design guard, not a regression: both flags are declared, and clap keeps
/// parsing normally until the *first* token it does not know. Merging clap's
/// fields with the ones lifted out of `extra` must not change that — the shape
/// that reaches `extra` is `--recursive` after a `--slug=value`, which is what
/// `recursive_register_passes_its_variables_to_every_child` covers.
#[test]
fn register_recursive_dry_run_after_the_path_previews_the_children() {
    let sb = Sandbox::new();
    let base = sb.tmp.path().join("legacy-base");
    fs::create_dir_all(base.join("one")).unwrap();
    fs::create_dir_all(base.join("two")).unwrap();

    let out = sb.run(&[
        "register",
        &base.display().to_string(),
        "--recursive",
        "--dry-run",
    ]);
    assert!(out.status.success(), "dry run failed: {out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("one") && stdout.contains("two"),
        "the preview must name every child it would register:\n{stdout}"
    );
    assert!(
        !base.join("PROJECT_INFO.md").exists()
            && !base.join("one/PROJECT_INFO.md").exists()
            && !base.join("two/PROJECT_INFO.md").exists(),
        "a dry run must write nothing, anywhere"
    );
}

/// `--base-dir /path` (space form) is a flag and its value, not two unknown
/// tokens: the project lands in the base that was asked for.
#[test]
fn new_accepts_a_flag_value_as_a_separate_token() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let elsewhere = sb.tmp.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();

    let out = sb.run(&[
        "new",
        "race",
        "--name=Spaced",
        "--base-dir",
        &elsewhere.display().to_string(),
        "--yes",
    ]);
    assert!(out.status.success(), "new failed: {out:?}");
    assert!(
        elsewhere.join("R0001_Spaced").is_dir(),
        "--base-dir <dir> must place the project there: {:?}",
        common::project_dirs(&sb.base)
    );
}

/// A project created with `--base-dir` in a folder that is not a base is not in
/// the library: the create says so on stderr, and names the command that adds
/// the folder. It still succeeds, because a script may create there on purpose.
#[test]
fn new_outside_the_bases_says_how_to_add_the_folder() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let extra = sb.with_bases(&["extra"]).remove(0);
    let loose = sb.tmp.path().join("loose base");
    fs::create_dir_all(&loose).unwrap();

    let out = sb.run(&[
        "new",
        "race",
        "--name=Elsewhere",
        &format!("--base-dir={}", loose.display()),
        "--yes",
    ]);
    assert!(out.status.success(), "new failed: {out:?}");
    assert!(loose.join("R0001_Elsewhere").is_dir());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("not one of your bases") && stderr.contains("fastf config set bases"),
        "the create names how to add the folder:\n{stderr}"
    );
    // `bases` replaces the list, so the command keeps the bases already there.
    let command = stderr
        .lines()
        .find(|line| line.contains("fastf config set bases"))
        .unwrap();
    // Compared as folders: on Windows the base set before keeps the short
    // `RUNNER~1` form it was configured in, and the new folder is printed in
    // its long form.
    let listed: Vec<std::path::PathBuf> = command
        .split('"')
        .nth(1)
        .unwrap_or_else(|| panic!("no quoted list:\n{stderr}"))
        .split(',')
        .map(|folder| fs::canonicalize(folder).unwrap())
        .collect();
    assert_eq!(
        listed,
        [
            fs::canonicalize(&extra).unwrap(),
            fs::canonicalize(&loose).unwrap()
        ],
        "the command keeps the existing bases and adds the folder:\n{stderr}"
    );
}

/// A `--base-dir` that is a base, the configured one or an extra one, has
/// nothing to say.
#[test]
fn new_inside_a_base_says_nothing_about_bases() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let extra = sb.with_bases(&["extra"]).remove(0);

    for (name, dir) in [("One", &sb.base), ("Two", &extra)] {
        let out = sb.run(&[
            "new",
            "race",
            &format!("--name={name}"),
            &format!("--base-dir={}", dir.display()),
            "--yes",
        ]);
        assert!(out.status.success(), "new failed: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("bases"),
            "a create inside a base is not remarked on:\n{stderr}"
        );
    }
}

/// A flag fastf does not declare is an error, not a warning. A typo in a flag
/// name is not a variable and not a footnote: it stops the command before
/// anything is written.
#[test]
fn an_unknown_flag_after_the_slug_is_an_error() {
    let sb = Sandbox::new();
    sb.write_template("race");

    let err = sb.fails(&["new", "race", "--name=x", "--nope", "--yes"]);
    assert!(
        err.contains("--nope"),
        "the refusal must name the flag:\n{err}"
    );
    assert!(
        !err.contains("ignored"),
        "nothing about it was ignored — it stopped the command:\n{err}"
    );
    assert!(
        common::project_dirs(&sb.base).is_empty(),
        "an unknown flag must not create a project"
    );
}

/// `--name x` looks like a value flag but `name` is a template variable, and
/// variables only work in `=` form. The refusal shows the form that works,
/// rather than blaming the terminal for a syntax error.
#[test]
fn a_variable_in_space_form_says_how_to_write_it() {
    let sb = Sandbox::new();
    sb.write_template("race");

    let err = sb.fails(&["new", "race", "--name", "x", "--yes"]);
    assert!(
        err.contains("--name=x"),
        "the refusal must show the syntax that works:\n{err}"
    );
    assert!(
        common::project_dirs(&sb.base).is_empty(),
        "nothing is created from a rejected line"
    );
}

/// `apply` declares neither `--no-post` nor `--base-dir`, and runs no
/// post-create actions. Silently accepting a flag that does nothing is the
/// same defect as dropping one that does.
#[test]
fn apply_refuses_a_flag_it_does_not_declare() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let target = sb.tmp.path().join("existing");
    fs::create_dir_all(&target).unwrap();
    let target = target.display().to_string();

    let err = sb.fails(&["apply", "race", &target, "--name=x", "--no-post", "--yes"]);
    assert!(
        err.contains("--no-post"),
        "the refusal must name the flag:\n{err}"
    );

    // The flags it does declare still work in either form, before or after.
    let out = sb.run(&["apply", "race", &target, "--name=x", "-y"]);
    assert!(out.status.success(), "apply -y after the target: {out:?}");
}

/// Bulk registration passes `--template` and every `--slug=value` after it to
/// every child; with an empty variable map, a template with a `naming_pattern`
/// full of tokens produces identical, near-empty folder names.
#[test]
fn recursive_register_passes_its_variables_to_every_child() {
    let sb = Sandbox::new();
    sb.write_template("race");
    // A configured base: registration refuses a folder that is not in one.
    let base = sb.with_bases(&["legacy-base"]).remove(0);
    fs::create_dir_all(base.join("one")).unwrap();
    fs::create_dir_all(base.join("two")).unwrap();

    let out = sb.run(&[
        "register",
        &base.display().to_string(),
        "--recursive",
        "--template=race",
        "--name=Bulk",
    ]);
    assert!(out.status.success(), "recursive register failed: {out:?}");

    for child in ["one", "two"] {
        let pinfo = fs::read_to_string(base.join(child).join("PROJECT_INFO.md"))
            .unwrap_or_else(|e| panic!("{child} has no metadata: {e}"));
        assert!(
            pinfo.contains("name: Bulk"),
            "{child} did not get the variable it was given:\n{pinfo}"
        );
    }
}

/// **A bulk register's preview names the ID the run writes.** An ID a folder's
/// name already carries is recovered, and written with the template's own
/// number of digits, in the preview as in the run.
#[test]
fn a_recursive_dry_run_names_the_id_the_run_writes() {
    let sb = Sandbox::new();
    let template = sb.install.join("templates").join("reel");
    fs::create_dir_all(template.join("files")).unwrap();
    fs::write(
        template.join("template.yaml"),
        "name: Reel\nslug: reel\nnaming_pattern: \"{id}_{name}\"\n\
         id:\n  prefix: R\n  digits: 6\n\
         variables:\n  - slug: name\n    label: Name\n    type: text\n\
         \x20   required: true\n    transform: none\n",
    )
    .unwrap();
    let base = sb.with_bases(&["legacy-base"]).remove(0);
    fs::create_dir_all(base.join("R000042_Old_Reel")).unwrap();
    let base = base.display().to_string();

    let preview = sb.ok(&[
        "register",
        &base,
        "--recursive",
        "--template=reel",
        "--name=Old",
        "--dry-run",
    ]);
    assert!(preview.contains("recover R000042"), "{preview}");

    let run = sb.ok(&[
        "register",
        &base,
        "--recursive",
        "--template=reel",
        "--name=Old",
    ]);
    assert!(run.contains("R000042"), "{run}");
    assert!(!run.contains("R0042 "), "{run}");
}

/// Two user-facing lists name the config keys — `config set --help` and the
/// error an unknown key gets — and they must agree. `--help` is the one place
/// someone looks to find out what they can set, so a key is only really
/// shipped when both lists know about it.
#[test]
fn both_lists_of_config_keys_agree() {
    let sb = Sandbox::new();

    let help = sb.ok(&["config", "set", "--help"]);
    let from_help: Vec<String> = help
        .lines()
        .skip_while(|line| !line.starts_with("Valid keys:"))
        .skip(1)
        // The list ends at the first blank line; wrapped description lines are
        // indented further than the key column and carry no second column.
        .take_while(|line| !line.trim().is_empty())
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect();
    assert!(
        from_help.len() > 5,
        "the help's key list was not parsed at all:\n{help}"
    );

    let err = sb.fails(&["config", "set", "definitely-not-a-key", "x"]);
    let list = err
        .split_once("Valid keys:")
        .unwrap_or_else(|| panic!("the refusal should list the valid keys:\n{err}"))
        .1;
    let from_error: Vec<String> = list
        .split(',')
        .map(|key| key.trim().trim_end_matches('.').to_string())
        .filter(|key| !key.is_empty())
        .collect();

    for key in &from_error {
        assert!(
            from_help.contains(key),
            "`{key}` is accepted but missing from `config set --help`:\n{help}"
        );
    }
    for key in &from_help {
        assert!(
            from_error.contains(key),
            "`{key}` is offered by `config set --help` but the refusal never names it"
        );
    }
}

/// `config set date-format` refuses a format with a piece no date fills in,
/// with exit 1 and a sentence, rather than taking the process down.
#[test]
fn a_date_format_that_cannot_render_is_refused_by_name() {
    let sb = Sandbox::new();
    let out = sb.run(&["config", "set", "date-format", "%Q"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("'%Q'"),
        "the refusal names the format:\n{stderr}"
    );
    assert!(!stderr.contains("panicked"), "{stderr}");
    let shown = sb.ok(&["config", "show"]);
    assert!(
        !shown.contains("%Q"),
        "a refused format is never stored:\n{shown}"
    );
}

/// A `date_format` written into `config.toml` by hand that no date fills in
/// does not stop a create: `{date}` renders as `%Y-%m-%d`, and the warning
/// names the setting.
#[test]
fn a_hand_written_date_format_that_cannot_render_falls_back_and_warns() {
    let sb = Sandbox::new();
    let config = sb.install.join("config.toml");
    let text = fs::read_to_string(&config).unwrap();
    let edited: String = text
        .lines()
        .map(|line| {
            if line.starts_with("date_format") {
                "date_format = \"%Q\"".to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        edited.contains("%Q"),
        "config.toml holds a date_format:\n{text}"
    );
    fs::write(&config, edited).unwrap();

    let dir = sb.install.join("templates").join("dated");
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(
        dir.join("template.yaml"),
        "name: Dated\nslug: dated\nnaming_pattern: \"{date}_{name}\"\n\
         variables:\n  - slug: name\n    label: Name\n    type: text\n\
         \x20   required: true\n    transform: none\n",
    )
    .unwrap();

    let out = sb.run(&["new", "dated", "--name=Shoot", "--yes", "--no-preview"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.contains("date_format"),
        "the warning names the setting:\n{stderr}"
    );

    let names: Vec<String> = fs::read_dir(&sb.base)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let (date, rest) = names[0].split_at(10);
    assert_eq!(rest, "_Shoot");
    let shape: String = date
        .chars()
        .map(|c| if c.is_ascii_digit() { '9' } else { c })
        .collect();
    assert_eq!(shape, "9999-99-99", "{}", names[0]);
}

// --- rename, unregister, delete: the app's verbs, from the command line ------

#[test]
fn rename_unregister_and_delete_act_on_disk_with_yes() {
    let sb = Sandbox::new();
    let alpha = sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");
    sb.plant_project(&sb.base, "2026-01-02_Beta_ID0002", "ID0002");
    sb.plant_project(&sb.base, "2026-01-03_Gamma_ID0003", "ID0003");

    let out = sb.ok(&["rename", "ID0001", "2026-01-01_Alpha_v2_ID0001", "--yes"]);
    assert!(out.contains("Renamed ID0001"), "{out}");
    assert!(!alpha.exists() && sb.base.join("2026-01-01_Alpha_v2_ID0001").is_dir());
    let shown = sb.ok(&["path", "ID0001"]);
    assert!(
        shown.contains("Alpha_v2"),
        "the library follows the rename:\n{shown}"
    );

    let out = sb.ok(&["unregister", "ID0002", "--yes"]);
    assert!(out.contains("Unregistered ID0002"), "{out}");
    let beta = sb.base.join("2026-01-02_Beta_ID0002");
    assert!(beta.is_dir(), "the files stay");
    assert!(
        !beta.join("PROJECT_INFO.md").exists(),
        "the folder is no project any more"
    );
    assert!(
        beta.join("PROJECT_INFO.unregistered.md").is_file(),
        "the record is kept beside the files"
    );
    let err = sb.fails(&["path", "ID0002"]);
    assert!(
        err.contains("ID0002") || err.contains("no project"),
        "{err}"
    );

    let out = sb.ok(&["delete", "ID0003", "--yes"]);
    assert!(out.contains("Deleted ID0003"), "{out}");
    assert!(!sb.base.join("2026-01-03_Gamma_ID0003").exists());
}

#[test]
fn the_destructive_verbs_refuse_to_guess_without_a_terminal() {
    let sb = Sandbox::new();
    let gamma = sb.plant_project(&sb.base, "2026-01-03_Gamma_ID0003", "ID0003");
    // No --yes and no terminal to ask on: refused, nothing touched.
    let err = sb.fails(&["delete", "ID0003"]);
    assert!(err.contains("--yes"), "the refusal names the flag:\n{err}");
    assert!(gamma.is_dir(), "nothing was deleted");
    let err = sb.fails(&["unregister", "ID0003"]);
    assert!(err.contains("--yes"), "{err}");
    assert!(gamma.join("PROJECT_INFO.md").exists());
    let err = sb.fails(&["rename", "ID0003"]);
    assert!(err.contains("fastf rename <query> <name>"), "{err}");
    let err = sb.fails(&["rename", "ID0003", "....", "--yes"]);
    assert!(
        !err.is_empty(),
        "an unusable name is refused before anything moves"
    );
    assert!(gamma.is_dir());
}

/// **A query fastf cannot read is refused, not answered.**
///
/// `created<tomorrow` compares lexicographically against `2026-…`, so it would
/// match every project in the library; `created>`, `tag:` and `=x` would print
/// "No projects match that query." and exit 0. The command line asks
/// `query::diagnose`, as the guided app's search bar does.
#[test]
fn search_refuses_a_clause_it_cannot_read() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");

    for (term, expected) in [
        ("created<tomorrow", "date"),
        ("created>", "value"),
        ("tag:", "tag"),
        ("=x", "field"),
    ] {
        let err = sb.fails(&["search", term]);
        assert!(
            err.contains(expected),
            "`fastf search {term}` must say what is wrong, got:\n{err}"
        );
    }

    // The clauses that do mean something still work.
    let out = sb.ok(&["search", "created>2026-01-01", "--plain"]);
    assert!(out.contains("ID0001"), "{out}");
    let out = sb.ok(&["search", "Alpha", "--plain"]);
    assert!(out.contains("ID0001"), "{out}");
}

/// **A clause with the wrong separator, or no such field, is refused by name.**
///
/// `template:music-video` is the natural guess after `tag:draft`, and
/// `nonexistentfield=x` a typo; both printed "No projects match that query."
/// and exited 0. A field takes `=`, so the refusal names the form to use. What
/// is still read: a word that holds a colon but starts with no field
/// (`10:30`), `tag:`, a variable some project holds, and a variable only a
/// template declares.
#[test]
fn search_refuses_a_clause_with_the_wrong_separator_or_no_such_field() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");
    let pinfo = dir.join("PROJECT_INFO.md");
    let text = fs::read_to_string(&pinfo).unwrap();
    fs::write(
        &pinfo,
        text.replace("variables: {}", "variables: {artist: Ariana}")
            .replace("tags: []", "tags: [draft]"),
    )
    .unwrap();

    for (term, expected) in [
        ("template:music-video", "template=music-video"),
        ("id:ID0002", "id=ID0002"),
        ("created:2026-12", "created=2026-12*"),
        ("Folder:alpha", "folder=alpha"),
        ("nonexistentfield=x", "'nonexistentfield'"),
        ("foo>bar", "'foo'"),
        ("tag=draft", "tag:draft"),
    ] {
        let err = sb.fails(&["search", term, "--plain"]);
        assert!(
            err.contains(expected),
            "`fastf search {term}` must name the form to use ({expected}), got:\n{err}"
        );
    }

    // What is read: a variable a project holds, one only a template
    // declares (the library has no project with a `client`), a tag, and
    // free text with a colon.
    for (term, found) in [
        ("artist=Ariana", true),
        ("artist=Nobody", false),
        ("client=acme", false),
        ("tag:draft", true),
        ("template=general", true),
        ("10:30", false),
        ("note:later", false),
    ] {
        let out = sb.ok(&["search", term, "--plain"]);
        assert_eq!(out.contains("ID0001"), found, "{term}: {out}");
    }
}

/// **`notes --since` refuses what `recent --since` refuses**, in the same
/// words: both compare the value as text against an ISO-8601 timestamp, so
/// `2026-6-1` sorts after every note of the year and would silently hide them
/// all.
#[test]
fn notes_refuses_a_since_that_is_not_a_date() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");
    sb.ok(&["note", "add", "ID0001", "began"]);

    let err = sb.fails(&["notes", "ID0001", "--since", "2026-6-1"]);
    assert!(
        err.contains("2026-01-01") && err.contains("2026-6-1"),
        "the refusal shows the shape and what was typed:\n{err}"
    );
    let out = sb.ok(&["notes", "ID0001", "--since", "2026"]);
    assert!(out.contains("began"), "{out}");
}

/// **`recent` validates its filters, as it does `--limit 0`.**
///
/// A `--since` that is not a date, or a `--base`/`--template` that names
/// nothing, can only answer "No projects match those filters" and exit 0.
/// `--since 2026-6-1` is the sharp one: compared as text it sorts after every
/// `2026-0…` project, so it would silently drop the whole year.
#[test]
fn recent_refuses_a_filter_that_can_only_match_nothing() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");

    let err = sb.fails(&["recent", "--since", "2026-6-1"]);
    assert!(
        err.contains("2026-01-01") && err.contains("2026-6-1"),
        "the refusal shows the shape and what was typed:\n{err}"
    );
    let err = sb.fails(&["recent", "--since", "last-tuesday"]);
    assert!(err.contains("date"), "{err}");

    let err = sb.fails(&["recent", "--base", "nosuchbase"]);
    assert!(
        err.contains("nosuchbase") && err.contains("not a configured base"),
        "{err}"
    );

    let err = sb.fails(&["recent", "--template", "nosuchtemplate"]);
    assert!(
        err.contains("nosuchtemplate") && err.contains("not a template"),
        "{err}"
    );

    // The spellings that do name something still work: a real date, the base's
    // own label, and a bundled template.
    let label = sb.base.file_name().unwrap().to_string_lossy().into_owned();
    let out = sb.ok(&["recent", "--since", "2026-01-01", "--plain"]);
    assert!(out.contains("ID0001"), "{out}");
    let out = sb.ok(&["recent", "--base", &label, "--plain"]);
    assert!(out.contains("ID0001"), "{out}");
    sb.ok(&["recent", "--template", "general", "--plain"]);
}

/// `fastf new --help` is the first thing a newcomer copies from, so what it
/// shows has to work on a fresh install, which has two templates: `general`
/// and `client-project`. And its `--yes` line says what `--yes` does, which is
/// asking nothing, not what the flag next to it does.
#[test]
fn new_help_shows_examples_a_fresh_install_can_run() {
    let sb = Sandbox::new();
    sb.ok(&["template", "list"]);
    let help = sb.ok(&["new", "--help"]);

    let slugs: Vec<&str> = help
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("fastf new "))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|word| !word.starts_with(['-', '#']))
        .collect();
    assert!(!slugs.is_empty(), "no example found:\n{help}");
    for slug in &slugs {
        assert!(
            ["general", "client-project"].contains(slug),
            "`fastf new {slug}` is shown, and a fresh install has no such template:\n{help}"
        );
    }
    assert!(!help.contains("music-video"), "{help}");

    let yes = help
        .lines()
        .find(|line| line.contains("--yes") && line.contains("-y"))
        .expect("the --yes line");
    assert!(
        !yes.contains("Implies") && yes.contains("confirm") && yes.contains("open"),
        "--yes skips the confirmation and the offer to open the folder:\n{yes}"
    );

    // The example that carries variables, typed as shown (the tier it leaves to
    // the prompt is given, since a test has no terminal).
    let shown = sb.ok(&[
        "new",
        "client-project",
        "--client=Acme Studio",
        "--project=Rebrand",
        "--tier=Client",
        "--dry-run",
    ]);
    assert!(shown.contains("Acme_Studio"), "{shown}");
}

/// What only `classify_extra` can refuse, because `trailing_var_arg` hides it
/// from clap, ends as clap's own refusals do: exit 2, "a command line fastf
/// could not read" (`docs/cli.md`, *Exit codes*). A script tells a typo from a
/// failed command by the code. An undeclared `--key=value` is still a variable.
#[test]
fn a_command_line_fastf_cannot_read_exits_2_on_every_command_that_takes_variables() {
    let sb = Sandbox::new();
    sb.write_template("race");
    let folder = sb.base.join("legacy");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.display().to_string();
    let target = sb.tmp.path().join("existing");
    fs::create_dir_all(&target).unwrap();
    let target = target.display().to_string();

    let cases: [&[&str]; 7] = [
        &["new", "race", "--name=x", "--bogus", "--yes"],
        &["new", "race", "--name=x", "stray", "--yes"],
        &["new", "race", "--name", "x", "--yes"],
        &["new", "race", "--name=x", "--base-dir"],
        &["new", "race", "--name=x", "-z"],
        &["register", &path, "--bogus"],
        &["apply", "race", &target, "--name=x", "--bogus", "--yes"],
    ];
    for args in cases {
        let out = sb.run(args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "fastf {args:?}: {stderr}");
        assert!(stderr.starts_with("error:"), "fastf {args:?}: {stderr}");
    }
    assert!(common::project_dirs(&sb.base).is_empty());

    // A variable, a declared flag after it, and a refusal that is not about
    // the line's shape (an error of the command itself) keep their codes.
    let out = sb.run(&["new", "race", "--name=x", "--yes", "--no-preview"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let out = sb.run(&[
        "apply",
        "race",
        "/nonexistent-folder-for-fastf",
        "--name=x",
        "--yes",
    ]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

/// The hint for a variable written in space form shows what to type, which
/// for a value with a space means its quotes: typed without them the shell
/// splits it and the next error is about `y`.
#[test]
fn the_hint_for_a_value_with_a_space_shows_it_quoted() {
    let sb = Sandbox::new();
    sb.write_template("race");

    let err = sb.fails(&["new", "race", "--name", "x y", "--yes"]);
    assert!(err.contains("`--name=\"x y\"`"), "{err}");
    let err = sb.fails(&["new", "race", "--name", "xy", "--yes"]);
    assert!(err.contains("`--name=xy`"), "{err}");
}

/// One case of every exit code `docs/cli.md` promises: 0 done, 1 an error
/// with its sentence on standard error, 2 a command line fastf could not
/// read, 130 interrupted. (`fastf agent`, the one command that passes a
/// child's code through, is `cli_output`'s agent module.) A design guard:
/// each code held before the list was written down.
#[test]
fn every_documented_exit_code_has_a_case() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "2026-01-01_Alpha_ID0001", "ID0001");
    let cases: [(&[&str], i32, &str); 4] = [
        (&["path", "ID0001"], 0, ""),
        (&["desc", "ID9999"], 1, "error:"),
        (&["recent", "--no-such-flag"], 2, "--no-such-flag"),
        (&["path"], 2, "required"),
    ];
    for (args, code, says) in cases {
        let out = sb.run(args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "fastf {args:?}: {stderr}");
        assert!(stderr.contains(says), "fastf {args:?}: {stderr}");
    }
    #[cfg(all(unix, debug_assertions))]
    {
        // A create held at its first file by a failpoint, then Ctrl-C.
        sb.write_template("slow");
        let files = sb.install.join("templates/slow/files");
        fs::write(files.join("SECOND.md"), "two\n").unwrap();
        let child = sb
            .command()
            .args(["new", "slow", "--name=Paused", "--yes", "--no-preview"])
            .env("FASTF_FAULT", "create:mid-copy:delay-1500")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(700));
        // SAFETY: the pid is this test's own child, still waited for.
        unsafe {
            libc::kill(child.id() as i32, libc::SIGINT);
        }
        let out = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(130), "{stderr}");
        assert!(stderr.contains("aborted."), "{stderr}");
    }
}

/// `--name-date created` writes the record's `created` date into the new name:
/// a typed date as it was typed, whatever the zone, and a time read off the
/// folder as the local day. Today stays the default.
#[test]
fn register_name_date_chooses_the_date_in_the_new_name() {
    let sb = Sandbox::new();
    // Registers `name` with a rename and answers the folder it became.
    let register = |name: &str, zone: &str, extra: &[&str]| -> std::path::PathBuf {
        let folder = sb.base.join(name);
        fs::create_dir(&folder).unwrap();
        let out = sb
            .command()
            .env("TZ", zone)
            .arg("register")
            .arg(&folder)
            .args(["--rename", "--yes"])
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        fs::read_dir(&sb.base)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains(&format!("_{name}_")))
            .expect("the renamed folder")
    };
    let dated = |folder: &std::path::Path, day: &str| {
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&format!("{day}_")), "{name}, not {day}");
    };
    let config = || fs::read_to_string(sb.install.join("config.toml")).unwrap();
    let typed = ["--created", "2024-06-15"];
    let typed_in_name = ["--created", "2024-06-15", "--name-date", "created"];

    // Zones as POSIX writes them: twelve hours west of UTC, fourteen east.
    dated(&register("west", "XYZ+12", &typed_in_name), "2024-06-15");
    dated(&register("east", "XYZ-14", &typed_in_name), "2024-06-15");

    // Unsaid, the name carries today, and nothing about it is written down.
    let unsaid = register("unsaid", "UTC0", &typed);
    let name = unsaid.file_name().unwrap().to_string_lossy().into_owned();
    assert!(!name.starts_with("2024-06-15"), "{name}");
    assert!(!config().contains("register_name_date"), "{}", config());

    // The setting makes it the default, and the flag still overrides it.
    sb.ok(&["config", "set", "register-name-date", "created"]);
    assert!(config().contains("register_name_date = \"created\""));
    dated(&register("set", "UTC0", &typed), "2024-06-15");
    let flag = register(
        "flag",
        "UTC0",
        &["--created", "2024-06-15", "--name-date", "today"],
    );
    let name = flag.file_name().unwrap().to_string_lossy().into_owned();
    assert!(!name.starts_with("2024-06-15"), "{name}");

    // Every date token, not `{date}` alone.
    sb.ok(&[
        "config",
        "set",
        "register-naming-pattern",
        "{YYYY}.{MM}.{DD}_{name}_{id}",
    ]);
    dated(&register("parts", "UTC0", &typed), "2024.06.15");
    sb.ok(&[
        "config",
        "set",
        "register-naming-pattern",
        "{date}_{name}_{id}",
    ]);
    sb.ok(&["config", "set", "register-name-date", "today"]);
    assert!(!config().contains("register_name_date"), "{}", config());

    // A time read off the folder is named by the day it was here, and the
    // name and the record agree. Windows takes its zone from the system.
    #[cfg(unix)]
    for (name, zone, hours) in [("fs-west", "XYZ+12", -12), ("fs-east", "XYZ-14", 14)] {
        let folder = register(name, zone, &["--name-date", "created"]);
        let record = fs::read_to_string(folder.join("PROJECT_INFO.md")).unwrap();
        let created = record
            .lines()
            .find_map(|line| line.strip_prefix("created: "))
            .expect("a created line")
            .trim_matches(['\'', '"']);
        let here = chrono::DateTime::parse_from_rfc3339(created)
            .unwrap()
            .with_timezone(&chrono::FixedOffset::east_opt(hours * 3600).unwrap());
        dated(&folder, &here.format("%Y-%m-%d").to_string());
    }
}

#[test]
fn register_name_date_is_refused_where_it_cannot_be_obeyed() {
    let sb = Sandbox::new();
    let folder = sb.base.join("old");
    fs::create_dir(&folder).unwrap();
    let path = folder.to_str().unwrap();
    let base = sb.base.to_str().unwrap();

    for (args, said) in [
        (
            vec!["register", path, "--name-date", "created"],
            "--name-date only applies with --rename",
        ),
        (
            vec!["register", path, "--rename", "--yes", "--name-date", "old"],
            "--name-date takes today or created; got 'old'",
        ),
        (
            vec!["register", base, "--recursive", "--name-date", "created"],
            "--name-date cannot be used with --recursive",
        ),
        (
            vec!["config", "set", "register-name-date", "old"],
            "expected 'today' or 'created'; got 'old'",
        ),
    ] {
        let out = sb.run(&args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{args:?}");
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
    assert!(!folder.join("PROJECT_INFO.md").exists());
}
