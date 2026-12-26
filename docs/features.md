# Feature map

Every command and flag of `fastf`, every key of the guided app, and every
setting, **generated from the code** — the command-line declarations, the
app's command registry and the list of settings — so it lists exactly what
the release does. It is the index; the guides explain:
[cli.md](cli.md), [app.md](app.md), [config.md](config.md).

Do not edit it by hand: `tests/feature_map.rs` fails when it differs from the
code, and `FASTF_UPDATE_FEATURES=1 cargo test --test feature_map` rewrites it.

## Commands

### `fastf new`

Create a new project from a template

- `--dry-run` — Show what would be created without writing anything to disk
- `--base-dir <BASE_DIR>` — Override the base directory for this project only (ignores config base-dir)
- `--no-preview` — Suppress file-content previews in the dry-run / confirm output
- `--no-post` — Skip post-create actions (git init / reveal / editor / custom commands)
- `-y`, `--yes` — Create without asking for confirmation and without offering to open the folder afterwards (for scripts). The preview is still printed
- `--description <TEXT>` — One line saying what the project is, shown in every list (change it later with 'fastf desc')

### `fastf template`

Manage templates (list, create, edit, delete, from-folder)

### `fastf template new`

Create a new template in the guided app's builder

### `fastf template list`

List all available templates with their slugs and descriptions

### `fastf template show`

Show full details of a template: variables, folder structure, and placeholder files

### `fastf template edit`

Edit an existing template in the guided app's builder: every part of it on one list

### `fastf template delete`

Permanently delete a template (asks for confirmation)

- `-y`, `--yes` — Skip the confirmation prompt (for scripts)

### `fastf template from-folder`

Generate a template from an existing folder tree (structure + file contents, opt-in assets)

- `--force` — Overwrite existing template with the same slug
- `--bundle-assets` — Bundle binary/large files byte-for-byte (default: text files only)
- `-y`, `--yes` — Accept the bundle-size confirmation without asking (for scripts)
- `--dry-run` — Print what would be generated and write nothing

### `fastf config`

View and edit fastf configuration

### `fastf config show`

Display current configuration and file locations

### `fastf config set`

Set a configuration value

### `fastf id`

Manage the global auto-increment project ID counter

### `fastf id show`

Show the current global ID counter value and what the next project ID will be

### `fastf id sync`

Make every base agree on the highest ID seen anywhere

### `fastf id set`

Raise the counter (it can never be lowered — see `fastf id sync`)

### `fastf recent`

List recent projects — opens the guided app on them by default

- `--limit <LIMIT>` — Max number of projects to show (default: from config recent-limit, or 20)
- `--template <TEMPLATE>` — Only show projects created from this template slug
- `--since <SINCE>` — Only show projects created on or after this date (YYYY-MM-DD)
- `--tag <TAG>` — Only show projects that have this exact tag
- `--base <BASE>` — Only show projects in this base, by its label or its full path
- `--plain` — Print the plain list and exit instead of entering the interactive picker. Auto-engages when stdout is not a TTY (e.g. piping to grep or a file)
- `--json` — Print the matches as JSON — an array, one object per project

### `fastf open`

Open a previously created project folder in the system file manager

### `fastf copy`

Copy a project's folder path to the clipboard

### `fastf copy-to`

Copy a project's folder to somewhere outside your bases, keeping its ID

- `--yes` — Skip the confirmation prompt
- `--detach` — Start the copy and return at once; `fastf jobs` follows it

### `fastf path`

Print a project's folder path on stdout, and nothing else

### `fastf term`

Open a terminal window at a project's folder

### `fastf agent`

Start the configured agent in a project's folder

### `fastf move`

Move a project folder into another configured base directory

- `-y`, `--yes` — Skip the confirmation prompt (for scripts)
- `--force` — Move it even when something is using the folder — a program working in it or holding a file open, a container or sandbox mounting part of it, a service that names it. What used it is named in the result
- `--detach` — Start the move and return at once; `fastf jobs` follows it

### `fastf rename`

Rename a project's folder on disk

- `-y`, `--yes` — Skip the confirmation prompt (for scripts)
- `--force` — Rename it even when something is using the folder — a program working in it or holding a file open, a container or sandbox mounting part of it, a service that names it. What used it is named in the result

### `fastf unregister`

Forget a project: set its PROJECT_INFO.md aside and leave the files

- `-y`, `--yes` — Skip the confirmation prompt (for scripts)

### `fastf delete`

Delete a project's folder and everything inside it

- `-y`, `--yes` — Skip the confirmation (for scripts)
- `--force` — Delete it even when something is using the folder — a program working in it or holding a file open, a container or sandbox mounting part of it, a service that names it. What used it is named in the result
- `--detach` — Start the delete and return at once; `fastf jobs` follows it

### `fastf reindex`

Force a full rescan of every base and rewrite its .fastf-index.json cache

### `fastf reconcile`

Finish what moves, copies, deletes and creates left

- `--detach` — Start the reconcile and return at once; `fastf jobs` follows it
- `--list` — List what is unfinished — what fastf finishes, what waits for a base, what needs you — and change nothing
- `--resolve <PATH> <ACTION>` — Settle one item that needs you: `--resolve <PATH> <ACTION>`, where ACTION is keep-moved, take-old, put-back, discard or finish
- `--yes` — With `--resolve … discard`: discard without typing the word

### `fastf jobs`

Moves, copies, deletes and reconciles running now or lately

### `fastf jobs watch`

Follow a job until it ends — the newest running one, without an id

### `fastf jobs cancel`

Ask a job to stop — the newest running one, without an id

### `fastf log`

Show the log: every step of every move and reconcile, every warning

- `-n`, `--lines <LINES>` — How many events to show, newest last
- `-f`, `--follow` — Keep showing new events as they are written, until Ctrl-C

### `fastf messages`

Show the messages fastf said, in the app and here, from every session

- `-n`, `--lines <LINES>` — How many to show, newest last

### `fastf register`

Onboard an existing folder by writing its PROJECT_INFO.md (no folder is created)

- `--recursive` — Register every direct child of <path> that lacks a PROJECT_INFO.md
- `--dry-run` — Preview which folders would be registered, writing nothing. Only meaningful with --recursive (a single folder has nothing to preview)
- `-t`, `--template <TEMPLATE>` — Template slug to attach (enables --apply and --rename). Omit for a minimal record
- `--apply` — After registering, run apply-style fill-in of missing template folders/files (requires --template). Existing files are never overwritten
- `--rename` — Standardize the folder name by renaming on disk. With --template: renders the template's naming_pattern. Without --template: uses config.register_naming_pattern (default "{date}_{name}_{id}", where {name} is the sanitized current folder name). Confirms before moving unless --yes
- `--use-today` — Use today's date as the project's `created` timestamp (overrides the folder's filesystem time)
- `--created <YYYY-MM-DD>` — Explicit `created` date as YYYY-MM-DD (e.g. 2024-06-15)
- `-y`, `--yes` — Skip the confirmation prompt for --rename
- `--description <TEXT>` — One line saying what the project is, shown in every list (not with --recursive)
- `--name-date <today|created>` — Which date the new name carries, with --rename. `today` is the default. `created` is the date the record claims: the folder's own, or what --created or --use-today says. The register-name-date setting changes the default

### `fastf apply`

Re-apply a template to an existing folder, adding missing folders/files

- `--dry-run` — Preview what would be added without writing anything
- `-y`, `--yes` — Skip confirmation prompt

### `fastf tag`

Add, remove, list, or re-derive tags on a project

### `fastf tag add`

Add one or more tags to a project

### `fastf tag remove`

Remove one or more tags from a project

### `fastf tag list`

List tags on a project

### `fastf tag reauto`

Re-derive auto tags from the template's tag_from variables

### `fastf search`

Search projects by metadata fields and tags

- `--plain` — Print non-interactive list (auto-engages when stdout is not a TTY)
- `--json` — Print the matches as JSON — an array, one object per project

### `fastf show`

Everything fastf knows about one project

- `--json` — Print JSON instead of the summary

### `fastf desc`

Show or set a project's one-line description

- `--clear` — Remove the description

### `fastf note`

Append a dated note to a project

### `fastf note add`

Add a dated note — several lines are kept as one note

### `fastf todo`

A project's task list

### `fastf todo list`

Show the task list by phase: the open tasks, numbered, and how many are done

- `--open` — Only the open tasks, without the count of done ones
- `--all` — Every task, done ones too, in file order

### `fastf todo add`

Add an open task: one line, dated, with an owner or without

- `--phase <PHASE>` — Put it under this `###` phase label, opening one if there is none
- `--owner <NAME>` — Its owner (over a `@name` at the end of the text)
- `--mine` — Make the hat (`fastf hat`) its owner

### `fastf todo owner`

Show or set a task's owner

- `--none` — Remove the owner
- `--mine` — Make the hat (`fastf hat`) its owner

### `fastf todo done`

Tick a task off by its number

- `--undo` — Mark it open again instead

### `fastf todo edit`

Reword a task by its number — one line, ticked or not as it was

### `fastf todo remove`

Remove a task by its number

### `fastf hat`

Print or set the hat: the owner name for your own todos

- `--off` — Unset the hat

### `fastf desk`

List every project as one line, grouped by the owner of its next open todo

- `--as <NAME>` — Use this owner name as the hat for this run, instead of the configured one
- `--mine` — Only the projects whose next todo is yours (its owner is the hat)
- `--owner <NAME>` — Only the projects whose next todo has this owner
- `--no-owner` — Only the projects whose next todo has no owner
- `--no-open-todos` — Only the projects with no open todo
- `--quiet <DAYS>` — Only projects nothing has written in for this many days
- `--random` — One line, picked at random from what the other flags leave
- `--template <SLUG>` — Only projects made from this template
- `--tag <TAG>` — Only projects that have this tag
- `--base <BASE>` — Only projects in this base, by its label or its full path
- `--every-base` — Every base, the ones marked inactive in the app too
- `--order <ORDER>` — The order within a group: quiet (longest since anything was written first, the default), recent, name or id
- `--plain` — The plain list in the terminal, rather than the app
- `--json` — Print the desk as JSON: an array, one object per project

### `fastf peek`

The page to read first about one project, without opening its folder

### `fastf journal`

Every dated note across every project, newest first

- `-n`, `--limit <LIMIT>` — How many notes to show (default 30)
- `--since <DATE>` — Only notes written on or after this date (YYYY-MM-DD, or a prefix like 2026-05)
- `--template <SLUG>` — Only notes of projects made from this template
- `--tag <TAG>` — Only notes of projects that have this tag
- `--base <BASE>` — Only notes of projects in this base, by its label or its full path
- `--grep <TEXT>` — Only notes whose text contains this, case-insensitively
- `--until <DATE>` — Only notes written on or before this date; a prefix keeps all of it (2026-05 is the whole of May)
- `--kind <WORD>` — Only notes of this kind: the word a note starts with before a colon (lesson, decision, risk)
- `--todos <WHICH>` — Also the todos' events, by their dates: `done` for every todo ticked, `all` for the ones added too
- `--json` — Print the entries as JSON: an array, one object per entry, each with its `kind`

### `fastf notes`

Show a project's notes: the newest 30, or the ones a filter asks for

- `--since <DATE>` — Only notes written on or after this date (YYYY-MM-DD, or a prefix like 2026-05)
- `--until <DATE>` — Only notes written on or before this date; a prefix keeps all of it (2026-05 is the whole of May)
- `--grep <TEXT>` — Only notes whose text contains this, case-insensitively, on any of their lines
- `--kind <WORD>` — Only notes of this kind: the word a note starts with before a colon (lesson, decision, risk)
- `-n`, `--limit <LIMIT>` — How many of the newest notes to show (default 30)
- `--all` — Every note that matches, however many
- `--json` — Print the notes as JSON: an array, one object per note, oldest first

### `fastf completions`

Print a shell completion script to stdout

### `fastf paths`

Show where fastf keeps its data (config, templates, counters) and why

## The app

Every command of the guided app, by category, with its keys and where
they work. A command with no key is in the command palette.

### Navigate

- **Suspend** — `Ctrl-z` — give the terminal back to the shell, as Ctrl-Z does in any program — `fg` brings fastf back (everywhere)
- **Run** — `Enter` — the command, project or template under the cursor (command palette)
- **Next entry** — `↓`, `Ctrl-n` — down the palette's list (command palette)
- **Previous entry** — `↑`, `Ctrl-p` — up the palette's list (command palette)
- **Close the palette** — `Esc` — leave it, with the list exactly as it was (command palette)
- **Confirm** — `Enter` — take what is typed and act on it (a prompt)
- **New line** — `Alt-Enter` — break the line without saving the note (a prompt)
- **Cancel** — `Esc` — leave it, with nothing changed (a prompt)
- **Choose** — `Enter` — take the row under the cursor — or every row ticked (a picker)
- **Tick** — `Space` — put the row under the cursor in the set, or take it out (a picker)
- **Next row** — `↓` — down the picker's list (a picker)
- **Previous row** — `↑` — up the picker's list (a picker)
- **Cancel** — `Esc` — leave the picker, with nothing chosen (a picker)
- **Run the highlighted action** — `Enter` — the verb under the cursor — or press its own key (project actions, a base's actions)
- **Next pane** — `Tab` — move focus between the list and its pane — on the messages and log screen, turn the page (everywhere)
- **Previous pane** — `Shift-Tab` — move focus the other way (everywhere)
- **Down** — `↓`, `j` — next row, or scroll down (stops at the end) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Up** — `↑`, `k` — previous row, or scroll up (stops at the top) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Page down** — `PgDn` — a screenful down (stops at the end) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Page up** — `PgUp` — a screenful up (stops at the top) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Half a page down** — `Ctrl-d` — half a screenful down (stops at the end) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Half a page up** — `Ctrl-u` — half a screenful up (stops at the top) (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **First row** — `Home`, `g` — jump to the top (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Last row** — `End`, `G` — jump to the bottom (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, dialogs)
- **Back to the library** — palette — leave the desk or the templates tab for the projects you came from (desk, templates tab)
- **This base's actions** — `Enter` — everything there is to do with the base under the cursor, each with its key (bases)
- **Keep** — `Enter` — keep what was typed and write it to the project (editing in the detail pane)
- **Save the note** — `Ctrl-s` — write the note to the project (Enter is a new line here); emptied, the note is removed (editing in the detail pane)
- **Cancel** — `Esc` — leave the row as it was (editing in the detail pane)
- **Toggle the detail pane** — `i` — show or hide the detail pane (project list, detail pane, desk)
- **Back to the list** — `←`, `h` — put the cursor back on the list (project list, detail pane, desk, templates tab)
- **Into the pane** — `→`, `l` — put the cursor in the pane — the project's detail, or the template's (project list, detail pane, desk, templates tab)
- **Previous project** — `<` — show the project above in the pane, staying in the pane and in the same section (detail pane)
- **Next project** — `>` — show the project below in the pane, staying in the pane and in the same section (detail pane)
- **Toggle the explanation panel** — `i` — show or hide the panel that explains the highlighted part and shows what it would produce (template builder)
- **Interrupt** — `Ctrl-c` — cancel a running job, else close what is open, else leave at once (everywhere)
- **Quit** — `q` — leave fastf (project list, detail pane, desk, templates tab)
- **Back** — `Esc` — one step back: cancel a running job, leave the pane, clear the search, the filter, the marks — then quit (project list, detail pane, desk, templates tab)
- **Close** — `Esc`, `q` — close this dialog — one level at a time, nothing already answered is lost (project actions, bases, a base's actions, template builder, settings, template guide, dialogs)

### Search and filter

- **Keep the query** — `Enter` — leave the search bar with what is typed still filtering the list (search bar)
- **Clear, then leave** — `Esc` — the first Esc clears the query, the second leaves the bar (search bar)
- **Search** — `/` — type a query: words match a name, id, template or tag; tag:x template=y created>date match exactly (project list, detail pane, desk, templates tab)
- **Clear the search** — palette — show every project again; Esc does it too, as one of its steps back (project list, detail pane, desk, templates tab)
- **Sort: next order** — `s` — in turn: newest, oldest, name, id, template, base, size (project list, detail pane)
- **Sort: pick an order** — `S` — pick the order from a list (project list, detail pane)
- **Filter by this project's template** — `f` — show only projects made from the same template (project list, detail pane)
- **Filter by tag** — palette — show only the projects carrying one tag — the search bar's `tag:` in a list (project list, detail pane)
- **Only this group** — `f` — only the group the selected project is in: one owner, no owner, or no open todos. F or Esc shows every group again (desk)
- **Desk order: next** — `s` — in turn within each group: quiet (longest since anything was written first), recent, name, id (desk)
- **Desk order: pick one** — `S` — pick the order within each group from a list (desk)
- **Bases** — `b` — which bases the list shows — mark each active or not, show every base or the active ones, or one alone (project list, detail pane, desk)
- **Every base or the active ones** — `B` — switch the list between every base and only the bases marked active — remembered between runs (project list, detail pane, desk)
- **Clear the filters** — `F` — show every template's and every base's projects again (project list, detail pane, desk)
- **Mark active or inactive** — `Space` — tick or untick this base — the active view leaves the unticked ones out of the list (bases, a base's actions)
- **Show only this base** — `f` — the list shows this base alone, active or not — once more, every base in view again (bases, a base's actions)
- **Every base or the active ones** — `B` — switch the list between every base and only the bases marked active — remembered between runs (bases, a base's actions)
- **Add or remove bases** — palette — the list of bases in the settings, one folder per line (bases, a base's actions)
- **Filter the notes** — `/` — in a project's notes: type, and only the notes whose day or text holds it stay; Enter keeps the filter, Esc clears it (dialogs)

### Project

- **Project actions** — `a` — open the action menu for the selected project (project list, detail pane, desk)
- **Project actions** — `Enter` — the action menu — what Enter does on the list (project list, desk)
- **Edit** — `Enter` — act on what is under the cursor: edit the name, the description, a tag, a variable or a note, toggle a todo, show or hide the done ones, or add one (detail pane)
- **Edit the text** — `F2` — open the row under the cursor in place: reword a todo (Enter ticks it), a tag, a variable, a note, the description, the name; emptied, a todo, a tag, a note or the description is removed (detail pane)
- **Give the todo an owner** — `O` — the owner of the todo under the cursor: an owner the list already names, the hat, nobody, or a name you type (detail pane)
- **Add here** — `+` — one more of what the cursor is among: a todo, typed where it will land (in the cursor's phase) with the next line opening under it; a tag; a note (detail pane)
- **Rename folder** — `F2` — F2 edits wherever it is pressed: on the list, the folder's name (project list, desk)
- **Add a todo** — `+` — a todo for the project under the cursor, typed into its list in the pane (project list, desk)
- **Open project folder** — `o` — reveal it in the file manager (project list, detail pane, desk, project actions)
- **Open a terminal window** — `t` — a new terminal window in the project folder (project list, detail pane, desk, project actions)
- **Open a shell here** — `$` — your shell in the project folder, in this terminal: the app steps aside until you type exit (project list, detail pane, desk, project actions)
- **Start the agent in a window** — `x` — a new terminal window running the configured agent in the project folder, so the app stays up and the next one is the next agent (project list, detail pane, desk, project actions)
- **Start the agent here** — `X` — the configured agent in the project folder, in this terminal: the app steps aside until it exits, as it does for a note in the editor (project list, detail pane, desk, project actions)
- **Copy path** — `y` — put the project's folder path on the clipboard (project list, detail pane, desk, project actions)
- **Show path** — `p` — print the full path in the status line (project list, detail pane, desk, project actions)
- **Add a tag** — `A` — pick one the library already uses, or type a new one — on every marked project, if any (project list, detail pane, desk, project actions)
- **Remove tags** — `Ctrl-t` — tick the tags to take off this project, or off every marked one (project list, detail pane, desk, project actions)
- **Re-derive tags** — palette — recompute the template's automatic tags from the variables — for every mark, if any (project list, detail pane, desk, project actions)
- **New note** — `N` — write a note in your editor — the same note on every marked project, if any (project list, detail pane, desk, project actions)
- **Quick note** — `Ctrl-n` — type a note where you are (Alt-Enter for a new line) — on every mark, if any (project list, detail pane, desk, project actions)
- **Add a todo** — `+` — type one task onto this project's list, as the pane's add row does (project actions)
- **Add a phase** — `P` — name a new phase for this project's todos and type them under it; the phase is written with its first todo (project list, detail pane, desk, project actions)
- **Describe the project** — `d` — one line saying what it is — for whom, what for, where it stands — shown in every list; emptied, it is removed (project list, detail pane, desk, project actions)
- **Rename folder** — `r` — change the folder's name on disk (project list, detail pane, desk, project actions)
- **Move to another base** — `m` — move this project — or every marked one — into a different mounted base (project list, detail pane, desk, project actions)
- **Copy to a folder** — `C` — copy this project — or every marked one — to a folder outside your bases, keeping its ID (project list, detail pane, desk, project actions)
- **Unregister (keep files)** — `u` — forget the project; its files and notes stay in the folder — every marked one, if any (project list, detail pane, desk, project actions)
- **Delete folder permanently** — `D` — delete the project and everything inside it — every marked one, if any; it asks for the word delete (project list, detail pane, desk, project actions)
- **Show metadata** — `M` — the project's frontmatter and variables, read-only (project list, detail pane, desk, project actions)
- **Show notes** — `J` — every note ever added to this project (project list, detail pane, desk, project actions)
- **Mark / unmark** — `Space` — mark the selected project as a batch target; Space moves to the next row (project list, detail pane)
- **Mark all** — `*` — mark every project the current view shows (project list, detail pane)
- **Clear marks** — `-` — unmark every project (project list, detail pane)

### Library

- **Reload the library** — `F5`, `Ctrl-r` — read every base again (everywhere)
- **Reindex** — `R` — rescan every base from its folders and rebuild the caches (everywhere)
- **Pick a project at random** — `z` — put the cursor on a project picked at random from the rows shown (desk)
- **Mark to here** — `v` — mark every row between the last one you marked and the cursor (project list, detail pane)
- **Create new project** — `n` — pick a template, answer its questions, preview, create (project list, detail pane, desk)
- **Register existing folder** — `e` — adopt a folder fastf did not create — one, or every unregistered folder in a base (project list, detail pane, desk)
- **The desk** — `w` — every project as one line, grouped by the owner of its next open todo (you, an agent, a client, nobody, or no open todo), with how long since anything in it was written (project list, detail pane, desk, templates tab)
- **Unfinished work** — `!` — what fastf left unfinished — what it is finishing by itself, what waits for a base, and what needs you, each with what settles it (project list, detail pane, desk, templates tab)
- **Reconcile now** — palette — finish now what fastf can: interrupted moves and copies, old copies, deleted projects' folders — rather than wait for the app to start it (project list, detail pane, desk, templates tab)

### Templates

- **Apply a template to a folder** — `E` — fill in a folder's missing folders and files from a template — never overwrites (project list, detail pane, desk)
- **Templates** — `T` — the templates tab: every template, what it makes, and its verbs (project list, detail pane, desk, templates tab)
- **Show this template's projects** — `f` — filter the library by the selected template and go back to it (templates tab)
- **Edit this template** — `Enter`, `e`, `F2` — open the selected template in the builder (templates tab)
- **New template** — `n`, `+` — build a template from scratch: metadata, variables, folders, files (templates tab)
- **Template guide** — `H` — how templates work, and a walkthrough that builds your first one (templates tab, template builder)
- **Next page** — `→`, `l`, `Enter` — forward through the guide — and out of it at the last page (template guide)
- **Previous page** — `←`, `h` — back one page (template guide)
- **Template from a folder** — `I` — generate a template out of a folder that already has the shape you want (templates tab)
- **Delete this template** — `D` — delete the selected template and its bundled files — it asks first (templates tab)
- **Open** — `Enter` — open the highlighted section, or save or discard from the section list; edit the highlighted variable or file (template builder)
- **Edit** — `F2` — F2 edits wherever it is pressed: here, the highlighted part, variable or file (template builder)
- **Add** — `a`, `+` — a new variable or file at the end of the list (template builder)
- **Remove** — `d` — take the highlighted variable or file out of the template (template builder)
- **Move up** — `K` — ask for this variable earlier (template builder)
- **Move down** — `J` — ask for this variable later (template builder)
- **Save the template** — `s`, `Ctrl-s` — write it to the templates folder, from anywhere on the section list (template builder)

### Settings

- **Settings** — `,` — bases, workflow prompts, post-create actions, the ID counter, maintenance (project list, detail pane, desk, templates tab)
- **Filter the settings** — `/` — type to narrow this screen to the settings you are looking for (settings)
- **Edit the value** — `F2` — F2 edits wherever it is pressed: here, a value on its line; a yes/no or a choice is Enter's (settings)
- **Change / run** — `Enter` — flip a yes/no or cycle a choice where it stands, open a value on its line, or run the maintenance verb (settings)

### Help

- **Help** — `?`, `F1` — every key for where you are, and how to reach the rest (everywhere)
- **Messages and log** — `L` — what fastf said and what it did, from every session, newest first — the log has every step of every move (everywhere)
- **Command palette** — `c`, `:`, `Ctrl-p` — type to find any command, project or template (project list, detail pane, desk, templates tab, project actions, bases, a base's actions, template builder, settings, search bar, template guide, a prompt, a picker, dialogs)

## Settings

What `fastf config set <key> <value>` takes; `config.toml` holds the
same keys with `_` for `-`.

- `base-dir` — Directory where new projects are created (default: home directory)
- `bases` — Extra project folders to index, comma-separated (empty value clears the list)
- `editor` — Editor command for opening templates (default: $EDITOR)
- `terminal` — Terminal emulator to open when launched without one (default: $TERMINAL, else probe; "none" disables)
- `agent` — The agent `fastf agent` starts in a project's folder, as one shell line (default: none)
- `hat` — The owner name for your own todos; the desk lists them as yours (default: none; FASTF_HAT sets one for a shell)
- `theme` — The app's palette: auto, doom-one, rich, ansi or mono (default: auto — Doom One where the terminal draws 24-bit colour)
- `motion` — Whether the app moves: on or off (default: on; a palette with no colour is always off)
- `log-level` — How much the log keeps: trace, debug, info, warn, error or off (default: info)
- `default-template` — Slug of template to use without prompting (e.g. music-video)
- `date-format` — strftime format for the {date} token (default: %Y-%m-%d)
- `preview-lines` — Lines per file in dry-run preview (default: 8, 0 = none)
- `prompt-open-after-create` — Ask 'Open project folder?' after `fastf new` (default: true)
- `confirm-create` — Ask 'Create this project?' in `fastf new` (default: true)
- `recent-limit` — Default `fastf recent --limit` (default: 20)
- `register-naming-pattern` — Pattern for `fastf register --rename` w/o a template (default: "{date}_{name}_{id}")
- `register-name-date` — The date `fastf register --rename` writes in the new name: today or created (default: today)
- `on-name-collision` — What to do when the folder name is taken: suffix (add _2, _3…) or error (default: suffix)
- `post_create.git_init` — Run `git init` automatically (default: false)
- `post_create.reveal` — Open folder in file manager automatically (default: false)
- `post_create.open_in_editor` — Open folder in $EDITOR automatically (default: false)
- `post_create.print_path` — Print absolute path on stdout (default: false)
