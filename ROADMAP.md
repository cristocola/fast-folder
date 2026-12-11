# fastf roadmap

What is still open, and nothing else. What shipped is in
[`.github/release-notes/`](.github/release-notes/) and on the
[releases page](https://github.com/cristocola/fast-folder/releases); the
current design is the `CLAUDE.md` files, and the gates a release passes are in
the `release` skill. Close an item by deleting it in the PR that does the work.

## Manual passes

None of these is reachable from CI. The pty suite covers each one on a sandbox;
what it cannot say is whether a real terminal, desktop or drive agrees.

- `fastf` in an 80×24 and a 120×40 window; `fastf search tag:x`;
  `fastf </dev/null`; `NO_COLOR=1 fastf`; a launcher-started `fastf` still
  opens a window running the app.
- The pane in every shape of a real terminal: a 40×12 corner, a tall narrow
  tmux split (the pane under the list), a wide short drop-down (beside it),
  and dragging a corner across all three with a note open in the pane.
- The todo keys on a real keyboard: F2 on a laptop (with and without Fn),
  `+` on a keyboard where it needs Shift, `<` and `>` on a German layout, and a
  list pasted from a browser, an editor and a chat window.
- A real move between two mounted bases with the job dialog: Esc to hide it,
  the header's chip, the terminal window closed mid-move, and a cancel
  mid-batch-move on a real second volume; the `$EDITOR` note flow in a real
  terminal.
- A marked batch over the real library — a tag, a note, a delete.
- A real create with post-create actions (`git init` / `$EDITOR`) on a real
  template, and a register of a folder that already holds a `PROJECT_INFO.md`.
- Build a real template end to end and create a project from it; edit one of
  the gallery templates, following the guide's own walkthrough, which is the one
  test of it that matters.
- The legacy Windows console pass for the ASCII alphabet — the hint bar's
  `Right details` and `Up/Down` included — and the wheel on a Windows console's
  alternate screen; F2, `+`, `<` and `>` there; and Ctrl-C twice against the
  app there, which must leave the cursor showing and print no escape as text.
- Ctrl-Z and `fg`; `kill -INT` twice against the app leaves the shell cooked;
  `ssh localhost -t fastf` picks a theme and `o` says "no display".
- On Windows, Reveal from the app's action menu and `fastf open` (the
  `ShellExecuteW` path, which CI compiles and lints but cannot watch open a
  window), plus `fastf term`. A person at a desktop has to say whether the right
  window appeared.
- The desk over a real library of thirty projects with three owners, at 80×24
  and 120×40: the groups, the ages, `active` beside a folder a shell sits in,
  the `⚠` on an assigned todo nobody has touched for days, `f`/`F`, `s`, `z`,
  and a todo ticked in another window moving its project to the right group
  within ten seconds.
- `fastf agent` from a shell, from the app (`x` opens a window per agent, `X`
  steps the app aside and brings it back with the pane re-read) and from a
  launcher (the window runs the agent, then closes when it exits).
- A `PROJECT_INFO.md` edited by hand: a trailer in the wrong order
  (`done: @owner added:`), one with a day and no time, one with none, and a
  `@word` in the middle of a todo's text — each read as the docs say and
  written back unchanged by a tick.
- An rclone base on the desk: one read per project, the rows filling in as
  each lands, and a stalled base holding up only its own.
- The pane's folds on a real keyboard and library: Enter on `✓ n done` and
  back, a tick that stays in its row until the selection leaves, `+` with the
  cursor on a fold, `<` and `>` past a finished phase.
- A project something really uses, from the app and the command line: a
  Docker or Podman container mounting a folder of it, a dev server running in
  it, an editor with it open, a user unit naming it — refused with each named,
  *Move anyway* / `--force` going past and saying what it went past.

Last reviewed: 2026-12-11, against 3.22.0 and on Linux and Windows 11. These
passes were made then and found sound:

- the two window sizes and the 40×12 corner;
- the hand-edited `PROJECT_INFO.md` trailers;
- the desk over a library;
- a real move between mounted bases, with a cancel and a closed window;
- a project something really uses;
- the legacy Windows console, Ctrl-Z and `kill -INT`;
- Reveal and `fastf term` on Windows;
- a template built by the guide's walkthrough;
- a register of a folder that already holds a `PROJECT_INFO.md`.

These were not made, because tmux and ssh send key codes and nobody sat at a
desktop:

- F2 with Fn on a laptop, `+` with Shift, `<` and `>` on a German layout, and
  a list pasted from a browser;
- a launcher-started `fastf`, `fastf agent` from the app and the `$EDITOR`
  note flow;
- an rclone base on the desk, and a marked batch over the real library.

## Backlog

Unscheduled; nothing here is promised.

- Editing a template's starter todos in the guided builder: the manifest field
  round-trips untouched, but only `template.yaml` and an editor can change it.
- A template pre-filling the description (`description: "{artist} — {title}"`
  interpolated at create): part of template upgrades.
- Portable project packages.
- Template upgrades.
- Template diagnostics and language-server support.
- Declarative post-create workflows.
- Scriptability, what is left of it: `search --limit/--template/--since/--tag`,
  `print_path` as a `new` flag rather than only a config toggle,
  `--color=auto|always|never` (`colored` gates on stdout only, so stderr gets
  ANSI when redirected), and `completions <shell>` as a
  typed `clap_complete::Shell` rather than a bare `String`.
- An ambiguity picker for `move`, `tag`, `note` and `todo`. They resolve and then act on
  the one project, so offering a choice there is a larger change than it looks.
- A native KRunner DBus runner: search-as-you-type from Alt+Space without
  spawning fastf per keystroke. Its own deliverable, probably its own repository.
- `reveal_folder` on unix waits on `.status()` (the app runs it on a worker,
  checks for a display, gives the handler no terminal and reads the exit
  status). A file-manager handler that runs in the foreground would still hold a
  `fastf open` that has no terminal to show the wait in; detaching it the way the
  relaunch spawn does is the remaining step.
- `ptyxis` (the GNOME 47+ default) in the emulator table, if anyone asks.
- A watchdog for a clipboard tool that does not fork — the `wl-copy --foreground`
  shape. `clipboard::feed`'s `wait()` has no timeout.
- Older notes in a second file: considered and measured. A 305 KB project file
  with 520 notes costs 3 to 5 ms per note added and nothing to the desk; the
  output was the cost, and `notes` and `peek` bound it now. Look again if a
  file on a cloud mount makes a note noticeably slow.
- Searching notes across projects from the app's search (a `note:` operator);
  the command line has `fastf journal --grep` and `--kind`.
- The `noexec` release gate in CI: a runner can mount a `noexec` tmpfs with
  `sudo`, and the one test that starts a systemd unit has to be weighed
  against it (by hand it fails there, its unit outside the namespace). The
  release skill runs it by hand until then; the musl build and the
  announcing-terminal and clean-room suites are CI's already.
- The checkable prose rules not yet converted: about forty of the CLAUDE.md
  files' rules could each be a scan in `tests/layering.rs` or a
  `clippy.toml` entry, written as the existing ones are — the rule in one
  line in its CLAUDE.md naming the check, and a failure message that names
  the fix.

### Known weaknesses in the code, most serious first

None is a wrong result today. Each is a decision somebody has to take, or a
place where the code is longer or looser than the rest.

**What a person can meet.**

1. `fastf register` on a folder that already is a project, without `--yes`,
   writes nothing, says so, and exits 0. Whether a script should get a
   non-zero exit there is undecided.
2. The flow preview's box is its kind's estimate, topped up to the lines it
   draws. Sizing every preview to exactly its lines is simpler and changes
   three frames.
3. `view::builder::registry_keys` takes a flat twelve columns for the movement
   pair instead of measuring it, as `view::dashboard`'s hints do.

**Structure.**

4. `src/main.rs` is about 2,000 lines, most of them the clap declarations
   whose `///` lines are the help; `tests/tui_snapshots.rs` is one file of
   over eighty frames, and its snapshot files are named after its module
   path.
5. Three flat dispatch tables run 150 to 280 lines, an arm a call:
   `App::run`, `Runtime::perform`, `main::run`. Five steps of the engine run
   120 to 150: `move_engine::copy_and_publish`, `transactions::copy_file`,
   `copy_engine::copy_unlocked`, `provisioning::reconcile_pass` and
   `reconcile_base`.
6. `cli::job_worker` has three batch loops with one skeleton. They differ in
   what a cancel, a pause and the housekeeping mean to each, which is why
   they are three.
7. `project::create` takes `run_post`, which no surface sets, and about forty
   tests pass `false`.
### Smaller findings

- `query::resolve_field` clones per field access and `Predicate::Free`
  lowercases per comparison (`src/core/query.rs`) — fine at current scale, would
  matter at a much larger library.
- `size_scan::request`'s queue dedup is an O(n²) `contains` scan
  (`src/util/size_scan.rs`) — bounded by page size today.
- The action menu only offers "Move to another base" when another base is
  usable; an unresponsive one could offer a "retry probe" item instead of just
  being left out.
- Clipboard via OSC 52 for ssh sessions, where no clipboard tool exists: a new
  escape-sequence write to the terminal, left out on purpose until it is asked
  for. The "here is the path" dialog is the answer until then.
- Delete to the system trash instead of permanently (a dependency and a core
  change).
- A `base=` search operator, and `fastf search --base`, for a library on
  several drives; the app's bases panel (`b`) covers it there.
- "Open in `$EDITOR`" as a project verb; the journal's `--since` in the app;
  `fastf new --no-post` parity in the wizard.
- Windows terminal-layer tests: the pty suite is unix by construction, so raw
  mode, the wheel and the ASCII alphabet are untested there.
- An input thread that truly blocks: it polls once a second when idle because
  crossterm's read cannot be cancelled for the suspend handshake.
- A todo's owner is read at the end of its line only. A line written
  `- [ ] @editor cut v1`, the owner first, is a todo with no owner and the
  desk lists it under `no owner`; reading a leading run of `@name` as the
  owner too would take in lists written that way.
- The app offers *Move anyway* only from its own question. Something that
  starts using a folder between that question and the job's own look fails
  the job's item with what used it, in the report dialog; the command line
  offers `--force` there, the app does not yet.
- What uses a folder is seen from this user's processes and every process's
  mount table and arguments. A root container working in a folder it mounted
  from above the project (all of `~/Projects`, say) is not seen; reading
  root's working folders needs root.
- The shell is asked for its `PATH` on the first program a run starts, so a
  slow rc pauses `X`, `N` or a create by up to five seconds, silently, with
  the warning shown only after. The app could ask on a worker as it starts.
- `util::login_path` is tested against `sh`, bash, zsh and fish only; csh,
  tcsh, nushell, xonsh and elvish either answer the marker script or fall
  back to fastf's own `PATH`, and which one each does is untested.
- From a shell (fastf not leading its session) only the line's first word is
  looked for: `env FOO=1 claude`, or `npm i && code .`, still runs on fastf's
  own `PATH`, which from a shell is the right one.
