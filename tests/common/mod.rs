//! A sandboxed fastf on disk, driven as a **real process**.
//!
//! Shared by every suite that needs to exercise the command surface rather than
//! the library: `concurrency.rs` (which races processes, because a thread test
//! passes against an in-process `Mutex` while production stays broken) and the
//! `cli_*` suites (which assert what commands actually do to disk, because the
//! argument-and-prompt layer is where a green in-process suite misses bugs).
//!
//! **Why a process and not a function call:** the defects these cover live in
//! the plumbing between clap and the core — flags dropped into
//! `trailing_var_arg`, one caller computing an ID differently from another, a
//! config field read raw instead of resolved. Only a process sees that.
//!
//! Each sandbox owns its `FASTF_INSTALL_DIR` and redirects `HOME` into itself,
//! so nothing here can reach the developer's real config, templates, counter, or
//! projects. That redirect is not optional: an unconfigured `base_dir` falls
//! back to the home directory, and a harness that skips it scans the real one
//! and self-heals the counter from real projects.

#![allow(dead_code)] // each test binary uses a different subset

pub mod env;
pub mod fixtures;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

pub const FASTF: &str = env!("CARGO_BIN_EXE_fastf");

/// Variables fastf itself reads that a sandbox must never inherit from whoever
/// ran the suite. Both spawners below drop them; a test that wants one sets it
/// itself, because both apply their own environment after this list.
///
/// This is not tidiness. `FASTF_RELAUNCHED` is exported onto the terminal the
/// relaunch opens, so every shell in that window inherits it and so does
/// everything typed into that shell — including the build that runs this suite.
/// With it set `headless_gui_session` answers `false`, and the four positives in
/// `relaunch.rs` fail on one machine and nowhere else, which is the worst shape
/// a failure can have. `SSH_CONNECTION` does the same over ssh, and
/// `FASTF_FAULT` injects one failure into every case at once. `SHELL` is the
/// shell fastf asks for its `PATH` (`util::login_path`): inherited, every suite
/// would start the developer's own interactive shell, rc files and all.
///
/// `DISPLAY` and `WAYLAND_DISPLAY` are the builder's own screen, and the AUR
/// package runs this suite on a desktop: a test that wants a display sets the
/// fake `:99`, which no window can open on, so a fake terminal that cannot run
/// (a temporary folder mounted `noexec`) never falls through to a real one
/// that opens on that screen.
///
/// [`not_inherited`] adds every variable the theme reads, which repaint what
/// the pty suite reads back; iterate that, not this.
pub const NOT_INHERITED: &[&str] = &[
    "DISPLAY",
    "EDITOR",
    "FASTF_ASKING_SHELL",
    "FASTF_FAULT",
    "FASTF_NO_RELAUNCH",
    "FASTF_PROJECT_PATH",
    "FASTF_RELAUNCHED",
    "FASTF_TRACE_FILE",
    "SHELL",
    "SSH_CONNECTION",
    "TERMINAL",
    "WAYLAND_DISPLAY",
];

/// Everything a spawned fastf is started without: [`NOT_INHERITED`] and the
/// theme's own list (`Env::VARIABLES`). The theme reads the terminal the suite
/// runs in — `COLORTERM`, Alacritty's window id, WezTerm's pane — so a child
/// that inherited them would draw one palette in the developer's terminal and
/// another on a CI runner.
pub fn not_inherited() -> impl Iterator<Item = &'static str> {
    NOT_INHERITED
        .iter()
        .copied()
        .chain(fastf::tui::theme::Env::VARIABLES)
}

/// **The one way a test starts the fastf it built** (`tests/layering.rs`
/// holds it): the binary with [`not_inherited`] dropped, so no child sees
/// the builder's display, shell or a relaunch's marker. The caller sets the
/// data dir and `HOME`.
pub fn fastf_command() -> Command {
    let mut cmd = Command::new(FASTF);
    for name in not_inherited() {
        cmd.env_remove(name);
    }
    cmd
}

pub struct Sandbox {
    pub tmp: tempfile::TempDir,
    pub install: PathBuf,
    pub base: PathBuf,
    programs: tempfile::TempDir,
}

/// **A sandbox waits for its jobs before it goes.** `fastf move` and the
/// other job verbs return once the job's state says it is done, and the
/// worker writes its last log line after that, through a `create_dir_all`:
/// a sandbox removed in between is made again by that write, and left in
/// the builder's temporary folder. A job still running after the bound is
/// left to its own test, which says so if it cares; a `Drop` never panics.
impl Drop for Sandbox {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = self.job_still_running_after(std::time::Duration::from_secs(30));
    }
}

/// A folder for programs a test writes and then runs, under cargo's own
/// `CARGO_TARGET_TMPDIR` beside the test binaries. The builder's temporary
/// folder may be mounted `noexec`, as hardening guides advise, and nothing
/// written there can be started; the build folder always runs programs.
pub fn programs_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("programs")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .expect("a folder under CARGO_TARGET_TMPDIR")
}

impl Sandbox {
    /// A sandbox with one base, configured as `base_dir`.
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let install = tmp.path().join("install");
        let base = tmp.path().join("base");
        fs::create_dir_all(install.join("templates")).unwrap();
        fs::create_dir_all(&base).unwrap();
        let sb = Sandbox {
            tmp,
            install,
            base,
            programs: programs_dir(),
        };
        let out = sb.run(&["config", "set", "base-dir", &sb.base.display().to_string()]);
        assert!(out.status.success(), "config set base-dir failed: {out:?}");
        sb
    }

    /// A sandbox with **no base configured at all** — a brand-new install, so
    /// the app asks where projects should live before it draws anything else.
    pub fn unconfigured() -> Self {
        let tmp = tempfile::tempdir().expect("tempdir");
        let install = tmp.path().join("install");
        let base = tmp.path().join("base");
        fs::create_dir_all(install.join("templates")).unwrap();
        Sandbox {
            tmp,
            install,
            base,
            programs: programs_dir(),
        }
    }

    /// Where this sandbox's fake programs go — a terminal, a shell, an editor,
    /// a folder put on `PATH` — and are run from ([`programs_dir`]).
    pub fn programs(&self) -> &Path {
        self.programs.path()
    }

    /// Wait until every job this sandbox started has ended. A worker lets go
    /// of `jobs/<id>/lock` last, after its final state and log line, so a test
    /// that returns while one still holds it has that state written into a
    /// sandbox it has already removed, a folder left in the builder's
    /// temporary folder by every run.
    #[cfg(unix)]
    pub fn wait_for_jobs(&self, within: std::time::Duration) {
        if let Some(job) = self.job_still_running_after(within) {
            panic!("a job of this sandbox did not end: {}", job.display());
        }
    }

    /// The first job of this sandbox still holding its lock once `within`
    /// has passed, or `None` when every one has let go.
    #[cfg(unix)]
    fn job_still_running_after(&self, within: std::time::Duration) -> Option<PathBuf> {
        use std::os::fd::AsRawFd;
        let started = std::time::Instant::now();
        let jobs = fs::read_dir(self.install.join("jobs"));
        for job in jobs.into_iter().flatten().flatten() {
            let Ok(lock) = fs::File::open(job.path().join("lock")) else {
                continue;
            };
            loop {
                // SAFETY: one non-blocking `flock` on a descriptor this
                // function owns; closing it lets the lock go again.
                let free =
                    unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
                if free {
                    break;
                }
                if started.elapsed() >= within {
                    return Some(job.path());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        None
    }

    /// Say the template guide has already been read.
    ///
    /// The guide offers itself once, unasked, the first time templates come up
    /// at all — so a fresh sandbox that presses `T` meets a dialog. **Every
    /// test that drives the templates tab or the builder pins this first**,
    /// exactly as the relaunch suite pins its terminal: a test about the
    /// builder that has to dismiss a welcome first is a test about two things,
    /// and the day the offer changes it fails for the wrong reason.
    ///
    /// `flows::the_guide_offers_itself_once` is the one test that leaves it
    /// alone, because the offer is what it is for.
    pub fn guide_seen(&self) -> &Self {
        fs::write(self.install.join("state.toml"), "guide_seen = true\n")
            .expect("writing state.toml");
        self
    }

    /// Add extra library bases (`config set bases`), creating each directory.
    /// Returns their paths in the order given.
    pub fn with_bases(&self, names: &[&str]) -> Vec<PathBuf> {
        let paths: Vec<PathBuf> = names.iter().map(|n| self.tmp.path().join(n)).collect();
        for p in &paths {
            fs::create_dir_all(p).unwrap();
        }
        let joined = paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        let out = self.run(&["config", "set", "bases", &joined]);
        assert!(out.status.success(), "config set bases failed: {out:?}");
        paths
    }

    /// A minimal template whose naming pattern carries the ID, so tests can read
    /// the minted number straight off the folder name.
    pub fn write_template(&self, slug: &str) {
        let dir = self.install.join("templates").join(slug);
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(
            dir.join("template.yaml"),
            format!(
                "name: Race\nslug: {slug}\nnaming_pattern: \"{{id}}_{{name}}\"\n\
                 id:\n  prefix: R\n  digits: 4\n\
                 variables:\n  - slug: name\n    label: Name\n    type: text\n\
                 \x20   required: true\n    transform: none\n"
            ),
        )
        .unwrap();
        fs::write(dir.join("files/README.md"), "# {name}\n").unwrap();
    }

    /// Environment shared by every spawned process: same data dir, HOME
    /// redirected so an unconfigured base can never reach the real home, and
    /// [`NOT_INHERITED`] cleared so the developer's own shell cannot answer for
    /// fastf.
    pub fn command(&self) -> Command {
        let mut cmd = fastf_command();
        cmd.env("FASTF_INSTALL_DIR", &self.install).env(
            if cfg!(windows) { "USERPROFILE" } else { "HOME" },
            self.tmp.path(),
        );
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().expect("running fastf")
    }

    /// `run`, asserting success and returning stdout — for steps that are setup
    /// rather than the thing under test.
    pub fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "expected `fastf {}` to succeed, got {out:?}",
            args.join(" ")
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// `run`, with `util::trace` writing to a file, returning what it counted.
    ///
    /// Debug builds only — the tracer is compiled out of release, like the
    /// failpoints. The command must succeed.
    pub fn traced(&self, args: &[&str]) -> Trace {
        let path = self.tmp.path().join(format!("trace-{}", args.join("-")));
        let out = self
            .command()
            .args(args)
            .env("FASTF_TRACE_FILE", &path)
            .output()
            .expect("running fastf");
        assert!(
            out.status.success(),
            "expected `fastf {}` to succeed, got {out:?}",
            args.join(" ")
        );
        Trace {
            lines: fs::read_to_string(&path).unwrap_or_default(),
        }
    }

    /// `run`, asserting failure and returning stderr — for the refusals.
    pub fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            !out.status.success(),
            "expected `fastf {}` to fail, got {out:?}",
            args.join(" ")
        );
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// `run` with stdin closed as well as stdout and stderr piped — a process
    /// with no terminal anywhere, which is what a script or a CI runner gives
    /// fastf. `run` alone inherits the test runner's stdin, so "there is no
    /// terminal to prompt on" would depend on how `cargo test` was launched.
    pub fn run_headless(&self, args: &[&str]) -> Output {
        self.command()
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("running fastf")
    }

    /// `run_headless`, asserting failure and returning stderr.
    pub fn fails_headless(&self, args: &[&str]) -> String {
        let out = self.run_headless(args);
        assert!(
            !out.status.success(),
            "expected `fastf {}` to fail without a terminal, got {out:?}",
            args.join(" ")
        );
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// Run fastf the way a desktop launcher does: **no terminal anywhere**.
    ///
    /// stdin is `/dev/null` (a character device) and stdout and stderr share one
    /// socket, which is byte-for-byte the shape systemd gives a launcher's
    /// children — journald is a socket, not a pipe. A pipe is what `run` uses
    /// and is deliberately different: a pipe means somebody is reading.
    ///
    /// The socket is also how the test can still see the output, which
    /// `/dev/null` would not allow — and "the parent printed nothing" is half
    /// of what the relaunch tests are checking.
    #[cfg(unix)]
    pub fn run_like_a_launcher(&self, args: &[&str], env: &[(&str, &str)]) -> LauncherRun {
        use std::io::Read;
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixStream;

        let (ours, theirs) = UnixStream::pair().expect("socketpair");
        let out: OwnedFd = theirs.try_clone().expect("dup").into();
        let err: OwnedFd = theirs.into();

        let mut cmd = self.command();
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::from(out))
            .stderr(std::process::Stdio::from(err));
        for (key, value) in env {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().expect("running fastf");
        // Both of the child's ends are owned by `cmd`, which drops them here;
        // the read below then ends at EOF when the child exits.
        drop(cmd);

        let mut output = Vec::new();
        let mut ours = ours;
        ours.read_to_end(&mut output).expect("reading the socket");
        let status = child.wait().expect("waiting for fastf");
        LauncherRun {
            output: String::from_utf8_lossy(&output).into_owned(),
            code: status.code().unwrap_or(-1),
        }
    }

    pub fn spawn(&self, args: &[&str]) -> Child {
        self.command()
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawning fastf")
    }

    /// `spawn`, with stdin open for the caller to write — `fastf note add
    /// <id> -` reads its message from it.
    pub fn spawn_with_stdin(&self, args: &[&str]) -> std::io::Result<Child> {
        self.command()
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
    }

    /// Every project's id in the primary base, read straight from metadata.
    pub fn ids_on_disk(&self) -> Vec<String> {
        ids_in(&self.base)
    }

    /// The counter value a base records, or 0 when it has no counter file.
    pub fn base_counter(&self, base: &Path) -> u64 {
        fs::read_to_string(base.join(".fastf-counter.toml"))
            .ok()
            .and_then(|raw| {
                raw.lines()
                    .find_map(|l| l.split_once('=').map(|(_, v)| v.trim().to_string()))
            })
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// This machine's data-directory counter.
    pub fn local_counter(&self) -> u64 {
        self.base_counter_at(&self.install.join("counters.toml"))
    }

    fn base_counter_at(&self, path: &Path) -> u64 {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| {
                raw.lines()
                    .find_map(|l| l.split_once('=').map(|(_, v)| v.trim().to_string()))
            })
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// Plant a project with a chosen ID, without going through `fastf new` —
    /// the fixture for "this base already holds ID0082".
    pub fn plant_project(&self, base: &Path, folder: &str, id: &str) -> PathBuf {
        let dir = base.join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("PROJECT_INFO.md"),
            format!(
                "---\nid: {id}\ntemplate: general\ntemplate_name: General\n\
                 created: 2026-01-01T00:00:00Z\nfolder: {folder}\n\
                 path: {}\nvariables: {{}}\ntags: []\n---\n\n## Notes\n",
                dir.display()
            ),
        )
        .unwrap();
        dir
    }
}

/// What one traced command did, by operation name.
pub struct Trace {
    lines: String,
}

impl Trace {
    pub fn count(&self, name: &str) -> usize {
        self.lines.lines().filter(|line| *line == name).count()
    }

    /// Every name that appeared, with its count — for a failure message that
    /// says what actually happened rather than only what did not.
    pub fn summary(&self) -> String {
        let mut names: Vec<&str> = self.lines.lines().collect();
        names.sort();
        names.dedup();
        names
            .iter()
            .map(|name| format!("{name}={}", self.count(name)))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

/// Drive fastf through a real terminal.
///
/// fastf refuses to prompt without a TTY, so every confirmation, picker and
/// interactive preview is invisible to a pipe-based test. A pty is the only way
/// to see what the user sees.
///
/// Unix only, which matches how it is used: the prompts themselves are
/// cross-platform and covered by the non-interactive paths.
#[cfg(unix)]
pub mod pty {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::time::{Duration, Instant};

    /// One scripted keystroke: how long after launch to send it, and what.
    pub type Keystroke = (Duration, Vec<u8>);

    /// The terminal every pty test runs in.
    pub const PTY_COLS: u16 = 120;
    pub const PTY_ROWS: u16 = 40;

    /// The transcript with every escape sequence removed, so an assertion can
    /// match text the way a person sees it. ratatui redraws only the cells
    /// that changed, so the result is a stream of fragments, not screens:
    /// match on words, never on a whole line.
    pub fn plain(transcript: &str) -> String {
        let mut out = String::with_capacity(transcript.len());
        let mut chars = transcript.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\x1b' {
                out.push(c);
                continue;
            }
            match chars.next() {
                // CSI: parameters, intermediates, then one final byte.
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: up to BEL or ST.
                Some(']') => {
                    let mut previous = '\0';
                    for c in chars.by_ref() {
                        if c == '\x07' || (previous == '\x1b' && c == '\\') {
                            break;
                        }
                        previous = c;
                    }
                }
                // Two-byte escapes (charset selection and the like).
                Some('(') | Some(')') | Some('#') => {
                    chars.next();
                }
                _ => {}
            }
        }
        out
    }

    /// A keystroke script on a fixed cadence.
    ///
    /// Keys are spaced rather than burst, so the program has drawn each step
    /// before the next key arrives. The gaps are what make these tests
    /// deterministic.
    pub struct Script {
        steps: Vec<Keystroke>,
        at_ms: u64,
    }

    impl Default for Script {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Script {
        /// Starts after a beat, so the first menu has drawn.
        pub fn new() -> Self {
            Script {
                steps: Vec::new(),
                at_ms: 800,
            }
        }

        fn push(mut self, bytes: &[u8], gap: u64) -> Self {
            self.steps
                .push((Duration::from_millis(self.at_ms), bytes.to_vec()));
            self.at_ms += gap;
            self
        }

        /// Move the selection down `n` times.
        pub fn down(mut self, n: usize) -> Self {
            for _ in 0..n {
                self = self.push(b"\x1b[B", 200);
            }
            self
        }

        pub fn enter(self) -> Self {
            self.push(b"\r", 600)
        }

        /// Type a line and submit it. For text prompts, which read until Enter.
        pub fn line(self, text: &str) -> Self {
            let mut bytes = text.as_bytes().to_vec();
            bytes.push(b'\r');
            self.push(&bytes, 600)
        }

        /// Send raw keys with no Enter. Use this for a yes/no prompt, which
        /// answers on the `y`/`n` keypress itself — a trailing `\r` would
        /// survive into the *next* prompt and silently accept its default.
        pub fn key(self, text: &str) -> Self {
            self.push(text.as_bytes(), 600)
        }

        /// Backspace, `n` times. For correcting text a validator has just
        /// rejected — which is the whole point of leaving it on the line.
        pub fn backspace(mut self, n: usize) -> Self {
            for _ in 0..n {
                self = self.push(b"\x7f", 200);
            }
            self
        }

        /// Tab — the next field of a form.
        pub fn tab(self) -> Self {
            self.push(b"\t", 300)
        }

        /// The arrows that change a form's choice in place.
        pub fn right(mut self, n: usize) -> Self {
            for _ in 0..n {
                self = self.push(b"\x1b[C", 250);
            }
            self
        }

        pub fn left(mut self, n: usize) -> Self {
            for _ in 0..n {
                self = self.push(b"\x1b[D", 250);
            }
            self
        }

        /// PageDown / PageUp — one viewport of the list.
        pub fn page_down(self) -> Self {
            self.push(b"\x1b[6~", 400)
        }

        pub fn page_up(self) -> Self {
            self.push(b"\x1b[5~", 400)
        }

        /// Home, for editing the front of a line a validator refused.
        pub fn home(self) -> Self {
            self.push(b"\x1b[H", 300)
        }

        /// Esc — the one cancel key.
        ///
        /// Sent alone, with a full gap after it: a lone `\x1b` immediately
        /// followed by `[` is an arrow-key sequence, so an Esc typed next to
        /// another key is a different key.
        pub fn esc(self) -> Self {
            self.push(b"\x1b", 700)
        }

        pub fn ctrl_c(self) -> Self {
            self.push(b"\x03", 400)
        }

        /// Wait before the next key — for a step that does real work.
        pub fn pause(mut self, ms: u64) -> Self {
            self.at_ms += ms;
            self
        }

        pub fn build(self) -> Vec<Keystroke> {
            self.steps
        }

        /// When the next keystroke would be sent — the moment a screenshot of
        /// "the state after everything so far" belongs to.
        pub fn elapsed(&self) -> Duration {
            Duration::from_millis(self.at_ms)
        }
    }

    /// Run `program` with `args` and `env` overrides under a pty, feeding
    /// `script` on schedule. Returns everything the program wrote (ANSI and
    /// all) plus its exit code.
    pub fn run(
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
    ) -> (String, i32) {
        let (chunks, code) = run_with_stdout(program, args, env, script, deadline, None);
        (join(&chunks), code)
    }

    /// `run`, keeping every read as its own chunk with the moment it arrived,
    /// so a screen can be reconstructed as it was at any point of the script.
    pub fn run_chunked(
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
    ) -> (Vec<(Duration, Vec<u8>)>, i32) {
        run_with_stdout(program, args, env, script, deadline, None)
    }

    /// `run_chunked` in a window of `cols` × `rows` rather than the suite's
    /// 120×40 — the screenshot tool's way of looking at the compact layout.
    #[allow(dead_code)]
    pub fn run_chunked_sized(
        cols: u16,
        rows: u16,
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
    ) -> (Vec<(Duration, Vec<u8>)>, i32) {
        run_sized(cols, rows, program, args, env, script, deadline, None)
    }

    /// The chunks that arrived before `until`, joined; what the screen was at
    /// that moment once replayed.
    pub fn until(chunks: &[(Duration, Vec<u8>)], until: Duration) -> Vec<u8> {
        chunks
            .iter()
            .filter(|(at, _)| *at < until)
            .flat_map(|(_, bytes)| bytes.iter().copied())
            .collect()
    }

    fn join(chunks: &[(Duration, Vec<u8>)]) -> String {
        let bytes: Vec<u8> = chunks
            .iter()
            .flat_map(|(_, bytes)| bytes.iter().copied())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// `run`, but with the child's **stdout** pointed at `stdout_file` while
    /// stdin and stderr stay on the pty.
    ///
    /// This is the shape a user gets from `fastf new t > out.txt`: a terminal is
    /// right there, and only the output is redirected, so fastf still prompts:
    /// it asks stderr whether it may, never stdout. The file is what the pty
    /// transcript cannot show, so tests assert on both.
    pub fn run_stdout_to(
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
        stdout_file: &std::path::Path,
    ) -> (String, i32) {
        let (chunks, code) =
            run_with_stdout(program, args, env, script, deadline, Some(stdout_file));
        (join(&chunks), code)
    }

    fn run_with_stdout(
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
        stdout_file: Option<&std::path::Path>,
    ) -> (Vec<(Duration, Vec<u8>)>, i32) {
        run_sized(
            PTY_COLS,
            PTY_ROWS,
            program,
            args,
            env,
            script,
            deadline,
            stdout_file,
        )
    }

    /// Signals to send the program, each at a moment after launch: what a
    /// `kill` from another terminal does, which no keystroke can — in raw
    /// mode Ctrl-C is a key, not a signal.
    pub type Signal = (Duration, libc::c_int);

    /// What [`run_signalled`] saw.
    pub struct Signalled {
        pub transcript: String,
        /// As a shell reports it: 128 plus the signal for a program a signal
        /// killed.
        pub code: i32,
        /// The terminal's local modes (`c_lflag`) as the first signal was
        /// sent, or `None` when the program had ended before it was due.
        pub modes_before: Option<libc::tcflag_t>,
        /// The terminal's local modes once the program had exited: what the
        /// shell gets back.
        pub modes_after: libc::tcflag_t,
    }

    /// Whether `modes` are a shell's: whole lines, echo, and the keys that
    /// send signals. Raw mode clears all three.
    pub fn cooked(modes: libc::tcflag_t) -> bool {
        let wanted = libc::ICANON | libc::ECHO | libc::ISIG;
        modes & wanted == wanted
    }

    /// `run`, also sending `signals` on schedule, and reading the terminal's
    /// modes before the first and after the program exits.
    pub fn run_signalled(
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        signals: &[Signal],
        deadline: Duration,
    ) -> Signalled {
        assert!(
            !signals.is_empty(),
            "run_signalled sends at least one signal"
        );
        let ran = run_pty(&Launch {
            cols: PTY_COLS,
            rows: PTY_ROWS,
            program,
            args,
            env,
            script,
            signals,
            deadline,
            stdout_file: None,
        });
        Signalled {
            transcript: join(&ran.chunks),
            code: ran.code,
            modes_before: ran.modes_before,
            modes_after: ran.modes_after.expect("the slave is held open"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_sized(
        cols: u16,
        rows: u16,
        program: &str,
        args: &[&str],
        env: &[(&str, &std::path::Path)],
        script: &[Keystroke],
        deadline: Duration,
        stdout_file: Option<&std::path::Path>,
    ) -> (Vec<(Duration, Vec<u8>)>, i32) {
        let ran = run_pty(&Launch {
            cols,
            rows,
            program,
            args,
            env,
            script,
            signals: &[],
            deadline,
            stdout_file,
        });
        (ran.chunks, ran.code)
    }

    /// One run under a pty, everything about it.
    #[derive(Clone, Copy)]
    struct Launch<'a> {
        cols: u16,
        rows: u16,
        program: &'a str,
        args: &'a [&'a str],
        env: &'a [(&'a str, &'a std::path::Path)],
        script: &'a [Keystroke],
        signals: &'a [Signal],
        deadline: Duration,
        stdout_file: Option<&'a std::path::Path>,
    }

    struct Ran {
        chunks: Vec<(Duration, Vec<u8>)>,
        code: i32,
        modes_before: Option<libc::tcflag_t>,
        modes_after: Option<libc::tcflag_t>,
    }

    /// `ptsname` answers in a buffer every caller shares, and the suite's
    /// tests run on threads of one process.
    static PTSNAME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The pty's slave end, opened by the harness. **Held for the whole
    /// run**: a pty's settings go back to the defaults when the last
    /// descriptor on its slave closes, so modes read after the program
    /// exited would otherwise be cooked whatever the program left behind.
    fn open_slave(master: libc::c_int) -> std::fs::File {
        use std::os::unix::fs::OpenOptionsExt;
        let path = {
            let _one_at_a_time = PTSNAME.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: `master` is the pty master forkpty opened; the answer
            // points into a buffer read before the lock is let go.
            let name = unsafe { libc::ptsname(master) };
            assert!(!name.is_null(), "ptsname failed");
            // SAFETY: a non-null answer from `ptsname` is a NUL-terminated
            // path, valid until the next call, which the lock holds off.
            let name = unsafe { std::ffi::CStr::from_ptr(name) };
            std::path::PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes()))
        };
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(&path)
            .unwrap_or_else(|e| panic!("opening the pty's slave {}: {e}", path.display()))
    }

    /// The local modes of the terminal `fd` is.
    fn local_modes(fd: &std::fs::File) -> libc::tcflag_t {
        use std::os::fd::AsRawFd;
        let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();
        // SAFETY: `tcgetattr` fills the struct it is handed, from a
        // descriptor the harness holds open.
        let got = unsafe { libc::tcgetattr(fd.as_raw_fd(), termios.as_mut_ptr()) };
        assert_eq!(got, 0, "tcgetattr on the pty's slave failed");
        // SAFETY: `tcgetattr` answered 0, so it filled the struct.
        unsafe { termios.assume_init() }.c_lflag
    }

    fn run_pty(launch: &Launch<'_>) -> Ran {
        let Launch {
            cols,
            rows,
            program,
            args,
            env,
            script,
            signals,
            deadline,
            stdout_file,
        } = *launch;
        // Everything the child needs is built *before* the fork: after it, only
        // async-signal-safe calls are legal, and `execve` is one — `setenv` is not.
        let prog = CString::new(program).unwrap();
        let argv: Vec<CString> = std::iter::once(CString::new(program).unwrap())
            .chain(args.iter().map(|a| CString::new(*a).unwrap()))
            .collect();
        let mut envp: Vec<CString> = std::env::vars_os()
            .filter(|(k, _)| !env.iter().any(|(name, _)| k.as_bytes() == name.as_bytes()))
            .filter(|(k, _)| !super::not_inherited().any(|name| k.as_bytes() == name.as_bytes()))
            .map(|(k, v)| {
                let mut buf = k.as_bytes().to_vec();
                buf.push(b'=');
                buf.extend_from_slice(v.as_bytes());
                CString::new(buf).unwrap()
            })
            .collect();
        for (name, value) in env {
            let mut buf = name.as_bytes().to_vec();
            buf.push(b'=');
            buf.extend_from_slice(value.as_os_str().as_bytes());
            envp.push(CString::new(buf).unwrap());
        }
        let argv_ptr: Vec<*const libc::c_char> = argv
            .iter()
            .map(|a| a.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();
        let envp_ptr: Vec<*const libc::c_char> = envp
            .iter()
            .map(|e| e.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();

        // Opened before the fork: after it only async-signal-safe calls are
        // legal, and `dup2` is one — the open is not worth arguing about.
        let redirect: libc::c_int = match stdout_file {
            Some(path) => {
                let cpath = CString::new(path.as_os_str().as_bytes()).unwrap();
                // SAFETY: a path we own, standard create/truncate flags.
                let fd = unsafe {
                    libc::open(
                        cpath.as_ptr(),
                        libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC,
                        0o644,
                    )
                };
                assert!(fd >= 0, "opening {} failed", path.display());
                fd
            }
            None => -1,
        };

        let mut master: libc::c_int = -1;
        // A real window size: the guided app lays itself out from it, and a
        // pty with no size reports 0×0, which draws nothing. 120×40 is the
        // large layout — the detail pane and the header's blank third line.
        let winsize = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };

        // SAFETY: a null termios requests the defaults; `master` is written by
        // the call and only read in the parent branch.
        let pid = unsafe {
            libc::forkpty(
                &mut master,
                std::ptr::null_mut(),
                std::ptr::null(),
                &winsize,
            )
        };
        assert!(pid >= 0, "forkpty failed");
        if pid == 0 {
            // Async-signal-safe calls only from here: the arrays above are
            // already built and the redirect descriptor is already open.
            if redirect >= 0 {
                // SAFETY: both descriptors are this process's own.
                unsafe { libc::dup2(redirect, 1) };
                // SAFETY: the file is on 1 now; its first descriptor goes.
                unsafe { libc::close(redirect) };
            }
            // SAFETY: NUL-terminated strings in arrays that end in a null
            // pointer, all built before the fork.
            unsafe { libc::execve(prog.as_ptr(), argv_ptr.as_ptr(), envp_ptr.as_ptr()) };
            // SAFETY: the exec failed; leave without running the test
            // binary's own exit path in the child.
            unsafe { libc::_exit(127) };
        }

        let slave = (!signals.is_empty()).then(|| open_slave(master));

        // Non-blocking, or the read below parks forever whenever the child is
        // thinking and the loop never reaches its own deadline check.
        // SAFETY: reading the flags of a descriptor we own.
        let flags = unsafe { libc::fcntl(master, libc::F_GETFL, 0) };
        // SAFETY: setting them again on the same descriptor, one added.
        unsafe { libc::fcntl(master, libc::F_SETFL, flags | libc::O_NONBLOCK) };

        let start = Instant::now();
        let mut out: Vec<(Duration, Vec<u8>)> = Vec::new();
        let read_some = |out: &mut Vec<(Duration, Vec<u8>)>| -> bool {
            let mut buf = [0u8; 4096];
            // SAFETY: reading into a buffer we own, from a descriptor we own.
            let n = unsafe { libc::read(master, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n > 0 {
                out.push((start.elapsed(), buf[..n as usize].to_vec()));
            }
            n > 0
        };
        let mut sent = 0usize;
        let mut signalled = 0usize;
        let mut modes_before = None;
        let mut status: libc::c_int = 0;
        let code = loop {
            if sent < script.len() && start.elapsed() >= script[sent].0 {
                let bytes = &script[sent].1;
                // SAFETY: writing to the pty master we own.
                unsafe { libc::write(master, bytes.as_ptr() as *const libc::c_void, bytes.len()) };
                sent += 1;
            }
            if signalled < signals.len() && start.elapsed() >= signals[signalled].0 {
                if signalled == 0 {
                    modes_before = slave.as_ref().map(local_modes);
                }
                // SAFETY: signalling our own child, which is not reaped yet.
                unsafe { libc::kill(pid, signals[signalled].1) };
                signalled += 1;
            }
            read_some(&mut out);
            // SAFETY: reaping our own child, non-blocking.
            let reaped = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
            if reaped == pid {
                break if libc::WIFSIGNALED(status) {
                    128 + libc::WTERMSIG(status)
                } else {
                    libc::WEXITSTATUS(status)
                };
            }
            if start.elapsed() > deadline {
                // SAFETY: killing our own child.
                unsafe { libc::kill(pid, libc::SIGKILL) };
                // SAFETY: reaping it.
                unsafe { libc::waitpid(pid, &mut status, 0) };
                break -1;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        // What the program wrote between the last read and its exit: the
        // escapes a signal handler writes on its way out are exactly that.
        // Bounded, since a descendant still holding the terminal can write on.
        for _ in 0..64 {
            if !read_some(&mut out) {
                break;
            }
        }
        let modes_after = slave.as_ref().map(local_modes);
        // SAFETY: closing the master forkpty handed us.
        unsafe { libc::close(master) };
        if redirect >= 0 {
            // SAFETY: closing the redirect we opened.
            unsafe { libc::close(redirect) };
        }
        Ran {
            chunks: out,
            code,
            modes_before,
            modes_after,
        }
    }
}

pub fn project_dirs(base: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("PROJECT_INFO.md").is_file())
        .collect();
    out.sort();
    out
}

pub fn ids_in(base: &Path) -> Vec<String> {
    project_dirs(base)
        .iter()
        .filter_map(|dir| {
            let text = fs::read_to_string(dir.join("PROJECT_INFO.md")).ok()?;
            text.lines()
                .find_map(|l| l.strip_prefix("id:"))
                .map(|v| v.trim().to_string())
        })
        .collect()
}

/// The path a command will print for `dir`, canonicalized the way discovery
/// does and then shown the way `util::paths::display_path` does.
///
/// `canonicalize` on Windows returns the verbatim `\\?\C:\...` form, which is
/// what makes long paths work and is deliberately *not* what fastf prints — so
/// a test that compares raw `canonicalize` output passes on unix and fails on
/// Windows for a reason that has nothing to do with the behaviour under test.
pub fn shown_path(dir: &Path) -> String {
    let canonical = dir.canonicalize().expect("the folder should exist");
    let raw = canonical.display().to_string();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match raw.strip_prefix(r"\\?\") {
        // Only a plain drive path unwraps; a device path means something
        // specific — the same rule `display_path` follows.
        Some(rest)
            if rest.len() >= 2
                && rest.as_bytes()[0].is_ascii_alphabetic()
                && rest.as_bytes()[1] == b':' =>
        {
            rest.to_string()
        }
        _ => raw,
    }
}

/// A fake program that records the argv it was called with, one argument per
/// line, and exits 0.
///
/// Used wherever a test needs to prove *what fastf would have run* without
/// running it: a terminal emulator, `notify-send`. **Every relaunch test pins
/// one of these** — see `tests/CLAUDE.md` — so no suite can open a real window
/// on somebody's desktop or on a CI runner that happens to have a display.
#[cfg(unix)]
pub fn recorder(dir: &Path, name: &str) -> Recorder {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(dir).unwrap();
    let log = dir.join(format!("{name}.log"));
    let cwd_log = dir.join(format!("{name}.cwd"));
    let env_log = dir.join(format!("{name}.env"));
    let program = dir.join(name);
    // The working directory and the environment go to their own files, written
    // before the argv log: `wait_for_call` polls the argv log, so by the time it
    // answers, both are already on disk. Every path is one quoted word: the
    // suite's temporary folder may have a space in it.
    fs::write(
        &program,
        format!(
            "#!/bin/sh\npwd >> {}\nenv >> {}\nprintf '%s\\n' \"$@\" >> {}\nexit 0\n",
            sh_word(&cwd_log),
            sh_word(&env_log),
            sh_word(&log)
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    Recorder {
        program,
        log,
        cwd_log,
        env_log,
    }
}

/// `path` as one word of shell source, whatever it holds. A fake program's
/// script is the one place a test writes a path into shell source, and the
/// temporary folder every sandbox lives in is the builder's (`TMPDIR`), which
/// may have a space in it.
#[cfg(unix)]
pub fn sh_word(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

#[cfg(unix)]
pub struct Recorder {
    pub program: PathBuf,
    pub log: PathBuf,
    pub cwd_log: PathBuf,
    pub env_log: PathBuf,
}

#[cfg(unix)]
impl Recorder {
    /// The argv of the one invocation, or `None` if it was never called.
    ///
    /// **Polls.** fastf spawns the terminal and returns without waiting for it —
    /// that is the whole point, the window outlives the process — so the log is
    /// written some time after the parent has already exited. Reading it once
    /// tests the scheduler rather than fastf.
    pub fn argv(&self) -> Option<Vec<String>> {
        self.wait_for_call(std::time::Duration::from_secs(5))
    }

    /// Was it called within `budget`? Positive assertions should use the long
    /// budget `argv` picks; negative ones need only long enough that a call
    /// already in flight would have landed.
    pub fn wait_for_call(&self, budget: std::time::Duration) -> Option<Vec<String>> {
        let deadline = std::time::Instant::now() + budget;
        loop {
            // A log that exists but has no trailing newline is a `printf` still
            // in progress; waiting for the newline makes the read atomic enough.
            if let Ok(raw) = fs::read_to_string(&self.log)
                && raw.ends_with('\n')
            {
                return Some(raw.lines().map(str::to_string).collect());
            }
            if std::time::Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// For the negative assertions: a short settle, so "it was not called" is
    /// not just "it has not been called *yet*".
    pub fn was_called(&self) -> bool {
        self.wait_for_call(std::time::Duration::from_millis(400))
            .is_some()
    }

    /// What one variable held in the recorded call's environment, or `None` if
    /// it was unset there. Read it only after `argv` or `cwd` has answered —
    /// this one does not poll, because "the variable is not set" and "the call
    /// has not happened yet" look identical on disk.
    pub fn env_var(&self, name: &str) -> Option<String> {
        let raw = fs::read_to_string(&self.env_log).ok()?;
        let prefix = format!("{name}=");
        raw.lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .map(str::to_string)
    }

    /// The working directory of the one invocation, or `None` if it was never
    /// called. Polls, for the same reason `argv` does.
    pub fn cwd(&self) -> Option<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Ok(raw) = fs::read_to_string(&self.cwd_log)
                && raw.ends_with('\n')
            {
                return Some(raw.trim_end().to_string());
            }
            if std::time::Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// What a run with no terminal anywhere produced.
#[cfg(unix)]
pub struct LauncherRun {
    /// Everything written to stdout and stderr, which share one socket exactly
    /// as they do under journald.
    pub output: String,
    pub code: i32,
}
