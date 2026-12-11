//! Open a terminal emulator whose shell starts in a given directory.
//!
//! The other thing fastf asks of a terminal. `relaunch` reruns *fastf* inside
//! an emulator when a launcher gave it none; this module opens an emulator
//! running the user's *shell* at a project's folder — `fastf term` and the
//! app's `t` — or runs that shell in the terminal fastf already has, the
//! app's `$`.
//!
//! The `cwd` conventions live in `relaunch::TERMINALS` beside the `run` ones,
//! so the two lists cannot drift apart. `xdg-terminal-exec` is deliberately
//! absent here although the relaunch tries it first: the spec hands it a
//! command line to run, not a directory, and a daemonized default terminal
//! (gnome-terminal's client/server split) ignores the inherited working
//! directory — a window that silently opens at `$HOME` is worse than skipping
//! the resolver.
//!
//! Like `relaunch`, this module never prints and never reads `Config`; the
//! caller resolves the terminal preference and passes it in.

use std::path::Path;

#[cfg(unix)]
use anyhow::{Result, bail};
#[cfg(unix)]
use std::ffi::OsString;

#[cfg(unix)]
use crate::util::login_path;
#[cfg(unix)]
use crate::util::relaunch::{CwdStyle, TERMINALS, named};

/// Every argv that could open a terminal at `dir`, in the order to try them.
///
/// Pure: it probes nothing and spawns nothing, so the exact argv for each
/// emulator is unit-testable. An unknown preference gets the *bare* argv — no
/// guessed flag, unlike the relaunch's `-e` default, because a wrong flag
/// aborts an emulator that does not know it while the spawner's `current_dir`
/// usually carries the directory anyway.
#[cfg(unix)]
fn terminal_at_commands(preference: Option<&str>, dir: &Path) -> Vec<Vec<OsString>> {
    let mut candidates = Vec::new();

    if let Some(name) = preference.map(str::trim).filter(|n| !n.is_empty()) {
        // Matched by basename against the table so `/usr/bin/konsole` still
        // gets `--workdir`, exactly as the relaunch matches its `run` style.
        let base = std::path::Path::new(name)
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or(name);
        let style = TERMINALS
            .iter()
            .find(|e| e.program == base)
            .map(|e| &e.cwd)
            .unwrap_or(&CwdStyle::Inherit);
        candidates.push(build(name, style, dir));
    }

    for emulator in TERMINALS {
        candidates.push(build(emulator.program, &emulator.cwd, dir));
    }
    candidates
}

#[cfg(unix)]
fn build(program: &str, style: &CwdStyle, dir: &Path) -> Vec<OsString> {
    let mut argv = vec![OsString::from(program)];
    match style {
        CwdStyle::Flag(flag) => {
            argv.push(OsString::from(*flag));
            argv.push(dir.as_os_str().to_os_string());
        }
        CwdStyle::Subcommand(sub, flag) => {
            argv.push(OsString::from(*sub));
            argv.push(OsString::from(*flag));
            argv.push(dir.as_os_str().to_os_string());
        }
        CwdStyle::Inherit => {}
    }
    argv
}

/// Spawn a terminal emulator whose shell starts at `dir`.
///
/// `preference` names a program the caller resolved (`terminal` in the config,
/// else `$TERMINAL`); `None` means probe. The spawn discipline is the
/// relaunch's: candidates installed nowhere are skipped (`login_path` says
/// where to look, and in which order), the child gets null stdio
/// and its own process group, and it is dropped rather than waited on — the
/// window is now the user's. Every spawn also sets `current_dir(dir)`, which is
/// what carries the directory for xterm, for an unknown preference, and past
/// any emulator that ignores its own flag.
///
/// **The relaunch marker is dropped here**, and in [`exec_shell_at`]. It says
/// "do not relaunch" and it is inherited, so a window opened from
/// a relaunched fastf would hand it to its shell, that shell would hand it to
/// everything typed into it, and one of those is a build that runs fastf's own
/// suite — where a set `FASTF_RELAUNCHED` turns off the very behaviour the
/// suite is checking. Nothing fastf gives the user should carry fastf's
/// bookkeeping.
#[cfg(unix)]
pub fn open_terminal_at(preference: Option<&str>, dir: &Path) -> Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    // A terminal window needs a desktop to open on; without one every
    // emulator on PATH would start, die at once, and be reported as opened.
    #[cfg(not(target_os = "macos"))]
    if !crate::util::tty::has_display() {
        bail!(
            "no display — a terminal window needs a desktop session (DISPLAY or WAYLAND_DISPLAY)"
        );
    }
    let candidates = terminal_at_commands(preference, dir);
    let outcome = login_path::first_that_starts(&candidates, named(preference), |found, rest| {
        let mut command = Command::new(&found.program);
        command
            .args(rest)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // The terminal must outlive us — same reason as the relaunch.
            .process_group(0)
            .env_remove(crate::util::relaunch::RELAUNCHED_VAR);
        if let Some(path) = &found.path {
            command.env("PATH", path);
        }
        command.spawn().is_ok()
    });
    if outcome.started {
        return Ok(());
    }
    if outcome.tried.is_empty() {
        bail!("no terminal emulator found on PATH");
    }
    bail!(
        "no terminal emulator could be started (tried {})",
        outcome.tried.join(", ")
    )
}

/// Replace this process with the user's shell, started at `dir`.
///
/// For the window fastf already owns: a relaunch opened it just to show a
/// picker, and becoming the shell there *is* "open a terminal at the project" —
/// a second window would strand this one. `$SHELL`, then `/bin/sh` if that
/// fails to exec. Returns only on failure.
#[cfg(unix)]
pub fn exec_shell_at(dir: &Path) -> anyhow::Error {
    use std::os::unix::process::CommandExt;

    let shell = user_shell();
    let err = shell_at(&shell, dir).exec();
    if shell.as_os_str() != FALLBACK_SHELL {
        let err = shell_at(FALLBACK_SHELL.as_ref(), dir).exec();
        return anyhow::Error::from(err).context("could not start /bin/sh");
    }
    anyhow::Error::from(err).context(format!("could not start {}", shell.to_string_lossy()))
}

/// Run the user's shell at `dir` in this terminal, and wait for it: the
/// app's `$`, which steps aside until the shell exits. `$SHELL`, then
/// `/bin/sh` if that cannot be started.
#[cfg(unix)]
pub fn run_shell_at(dir: &Path) -> Result<std::process::ExitStatus> {
    use anyhow::Context;

    let shell = user_shell();
    match shell_at(&shell, dir).status() {
        Ok(status) => Ok(status),
        Err(_) if shell.as_os_str() != FALLBACK_SHELL => shell_at(FALLBACK_SHELL.as_ref(), dir)
            .status()
            .context("could not start /bin/sh"),
        Err(err) => Err(anyhow::Error::from(err)
            .context(format!("could not start {}", shell.to_string_lossy()))),
    }
}

#[cfg(unix)]
const FALLBACK_SHELL: &str = "/bin/sh";

#[cfg(unix)]
fn user_shell() -> OsString {
    std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| OsString::from(FALLBACK_SHELL))
}

/// `shell` started at `dir` as a terminal tab starts it: no `-i`, since a
/// shell whose input is a terminal is interactive by itself and reads its own
/// rc, and no `-l`, which a tab does not pass either.
///
/// The shell is the user's from here on, so it does not inherit the relaunch
/// marker — see [`open_terminal_at`] for what inheriting it costs.
#[cfg(unix)]
fn shell_at(shell: &std::ffi::OsStr, dir: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(shell);
    command
        .current_dir(dir)
        .env_remove(crate::util::relaunch::RELAUNCHED_VAR);
    command
}

/// Run a shell at `dir` in this console, and wait for it: the app's `$`.
///
/// Windows has no `$SHELL`, so this is the shell Windows Terminal opens by
/// default — PowerShell 7 where it is installed, else the Windows PowerShell
/// every Windows has — and `%ComSpec%` only if neither starts. Each is tried
/// by starting it, as `wt` is: an app execution alias says nothing useful
/// before it runs. The folder is given as it is displayed, without the `\\?\`
/// prefix, which PowerShell would otherwise put in every prompt.
#[cfg(windows)]
pub fn run_shell_at(dir: &Path) -> anyhow::Result<std::process::ExitStatus> {
    use anyhow::Context;
    use std::process::Command;

    let dir = std::path::PathBuf::from(crate::util::paths::display_path(dir));
    for powershell in ["pwsh.exe", "powershell.exe"] {
        if let Ok(status) = Command::new(powershell)
            .arg("-NoLogo")
            .current_dir(&dir)
            .status()
        {
            return Ok(status);
        }
    }
    let comspec = std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into());
    Command::new(&comspec)
        .current_dir(&dir)
        .status()
        .with_context(|| format!("could not start {}", comspec.to_string_lossy()))
}

/// Spawn a terminal at `dir` on Windows: Windows Terminal when it is there, a
/// new `cmd` console otherwise.
///
/// `wt` is tried by spawning rather than probed on `PATH`: `wt.exe` is an app
/// execution alias — a reparse point whose metadata says nothing useful — so
/// `find_on_path`'s executable check may refuse a `wt` that runs fine.
#[cfg(windows)]
pub fn open_terminal_at(_preference: Option<&str>, dir: &Path) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    if Command::new("wt.exe")
        .args(windows_terminal_args(dir))
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .is_ok()
    {
        return Ok(());
    }

    // `/K` keeps the console open with a prompt; `current_dir` is the start
    // directory, so no `cd /d` string needs building.
    Command::new("cmd.exe")
        .arg("/K")
        .current_dir(crate::util::paths::child_path(dir))
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(|_| ())
        .map_err(|e| anyhow::Error::from(e).context("could not start a console"))
}

/// What `wt.exe` is handed: `-d` and the folder in the form a child program
/// takes ([`crate::util::paths::child_path`]). `wt -d` makes the folder the
/// shell's working folder exactly as written, and a `\\?\C:\…` one is then
/// shown in every PowerShell prompt and refused by `cmd`, which runs in
/// `C:\Windows` instead.
#[cfg(windows)]
fn windows_terminal_args(dir: &Path) -> [std::ffi::OsString; 2] {
    [
        "-d".into(),
        crate::util::paths::child_path(dir).into_os_string(),
    ]
}

/// A new console running this binary with `args`: how the app starts an
/// agent in a window of its own on Windows, where a console program gets a
/// console by asking for one.
#[cfg(windows)]
pub fn open_console_running(args: &[std::ffi::OsString]) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let exe = std::env::current_exe().unwrap_or_else(|_| "fastf".into());
    Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(|_| ())
        .map_err(|e| anyhow::Error::from(e).context("could not start a console"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn commands(preference: Option<&str>) -> Vec<Vec<String>> {
        let dir = PathBuf::from("/mnt/projects/my stuff");
        terminal_at_commands(preference, &dir)
            .iter()
            .map(|c| c.iter().map(|a| a.to_string_lossy().into_owned()).collect())
            .collect()
    }

    /// Each emulator's directory flag is the one *it* means, and a directory
    /// containing a space stays one argument.
    #[test]
    fn every_emulator_gets_the_cwd_convention_it_actually_wants() {
        let all = commands(None);
        let find = |program: &str| {
            all.iter()
                .find(|c| c[0] == program)
                .unwrap_or_else(|| panic!("{program} missing from the candidates"))
                .clone()
        };

        assert_eq!(
            find("konsole"),
            ["konsole", "--workdir", "/mnt/projects/my stuff"]
        );
        assert_eq!(
            find("gnome-terminal"),
            [
                "gnome-terminal",
                "--working-directory",
                "/mnt/projects/my stuff"
            ]
        );
        assert_eq!(
            find("xfce4-terminal"),
            [
                "xfce4-terminal",
                "--working-directory",
                "/mnt/projects/my stuff"
            ]
        );
        assert_eq!(
            find("alacritty"),
            ["alacritty", "--working-directory", "/mnt/projects/my stuff"]
        );
        assert_eq!(
            find("kitty"),
            ["kitty", "--directory", "/mnt/projects/my stuff"]
        );
        assert_eq!(
            find("foot"),
            ["foot", "--working-directory", "/mnt/projects/my stuff"]
        );
        assert_eq!(
            find("wezterm"),
            ["wezterm", "start", "--cwd", "/mnt/projects/my stuff"]
        );
        // xterm has no directory flag: the spawner's `current_dir` carries it.
        assert_eq!(find("xterm"), ["xterm"]);
    }

    /// `xdg-terminal-exec` resolves a *command runner*, not a directory, so it
    /// must never appear here — see the module doc.
    #[test]
    fn the_xdg_resolver_is_deliberately_absent() {
        assert!(
            commands(None).iter().all(|c| c[0] != "xdg-terminal-exec"),
            "xdg-terminal-exec cannot be told a directory"
        );
    }

    /// A configured terminal leads and keeps its own flag when fastf knows it;
    /// an unknown one gets the bare argv — no guessed flag, `current_dir` does
    /// the work — and never displaces the fallbacks.
    #[test]
    fn a_configured_terminal_leads_and_an_unknown_one_gets_no_flag() {
        let all = commands(Some("/usr/bin/konsole"));
        assert_eq!(
            all[0],
            ["/usr/bin/konsole", "--workdir", "/mnt/projects/my stuff"],
            "a full path must still be recognised as konsole by its basename"
        );
        assert!(all.iter().any(|c| c[0] == "xterm"));

        let unknown = commands(Some("my-terminal"));
        assert_eq!(unknown[0], ["my-terminal"]);

        // An empty or whitespace preference is not a program name.
        assert_eq!(commands(Some("   "))[0][0], "konsole");
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    /// Windows Terminal opens in the folder a person would type: the `\\?\`
    /// form `canonical` gives a base is taken off, so `cmd` can work there.
    #[test]
    fn windows_terminal_is_handed_the_ordinary_folder() {
        let [flag, folder] =
            windows_terminal_args(Path::new(r"\\?\C:\Projects\2026-12-11_Demo_ID0001"));
        assert_eq!(flag, "-d");
        assert_eq!(folder, r"C:\Projects\2026-12-11_Demo_ID0001");
    }
}
