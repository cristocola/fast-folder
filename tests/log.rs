//! The log and the messages: kept on disk, by every process at once, and read
//! back by `fastf log` and `fastf messages`.

use std::fs;
use std::process::Command;

mod common;

use common::Sandbox;

/// Set on a child this binary starts, to make it the writer rather than the
/// test.
const CHILD: &str = "FASTF_LOG_TEST_CHILD";
const LINES_EACH: usize = 1000;

/// Not a test of its own: the body a child process runs when the test below
/// starts this binary again. It writes its share of the log and leaves.
#[test]
fn log_writer_child() {
    let Some(name) = std::env::var_os(CHILD) else {
        return;
    };
    let name = name.to_string_lossy().into_owned();
    for n in 0..LINES_EACH {
        fastf::util::log::info(format!("{name} line {n} {}", "x".repeat(120)));
    }
}

/// Two processes writing at once leave every line whole: one `write` per
/// event on a file opened for appending, so neither can tear the other's.
#[test]
fn two_processes_writing_at_once_leave_every_line_whole() {
    let sb = Sandbox::new();
    let writers: Vec<_> = ["first", "second"]
        .iter()
        .map(|name| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "log_writer_child",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(CHILD, name)
                .env("FASTF_INSTALL_DIR", &sb.install)
                .env(common::env::home_var(), sb.tmp.path())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut writer in writers {
        assert!(writer.wait().unwrap().success());
    }
    let text = fs::read_to_string(sb.install.join("logs/fastf.log")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2 * LINES_EACH, "every line, and no more");
    for line in lines {
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(fields.len(), 8, "a whole line: {line}");
        assert_eq!(fields[1], "INFO");
        assert_eq!(fields[7].len(), 120, "not torn: {line}");
    }
}

/// After a move the log has its steps with their counts and the messages
/// have its outcome — read back through the two verbs, in another process.
#[cfg(debug_assertions)]
#[test]
fn a_move_leaves_its_steps_in_the_log_and_its_outcome_in_the_messages() {
    let sb = Sandbox::new();
    let bases = sb.with_bases(&["other"]);
    sb.plant_project(&sb.base, "2026-01-01_Shoot_ID0001", "ID0001");
    fs::write(sb.base.join("2026-01-01_Shoot_ID0001/take.mov"), "frames").unwrap();

    let out = sb
        .command()
        .args(["move", "ID0001", &bases[0].display().to_string(), "-y"])
        .env("FASTF_FAULT", "move:force-staged")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    let log = sb.ok(&["log", "-n", "200"]);
    for step in [
        "move ID0001 2026-01-01_Shoot_ID0001",
        "scanned 2 entries",
        "copied 1 file",
        "removed the old copy 2 entries",
        ": done",
    ] {
        assert!(log.contains(step), "`{step}` is in the log:\n{log}");
    }
    let five = sb.ok(&["log", "-n", "5"]);
    assert_eq!(five.lines().count(), 5, "{five}");

    let messages = sb.ok(&["messages"]);
    assert!(
        messages.contains("moved ID0001 2026-01-01_Shoot_ID0001 to"),
        "{messages}"
    );
    // Said by the job that did it, named by its id.
    let job = sb.ok(&["jobs"]);
    let id = job
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    assert!(
        !id.is_empty() && messages.contains(&id),
        "who said it: {messages}\n{job}"
    );
}

/// Nothing written yet reads as an empty log, not an error.
#[test]
fn an_empty_log_says_so() {
    let sb = Sandbox::new();
    let _ = fs::remove_dir_all(sb.install.join("logs"));
    let out = sb.ok(&["log"]);
    assert!(out.contains("The log is empty"), "{out}");
    let out = sb.ok(&["messages"]);
    assert!(out.contains("No messages yet"), "{out}");
}

/// A success reads with one tick. `fastf messages` puts the mark for its
/// level in front of the text, so the text holds none, and a success an older
/// app kept with its tick in its text (`✓  ` or, in the plain alphabet, `+  `)
/// reads with that tick taken off.
#[test]
fn a_success_reads_with_one_tick() {
    let sb = Sandbox::new();
    let records = [
        r#"{"at":"2026-12-11T10:00:00Z","level":"good","source":"app","text":"Created ID0001"}"#,
        r#"{"at":"2026-12-11T10:01:00Z","level":"good","source":"app","text":"✓  Tagged ID0001"}"#,
        r#"{"at":"2026-12-11T10:02:00Z","level":"good","source":"app","text":"+  Noted ID0001"}"#,
    ];
    fs::write(sb.install.join("messages.log"), records.join("\n") + "\n").unwrap();
    let out = sb.ok(&["messages"]);
    for said in ["Created ID0001", "Tagged ID0001", "Noted ID0001"] {
        let line = out
            .lines()
            .find(|line| line.contains(said))
            .unwrap_or_else(|| panic!("{said} is listed:\n{out}"));
        assert_eq!(line.matches('✓').count(), 1, "one tick: {line}");
        assert!(!line.contains("+  "), "no second mark: {line}");
    }
}

/// `log-level` is a key like any other, and `off` keeps the central log
/// quiet.
#[test]
fn the_log_level_is_a_config_key() {
    let sb = Sandbox::new();
    sb.ok(&["config", "set", "log-level", "off"]);
    let show = sb.ok(&["config", "show"]);
    assert!(
        show.contains("log_level:") && show.contains("off"),
        "{show}"
    );
    let refused = sb.fails(&["config", "set", "log-level", "loud"]);
    assert!(
        refused.contains("debug, info, warn, error, off"),
        "{refused}"
    );
}

/// **A job's log holds its steps, not its files**: a line for every entry every
/// walk touches is 85 MB for one move of twelve projects. At the default level
/// a move of two thousand files leaves a short log, and its entries are there
/// only when `log-level trace` asks for them.
#[cfg(debug_assertions)]
#[test]
fn a_jobs_log_holds_its_steps_and_its_entries_only_at_trace() {
    let job_log = |sb: &Sandbox| {
        let jobs = sb.install.join("jobs");
        let newest = fs::read_dir(&jobs)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .max()
            .unwrap();
        fs::read_to_string(newest.join("log")).unwrap()
    };
    let moved = |sb: &Sandbox, target: &std::path::Path| {
        let dir = sb.plant_project(&sb.base, "2026-01-01_Shoot_ID0001", "ID0001");
        fs::create_dir_all(dir.join("takes")).unwrap();
        for n in 0..2000 {
            fs::write(dir.join(format!("takes/t{n}.mov")), "f").unwrap();
        }
        let out = sb
            .command()
            .args(["move", "ID0001", &target.display().to_string(), "-y"])
            .env("FASTF_FAULT", "move:force-staged")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        job_log(sb)
    };

    let sb = Sandbox::new();
    let other = sb.with_bases(&["other"]).remove(0);
    let log = moved(&sb, &other);
    assert!(log.len() < 200 * 1024, "{} bytes", log.len());
    assert!(log.contains("copied 2000 files"), "the steps are there");
    assert!(!log.contains("t1999.mov"), "no entry at the default level");

    let sb = Sandbox::new();
    let other = sb.with_bases(&["other"]).remove(0);
    sb.ok(&["config", "set", "log-level", "trace"]);
    let log = moved(&sb, &other);
    assert!(log.contains("t1999.mov"), "every entry at trace");
}
