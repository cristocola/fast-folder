<h1 align="center">fast-folder</h1>

<p align="center"><b>A project folder manager and organizer for the terminal, written in Rust. The command is <code>fastf</code>.</b></p>

<p align="center"><a href="https://fastf.argyrolabs.com"><b>fastf.argyrolabs.com</b></a> shows it at work, with a 1 minute film.</p>

<p align="center">
  <a href="https://github.com/cristocola/fast-folder/actions/workflows/ci.yml"><img src="https://github.com/cristocola/fast-folder/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/cristocola/fast-folder/releases"><img src="https://img.shields.io/github/v/release/cristocola/fast-folder" alt="Release"></a>
  <a href="https://aur.archlinux.org/packages/fast-folder"><img src="https://img.shields.io/aur/version/fast-folder" alt="AUR"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/built%20with-Rust-dea584.svg" alt="Built with Rust"></a>
</p>

If you work with many projects and many clients, you end up managing a lot of folders and files. fast-folder gives you one place to create them and one place to find them again.

You describe a folder structure once as a template. A project made from it gets a consistent name with a unique ID, the subfolders you need and starter files with your answers already written inside them.

Day to day you work in a terminal app that shows your whole library at once. Short commands do the same work from a shell or a script: `fastf open lullaby` opens the project whose name holds that word. AI agents use the same commands.

Each project stays a plain folder. Its todos and dated notes are in a Markdown file inside it called `PROJECT_INFO.md`. fast-folder keeps no database, so the record is safe as long as the folder is.

<p align="center"><img src="docs/img/dashboard.svg" alt="The fast-folder dashboard: three tabs in the header, the configured bases beneath them, a search bar with the counts and the sort order, a table of projects with their IDs, sizes and bases, and a detail pane showing the selected project's tags, its todo list in two phases with how much of each is done, its dated notes, its template variables and its folder contents" width="960"></p>

## Quick start

```bash
# Linux on x86_64: downloads the binary and puts it on your PATH
curl -fsSL https://raw.githubusercontent.com/cristocola/fast-folder/main/packaging/linux/install.sh | sh

# Arch Linux
paru -S fast-folder-bin

# Windows: download the .msi installer from
# https://github.com/cristocola/fast-folder/releases/latest

# Your first project
fastf                        # pick a template, fill the form, done
```

The first run installs 2 templates. `general` gives you a dated and numbered folder with an inbox inside it. `client-project` adds working and delivery folders, plus a brief that fills itself in with the client's name.

The [`examples/templates/`](examples/templates/) gallery has more of them, for creative work such as music videos and for code such as Rust projects. Copy a folder from there into your own templates directory, then edit it to match how you work.

## What it does

### Creating

* **Whole projects from a template.** A template holds the folder tree and the starter files. Your answers are filled into the file names and the text inside the files. [Templates](docs/templates.md)
* **One count across your drives.** Each project gets the next ID, such as `ID0047`. Two operating systems that share a drive continue the same count. [The ID counter](docs/config.md)
* **Folders you already have.** `fastf register` turns an existing folder into a project, one at a time or a whole directory at once. `fastf apply` adds a template's missing folders and files, and leaves what is there as it is. [Registering folders](docs/cli.md#registering-existing-folders)
* **A template from a finished project.** `fastf template from-folder` reads a project you are happy with and writes the template for it. The app has a template builder with a guide. [Templates](docs/templates.md)
* **Your own steps afterwards.** A template can start your editor or run a command of yours when the project is ready. [Post-create actions](docs/templates.md#post-create-actions)

### Finding

* **One word is enough.** `fastf open lullaby` opens the folder in your file manager, and `fastf open 47` does the same by ID. In the app the list narrows as you type, and a missing letter does no harm. [Search](docs/cli.md#search)
* **Straight to work.** `fastf term` opens a terminal in the project's folder and `fastf copy` puts its path on the clipboard. `cd "$(fastf path api)"` goes there in the shell you are in. [Browsing projects](docs/cli.md#browsing-projects)
* **Sorted and filtered your way.** Sort the list by date or size and filter it by template or tag. Mark several projects in the app to act on them together. [The app](docs/app.md)
* **From a hotkey.** On Linux these commands also work from a desktop launcher. A terminal opens when there is a question to answer. [Launchers](docs/cli.md#launched-from-a-desktop-launcher)
* **The page to read first.** `fastf peek` prints a short page about a project, with its next open todo at the top and its newest decisions below. [Peek](docs/memory.md#the-page-to-read-first)

### Keeping track

* **The desk.** One screen lists your projects by the owner of their next todo, such as a client or an agent. It shows how long each project has been quiet and which programs are working in its folder. [The desk](docs/app.md#the-desk)
* **Your own name on a todo.** `fastf hat sales` makes `@sales` your name, and the desk lists those todos first as yours. [The hat](docs/cli.md#the-hat)
* **Todos and dated notes.** Both are plain Markdown in the project's folder, so you can change them in any editor. A template can bring the checklist its kind of work starts with. [The project file](docs/projects.md#project_infomd)
* **A memory for each project.** A note that starts with `decision:` or `lesson:` is kept as one, and `fastf journal` finds the lessons of all your projects. [Notes as memory](docs/memory.md)
* **What happened since you last looked.** `fastf journal --todos` puts the notes and ticked todos of all projects on one timeline, newest first. [The journal](docs/cli.md#journal)

### Moving

* **Several drives, one library.** Give fast-folder the folders you keep projects in. They can be on any drive your computer sees, network shares included. When a drive is unplugged its projects are left out of the list until it is back. [Bases](docs/projects.md#discovery-and-bases)
* **Quick with a large library.** Each drive keeps a small index of its projects, so the list appears at once and the folder sizes fill in while you look. A drive that stops answering is named and skipped. [Folder sizes](docs/projects.md#live-folder-sizes)
* **Safe moves and copies.** Across drives `fastf move` copies the files and checks each one before it removes the original. It stops before it starts when a program is still working in the project, and tells you which one. `fastf copy-to` puts a copy on a backup drive and keeps the original. [Moves](docs/projects.md)
* **Interrupted work is finished.** A move goes on after you close the terminal. `fastf jobs` shows how far it is, and `fastf reconcile` finishes or rolls back what a power cut left behind. [Recovery](docs/cli.md#interrupted-operation-recovery)

fast-folder is a tool for one person, working on ordinary files on the computer it runs on.

## The terminal app

`fastf` on its own opens the app. `Enter` opens a menu of actions for the selected project, `c` lists the commands and `?` lists the keys that work where you are. `→` steps into the pane beside the list, where you change the project's todos and notes. The app fits its window, down to 40 columns by 12 rows.

`w` opens the desk. Within a group the project that has been quiet the longest comes first. `active` means a program is working in the folder now, and `⚠` marks a todo with an owner whose project has been quiet for days.

<p align="center"><img src="docs/img/desk.svg" alt="The desk tab: projects grouped under headings for the owner of their next todo (@claude, @acme, @sales, no owner, no open todos), each line with the project's ID and name, its next todo and the phase it belongs to, how long the project has been quiet, and the detail pane beside the list showing the selected project" width="960"></p>

In a project's todo list Enter ticks a todo, F2 edits it and `+` adds the next one. Paste a checklist from a brief and each line of it becomes a todo.

<p align="center"><img src="docs/img/todos.svg" alt="The detail pane on an 80 by 24 window, drawn in the list's place: the project's name and facts, its tags, then its todo list in two phases, Shoot finished and folded into one row reading 2 done, and Deliver with two open todos and a third being typed on a highlighted line at the end of the phase; the key line reads Enter add, Esc done" width="720"></p>

[docs/app.md](docs/app.md) describes each screen and each key.

## With AI agents

Set your agent once with `fastf config set agent claude`. `fastf agent lullaby` then starts it in that project's folder, and `x` in the app opens a window for it.

The skill in [`skills/fastf`](skills/fastf/SKILL.md) teaches an agent to read the project's page first and to leave dated notes behind. The next agent then knows what was done and why. What an agent ticks and notes shows up on your desk, because fast-folder reads it from the folder. [Installing the skill](docs/memory.md#with-an-agent)

## The command line

Each action in the app has a command. Lists take `--json` for a script and `--plain` for a pipe.

```bash
fastf new general --name="spring campaign"   # 2026-07-16_Spring_Campaign_ID0048/
fastf recent --tag draft                     # what you were working on
fastf search template=music-video tag:draft  # exact filters
fastf open 47                                # reveal the folder
fastf term 47                                # a terminal window in the folder
fastf peek 47                                # the page to read first about the project
fastf desk --mine                            # the projects whose next todo is yours
fastf todo add 47 "colour pass" --phase Edit --owner claude
fastf todo done 47 3                         # tick todo 3, with the date
fastf note add 47 "sent the rough cut"       # a dated note
fastf journal --kind lesson                  # the lessons of all your projects
fastf move 47 archive                        # into another base
fastf copy-to 47 /mnt/backup                 # onto a backup drive, ID kept
```

[docs/cli.md](docs/cli.md) is the full reference. [docs/features.md](docs/features.md) lists the commands and settings on one page, with the keys of the app.

## Installation

fast-folder is one program of a few megabytes. Shell completions are included for bash, zsh, fish and PowerShell.

**Linux on x86_64.** The script checks the download against the release's checksums. It asks whether to install for the whole computer or only for you, and puts `fastf` on your PATH either way. [docs/linux.md](docs/linux.md) has its options and how to remove it.

```bash
curl -fsSL https://raw.githubusercontent.com/cristocola/fast-folder/main/packaging/linux/install.sh | sh
```

**Arch Linux.** Both packages add man pages and an entry in the app menu.

```bash
paru -S fast-folder-bin    # the prebuilt static binary
paru -S fast-folder        # build it from source
```

**Windows 10 and 11.** Download the `.msi` installer from the [releases page](https://github.com/cristocola/fast-folder/releases/latest) and run it. The installer is not signed yet, so Windows shows "Windows protected your PC" first. Click **More info**, then **Run anyway**. A portable `.zip` is on the same page. [docs/windows.md](docs/windows.md) has the details.

**From source.** This is also the way for ARM and for macOS, where fast-folder compiles but is not tested yet. Install Rust with [rustup](https://rustup.rs), then:

```bash
git clone https://github.com/cristocola/fast-folder.git
cd fast-folder
cargo build --release
install -Dm755 target/release/fastf ~/.local/bin/fastf   # or copy fastf.exe onto your PATH
```

Releases carry signed build provenance: `gh attestation verify <file> --repo cristocola/fast-folder` checks a download.

Your settings and templates are in one folder, `~/.config/fastf` on Linux and `%APPDATA%\fastf` on Windows. `fastf paths` shows yours. On a USB stick fast-folder can keep them beside the program instead. [docs/config.md](docs/config.md)

## Documentation

| Guide | Contents |
|---|---|
| [docs/app.md](docs/app.md) | The guided app: the dashboard, every key, search, the pane, the desk, the flows, the templates tab, settings |
| [docs/cli.md](docs/cli.md) | The command reference: create, browse, search, the desk, peek, agents, tags, notes, the journal, todos, the hat, register, move, copy, jobs, templates |
| [docs/config.md](docs/config.md) | Settings, environment variables, where the data lives, the ID counter |
| [docs/templates.md](docs/templates.md) | Template authoring: `template.yaml`, variables, transforms, tokens, starter todos, the builder, the guide |
| [docs/memory.md](docs/memory.md) | How a project's notes serve as its memory for people and agents, with use cases and the agent skill |
| [docs/projects.md](docs/projects.md) | The project model: `PROJECT_INFO.md`, todos with their owner and dates, what the desk reads, discovery, bases, safe moves, copies, crash recovery, what fastf promises |
| [docs/linux.md](docs/linux.md) | The Linux install script: its options, zsh completions, removing it |
| [docs/windows.md](docs/windows.md) | Windows install, PATH setup, the console, rclone and WinFsp drives |
| [docs/features.md](docs/features.md) | Every command, flag, app key and setting on one page, generated from the code |

## Contributing

```bash
cargo test                                # the whole suite
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The tests write only to temporary folders, so your own projects and settings stay as they are. [`tests/CLAUDE.md`](tests/CLAUDE.md) says what each suite guards. [`CLAUDE.md`](CLAUDE.md) has the commands to simulate a crash and to lint for the other platform. What is still open is in [ROADMAP.md](ROADMAP.md). Pull requests are welcome.

## License

[MIT](LICENSE) © 2026 Cristo Cola
