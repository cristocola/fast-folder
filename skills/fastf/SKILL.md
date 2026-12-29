---
name: fastf
description: Works with fastf projects from the shell. fastf keeps each project in a folder whose PROJECT_INFO.md holds the project's todo list and its dated notes. With this skill an agent reads a project's page first and works its todo list. It records decisions and lessons as dated notes and searches the history of one project or of all projects. Use it when the working folder or a parent folder holds a PROJECT_INFO.md or when a task names a project by its ID (such as ID0047) or by its name. Use it also when someone asks what was decided or learned on a project and before finishing work in a fastf project.
license: MIT
compatibility: Needs the fastf command on PATH, version 3.23.0 or later.
---

# fastf

fastf creates and finds project folders. A folder is a project when it holds a
`PROJECT_INFO.md` file. Its frontmatter carries the project's ID and a one line
description. Its body holds dated notes under `## Notes` and a todo list under
`## Todo`. Together they are the project's memory: what earlier sessions
decided and what they left open.

If the project folder has its own instructions in a file such as `AGENTS.md`
or `CLAUDE.md`, follow them where they differ from this skill.

## Open nothing on the user's desktop

Set `FASTF_NO_RELAUNCH=1` in the environment of each fastf call, so fastf never
opens a terminal window of its own. Run these commands only when the user asks,
since each one acts on their desktop:

- `fastf open` shows the folder in their file manager;
- `fastf term` opens a terminal window;
- `fastf agent` starts another agent;
- `fastf copy` replaces what is on their clipboard.

`fastf path ID0047` prints a folder's path and touches nothing.

## Start with the project's page

```bash
fastf peek .
```

`.` names the project of the folder you are in. The page shows the description
and the next open todo with its owner. Below them come the undated note and
the newest notes, with decisions and lessons in blocks of their own. Each block
names the command that lists the rest. Read the page before you change
anything. A decision listed there is settled. Follow it, and raise it with the
user only when the task needs it changed. The `working` row lists the programs
whose working folder is inside the project, and your own shell can be one of
them.

When `fastf peek .` exits with code 1 and says the folder is not inside a
project, name the project by its ID instead or ask the user which project the
task is about.

## Name a project

Each command that takes a project accepts these forms:

| Form | Example | Finds |
|---|---|---|
| a path inside the project | `.` or `../..` | the project that contains the path |
| the full ID | `ID0047` | that project |
| the ID number | `47` | `ID0047` |
| words from the folder name | `lullaby` or `"night drive"` | the project whose folder name contains them |

A space in a query works like `_` or `-`, so `"night drive"` finds
`Kestrel_Night_Drive`. A query that matches several projects exits with code 1
and lists the candidates with their IDs. Run the command again with the full ID. To find a
project:

```bash
fastf search lullaby                        # words from names, tags, variables and descriptions
fastf search template=music-video tag:draft
fastf recent --json                         # the newest 20, --limit N for more
fastf path ID0047                           # the folder path alone
fastf show ID0047 --json                    # all fastf knows about one project
```

## Work the todo list

```bash
fastf todo list .                           # open todos by phase, with their numbers
fastf todo list . --all                     # done todos too
fastf todo done . 3                         # tick todo 3 and record the time
fastf todo done . 3 --undo                  # untick it
fastf todo remove . 3                       # take it off the list
fastf todo add . "colour grade" --phase "Main Edit" --owner claude
fastf todo owner . 3 acme                   # hand todo 3 to @acme
fastf todo edit . 3 "colour grade the second verse"
```

- Tick and add todos with these commands. A tick made by editing the file
  records no time, and the user's review of finished work reads those times.
- A todo's number is its position in the file. Adding or removing a todo above
  it changes the number. Run `fastf todo list` again before you use a number.
- The `@name` at the end of a todo is its owner. The owner can be an agent or
  a person. Leave a todo that belongs to somebody else to them unless the
  user asks you to take it.
- Tick the todos you finished. When the notes say that work is done which the
  list still shows open, tell the user and let them decide before you tick
  it.

## Write notes

Write at least one dated note in each session that changed something. Say what
changed and why, in words that a reader who was not there understands.

```bash
fastf note add . "first cut uploaded for the label, waiting for their notes"
fastf note add . "decision: master at 24 fps, because the client's player drops frames at 25"
fastf note add . "lesson: ask for the stems before the master, the edit waited 2 days without them"
printf '%s\n' "decision: deliver the 9:16 cut as H.264, the only codec that played on the label's phones" \
  "tested on 3 phones: H.265 and ProRes did not play" | fastf note add . -
```

- Start a note with `decision:` when it records a decision and its reason.
  Start it with `lesson:` when it records something true of this kind of work
  that the next project of the same type needs. The kind is how the note is
  found later with `--kind`.
- Put the point and its reason on the first line. `fastf peek` shows only
  the first line of each note, and the other lines hold the details.
- Pass the text as an argument, or pass `-` and send the text on standard
  input. A note of several lines goes through standard input. Without text
  fastf opens an editor and waits for it to close.
- Name the things a later search will use, such as the file or the codec.
- Notes stay as they were written. To correct a note, add a new one that says
  what was wrong.

## Read the history

```bash
fastf notes .                               # the newest 30 notes
fastf notes . --kind decision               # the decisions on this project
fastf notes . --kind lesson -n 5            # the 5 newest lessons
fastf notes . --grep codec                  # notes that contain a word, in any case
fastf notes . --since 2026-10 --until 2026-11
fastf notes . --all                         # the whole history
```

The options select notes before the limit of 30 applies. Dates take the form
fastf writes, as in `2026-10-12`. The start of a date selects a longer period:
`2026-10` is a whole month.

The journal reads the notes of all projects. Use it for questions that cross
projects:

```bash
fastf journal --template music-video --kind lesson   # lessons from projects of one template
fastf journal --grep codec                           # which projects met a problem before
fastf journal --todos --since 2026-12-08             # notes and ticked todos since a day
```

Before you start a new project, read the lessons of earlier projects.
`--template` narrows them to one kind of work, and `fastf template list` gives
the template names. A lesson learned on another kind of work can apply too, so
also run `fastf journal --kind lesson` without `--template`.

## Keep the state current

- `fastf desc . "what this is and where it stands"` rewrites the one line
  description. It holds 200 characters at most. Update it when the project's
  situation changes.
- The undated note is the text above the first dated note in `## Notes`. It
  holds what applies to the whole project. Edit it in the file when that
  changes.

## Commands that move or remove a project

These commands change where a project lives or remove it. Run one only when
the user asked for it. A request from the user that names the project and the
command is their agreement, except for `fastf delete`.

| Command | What it does | Runs as a job |
|---|---|---|
| `fastf move ID0047 archive` | moves the project into another configured base | yes |
| `fastf copy-to ID0047 /mnt/backup` | copies it outside the bases and keeps its ID | yes |
| `fastf rename ID0047 NEW_NAME` | gives its folder the whole new name | no |
| `fastf unregister ID0047` | takes it out of the library and keeps its files and its record, which `fastf register` puts back | no |
| `fastf delete ID0047` | deletes the folder with all its files for good | yes |

- `fastf delete` cannot be undone, and the project's notes and lessons leave
  the journal with it. Before you delete, tell the user what the folder holds
  and ask once more. `fastf path ID0047` prints the folder's path to list. The
  `bases` row of `fastf config show` names the other bases. When one of them
  holds archived projects, offer `fastf move` into it as the choice that keeps
  the notes.
- A rename replaces the whole folder name. Keep the date and the ID in the new
  name when the folder names carry them.
- Pass `--yes` only after the user agreed.
- When a program is using the folder, fastf names it and stops. Tell the user
  what it named. Pass `--force` only on the user's word.
- A job runs in a process of its own, so stopping the command does not stop
  the job. The command waits and prints the job's steps. `--detach` returns at
  once, `fastf jobs` lists the jobs and `fastf jobs watch` follows one.

## Create a project

```bash
fastf template list
fastf template show music-video             # its variables
fastf new music-video --artist="June Harbor" --title=Lullaby --client_type=Client --dry-run
fastf new music-video --artist="June Harbor" --title=Lullaby --client_type=Client --yes
```

- Pass each template variable as `--name=value`, with the `=`. Without a
  terminal the optional variables need a value too, and `--name=` gives an
  empty one.
- Run with `--dry-run` first. It prints the folder name and contents and
  writes no file.
- `fastf register FOLDER` adopts an existing folder as a project.

## Running fastf from an agent's shell

- fastf asks questions only on a terminal. In an agent's shell a question
  becomes an error with exit code 1. The error names the flag that answers it.
- Exit code 0 means done, and a dry run also ends with 0. Code 1 means an error
  with an `error:` line on standard error. Code 2 means the command line could
  not be parsed. Code 130 means the command was interrupted.
- Output to a pipe is plain text. These commands print JSON with `--json`:
  - `fastf recent --json` lists the newest 20 projects unless `--limit` says
    otherwise, and `fastf search WORDS --json` lists every match;
  - `fastf show ID0047 --json` describes one project with its notes and todos;
  - `fastf notes ID0047 --json` and `fastf journal --json` list notes;
  - `fastf desk --json` lists the next todo of each project, and
    `--every-base` adds the bases the user marked inactive.
- `fastf COMMAND --help` describes the installed version. Trust it over this
  skill where they differ.
