# CLAUDE.md — fastf test suites

**Every in-process suite uses `common::env`**: `with_fresh_install(&SERIAL, …)`
for one data directory, `with_sandbox(&SERIAL, …)` where a base is needed too;
fixtures live in `common::fixtures`. The rules those helpers enforce are at the
bottom, stated once.

**A file and a binary per subject — except the two app suites and
`cli_output`.** `cargo test`
runs binaries sequentially and links each one. The pty tests' fixed keystroke
schedules overlap only inside one binary (as three binaries they cost nineteen
more seconds), so `tui_pty.rs` is one binary with modules under `tests/tui_pty/`
(`app`, `list`, `flows`, plus the screenshot tool and its SVG renderer);
`tui_update.rs` is one binary with a module per subject under
`tests/tui_update/`, which share `harness.rs`; and `cli_output.rs` is one
binary with a module per command family under `tests/cli_output/`.

What each suite guards — the intent, not the case list:
- `create.rs`, `metadata.rs`, `search.rs`, `template_engine.rs`, `register.rs`,
  `move.rs`, `data_dir.rs` — the core flows, in process.
- `cli_counter.rs`, `cli_flags.rs`, `cli_output.rs` — what `fastf <args>` does,
  driven as a **real process**, because these defects live between clap and the
  core (a flag lost to `trailing_var_arg`, two callers computing an ID
  differently, a config field read raw).
- `crash_recovery.rs` — every create failpoint against the same invariants, plus
  subprocesses killed with abort. Debug-only.
- `jobs.rs` — a move, copy, delete or reconcile as a process of its own: the
  command line killed mid-move, the worker killed mid-copy and mid-removal,
  a cancel from a second process, reconcile beside a live job, the data lock's
  waits. Real processes, each slowed with a `delay-<ms>` failpoint and read
  back from `jobs/<id>/state.json`, so debug-only.
- `log.rs` — the log and the messages: two processes appending at once (this
  binary started again as a writer), `fastf log` and `fastf messages` after a
  real move.
- `feature_map.rs` — `docs/features.md` is what the code declares (the hidden
  `fastf feature-map` prints it; `FASTF_UPDATE_FEATURES=1` rewrites the file),
  and every command, long flag, app key and setting is named in its guide. The
  other way too: each `fastf` command and long flag the README, a guide or
  `skills/*/SKILL.md` shows as code exists, and each skill keeps to the Agent
  Skills format.
- `dead_base.rs` — every kind of command beside a base that stopped answering
  (`paths:stall-base`): each has to be done long before a look into that base
  would come back. Debug-only.
- `concurrency.rs` — races real **processes**: a thread test passes against an
  in-process `Mutex` while production stays broken.
- `tui_update.rs` — the app's state machine with no terminal: a `tui::testing`
  fixture `App`, messages in, effects out; its `walk` module feeds it random
  keys, resizes and records at sizes down to 40×12 and checks every frame
  (64 walks of 40 steps, about a second and a half in debug). `tui_commands.rs` — the registry's
  invariants. `tui_snapshots.rs` — frames through `TestBackend`, mono theme, fixed
  sizes and dates, `/mnt/projects/…` paths, against `tests/snapshots/*.snap`;
  review a deliberate change with `INSTA_UPDATE=always cargo test --test
  tui_snapshots` and commit it.
- `tui_pty.rs` (unix) — the app and the command line's prompts through a real
  terminal: the runtime, the threads, the inline blocks.
  `tests/tui_pty/harness.rs` holds the anti-flake rules, above all that ratatui
  redraws only changed cells, so a frame is read through `app_screen` (a `vt100`
  replay), never matched in the raw stream; `pty::plain` is for cooked-mode
  output. `tests/tui_pty/screenshot.rs` is a tool, not a test:
  `FASTF_SHOT_KEYS="down enter" cargo test --test tui_pty screenshot -- --ignored
  --nocapture` prints the frame those keys leave in a planted sandbox
  (`FASTF_SHOT_REAL=1` for your own library, read through a private copy of the
  data directory so the session the app saves on exit never lands in yours;
  `FASTF_SHOT_LONG=1` for folder names of ninety characters;
  `FASTF_SHOT_ARGS="copy shared"` for a subcommand's inline prompt,
  `FASTF_SHOT_STALLED=1` for an archive base that stopped answering,
  `FASTF_SHOT_LEFTOVERS=1` for what `!` lists,
  `FASTF_SHOT_BUSY=1` for a `sleep` working in every project (the in-use
  picker),
  `FASTF_SHOT_SIZE=80x24`, `FASTF_SHOT_SVG=<path>` for the README's SVG — sandbox
  only — drawn in `FASTF_SHOT_THEME`, default `doom-one`). **Look at every
  screen this way before writing its snapshot.**
- `relaunch.rs` (unix) — when fastf opens a terminal for itself and, mostly, when
  it must not (a pipe, a redirect, ssh, no display, either off switch, the loop
  guard). **Every test pins `config set terminal <recorder>` first**, so no run can
  open a real emulator. `common::recorder` appends its argv to a file (it also
  observes `notify-send`) and is **polled**, because fastf spawns and returns
  without waiting. `Sandbox::run_like_a_launcher` gives stdin `/dev/null` and one
  shared **socket** for stdout and stderr, as journald does.
- `shell_path.rs` (unix) — a program the user named, found where their shell
  finds it: fastf started with a bare `PATH`, a display and a fake `$SHELL`
  whose "rc" adds the only folder holding the program, so it is found only if
  fastf asked. The fake shell logs each ask and whether it could open a
  terminal. `WAYLAND_DISPLAY` is removed and `DISPLAY` is `:99`, and every
  terminal is a recorder. **`SHELL` is never inherited** (`not_inherited()`): a
  suite that wants one sets a fake, or fastf would start the developer's own
  interactive shell.
- `term_cmd.rs` (unix) — `fastf term`: which emulator, argv and working directory
  it would open a shell with. **Same rule: every test pins the recorder first**;
  the recorder logs its working directory too, and a test sets `DISPLAY` itself
  where a window would need one.
- `layering.rs` — reads the source: `core`/`util` never prompt or print, only
  `tui::runtime` and `tui::inline` take the terminal, no key line is written by
  hand, the env guards stay single, `dialoguer` stays gone, and a dozen more
  rules a `CLAUDE.md` names it for. An import is invisible to a runtime test.
  Each failure names the fix. `repo_hygiene.rs` also holds the repository's
  own rules: no plan file, no pinned toolchain, no `[lints.rust] warnings`,
  every action pinned to a commit, the installer's `UpgradeCode`.
- `windows_semantics.rs` — reserved names, trailing dots, control chars (a
  project's folder and every name a template makes), unicode,
  >MAX_PATH, case-only rename, read-only files, a real sharing violation, junctions.
  What only a real Windows shows lives in the lib's `cfg(windows)` unit tests,
  run in the VM: the Restart Manager naming a PowerShell that holds a file,
  a console working in a subfolder, how a volume names its file system
  (`util::fs_kind`'s ignored `what_a_drive_is` probes a real drive, such as a
  WinFsp `S:`, from the desktop session).
- `windows_live.rs` (windows; **opt-in**) — what no temporary directory can show:
  the move engine's **staged copy**, reached only by a real
  `ERROR_NOT_SAME_DEVICE`, and the **counter over a shared drive**. With either
  base unset it prints what it wanted and passes, so it is inert on Linux and in
  CI:

  ```powershell
  $env:FASTF_WIN_LOCAL_BASE = "D:\fastf-sandbox"                  # local NTFS
  $env:FASTF_WIN_SHARE_BASE = "\\yourserver\share\fastf-sandbox"  # an SMB share
  cargo test --test windows_live
  ```

  The bases must be on different volumes. Each case works in its own `live-…`
  folder and a temporary data dir; the real paths live in a runner script outside
  the repository. Every defect it finds also gets a cheap sibling CI runs, because
  **a suite CI never runs cannot be the only guard on a fix**.
- `hostile_fs.rs` — corrupt caches, markers and metadata, absent bases, vanishing
  paths: **degrade, never panic, never lose data.**
- `properties.rs` — proptest; above all, `sanitize_name` output is always
  creatable (verified by creating it). The body grammar over hand-shaped
  files (multi-byte words, CRLF, a BOM, trailer tokens in any case): the
  reader never panics, a toggle touches only its own line and keeps what the
  todo says, a line fastf wrote survives a double toggle byte for byte, and
  an add reads back at the ordinal it answers.
- `repo_hygiene.rs` — no tracked file names a real home, a personal mount, a local
  project-folder path, the maintainer outside attribution, or a personal email.
  Scans `git ls-files`, and skips unless the crate is the checkout's root, because
  the AUR build unpacks inside an ignored directory of a real clone, where the
  scan would see nothing and fail `check()`.

`tests/common/mod.rs` is the process-driving harness: `Sandbox` (its own
`FASTF_INSTALL_DIR`, `HOME` redirected; `run`/`ok`/`fails`/`spawn`), `with_bases`,
`plant_project`, `unconfigured`, and `pty::run` (unix, `libc::forkpty`, 120×40),
because neither the app nor a prompt draws without a TTY. `pty::run_signalled`
sends real signals on a schedule — in raw mode Ctrl-C is a key, not a signal —
and reads the terminal's modes before the first and after the exit, through a
slave end the harness holds open: a pty's settings go back to the defaults
when its last slave descriptor closes, so a read after the exit would
otherwise always say cooked. `#![allow(dead_code)]`, since each binary uses a
subset.

## Ways a test passes over the thing it is for

**Do not read the artefact through the code that repairs it.** `discover` rescans
and rewrites the index on the way past, so asking it whether a restore worked can
only fail by luck. Read the file itself first.

**A test named after a screen asserts the screen is on it.** A key sequence that
lands one row off snapshots some other screen and catches nothing about this one.
Assert a word only that screen has (`frame.contains("one base per line")`) before
`snap()`.

**An assertion that restates its setup proves nothing.** Asserting a string holds
the id you formatted into it, or wrapping the output in an already-proven
sanitizer, passes whatever the code returns. Assert the result, in the caller's
units.

**A property does not assume away the input it exists for.** A `prop_assume!`
that discards a case because callers reject it holds only while every caller
does; assert what the function does with that case instead.

**Write the test against the broken build first.** One that passes before the fix
is a design guard and is labelled so; one that still fails after has found a case
the fix missed.

## Harness rules — every new harness follows all of them

- **`common::env` is the only module under `tests/` that calls `set_var` or
  `remove_var`, and `util::test_env` the only one under `src/`**
  (`tests/layering.rs`). Rust 2024 makes both unsafe and `setenv` is not
  thread-safe, so a second guard behind a second mutex races the first and every
  `env::var` in the binary.
- Go through `common::env::with_fresh_install` or `with_sandbox`: they take the
  binary's `SERIAL`, redirect `FASTF_INSTALL_DIR` and `HOME`/`USERPROFILE` into a
  `TempDir`, clear `FASTF_FAULT`, and **restore it all in `Drop`**, so a panicking
  test cannot hand the next one a deleted `HOME`. `with_sandbox` passes the guard
  to the body, which is how `crash_recovery` arms a failpoint.
- **A spawned fastf inherits nothing of whoever ran the suite**: a test starts
  it through `common::fastf_command()` (a `Sandbox`'s `command` is one) or
  `pty::run`, which drop `common::not_inherited()`, then apply the test's own
  environment (`layering.rs`, `a_test_starts_fastf_only_through_the_harness`). A fastf-opened terminal exports
  `FASTF_RELAUNCHED` to every shell in it, which would otherwise fail the
  relaunch positives; and the list takes in the theme's own
  (`theme::Env::VARIABLES`), because every terminal announces itself
  differently — Alacritty by a window id, WezTerm by a pane — and a child that
  inherited them would paint one palette in the developer's terminal and
  another on a runner. **No child inherits a display** (`DISPLAY`,
  `WAYLAND_DISPLAY`): a test that wants one sets the fake `:99`, so a fake
  terminal that cannot run (a `noexec` temporary folder) falls through to
  real emulators that have no screen to open on, never the builder's.
- **A program a test writes and runs lives where programs run**:
  `Sandbox::programs()` (a folder under `CARGO_TARGET_TMPDIR`, beside the
  test binaries) for the integration suites, `test_env::programs_dir()`
  (beside the lib's test binary) for a unit test, never the sandbox's
  `tmp` — the builder's temporary folder may be mounted `noexec`, as
  hardening guides advise, and nothing written there starts. Its script
  quotes every path it holds (`common::sh_word`), and a path goes into a
  whitespace-split variable (`LD_PRELOAD`) by name, never whole: the
  sandbox lives in the builder's `TMPDIR`, which may have a space in it,
  and so does every project path a test plants.
- **A unit test that reads the terminal clears the theme's whole list**
  (`for name in Env::VARIABLES { guard.also_remove(name) }`), then sets what
  it is about. Clearing only the variables one's own terminal sets passes
  there and fails in the next one, the AUR `check()` included: it runs in
  whatever terminal the person installing has open.
- **`HOME` is always redirected**: an unconfigured `base_dir` falls back to it, and
  a harness that skips it scans the developer's real projects and self-heals the
  counter from them.
- Each binary keeps its **own** `static SERIAL` — binaries are processes, so one
  lock each is necessary and sufficient. No suite needs `--test-threads=1`; keep
  it that way.
- A unit test under `src/` that reaches `DataLock` takes
  `util::test_env::EnvGuard::sandbox()` first, or `cargo test` locks the
  developer's real data dir (`install_dir().join(".fastf.lock")`), stalling any
  open `fastf` for the 30-second timeout and leaving a lock file behind.
- **In the lib's tests the data dir belongs to the thread holding the
  guard.** The log, the messages, the jobs folder, the records index and the
  verdicts each ask `test_env::owns_the_data_dir()` and do nothing for any
  other thread (`tests/layering.rs`,
  `a_test_build_asks_the_thread_for_its_data_dir`). The environment is the
  process's: asked there, a test with no sandbox would write its log lines into
  whichever test's sandbox is set, even while that sandbox is being removed,
  and make its folder again in the temporary folder after it is gone. A new
  writer into the data dir asks the same gate.
- **An in-process integration test joins every thread it starts before its
  closure returns.** The lib is built without `cfg(test)` there, so nothing
  gates a late writer: a line written after the guard is dropped goes to
  whatever data dir the environment names by then.
- Lock order: `ENV_LOCK`, then `interrupt::TEST_LOCK`, which lives beside the
  process-global flag because a per-module mutex silently races. `faults` needs no
  lock — its arming is thread-local, and **a pool's workers inherit it**
  (`faults::current`/`with_arming`), counts of `-<n>` shared across them.
- **Filesystem failures come from io failpoints, not real mounts**:
  `remove:unlink`, `copy:write`, `walk:readdir`, `walk:lstat` and
  `presence:lstat` take `eio`, `enotconn`, `eacces`… with an optional `-<n>`,
  and the code under test retries them by class (`fs_retry::with_retry`). A
  test that needs a mount to stay gone past the wait arms
  `fs:short-mount-wait` (one second instead of two minutes).
- **A base that stops answering is `paths:stall-base`** (a decision) plus a
  `.fastf-test-stall` file in the base: every look into it blocks while the
  file is there — two minutes at most — and returns once it is removed, so a
  test can bring the base back. Remove it before the test ends; a look still
  blocked goes with the process.
- **A job paced with `delay-<ms>` also arms `pool:serial`.** Walks, copies and
  removals run on `util::pool`, so without it a per-entry delay is paid by
  four to sixteen workers at once and a test that kills or cancels "mid-copy"
  races the pool. `pool:serial` gives every pool one worker.
