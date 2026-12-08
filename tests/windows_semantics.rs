//! Windows filesystem semantics that differ from POSIX in ways that lose data
//! or corrupt names quietly.
//!
//! Most of this file is `#[cfg(windows)]` because the behaviours only exist
//! there. The name-hygiene rules are the exception: they are applied on every
//! platform on purpose, so a project created on Linux still opens on Windows,
//! and those cases are asserted everywhere.

use std::fs;
use std::path::{Path, PathBuf};

use fastf::core::{library, naming, project_info};

mod common;
use common::Sandbox;

/// A discoverable project folder, so `library` functions have something real.
///
/// `folder` is **single-quoted** in the frontmatter. A plain YAML scalar may not
/// begin with `%` (the directive indicator), and `%USERPROFILE%` is a perfectly
/// legal Windows folder name — unquoted, the fixture makes such a project
/// undiscoverable, which looks like a product defect. `project_info::write`
/// quotes it through `util::yaml`; this hand-rolled fixture quotes it itself.
fn write_project(base: &Path, folder: &str, id: &str) -> PathBuf {
    let dir = base.join(folder);
    fs::create_dir_all(&dir).unwrap();
    let quoted = format!("'{}'", folder.replace('\'', "''"));
    fs::write(
        project_info::pinfo_path(&dir),
        format!(
            "---\nid: {id}\ntemplate: t\ntemplate_name: T\n\
             created: 2026-01-01T00:00:00Z\nfolder: {quoted}\npath: x\n\
             variables: {{}}\ntags: []\n---\n"
        ),
    )
    .unwrap();
    dir
}

// ---------------------------------------------------------------------------
// Name hygiene — enforced on every platform
// ---------------------------------------------------------------------------

/// Every name fastf produces must be creatable on Windows. This is the property
/// that `sanitize_name` exists to guarantee, checked by actually creating the
/// directory rather than by reasoning about the rules.
#[test]
fn sanitized_names_are_actually_creatable() {
    let tmp = tempfile::tempdir().unwrap();
    let hostile = [
        "CON",
        "con",
        "NUL",
        "PRN",
        "AUX",
        "COM1",
        "LPT9", // reserved devices
        "CON.txt",
        "nul.tar.gz", // reserved with extensions
        "Draft.",
        "Draft ",
        "Draft . .", // trailing dot/space
        "a:b*c?d",
        "pipe|name",
        "quote\"name", // illegal characters
        "tab\tname",
        "nul\u{0}byte", // control characters
        "Ünïcödé",
        "проект",
        "日本語",
        "emoji🎬name", // non-ASCII
        "normal_name",
        "Release v1.2.3", // must pass through untouched
    ];

    for raw in hostile {
        let safe = naming::sanitize_name(raw);
        if safe.is_empty() {
            continue; // e.g. ".." reduces to nothing; callers reject it
        }
        let dir = tmp.path().join(&safe);
        fs::create_dir(&dir)
            .unwrap_or_else(|e| panic!("sanitize_name({raw:?}) => {safe:?} is not creatable: {e}"));

        // And the name on disk must be exactly what we asked for — Windows
        // silently drops trailing dots and spaces, which would desynchronize
        // the recorded folder name from reality.
        let on_disk = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n == &safe);
        assert_eq!(
            on_disk.as_deref(),
            Some(safe.as_str()),
            "sanitize_name({raw:?}) => {safe:?} did not round-trip through the filesystem"
        );
        fs::remove_dir(&dir).unwrap();
    }
}

/// Renaming only the capitalisation is a normal tidy-up and must work.
#[test]
fn case_only_rename_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    write_project(base, "myproject", "ID0001");
    fs::write(base.join("myproject/keep.txt"), "content").unwrap();

    let project = library::scan_base(base).remove(0);
    let renamed = library::rename_project_unlocked(&project, "MyProject").unwrap();

    assert_eq!(renamed.name, "MyProject");
    assert_eq!(
        fs::read_to_string(renamed.path.join("keep.txt")).unwrap(),
        "content",
        "content must survive the two-step rename"
    );
    let on_disk = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.eq_ignore_ascii_case("myproject"))
        .expect("folder present");
    assert_eq!(on_disk, "MyProject", "the new casing must reach the disk");
    assert_eq!(library::scan_base(base).len(), 1);
}

/// The same tidy-up, on a name that is not ASCII.
///
/// `eq_ignore_ascii_case` finds nothing to fold in `проект` against `ПРОЕКТ`,
/// but NTFS *is* case-insensitive over Cyrillic: a rename classified as an
/// ordinary one finds the source sitting at the target and refuses with
/// `rename target already exists` — naming the very folder it was asked to
/// rename.
#[test]
fn case_only_rename_round_trips_for_non_ascii_names() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    write_project(base, "проект", "ID0001");
    fs::write(base.join("проект/keep.txt"), "content").unwrap();

    let project = library::scan_base(base).remove(0);
    let renamed = library::rename_project_unlocked(&project, "ПРОЕКТ")
        .expect("a non-ASCII case-only rename is the same tidy-up as an ASCII one");

    assert_eq!(renamed.name, "ПРОЕКТ");
    assert_eq!(
        fs::read_to_string(renamed.path.join("keep.txt")).unwrap(),
        "content",
        "content must survive the two-step rename"
    );
    assert_eq!(
        library::scan_base(base).len(),
        1,
        "one project, and no staging folder stranded under a dot-prefixed name"
    );
}

/// A case-only rename that cannot commit must put the project back where it was.
///
/// The two-step dance parks the folder under a dot-prefixed staging name, and
/// discovery skips dot-prefixed directories — so a rollback that does not happen
/// does not merely fail the rename, it makes the project vanish. On a
/// case-sensitive filesystem the target of a case-only rename is a genuinely
/// different path, which is what lets this be tested with a real occupied target
/// rather than an injected error.
#[cfg(unix)]
#[test]
fn a_case_only_rename_that_cannot_commit_restores_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    write_project(base, "myproject", "ID0001");
    fs::write(base.join("myproject/keep.txt"), "content").unwrap();

    // Occupy the target with something that cannot be renamed over.
    fs::create_dir(base.join("MyProject")).unwrap();
    fs::write(base.join("MyProject/squatter.txt"), "not ours").unwrap();

    let project = library::scan_base(base).remove(0);
    let err = library::rename_project_unlocked(&project, "MyProject")
        .expect_err("renaming onto an occupied target must fail");
    let message = format!("{err:#}");
    assert!(
        message.contains("myproject") && message.contains("MyProject"),
        "the failure must name both folders: {message}"
    );

    // The project is back under its original name, intact and discoverable.
    assert_eq!(
        fs::read_to_string(base.join("myproject/keep.txt")).unwrap(),
        "content"
    );
    let staged: Vec<String> = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(
        staged.is_empty(),
        "no staging folder may be left: {staged:?}"
    );
    let found = library::scan_base(base);
    assert_eq!(found.len(), 1, "the project must still be discoverable");
    assert_eq!(found[0].name, "myproject");
    assert_eq!(
        fs::read_to_string(base.join("MyProject/squatter.txt")).unwrap(),
        "not ours",
        "an unrelated folder must not be touched"
    );
}

/// Non-ASCII project names must survive a full create → discover → rename cycle.
#[test]
fn non_ascii_names_round_trip_through_discovery() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    for (folder, id) in [("Ünïcödé_проект", "ID0001"), ("映画_🎬", "ID0002")] {
        write_project(base, folder, id);
    }
    let found = library::scan_base(base);
    assert_eq!(found.len(), 2, "unicode folders must be discoverable");

    let target = found
        .iter()
        .find(|p| p.name.contains("Ünïcödé"))
        .expect("unicode project found");
    let renamed = library::rename_project_unlocked(target, "Ünïcödé_renamed").unwrap();
    assert_eq!(renamed.name, "Ünïcödé_renamed");
    assert!(renamed.path.is_dir());
}

/// A template `slug` whose `structure:` holds the folder `folder`, if any,
/// and whose `files/` holds the file `file`, if any, beside a README. Its
/// variables are `name`, and `n`, which a name can be made of.
fn template_with(sb: &Sandbox, slug: &str, folder: Option<&str>, file: Option<&str>) {
    let dir = sb.install.join("templates").join(slug);
    fs::create_dir_all(dir.join("files")).unwrap();
    let structure = folder
        .map(|name| format!("structure:\n  - name: '{name}'\n"))
        .unwrap_or_default();
    fs::write(
        dir.join("template.yaml"),
        format!(
            "name: Names\nslug: {slug}\nnaming_pattern: \"{{id}}_{{name}}\"\n\
             id:\n  prefix: N\n  digits: 4\n\
             variables:\n  - slug: name\n    label: Name\n    type: text\n\
             \x20   required: true\n    transform: none\n\
             \x20 - slug: n\n    label: N\n    type: text\n\
             \x20   required: false\n    transform: none\n{structure}"
        ),
    )
    .unwrap();
    fs::write(dir.join("files/README.md"), "{name}\n").unwrap();
    if let Some(file) = file {
        fs::write(dir.join("files").join(file), "{name}\n").unwrap();
    }
}

/// Each template name Windows cannot open is refused by name at the
/// preview, the create and the apply alike, before anything is written:
/// a base is often a drive Windows reads too. The literal file names exist
/// only where the system lets a template hold them; a folder is declared
/// in `template.yaml` and a name a variable makes is legal on disk, so
/// those run everywhere. (`a:b.txt` reads as a drive letter, which a
/// template is refused for when it loads.)
#[test]
fn a_template_name_windows_cannot_open_is_refused_before_anything_is_written() {
    let mut cases: Vec<(&str, Option<&str>, Option<&str>, &str)> = vec![
        ("dev-folder", Some("COM1"), None, "'COM1'"),
        ("colon-folder", Some("take:2.txt"), None, "'take:2.txt'"),
        ("dot-folder", Some("notes."), None, "'notes.'"),
        ("aux-folder", Some("aux.md"), None, "'aux.md'"),
        ("made-by-a-value", None, Some("COM{n}.txt"), "'COM1.txt'"),
    ];
    if cfg!(unix) {
        cases.extend([
            ("aux-file", None, Some("aux.md"), "'aux.md'"),
            ("colon-file", None, Some("take:2.txt"), "'take:2.txt'"),
            ("dot-file", None, Some("notes."), "'notes.'"),
        ]);
    }
    let sb = Sandbox::new();
    for (slug, folder, file, named) in cases {
        template_with(&sb, slug, folder, file);
        let target = sb.tmp.path().join(format!("apply-{slug}"));
        fs::create_dir(&target).unwrap();
        let target = target.display().to_string();
        for args in [
            vec!["new", slug, "--name=Shoot", "--n=1", "--dry-run"],
            vec![
                "new",
                slug,
                "--name=Shoot",
                "--n=1",
                "--yes",
                "--no-preview",
            ],
            vec!["apply", slug, &target, "--name=Shoot", "--n=1", "--dry-run"],
            vec!["apply", slug, &target, "--name=Shoot", "--n=1", "--yes"],
        ] {
            let said = sb.fails(&args);
            assert!(
                said.contains(named) && said.contains("Windows cannot open"),
                "`fastf {}` said: {said}",
                args.join(" ")
            );
        }
        let in_the_base: Vec<_> = fs::read_dir(&sb.base)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        assert!(in_the_base.is_empty(), "{slug}: {in_the_base:?}");
        assert_eq!(
            fs::read_dir(&target).unwrap().count(),
            0,
            "{slug}: the apply wrote into its target"
        );
    }
    assert_eq!(sb.local_counter(), 0, "no number was minted");
}

/// Every name the shipped templates would create — the two a first run
/// installs and the gallery in `examples/templates/` — is one Windows can
/// open, before its tokens are filled in.
#[test]
fn no_shipped_template_holds_a_name_windows_cannot_open() {
    fn names_under(root: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            out.push(entry.file_name().to_string_lossy().into_owned());
            if entry.file_type().unwrap().is_dir() {
                names_under(&entry.path(), out);
            }
        }
    }
    fn folder_names(nodes: &[fastf::core::template::FolderNode], out: &mut Vec<String>) {
        for node in nodes {
            out.extend(node.name.split('/').map(str::to_string));
            folder_names(&node.children, out);
        }
    }
    let sb = Sandbox::new();
    let bundled = sb.install.join("templates");
    let gallery = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/templates");
    let mut templates = 0;
    for root in [bundled, gallery] {
        for entry in fs::read_dir(&root).unwrap().flatten() {
            let template = fastf::core::template::Template::load_with(
                &entry.path().join("template.yaml"),
                fastf::core::template::FileBuffer::Skip,
            )
            .unwrap_or_else(|error| panic!("{}: {error:#}", entry.path().display()));
            let mut names = Vec::new();
            folder_names(&template.structure, &mut names);
            names_under(&entry.path().join("files"), &mut names);
            for name in names {
                assert_eq!(
                    naming::windows_refuses(&name),
                    None,
                    "{}: {name:?}",
                    entry.path().display()
                );
            }
            templates += 1;
        }
    }
    assert!(
        templates >= 10,
        "the bundled pair and the gallery: {templates}"
    );
}

/// A template named by its one variable, so a test chooses the folder name.
fn named_template(sb: &Sandbox) {
    let dir = sb.install.join("templates/named");
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(
        dir.join("template.yaml"),
        "name: Named\nslug: named\nnaming_pattern: \"{name}\"\n\
         id:\n  prefix: ID\n  digits: 4\n\
         variables:\n  - slug: name\n    label: Name\n    type: text\n\
         \x20   required: true\n    transform: none\n",
    )
    .unwrap();
}

/// The names in `base`, fastf's own dot-names left out, sorted.
fn names_in(base: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// `Album` beside `album` is one folder to Windows, and to any drive it
/// reads too. A create takes the next free name, or with
/// `on_name_collision = error` refuses, naming the folder that is there.
#[test]
fn a_create_never_makes_a_name_that_differs_from_another_only_in_case() {
    let sb = Sandbox::new();
    named_template(&sb);
    sb.plant_project(&sb.base, "album", "ID0001");

    sb.ok(&["config", "set", "on-name-collision", "error"]);
    let said = sb.fails(&["new", "named", "--name=Album", "--yes", "--no-preview"]);
    assert!(said.contains("'album'"), "{said}");
    assert_eq!(names_in(&sb.base), ["album"]);

    sb.ok(&["config", "set", "on-name-collision", "suffix"]);
    sb.ok(&["new", "named", "--name=Album", "--yes", "--no-preview"]);
    assert_eq!(names_in(&sb.base), ["Album_2", "album"]);
}

/// A rename, and register's `--rename`, refuse a name another folder in
/// the base has in other capitals, naming it; a folder of that name in
/// another base is no matter, and a project may change the case of its own
/// name.
#[test]
fn a_rename_refuses_a_name_another_folder_has_in_other_capitals() {
    let sb = Sandbox::new();
    named_template(&sb);
    let bases = sb.with_bases(&["other"]);
    sb.plant_project(&sb.base, "album", "ID0001");
    sb.plant_project(&sb.base, "Shoot", "ID0002");
    sb.plant_project(&bases[0], "single", "ID0003");

    let said = sb.fails(&["rename", "ID0002", "Album", "--yes"]);
    assert!(said.contains("'album'"), "{said}");
    assert_eq!(names_in(&sb.base), ["Shoot", "album"]);

    let unregistered = sb.base.join("Draft");
    fs::create_dir(&unregistered).unwrap();
    let out = sb.run(&[
        "register",
        &unregistered.display().to_string(),
        "--template",
        "named",
        "--name=ALBUM",
        "--rename",
        "--yes",
    ]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("'album'"), "{said}");
    assert_eq!(names_in(&sb.base), ["Draft", "Shoot", "album"]);

    sb.ok(&["rename", "ID0003", "ALBUM", "--yes"]);
    assert_eq!(names_in(&bases[0]), ["ALBUM"]);
    sb.ok(&["rename", "ID0001", "Album", "--yes"]);
    assert_eq!(names_in(&sb.base), ["Album", "Draft", "Shoot"]);
}

// ---------------------------------------------------------------------------
// Windows-only behaviours
// ---------------------------------------------------------------------------

/// Deleting a project containing read-only files must work.
///
/// Windows refuses to delete a read-only file, and `remove_dir_all` gives up on
/// the whole tree when it hits one. Assets copied from a network share, a CD, or
/// a git object store are routinely read-only.
#[cfg(windows)]
#[test]
fn delete_succeeds_despite_read_only_files() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let dir = write_project(base, "proj", "ID0001");
    let locked = dir.join("readonly.txt");
    fs::write(&locked, "immutable").unwrap();
    let mut perms = fs::metadata(&locked).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&locked, perms).unwrap();

    // A folder carrying the read-only attribute too: `desktop.ini` folders do.
    let sealed = dir.join("sealed");
    fs::create_dir(&sealed).unwrap();
    fs::write(sealed.join("inside.txt"), "x").unwrap();
    let mut folder = fs::metadata(&sealed).unwrap().permissions();
    folder.set_readonly(true);
    fs::set_permissions(&sealed, folder).unwrap();

    let project = library::scan_base(base).remove(0);
    library::delete_project_unlocked(&project).expect("read-only file must not block deletion");
    assert!(!dir.exists());
    // Not only gone from its place: removed, with no hidden folder left.
    let hidden: Vec<_> = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".fastf-deleted-"))
        .collect();
    assert!(hidden.is_empty(), "left behind: {hidden:?}");
}

/// A handle held briefly by another process (antivirus, the search indexer,
/// Explorer's preview pane) must not fail the operation outright — the retry
/// layer exists for exactly this.
#[cfg(windows)]
#[test]
fn transient_sharing_violation_is_retried_not_fatal() {
    use std::os::windows::fs::OpenOptionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("tree");
    fs::create_dir_all(&dir).unwrap();
    let victim = dir.join("scanned.bin");
    fs::write(&victim, vec![0u8; 1024]).unwrap();

    // share_mode(0) denies all sharing — the same thing a scanner does while it
    // reads a freshly written file. Deletion fails until this handle closes.
    let handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&victim)
        .expect("opening exclusively");

    // Release it partway through the retry schedule (10/20/40/80/160 ms).
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(handle);
    });

    let result = fastf::util::fs_retry::remove_dir_all(&dir);
    releaser.join().unwrap();

    assert!(
        result.is_ok(),
        "a transient sharing violation should be waited out, got {result:?}"
    );
    assert!(!dir.exists());
}

/// A same-filesystem move of a project containing a junction must succeed and
/// keep the junction — `fs::rename` copies nothing, so there is nothing to lose.
///
/// The staged (copying) path carries a junction as a junction; that is covered
/// in `library`'s unit tests, which can reach the private path without needing
/// two real filesystems.
#[cfg(windows)]
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "asserts the fixture is a junction, which std reports as a symlink"
)]
fn same_filesystem_move_preserves_a_junction() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("shared_assets");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("payload.bin"), vec![3u8; 2048]).unwrap();

    let base = tmp.path().join("base");
    fs::create_dir_all(&base).unwrap();
    let dir = write_project(&base, "proj", "ID0001");
    fs::write(dir.join("ordinary.txt"), "keep me").unwrap();

    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(dir.join("linked"))
        .arg(&target)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !made {
        eprintln!("skipping: the OS refused to create a junction");
        return;
    }

    let project = library::scan_base(&base).remove(0);
    assert!(
        fs::symlink_metadata(dir.join("linked"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the fixture must really hold a junction"
    );

    // Same filesystem → atomic rename, nothing copied, so the junction rides
    // along untouched and the move is allowed.
    let other_base = tmp.path().join("other");
    fs::create_dir_all(&other_base).unwrap();
    let moved = library::move_project(&project, &other_base)
        .expect("a same-filesystem move copies nothing and must be allowed");

    assert!(moved.path.join("ordinary.txt").is_file(), "content moved");
    assert!(
        moved.path.join("linked").exists(),
        "the junction must survive a rename-based move"
    );
    assert!(
        moved.path.join("linked/payload.bin").is_file(),
        "the junction must still resolve to its target"
    );
    assert!(
        target.join("payload.bin").is_file(),
        "the junction's target must be untouched"
    );
    assert!(!dir.exists(), "source folder gone after a successful move");
}

/// Paths beyond MAX_PATH must work end to end. `canonicalize` returns the
/// `\\?\` form that makes this possible; the display layer strips it, and that
/// separation is what this checks.
#[cfg(windows)]
#[test]
fn long_paths_work_and_display_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let mut deep = tmp.path().to_path_buf();
    for _ in 0..4 {
        deep = deep.join("x".repeat(60));
    }
    if fs::create_dir_all(&deep).is_err() {
        eprintln!("skipping: long paths unavailable on this system");
        return;
    }

    let dir = write_project(&deep, "proj", "ID0001");
    assert!(
        dir.display().to_string().len() > 260,
        "test should exceed MAX_PATH, got {}",
        dir.display().to_string().len()
    );

    let found = library::scan_base(&deep);
    assert_eq!(found.len(), 1, "long-path project must be discoverable");

    // Canonical form keeps the prefix (that is what makes it work); the
    // rendered form must not show it.
    let canonical = dir.canonicalize().unwrap();
    let shown = fastf::util::paths::display_path(&canonical);
    assert!(
        !shown.starts_with(r"\\?\"),
        "verbatim prefix leaked into display output: {shown}"
    );
    assert!(Path::new(&shown).is_absolute());
}

// ---------------------------------------------------------------------------
// Post-create on cmd.exe
// ---------------------------------------------------------------------------

/// `cmd.exe` expands `%VAR%` inside the command line it reconstructs, *after*
/// std has quoted the arguments. A project folder called `%USERPROFILE%` is a
/// legal folder name, and `cmd /c start "" <path>` opens the user's home
/// directory instead of it.
///
/// So the path never appears in a command line at all: the shell gets
/// `"%FASTF_PROJECT_PATH%"`, which expands to the variable fastf set, not
/// to anything in the folder's own name. `&` is the other half of the same
/// problem — it is `cmd`'s command separator and is legal in a folder name.
#[cfg(windows)]
#[test]
fn a_windows_project_name_with_percent_and_ampersand_cannot_reach_cmd() {
    use fastf::core::post_create::{PROJECT_PATH_VAR, rewrite_path_token};

    let rewritten = rewrite_path_token("if exist {path} echo yes");
    assert!(
        !rewritten.contains("{path}"),
        "the token must not survive: {rewritten}"
    );
    assert_eq!(
        rewritten,
        format!("if exist \"%{PROJECT_PATH_VAR}%\" echo yes"),
        "the Windows expansion must be the quoted variable"
    );

    // A quoted token is replaced as a unit rather than double-quoted, which on
    // cmd would make the argument an empty string followed by a bare path.
    assert_eq!(
        rewrite_path_token("code \"{path}\""),
        format!("code \"%{PROJECT_PATH_VAR}%\"")
    );
}

/// The names themselves are creatable and survive discovery — otherwise the
/// case above would be theoretical.
///
/// **Not `cfg(windows)`**, even though the syntax it names is cmd's: `%` and `&`
/// are legal in a folder name on every platform, and the failure this catches —
/// a `%`-leading name that will not round-trip through frontmatter — is
/// platform-independent. Gated to Windows, it could only fail on CI.
#[test]
fn folder_names_that_are_cmd_syntax_round_trip_through_discovery() {
    let tmp = tempfile::tempdir().unwrap();
    for folder in ["%USERPROFILE%", "Q1 & Q2", "100%25"] {
        let sanitized = naming::sanitize_name(folder);
        assert_eq!(sanitized, folder, "these are all legal folder names");
        write_project(tmp.path(), folder, "ID0001");
    }

    let found = library::scan_base(tmp.path());
    assert_eq!(found.len(), 3, "all three must be discoverable");
}

/// A junction is a link. `contained_destination` must refuse to write through
/// one exactly as it refuses a symlink on unix, or the containment guarantee
/// holds on one platform and not the other.
///
/// This is the reason `paths::is_link_like` tests the reparse-point attribute
/// rather than only `FileType::is_symlink()`: there is one definition of "link"
/// in the crate, and it is the widest one.
#[cfg(windows)]
#[test]
fn apply_refuses_to_write_through_a_junction_in_the_target() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    let target = tmp.path().join("target");
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(&target).unwrap();

    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(target.join("docs"))
        .arg(&outside)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !made {
        eprintln!("skipping: the OS refused to create a junction");
        return;
    }

    let error = fastf::util::paths::contained_destination(&target, Path::new("docs/new.md"))
        .expect_err("a junction mid-path must be refused")
        .to_string();
    assert!(
        error.contains("refusing to write through a link"),
        "unexpected error: {error}"
    );
    assert_eq!(
        fs::read_dir(&outside).unwrap().count(),
        0,
        "nothing may be created beyond the junction"
    );
}
