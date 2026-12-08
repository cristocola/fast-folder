//! A path names its project: `fastf peek .`, `fastf note add . "…"` and every
//! verb that takes a query, from anywhere inside a project's folder.

use super::*;
use std::path::Path;
use std::process::Output;

/// `fastf <args>` run with `dir` as its working folder.
fn run_in(sb: &Sandbox, dir: &Path, args: &[&str]) -> Output {
    sb.command()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("running fastf")
}

fn stdout_in(sb: &Sandbox, dir: &Path, args: &[&str]) -> String {
    let out = run_in(sb, dir, args);
    assert!(
        out.status.success(),
        "`fastf {}` in {dir:?}: {out:?}",
        args.join(" ")
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn refused_in(sb: &Sandbox, dir: &Path, args: &[&str]) -> String {
    let out = run_in(sb, dir, args);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// **From inside a project, `.` is that project**, however deep the working
/// folder is, and `./sub`, `..`, an absolute path and `~/…` name it too.
#[test]
fn a_path_inside_a_project_names_it() {
    let sb = Sandbox::new();
    let proj = sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    sb.plant_project(&sb.base, "Other_ID0002", "ID0002");
    let deep = proj.join("a/b/c");
    fs::create_dir_all(&deep).unwrap();
    let want = shown_path(&proj);

    assert_eq!(stdout_in(&sb, &proj, &["path", "."]), want);
    assert_eq!(stdout_in(&sb, &deep, &["path", "."]), want);
    assert_eq!(stdout_in(&sb, &proj, &["path", "./a/b"]), want);
    assert_eq!(stdout_in(&sb, &deep, &["path", ".."]), want);
    let absolute = deep.display().to_string();
    assert_eq!(stdout_in(&sb, &sb.base, &["path", &absolute]), want);
    let home_relative = "~/base/Lullaby_ID0001/a";
    assert_eq!(stdout_in(&sb, &sb.base, &["path", home_relative]), want);
}

/// **A path outside every project is refused by name, with exit 1**: the
/// base itself, a folder outside every base, a folder directly in a base
/// that holds no `PROJECT_INFO.md`, a path that is not there.
#[test]
fn a_path_outside_every_project_is_refused() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    let plain = sb.base.join("not-a-project");
    fs::create_dir_all(&plain).unwrap();

    for dir in [&sb.base, &plain, &sb.base.parent().unwrap().to_path_buf()] {
        let err = refused_in(&sb, dir, &["peek", "."]);
        assert!(
            err.contains("'.' is not inside a project")
                && err.contains("a folder directly inside a base that holds PROJECT_INFO.md"),
            "{err}"
        );
    }
    let err = refused_in(&sb, &sb.base, &["path", "./nowhere"]);
    assert!(err.contains("'./nowhere' is not inside a project"), "{err}");
}

/// **The project is the folder directly in a base**, not the nearest one
/// holding a `PROJECT_INFO.md`: a folder inside a project may hold a file
/// of that name, and is still the outer project's.
#[test]
fn a_folder_inside_a_project_holding_its_own_file_is_still_the_outer_project() {
    let sb = Sandbox::new();
    let proj = sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    let inner = proj.join("vendor/thing");
    fs::create_dir_all(&inner).unwrap();
    fs::write(
        inner.join("PROJECT_INFO.md"),
        "---\nid: ID9999\ntemplate: general\n---\n",
    )
    .unwrap();
    assert_eq!(stdout_in(&sb, &inner, &["path", "."]), shown_path(&proj));
}

/// **A note written and read by `.`**, end to end, and the page to read
/// first from inside the folder.
#[test]
fn note_add_and_notes_take_a_path() {
    let sb = Sandbox::new();
    let proj = sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    let sub = proj.join("renders");
    fs::create_dir_all(&sub).unwrap();
    stdout_in(
        &sb,
        &sub,
        &["note", "add", ".", "decision: the codec is ProRes"],
    );
    let notes = stdout_in(&sb, &sub, &["notes", ".", "--grep", "prores"]);
    assert!(
        notes.contains("decision: the codec is ProRes") && notes.contains("1 note"),
        "{notes}"
    );
    let page = stdout_in(&sb, &sub, &["peek", "."]);
    assert!(
        page.contains("fastf notes ID0001 --kind decision") && page.contains("1 of 1"),
        "{page}"
    );
}

/// A working folder reached through a link names the project the link
/// leads into.
#[cfg(unix)]
#[test]
fn a_linked_working_folder_names_the_project_it_leads_into() {
    let sb = Sandbox::new();
    let proj = sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    fs::create_dir_all(proj.join("renders")).unwrap();
    let link = sb.base.parent().unwrap().join("shortcut");
    std::os::unix::fs::symlink(proj.join("renders"), &link).unwrap();
    assert_eq!(stdout_in(&sb, &link, &["path", "."]), shown_path(&proj));
}

/// **A project folder that is a link inside a base is named by the path
/// that walks through the link**, as discovery lists it: from inside it
/// (the shell's `$PWD` keeps the link; the working folder the process gets
/// does not), and by its absolute path.
#[cfg(unix)]
#[test]
fn a_project_folder_that_is_a_link_is_named_by_its_path() {
    let sb = Sandbox::new();
    let elsewhere = sb.tmp.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let real = sb.plant_project(&elsewhere, "Linked_ID0003", "ID0003");
    fs::create_dir_all(real.join("sub")).unwrap();
    let link = sb.base.join("Linked_ID0003");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    sb.ok(&["reindex"]);

    // `notes`, not `path`: a verb that hands the folder to another program
    // refuses a project folder that is not a real directory, by id too.
    let walked = link.join("sub");
    let out = sb
        .command()
        .current_dir(&walked)
        .env("PWD", &walked)
        .args(["notes", "."])
        .output()
        .expect("running fastf");
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("ID0003"),
        "{out:?}"
    );

    let typed = walked.display().to_string();
    assert!(stdout_in(&sb, &sb.base, &["notes", &typed]).contains("ID0003"));
}

/// **A base inside another base keeps its own projects**: the deepest base
/// that holds a path is the one its project is directly in.
#[test]
fn a_base_inside_another_base_keeps_its_own_projects() {
    let sb = Sandbox::new();
    let archive = sb.with_bases(&["base/archive"]).remove(0);
    let proj = sb.plant_project(&archive, "Archived_ID0002", "ID0002");
    sb.plant_project(&sb.base, "Current_ID0001", "ID0001");
    fs::create_dir_all(proj.join("deep")).unwrap();
    assert_eq!(
        stdout_in(&sb, &proj.join("deep"), &["path", "."]),
        shown_path(&proj)
    );
}

/// `~` is a path like any other, and outside every project it is refused
/// for that reason — not with what a base folder must be.
#[test]
fn the_home_folder_is_a_path_outside_every_project() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "Lullaby_ID0001", "ID0001");
    for home in ["~", "~/"] {
        let said = refused_in(&sb, &sb.base, &["path", home]);
        assert!(said.contains("is not inside a project"), "{home}: {said}");
        assert!(said.contains("directly inside a base"), "{home}: {said}");
        assert!(!said.contains("base folder must be"), "{home}: {said}");
    }
}

/// The forms only Windows has: `.\`, a drive path with either slash, and a
/// folder with a space on the way.
#[cfg(windows)]
#[test]
fn windows_paths_name_their_project() {
    let sb = Sandbox::new();
    let proj = sb.plant_project(&sb.base, "With Space_ID0001", "ID0001");
    let deep = proj.join("a b");
    fs::create_dir_all(&deep).unwrap();
    let want = shown_path(&proj);
    assert_eq!(stdout_in(&sb, &proj, &["path", r".\a b"]), want);
    let back = deep.display().to_string();
    assert_eq!(stdout_in(&sb, &sb.base, &["path", &back]), want);
    let forward = back.replace('\\', "/");
    assert_eq!(stdout_in(&sb, &sb.base, &["path", &forward]), want);
}
