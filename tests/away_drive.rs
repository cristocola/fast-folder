//! **A drive that is not there is not written to.** Unplugged, a drive named
//! in `/etc/fstab` leaves its mount point behind as an empty folder on the
//! disk above, and whatever lands there is hidden once the drive is back.
//!
//! `fs:drive-away` stands a folder holding `.fastf-test-away` for that empty
//! mount point; the reading of `fstab` itself is tested over text beside
//! `util::fs_kind`. Debug builds only, like every suite that arms a failpoint.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

mod common;

use common::Sandbox;

const MARKER: &str = ".fastf-test-away";

struct Library {
    sb: Sandbox,
    /// The mount point of the drive that is away, itself a configured base.
    drive: PathBuf,
    project: PathBuf,
}

fn library() -> Library {
    let sb = Sandbox::new();
    sb.write_template("race");
    let drive = sb.with_bases(&["drive"]).remove(0);
    let project = sb.plant_project(&sb.base, "2026-01-01_Shoot_ID0007", "ID0007");
    fs::write(project.join("take.mov"), "frames").unwrap();
    Library { sb, drive, project }
}

fn unplug(folder: &Path) {
    fs::write(folder.join(MARKER), "").unwrap();
}

fn run(library: &Library, args: &[&str]) -> (bool, String) {
    let out = library
        .sb
        .command()
        .args(args)
        .env("FASTF_FAULT", "fs:drive-away")
        .stdin(Stdio::null())
        .output()
        .expect("running fastf");
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

/// Refused for the drive, by name, and nothing made at its mount point.
fn refused(library: &Library, args: &[&str]) {
    let (ok, said) = run(library, args);
    assert!(!ok, "`fastf {}` went ahead:\n{said}", args.join(" "));
    assert!(
        said.contains("is in /etc/fstab but nothing is mounted there"),
        "`fastf {}`:\n{said}",
        args.join(" ")
    );
    untouched(&library.drive);
}

fn untouched(drive: &Path) {
    let held: Vec<String> = fs::read_dir(drive)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != MARKER)
        .collect();
    assert!(held.is_empty(), "written into the mount point: {held:?}");
}

#[test]
fn a_move_onto_a_drive_that_is_away_is_refused_by_path_and_by_name() {
    let library = library();
    unplug(&library.drive);
    let drive = library.drive.display().to_string();
    refused(&library, &["move", "ID0007", &drive, "--yes"]);
    refused(&library, &["move", "ID0007", "drive", "--yes"]);
    refused(&library, &["move", "ID0007", "--yes"]);
    assert!(library.project.join("take.mov").is_file());
}

#[test]
fn a_create_is_refused_while_its_drive_is_away() {
    let library = library();
    unplug(&library.drive);
    for folder in [library.drive.clone(), library.drive.join("Projects")] {
        refused(
            &library,
            &[
                "new",
                "race",
                "--name=Solo",
                "--yes",
                "--no-post",
                "--base-dir",
                &folder.display().to_string(),
            ],
        );
    }
}

/// A folder the drive holds does not exist while it is away: the drive is
/// named, not the missing folder.
#[test]
fn a_copy_onto_a_drive_that_is_away_is_refused() {
    let library = library();
    let sb = &library.sb;
    let stick = sb.tmp.path().join("stick");
    fs::create_dir_all(&stick).unwrap();
    unplug(&stick);
    for folder in [stick.clone(), stick.join("backups")] {
        let (ok, said) = run(
            &library,
            &["copy-to", "ID0007", &folder.display().to_string(), "--yes"],
        );
        assert!(!ok && said.contains("nothing is mounted there"), "{said}");
    }
    untouched(&stick);
}

/// The drive's own mount point sits in a base, so it looks like any folder
/// waiting to be registered.
#[test]
fn a_register_and_an_apply_into_a_drive_that_is_away_are_refused() {
    let library = library();
    let stick = library.sb.base.join("stick");
    fs::create_dir_all(&stick).unwrap();
    unplug(&stick);
    let path = stick.display().to_string();
    for args in [
        vec!["register", path.as_str()],
        vec!["apply", "race", path.as_str(), "--name=Solo", "--yes"],
    ] {
        let (ok, said) = run(&library, &args);
        assert!(!ok && said.contains("nothing is mounted there"), "{said}");
    }
    untouched(&stick);
}

/// Reading commands rewrite a base's index and counter; not on the disk under
/// a drive that is away.
#[test]
fn reading_the_library_writes_nothing_under_a_drive_that_is_away() {
    let library = library();
    unplug(&library.drive);
    for args in [
        &["recent"][..],
        &["reindex"],
        &["id", "show"],
        &["id", "sync"],
        &["new", "race", "--name=Solo", "--yes", "--no-post"],
    ] {
        let (ok, said) = run(&library, args);
        assert!(ok, "`fastf {}`:\n{said}", args.join(" "));
        untouched(&library.drive);
    }
}

/// Setting it writes `config.toml` only.
#[test]
fn a_base_on_a_drive_that_is_away_can_be_set_and_nothing_is_made() {
    let library = library();
    unplug(&library.drive);
    let wanted = library.drive.join("Projects").display().to_string();
    for key in ["base-dir", "bases"] {
        let (ok, said) = run(&library, &["config", "set", key, &wanted]);
        assert!(ok, "{key}:\n{said}");
        untouched(&library.drive);
    }
}

/// A move killed after its publish, whose target drive is then unplugged: the
/// record waits for the drive instead of being forgotten.
#[test]
fn a_record_on_a_drive_that_is_away_is_kept() {
    let library = library();
    let crashed = library
        .sb
        .command()
        .args(["move", "ID0007", &library.drive.display().to_string()])
        .arg("--yes")
        .env(
            "FASTF_FAULT",
            "move:force-staged,move:after-publication:abort",
        )
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!crashed.status.success());
    let records = || {
        fs::read_dir(library.sb.install.join("records"))
            .map(|held| held.count())
            .unwrap_or(0)
    };
    assert_eq!(records(), 1);

    let held = library.sb.tmp.path().join("the-drive");
    fs::rename(&library.drive, &held).unwrap();
    fs::create_dir(&library.drive).unwrap();
    unplug(&library.drive);
    let (ok, said) = run(&library, &["reconcile"]);
    assert!(ok, "{said}");
    assert_eq!(records(), 1, "the record was dropped:\n{said}");
    untouched(&library.drive);

    fs::remove_file(library.drive.join(MARKER)).unwrap();
    fs::remove_dir(&library.drive).unwrap();
    fs::rename(&held, &library.drive).unwrap();
    let (ok, said) = run(&library, &["reconcile"]);
    assert!(ok, "{said}");
    assert!(!library.project.exists(), "{said}");
}

/// The drive goes while a move or a copy is under way, unmounted from its
/// `fstab` point or pulled and still in the mount table: one sentence says so,
/// the original is whole, and a reconcile with the drive back leaves nothing
/// half made.
#[test]
fn a_drive_that_goes_away_during_a_move_or_a_copy_is_named() {
    for (fault, marker) in [
        ("fs:drive-away", MARKER),
        ("fs:device-gone", ".fastf-test-gone"),
    ] {
        for (verb, stop) in [
            // The errors a lost drive gives, each with a sentence of its own
            // that must not come first.
            ("move", "move:force-staged,move:after-staging:eio"),
            ("copy-to", "copy:after-staging:enotconn"),
        ] {
            // An unmounted source has no files left to fail on, so only the
            // pulled stick is asked about from that side too.
            lose(fault, marker, verb, stop, false);
            if fault == "fs:device-gone" {
                lose(fault, marker, verb, stop, true);
            }
        }
    }
}

/// One move or copy during which the target's drive, or the source's, is lost.
fn lose(fault: &str, marker: &str, verb: &str, stop: &str, source: bool) {
    let what = format!("{fault} {verb}, source lost: {source}");
    let library = library();
    let target = if verb == "move" {
        library.drive.clone()
    } else {
        let stick = library.sb.tmp.path().join("stick");
        fs::create_dir_all(&stick).unwrap();
        stick
    };
    let said_path = library.sb.tmp.path().join("said");
    let said = fs::File::create(&said_path).unwrap();
    let mut child = library
        .sb
        .command()
        .args([verb, "ID0007", &target.display().to_string(), "--yes"])
        .env(
            "FASTF_FAULT",
            format!("{fault},move:each-file:delay-3000,{stop}"),
        )
        .stdin(Stdio::null())
        .stdout(said.try_clone().unwrap())
        .stderr(said)
        .spawn()
        .unwrap();
    // The copy's folder is there once the copy has begun.
    let begun = target.join("2026-01-01_Shoot_ID0007");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !begun.is_dir() {
        assert!(Instant::now() < deadline, "{what}: never began");
        std::thread::sleep(Duration::from_millis(20));
    }
    let lost = if source { &library.sb.base } else { &target };
    fs::write(lost.join(marker), "").unwrap();
    assert!(!child.wait().unwrap().success(), "{what}");
    let said = fs::read_to_string(&said_path).unwrap();
    assert!(
        said.contains("went away during the copy"),
        "{what}:\n{said}"
    );
    for other in ["owned transaction", "kept failing", "stopped answering"] {
        assert!(!said.contains(other), "{what}:\n{said}");
    }
    assert!(library.project.join("take.mov").is_file(), "{what}");

    fs::remove_file(lost.join(marker)).unwrap();
    let (ok, said) = run(&library, &["reconcile"]);
    assert!(ok, "{what}:\n{said}");
    assert!(!begun.exists(), "{what}: half-made copy left:\n{said}");
    assert!(library.project.join("take.mov").is_file(), "{what}");
}
