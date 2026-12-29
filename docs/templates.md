# Template authoring guide

A template is a folder inside your templates directory. It holds a metadata manifest and a file tree that gets reproduced into every project built from it. You can author templates two ways: step by step in the TUI (`fastf template new`), or by editing the files directly. Both produce the same on-disk format.

## Anatomy of a template

```
templates/client-project/
├── template.yaml            # metadata: variables, naming, structure, globs
└── files/                   # the file spec, reproduced into every new project
    ├── BRIEF.md             # {client}, {project}, {date} are filled in
    ├── 02_Delivery/
    │   └── Delivery_Note_{client}.md
    └── assets/
        └── logo.png         # binary, copied exactly
```

Everything under `files/` is copied into each new project:

- File and folder names are interpolated. A file named `Delivery_Note_{client}.md` is renamed per project.
- UTF-8 text files up to 1 MiB have their `{tokens}` substituted.
- Binary and oversized files are copied byte for byte. A logo or a 200 MB delivery video works fine.

There is no per-file configuration. The directory is the spec, which also makes sharing trivial: a template is a folder, so copy the folder. Version it in git, send it to a teammate, or drop a gallery example from [`examples/templates/`](../examples/templates/) into your own templates directory.

Saving or deleting a template through fastf waits for any fastf operation
already running — including one in another terminal — so a template cannot be
edited or removed out from under a `fastf new` that is halfway through copying
it. Editing `template.yaml` in your own editor is outside that, as it should be:
the directory is yours.

## template.yaml

The manifest holds metadata only. The file spec lives in `files/`.

Keys fastf does not recognise are left alone. Saving a template from the app's builder rewrites the keys below and preserves anything else you put in the file, in place — so a manifest carrying notes for your own tooling survives being edited in fastf. (Comments are the exception: YAML comments are lost on any save, in any editor.)

```yaml
name: "Client Project"
slug: "client-project"
description: "Standard client engagement folder"
version: "1"

# Built-in tokens: {date} {YYYY} {MM} {DD} {id}
# Variable tokens: any {slug} defined below
naming_pattern: "{date}_{client}_{project}_{id}"

id:
  prefix: "ID"
  digits: 4           # ID0047

variables:
  - slug: client
    label: "Client name"
    type: text            # text | select
    required: true
    transform: title_underscore   # none | title_underscore | upper_underscore | lower_underscore

  - slug: project
    label: "Project title"
    type: text
    required: true
    transform: title_underscore

  - slug: tier
    label: "Engagement tier"
    type: select
    options: ["Standard", "Premium", "Internal"]
    default: "Standard"

structure:                 # empty dirs to guarantee (archive safe)
  - name: "00_Inbox"
  - name: "01_Working"
    children:              # nest with children, or write the path: "01_Working/drafts"
      - name: "drafts"
  - name: "02_Delivery"

# Optional globs, relative to files/:
verbatim: ["*.svg"]        # copy literally even if text, preserving literal {braces}
exclude: [".DS_Store", "*.tmp"]

# Optional auto tags:
tags: ["client-work"]      # every project from this template gets these
tag_from: ["tier"]         # derived from variable values: tier/Premium

# Optional per-template override of the global post_create config:
post_create:
  reveal: true
  git_init: false
```

Non-empty folders are implied by the paths of files in `files/`. Only truly empty directories need listing under `structure:`.

A dry run lists and previews exactly what a create will write, and nothing else: an excluded file appears nowhere, and a `verbatim` file is previewed with its `{braces}` intact — marked as verbatim — because that is what lands in the project. The preview and the copy make one decision per file, in one place, so they cannot disagree.

The template `slug` is one directory component and may contain only ASCII
letters, digits, `-`, and `_`. A `structure` entry nests either way: a `name`
with a `children` list under it, or a path such as `src/components` in the
name. The gallery templates use `children`; the builder writes one path per
line.

**The folder's name *is* the slug.** Every command addresses a template by the folder it lives in, so if you copy one (`cp -r templates/general templates/my-kit`) and forget to change `slug:` in the manifest, Fast Folder reads it as `my-kit` — the name that works — and `fastf template show` says the manifest disagrees. Saving that template through the builder rewrites `slug:` to match. A folder whose name is not a valid slug cannot be addressed by any command, so it is skipped with a warning naming its manifest and saying that the folder's name is the slug.

### What `naming_pattern` and `id:` may be

- `naming_pattern` is required and **may not start with `.`**. fastf finds
  projects by scanning for folders that hold a `PROJECT_INFO.md`, and it skips
  dot-prefixed folders (those are its own staging), so a pattern like `.{id}`
  would name projects fastf could never see again. The template is refused when
  you save it, not once per project.
- `id.prefix` is required. `fastf register` recovers a project's ID by finding
  `<prefix><digits>` in an existing folder name, and with no prefix that match
  is "any trailing digits" — `Album_2024` would register as ID 2024.
- `id.digits` must be between **1 and 12**. Twelve is the width of the highest
  ID the counter can reach, so every ID a template can produce fits the padding
  it asked for.

Whatever the pattern renders to also has to be a folder name fastf can find
again: not empty, not starting with `.`, and a single path component. A project
whose answers render to nothing (`--name=..`) is refused before any folder is
created, and the error names both the rendered value and the pattern that
produced it.

## Variables and transforms

Two variable types exist: `text` (free input) and `select` (pick from a list, with an optional default). Each variable can declare a transform:

| Transform | Input | Output |
|---|---|---|
| `none` | `Ariana Grande` | `Ariana Grande` |
| `title_underscore` | `ariana grande` | `Ariana_Grande` |
| `upper_underscore` | `ariana grande` | `ARIANA_GRANDE` |
| `lower_underscore` | `Ariana Grande` | `ariana_grande` |

fastf reshapes the answer once and then writes the reshaped value everywhere the answer goes:

- folder and file names;
- the text inside the template's files;
- the `variables:` in the project's `PROJECT_INFO.md`.

Characters a file name cannot hold are replaced with `_` in every answer, with or without a transform. So `Q3: plan/review?` is written as `Q3_ plan_review_`.

## Naming pattern tokens

| Token | Example |
|---|---|
| `{date}` | `2026-04-17` (respects the `date_format` setting) |
| `{YYYY}` `{MM}` `{DD}` | `2026` `04` `17` |
| `{id}` | `ID0047` — the project's number; on `fastf apply`, the target folder's own |
| `{anything_else}` | value of the matching variable |

`{id}` on `fastf apply` comes from the target's `PROJECT_INFO.md`, so applying a template to a project stamps that project's number. A folder fastf holds no metadata for has no number to give, and `apply` leaves the token as written rather than inventing one — it says so once when it happens, and `fastf register` is what gives a folder a number.

Three interpolation rules are worth knowing:

- A placeholder is filled wherever it stands, also right after a `{` of the file's own language, as in `fn main() { println!("{name}"); }`. A placeholder written doubled, such as `{{name}}`, is left exactly as written, because Mustache, Jinja and format strings use that form themselves.
- In file **content**, `__` sequences are preserved exactly, so Python's `__init__` and `__version__` survive.
- In folder and file **names**, an empty optional variable takes its leftover separator with it, so you never get a dangling `_` or `-`. This works across mixed separators: with `{user}_{artist}-{title}` and no artist you get `french-Seeping`, not `french_-Seeping`. Single separators are never touched, so a `{date}` keeps its hyphens.

Templates always use `/` as the path separator, on every platform. fastf translates to `\` on Windows at runtime. Path escape guards reject empty and dot components, `..`, absolute paths, and drive letters when a template loads, after tokens are interpolated, and again at the write boundary. That means a safe-looking declaration cannot escape through a variable or custom date format that renders as `..`.

Every folder and file name a template would create is also held to the rules Windows puts on a name, on every platform, because a base is often a drive Windows reads too: no `< > : " \ | ? *` or control character, no trailing dot or space, and no device name such as `CON`, `AUX` or `COM1`, with or without an extension (`aux.md`). The check runs on the name with its tokens filled in, so `COM{n}.txt` with `n` = `1` is caught too. A preview, a create and an apply all refuse such an entry by name before anything is written; rename it in the template. `exclude`d files are never written, so they are not asked.

## The guide

Press `H` on the templates tab or anywhere in the builder and Fast Folder
explains itself: seven pages on what a template is, the five parts of one, how
projects get their names, the questions to ask, folders and files (the starter
todos included) — and a walkthrough that builds a real template from nothing,
with the exact values to type. `←` and `→` turn the page, Enter goes forward, Esc closes it.
`↑` and `↓` scroll a page the window cuts off, and the foot of the box says "more below" until the end of that page.

Opened from inside the builder it lands on the page for the part under the
cursor, so it answers the question you actually have rather than starting at the
beginning.

It **offers itself once**, unasked, the first time the templates tab or the
builder comes up, whichever happens first, and never again on that machine. Esc
leaves you exactly where you were going. `fastf template new` and `fastf
template edit` bring up the tab and the builder together, and there the guide
waits underneath the builder: it appears when you leave the builder, whether by
Save or by Esc. The guide is also in the command palette, and the first-run
welcome points at it.

## The builder

`fastf template new`, `fastf template edit <slug>`, or `T` in the guided app —
the templates tab — and then `n` (new) or Enter (edit): all three open the same
builder, which is **one
list of the template's five parts** — metadata, the ID format, variables, the
folder structure, files — with Save and Discard under them. Each row shows what
that part currently holds, so the list is the summary. Enter opens a part;
Esc closes it and comes back. There is no order to follow and no step to get
past.

Beside the list is a panel that explains whatever the cursor is on, and shows
what this template would produce **right now**: the folder name a project made
from it would get, the next two IDs it would mint (one past the highest the
library holds), the questions it asks, the
tree its folders make, the files it writes. Open a part and the panel follows
the field you are editing. It is on by default; `i` hides it and the choice is
remembered, and a window too narrow for both keeps the list and falls back to
the one-line hint under it.

The line under the list is where a refusal and a warning go — the naming-pattern
mistakes below, and anything Save would not accept. `s` saves from anywhere on
the list, and Enter on the Save row does the same.

The Save row also counts whatever is still worth a look — a template with no
name, a pattern that ignores its own variables, a template that declares nothing
at all. **None of it stops a save**: each one is a template that loads and saves
perfectly well, and they are listed because they are almost never what was
meant.

Nothing throws work away. Esc inside a part returns to the list with that part
unchanged, not with the template gone, and nothing is written until Save. Save
says `Cannot save:` and the reason when the template is not yet one fastf could
load, and stays where it is — including when the refusal comes from the write
itself, so a slug that turns out to be taken or a data directory locked by
another fastf leaves every answer on screen. Leaving a template you have
changed asks first, whether you press Esc, `q` or Ctrl-C; a builder you have
typed nothing into just closes.

A new template may not take a slug some template already answers to, and
neither may a rename; both are refused with the slug named.

- **Metadata** and **ID** are forms; every rule is checked on the field that
  broke it. On a *new* template the slug follows the name until you type one of
  your own; on an existing template it does not, because the slug is the
  template's folder on disk and Save renames that folder to match it.
- The **naming pattern** is checked as you type it and again on the list. A
  `{token}` no variable answers is named before it can reach a folder name, and
  so is a variable the pattern never uses — the mistake that makes every
  project from a template share one folder name. The Metadata row is marked
  `⚠` while either is true. Neither stops a save: both are legal templates,
  they are just almost never what was meant.
- **Variables** is a list: `a` adds, Enter edits, `d` removes, `K`/`J` move one
  up or down. A `select` variable's options are one comma-separated line.
- **Structure** is a text area — one folder path per line, `/` to nest — with
  the tree it makes drawn beside it as you type. `Ctrl-S` keeps it, Esc
  abandons it, `Ctrl-K` drops the line under the cursor.
- **Files** is a list of the same shape. Editing one gives you the path on top
  and the contents underneath (Tab moves between them, `Ctrl-S` keeps), with the
  `{tokens}` this template understands above the text and the ones the text
  actually uses named as you type — which is what catches `{clientname}` typed
  for a variable called `client_name`. Leave the contents empty and you have
  declared a marker file such as `.gitkeep`.

A template may declare **no files at all**. Two gallery templates
(`photography`, `video-production`) are structure-only: they scaffold a shoot's
folders and leave the documents to you. A template with no `files/` directory is
legal and creates exactly the folders it declares.

## Generating a template from a real folder

Point fastf at an existing project and get a ready-to-edit template:

```bash
fastf template from-folder ./my-project my-template
fastf template from-folder ./delivery-kit client-kit --bundle-assets
```

From the guided app it is `T` then `I`: a form for the source folder, the slug and the two decisions, and then a preview of the scan — the folders, the files, and every asset with its size and the total — before anything is written. Text files become editable template files. With `--bundle-assets`, binary and large files are copied into the template byte for byte (fastf confirms the total size first). The project's own `PROJECT_INFO.md` is skipped, since fastf owns that file. A folder or file whose name Windows cannot open (see above) stops the scan with its name, in the preview and the run alike; rename it or move it out of the folder first.

## Reserved filename

`PROJECT_INFO.md` at the project root is reserved. fastf generates it on every `fastf new` and `fastf register`, and templates that try to declare their own root-level file with that name have the entry silently stripped. `PROJECT_INFO.unregistered.md`, the record of an unregistered project, is reserved the same way. A nested `docs/PROJECT_INFO.md` is fine. If you want a custom notes file in your template, pick another name such as `NOTES.md`.

## Starter todos

A template can hand every new project the task list its workflow always starts with:

```yaml
todo:
  - tasks:
      - "read the brief for {title}"
  - phase: "Main Edit"
    tasks:
      - "cut the first minute"
      - "colour grade"
  - phase: "Other"
```

Each block is a phase. A block with no `phase` writes its tasks bare, which the list keeps above its first label; a block with no `tasks` writes the label alone, which is how you hand out an empty `### Other` for whatever comes up. Tasks are interpolated like everything else, so `{title}` and `{id}` resolve. A task may end in `@owner`, for example `"scaffold the crate @claude"`, and every project made from the template then starts with that owner on that todo. A starter todo carries no `added:` stamp, since the project's `created` is its date.

That produces, in the new project's `PROJECT_INFO.md`:

```markdown
## Todo

- [ ] read the brief for Lullaby

### Main Edit
- [ ] cut the first minute
- [ ] colour grade

### Other
```

A task is one line and may not be empty; a template that breaks either rule is refused when it is saved rather than when a project is created from it. Leave `todo:` out and a new project starts with no `## Todo` at all, exactly as before — the list appears on the first `fastf todo add` or the first todo added in the app.

## Post-create actions

Configure globally in `config.toml` or override per template with a `post_create:` block. All fields default to off:

```toml
[post_create]
git_init = true
reveal = false
open_in_editor = false   # opens config.editor (or $EDITOR) with the project folder
print_path = false       # prints the absolute path, useful for pipelines: $(fastf new ...)
commands = []            # shell commands, run inside the project folder
```

A template-level `post_create:` replaces the global block entirely. Commands run synchronously through the system shell, so only use templates you trust. A command, like the editor, is found where your own shell finds it, `~/.local/bin` included, even when fastf was opened from the app menu ([cli.md](cli.md), *Programs you name*).

### How a command finds the project

Every program fastf starts for a project — `git init`, your editor, and each of
these commands — runs with the project folder as its **working directory** and
with `FASTF_PROJECT_PATH` set to the project's absolute path. So in a new
command, write `.` or `"$FASTF_PROJECT_PATH"` (`"%FASTF_PROJECT_PATH%"` on
Windows):

```toml
commands = [
  "npm install",                          # . is already the project
  "tar czf ../backup.tgz .",
  "echo \"$FASTF_PROJECT_PATH\" | xclip",
]
```

On Windows the path is the ordinary one (`C:\Projects\…`, not the
`\\?\C:\…` form fastf uses itself), so `cmd` can enter it; only a path longer
than 258 characters, or one with no ordinary form, is handed in that long form.

`{path}` still works and needs no migration. It is **not** replaced with the
path: it expands to a quoted reference to that same variable, so the folder's
name never becomes part of the command's source text. That matters because a
folder name can legally contain `;`, `&`, `$`, `(`, `)` and a backtick, and a
project called `Live; rm -rf ~` would otherwise be two commands rather than one
argument. A `{path}` you have already quoted yourself (`code "{path}"`) is
replaced as a unit, so it does not end up double-quoted.
