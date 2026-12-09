# A project's memory

A project often runs for weeks or months. Many sessions work on it along the
way, some of them yours and some an agent's. Each session learns something the
next one needs, such as a decision or a problem that is still open. fastf
keeps that knowledge in the project's own `PROJECT_INFO.md` as plain text. This
guide explains how the memory is organised and how to write to it. It also
shows how a person or an agent reads it back.

The memory needs no database and no service. It is a file in the project's
folder, so it travels with the folder to another drive or another machine. Any
editor can open it. [docs/projects.md](projects.md#project_infomd) describes the
file's format, and [docs/cli.md](cli.md#notes) lists the exact options of each
command named here.

- [The ideas](#the-ideas)
- [Writing to the memory](#writing-to-the-memory)
- [Reading one project](#reading-one-project)
- [Reading across projects](#reading-across-projects)
- [Use cases](#use-cases)
- [With an agent](#with-an-agent)
- [Limits](#limits)

## The ideas

### The state and the history

`PROJECT_INFO.md` holds 2 kinds of information. Each is written in its own
way.

**The state** is what is true about the project now. It has 3 parts. The
**description** is one line in the file's frontmatter that says what the
project is and where it stands. The **undated note** is free text at the top of
the `## Notes` section, above the first dated entry. It holds what applies to
the whole project, such as the delivery specification or the client's contact.
The **open todos** are the unticked lines under `## Todo`. When the state
changes you rewrite these parts in place. The old wording disappears, and a
reader sees only what holds today.

**The history** is the list of dated notes under `## Notes`. Each note records
something that happened, and a new note goes at the end of the list. Old notes
stay as they were written. The history grows for the whole life of the
project, so a reader asks it questions instead of reading it from start to end.

### A dated note

A dated note starts with a line that carries a timestamp. It can continue on
further lines indented by 2 spaces:

```markdown
- 2026-11-03T14:10:00Z — the H.265 export would not play on the label's laptop, sent ProRes instead
  the codec question will come back with the 9:16 cut
```

`fastf note add` writes this format for you. A note typed into the file by hand
is read the same way, and [docs/cli.md](cli.md#notes) describes how lenient the
reader is.

### The kind of a note

A note can start with a single word and a colon, such as `decision:` or
`lesson:`. That word is the note's **kind**. The commands that read the history
can select notes by their kind. A note that mentions the word later in its text
has no kind, so a search by kind finds the notes that were written to be found.
The guides name 3 kinds that are worth writing on purpose:

- `decision:` records what was decided and why. A later session that reads it
  does not reopen the question.
- `lesson:` records something true of this kind of work in general. The next
  project of the same type can start with it.
- `venture:` records a fact about something a business owns, such as an
  account or a domain. Such a fact belongs in that business's own records, and
  the kind marks the note to be copied there.

Any other word works as a kind too, for example `risk:` or `client:`. The exact
rule is in [docs/cli.md](cli.md#notes). It also covers a kind with a qualifier
such as `venture B01:`.

### How the memory is read

fastf reads the memory at 3 levels of detail.

- `fastf peek` prints **the page to read first**. It holds the state of the
  project and its newest notes on one page of at most 40 lines. Decisions and
  lessons get blocks of their own.
- `fastf notes` prints **the history** of one project. It selects notes by
  date or by a word, and also by kind.
- `fastf journal` prints **the timeline** of all projects together. It answers
  questions that cross projects.

In the app the notes of a project open with `J`, and the journal is a page
under `L`.

## Writing to the memory

### Adding a note

```bash
fastf note add ID0047 "first cut uploaded for the label"
fastf note add . "rough cut of the first minute done"   # the project of the folder you are in
fastf note add lullaby                                  # opens your editor for a longer note
printf 'decision: deliver the 9:16 cut as H.264, the only codec that played on the label phones\ntested on 3 phones\n' | fastf note add lullaby -
```

A command names its project by its ID or the ID's number. A word from the
folder name works too, and so does a path inside the folder. A `.` names the
project of the folder you are in, and that is how an agent working inside a
project usually names it. With `-` the note is read from standard input. That
keeps a note of several lines intact. With no text fastf opens your editor and
adds what you save as one note. In the app `N` opens the editor, and `Ctrl-N`
lets you type a note in place.

### Notes that can be found again

A note is useful later when a reader who was not there can understand it and
find it. 4 habits make that likely.

**Write what happened and why in the same note.** The note
`decision: master at 24 fps` tells a reader the result. The note
`decision: master at 24 fps, because the client's player drops frames at 25`
also tells them when the decision would change.

**Start a decision or a lesson with its kind.** The kind is how `--kind` finds
the note months later.

**Put the point on the first line.** `fastf peek` shows only the first line
of each note. Further lines hold the details.

**Name the thing a later search will use.** A note about "the H.265 export" is
found by a search for `H.265`. A note about "the export problem" is hard to
find with any word.

| Weak note | Better note |
|---|---|
| `changed the frame rate` | `decision: master at 24 fps, because the client's player drops frames at 25` |
| `audio problems` | `lesson: ask for the stems before the master, the master arrived without them and the edit waited 2 days` |
| `export issue, fixed` | `the H.265 export would not play on the label's laptop, sent ProRes instead` |

### Keeping the state current

The history only grows. The state is rewritten when the project changes.

```bash
fastf desc ID0047 "Music video for Lullaby. The first cut is with the label."
fastf todo add ID0047 "send the 9:16 cut to the label" --phase Delivery --owner acme
fastf todo done ID0047 3
```

The description is one line of at most 200 characters. Rewrite it when the
project's situation changes, so a list of projects shows where each one stands.
The undated note is edited in the file itself or in the app's detail pane. The
todo list changes through `fastf todo` or the app.

A todo ticked with `fastf todo done` or in the app records the time it was
ticked. That timestamp is what `fastf journal --todos` shows later. A todo
ticked by editing the file carries no timestamp. [docs/cli.md](cli.md#todos)
describes the todo commands.

## Reading one project

### The page to read first

`fastf peek` prints one page about a project. Its upper rows describe the work
in progress. They show the next open todo with its owner and how many todos are
open and done. They also show which programs are working in the folder and
which file changed last. Below them come the notes:

```
  undated     Delivery: a 4K master and a 9:16 cut for the label's social accounts. The label's contact is Mara.
  decisions   2 of 2    fastf notes ID0047 --kind decision
    2026-10-12  decision: master at 24 fps, because the client's player drops frames at 25
    2026-10-02  decision: no stock footage of faces, the label wants the band only
  lessons     1 of 1    fastf notes ID0047 --kind lesson
    2026-10-05  lesson: ask for the stems before the master, the master arrived without them and the edit waited 2 days
  notes       3 of 9    fastf notes ID0047   (--grep WORD  --since DATE  --all)
    2026-11-20  rough cut of the first minute done
    2026-11-03  the H.265 export would not play on the label's laptop, sent ProRes instead
    2026-10-12  treatment approved, shoot on the 28th
```

Each block shows the newest 3 entries. The count beside its name says how many
exist, and the command beside the count lists them all. The page stays within
40 lines however long the history grows. That limit lets an agent read the page
at the start of each session. [docs/cli.md](cli.md#peek) shows the whole page
with its upper rows.

### The history

`fastf notes` lists one project's notes in the order they were written. By
default it shows the newest 30, and its last line says how many it left out.
The options narrow the list before that limit applies. So
`fastf notes ID0047 -n 5 --kind lesson` gives the 5 newest lessons.

| Question | Command |
|---|---|
| What happened recently? | `fastf notes ID0047` |
| What was decided on this project? | `fastf notes ID0047 --kind decision` |
| What did we learn here? | `fastf notes ID0047 --kind lesson` |
| What do the notes say about the codec? | `fastf notes ID0047 --grep codec` |
| What happened in October? | `fastf notes ID0047 --since 2026-10 --until 2026-10` |
| What happened before the shoot on the 28th? | `fastf notes ID0047 --until 2026-10-27` |
| What is the whole history? | `fastf notes ID0047 --all` |
| What are the last 5 notes? | `fastf notes ID0047 -n 5` |

```
$ fastf notes ID0047 --grep codec
  → ID0047 2026-10-01_June_Harbor_Lullaby_Client_ID0047

  • 2026-11-03  the H.265 export would not play on the label's laptop, sent ProRes instead
                the codec question will come back with the 9:16 cut

  1 note
```

A date is written the way fastf writes it, as in `2026-10-12`. The start of a
date selects a longer period: `2026-10` is the whole of October. `--grep`
ignores case and searches the full text of each note. The undated note has no
date, so a date option leaves it out.

### In the app

Press `J` on a project to open its notes. The view starts at the newest note,
at the bottom. Press `/` and type to keep the notes whose day or text contains
what you type. `2026-11` keeps the notes from November, and `lesson:` keeps the
lessons. The title shows how many notes remain. Enter keeps the filter and gives
the arrow keys back for scrolling. Esc clears the filter, and a second Esc
closes the view.

### From a script

`fastf notes ID0047 --json` prints the selected notes as an array. Each item
has a `timestamp` and a `text`. `fastf show ID0047 --json` prints the whole
project with its `notes` and `todos`. Its field `last_note` holds the time of
the newest dated note. A script can read it to tell when somebody last recorded
progress.

## Reading across projects

### Who the journal is for

`fastf journal` puts the dated notes of all projects on one timeline, newest
first. A session that works inside one project gets more from `peek` and
`notes`. The journal answers the questions that cross projects. Which lessons
came out of the music videos so far? Which project ran into this codec problem
before? What did the agents finish overnight?

### Choosing the projects and the notes

The options of the journal fall into 2 groups. The first group chooses which
projects are read. The second chooses which notes are shown, and it works as it
does for `fastf notes`.

| Option | Chooses |
|---|---|
| `--template SLUG` | the projects made from one template |
| `--tag TAG` | the projects that carry a tag |
| `--base NAME` | the projects in one base |
| `--kind WORD` | the notes of one kind |
| `--grep WORD` | the notes that contain a word |
| `--since DATE` and `--until DATE` | the notes in a period |
| `-n N` | how many entries are shown, 30 by default |

| Question | Command |
|---|---|
| Which lessons came out of the music videos? | `fastf journal --template music-video --kind lesson` |
| Which project met this problem before? | `fastf journal --grep codec` |
| What was decided for one client? | `fastf journal --tag client/Acme --kind decision` |
| What happened this month? | `fastf journal --since 2026-12` |
| What did the archived projects teach us? | `fastf journal --base archive --kind lesson` |

```
$ fastf journal --template music-video --kind lesson
  • 2026-10-05 13:02  ID0047  lesson: ask for the stems before the master, the master arrived without them and the edit waited 2 days
  • 2026-09-14 10:30  ID0048  lesson: night footage needs a denoise pass before the grade, or the grade lifts the noise

  2 notes
```

The project's ID stands before each note, and the time is in your local time
zone. The journal also reads the bases you marked inactive in the app. The
lessons of archived projects stay within reach that way.

### Ticked todos on the timeline

`--todos` adds the todos to the timeline. A todo ticked with `fastf todo done`
or in the app appears at the time it was ticked, followed by its owner. With
`--todos all` each todo also appears at the time it was added.

```
$ fastf journal --todos --since 2026-10-05 --template music-video
  • 2026-11-20 10:45  ID0047         rough cut of the first minute done
  • 2026-11-03 15:10  ID0047         the H.265 export would not play on the label's laptop, sent ProRes instead
                                     the codec question will come back with the 9:16 cut
  • 2026-10-12 17:30  ID0047         treatment approved, shoot on the 28th
  • 2026-10-12 12:05  ID0047         decision: master at 24 fps, because the client's player drops frames at 25
  • 2026-10-09 20:20  ID0047         first cut uploaded for the label
  • 2026-10-06 12:00  ID0047  done   listen to Lullaby start to finish @claude
  • 2026-10-05 13:02  ID0047         lesson: ask for the stems before the master, the master arrived without them and the edit waited 2 days
  • 2026-10-05 13:00  ID0047  done   read the brief and check the audio arrived @claude

  8 entries
```

In the app the journal is a page of the activity screen that `L` opens. The
page draws a line where the desk was last open. The entries above that line
happened since you last looked.

## Use cases

Each case describes a situation and the commands that handle it.

### Starting a session

A person or an agent sits down to work on the Lullaby video. The first command
is this one:

```bash
fastf peek lullaby
```

The page names the next todo and its owner. It also lists the latest decisions
and lessons, so the session starts from what earlier sessions settled. An agent
can receive this page as its first message ([With an agent](#with-an-agent)).

### Recording a decision

The label tested 3 codecs on their phones and only H.264 played. The decision
goes into the history with its reason:

```bash
fastf note add lullaby "decision: deliver the 9:16 cut as H.264, the only codec that played on the label's phones"
```

The next session sees it in the `decisions` block of `fastf peek`.
`fastf notes lullaby --kind decision` lists it with the earlier decisions.

### Carrying a lesson to the next project

The Lullaby edit waited 2 days for the stems. The person or agent who learned
this writes a lesson:

```bash
fastf note add lullaby "lesson: ask for the stems before the master, the master arrived without them and the edit waited 2 days"
```

Weeks later a new music video starts. Before the first call with the client one
command collects the lessons of the earlier music videos:

```bash
fastf journal --template music-video --kind lesson
```

This is how knowledge moves from one project to the next. A lesson written in
one project is read where the next project of its kind begins.

### Coming back to a project after months

A project paused in the spring resumes in the autumn. `fastf peek` gives its
state. `fastf notes ID0047 --kind decision --all` lists its decisions, so the
questions settled before the pause stay settled. `fastf notes ID0047 -n 10`
then shows the last 10 notes before the pause.

### Finding when something happened

A client asks when the frame rate was agreed:

```bash
fastf notes lullaby --grep fps
```

The note that answers carries its date, 12 October 2026. The `--since` and
`--until` options narrow a long history to a period. For example
`--until 2026-10` keeps the notes up to the end of October.

### The morning review

Agents worked on several projects overnight. One command shows what they
finished and what they wrote:

```bash
fastf journal --todos --since 2026-12-08
```

The `done` entries are the todos they ticked, each with its owner. The other
entries are their notes. In the app the same review is the journal page under
`L`.

### Closing a project

When a project ends, 2 edits close it. The first rewrites the description so it
says how the project ended:

```bash
fastf desc ID0047 "Music video for Lullaby, delivered on 12 December 2026"
```

The second copies the `venture:` notes to the records they belong to, such as
the file you keep about an account. The lessons need no copying. The journal
already offers them to the next project of the same kind. The `touched` date in
`fastf recent --plain` shows which projects have gone quiet and may still wait
for these 2 edits.

### A script reading the memory

A dashboard or a report can read the memory without parsing Markdown:

```bash
fastf notes ID0047 --kind decision --json
fastf journal --since 2026-12 --json
fastf show ID0047 --json | jq -r .last_note
```

`fastf notes --json` gives a `timestamp` and a `text` for each note.
`fastf journal --json` adds the project's `id`, `name` and `path` to each
entry. Its
`kind` field says whether the entry is a note or a todo event.
[docs/cli.md](cli.md#machine-readable-output) describes the formats. They gain
fields over time and keep the ones they have.

## With an agent

An agent learns from the memory when it reads it. It adds to the memory when it
writes notes and ticks todos. fastf provides the commands for both, and the
agent needs to be told to use them. The 3 methods below do that, and they work
well together.

### The fastf skill

The repository includes an agent skill,
[`skills/fastf/SKILL.md`](../skills/fastf/SKILL.md). A skill is a folder of
instructions in the open [Agent Skills](https://agentskills.io) format. An
agent tool loads it when a task matches the skill's description. The fastf
skill teaches an agent to:

- read `fastf peek` at the start of a session;
- work the todo list through `fastf todo`, so each tick carries its date;
- write dated notes and mark decisions and lessons with their kind;
- search the history of one project and the journal;
- ask you before it runs a command that moves a folder or removes it.

To install it, copy the folder `skills/fastf` into the folder your agent tool
reads skills from:

| Agent tool | Folder for your user |
|---|---|
| Claude Code | `~/.claude/skills/fastf/` |
| Codex | `~/.agents/skills/fastf/` |
| Gemini CLI | `~/.agents/skills/fastf/` |
| GitHub Copilot | `~/.agents/skills/fastf/` |
| Cursor | `~/.agents/skills/fastf/` |
| Other tools that read `.agents/skills` | `~/.agents/skills/fastf/` |

A copy inside a project applies to that project alone. It goes in
`.claude/skills/fastf/` or `.agents/skills/fastf/` at the project's top level.
GitHub's command line can also install the skill:

```bash
gh skill install cristocola/fast-folder fastf --agent claude-code --scope user
```

`gh skill` takes the skill from the latest release of fastf, so its
instructions match the released program. When it reports that the skill does
not exist, the latest release came before the skill was added. Copy the folder
from the repository in that case.

### Starting each session on the page

The `agent` setting names the command that `fastf agent` and the app's `x` run
in a project's folder. Its first message can be the project's page:

```bash
fastf config set agent 'claude "$(fastf peek .)"'
```

Several agent tools can also run a command when a session starts and add its
output to what the agent reads first. Claude Code and the Codex CLI document
this. Gemini CLI and Cursor do too. Each tool's documentation says where that
command is configured. Gemini CLI accepts the output only through a field of
its JSON format. A command that prints `fastf peek .` starts each session in a
project with its page. Aider has no such
moment, but a file of commands it loads at launch can run `fastf peek .` and
add the output to the chat.

### Asking for a note before the agent stops

The same tools can run a command when the agent finishes a turn. That command
can send the agent back to work with a sentence. A command that runs when the
session ends comes too late for this, because the agent no longer reads its
output.

This script is a Stop hook for Claude Code. It sends the agent back once when
the project has no note from today. Claude Code passes a hook's error output
back to the agent when the hook exits with code 2. Save the script as a file,
make it executable and name it as a `Stop` hook in Claude Code's settings. It
needs `jq`.

```sh
#!/bin/sh
# Send the agent back once when this project has no note from today (UTC).
input=$(cat)
[ "$(printf '%s' "$input" | jq -r '.stop_hook_active')" = true ] && exit 0
json=$(fastf show . --json 2>/dev/null) || exit 0
case "$(printf '%s' "$json" | jq -r '.last_note // ""')" in
  "$(date -u +%F)"*) exit 0 ;;
esac
echo 'Before you stop, write a dated note with fastf note add . saying what changed and why.' >&2
exit 2
```

The first check lets the agent stop when the hook has already sent it back
once. Outside a project `fastf show .` fails, and the hook lets the agent stop.

### Instructions for a project's agent file

Agent tools read standing instructions from a file in the project folder, such
as `AGENTS.md` or `CLAUDE.md`. These lines make the memory part of the agent's
routine:

```markdown
This folder is a fastf project, and PROJECT_INFO.md is its record.
- Start by reading `fastf peek .`.
- Work the todo list with `fastf todo`. Tick a todo with `fastf todo done . N` when it is finished.
- Before you stop, write a dated note with `fastf note add . "..."` that says what changed and why.
- Start a note with `decision:` when you decide something. Start it with `lesson:` when you learn something the next project of this kind needs.
- Keep the one line description current with `fastf desc . "..."`.
```

## Limits

The memory holds what people and agents write into it. A few behaviours follow
from its design.

- The undated note has no date, so `--since` and `--until` leave it out.
  `fastf peek` shows it at the top of the notes.
- A todo ticked by editing the file has no timestamp. `fastf journal --todos`
  has no time to place it at.
- The journal has no option for a single project, because `fastf notes` is the
  history of one project.
- `fastf peek` shows the newest 3 entries of each block. The command beside
  each block lists the rest.
