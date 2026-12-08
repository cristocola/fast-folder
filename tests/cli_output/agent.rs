//! `fastf agent`: the agent runs in the project's folder, and its exit is
//! fastf's exit.

use super::*;

/// What an agent line ends with is what `fastf agent` exits with, and it
/// says nothing more: the agent has said what it had to.
#[test]
fn fastf_agent_exits_with_the_agents_own_status() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "proj", "ID0001");
    let mut lines = vec![
        (
            if cfg!(windows) {
                "cmd /c exit 7"
            } else {
                "exit 7"
            },
            7,
        ),
        (
            if cfg!(windows) {
                "cmd /c exit 0"
            } else {
                "true"
            },
            0,
        ),
    ];
    if cfg!(unix) {
        // Ended by a signal: 128 plus its number, as a shell says it.
        lines.push(("kill -INT $$", 130));
        lines.push(("kill -TERM $$", 143));
    }
    for (line, code) in lines {
        sb.ok(&["config", "set", "agent", line]);
        let out = sb.run(&["agent", "ID0001"]);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "`{line}`: {said}");
        assert!(!said.contains("error:"), "`{line}`: {said}");
    }
}

/// With no agent configured it is fastf's own refusal, with its sentence.
#[test]
fn fastf_agent_with_no_agent_is_an_error_of_its_own() {
    let sb = Sandbox::new();
    sb.plant_project(&sb.base, "proj", "ID0001");
    let out = sb.run(&["agent", "ID0001"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("error:") && said.contains("no agent configured"),
        "{said}"
    );
}
