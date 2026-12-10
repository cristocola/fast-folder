---
name: release
description: Cut a fastf release — version bump, GitHub tag and Release workflow, Windows MSI/WiX authoring, and the AUR package bump for fast-folder and fast-folder-bin. Use when publishing a new version, editing packaging/ or .github/workflows/, touching the WiX MSI, or updating the AUR PKGBUILDs.
---

# Releasing fastf

This file is the release routine. `packaging/aur/PUBLISHING.md` holds the AUR
mechanics it calls (account setup, the copy-and-push commands, checksum drift).

Only the AUR half is machine-bound. The GitHub half (tag → Release workflow →
assets) runs from anywhere; the AUR bump **must happen on an Arch-based machine
with the maintainer's AUR SSH key**, because it needs `updpkgsums`/`makepkg`.

## Routine

**First, move the dependencies, in a PR of their own**, so CI proves them apart
from the release:
- `cargo update` moves `Cargo.lock` within what `Cargo.toml` allows, under
  the MSRV (cargo picks versions that fit `rust-version`).
- Each `uses:` pin moves to its action's latest release: `gh api
  repos/<owner>/<action>/releases/latest -q .tag_name`, then `gh api
  repos/<owner>/<action>/commits/<tag> -q .sha`. The SHA and its `# vX.Y.Z`
  comment change together, at every place the action is used.
  `dtolnay/rust-toolchain` has no releases: its pin is the head of its `v1`
  branch.
- Read each action's release notes before moving its pin: a pin is a review
  point, and this is the only one there is.

1. **Bump and write the notes, on a branch.** Set the version in `Cargo.toml`
   and let a build carry it into `Cargo.lock` (CI runs `--locked`, so both go
   in one commit). Write `.github/release-notes/v<version>.md`: the Release
   workflow puts it above the generated commit list. There is one file per tag
   from v3.0.0 on and none for earlier tags; a tag without one publishes the
   generated list alone.
2. **Get a green PR run on both platforms, merge, and tag that commit.** See
   *When CI fails and the local suite passes* below. Tag `v<version>` **on main** and push the
   tag. The Release workflow gates itself: `verify-version` checks the tag
   against `Cargo.toml` *and* that the tagged commit is an ancestor of `main`;
   `gates` runs the whole of `ci.yml`; `build` needs both. It builds
   linux-gnu, linux-musl (static) and windows-msvc archives plus the MSI,
   unpacks each one and runs `fastf --version` against the tag (the MSI's
   payload is extracted with `msiexec /a`), attests build provenance, and
   publishes `SHA256SUMS`.
3. Worth doing once the release exists: verify the `-bin` sha256 against the
   release's own `SHA256SUMS`, and `gh attestation verify <asset> --repo
   cristocola/fast-folder` for provenance.
4. `packaging/aur/update.sh <version>`, with `FASTF_AUR_DIR` pointing at the
   two AUR clones.
5. `makepkg -f` in **both** package dirs to validate. The source package's
   `check()` runs the whole release suite. **The moment each build ends,
   remove its build output**:
   `chmod -R u+rwX pkg src && rm -rf pkg src` in both dirs. makepkg leaves
   `pkg/` at mode 111, which no one can read, and anything that walks the
   folders around the repository (a sandbox's start-up check, a backup, an
   indexer) stops on it. `src/` holds a whole release build, which is too
   large to leave inside a backed-up folder. Never leave either behind,
   whether the build passed or failed.
6. Copy `PKGBUILD` and `.SRCINFO` into each clone, commit and push
   (`PUBLISHING.md` has the commands). `git ls-remote origin master` in each
   clone is the authoritative check; the AUR RPC (`/rpc/v5/info`) lags the push
   by minutes.
7. Commit the `packaging/aur` bump to the repo, through a PR.
8. Stop. The maintainer updates the installed `fast-folder` package by hand and
   smoke-tests it: the first run bootstraps `~/.config/fastf`, `fastf` opens the
   app, `man fastf` and tab completion work.

## Gates

`release.yml`'s `gates` job runs all of `ci.yml`, so these are what to expect
green rather than a checklist to work through. Each one runs locally:

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`, and again with `--release`:
  `#[cfg(debug_assertions)]` code does not exist in a release build, so an item
  used only from a failpoint or the tracer is dead there and nowhere else.
  `Cargo.toml`'s `[lints.clippy]` adds `undocumented_unsafe_blocks` and
  `multiple_unsafe_ops_per_block` at "warn", which `-D warnings` makes errors:
  every unsafe block is one operation under its own `// SAFETY:` line.
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings`
  from Linux. CI lints on a real Windows runner as well, where some lint
  thresholds differ.
- `cargo test` and `cargo test --release`.
- `cargo test --release` **in a terminal that announces everything** and **in
  a clean room** (nothing but `PATH` and `HOME`, the C locale, umask 077,
  `TZ=Pacific/Kiritimati`, a temporary folder with a space in its path, which
  must be empty afterwards): CI's `test --release (linux, hostile environment)`
  job runs both on every pull request, with the variables of the AUR
  `check()`'s worst case. A test that reads the terminal clears
  `theme::Env::VARIABLES` whole, and a spawned fastf is started without them
  (`tests/CLAUDE.md`); a test that leaves something in its temporary folder
  (a sealed folder its `TempDir` cannot remove, a job whose last write lands
  after its sandbox is gone — `Sandbox::wait_for_jobs`) leaves it on every
  machine that installs fastf. To run one by hand, the job's steps are the
  commands; give the clean room a build folder of its own
  (`CARGO_TARGET_DIR="$(mktemp -d)"`), so it never shares one with another
  run on the same machine, which a runner never has.
- `cargo test` with a **`noexec` temporary folder**, as hardening guides
  advise, by hand, since it needs a mount: mounted in a private namespace and
  run as yourself, not its root (whose
  permissions would change what the permission tests see). The
  systemd-unit job test fails there alone: its unit runs outside the
  namespace and cannot see the folder.
  ```
  D=$(mktemp -d); unshare -Urm sh -c "mount -t tmpfs -o noexec tmpfs $D && \
    exec unshare -U --map-user=$(id -u) --map-group=$(id -g) \
    env TMPDIR=$D cargo test"
  ```
  **Never run a suite on the desktop's own display**: `env -u DISPLAY -u
  WAYLAND_DISPLAY` in front of every run here, an automated one included. The
  suites start nothing on a display (`tests/CLAUDE.md`), and that is what
  keeps it true while a change to them is being tried.
- The static musl build is CI's `static musl build` job on every pull request
  (`cargo build --release --locked --target x86_64-unknown-linux-musl`, the
  one target that compiles C, mimalloc); `cargo test --target
  x86_64-unknown-linux-musl` runs every suite against it by hand when a
  change touches the allocator or a C dependency.
- `cargo deny --locked check licenses bans sources`, by `deny.toml`
  (cargo-deny 0.20; duplicate versions are warnings). Advisories are the
  `audit` job's, `rustsec/audit-check`.
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked`, after
  `rm -rf target/doc`: `cargo doc` is incremental and reports a clean run
  without rebuilding, while the runner starts from nothing.

## When CI fails and the local suite passes

Because `gates` is the whole of CI, **any CI failure is a failed release**.
Release runs fail in the tests, not in the builds, the MSI or the packaging.
The cause is a test that depends on its environment: it passes on a
developer's desktop and fails on a runner, in an AUR build or in another
terminal. These are the known causes:

| cause | platform | nature | how it shows |
|---|---|---|---|
| an 8.3 short path (`RUNNER~1`) compared to the long one by string | Windows | deterministic | a path assertion failing on two spellings of the same directory |
| a torn `writeln!` in the tracer under two-core parallelism | Linux | racy | `must not rescan the library`, with a trace count of zero |
| the pty harness pressing a key before the first frame | Linux | timing | a flow acting on a row that is not there yet |
| no `DISPLAY` on a headless runner | Linux | deterministic | `error: no display` from a command that should need none |
| Windows path and `cmd` semantics | Windows | deterministic | `hostile_fs` / `windows_semantics` disagreeing about a name |
| a rustdoc lint | both | deterministic | `docs build clean` failing on `redundant_explicit_links`, or a `pub` item's docs linking to a `pub(crate)` one |
| a forked child holding a file the test just let go of | Linux, mostly the AUR `check()` | racy | a script just written fails to run (`ETXTBSY`, a shell read as silent), or a lock just dropped is found held |
| the terminal the suite runs in announcing itself | Linux, the AUR `check()` | deterministic in that terminal | a palette or alphabet assertion (`Ansi` read as `DoomOne`) failing in one emulator and passing in the next |
| the builder's temporary folder: a space in its path, or mounted `noexec` | Linux, the AUR `check()` | deterministic on that machine | a fake terminal, shell or editor "never started", `Permission denied` running a script just written, a shell line split at a space |
| a test looking at a process it started before that process settles | Linux, a slow or memory-limited builder | racy | a use found, but of another kind than expected: a library held `Open` by the loader where `Loaded` was waited for (`holders`) |

How to recognise them, and the commit that fixed each shape before. Read that
diff before writing a new fix for the same shape.

- **A short path.** A Windows-only failure in a path comparison is almost
  always this one (`33ff114`).
- **A torn trace line.** `traced()` prints the whole trace file beside its
  count. A count of zero beside a plausible trace is a torn write, not a
  missing call (`551418d`).
- **A key before the first frame.** A test in `tests/tui_pty/` that fails once
  and passes on a rerun is this one (`87f2a9f`).
- **No display.** Any failure that mentions a display (`33ff114`).
- **A rustdoc lint.** `cargo doc` is not part of `cargo test`, so only the
  docs gate sees it. Mind the quoting: `RUSTDOCFLAGS=-D warnings cargo doc`
  runs `warnings` as a command and reports nothing, which looks exactly like a
  pass.
- **A forked child holding a file.** It lives in the lib's own test binary,
  where hundreds of tests share one process: a child that another test thread
  forks holds every descriptor open in that process until it execs. A single
  CI run does not reliably show it. Before a tag that touches a test which runs
  a script it wrote or takes a lock twice, run the binary forty times
  (`<binary> --test-threads=16` in a loop; `cargo test --release --lib
  --no-run` prints its path). The fix in `34455bc` shows the shape: write the
  script from another process, and test what runs under a lock without the
  lock.
- **A terminal that announces itself.** A test that clears only the variables
  its author's terminal sets passes there and on every runner, which announces
  nothing, and fails in every other emulator. The gate that runs the suite in
  a terminal that announces everything is there for this.
- **The builder's temporary folder.** The clean room and the `noexec` run in
  *Gates* catch it.
- **A process looked at before it settles.** It shows on a slow or
  memory-limited builder, such as a full AUR source build: a test that waits
  for the first sign of a process it started can catch it half-way. Wait for
  the exact state the test asserts; the `holders` test waits for the library's
  mapping, not for any use.

**The step that avoids all of it** is step 2: push the work as a branch, open
the PR, and let the full matrix run there. `fail-fast: false` on both matrices
means one run reports the Linux and the Windows failures together rather than
serially.

Re-tagging while a release run is going waits for it: the concurrency group
`release-${{ github.ref }}` has `cancel-in-progress: false`.

**One more environment is not covered by CI**: the AUR source package's
`check()` is `cargo test --frozen --release` inside a makepkg sandbox — no
display, and `debug_assertions` off, so the failpoints and the tracer are
compiled out. That is why the release clippy is a gate. It runs with the
release profile's LTO off and 16 codegen units, in `target/check`. Fat LTO with
one codegen unit, across two dozen test binaries built eight at a time, needs
more memory than a busy desktop has free (3 GB on an 8-thread machine is not
enough). The separate target directory keeps the LTO binary that `build()`
makes, the one `package()` ships, from being rebuilt over. Keep both when
editing it.

## Local machine safety boundary

Release automation must never install, update, downgrade, or remove packages on
the host it runs on. Do not run package-mutating commands such as `paru -S...`,
`pacman -S...`, `yay -S...`, or `makepkg -i`/`makepkg -s`. This includes full
system upgrades and installing `fast-folder` itself. Read-only package queries
and build-only `makepkg -f` validation are allowed. The maintainer performs all
local package updates and installation smoke tests manually.

## Packaging layout

**Every `uses:` is pinned to a full commit SHA** with a `# vX.Y.Z` comment;
the pins move at the start of each release (*Routine*), and no bot opens
updates (Dependabot is off). Do not reintroduce a floating
tag or branch (`@v4`, `@master`) — keep the comment in step with the pin when
one changes. The release toolchain is pinned in `release.yml` only; there is
deliberately **no `rust-toolchain.toml`**, so the AUR source build and
contributors keep their own stable and the MSRV job keeps deriving from
`Cargo.toml`.

`ci.yml` also runs weekly on a schedule, where every job but `audit` skips: an
advisory is published against a crate, not against a commit, so a push-only
audit never fires for a lockfile nobody has touched.

Release/packaging live in `.github/workflows/{ci,release}.yml` and `packaging/`
(fastf.desktop, icons/ extracted from the official icon.ico, aur/fast-folder +
aur/fast-folder-bin + update.sh + PUBLISHING.md). AUR pkgname is `fast-folder`
(NOT fastf — fastfetch confusion); the installed command stays `fastf`. Release
archives bundle completions + man + desktop + icons; the `-bin` PKGBUILD installs
straight from the musl archive. **NO macOS builds — the project has no macOS
machine to test them on.**

The icon is maintained outside the repository as an `.ico`; the extracted PNGs
in `packaging/icons/` and `packaging/icons/fastf.ico` are the versions the build
uses, so treat them as the source unless the maintainer supplies a new original.

## Windows MSI (WiX)

`packaging/wix/main.wxs` is WiX v5 authoring, built in release.yml's windows leg
via `dotnet tool install --global wix` + `wix build`. It installs fastf.exe to
Program Files, appends INSTALLFOLDER to the system PATH (removed
on uninstall), includes LICENSE, and authors a full `WixUI_InstallDir` wizard
(welcome → license → install-dir → finish; the license page reads
`packaging/wix/LICENSE.rtf`, hand-written ASCII RTF), `<Icon>`/ARPPRODUCTICON
from `packaging/icons/fastf.ico`, and a ProgramMenuFolder "Fast Folder" shortcut
targeting fastf.exe.

- The `UpgradeCode` GUID is **permanent** — never regenerate it.
- MSI version must be numeric (the tag with `v` stripped). Dev dispatch runs use
  0.0.0, and **each dev MSI gets a fresh ProductCode at that same 0.0.0 version,
  so MajorUpgrade won't replace a previously installed dry-run — uninstall the
  old one first.**
- The MSI lands in the release assets + SHA256SUMS automatically via the
  `fastf-*` globs.
- The shortcut component uses an HKCU RegistryValue as KeyPath — the official WiX
  pattern for perMachine shortcuts. It only trips ICE38/43 under opt-in
  `wix msi validate`, which we don't run. **Don't "fix" it.**
- release.yml installs `WixToolset.UI.wixext/5.0.2` (`wix extension add --global`
  + `-ext`). The extension's major must match the wix tool's major (5.x); if a
  patch version is missing on NuGet, fall back to 5.0.1/5.0.0. WiX v6+ demands a
  paid OSMF EULA in CI — stay pinned.
- The Windows zip ships `docs/` alongside the binary.
- **The exe must need no Visual C++ Redistributable.** `.cargo/config.toml` sets
  `target-feature=+crt-static` for `x86_64-pc-windows-msvc`; without it the
  binary imports VCRUNTIME140.dll and dies before `main` on a clean install or
  a fresh VM — the MSI included, since it carries the same exe.
  `packaging/windows/assert-standalone.ps1` reads the PE import table and fails
  the build if that regresses: ci.yml's `test-release` checks the built exe,
  release.yml's `smoke-windows` checks both the zip's copy and the MSI payload
  (that job checks out the repo *before* downloading artifacts, since checkout
  clears the workspace). Never solve a redist complaint by adding a merge
  module or a bootstrapper to the MSI — fix the link.

## The Linux installer

`packaging/linux/install.sh` is how fastf is installed on a distribution
without a package of its own, and it is the route the README leads with. It
resolves the latest tag from the `github.com/<repo>/releases/latest` redirect
(the REST API, sixty unauthenticated calls an hour per address, is only the
fallback), downloads the musl archive **and** `SHA256SUMS`, verifies one against
the other, and unpacks. Keep the checksum step; a curl-to-shell installer that
skips it is the thing people are right to distrust.

**`fastf` has to work the moment the script ends, in the terminal that ran
it.** A script piped into `sh` cannot change its parent's PATH, so the only
destinations that work at once are directories already on it. So:
`PREFIX` wins; root gets `/usr/local`; an update goes where the last install
went; `~/.local` when `~/.local/bin` is already on PATH; otherwise, for a user
who can `sudo` with a terminal to ask on (`/dev/tty`, since stdin is the
download), one `[Y/n]` whose default is `/usr/local`; with nobody to ask,
`~/.local`. `FASTF_INSTALL=system|user` answers in advance.

A `~/.local` install adds the PATH line to the profiles itself rather than
telling the reader to go and edit one. The exact line is what it looks for, so a
second run leaves a profile that has it alone and never tells anyone to fix
PATH by hand. The desktop entry is rewritten to name
the binary by its full path, because a desktop session reads PATH once, at
login. The `install-script` job in `ci.yml` runs the installer twice and holds
it to all of this.

It is fetched from `main`, so a fix to it reaches people without a release, and
merging a change to it *is* publishing it.

## Packaging-sensitive code

`fastf completions`, `fastf mangen` and the hidden `fastf feature-map` skip
`ensure_bootstrapped()` (see the
`matches!` guard in main.rs's `run`). PKGBUILD/release workflows run the built
binary for completions + man pages inside packaging sandboxes — bootstrap there
would write into the builder's `$HOME`. **Keep any future "no side effects"
subcommand in that guard.**

## Docs

The README is a summary that links out: hero, quick start, what it does,
install, the docs table. The deep material is eight guides in `docs/`, one subject
each: `app.md` (the guided app), `cli.md` (the commands), `config.md` (settings,
environment, data locations, the ID counter), `templates.md` (authoring),
`projects.md` (the project model and what fastf promises), `memory.md` (the notes,
`peek` and the journal as a project's memory, with use cases), `windows.md`
(install, PATH, the console) and `features.md`, the one generated from the code
(every command, flag, app key and setting; `tests/feature_map.rs` holds it and
the other guides to the code, and says how to rewrite it). **The agent skill,
`skills/fastf/SKILL.md`, ships with the release**: `gh skill install` takes it from
the latest tag, so before tagging, re-read it against every command this release
changed (the test catches a removed command or flag, not a changed meaning). **When behaviour changes, update the matching
`docs/` file, not the README.** A user doc describes the tool as it is today, with
no release numbers; the history is the release notes. House style: minimal em
dashes and comma chains in user-facing docs.
