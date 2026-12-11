//! `fastf note` and `fastf notes`: what is read from a hand-edited file, and
//! what an editor hands back.

use super::*;

/// `fastf notes` survives a hand-edited PROJECT_INFO.md with multi-byte text
/// where the timestamp goes: a timestamp sliced to 10 *bytes* panics
/// mid-character. This is `hostile_fs.rs`'s promise — corrupt metadata
/// degrades, never panics — kept for the journal body.
#[test]
fn notes_survives_a_hand_edited_journal_timestamp() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let pinfo = dir.join("PROJECT_INFO.md");
    let mut text = fs::read_to_string(&pinfo).unwrap();
    text.push_str("\n## Journal\n\n- 日本語のタイムスタンプ — hand-edited entry\n");
    fs::write(&pinfo, text).unwrap();

    let out = sb.run(&["notes", "ID0001"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked"),
        "fastf notes panicked on a hand-edited timestamp:\n{stderr}"
    );
    assert!(out.status.success(), "fastf notes failed: {out:?}");
}

/// **A note is read as far as it can be, whatever shape it was typed in.**
///
/// Every line under the heading belongs to the note above it, and a line
/// starting with a date starts one, with or without the ` — ` separator.
#[test]
fn notes_reads_a_hand_written_note_and_every_line_under_it() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let pinfo = dir.join("PROJECT_INFO.md");
    // Under the heading the planted file already has — typed the way a
    // person types, not the way fastf writes.
    let mut text = fs::read_to_string(&pinfo).unwrap();
    assert!(text.ends_with("## Notes\n"), "{text:?}");
    text.push_str(
        "\nfree text above the first entry\n\n\
         - 2026-05-01 Should probably call the client again.\n\
         - 2026-05-02T10:00:00Z — Timeline v02 has a render problem\n\
         render with quicktime\n",
    );
    fs::write(&pinfo, text).unwrap();

    let out = sb.ok(&["notes", "ID0001"]);
    for line in [
        "free text above the first entry",
        "2026-05-01  Should probably call the client again.",
        "2026-05-02  Timeline v02 has a render problem",
        "render with quicktime",
        "3 notes",
    ] {
        assert!(out.contains(line), "missing {line:?} in:\n{out}");
    }
    // `--since` compares the day, and leaves the undated note out.
    let out = sb.ok(&["notes", "ID0001", "--since", "2026-05-02"]);
    assert!(
        out.contains("render problem") && !out.contains("free text"),
        "{out}"
    );
    assert!(out.contains("1 note\n"), "{out}");
}

/// **A multi-line note round-trips through `note add` and `notes`.** Lines
/// 2+ are written indented under the first and read back with it, so a note
/// read from stdin or an editor keeps every line.
#[test]
fn a_multi_line_note_round_trips() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let mut child = sb
        .spawn_with_stdin(&["note", "add", "ID0001", "-"])
        .expect("spawn note add");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin");
        stdin
            .write_all(b"client made a poem for me\n\noh you who edit my videos\nroad is long\n")
            .unwrap();
    }
    let status = child.wait().unwrap();
    assert!(status.success(), "note add failed: {status}");

    let file = fs::read_to_string(dir.join("PROJECT_INFO.md")).unwrap();
    assert!(
        file.ends_with(
            " — client made a poem for me\n\n  oh you who edit my videos\n  road is long\n"
        ),
        "the note's other lines are indented under its first:\n{file}"
    );
    let out = sb.ok(&["notes", "ID0001"]);
    assert!(out.contains("client made a poem for me"), "{out}");
    assert!(
        out.contains("oh you who edit my videos") && out.contains("road is long"),
        "{out}"
    );
    assert!(out.contains("1 note\n"), "{out}");
}

/// `note add` with no message resolves the editor through the documented
/// `$EDITOR` fallback; the raw `editor` config field is empty on an
/// unconfigured install.
#[test]
fn note_add_falls_back_to_the_editor_env_var() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "proj", "ID0001");

    // `true` exits 0 and writes nothing, so the note comes back empty — which
    // only happens if the editor was actually launched.
    let editor = if cfg!(windows) { "cmd" } else { "true" };
    let out = sb
        .command()
        .args(["note", "add", "ID0001"])
        .env("EDITOR", editor)
        .output()
        .expect("running fastf");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("launching editor ''"),
        "the $EDITOR fallback was skipped:\n{stderr}"
    );
}

/// `note add` holds no write handle on the scratch file while the editor runs.
/// Windows Notepad saves by reopening the file for writing with
/// `FILE_SHARE_READ` alone, so a handle fastf keeps open is a sharing
/// violation on every save: Notepad falls back to a Save As dialog, and the
/// note never reaches the journal.
#[cfg(windows)]
#[test]
fn note_add_survives_an_editor_that_saves_like_notepad() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");

    // The editor string is split on whitespace, so the script's path may not
    // hold any; a temp dir that does is a limit of this harness, not a defect.
    let script = sb.tmp.path().join("notepad-like.ps1");
    if script.display().to_string().contains(' ') {
        eprintln!("skipping: the temp dir path contains a space");
        return;
    }
    // Exactly Notepad's open: create-or-truncate, write access, readers only.
    fs::write(
        &script,
        "$path = $args[0]\n\
         try {\n\
         $stream = [System.IO.File]::Open($path, 'Create', 'Write', 'Read')\n\
         } catch {\n\
         [Console]::Error.WriteLine('sharing violation: ' + $_.Exception.Message)\n\
         exit 1\n\
         }\n\
         $writer = New-Object System.IO.StreamWriter($stream)\n\
         $writer.WriteLine('written by the editor')\n\
         $writer.Dispose()\n\
         exit 0\n",
    )
    .unwrap();
    let editor = format!(
        "powershell -NoProfile -ExecutionPolicy Bypass -File {}",
        script.display()
    );

    let out = sb
        .command()
        .args(["note", "add", "ID0001"])
        .env("EDITOR", &editor)
        .output()
        .expect("running fastf");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "an editor that saves the way Notepad does must be able to save:\n{stderr}"
    );
    let pinfo = fs::read_to_string(dir.join("PROJECT_INFO.md")).unwrap();
    assert!(
        pinfo.contains("written by the editor"),
        "the editor's text never reached the journal:\n{pinfo}"
    );
}

/// An editor that failed did not open the project, whatever it exited for.
///
/// The editor's exit status is the answer, not the spawn: on Windows
/// `cmd /c start` spawns for an editor that does not exist, so a typo in the
/// `editor` key would report success over nothing at all.
///
/// Unix-only for the fixture: `false` is coreutils' one-line "exit 1", always
/// present, and `common::recorder` hard-codes `exit 0` so it cannot say this.
#[cfg(unix)]
#[test]
fn an_editor_that_failed_is_not_reported_as_having_opened_anything() {
    let sb = Sandbox::new();
    sb.write_template("race");
    sb.ok(&["config", "set", "post_create.open_in_editor", "true"]);
    sb.ok(&["config", "set", "editor", "false"]);

    let out = sb.run(&["new", "race", "--name=One", "--yes", "--no-preview"]);
    assert!(
        out.status.success(),
        "the project is still created: {out:?}"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout.contains("opened in") && !stderr.contains("opened in"),
        "nothing opened, so nothing may say it did:\n{stdout}{stderr}"
    );
    assert!(
        stdout.contains("could not open editor") || stderr.contains("could not open editor"),
        "and the failure is worth a word:\n{stdout}{stderr}"
    );
}

/// A project with `n` dated notes, one a day from 2026-01-01, each saying
/// its number (`note 1` … `note n`).
fn project_with_notes(sb: &Sandbox, n: usize) -> std::path::PathBuf {
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    for i in 1..=n {
        let day = chrono_day(i);
        super::journal::plant_note(&dir, &format!("{day}T10:00:00Z"), &format!("note {i}"));
    }
    dir
}

/// The `i`-th day from 2026-01-01, as `YYYY-MM-DD` (months of 28 days are
/// enough for a test that only needs the order).
fn chrono_day(i: usize) -> String {
    let i = i - 1;
    format!("2026-{:02}-{:02}", i / 28 + 1, i % 28 + 1)
}

/// **A long journal shows its end.** With 40 notes `fastf notes` prints the
/// newest 30 in file order, the oldest of them first, and the footer says
/// how many were left out and how to see them; `--all` prints every one and
/// `-n` any number.
#[test]
fn notes_shows_the_newest_thirty_and_says_so() {
    let sb = Sandbox::new();
    project_with_notes(&sb, 40);

    let out = sb.ok(&["notes", "ID0001"]);
    assert!(!out.contains("note 10\n"), "{out}");
    let first = out.find("note 11\n").expect("note 11 is the oldest shown");
    let last = out.find("note 40\n").expect("note 40 is the newest");
    assert!(first < last, "file order, oldest first:\n{out}");
    assert!(
        out.contains("30 of 40 notes — --all for every one"),
        "{out}"
    );

    let all = sb.ok(&["notes", "ID0001", "--all"]);
    assert!(
        all.contains("note 1\n") && all.contains("note 40\n"),
        "{all}"
    );
    assert!(all.contains("40 notes"), "{all}");
    assert!(!all.contains(" of "), "{all}");

    let five = sb.ok(&["notes", "ID0001", "-n", "5"]);
    assert!(
        !five.contains("note 35\n") && five.contains("note 36\n"),
        "{five}"
    );
    assert!(five.contains("5 of 40 notes"), "{five}");
}

/// `-n 0` is refused as `journal` refuses it, and `--all` with `-n` is a
/// command line fastf could not read: exit 2.
#[test]
fn notes_refuses_a_limit_it_cannot_honour() {
    let sb = Sandbox::new();
    project_with_notes(&sb, 3);
    let err = sb.fails(&["notes", "ID0001", "-n", "0"]);
    assert!(err.contains("--limit must be at least 1"), "{err}");
    let out = sb.run(&["notes", "ID0001", "--all", "-n", "5"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

/// **`--grep` finds a word anywhere in a note**, a continuation line
/// included, ignoring case; **`--kind` finds the notes written as that
/// kind** — `lesson:` and `Lesson:`, `venture B03:` — and not a note that
/// only mentions the word.
#[test]
fn notes_finds_by_word_and_by_kind() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    for (stamp, text) in [
        ("2026-03-01T10:00:00Z", "lesson: ask for the stems first"),
        ("2026-03-02T10:00:00Z", "Lesson: check the frame rate"),
        ("2026-03-03T10:00:00Z", "we learned a lesson: never again"),
        ("2026-03-04T10:00:00Z", "venture B03: opened the account"),
        ("2026-03-05T10:00:00Z", "decision: master at 24 fps"),
        (
            "2026-03-06T10:00:00Z",
            "render notes\nthe CODEC broke on export",
        ),
    ] {
        super::journal::plant_note(&dir, stamp, text);
    }

    let out = sb.ok(&["notes", "ID0001", "--grep", "codec"]);
    assert!(
        out.contains("render notes") && out.contains("CODEC broke"),
        "{out}"
    );
    assert!(out.contains("1 note\n"), "{out}");

    let out = sb.ok(&["notes", "ID0001", "--kind", "lesson"]);
    assert!(
        out.contains("ask for the stems") && out.contains("frame rate"),
        "{out}"
    );
    assert!(!out.contains("never again"), "a mention is no kind:\n{out}");
    assert!(out.contains("2 notes"), "{out}");

    let out = sb.ok(&["notes", "ID0001", "--kind", "venture"]);
    assert!(
        out.contains("opened the account") && out.contains("1 note\n"),
        "{out}"
    );

    let out = sb.ok(&["notes", "ID0001", "--kind", "nothing"]);
    assert!(out.contains("(no notes match those filters)"), "{out}");
}

/// **`--until` keeps the whole of its prefix**, and with `--since` on the
/// same day keeps that day alone. An undated note is left out under either
/// bound and kept without one.
#[test]
fn notes_until_keeps_the_whole_of_its_prefix() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let pinfo = dir.join("PROJECT_INFO.md");
    let mut text = fs::read_to_string(&pinfo).unwrap();
    text.push_str("\nthe undated note\n\n");
    fs::write(&pinfo, text).unwrap();
    for (stamp, text) in [
        ("2026-04-30T23:00:00Z", "end of april"),
        ("2026-05-01T08:00:00Z", "first of may"),
        ("2026-05-31T23:59:00Z", "last of may"),
        ("2026-06-01T00:00:00Z", "first of june"),
    ] {
        super::journal::plant_note(&dir, stamp, text);
    }

    let out = sb.ok(&["notes", "ID0001", "--until", "2026-05"]);
    assert!(
        out.contains("last of may") && out.contains("end of april"),
        "{out}"
    );
    assert!(!out.contains("june") && !out.contains("undated"), "{out}");

    let out = sb.ok(&[
        "notes",
        "ID0001",
        "--since",
        "2026-05-01",
        "--until",
        "2026-05-01",
    ]);
    assert!(
        out.contains("first of may") && out.contains("1 note\n"),
        "{out}"
    );

    let out = sb.ok(&["notes", "ID0001"]);
    assert!(
        out.contains("the undated note") && out.contains("5 notes"),
        "{out}"
    );

    let err = sb.fails(&["notes", "ID0001", "--until", "2026-5"]);
    assert!(
        err.contains("--until needs a date like 2026-01-01"),
        "{err}"
    );
}

/// **`--json` is an array of the notes shown**, oldest first, each with its
/// timestamp and whole text — the shape `show --json` gives its `notes` —
/// and the filters and the limit apply to it.
#[test]
fn notes_json_is_the_array_of_the_notes_shown() {
    let sb = Sandbox::new();
    let dir = project_with_notes(&sb, 35);
    super::journal::plant_note(&dir, "2026-12-01T10:00:00Z", "decision: one\nwhy it was");

    let out = sb.ok(&["notes", "ID0001", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 30, "{out}");
    assert_eq!(rows[0]["text"], "note 7");
    assert_eq!(rows[29]["text"], "decision: one\nwhy it was");
    assert_eq!(rows[29]["timestamp"], "2026-12-01T10:00:00Z");

    let out = sb.ok(&["notes", "ID0001", "--kind", "decision", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{out}");

    let out = sb.ok(&["notes", "ID0001", "--grep", "nowhere", "--json"]);
    assert_eq!(out.trim(), "[]");
}

/// A file saved with CRLF line endings reads the same: every note, the
/// filters, no `\r` left in a note's text.
#[test]
fn notes_reads_a_crlf_file() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let pinfo = dir.join("PROJECT_INFO.md");
    let mut text = fs::read_to_string(&pinfo).unwrap();
    text.push_str(
        "\n- 2026-05-01T10:00:00Z — lesson: crlf one\n  second line\n\
         - 2026-05-02T10:00:00Z — plain two\n",
    );
    fs::write(&pinfo, text.replace('\n', "\r\n")).unwrap();

    let out = sb.ok(&["notes", "ID0001", "--kind", "lesson", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["text"], "lesson: crlf one\nsecond line", "{out}");
    let out = sb.ok(&["notes", "ID0001"]);
    assert!(out.contains("2 notes") && !out.contains('\r'), "{out:?}");
}

/// **A note holding terminal control codes prints as text, not as commands.**
/// An escape sequence in a note (it may have come from an agent, a paste or a
/// cloned project) would recolour or clear the reader's terminal, and a
/// carriage return would draw over the line. `notes` shows each control
/// character as a space, `--json` and the file keep the text as stored.
#[test]
fn notes_prints_control_codes_as_spaces_and_keeps_them_in_json() {
    let sb = Sandbox::new();
    let dir = sb.plant_project(&sb.base, "proj", "ID0001");
    let stored = "x \u{1b}[31mred\u{1b}[0m \u{1b}[2J\rover\n\u{1b}[H\tsecond line";
    sb.ok(&["note", "add", "ID0001", stored]);

    let out = sb.ok(&["notes", "ID0001"]);
    assert!(
        !out.contains(|c: char| c.is_control() && c != '\n'),
        "a control character reached the terminal: {out:?}"
    );
    assert!(
        out.contains("x  [31mred [0m  [2J over"),
        "the first line is shown with spaces for its control codes: {out:?}"
    );
    assert!(out.contains("[H second line"), "{out:?}");

    let json = sb.ok(&["notes", "ID0001", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(rows[0]["text"], stored, "--json keeps the stored text");
    let file = fs::read_to_string(dir.join("PROJECT_INFO.md")).unwrap();
    assert!(file.contains("\u{1b}[2J"), "the file is not changed");
}
