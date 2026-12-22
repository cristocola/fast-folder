//! Re-run fastf inside a terminal emulator when it was launched without one.
//!
//! fastf is started two ways. From a shell there is always a terminal. From a
//! desktop launcher — krunner, rofi, a `.desktop` entry, Win+R's equivalents —
//! there is **no terminal at all**: stdin is `/dev/null`, stdout and stderr are
//! journald sockets, and everything a command prints is written to nobody.
//! `fastf search rust` from a launcher is a bouncing cursor and then nothing.
//!
//! So where fastf has text to show or a question to ask and provably nowhere to
//! put it, it opens a terminal and runs itself again inside it. This is a
//! deliberate departure from the "refuse and name the escape hatch" convention
//! everywhere else in the crate, and it is fenced accordingly: see
//! [`headless_gui_session`] for the full rule.
//!
//! Unix only, like `shell_open` is Windows only. On Windows a console
//! application launched from the shell surface already gets a console.
//!
//! This module never prints — spawning from `util` is the `clipboard` precedent,
//! printing from it is not — and never reads `Config`; the caller resolves the
//! terminal preference and passes it in.

use anyhow::{Result, bail};
use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use crate::util::login_path;

/// Set on the child, so the rerun cannot relaunch itself. Internal.
///
/// It says only "do not relaunch", never "this process *is* the rerun": it is
/// inherited by every descendant, and a wrong inheritance here can only suppress
/// a window, which is the safe direction. The positive claim is [`RELAUNCHED_FLAG`].
pub const RELAUNCHED_VAR: &str = "FASTF_RELAUNCHED";

/// Put on the rerun's own command line, ahead of the argv the user typed.
///
/// argv, not an environment variable, because **this one is a claim about the
/// process rather than about the session**: only the program the emulator was
/// asked to run receives it, and nothing that program starts inherits it. A
/// variable reaches every descendant, and each would then answer a question
/// only the rerun itself may answer.
pub const RELAUNCHED_FLAG: &str = "--relaunched";
/// Set by the user to turn the whole mechanism off. Public, documented.
pub const NO_RELAUNCH_VAR: &str = "FASTF_NO_RELAUNCH";

/// How an emulator wants the command to run appended to its own argv.
pub(crate) enum ArgStyle {
    /// A flag introducing the command: `konsole -e fastf search x`.
    Flag(&'static str),
    /// The command with no flag at all: `kitty fastf search x`.
    Trailing,
}

/// How an emulator is told which directory its shell starts in — the other
/// thing fastf asks of a terminal (`term_open`). Always the two-token
/// `--flag <dir>` form: GOption and getopt_long both take it, and it keeps the
/// argv free of `OsString` concatenation.
pub(crate) enum CwdStyle {
    /// A flag naming the directory: `konsole --workdir <dir>`.
    Flag(&'static str),
    /// A subcommand, then the flag: `wezterm start --cwd <dir>`.
    Subcommand(&'static str, &'static str),
    /// No flag at all (xterm): the spawner's `current_dir` is what carries it.
    Inherit,
}

/// One emulator fastf knows how to drive: its program name and both argv
/// conventions, kept in one row so the two never drift apart.
pub(crate) struct Emulator {
    pub(crate) program: &'static str,
    pub(crate) run: ArgStyle,
    pub(crate) cwd: CwdStyle,
}

const fn emulator(program: &'static str, run: ArgStyle, cwd: CwdStyle) -> Emulator {
    Emulator { program, run, cwd }
}

/// The emulators fastf knows how to drive, in probe order.
///
/// The `run` flags are not interchangeable and the wrong one silently does
/// something else:
/// - `gnome-terminal` wants `--`; its `-e` is deprecated and takes a *single
///   string* it then splits itself.
/// - `xfce4-terminal`'s `-e` shell-parses one string too, so it must be `-x`.
/// - `xterm`'s `-e` must be its last option.
/// - `kitty` and `foot` take the command as trailing argv with no flag.
///
/// The `cwd` flags are each emulator's own long option; xterm has none, and its
/// shell starts in the inherited working directory instead.
pub(crate) const TERMINALS: &[Emulator] = &[
    emulator("konsole", ArgStyle::Flag("-e"), CwdStyle::Flag("--workdir")),
    emulator(
        "gnome-terminal",
        ArgStyle::Flag("--"),
        CwdStyle::Flag("--working-directory"),
    ),
    emulator(
        "xfce4-terminal",
        ArgStyle::Flag("-x"),
        CwdStyle::Flag("--working-directory"),
    ),
    emulator(
        "alacritty",
        ArgStyle::Flag("-e"),
        CwdStyle::Flag("--working-directory"),
    ),
    emulator("kitty", ArgStyle::Trailing, CwdStyle::Flag("--directory")),
    emulator(
        "foot",
        ArgStyle::Trailing,
        CwdStyle::Flag("--working-directory"),
    ),
    emulator(
        "wezterm",
        ArgStyle::Flag("start"),
        CwdStyle::Subcommand("start", "--cwd"),
    ),
    emulator("xterm", ArgStyle::Flag("-e"), CwdStyle::Inherit),
];

/// The XDG default-terminal resolver, tried before probing the table: on a
/// system that has it, it knows the user's actual choice. Trailing argv.
const XDG_RESOLVER: &str = "xdg-terminal-exec";

/// Was this process started by a desktop launcher inside a graphical session,
/// with nowhere at all to write?
///
/// Every one of these must hold, and each is load-bearing:
///
/// 1. **None of the three streams is a terminal.** One that is means there is
///    somewhere to write already.
/// 2. **Both stdout and stderr are a socket, a character device, or closed.**
///    A regular file or a FIFO means somebody is reading — a redirect, a pipe,
///    `nohup`, cron, the test harness — and those must keep the plain behaviour
///    exactly. A closed descriptor (`EBADF`) is provably nobody.
/// 3. **A display is set.** No display, no terminal to open.
/// 4. **`SSH_CONNECTION` is unset.** A remote session's display may be
///    forwarded, and opening a window over X11 forwarding for a command the
///    user piped is not a favour.
/// 5. **Neither relaunch variable is set** — the loop guard and the off switch.
/// 6. **The output was not thrown away on a command line**
///    (`discarded_in_a_terminal`).
///
/// `INVOCATION_ID` and `JOURNAL_STREAM` are *not* used: a systemd-managed
/// desktop sets them for everything the session spawns, so they say nothing
/// about who the caller is.
///
/// Two accepted misfires, both with three documented ways out (`--plain`,
/// `FASTF_NO_RELAUNCH=1`, `terminal = "none"`): a systemd user service running
/// an interactive fastf command with the session display imported, which is
/// byte-for-byte the launcher environment; and cron with `>/dev/null 2>&1`
/// *plus* an exported display, which has no `TERM` either.
pub fn headless_gui_session() -> bool {
    use std::io::IsTerminal;

    if std::io::stdin().is_terminal()
        || std::io::stdout().is_terminal()
        || std::io::stderr().is_terminal()
    {
        return false;
    }
    if !stream_has_no_reader(libc::STDOUT_FILENO) || !stream_has_no_reader(libc::STDERR_FILENO) {
        return false;
    }
    if !has_display() {
        return false;
    }
    if std::env::var_os("SSH_CONNECTION").is_some() {
        return false;
    }
    if std::env::var_os(RELAUNCHED_VAR).is_some() || std::env::var_os(NO_RELAUNCH_VAR).is_some() {
        return false;
    }
    !discarded_in_a_terminal()
}

/// Did somebody's command line send both streams to `/dev/null`?
///
/// `fastf search x >/dev/null 2>&1` from a script, or from an agent working in
/// a terminal, asks for silence. The descriptors alone cannot say so, because
/// Hyprland and niri start every program with both on `/dev/null`. `TERM`
/// tells the two apart: whatever a terminal window starts inherits it, and a
/// desktop session has none, or `linux` when it was started from the console.
fn discarded_in_a_terminal() -> bool {
    std::env::var_os("TERM").is_some_and(|term| !term.is_empty() && term != "linux")
        && is_dev_null(libc::STDOUT_FILENO)
        && is_dev_null(libc::STDERR_FILENO)
}

fn is_dev_null(fd: i32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let null = std::fs::metadata("/dev/null").map(|meta| meta.rdev());
    matches!((stat_of(fd), null), (Ok(st), Ok(null))
        if st.st_mode & libc::S_IFMT == libc::S_IFCHR && st.st_rdev == null)
}

fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Could anything be reading this descriptor?
///
/// `false` for a regular file or a FIFO — a redirect or a pipe, where the whole
/// point is that the bytes are kept. `true` for a socket (journald), a character
/// device (`/dev/null`, `/dev/console`) or a descriptor that is closed outright.
///
fn stream_has_no_reader(fd: i32) -> bool {
    match stat_of(fd) {
        Ok(st) => matches!(st.st_mode & libc::S_IFMT, libc::S_IFSOCK | libc::S_IFCHR),
        // EBADF: nothing is open there at all, so nothing can be reading it.
        Err(error) => error.raw_os_error() == Some(libc::EBADF),
    }
}

/// Raw `fstat` rather than anything from std: `File::metadata` would answer
/// only by taking ownership of a descriptor we do not own.
fn stat_of(fd: i32) -> std::io::Result<libc::stat> {
    // SAFETY: `stat` is a plain C struct of integers, for which all zeroes
    // is a valid value.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: `fstat` writes into the caller's `stat` and reads nothing
    // else; a bad fd is reported as -1/EBADF rather than being dereferenced.
    match unsafe { libc::fstat(fd, &mut st) } {
        0 => Ok(st),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Re-run this process inside a terminal emulator.
///
/// `preference` names a program the caller resolved (`terminal` in the config,
/// else `$TERMINAL`); `None` means probe. `Ok(())` means a terminal owns the
/// rerun and the caller should return without doing the work itself. `Err` means
/// no emulator could be started, and the caller falls through to the plain
/// behaviour rather than failing.
pub fn respawn_in_terminal(preference: Option<&str>) -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    spawn_in_terminal(preference, &args)
}

/// Open a terminal emulator running this binary with `args` — the relaunch
/// with an argv of the caller's choosing, which is how the app opens a window
/// running `fastf agent <id>` while it keeps its own screen. The window runs
/// fastf with `--relaunched` ahead of `args`, as a relaunch does, so what
/// runs there knows the window is its own.
pub fn spawn_in_terminal(preference: Option<&str>, args: &[OsString]) -> Result<()> {
    let exe = std::env::current_exe()
        .ok()
        .map(OsString::from)
        // `current_exe` can fail on an unusual filesystem; argv[0] is what a
        // shell would have used anyway.
        .or_else(|| std::env::args_os().next())
        .unwrap_or_else(|| OsString::from("fastf"));

    let candidates = candidate_commands(preference, &exe, args);
    let outcome = login_path::first_that_starts(&candidates, named(preference), |found, rest| {
        // The argv is passed as argv. Nothing here is ever handed to a shell:
        // a project name may legally contain `;`, `&`, `$` and a backtick.
        let mut command = Command::new(&found.program);
        command
            .args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // The launcher reaps the process group it started; the terminal
            // must outlive us, so it gets its own — same reason as the
            // clipboard's fork.
            .process_group(0)
            .env(RELAUNCHED_VAR, "1");
        if let Some(path) = &found.path {
            command.env("PATH", path);
        }
        // The child is deliberately dropped rather than waited on: the
        // terminal is now the user's window and this process is finished.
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

/// Whether a terminal preference names one: the first candidate is then the
/// user's choice, looked for on the shell's `PATH` too before any other is
/// tried.
pub(crate) fn named(preference: Option<&str>) -> bool {
    preference.is_some_and(|name| !name.trim().is_empty())
}

/// Every command that could open a terminal here, in the order to try them.
///
/// Pure: it probes nothing and spawns nothing, so the exact argv for each
/// emulator is unit-testable. `respawn_in_terminal` skips the ones that are not
/// installed.
fn candidate_commands(
    preference: Option<&str>,
    exe: &OsStr,
    args: &[OsString],
) -> Vec<Vec<OsString>> {
    let mut candidates = Vec::new();

    if let Some(name) = preference.map(str::trim).filter(|n| !n.is_empty()) {
        // A configured value names a *program*, not a command line: an embedded
        // argument would have to be split, and splitting a command line is how
        // a folder called `My Stuff` becomes two arguments.
        //
        // Matched by basename against the table so `/usr/bin/konsole` still gets
        // `-e`; anything unknown gets the xterm-compatible convention, which is
        // what almost every emulator accepts.
        let base = std::path::Path::new(name)
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or(name);
        let style = TERMINALS
            .iter()
            .find(|e| e.program == base)
            .map(|e| &e.run)
            .unwrap_or(&ArgStyle::Flag("-e"));
        candidates.push(build(name, style, exe, args));
    }

    candidates.push(build(XDG_RESOLVER, &ArgStyle::Trailing, exe, args));
    for emulator in TERMINALS {
        candidates.push(build(emulator.program, &emulator.run, exe, args));
    }
    candidates
}

fn build(program: &str, style: &ArgStyle, exe: &OsStr, args: &[OsString]) -> Vec<OsString> {
    let mut argv = vec![OsString::from(program)];
    if let ArgStyle::Flag(flag) = style {
        argv.push(OsString::from(*flag));
        // `wezterm start --` is two tokens: the subcommand, then the separator.
        if *flag == "start" {
            argv.push(OsString::from("--"));
        }
    }
    argv.push(exe.to_os_string());
    // Ahead of everything the user typed: a global flag, so it is read whatever
    // the subcommand is, and never swallowed by a `trailing_var_arg` positional.
    argv.push(OsString::from(RELAUNCHED_FLAG));
    argv.extend(args.iter().cloned());
    argv
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsRawFd;

    fn argv(candidate: &[OsString]) -> Vec<String> {
        candidate
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn commands(preference: Option<&str>) -> Vec<Vec<String>> {
        let exe = OsString::from("/usr/bin/fastf");
        let args = vec![OsString::from("search"), OsString::from("rust project")];
        candidate_commands(preference, &exe, &args)
            .iter()
            .map(|c| argv(c))
            .collect()
    }

    /// Each emulator's flag is the one *it* means, and the command reaches it as
    /// argv — an argument containing a space stays one argument. `--relaunched`
    /// leads the rerun's own arguments: a global flag before the subcommand,
    /// where no `trailing_var_arg` positional can swallow it.
    #[test]
    fn every_emulator_gets_the_argv_convention_it_actually_wants() {
        let all = commands(None);
        let find = |program: &str| {
            all.iter()
                .find(|c| c[0] == program)
                .unwrap_or_else(|| panic!("{program} missing from the candidates"))
                .clone()
        };

        assert_eq!(
            find("konsole"),
            [
                "konsole",
                "-e",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        // Not `-e`: gnome-terminal's is deprecated and takes one string.
        assert_eq!(
            find("gnome-terminal"),
            [
                "gnome-terminal",
                "--",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        // Not `-e`: xfce4-terminal's shell-parses a single string.
        assert_eq!(
            find("xfce4-terminal"),
            [
                "xfce4-terminal",
                "-x",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        assert_eq!(
            find("kitty"),
            [
                "kitty",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        assert_eq!(
            find("foot"),
            [
                "foot",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        assert_eq!(
            find("wezterm"),
            [
                "wezterm",
                "start",
                "--",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        // xterm's -e must be its last option, so nothing may follow it.
        assert_eq!(
            find("xterm"),
            [
                "xterm",
                "-e",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
        assert_eq!(
            find(XDG_RESOLVER),
            [
                XDG_RESOLVER,
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );
    }

    /// A configured terminal is tried first, keeps its own argv convention when
    /// fastf knows it, and never displaces the fallbacks — an emulator that is
    /// configured but not installed must not leave the user with nothing.
    #[test]
    fn a_configured_terminal_leads_and_the_probe_list_still_follows() {
        let all = commands(Some("/usr/bin/konsole"));
        assert_eq!(
            all[0],
            [
                "/usr/bin/konsole",
                "-e",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ],
            "a full path must still be recognised as konsole by its basename"
        );
        assert_eq!(all[1][0], XDG_RESOLVER);
        assert!(all.iter().any(|c| c[0] == "xterm"));

        // An emulator fastf has never heard of gets the xterm convention.
        let unknown = commands(Some("my-terminal"));
        assert_eq!(
            unknown[0],
            [
                "my-terminal",
                "-e",
                "/usr/bin/fastf",
                "--relaunched",
                "search",
                "rust project"
            ]
        );

        // An empty or whitespace preference is not a program name.
        assert_eq!(commands(Some("   "))[0][0], XDG_RESOLVER);
    }

    /// The discriminator the whole rule rests on: a pipe or a file has a reader
    /// and must never trigger a relaunch; a character device or a closed
    /// descriptor provably does not.
    #[test]
    fn only_a_stream_nobody_can_read_counts_as_headless() {
        let mut fds = [0i32; 2];
        // SAFETY: `pipe` writes two descriptors into an array of two.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        assert!(
            !stream_has_no_reader(fds[0]) && !stream_has_no_reader(fds[1]),
            "a pipe is somebody reading — cron and every `| grep` depend on it"
        );
        for fd in fds {
            // SAFETY: closing a descriptor the `pipe` above opened, once.
            unsafe { libc::close(fd) };
        }

        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(
            !stream_has_no_reader(file.as_file().as_raw_fd()),
            "a regular file is a redirect somebody meant to keep"
        );

        let null = std::fs::File::open("/dev/null").unwrap();
        assert!(
            stream_has_no_reader(null.as_raw_fd()),
            "/dev/null is a character device: written to nobody"
        );

        // 2^20 descriptors open is not a state this process can reach, so this
        // is EBADF — nothing is there at all.
        assert!(
            stream_has_no_reader(1 << 20),
            "a closed descriptor is provably unread"
        );
    }
}
