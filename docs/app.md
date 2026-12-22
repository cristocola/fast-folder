# The guided app

Running `fastf` with no arguments opens the guided app: one full-screen
dashboard that shows the library and acts on it. It is drawn on stderr, so
`fastf > log` still opens it and nothing you type reaches a pipe. Every verb it
has is also a command — see [cli.md](cli.md) — and the two share one
configuration, one set of templates and one counter.

```
 fast-folder   library │ desk │ templates   3 bases                   highest ID0248
 → projects 9   archive 3   usb not mounted                          ⚠ 1 needs you  !

 ⌕ tag:draft lulla                                              4/12 · relevance
┌ projects ────────────────────────────────────┐┌ ID0248 ─────────────────────┐
│▸ ID0248 2026-09-01_Lullaby_Remix_ID0248 3.2 MB││2026-09-01_Lullaby_Remix_ID… │
│  ID0247 2026-08-30_Client_Acme_ID0247  scanning…││music-video · projects       │
└──────────────────────────────────────────────┘└─────────────────────────────┘
 2 marked · a verb acts on them instead of the row under the cursor
 / search  a actions  o open  t terminal  y copy path  Space mark  n new  ? help
```

## What is on screen

Top to bottom:

- **The header** — two lines. The three tabs, `library`, `desk` and
  `templates`, with the one you are on underlined, the hat (`@sales`) when
  one is set, then how many bases there are and the
  highest ID; then each base with how many projects its index holds, or that
  it is not mounted, or `unresponsive` when it has not answered within a
  second and a half — led, while a job runs, by what it is and its step
  (`moving ID0047 · copying 312 of 1473 files`) — and on the right
  `⚠ n need you  !` when something a move or a delete left needs a decision
  only you can make, a dim `finishing n` when fastf is finishing leftovers
  by itself, or `n waiting` when what it would finish is on a base that does
  not answer (else the last few things this session did). `!` lists them.
  A base marked inactive is named dim while every base is shown, and while
  only the active ones are, the inactive are one count at the end of the line
  (`2 inactive`) — see [Which bases the list shows](#which-bases-the-list-shows).
  Until every base has answered it says `probing bases…`; the templates tab
  never waits for them.
- **The search bar** — the query, and on the right the one place the list
  reports itself: how many rows matched out of how many are in view, the sort
  order, the template and base filters, `active bases` while only those are
  shown, and how many rows are marked. The
  first frame's counts come from each base's index and are labelled
  `(from index)` until discovery answers. Each base's projects are listed as
  soon as that base answers — first as its index has them, then as the
  folders do — so a base on a mount that stopped answering holds up nothing
  but itself; its projects appear when it answers again.
- **The project table** — ID, folder name, then the size, the date, the base,
  the template and the tags, as many as fit; see [Columns](#columns). The
  folder name is never cut. When the table is empty it says so inside the box.
- **The detail pane** (`i` shows or hides it) — the selected project's name,
  its one-line description (or `(no description)`), its template, base, date
  and when it was last touched, its size and how many notes and todos it has;
  then what you work with: its tags one per row, its todos, grouped under the
  `###` labels the file carries when it has any, and its latest notes, each
  with the day it was written and every line it has; then three facts read
  from the folder itself: the newest file under it and when it was written
  (`last moved`, once the size scan has walked the folder; a dot-folder such
  as `.git` is skipped), the repository's branch and last commit when the
  folder is one (`head`, read from `.git` as files, no `git` started), and
  the programs whose working folder is inside the project right now
  (`working`, by name, on Linux; `nobody` when none is), checked once a
  second while the pane shows the project; and last what you look things up
  in, its template variables
  and the top of its folder. Nothing is
  cut: a long folder name continues on the next row, broken after an `_`, `-`
  or `.`; the facts wrap whole, never half a date on one row; a note or todo
  too long for the pane continues on the rows under it. A note shows its first
  eight rows there and says how many more, and `J` shows every note in full. A
  pane with more rows than it shows has a scrollbar on its border. **The pane goes where the window has
  room for it.** Beside the list when the folder names fit whole with a pane
  of 36 columns next to them; under the list, at the full width, when the
  window is tall enough for both (a vertical split, a portrait screen, a
  library of long names); and on a window with room for neither — 80×24 — in
  the list's place: `→` shows it where the list was, `←` or Esc brings the
  list back where you left it. The folder names are never cut to make room.
  Where the pane goes depends on the longest name in the whole library, not on
  what a search leaves, so it never moves while you type. While the pane is out
  of sight, the list's bottom border says what it holds for the row under the
  cursor — `2 notes · 1/4 todos done` — and the hint bar leads with `→ details`;
  inside it, with `← list`.
- **The status line and the hint bar** — what the last action did (or, when
  rows are marked, that a verb will act on them rather than on the cursor),
  and the keys that matter where you are.

It draws in any window of 40×12 or more — a tmux quarter, a phone over ssh,
an editor's terminal panel, a drop-down terminal — keeping what matters as the
room goes: the tabs in the header, the count in the search bar, whole folder
names in the table (cut with `…` only when a name is wider than the window),
and the pane one key away. Below that it says which side is short, and by how
much, and waits for a bigger window or `q`.

**The pane reads the file.** What it shows is `PROJECT_INFO.md` as it is on
disk: edit the file in another window — a note typed by hand, a todo ticked in
your editor, a tag added — and the pane follows within a second, and the row's
tags with it. F5 asks at once. A file in a shape fastf never wrote is shown as
far as it can be read; [projects.md](projects.md#project_infomd) says what
counts.

**The pane is an editor you enter on purpose.** `→` (or Tab) puts the cursor
in it; ↑/↓ walk the rows Enter can act on, and nothing changes until you press
Enter on one. Enter on the **name** is the rename; on the **description** the
line opens in place — change it and Enter, or empty it and Enter to remove
it, and `d` (or **Describe the project** in the palette and the action menu)
opens it from anywhere; on a **tag** the tag opens
on its own line — change it and Enter, or empty it and Enter to remove it; on a
**variable** the value opens in place, or, for a `select` variable, a picker
over its options and nothing else; on a **note** the note opens as a text area
over its own lines — Enter for a new line, Ctrl-S to save, emptied and saved to
remove it; on a **todo** Enter ticks it, or unticks it; on **`… n earlier`**
every note, as `J` shows them; on **`✓ n done`** the todos it folds. **F2 edits the text** of the row under the
cursor in place — on a todo that is how you reword it, since Enter ticks it;
emptied and Enter, the todo is removed — and on the name, the description, a
tag, a variable or a note it opens what Enter opens. **`O` on a todo sets
its owner**: a picker over the owners the list already names, the hat,
nobody, and a name you type; the row shows the owner and the
day it was added, or ticked, at its right. A tick stamps the todo's line with
when, as `fastf todo done` does. Every section that can grow ends in a row that
adds to it: **add a tag**, **add a note** (the quick note — Enter saves,
Alt-Enter breaks a line), **add a todo** and **add a phase**; and **`+` adds one more of whatever
the cursor is among**, from anywhere in that section. Esc leaves the row as it
was, and so does moving away.

**Open work comes first.** Under each phase the open todos are listed, and the
done ones fold into one dim row, `✓ 2 done` (`[x] 2 done` where the terminal
draws no tick). Enter on it shows the project's done todos under every fold,
dimmed, in the order the file has them, and Enter again hides them; the cursor
stays on the row (or, when every todo under it was unticked and the row goes,
on the todo just above it), and the choice holds for that project until fastf
quits. A todo you tick keeps its row, ticked, while you stay on the project, so
the cursor never jumps and Enter again is the undo; one unticked under a shown
fold stays there the same way until you hide the done todos. Rewording it with
F2 keeps its row too. It joins its fold sooner only when a todo is added or
removed above it, or it is reworded somewhere else. A todo ticked in another
window goes into its fold, and the cursor with it. `+` on a fold adds to its
phase, on a line just above the fold, where the new open todo will be. `<` and
`>` from the todos land on the next project's first open todo, past a finished
phase. The file keeps its own order throughout: only what the pane draws first
changes.

**Adding todos is typing a list.** `+` on the list or in the pane, Enter on
**add a todo**, or **Add a todo** in the palette or the action menu opens an
empty line in the todo list itself, where the todo will land — after the open
todos of the phase the cursor is in, beside the todos that sit under no phase
when the cursor is on one of them, or at the end. Enter writes it and opens the next line under
it, so a list goes in one after another — the line keeps taking keys while a
todo is being written, so nothing typed is lost to the disk; Enter on an empty
line, or Esc, is done. Paste a list onto the line — lines from a brief, a checklist copied with
its `- [ ]` boxes, a numbered list — and every line is a todo, the markers taken
off, in one write. A ticked `- [x]` item comes in open, as every new todo does.
Some terminals cannot mark a paste, so its lines reach the add line a key at a
time. Each line still loses its list marker, and the status counts every todo the
paste added. With the pane switched off, `+` asks for one todo in a
prompt instead.

**A phase is a heading over its todos.** `P`, Enter on **add a phase**, or
**Add a phase** in the palette or the action menu opens a line where the
heading will go — at the end of the list, or above an `### Other` phase when
the list has one. Type its name and Enter: the heading is drawn and the todo
line opens under it, and from there it is the list above. The phase is written
to the file as `### Name` with its first todo; leave without typing one and
nothing is written, and the status line says so. A name the list already has,
in any case, adds to that phase, and a heading whose todos were all removed is
still in the file and in the pane, where new todos for it go. With the pane
switched off, `P` asks for the name, then the first todo. What you can type is what the file can hold: a tag is one
word (letters, digits, `- _ . /`), a variable is one line and a `select` is one
of its options, a todo is one line, and an undated note may not start a line
with `##` (that is how the file marks where a section ends). A refusal names
the rule, under the field, with the text still there to correct — and a note or
todo that changed on disk since the pane read it is refused rather than
overwritten. A variable that drives a `slug/value` tag keeps that tag honest,
and the variables table under the frontmatter follows — while it is still the
table fastf wrote.

**Remembered between runs.** The sort order, whether the detail pane was open,
the row the cursor was on, whether the template guide has been offered,
whether the builder's explanation panel is shown, which bases the list
shows, and the desk — whether you quit on it, the group it showed alone, its
order, and when it was last open — live in `state.toml` beside `config.toml`
(`fastf paths` names the folder). The bases are saved the moment they change,
the rest on the way out.
`fastf recent` and `fastf search` keep their own order and rows and take the
pane's state and the bases. Delete the file to start fresh; a file that cannot
be read is skipped with a note.

## Keys

`?` (or F1) shows every key for where you are — on the list, and inside any
dialog, where it lists that dialog's own keys. `c` (or `:`, or Ctrl-P) opens the
**command palette**, which lists every command with its key and filters as you
type — `open` finds *Open project folder*, `#lull` jumps to the project.

**Every list moves the same way** — the project table, the detail pane, the
templates tab, the action menu, the template builder, the settings, and any
dialog with more in it than fits. The movement keys below work in all of them.
`→` and `←` never run anything: they move the cursor between the list and its
pane, and nothing else.

**Enter acts, F2 edits, `+` adds** — three keys that mean the same thing on
every surface:

| Key | Means | On the list | In the pane | Templates tab | Builder | Settings |
|---|---|---|---|---|---|---|
| Enter | the row's action | the action menu | tick a todo, or open the row | edit the template | open the part, the variable, the file | flip a yes/no, open a value, run a verb |
| F2 | edit the text in place | rename the folder | reword a todo, a tag, a variable, a note, the name | edit the template | open the part, the variable, the file | open a value |
| `+` | add one more | a todo | a todo, a tag or a note — whichever the cursor is among | a new template | a variable or a file | — |

Emptied and kept, a todo, a tag or a note is removed; where there is nothing to
type (a yes/no, a verb, the Save row) F2 is not bound, and Enter is the key.

| Key | What it does |
|---|---|
| ↑ / ↓, `k` / `j` | move the highlight, stopping at the ends — a list never wraps round |
| PgUp / PgDn | move by a screenful, stopping at the ends |
| Ctrl-D / Ctrl-U | half a screenful, stopping at the ends |
| Home / End, `g` / `G` | first row, last row |
| → / `l` | put the cursor in the pane — the project's detail on the library, the template's on the templates tab. On a small window the pane is shown in the list's place. Unbound when the pane is switched off (`i`) |
| ← / `h` | put the cursor back on the list. It never quits and never closes anything: leaving is Esc's job, and Esc in the pane does the same as ← |
| `<` / `>` | in the pane: the project above or below, without leaving the pane — the cursor stays in the section it was in, so one project's todos after another's is a key each |
| F2 | edit the text under the cursor in place: in the pane a todo (reworded, or emptied to remove it), a tag, a variable, a note, the name; on the list, the folder's name |
| `O` | in the pane, on a todo: set its owner — an owner the list already names, the hat, nobody, or a name you type |
| `+` | add one more: on the list or in the todos, a todo, typed on a line in the list with the next opening under it; among the tags, a tag; among the notes, a note |
| `T` | the templates tab, and `T` again (or Esc) back to the library |
| `w` | the desk, and `w` again (or Esc) back to the library — see [The desk](#the-desk) |
| Tab / Shift-Tab | move focus between the project list and the detail pane |
| `/` | search; Enter keeps the query and leaves the bar, Esc clears it first and then leaves |
| `s` / `S` | the next sort order / pick one: newest, oldest, name, id, template, base, size — and every one of those but the dates runs **both ways**, so `size reversed` is the smallest first and `id reversed` is the highest ID first |
| `f` / `F` | show only the selected project's template / clear the filters — the template's, and a base shown alone. *Filter by tag* is in the command palette; it writes `tag:x` into the search bar, which is what a tag filter is. On the desk, `f` shows the cursor's group alone and `F` clears that too |
| `s` / `S`, `z` | on the desk: the next order within a group / pick one — quiet (longest since anything was written first), recent, name, id; and the cursor on a project picked at random |
| `b` / `B` | the bases panel: which bases are active, and one shown alone / switch the list between every base and only the active ones — see [Which bases the list shows](#which-bases-the-list-shows) |
| `i` | show or hide the detail pane: beside or under the list it switches the pane off and on; on a small window, where the pane takes the list's place, it goes into the pane and back out |
| Enter, `a` | the selected project's action menu — every verb below, in one list |
| `o`, `t`, `y`, `p` | open the folder, open a terminal window there, copy the path, show the path |
| `$` | your shell (`$SHELL`; PowerShell on Windows) in the project's folder, in this terminal: the app steps aside, and `exit` brings it back. Unlike `t` it needs no display, so it works over ssh |
| `x`, `X` | start the configured agent (`fastf config set agent claude`) in the project's folder: in a new terminal window, so the app stays up and the next `x` is the next agent; or here, the app stepping aside until it exits |
| `d` | describe the project: its one-line description opens in the pane, where Enter on its row opens it — or on a line of its own when the pane is off |
| `A`, Ctrl-T | add a tag (pick one the library already knows, or type a new one and press Enter); remove tags |
| `N`, Ctrl-N | a note in your `$EDITOR`; a note typed where you are — Enter saves, Alt-Enter breaks a line, a pasted paragraph lands whole |
| `C` | copy the project to a folder outside your bases, keeping its ID |
| `r`, `m`, `u`, `D` | rename the folder; move to another base; unregister (keep the files); delete the folder for good — it names the folder and asks you to type `delete` |
| `M`, `J` | the selected project's metadata (its frontmatter); every one of its notes, opened at the newest — `/` there keeps only the notes whose day or text holds what you type |
| Space, `v`, `*`, `-` | mark the row and step on (in the pane, mark the project it shows and stay); mark every row **between the last one you marked and the cursor**; mark every row the view shows; clear the marks — every verb but rename then runs over **every mark**. The status line says how many are marked while any are |
| `n`, `e`, `E` | the new-project wizard; register an existing folder; apply a template to a folder |
| `,` | the settings — `/` there narrows the list to what you are looking for, and the title says what it is narrowed to |
| `H`, `I` | on the templates tab: the guide to templates; make a template out of a folder that already has the shape you want |
| `!` | what is unfinished: what needs you first, each with its reason — Enter on one offers what settles it (discarding asks for the word) — then what fastf is finishing by itself, and a row that finishes it now |
| `L` | messages, the journal, jobs and the log: every message fastf showed you, from every session; every dated note and every todo added or ticked across the projects the list shows (as on the desk: the bases' view, the search and the filters apply), with a rule where the desk was last open, so what happened since you last looked reads above it; every move, copy, delete and reconcile, running or done — Enter opens a job's own log; and every step of every one. Tab turns the page, all newest first and in local time, and all keep up while open. A warning that flashed under a dialog is counted on the status line until you read them |
| F5, Ctrl-R | reload: read every base again |
| `R` | reindex: rescan every base from its folders and rebuild the caches |
| Ctrl-Z | suspend to the shell, as in any program; `fg` brings the app back with its screen retaken (unix) |
| `q` | quit; in a dialog, close it |
| Esc | in a dialog: close it, one level at a time (a builder section goes back to its list). On the dashboard: one step back — cancel a running job, leave the pane for the list, leave the search bar, clear the query, clear the filters, clear the marks — and only then quit |
| Ctrl-C | leave at once (exit 130, `aborted.`) |

## Searching

A bare word matches **inside one thing** — the folder name, the ID, the
template's slug or name, a tag, or a template variable's value — case and
accents ignored, and the characters that matched are highlighted in the row.
A word is matched as a substring first (`lulla`, `remix`, `248`, `acme`), and
failing that as a fuzzy hit whose letters sit close together, so a letter left
out still finds the name (`lulaby` finds `Lullaby_Remix`) while a letter too
many (`lulllaby`) or letters picked from across it (`lrmx`) find nothing. Every word must
match on its own: `lulla remix` needs both. While the query has bare words the
list is sorted by how well each row matched; `s` overrides that.

**Two kinds of word are never fuzzy.** A word of digits is a number, and a
number means an ID: `45` finds `ID0045` and `ID0450`, and not the `4` and the
`5` that any dated folder name has lying around. A word containing `/` is a
hierarchical tag: `client/Acme` finds that tag, and nothing else with a slash
in it.

Anything with an operator is the [`fastf search` grammar](cli.md#search),
evaluated exactly: `tag:draft`, `template=music-video`, `artist=Aria*`,
`created>2026-01-01`, and they combine with the bare words. A predicate on a
template variable needs the rows' metadata, which is read for the rows that
lack it and filled in as it lands; everything else is answered from the row.
A clause the grammar cannot read is named as you type it.

The bar's right edge is where the list's own state is reported, and the only
place it is: what matched out of what is in view (`4/12`), the sort order, the
template and base filters, `active bases` while only those are shown, and how
many rows are marked. When nothing matches, the status line says so — and how
many matches the inactive bases hold, when they hold some — and the query stays
in the bar, one keystroke from being fixed.

## Which bases the list shows

`b` opens the **bases panel**: every base, one row each, ticked when it is
active, with `→` on the default base, how many projects its index holds (or
that it is not mounted) and where it is.

```
┌ bases ───────────────────────────────────────────────────────┐
│ showing the active bases   1 inactive left out               │
│                                                              │
│   [x] → projects  9   /mnt/projects                          │
│ ▸ [ ]   archive   3   /mnt/projects/archive                  │
│                                                              │
│ Inactive: out of the list; B shows every base, f this one…   │
│ ↑↓ choose   Space mark active   Enter menu   Esc close       │
└──────────────────────────────────────────────────────────────┘
```

- **Space** ticks or unticks the base under the cursor. Unticking one while
  every base is shown switches the list to the active bases, so the base's
  projects leave the list at once, behind the panel; ticking the last
  inactive one again shows every base. The default base stays active — new
  projects go there.
- **Enter** opens the base's menu: everything there is to do with it, each
  with its key — mark it active or inactive, show it alone, switch the view,
  and *Add or remove bases*, which opens the settings on the list of bases.
- **`f`** shows that base alone — the one way to look into an inactive base
  without making it active. `f` on it again, Esc or `F` shows every base in
  view again.
- **`B`** — here or on the list — switches between every base and only the
  active ones.

Which bases are active, and which of the two the list shows, is **a view, not
a setting**: it is remembered in `state.toml`, beside the configuration.
Every base is still read, so switching is instant. The desk and the journal
page show the projects the list shows. On the command line, `fastf desk` leaves the
inactive bases out unless `--every-base` asks for them
([cli.md](cli.md#the-desk)); the ID counter, moves, `fastf recent`,
`fastf journal` and every other command see every base as before. Esc and `F`
never change the view — they take off filters, and the view is a choice the
next run starts on.

Nothing is out of sight in silence. A search the active bases leave empty says
how many matches the inactive ones hold, and which key shows them. A project
asked for by name — picked in the palette, or just created in an inactive
base — is shown with its base alone rather than not at all.

## Columns

The folder name is never cut — it is the column that tells two projects apart —
so a row is eaten from the right and the optional columns are added only while
the widest name still fits whole: the size, then the date, the base, the
template and the tags, each measured from what the rows actually hold. Election
stops at the first column that does not fit, so the columns you see are always
the top of that list.

**With projects from more than one base on screen, the base moves up to second,
ahead of the date.** Every bundled naming pattern already carries the date
inside the folder name, and after `fastf copy-to` two rows can carry the same ID
and differ in nothing but which drive they are on.

## Sizes

The list appears immediately. It never waits for a folder to be measured.

Sizes are walked in the background, two at a time. The row you have selected is
measured first, then the rest of the screen. A row shows `scanning…` until its
result arrives, then updates in place — you do not have to press anything. The
snapshots last for the session; acting on a project (a tag, a rename, a move)
drops that project's snapshot so it is measured again. What a size counts is in
[projects.md](projects.md#live-folder-sizes).

## The flows that build something

Creating a project (`n`), registering a folder (`e`) and applying a template to
a folder (`E`) are one shape: **a form, then a preview, then Enter**.

The form puts every question on one screen. Tab and the arrows move between the
fields, typing edits the one that has the cursor, `←`/`→` change a choice and
Space opens a fuzzy picker over its options — which is how you find one
template among twenty. A create opens on the `default-template` setting.
With none set it opens on `general`, and with no `general` on the first template.
The last question of a create, after the template's own, is the **description**: one optional line saying what the project is,
which every list then shows. A register asks it too, for one folder; a whole
base gets none. Enter submits the whole form; Esc abandons it and says
so (`Cancelled — nothing was created.`), with no folder written and the ID
counter untouched.

The preview is built by the same code the commit runs, so what it promises is
what happens: a create shows the folder tree, the files, every resolved
variable, the ID with the counter move it implies and the full path; an apply
shows every item it would create and every one already there; a register shows
the ID (and whether it was recovered from an `ID####` in the folder name), the
date (the folder's own, today, or one you type — `--created` on the command
line) and the rename it would perform. A folder that already is a project is
refused where its path was typed. Enter commits. Esc goes back to the answers — all of
them still there — and Esc again abandons the flow.

Nothing is thrown away by a refusal. A folder that does not exist, a required
variable left empty, a template that will not load: the message appears under
the form and the cursor moves to the field that caused it, with the text
exactly as it was typed. Register asks about the scope first, and choosing
"every unregistered folder in a base" removes the questions bulk registration
cannot answer — it never renames and never fills in a template. Turning on
"Standardize name" adds "Date in name", which is today or the date that
"Created" says. It starts on the `register-name-date` setting.

`config set confirm-create false` skips the preview for a create: the plan is
still built the same way, so every refusal still lands on its field, and then
it commits. A template's post-create actions (`git init`, your editor, its own
commands) run on the main screen after the folder exists, and the dashboard
comes back when you press Enter.

**On a brand-new install** the app asks where projects should live before it
draws anything else, suggesting `<home>/Projects`. Enter creates the folder and
records it; Esc skips and the question comes back next launch.

## The templates tab

`T` opens the **templates tab**: every template on the left, the selected one's
details on the right, and the verbs on it — `n` a new one, Enter or `e` to
edit, `I` to generate one from a folder that already has the shape you want,
`H` for the guide to templates, `D` to delete (it asks first). `f` shows that
template's projects: it sets the library filter and takes you back to the
library, which is where the answer is. `/` searches the list — a plain
substring over the slug and the name. `T` again or Esc returns to the library.
The builder is described in [templates.md](templates.md#the-builder).

Real templates come first, then alphabetically; after them, dimmed, come the
slugs your projects still name that no template on disk answers to — a template
you deleted, or `registered` for folders onboarded without one. The number
beside each is how many projects use it.

## The desk

`w` opens the **desk**: every project in view as one line, grouped by the
owner of its next open todo. The next open todo is the project's first
unticked todo in file order, and its owner is the `@name` at the end of that
todo's line, a name you wrote there for yourself. The groups are `yours` for
the hat, `@claude` for an agent, `@acme` for a client you are waiting on,
`no owner` for a project whose next todo has no `@name`, and `no open todos` for a project with no unticked todo at
all. The groups come in this order: `yours` first when a hat is set, then
`no owner`, then the other owners, the one with the most projects first,
then `no open todos`. Within a group, the project nothing has written in for
the longest comes first.

```
┌ desk ───────────────────────────────────────────────────────────────────────┐
│  yours · 2 ──────────────────────────────────────────────────────────────── │
│▸ ID0247 2026-09-01_Client_Acme_ID0247      Post · send the invoice     4 d  │
│  ID0231 2026-08-14_Spring_Campaign_ID0231  sign off the treatment      1 d  │
│  @claude · 2 ────────────────────────────────────────────────────────────── │
│  ID0248 2026-09-01_Lullaby_Remix_ID0248    Main Edit · cut the first…  2 h  active
│  ID0240 2026-08-20_Api_Rewrite_ID0240      migrate the auth tables     3 d  ⚠
│  no owner · 1 ───────────────────────────────────────────────────────────── │
│  ID0212 2026-05-02_Tax_2026_ID0212         gather the receipts        31 d  │
│  no open todos · 4 ──────────────────────────────────────────────────────── │
```

Each line is the id, the folder name (whole up to half the row, or up to 40
columns in a narrow window, so one very long name does not set the column for
every row; the table and the pane keep it whole), the next todo with its phase before it (in a window too narrow for both,
the name is cut short so the todo stays readable), how long the project has been **quiet** (the
newer of its `PROJECT_INFO.md`, its folder and the newest file under it,
once the size scan has walked it), and, at the right, `active` when a
program has its working folder in the project right now (Linux; read from
the process table) or `⚠` when the next todo has an owner, nothing
has been written in the folder for three days, and no program is working in
it. That is the sign of an agent that stopped without finishing. Nothing is stored
for any of it and nothing is inferred. A project whose record has not been
read yet sits dim under `reading` until it has; the bar says how many are
still to come.

The desk is the library read another way: its rows are the projects in view
(the bases' view, the query in the search bar and the template or base filter
all apply, and the bar reports them) and its pane is the library's pane, with
the same keys in it. Every project verb works on the row under the cursor:
Enter or `a` for the action menu, `o`, `t`, `x`, `y`, `+` for a todo, F2 to
rename, `i` for the pane, `→` into it and `<`/`>` to walk the projects from
inside it. Marks are the library's; a verb on the desk acts on the cursor's
row alone. The desk's own keys: `f` shows the cursor's group alone and `F`
or Esc shows every group again; `s` and `S` change the order within a group
(quiet, recent, name, id); `z` puts the cursor on a project picked at random
from the rows shown. Esc steps back through the query, the group filter, the
filters, and then to the library; `w` goes straight back. The desk's records
are read once each, in the background, a base at a time, so a slow base holds
up only its own cards. While the desk is on screen they are checked against
the disk every ten seconds (a stat each, a read only where a file changed),
so a todo ticked by an agent moves its project to the right group without a
keypress, and the `active` column follows the processes the same way. F5
asks at once.

The project under the cursor holds its place. Tick its todo, add a note or a
tag, or let an agent change its record, and its line stays in the group and
on the screen row where it was, showing the new next todo, counts and age;
the other lines move around it. It goes to the group its record now puts it
in when you let it go: when the cursor moves to another project, when the
order, a filter, the query, the hat or the bases' view changes, on F5, and
when you come back to the desk. Moving into the pane and back does not let
it go.

`fastf desk` on a terminal opens the app on this tab, carrying its flags:
`--mine`, `--owner`, `--no-owner` or `--no-open-todos` as the group shown
alone, `--order`, `--as` as the hat for the run, `--random` as `z`. A bare
`fastf` opens on the desk when it was quit there. [cli.md](cli.md#the-desk)
has the command line's desk.

## Settings

`,` opens the **settings**: every setting fastf has, on one screen, grouped,
with what it is set to beside it. Enter changes the highlighted one — a yes/no
flips where it stands, a two-way choice cycles, and anything else opens on the
line it is on, pre-filled, so a correction is a keystroke rather than a retype.
A value `fastf config set` would refuse is refused here in the same words,
under the value that is still there to be fixed; Esc leaves it unchanged. The
library bases are one text area — one folder per line, `Ctrl-S` keeps it —
because that is what the list is; *Add or remove bases* in a base's menu opens
the settings on it. The keys and what each one means are in
[config.md](config.md).

The same screen holds the **ID counter** (what the highest ID is, what the next
project gets, raising it, and making every mounted base agree on it) and
**maintenance**: reindex every base, reconcile (finish now what a crash, a drop
or a failed move left half-done), and where fastf keeps its config, counter
and templates. The same reconcile as `fastf reconcile` on the command line —
though you rarely need it: **the app finishes leftovers by itself.** When the
header's summary shows something fastf can finish and nothing else is running,
it starts a reconcile of its own, quietly — no dialog, and a word on the
status line only when it finished something or found something that needs
you — again after every job, and every five minutes while something waits for
a base that does not answer. What is left is only what needs you, and `!`
lists it with what settles each: keep the moved copy's version of what
differs, take the old copy's, put an old copy back as the project, or discard
it (typing the word).

## Actions, and marks

The single-project actions draw **over** the dashboard as dialogs. `Enter` or
`a` opens the action menu, and a verb's own key (`A`, `r`, `D`, `M`, …) runs
straight to its dialog — from the list, and from inside the menu, which lists
every key beside its verb. A tag you pick where the library already knows some,
or type where it does not. A name typed into the picker's filter that matches no
tag is added when you press Enter. A name the rules for a tag refuse stays on its
line with the reason under it. Remove-tags lists every tag on the project with a
space to mark each; delete names the folder and asks you to type the word
`delete` — a typo keeps your text and says why it was refused; `y` or `n`
answers a yes/no without Enter.

**A move, a delete and a rename first ask what is using the folder** — a
program working in it or holding a file open, a container or sandbox mounting
part of it, a service that names it
([projects.md](projects.md#a-project-something-is-using)). Nothing using it,
and the verb goes on as asked. Otherwise a picker says so — `ID0047 is in use`,
or `2 of 5 projects are in use` over marks — with what uses each one in a
sentence below, and offers *Move anyway*, *Move the 3 others* (over marks, when
some are free) and *Cancel*; *Delete* and *Rename* likewise, a rename without
the others. The cursor starts on *Cancel*, so Enter alone moves nothing: going
ahead takes a move of the cursor, as the command line's question is no unless
you say yes. Esc is Cancel, and says nothing was moved. A filesystem mounted
inside a folder being deleted is offered no *anyway*. The shell the app was
started from, and its terminal, never count.

**A move, a copy to a folder (`C`), a delete and a reconcile each run as
a job of their own**, which the app follows but does not own. The dialog shows
one row per step: the steps done ticked with what they counted, the current
one with its count, its bar and the entry it is at, the rest dimmed; over
several marked projects it names which of how many it is on. When the step
has heard nothing from its filesystem for five seconds, the entry gives way to
`no answer from <mount> for N s` — the job is waiting for a mount, not stuck —
and a move whose mount stays gone pauses, keeping its copy, until it is moved
again or reconciled. **Esc hides the
dialog and the job goes on** — the header says what is running, with its step
— and **quitting the app leaves it to finish**; start fastf again, or open it in
another terminal, and the same job is there. Ctrl-C cancels until a move
publishes its `PROJECT_INFO.md`; after that the dialog says it finishes by
itself. When a job ends the status line says how it went, a warning opens in a
dialog, and the list is read again; a job that ended while no fastf was open is
reported when the next one starts. While a move copies it holds the library,
so the verbs that change a project are dimmed and say why — browsing, search
and the pane go on. `x` opens a new terminal window running your agent in the project's folder
(`fastf agent`), a window per agent, and `X` runs it in this terminal, the
app stepping aside until it exits and reading the project's file again when
it returns. `t` and `$` are the same pair for your shell: a new window in the
project's folder, or your shell in this terminal until you type `exit`.
Ctrl-C typed to the agent or the shell is theirs, and never quits the app.
`N` drops out of the terminal into
your `$EDITOR` and appends whatever you save as one note when you come back;
`M` and `J` open the metadata and the notes, scrollable with the arrow keys.

**The notes view opens at the newest note** at the bottom, because a long
history is read from its end. `/` opens a filter line under the notes. As you
type, the view keeps the notes whose day or text contains what you typed. Case
does not matter. `2026-11` keeps the notes from November and `lesson:` keeps
the lessons. A word on the third line of a note keeps the whole note. The title
counts what is left, as in `12 of 512`. Enter keeps the filter and gives the
arrow keys back, and Esc while typing clears it. With a filter kept, the first Esc clears it and the second
closes the view. On the command line the same search is
`fastf notes <project> --grep WORD`. [docs/memory.md](memory.md) explains the
notes as a project's memory.

**Marks make a verb a batch.** Space marks the row and steps on, so a run of
marks is one keystroke per row; `v` marks everything between the last mark and
the cursor; `*` marks everything the current view shows (what a search leaves
behind stays unmarked); `-` clears; the search bar counts the marks and the
action menu's title says how many. Once anything is marked, every verb but
rename acts on all of them, and asks its one question once: `A` adds one tag to
each, Ctrl-T lists every tag any of them has and takes the ticked ones off
each, Ctrl-N and `N` append the same note to each (the editor opens once), `m`
moves every mark to the base you pick, `C` copies each out, and `D` and `u`
name the folders and confirm once before running over them. The batch runs one
item at a time in the order the rows are shown: each row is patched as its item
lands, the modal names the project being acted on, and Esc, `q` or Ctrl-C stop
after the current item. A row whose item failed keeps its mark, and the report
that follows names the failures and how many are left marked — close it and
the list is exactly the state on disk.

**Esc backs out of anything**, one level at a time: every menu, every
confirmation and every text field takes it, and nothing you have already
answered is thrown away by leaving one. A value a prompt rejects — a folder
that does not exist, a recent limit of 0, a slug with a space in it — stays on
the line to be corrected rather than being cleared for you to type again, and
the reason appears under it.

**Pasted text goes into a field, never to the keys.** A paste lands in
whichever field has the caret: a text area takes every line, a single-line
field takes the first and says how many it dropped, and with no field open the
paste is ignored and said so. A terminal that cannot announce a paste delivers
it as keystrokes; a run of them faster than a hand can type is taken as a paste
all the same, so a paragraph pasted onto the dashboard never runs as commands.

## The look

There are four palettes, and `config set theme` (or the settings screen) picks
one:

| theme | what it is |
|---|---|
| `doom-one` | Doom One, the flagship theme of Doom Emacs: its dark blue-grey background painted under the whole app, its darker shade under dialogs, and its blue, magenta, green, yellow, red and orange for focus, search hits and meaning. The default wherever the terminal draws 24-bit colour. |
| `rich` | A muted slate palette on the terminal's own background: steel blue for focus, desaturated everything else. |
| `ansi` | The terminal's sixteen colours, used sparingly. What `auto` picks where 24-bit colour is not announced. |
| `mono` | No colour at all: bold and reverse video carry the structure. What `NO_COLOR` gives. |

`auto`, the default, is Doom One where the terminal announces 24-bit colour and
`ansi` everywhere else, because a terminal that cannot draw 24-bit colour
garbles it and every terminal draws the sixteen. Only the full-screen app paints
a background: the command line's prompts are rows in your shell, so they wear
Doom One's colours on the terminal's own background.

The Doom One palette is from [doom-themes](https://github.com/doomemacs/themes)
by Henrik Lissner (MIT), itself after Atom's One Dark.

## What moves, and why

Motion here has one job: to take the eye to the one thing that just changed,
and then to let go. Nothing is decoration, and nothing snaps — a change is
seen at once and fades, or eases from one resting state to the other.

- **A row a verb just changed lights up and fades.** A batch tags ten projects
  while the cursor is on one of them; without this the frame after is the same
  as the frame before, except for ten cells nobody was watching. The same
  wash lands on a pane row an edit just went into, a note just added, a todo
  just ticked.
- **A size cell lights up as its number changes**, so a figure replaced under
  your eyes reads as news. (Nothing ever moves as a size arrives — the columns
  are measured before the first row is drawn — and a page filling in for the
  first time does not light up: that is the page arriving, not a row changing.)
- **The row you were on pulses after a sort or a filter.** The selection is
  kept, so it is somewhere else on the screen now; the pulse says where.
- **The focus eases between the panes.** Border and title move from their
  resting colour to their focused one, and the pane you left goes the other
  way at the same moment — a transition, not a flash.
- **A message arrives under a wash** on the status line, where what just
  happened is said, and **dims for its last half second** before it expires,
  so it reads as going rather than as a line that was there one frame and
  gone the next.
- **One spinner** wherever something is pending — reading the index, running a
  verb, reading a project — so "it is working" looks the same everywhere.

Nothing else moves: no sliding dialogs, no eased scrolling, no cursor trails.

In 24-bit colour (`doom-one`, `rich`) the fades are real: the wash mixes toward
the dark the palette is drawn on. In the sixteen ANSI colours there is no ramp,
so a wash is held for a moment and let go, and the focus lands at once.
`config set motion off` turns all of it off and every frame becomes a hard cut;
`FASTF_MOTION=0` does the same for one run. A palette with no colour (`mono`,
or `NO_COLOR`) is always off — a colour wash with no colour is a flicker rather
than a cue.

The app still costs nothing while idle. It wakes twenty times a second only
while something is actually fading, five times a second while a spinner is
turning, and once a second when nothing is moving at all — and that last wake
draws nothing but a short look at the selected project's file.

## On a bare terminal

Nothing in the app needs a desktop: it draws with the sixteen colours where
24-bit colour is not announced (`config set theme` pins a palette), with plain
ASCII where the alphabet is not there (`FASTF_ASCII=1`) — key labels too,
where an arrow key is the word on it, and the borders of every box in `+`, `-`
and `|` — and in a 40×12 window. What it cannot do without a desktop session it says so about: with no
`DISPLAY` or `WAYLAND_DISPLAY` — over ssh, on a console — `o` and `t` are dimmed
with the reason, and `y` still copies the path when a clipboard tool exists
(and shows it when none does). A note in `$EDITOR` and a template's
post-create commands run on the main screen and wait for Enter before the app
takes it back, so what they printed can be read.

The terminal is always given back. Ctrl-C inside the app is a key (it cancels
a running job, closes a dialog, or quits); a second `kill -INT`, a `kill
-TERM`, a closed window (SIGHUP) or a panic each restore the screen and cooked
mode before the process ends, and an interrupted create rolls its folder back.
A second signal exits with the code a shell gives it — 130 for SIGINT, 129 for
SIGHUP, 143 for SIGTERM ([cli.md](cli.md#ctrl-c-hang-ups-and-exit-codes)).
`fastf 2>/dev/null` — a refusal with nowhere to go — is repeated on stdout when
that is still a terminal.

## The mouse

**The app never takes the mouse**, so text selects as in any program: drag to
select, and copy the way your terminal copies. The wheel scrolls whatever the
arrow keys would — the list, the detail pane, a dialog that scrolls — because
on the alternate screen a terminal turns it into arrow-key presses when no
program has asked for the mouse. kitty, Konsole, GNOME Terminal, WezTerm,
Alacritty and Windows Terminal do this out of the box; xterm does it with its
`alternateScroll` resource. There is nothing to click: every row, pane and
command is a key away.

## From the command line

`fastf recent`, `fastf search` and `fastf desk` open the same app on a
terminal. `recent`'s filters become a chip in front of the search bar —
`[recent: template=music-video since=2026-01-01 limit=20]` — that the query is
applied on top of; `search`'s terms are put straight into the bar; `desk`
opens on the desk tab with its group, order and hat. All three fall back to
the plain list when stdout is not a terminal or `--plain` is passed, so a
pipe never acquires a dashboard. `fastf template new` and `fastf template
edit` open the app straight into the builder.
