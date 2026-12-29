# CLAUDE.md — `src/tui/`

Every interactive terminal surface. The guided app is how the tool is used day
to day, so its polish is the product's polish: the list draws before a single
folder has been walked, cancel is always possible, typed input is never thrown
away by a later validation failure, and a network-share stall is never a frozen
screen. The root `CLAUDE.md` has the layering rule and the module list,
`src/core/CLAUDE.md` the engine, `tests/CLAUDE.md` the suites.

# The look

A command centre, not a demo. **Muted and cool, minimal and sophisticated,
robust as a rock.** The rules, in the order they matter:

- The text colour carries the content (the terminal's own, or the painted
  palette's, never a decoration). Slate grey recedes. One
  steel-blue accent says what has focus. Green, amber and red appear only where
  they *mean* success, a warning, a failure — never as decoration. In `rich`
  every colour is desaturated; in ANSI the same roles map to the plain
  sixteen, used sparingly. No magenta, no rainbow tags — in those two.
- **The default is Doom One** (`Theme::doom_one`), the maintainer's choice:
  Doom Emacs's palette as it is, magenta and all, on its own painted
  background. The roles and the restraint are the same — one accent for focus,
  the meaning colours only where they mean something — but the colours are
  Doom's, so do not "mute" them. It is the one palette with a **canvas**:
  `view::view` draws, then `paint_canvas` gives every cell still on the
  terminal's own background or text colour the theme's, in one pass, so a
  `Clear` or a gap can never leave a hole. A dialog blanks its box with
  `view::clear`, which lays the theme's `surface` (Doom's `bg-alt`) under it
  (`tests/layering.rs`, `a_dialog_blanks_its_box_through_view_clear`). The command
  line's inline prompts paint no background: they are rows in the shell.
- Bold is rare — the app's name, the selected row — so it keeps its weight.
- Glyphs are few and each has one job (`▸` the cursor, `✓` a mark, `●` a tag,
  `⚠` a warning, `⌕` search). No decorative symbols in titles or counters.
- Whitespace and alignment do the structuring: three spaces between facts on
  a line, right-aligned figures, plain-word panel titles.
- Every state is visible and quiet: loading (`(from index)` and a spinner, a
  dialog that says `reading…` the moment its key is pressed), empty (one
  sentence saying what to do, inside the box), an error (one line, or a
  dialog when it has more to say), disabled (dimmed, with the reason on the
  key — `Move` with one base says which base is missing, `o` and `t` without
  a display say so).
- Columns are measured from their content, never fixed: a title can never run
  into its description. A count reads `1 base`. A confirmation is sized to its
  question and names every folder it is about.
- Depth is in what it can do, not in what it shows at once. A screen shows what
  is needed to act; the palette and help hold the rest.

**The theme is a pure function of an `Env`** (`theme::choose`): `FASTF_THEME`,
then `NO_COLOR`/`TERM=dumb`, then the config's `theme`, then what the terminal
announces (`COLORTERM`, a truecolor `TERM`/`TERM_PROGRAM`, Windows Terminal),
which picks Doom One, else ANSI. On Windows a host that announces no emulator
gets the ASCII alphabet; `FASTF_ASCII=0` forces Unicode. **`Env::VARIABLES` is
every variable `Env::read` asks about**, held to it by
`the_reader_asks_for_exactly_the_variables_it_names`: a test clears that list,
and the suites' spawned fastf is started without it (`tests/CLAUDE.md`). A theme set on the settings screen lands through
`Effect::Retheme` → `Msg::Themed`, so `update` reads no environment.

**Glyphs come from `Glyphs`**, so the ASCII alphabet holds: **no string under
`src/tui/` spells a glyph the theme owns or an arrow key**
(`no_glyph_the_theme_owns_is_written_into_the_prose` reads the source; test code
and four named exceptions aside — the alphabets, the tree, `Key::label`, and the
lines the runtime prints to a terminal it hands over). A function with no theme in
reach is handed the `Glyphs` (`Job::progress_line`, `background::step_of`,
the worker's session lines, the forms' arrow hints). **A busy label is the words
alone** (`App.busy`, `background.starting`, `JobKind::busy`): what shows it adds
`g.ellipsis`. Box drawing is no glyph in the alphabet as it is chosen: the legacy
console has it in its own code page, as it has ratatui's borders. Only an
explicit `FASTF_ASCII=1` sets `Glyphs::plain_box`, and then every bordered box
(`Theme::block`) and the header's `│` (`Glyphs::bar`) are drawn in `+`, `-` and
`|`; a new box starts from `app.theme.block(..)`, never `Block::default()`. **A key
label is drawn in the alphabet too**: `Key::label_in(g)` spells an arrow as the
word on the key (`Right`, `Up/Down`) where the terminal has no arrow to draw, and
the hint bar, the movement pair, the help and the guide's key line all ask it;
`Key::label` is the Unicode form, for tests and prose-free places. **No command's
title or description carries a theme glyph**
(`no_command_spells_a_glyph_the_theme_owns`), the rule `guide.rs` keeps for its
prose, because the help, the palette and the action menu draw them under
whichever alphabet the terminal has. Success
wears the theme's tick through `App::good`, because `runtime::run_action` runs on
a worker with no theme; the spinner is `Glyphs::spin(elapsed_ms)`; the progress
bar is `view::modals::bar`, drawn from `Glyphs::bar_full`/`bar_empty` rather than
ratatui's `Gauge`, and a `total` of zero draws an empty track.

Look at every screen you build with the screenshot tool
(`tests/tui_pty/screenshot.rs`) before you write its snapshot.

# The guided app

`tui::run(Entry)` is the door: `fastf` (`Entry::Menu`), `fastf recent`
(`Entry::Recent`, its flags as a `Preset` chip), `fastf search`
(`Entry::Search`) and `fastf desk` (`Entry::Desk`, its flags as the desk's
group, order and hat). `require_tty` runs **before** the screen is taken, so a
terminal nobody is holding is never switched to the alternate screen.

## The shape: model, message, effect, view

`app::update(&mut App, Msg) -> Vec<Effect>` is the one state transition and
**performs no I/O** (`tests/layering.rs` reads `src/tui/app/` for it, and for
where the focus moves and what prints): everything it wants done is an
`Effect` (`effect.rs`) that `runtime` carries out, and
`view::view(&App, &mut Frame)` takes the app by shared reference. So
`tests/tui_update/` drives the state machine with no terminal, `tests/tui_snapshots.rs` renders any state a test can build, and a slow
filesystem can never reach the key handler.

The viewport is the app's: `LibraryState.offset` is kept by `clamp_viewport`
(every list stops at its ends and the window moves by the minimum —
`widgets::nav`), and each frame builds a `TableState` from it, since one kept in
the view would need `&mut App`.

## The runtime owns the screen

`runtime` takes raw mode, the alternate screen and bracketed paste **on
stderr**, so `fastf > log` still opens the app and stdout keeps choosing output
format. `Runtime::init` calls `tty::mark_interactive_surface` and installs a
screen-restoring panic hook for the **main thread only**; `spawn_worker` turns a
worker's panic into a warning rather than tearing down a live session.

**A frame is one write.** The backend is a `BufWriter` over stderr, because
ratatui queues a write per changed cell and on Windows each write is a round
trip through the console host — 45 ms first frames and 117 ms fade frames in
Windows Terminal, under 1 ms and 7 ms buffered. `Terminal::draw` and `execute!`
flush, so nothing is left waiting.

**Two modules take the terminal** (`tests/layering.rs`): `runtime/` the
alternate screen, `inline.rs` a few rows at the cursor for a command-line prompt.
A third owner would be two unsynchronised writers on one tty. `Suspended` has two
variants, both because the *terminal* is needed: `Note` (the `$EDITOR` flow) and
`PostCreate` (`git init`, the editor, a template's commands).

**Never ask the terminal where its cursor is, and never call `Terminal::clear`**
(`clippy.toml`): a pty under test, and some real terminals, never answer. Nor
`Viewport::Inline`. `inline` reserves its rows by printing newlines and repaints
as *move up n, draw*, colouring with SGR from the theme's own `Style`
(`inline::paint_span`), so `NO_COLOR` and ANSI behave as in the app.

**The terminal is always given back.** A second external signal (`kill -INT`
twice, SIGHUP) exits from the handler, where nothing of ratatui may run:
`restore_on_signal`, registered with `interrupt::set_restore`, writes the undo
escapes with raw system calls and restores the terminal settings
`tty::remember_cooked_mode` captured before raw mode. `inline.rs` registers its
own, and its own panic hook. Ctrl-Z is `Suspend`: the input thread pauses, the
screen is released, `SIGTSTP` is raised, and `fg` retakes the screen and sends a
`Resize`, because the window may have changed.

**Pasted text goes into a field, never to the keys.** A run of printable keys
faster than a hand types becomes one `Msg::Paste` (`collect_burst`), for
terminals without bracketed paste; `on_paste` gives a line field the first line
(saying how many it dropped), a text area every line, and the dashboard only a
status line. An edit open in the pane is a field like any other: its line takes
the first line, a note every line, and nothing lands while its write is pending.

**The app never takes the mouse**, because a terminal that reports the mouse takes
every drag too, and selecting text would need a modifier nobody finds.
`take_screen` enables no mouse mode; with none requested, kitty, Konsole, VTE,
WezTerm, Alacritty and Windows Terminal send the wheel on the alternate screen as
arrow keys, which the app already answers. No tracking mode reports only the
wheel, and `DECSET 1007` is not written — no new escape writes for one terminal.
`mouse` is a retired key, and `tests/tui_pty/app.rs` asserts that no tracking mode
is ever enabled, whatever an older `config.toml` says.

**The loop.** The input thread polls at 50 ms for two seconds after a key, then
once a second. The main loop blocks in `recv_timeout`, drains a burst and draws
once. **A tick is due at a moment** (`Runtime.next_tick`), so a stream of messages
cannot starve the spinner exactly when there is most to wait for.
`App::tick_interval` says how soon — five a second for a spinner or countdown,
twenty only while a fade can be seen — and `App::needs_tick` whether at all; with
nothing moving the wake is `IDLE_WAKE`, a look at `interrupt::is_set` and
`Runtime::watch_detail`. Each tick diffs `SizeScanner::cells_for` and hands the
app only the news. `the_faster_wake_ends_with_the_pulse` holds the promise that
idle costs nothing.

**The clock is stamped on every message**: `Runtime::dispatch` sets
`App.elapsed_ms` before `update` sees any message, because a clock advanced only
by ticks is stale whenever nothing moves, and a message stamped with it would
expire in the past.

**A thread that dies says so.** `spawn_worker` catches panics, and the input
thread and the detail reader — loops that outlive their requests — report in their
own shapes, because the runtime holds its own `Sender` and a dead input thread
would otherwise leave a live-looking frame that answers nothing. `InputEnd`
reports "the terminal stopped answering", never "stop() was called". The input
thread starts **before** the screen is taken, so a spawn failure cannot strand
`SCREEN_OWNED` and an error on an alternate screen.

**Where work runs.** Discovery (a worker per base), the header's summary,
on-demand metadata and every `operations::*` call run on `spawn_worker` threads
with `WORKER_STACK` (walk depth is in `src/core/CLAUDE.md`). The detail pane has
one latest-wins worker, the debounce for a held arrow. Reveal, terminal and
clipboard spawns run on workers too — `reveal_folder` waits on `.status()` and
`wl-copy` can hang. The size scanner's `request`/`forget` only take a mutex, so
they run inline.

**Ctrl-C is a key**, not SIGINT, in raw mode: it closes a dialog, else quits with
`Exit::Interrupted`, and `tui::run` then calls `interrupt::raise()` so `main`
prints `aborted.` and exits 130 as a signal would. An external SIGINT is seen on
the idle wake. **`diag` goes through the channel** as `Msg::Diag`, because a
worker's `eprintln!` would land mid-frame on the alternate screen.

**`session.rs`** keeps eleven things in `state.toml` beside `config.toml`: the
sort, whether the pane is open, the selected row's id, `guide_seen`,
`explain_open`, the bases' view — `bases_view` and `inactive_bases` — and the
desk's: the `tab` the app was quit on when it was the desk, `desk_group`,
`desk_order` and `desk_seen_at`, stamped at capture by a run that had the
desk on screen (`App.desk_visited`), since `update` reads no clock. It is
read before the first frame and written after the screen is given back, and the
bases' view also the moment it changes (`Effect::SaveSession`, on the main
thread, so an earlier save can never land after a later one). The remembered
row is applied once on the first discovery — a reload is not a restart.
`fastf recent` and `search` own their order and take the pane's state and the
bases' view.

**`run_action` refuses while one is already running**, and `on_action_done` drops
an answer whose `ActionId` is not the one in flight, or a second action would
erase the first's outcome. The registry's `not_busy` guards the keys; this guards
the screens whose rows are not commands.

## The command line's own prompts

`prompt.rs` is the contract — the `require_tty` guard, `Ok(None)` for cancelled —
over `inline.rs`'s drawing. **Every prompt goes through it**, so Esc cancels all
of them or none: one written straight against `inline` is how Esc comes to back
out of some questions and be swallowed by others. **Ctrl-C at a prompt stops the
command** (`tui_pty`, `ctrl_c_at_a_command_line_question_aborts_with_130`): raw
mode sends no signal, so `Inline::key` raises the interrupt flag and returns the
interrupted error itself, and `main` says `aborted.` and exits 130. Without it
Ctrl-C is typed into the field. **Every "you cancelled" is
`prompt::report_cancelled`**, one sentence — `Cancelled — <what did not
happen>.` — because a bare `Aborted.` says neither what was cancelled nor what
state the project is in. **The template, base and project pickers exist once
each** (`pickers.rs`), so their labels, their clamping and their "nothing to
pick" refusals cannot differ between two commands. `pickers::pick_project` is the ambiguity picker
`open`/`copy`/`path`/`term` share, never the app; `vars` holds the variable
prompts a scripted `fastf new` falls back to. The picker is **not filterable**:
the query already narrowed the list, and it should be answered in a keystroke or
two; Esc and `q` cancel. Every prompt leaves **one line of transcript** — the
question and its answer, or `cancelled` — so a run's history shows what was asked.
The session ring (`frame.rs`) holds three entries per process for the header;
anything durable belongs in the journal.

## Layout

**Geometry lives in `layout.rs`**, read by `update` and `view` alike, so a cursor
never leaves the drawn window: `actions_box`, `pick_box`, `help_box`,
`message_box`, `sized_dialog`, `settings_rows`, `templates_panes`,
`panel_fits_width`. Three helpers replace spellings that panic or wrap, and may not
be written out by hand again:

- `fit_between(wanted, min, max)` — `Ord::clamp` asserts `min <= max`, and a `max`
  computed from a window somebody can drag may be the smaller; the room wins.
- `percent_of(whole, share)` — `width * 76 / 100` overflows a `u16` above 862
  columns: a panic in debug, a wrap in release.
- `box_at_row(body, row, wanted, min)` — an editor opening over its row slides up
  when there is no room below.

**A dialog is measured at the width it is drawn at**
(`view::modals::question_size`), with the screen as the only ceiling, because a
destructive confirmation must never hide part of what it is about.

**A scroll counts drawn rows, and `update` clamps it**: `view::modals::message_rows`
for the wrapped views (as `command::help_line_count` does for help) and
`view::modals::preview_max_scroll`, from `flow_rect`, for the flow preview.
Clamped only at draw time, a scroll runs past the end and the dialog seems frozen.

`layout::panel_fits_width` settles whether a panel is coming before a dialog is
sized, because the panel changes the height the dialog wants. The templates tab
draws in `Regions.body` and places its pane by the library's rule
(`layout::templates_panes`, `place_shared` with its list's own claim,
`App::templates_needs`, and a 38 % share), so `App::template_rows`,
`studio_scroll_max` and the view measure one box, and its doors lead the bar the
same way (`App::placement_here`).

**The app draws from 40×12** (`MIN_WIDTH`, `MIN_HEIGHT`), and every band keeps
what matters as the room goes, through `view::fit_spans` (a cut that keeps each
span's style) and `view::first_that_fits` (candidates, most complete first):
the header gives up the highest ID, then the base count, never the tabs; its
second line lets an attention warning win and drops "this session" first; the
search bar drops the sort, then "(from index)", then the filters, never the
count or the marks; the status line is fitted; a name wider than the table is cut
with the ellipsis (`name_col`), never by the border. A sized dialog under 72
columns takes the window but a column each side. Key lines a dialog writes go
through `builder::key_line`, cut at whole pairs with the way out before the
extras; the action menu drops its description column under `DESCRIPTION_MIN`;
the first-run prose wraps and the box is its height. The too-small screen is
centred, unboxed, and says which side is short and by how much. The frame sweep
(`every_state_draws_at_every_size`) holds all of it from 40×12 up for the states
built by hand, and `tests/tui_update/walk.rs` for the states random keys reach.

**The pane goes where the room is** (`layout::place`, one pure function of the
body and `TableNeeds`): **beside** the table when the names fit whole with
`PANE_BESIDE_MIN` next to them; **below** it, full width, when the body holds
`TABLE_BELOW_MIN` + `PANE_BELOW_MIN` rows — the table as tall as its projects, up
to its share; otherwise **over** it, `Regions.detail` being the body itself, drawn
instead of the table while the pane has the focus. No width is asked of the
terminal for it: a fixed minimum never shows the pane to a library of long
names. `place` takes no focus: the pane's width is what its rows wrap to, and a
focus that changed it would re-wrap them under the cursor. The app asks three
questions of it: `pane_live` (switched on, and a library with a project in it —
the pane arrives with the first project instead of moving when the names land),
`detail_visible` (drawn this frame) and `pane_behind_list` (over, the list
focused). The content is read whenever the pane is live, so going into a pane
drawn over the list is instant. `i` shows or hides, literally: a pane on screen
is closed (beside, below) or left (over); one not on screen is opened, and gone
into when it would be over.

## One registry

**Every command is declared once, in `command::table`** — title, description, contexts,
default keys, category, palette and hint visibility — and the keymap (`lookup`),
the palette (`palette_entries`), help (`help_lines`), the hint bar (`hints`) and
every dialog's key line read it, so none can drift. `tests/tui_commands.rs` holds
the invariants: one key means one thing per context (global bindings count
everywhere), every id is declared once, every bound command is in its context's
help.

Dialogs are contexts too, and their handlers end in `lookup_and_run`: a key the
dialog does not consume is whatever the registry binds there, which is how `?` and
a verb's own letter work inside the action menu. `Close` (Esc, `q`) is one command
for every dialog, one level at a time; `Quit` and `Back` are the dashboard's. A
text widget's own keys (Ctrl-S in a text area, Tab in a form) are the one
exception, and its key line names them.

**Enter acts, F2 edits, `+` adds, on every surface** — a promise the maintainer
asked for in so many words, and `f2_means_edit_and_plus_means_add_wherever_they_are_bound`
holds it: F2 is bound on the list (`ListRename`), the pane (`PaneEditText`), the
templates tab (a key of `StudioEdit`), the builder (`BuilderEditText`) and the
settings (`SettingsEditText`), and every command it reaches says it edits; `+` on
the list (`ListAddTodo`), the pane (`PaneAdd`), the tab (a key of `StudioNew`) and
the builder (a key of `BuilderAdd`). Where there is nothing to type F2 is hidden,
never a second Enter on a verb (`builder_text_row`, `settings_text_row`). They
are separate ids where a surface's bar has room for them and another's does
not, since a command's hint is one flag.

**A sentence that names a key reads it from here** (`command::key_of`,
`command::NO_TEMPLATES`), so no prompt or empty state outlives a rebinding. A verb
with no key of its own shows `Enter` in the action menu, since Enter runs the row.

An `Availability` is a function of the app: `Disabled(reason)` is listed dimmed
and its key shows the reason; `Hidden` is not bound at all (Move with no other
base, Clear-filter with no filter). **A command may be palette-only**
(`palette = true` with no keys — `BackToLibrary`, `ReautoTags`, the tag filter),
so the help never lists a key that is not there.

**Keys named nowhere else in this file**: `<`/`>` in the pane walk the projects
without leaving it (`PanePreviousProject`/`PaneNextProject`, `[Detail]` only), the
cursor landing in the section it left (`App.pane_seek`, `pane::first_in_section`)
once the next project's rows are there, with no pulse, since a walk is not a
change — not `[`/`]`, which need AltGr on several European layouts; `R` reindexes from anywhere (`Reindex`);
`C` copies to a folder outside the bases (`CopyTo`) and `p` shows the full path
(`ShowPath`), both action-menu verbs; `i` toggles the detail pane on the lists
(`ToggleDetail`) and the explanation panel in the builder (`BuilderExplain`); `*`
marks every row in view (`MarkAll`) and `-` clears the marks (`MarkNone`); `P`
adds a phase (`AddPhase`) from the list, the pane or the action menu.

**Each fact is stated once**, because one count in three formats reads as three
facts: the search bar reports the list (counts, the `(from index)` spinner, sort,
filters, marks), the hint bar advertises keys, and the status line says what a
batch verb would act on. `MarkToggle` is `hint = true, palette = true` for that
reason. The hint bar orders by category — this context's verbs first, then `?
help` and `c commands`, which are the same everywhere and what a narrow window can
afford to lose. **The doors lead**: where the pane takes the list's place, the one
of the two out of sight is a key away with nothing on screen to say so, so
`→ details` (from the list) or `← list` (from the pane) comes first and no width
cuts it. The list's bottom border carries the hidden pane's figures — its notes,
its todos done — for the same reason (`view::projects::peek`), and nothing for a
project with neither.

## Every key line is read, and the field goes first

**No key line spells an arrow by hand.** `command::movement_pair(ctx)` reads the
arrow labels from whatever binds them in that context and carries the surface's
verb (*choose* an action, *move* through picks, *scroll* text). It is prepended
only where `Context::hints_movement()` says — the dialogs, and the search bar,
whose arrows move the list under the text — never on the dashboard, where a
highlighted row and a scrollbar already say it.
`tests/layering.rs::no_key_line_is_written_by_hand` scans the source: nothing
under `src/tui/view/` writes an arrow as a key, and `view/dashboard.rs` writes no
key label; a widget's in-frame key line keeps its literals.

**The hint bar spells nothing.** `Context::Prompt` (a one-line prompt, a quick
note, the first-run question) and `Context::Pick` exist so those keys are
declared, and `Availability` hides the rest (`PromptNewline` outside a note,
`PickToggle` outside a multi-pick). **A key line is cut at a whole pair, the way
out before the extras** (`view::builder::key_line`), because half an entry
advertises a key that is not one. **A bar never states one verb twice**: where
Enter already edits a pane row, F2's `edit` is left off (it says it on a todo,
where Enter ticks).

**In a text-entry context everything printable is text**, and only a key a field
cannot hold reaches the registry. The caret's chords are `LineEdit::CLAIMED`, and
`command::keys_in(ctx, command)` takes them back out of what the context
advertises, so a rename prompt shows `F1 help`, never `? help`. `Ctrl-p` opens the
palette from the search bar while `c` types a `c`; inside the palette `Ctrl-p` is
the previous entry, because the opener is declared over every context except
`Palette`. Esc leaves every context (`every_context_has_help_and_a_way_out` checks
the key, not the id), and the search bar is a rung of its ladder: an empty bar
closes, a non-empty one clears and stays. The search bar is on `SCROLLERS`; its
`Ctrl-u` is the field's kill-to-start, so `keys_in` keeps `HalfUp` off its help and
`ClearSearch` needs no key. `on_search_key` is the field, the registry, then the
field again.

The palette's `#` prefix is shown on its own blank row while the query is empty —
never on the hint bar, where every pair is a command. Keys are normalised into
`Key` by the input thread (Ctrl and Alt flags, shift folded in, Ctrl-letters
lower-cased), which drops `KeyEventKind::Release` — Windows sends one per press.

## The movement grammar, and the horizontal axis

**One movement grammar over every list.** The arrows, pages, halves and ends are
declared over one context list, `SCROLLERS`, because narrower lists drift apart;
`every_list_binds_the_whole_movement_grammar` requires a context that binds one of
the eight to bind all eight. **An arrow and its vim letter are one key**
(`an_arrow_and_its_vim_letter_are_bound_together`), except in a text-entry
context: the palette binds `↓` and cannot bind `j`. **`g`/`G` are the first and
last row everywhere**; the templates tab's verbs are `I` (from a folder) and `H`
(the guide — shorter than `Ctrl-g` in a fixed-width hint bar).

**The horizontal axis is focus, and never runs anything**: `→`/`l` into the pane,
`←`/`h` back to the list, because an arrow that executes cannot be leaned on to
look around, and Enter in the pane means *edit this row*. `FocusList` and
`FocusDetail` are declared over `PANED` and dispatch on `screen`; each is
**hidden, not a no-op**, where it has nowhere to go (`pane_has_focus`,
`pane_can_take_focus`). The axis never quits — leaving a tab is Esc's ladder and
`T` — and `the_horizontal_axis_only_moves_focus_or_turns_a_page` holds it. **The
pane is a rung of that ladder**, on every tab: `Back` takes the focus to the list
right after cancelling a job, because a ladder that ran out under a focused pane
quit the app — leaving the pane the way every dialog is left closed fastf. Two
surfaces own their left and right: a **field** (`LineEdit`, `TextArea`, a `Form`
choice) for its caret or option, and the guide, a **reader**, whose
`Context::Guide` declares `GuideNext`/`GuidePrevious`; forward off the last page
leaves the guide.

**Ctrl-C is a command** (`CommandId::Interrupt`) so it is in the help, but
`on_key` dispatches it directly: it must work inside a text field and under a
modal that consumes every key, and no availability may swallow it.

## Modals and the palette

`ModalStack`: Esc pops one; a picker's answer is data (`Then`), not a closure, so
`update` stays inspectable. The palette ranks a title hit above a description hit,
Enter dispatches exactly the `CommandId` a key would, and `#`/`@` restricts it to
projects.

**Every quit goes through `App::quit`** — `q`, the palette entry, the too-small
guard — so each asks what Esc would ask before a worked-on template is lost. The
too-small guard cannot draw the dialog, so it asks in words
(`view::render_too_small` reads the top modal): a second `q` there is an answer
given with the question in view, never one given blind.
`close_top` owns the question, `quit` who must ask it, and
`ConfirmThen::DiscardTemplate` carries `then_quit` so the answer finishes the quit.

**A dialog carries its targets and never re-reads the selection at submit.**
Every dialog a project verb opens holds the paths it was opened about
(`actions::Targets`, taken by `App::targets_now`: the marks in view or the
selection, and whether that was a batch) — rename, delete, unregister, move,
copy, both tag pickers, the quick note, the todo and phase prompts, and
`App.editor_note_for` while `$EDITOR` has the terminal — because a discovery
underneath can take a marked row out of the list or move the cursor.
`App::still_here` resolves them in the current snapshot: the verb runs over
what is left of them, and with none left it is a refusal, never a neighbour.

**A worker's answer names its question.** `Builder::pending` carries the slug a
template read was for, as `on_template_loaded` and `TemplateViewLoaded` check
theirs, so a slow read never lands as another template's contents. A
read-only dialog's read is numbered (`App::open_reading`, `App.view_request`)
and `Msg::ViewLoaded` carries the number back: the title is no name for the
question, since two projects may share an id and so a title.

## Discovery, patches and generations

The first frame's counts come from `library::index_summary`, labelled `(from
index)`, while discovery runs on workers; a pty test asserts one `discover` and
zero `scan_base` over a fresh index.

**No base waits on another** — the acceptance a pty test holds with one base
stalled (`a_stalled_base_holds_up_neither_the_rows_nor_the_quit`): the other
base's rows within a second of the first frame, the silent one named, `q`
out at once. **Discovery is a base at a time** (`runtime::discover_by_base`):
`Msg::DiscoveryPlanned` names the bases as configured
(`Config::base_candidates`), a worker per base sends `Msg::DiscoveredBase`
twice — its index's rows, then the folders' — and `Msg::DiscoverySettled`
comes once each has answered or `PROBE_TIMEOUT` has passed, naming the ones not
heard from at all. `LibraryState` keeps each base's rows (`by_base`, by the
configured path) and the snapshot is their union, so marks, metadata and the
cursor stay by path as bases land. **A base's rows are taken from any
discovery** — a mount that comes back answers for the discovery that asked it
— unless the last plan does not name the base or a later discovery's rows are
in (`install_base`). `settle` drops a silent base's rows, since every size and
read of them would block, and puts it in `LibraryState.silent`, which the
header names `unresponsive`. **A base whose worker is still out gets no
second one** (`runtime::Claim`), so F5 on a dead mount parks no more threads.
A patch or a removal is made in `by_base` too, or the next base to answer
would put the old row back. `Msg::Discovered` installs a whole library at once
— the fixtures' and the tests' shape; `rows_arrived` and `discovery_over` are
what both paths run.

**The summary is three parts** (`SummaryPart`, `Msg::SummaryPart`), each sent
as it is read by one worker (`runtime::read_summary`): `Local` — templates and
prefs, the data dir only, so the templates tab never waits on a base; `Bases` —
every base asked at once under one deadline (canonical form, probe, index), a
silent one `Unresponsive`; `Attention`, over the bases that answered. Each part
keeps the number of the read it came from (`App.summary_seen`) and an older one
never replaces a newer. Until `Bases` lands, `Summary.probing` holds and
`Summary::bases_known` is `None`: the header says `probing bases…`, and nothing
offers a base. The header's dim chip counts `finishing` (auto) and then
`waiting` (`Attention::waiting_work`, a silent base itself not counted — it is
named among the bases).

**A content mutation patches its row; only a structural change reloads.**
`ListChange::Patched { project, stale }` replaces the row, drops the `stale` size
snapshots and lets `recompute` re-test the query; `Removed { path }` drops it;
`Reload` discovers again; `DetailOnly { path }` re-reads only the pane (notes and
todos live nowhere else). Adding a tag must never re-read every
`PROJECT_INFO.md`, and the pty suite traces that it does not.

**The pane reads the file, and keeps reading it**, because a cache only in-app
verbs invalidate lies after an outside edit. Each `ProjectDetail` carries a
`Stamp` — metadata mtime and length, folder mtime — taken **before** the read, so
a racing write is caught next time. `Effect::RefreshDetail { path, stamp }` stats
on the worker and reads only when the disk disagrees; `selection_effects` asks on
each visit to a cached row, `Reload` (F5) asks for the selected one, and
`Runtime::watch_detail` asks once a second (`WATCH_EVERY`). `DetailWorker` serves
`wanted` before `check`, latest wins on both. A `Msg::Detail` that disagrees with
its row patches the row and pushes `Effect::RefreshCache`
(`library::refresh_cache`: lock-free, atomic, disposable — last writer wins, as a
hand edit already allows).

`LibraryState.generation`/`inflight`: a discovery is installed only if its
generation is the one in flight; a patch or removal meanwhile sets `dirty`, and
the landing answer triggers one more discovery. Selection survives a re-filter, a
re-sort and a reload by **path**.

**A batch item's effects are the app's**: `on_job_item_done` returns
`apply_change`'s effects with the next item's `Run`. `App::discover` sets
`inflight` before returning its effect, so a dropped `Reload` would leave every
later patch merely `dirty` and the list frozen for the session; the helpers in
`tests/tui_update/harness.rs` find the `Effect::Run` among the effects for that
reason.

## The table

**The folder name is never cut**; a row is eaten from the right.
`view::projects::choose_columns` adds optional columns while the widest name
still fits, in the order they are missed — size, date, base, template, tags — and
**stops at the first that does not fit**, so a narrow later column never jumps a
wider earlier one. Widths come from the rows, never the sizes, so a landing size
cannot reflow the table; the size cell is `rows::SIZE_CELL`, right-aligned, header
included.

**The base is promoted above the date when the rows the filter keeps span more
than one base** — a question about the list, not the configuration. The
*claim* is another question: `LibraryState.widths`, `many_bases` and
`base_width` are measured in `recompute` over the **whole library in view**
(a base the bases' view leaves out claims nothing), so
`App::table_min_width` can claim the base column before long names take its
room, and so a claim that shrank as a query was typed cannot move the pane on
every keystroke; the view's `choose_columns` still measures the rows in the
list.

**Width is display columns, never bytes or characters** (`Проекты` is seven
columns and fourteen bytes): `view::fit`, `view::pad`, and
`widgets::input::visible_window` for a caret. **Every column is measured**, tags
included (`tag_cell_width`, and no column when no visible row has a tag), because
a remainder column cuts a tag mid-word into a different tag. **One column of right
gutter is always reserved**, or a right-aligned size touches the border and the
scrollbar lands on its digits; reserving it only with a scrollbar would reflow
widths as rows arrive.

**Nothing blocks on a size.** A cell shows `scanning…` first; `util::size_scan`
has two workers, and `request` **replaces** the queue with what is on screen,
selected row first. Snapshots last the session, and `forget` takes a mutation's
`stale`. Quitting waits at most `DROP_WAIT` (200 ms) for the workers and leaves
one blocked inside a dead mount behind (`SizeScanner::drop`): joining it held
the quit for as long as the mount did. **Bases are probed, never `is_dir`-ed**
(every one at once under one deadline), because `is_dir()` on a dead SMB mount
blocks for the OS timeout.

## Search, sorting, filtering

`app::search::Query` splits the bar: what `core::query` parses with an operator is
`structured` and evaluated by `core::query::evaluate` exactly as `fastf search`
would; bare words are `free`. Rows answer `tag:`, `template=` and `created>` from a
`Metadata` synthesised by `row_meta`; a template-variable predicate emits
`LoadMeta` for the rows that lack it. Relevance sorts while there are bare words,
unless `s` chose an order. A malformed query is named while it is typed
(`core::query::diagnose`).

**Fuzzy is deliberately not very fuzzy** (`fuzzy.rs`, `library::match_fields`),
because a subsequence over every field joined together says yes to almost
anything: a word matches **inside one field**, **substring first**, and a fuzzy
hit counts only when its span is at most the word's length plus a third. Substring
hits outscore fuzzy ones; `Fuzzy::match_all` also ranks the palette and pickers.

**Every one-way order runs both ways**: `Sort { order, reversed }` rather than
more `Order` variants, and `Order::reversible()` keeps `newest`/`oldest` from
offering a reversed twin. **The tie-break (the date) does not reverse**, or groups
of equals would shuffle. `s` cycles the orders; a direction is the picker's to
choose. `Sort::from_label` reads labels with and without a direction.

**The tag filter writes `tag:x` into the search bar** (`Then::TagFilter`,
palette-only) instead of adding a filter field, so it clears with the same Esc
rung and the bar keeps saying what filters the list.

## The single-project actions, marks and batches

The verbs on a project are native modals (`app/actions.rs`: `ActionsState`,
`TextPrompt`, `Confirm`, `MultiPick`). The registry binds `Enter`/`a` to the
action menu, `A`/`Ctrl-T` to add/remove tags, `N`/`Ctrl-N` to the editor and
inline notes, `r m u D` to rename/move/unregister/delete, and `M`/`J` to the
read-only metadata and notes views. Menu rows come from the registry in display
order (`action_entries`), and one that cannot run is dimmed with its reason.
Prompt texts and validators live in `validators.rs`.

**Every verb but rename batches over the marks**, with `jobs::JobKind` carrying
the answer asked once (the tag, the note, the base). Delete asks for the word
`delete` and names every folder; a mismatch keeps the text and says
`validators::DELETE_MISMATCH`, "type delete to confirm — nothing deleted". The
quick note is a text area (Enter saves, Alt-Enter breaks a line).

**`command::batch_target` is what a batching verb is available on.** Marks are
kept by path and survive a filter, so `targets()` intersects them with the view,
and an empty intersection must say so rather than do nothing. It is **not** part of
`needs_selection`: `o`, `t` and `y` act on the cursor's row only.

**A mark is the retry list**: an item that succeeds loses its mark as its outcome
lands (`take_inflight`), so a failed batch leaves exactly the rows to retry.
**`v` marks from the last mark to the cursor**, in **view order**;
`LibraryState.last_mark` is the row Space last acted on (mark or unmark), kept by
path and dropped when the row leaves; with no anchor the key is `Disabled` with a
sentence saying what to press first.

A finished verb patches its row by the **path it had** (`ListChange::Patched`
carries `was`) before the id, because `copy-to` can put one id in two bases.

**A move, a copy, a delete and a reconcile are jobs** (`core::jobs`), processes
of their own the app starts (`Effect::StartJob` → `Msg::JobStarted`) and follows
but does not own (`app::background`). The runtime reads `jobs/` on a worker
(`Runtime::watch_jobs`: five times a second while `Background::watching`, once
a second otherwise, one read at a time) and hands `Msg::Jobs` to `update`. The
dialog follows one job (`Background.following`) and draws its
`state.progress`; **Esc hides it** (`Back`'s first rung while it is up) and the
header's chip keeps saying what runs; **Ctrl-C asks the job to stop**
(`Effect::CancelJob` writes its `cancel` file) or, past `Progress.committed`,
logs `jobs::too_late`; **`q` quits and leaves the job running** — `Runtime`
cancels nothing on the way out. A job that ends is reported once
(`on_jobs`/`report_job`): this session's always, and on the first read any that
ended unseen while no app was open; its summary on the status line, its
warnings or failures in a dialog, a delete's rows dropped by path and anything
else a `Reload`, marks cleared for the items that went through, and
`Effect::MarkSeen`. `not_busy` dims every mutating verb while a live job
`holds_lock` — the change would only wait — and browsing goes on. The in-app
batch runner (`app/jobs.rs`) is for the quick verbs only: tag, note, unregister.
`MoveOutcome::staged` and `copied` still tell the command line whether a move
renamed or copied.

**A move, a delete and a rename first ask what uses their folders**
(`app::in_use`; `core::holders`): `ask_what_uses` emits
`Effect::CheckInUse`, numbered like a read-only dialog's read, and the
runtime answers on a worker with `Msg::InUse`, whose number must match — an
older answer is dropped. **What the dialog names is resolved before the
question**, so a project gone from the library is the usual refusal and no
question is asked. A move and a delete put the progress dialog up at once
(`background.starting`), so Esc hides it and Ctrl-C sets
`cancel_when_started`; the answer clears `starting`, gives `hidden` back as
the question found it (a job hidden before is not drawn over the picker) and
takes that flag, so a Ctrl-C during the question starts nothing and cancels
no later job. **A rename puts no dialog up**, so it touches neither `hidden`
nor `cancel_when_started`: both belong to any job started while it is asked
about. One question at a time: a second is refused while one is out, and
any while a job is starting, each refusal naming which. **Ctrl-C on the
picker closes it** (`close_top`, before `interrupt` looks at any job), since
the job a dialog follows is not what the question is about.
Nothing in use starts the job (`StartJob { force: false }`) or the rename;
otherwise a wide `Pick` (`Then::InUse`) offers anyway, the others (a batch
with free projects; never a rename) and cancel, and hides anyway when a use
is physical. **Its cursor rests on Cancel** (`PickState::resting_on`), the
command line's default no, and a change of its query puts it back there
while Cancel matches, so neither one Enter nor keys typed into its filter by
mistake go past a use; a filter that matches nothing closes it as Cancel
does. Esc goes through `close_top`, which says nothing was moved. The
runtime asks every platform the same, so `update` behaves the same
everywhere; off Linux the answer is always empty.

**The dialog draws one row per step** (`view::modals::progress_lines`) from
`Progress.steps` and `Progress.finished`: done steps ticked with what they
counted, the current one with its count, bar and entry, the rest dim — or the
current step alone when the window is too short, or the job plans none (a
reconcile, which names its item instead). A copy's bar measures bytes and says
them after it; every other step's bar measures its count. Its last line reads
Esc and Ctrl-C from the registry and says the job goes on if fastf closes.

The `$EDITOR` note suspends into `Suspended::Note` and the CLI's own
`cli::note::note_from_editor`. The metadata view loads through `loaders.rs`
as lines; **the notes view (`Modal::Notes`, `NotesView`) holds the notes, not
their lines** (`Msg::NotesLoaded`), so its filter keeps or drops a note whole.
It opens scrolled to `usize::MAX`, the end at whatever size it is drawn, and
`scroll_top_modal` clamps a scroll before moving it, or the first Up from the
end would only bring it back under the limit. While its filter line is open
its context is `Prompt` (Enter keeps, Esc clears); `/` is `NotesFilter`,
declared over `Modal` and hidden under any other dialog; `close_top` clears a
kept filter before it closes. It matches the day and the text with
`body::filter::text_contains`, the CLI's `--grep`. **The message log**
(`App.log`) keeps every status line and `diag` warning this session, stamped by
`App.clock` (the wall clock in the runtime, a fixed string in fixtures), with a
count of the warnings that arrived under a dialog. Each also lands in
`App.outbox`, which `Runtime::keep_messages` drains after every `update` onto
`messages.log` on a worker — `update` writes nothing. **`L` is the activity
screen** (`Modal::Activity`): the messages of every session and the log, a page
each — a journal page after the messages (see **The desk**) and a jobs page
between them, one line a job with a cursor, Enter opening that job's own log
(`Effect::LoadJobLog`) — newest first. Its messages, jobs and journal show
their times at `App.utc_offset`, seconds east of UTC that the runtime hands in
once at start (`util::time::local_offset_seconds`) and a fixture leaves at
zero: `update` reads no environment, so the app never asks the system's zone,
and a session that crosses a daylight-saving change keeps the offset it
started with. It goes up
with this session's messages at once
(`Effect::LoadActivity` reads the files), and `Runtime::watch_activity` reads
them again once a second while it is open. Tab turns the page — it is the
`FocusNext` key, the screen's "next pane" — and the page on show wears the
cursor glyph, so mono can tell which.

## The flows that build something

Create (`n`), apply (`E`) and register (`e`) are one shape in `app/wizard.rs`:
**a form, then a preview, then Enter** — one `Modal::Flow(Flow)` with a `Step`.

**Every question is on screen at once** (`widgets/form.rs`: Tab and the arrows
move, `←`/`→` change a choice, Space opens a fuzzy picker over its options through
`Then::FormField`, Enter submits, Esc abandons), because prompts in sequence hide
earlier answers and a late rejection loses all of them.

**A refusal names its field.** What `update` can check without I/O — a required
variable — it checks first (`Flow::missing_required`); the rest the preview worker
refuses with `loaders::PreviewRefusal { field, error }`, and `Form::fail` puts the
message on that field with the text intact.

**The preview is built by the code that commits**: `Effect::Preview(Request)` and
`Action::{Create,Apply,Register}` take the same `Request`. A preview's ID is
advisory — `operations::create` re-plans under the lock, since reusing a previewed
ID is how duplicates are minted. `confirm_create = false` sets
`Flow::auto_commit`: the plan is still built, so every refusal still applies. Esc
at the preview goes back to the answers.

**Post-create runs on the main screen** (`Suspended::PostCreate` through
`ActionOutcome::follow_up`), because `git init`, the editor and a template's
commands want a terminal. `ActionOutcome::select` then selects the new project by
path once `Msg::Discovered` contains it.

Register differs only in which questions apply: the scope field hides the three
that `RegisterFlags::validate` refuses for bulk registration.
`cli::register::{plan_rename, recursive_targets, recursive_id_note,
recursive_summary}` are the print-free halves both surfaces preview from.

## Three tabs

`App.screen` is `Screen::{Library, Desk, Templates}`, switched with `T` (the
templates, and back to the library) and `w` (the desk, and back), both through
`App::show_screen`. **Templates are a tab, not a dialog**, because a tab keeps
its place; `Studio` is state on the `App`. The tabs share every band but the
middle one, and each owns its search: the library's is the query grammar, which
the desk reads too, the templates tab's a plain substring over slug and name
(`Studio::rows`), because fuzzy over tens of rows says yes to nearly all of
them; switching clears it. `Context::Templates` carries the tab's verbs;
`LISTS` is the screens that list projects — the library and the desk — so `n`
means one thing per hint bar. `f` filters the library by the selected template
**and goes back to it**.

The tab lists real templates **alphabetically by display name** — a stable order,
so creating a project never moves a row — then orphan slugs (named by projects,
held by no folder), dimmed and never opened on. `TemplatesState::rebuild` builds
the list, counts and orphans both, and `App::refresh_templates` hands it over; the
header counts `TemplateCard::on_disk`. `Studio::install` keeps the selection by
slug **only once a real template has been listed**, since discovery lands before
the summary and would park the cursor on `(registered)`. A template action reports
**`ListChange::SummaryOnly`**, re-reading no base, and the landing summary
refreshes the tab with its selection kept.

## The desk

**The desk is the library grouped by who each project's next open todo is
assigned to**
(`app/desk.rs`, `app/desk_tab.rs`, `view/desk.rs`), never a second library: its
cards are `library.row(i)` for the rows in view — the bases' view, the query,
the template and base filters all apply — each with the record the pane's
cache holds for it (`App.details`), grouped by `core::desk::group` under the
hat `App::hat()` names (`hat_override` for a run, else `Prefs.hat`). A row
with no record yet is a dim card under a `reading` heading (`DeskRow::Card {
read: false }`); a group shown alone lists none of them, since an unread
project is in no group. **The desk's cursor drives the library's selection**
(`desk_moved` → `library.select_path`), so the pane, the action menu and every
verb read the desk's row with no second notion of "selected"; `verb_targets`
answers the cursor's row alone there, because the marks are the library's and
the desk shows none. `Context::Desk` is the desk's list; its pane is
`Context::Detail`, the library's pane, with `pane_edit` and `pane_add` taking
the desk as the library (`Screen::lists_projects`). `table_needs` answers
`desk_needs` there — the id and the name as the table measures them over the
library in view (the name asked for up to `app::desk::NAME_MAX`, and drawn up to
half the row or that, so one very long folder name sets no column for every row), the next todo's minimum, the age and
the active cell — so one
`layout::regions` places the desk's pane as it places the table's.
`app::desk::row_fixed` is the one sum the request and `view::desk` both use.
**In a window narrower than the request the name gives way, not the todo**
(`view::desk::name_and_todo`): a folder name wider than the list otherwise
pushes the next todo, the age and the warning past the border. The card pads
its cells by display width (`view::pad`), as the table does: `format!`'s
`{:<w$}` counts characters, and a name of CJK or an emoji put every column
after it right by the difference.

**Every record is read once, on a worker per base, and checked afterwards.**
`desk_read_effects` asks `Effect::LoadDetails` for the rows the cache lacks
and `DeskState.pending` does not hold (a second discovery of the same rows
asks for nothing again), grouped by base so a slow base holds up only its own
cards, in chunks of 32 (`Msg::Details`), each landing through `on_detail` as
the pane's own read does; and once, `Effect::LoadWorking` — one
`holders::working_in_all` pass. While the desk or the journal page is on
screen (`App::desk_watching`), `Runtime::watch_desk` carries out
`App::desk_refresh_effects` every `DESK_WATCH_EVERY`: `Effect::CheckDetails`
stats every cached record and reads only those whose stamp moved, and
`LoadWorking` again. A `ListChange::DetailOnly` with the pane off re-reads the
card rather than dropping it. The record cache is pruned to the library's
size plus `DETAIL_CACHE` (`prune_details`), rows a reload took away first. The
desk's `quiet_since` is the newer of the record's `touched` and the size
walk's newest file, so `Msg::Sizes` rebuilds the desk too.

**The desk's own keys** are `f` (`DeskGroupOnly`: the cursor's group alone, which
`F` and the Esc ladder take off with the library's filters), `s`/`S`
(`DeskOrder`/`DeskOrderPick`, `Then::DeskOrder`) and `z` (`DeskRandom`, seeded
by `elapsed_ms` and a press count, so a test can set it). The rows are
`DeskRow::{Heading, Card}`; the cursor walks cards only (`DeskState::step`),
and `clamp_viewport` keeps a group's heading with its first card.

**The card under the cursor is held** (`DeskState.held`, a `Held` with the
card as it was drawn): `rebuild` groups and orders that project by the drawn
card and shows the record's card on its row, and while a `Patched` verb has
taken the record away for a re-read it draws the held card as read, never
under `reading`. A card under `reading` is not held; its record lands, it
goes to its group with the cursor following it by path, and the hold is
taken then. The hold is let go — the card goes where its record places it —
when the cursor leaves the card (**every move comes through `desk_moved`**,
whose `release_if_left` rebuilds only when the held card was displaced: step,
page, first and last, `z`, `<`/`>` from the pane, the palette's jump through
`desk_jump_to`), when the hat, the order or the group shown alone differs
from what the rows were placed under (checked in `rebuild` itself), in
`reordered` (`s`, `S`, `f`, `F`, the template and base filters, the bases'
view), on a query change, on F5 (`release_desk_hold`) and on entering the
tab (`show_screen`). A focus change between the list and the pane is not a
release. A rename re-keys the row and the hold to the new path
(`DeskState::renamed`, from `apply_change`) before the rebuild; a project
that left the rows lets the hold go and the cursor lands on the card at or
after its row. **Every rebuild keeps the cursor's screen line**: `offset` is
set to `selected - line` before `clamp_viewport` applies its own rules, so a
card that moves around the cursor's, or a release that re-sorts, never moves
the line being read. `core::desk` knows nothing of this; `fastf desk` prints
no hold. The bar reports `placed/in_view`, `reading n`, the order
and the group (`view::desk::report`); the view draws `active` from the
holders and `⚠` for a todo assigned to an owner in a project quiet for
`STUCK_AFTER_DAYS` with nobody working — facts, never a status. The ages are read from
`App.now`, a clock the runtime sets and a fixture pins, beside `App.clock`.

**`L`'s journal page** (`ActivityPage::Journal`, `App::journal_rows`) is built
from the same records, in `update`, with no read of its own: every dated note
and every todo's `done:` and `added:` event across the library's rows in
view — the desk's rows, so the bases' view, the query and the filters apply,
since the cache holds a record of anything else only where somebody opened
it; `reading…` while one of them has none — newest first, with a rule at
`desk_seen_at` — opening `L` asks `desk_read_effects`
for what the cache lacks, and `after_records_changed` refreshes the page as
records land.

## The builder

Enter or `e` on the tab opens it, with the template's details read on a worker
(`loaders::template_view`, rendering `cli::template::describe`, the lines
`template show` prints). The tab's verbs are `n`, Enter, `I` and `D`.

**The builder is a list of a template's five parts, not a sequence of steps**
(`app::studio` holds the scratch `Template` and the open section; `update`'s
side of it is `app/builder.rs`, and the tab's `app/templates_tab.rs`), and every row
summarises what its part holds. Nothing is written until Save, which answers
`Cannot save:` in `Template::validate`'s words rather than writing something that
will not load.

**The builder stays up until the write has landed** (`Builder::saving`), so a
refusal from under the lock — an occupied slug, a held lock, a full disk — lands
on the list with every answer intact; `on_action_done` pops only on success, like
the `Settings` and `Onboarding` arms. While saving it ignores Esc and `q`,
because a sent write cannot be cancelled and its refusal needs the list to land
on; **Ctrl-C still closes it**, since the write can wait thirty seconds on the
data lock and the interrupt key is the one way out.

**Leaving asks only when something would be lost**: `is_dirty` compares against
`Builder::original` whole, so an undone typo is not "worked on". Esc, `q` and
Ctrl-C all reach `close_top`'s `ConfirmThen::DiscardTemplate`.

**A new template may not land on an occupied slug**; `operations::save_template`
is the authority (see `src/core/CLAUDE.md`), and the app asks the in-memory cards
first so the refusal lands on the list. **On an edit the slug stops following the
name**: `metadata_form` marks an existing slug `touched`, so `suggest_slug` never
retypes it and fixing a title never renames the directory.

**The naming pattern is checked where it is written** (`studio::pattern_warning`):
a `{token}` no variable answers, and a declared variable the pattern never uses,
both load and save fine and then name every project wrongly. The Metadata row
wears `⚠`, the footer says which, and the form's hint updates as you type
(`sync_metadata_form`); neither refuses a save.

**The footer says what the highlighted row is for**, and `s` saves from the
section list — the one face with nothing to type into, like `a`, `d`, `K` and `J`
on its inner lists (`command::builder_list_closed`). `fastf template new` and
`template edit <slug>` open the app at `Entry::Studio`, so the command line and
`T` share one editor.

**Structure** is a `widgets::text_area::TextArea`, one folder per line with the
tree redrawn beside it; Enter is a newline, so **Ctrl-S commits**. **Files** is a
path line over a text area, listing the `{tokens}` the template understands and
naming the ones the text uses as it is typed; an empty body is a `.gitkeep` marker.
**`widgets/text_area.rs` is ours** because `tui-textarea` pins an older ratatui
that does not resolve against ours. Like `LineEdit`, its cursor is a char index on
both axes, and its viewport is a `Cell`, because `view` holds `&App` and a scroll
re-derived every frame jumps.

## The panel, the guide, and where the words live

**`guide.rs` is to explanations what `command` is to keys**: the builder's
panel, the seven-page guide and the coach all read it, so each explanation exists
once. It is pure — no I/O, clock or `Config` — and takes only the scratch
`Template`, so `update` can call it. It holds itself to two rules: **no key is
spelled in prose** (`{key:BuilderSave}` resolves through `command::key_of`;
`every_key_placeholder_names_a_command`), and **no character the theme owns a
glyph for is written into prose**, which has no theme to ask for an ASCII spelling
(`no_glyph_the_theme_owns_is_written_into_the_prose`, which also holds every
string under `src/tui/` to it; the live tree asks `Glyphs::is_ascii()`). An em
dash is punctuation, not a glyph.

**The panel explains; the footer refuses and warns**, because the footer is a
fixed row a warning cannot be pushed off. So `pattern_warning` is in the footer
alone, and the panel shows the sample folder name it is about. **The panel never
repeats the editor beside it**: from the section list it shows the live half
(sample name, the next two IDs, the tree, the files); with a section open it is
`explain_section`, prose only.

**`studio::sample_folder_name` is pure and not "now"**: a `naming::RenderContext`
literal dated 31 January, the day `{YYYY}`, `{MM}` and `{DD}` are visibly
different numbers, so `update` and snapshots can both call it.

**The guide offers itself once, through one flag**: `Session::guide_seen`, set in
`open_guide` by every route, so whoever found it is never offered it and nobody
sees it twice. It opens on top of whatever asked, so Esc goes back there. **The
coach advises and never refuses**: `guide::gaps` counts what is worth a look for
the Save row, while `Template::validate` and `operations::save_template` keep the
authority.

**Every suite that drives the templates tab starts past the offer** —
`Sandbox::guide_seen()` in the pty tests, `App.guide_seen` in
`tui::testing::fixture` — so a test about the editor is about one thing.
`tui::testing::guide_fixture` and
`flows::the_guide_offers_itself_once_and_leaves_the_editor_underneath` meet the
offer on purpose.

## Motion that guides the eye, and only where it answers a question

**`src/tui/motion.rs` is pure** — no clock, environment or I/O, and every function
takes the milliseconds it reasons about — so `update` starts a pulse and a test
asserts the frame it makes at a chosen millisecond.

**A pulse is a background**, because every cell sets its own foreground, which
would override a row's. **It fades rather than flashes**, because a background
snapping on and off looks like a broken terminal: on an RGB palette
(`ThemeKind::is_rgb` — doom-one, rich) `motion::wash` eases (`ease_out`, `mix`)
from `pulse` toward `Theme.ground` over `PULSE_MS`. The sixteen
ANSI colours have no ramp, so there the wash holds for `ANSI_HOLD` and lets go;
mono never moves. One `wash` serves the table's rows, the pane's rows and the
status line.

**Focus eases between rest states**: `motion::border_style`/`title_style` take
`focus_moved_at` and ease the gaining pane `border → border_focus` and
`dim → accent` over `FOCUS_MS`, and the losing pane back (`eased`), so there is no
end step to snap through. `App::set_focus` is the one mover
(`tests/layering.rs`), so every change stamps `focus_moved_at`; `view::projects::title_style` and `border_style` read it
for the table, the pane and both templates-tab panes. Dialogs keep
`Theme::border`.

**A message arrives, and goes**: `Status.shown_at` (an `Option`, so a
`Status::default()` in a test does not read as arriving) drives
`motion::arriving_style`'s wash for `ARRIVE_MS`, and `expiring_style` dims the last
`FADE_MS`.

**Find my row**: `App::reordered` recomputes and pulses the selected row for
every reorder someone asked for — `s`, `S`, `f`, `F`, `B`, a base ticked or
shown alone in the bases panel, the tag filter — and is
deliberately not in `after_rows_changed`, which discovery, sizes and every search
keystroke run through.

**What moves, in full**: a row a verb changed (by path in the table, by index in
the pane — hence `Pulses<K>`); a size cell whose number *changed*; the selected
row after a reorder; the focus between panes; a status message arriving and
going; one activity indicator where something is pending. **Not built**: eased
scrolling, dialog transitions, cursor trails, a reveal sweep (it fights a held
arrow). Motion, like colour, appears only where it means something.

**A page filling in is not a change**: `Msg::Sizes` pulses a number that replaced
a different one, or a size a verb discarded coming back (`App.rescanning`, set by
`ListChange::Patched`) — never a first fill, which lights every visible row at
once and again on every scroll.

**Off is a first-class state**: `theme::choose_motion` resolves it beside the
palette from an `Env` and one config key (so `Effect::Retheme` and `Msg::Themed`
carry both), and `Mono` is always off. Off, every frame is the rest state and no
fast wake is asked for.

**The pane's cursor is the mono-visible focus cue**: focus is otherwise colour,
which `Theme::mono` lacks, so the cursor is drawn only while the pane has focus
(`view/projects.rs::detail`), in the selection style mono draws reversed — which
also keeps a lit row out of a pane the keys are not going to.

**A snapshot cannot see motion**: `TestBackend` records symbols, and snapshots
render mono. `testing::render_to_buffer` is the one place a frame's *colours* are
asserted.

## The pane is an editor you enter on purpose

**`pane::pane_rows` is the one answer to "what is in the pane"**, read by the view,
the cursor arithmetic and the scroll ceiling, so which rows exist and which are
`PaneRow::selectable` is never counted twice. One line per row and no `Wrap`,
because the cursor and `detail_scroll` count rows. **A page is the pane's height
in drawn rows** (`pane::page_cursor`, landing on the farthest selectable row the
page reaches): stepping a page's worth of *selectable* rows skipped every wrapped
line and jumped screens at a time. **The caret goes where typing lands**
(`view::view`): a dialog's field, else the search bar while it is typed into, else
an edit open in the pane — one owner at a time; `testing::render_with_caret`
reads it back. A note editor never opens smaller than `NOTE_EDITOR_ROWS`: on the
pane's last row it slides up over the rows above (`layout::box_at_row`).
**Space in the pane marks the project it shows and stays**; on the list it steps
through `after_selection_change`, so the next row is read like any other move.

**The pane's text has one rect** (`layout::pane_text`: inside the border, a
column of padding each side), read by `App::pane_rows` for the width it wraps to,
by `pane_rows_on_screen` for the height the cursor and scroll count, and by the
view; the cursor's highlight and a pulse's wash span the whole inner row, across
the padding. **The header is never cut**: the name wraps after the joints of a
fastf name (`wrap_name`: `_ - .` and space, inside a part only when it is wider
than a row) into `NameLine`s, and the facts — what the project is, then what it
holds — flow whole (`flow_facts`) into `PaneRow::Facts` rows, the size measured
at `rows::SIZE_CELL` whatever it reads, so a size landing can never add a row
above the cursor. Until the record is read the figures are the size alone: a
zero count there would be a claim. Under the name sits the **description**
(`PaneRow::Description`, always there — `(no description)` when empty — then
`DescriptionLine`s wrapped by `wrap_columns` as prose, not by `wrap_name`), read
from the detail's metadata once it has landed and from the row before, and the
identity facts gain `Fact::Touched(String)` from `ProjectDetail.touched`, which
`loaders::detail` derives from the stamp it already takes. **The order is by
use**: header, tags, todo, notes, then the reference — the glance, the
variables and the folder's top level — so a short pane shows the living
sections unscrolled. A pane with more rows than it shows
has the table's scrollbar (`view::scrollbar`, in the theme's alphabet).

**The glance is three facts other workers read, handed to `pane_rows` as
`pane::Glance`** (`PaneSection::Glance`, `PaneRow::Glance`, read-only rows
drawn as a variable is): `last moved` from the size walk's newest file
(`library.sizes`, so it lands as a size does and `Msg::Sizes` re-finds the
pane's cursor), `head` from `ProjectDetail.head` (`glance::git_head`, read
with the record in `loaders::detail`), and `working` from `App.working` — the
one map the desk and the pane share, filled by `Effect::LoadWorking` for every
project when the desk asks and for the selected one when the pane first shows
it (`selection_effects`), then on `Runtime::watch_detail`'s beat; a project
with no entry has not been asked about, and nothing is recorded where
`holders::WORKING_KNOWN` is false, so no platform shows `nobody` as a guess.
Each fact is a row only once it is known, and the section only when it has
one.

**A note is several rows, and so is a long line**: `App::pane_rows` hands
`pane_rows` the pane's text width, and every line of a note is wrapped to the
columns after its date (`NOTE_INDENT`) by `wrap_columns`, in display columns.
`PaneRow::Note` is the first row with the date in a ten-wide column (blank when
undated), then `NoteLine`s up to `NOTE_LINES_SHOWN` rows, then `NoteMore`; only the
first is selectable, and Enter edits the whole note. The latest `NOTES_SHOWN` notes
show under `EarlierNotes(n)`, whose Enter is `ShowJournal`. A todo is a
`PaneRow::Todo`, drawn `[x]`/`[ ]` in the text colour (the accent is focus, and
never bold), done ones dim, with the rest of a long one in `TodoLine`s aligned
under its text; under a `PaneRow::Phase` heading — the text colour, its
`done/total` on the right, dim once finished — the tasks sit `PHASE_INDENT` in.
**A row holds only what fits, so an edit reads its text from the detail**: the
note editor opens on `detail.notes[ordinal]`, and a toggle names
`detail.todos[ordinal]` — never a row's text, or a wrapped todo would be refused
as changed. **Rules are
never selectable, and every section that can grow ends in an add row** (`AddTag`,
`AddNote`, `AddTodo`, and `AddPhase` under it), so the three sections behave
alike. `Figures` counts the notes and the todos done. **A phase is written with
its first todo**, because a `###` label with no task under it is no phase to the
reader: `P` (`AddPhase`) names it on a line where the writer will open the label
(`EditTarget::NewPhase`, `pane::with_naming`), and Enter turns that line into the
`NewTodo` line for `TodoPlace::Phase`, over a heading `with_adding` draws, without
a count, until the file has one. **The pane draws every label the file has**,
empty ones included (`ProjectDetail.phases`, from `body::phase_labels_in`;
`pane::labels_of` derives them from the todos in a fixture), because the writer
finds an empty label and the line must be drawn where the todo will land.
`body::phase_label` is the one normalisation of what was typed, stripped whole
so the label written is the label read. Closed with nothing written (`landed`), the line says so on the
status line.

**Nothing edits until Enter, and Esc leaves the row as it was.** The cursor walks
the selectable rows (`pane::step_cursor`), and `CommandId::PaneEdit` dispatches on
the row: the name opens the rename prompt; a tag opens on its line (emptied, it is
removed through `operations::replace_tag`); "add a tag" is `open_add_tag`; a text
variable opens on its line; a `select` variable opens `Modal::Pick` with
`Then::PaneVariable`, which cannot yield a value outside the options; a note opens
a `TextArea` over its rows (`PaneEdit::Note`, with the ordinal and the old text —
`Ctrl-S` saves through `operations::replace_note`, empty removes, unchanged
cancels, and `PaneEditConfirm` is hidden so Enter is a newline); "add a note" is
`NoteInline`; "add a todo" is a `TextPrompt` with `TextThen::AddTodo`. **A todo
toggles at once**: Enter sends `Action::ToggleTodo` and records `App.pane_pending`
rather than opening a `PaneEdit`, because `App::context()` answers
`Context::PaneEdit` whenever `pane_edit` is set, and a toggle has no field. Adds
set `pane_pending` to the new item's ordinal, so the cursor follows it. The hint
bar's Enter names what it will do (`edit`, `toggle`, `add`, `show`, `hide`) through
`command::hint_title`. The edit lives in `App.pane_edit` beside the rows, so what
is being changed stays in view.

**Open work first: each run's done todos fold** (`todo_rows` over
`body::todo_groups`, the rule `fastf todo list` prints by). A run is its
`Phase` heading, its open todos, then one `PaneRow::Fold` — selectable, dim,
`✓ n done`, `[x] n done` in the ASCII alphabet, since the theme's `+` there
reads as the add key just below it. **The heading is the phase's progress
(`done/total` over the whole run) and the fold counts the rows it holds**, so
neither number moves while Enter toggles inside a run. Enter on a fold
toggles `App.done_shown` for the selected project — in memory, per project,
for the session, never in `state.toml` — which shows the done ones under every
fold of it, in file order; the cursor stays on the fold (`PaneTarget::Fold`)
and the index-keyed pulses go. **A todo toggled on this visit is held where
it was drawn** (`App.pane_held`: ordinal → `HeldAt` and the texts it may
read; `pane::held_at` reads the place off the rows): a tick keeps its row in
the open run and an untick under a shown fold stays there, so the cursor
never jumps and Enter again is the undo. The holds clear when the selection
leaves the project (`sync_pane`); a landed re-read drops every hold whose
ordinal reads none of its texts (`release_moved_holds` in `on_detail`), which
covers an add or a removal by anyone, an outside edit, and a re-read already
on its way when the tick was made. The pane's own F2 is not an outside edit:
when its write lands the hold takes the new words as the reader will return
them (`hold_through_a_reword`), keeping the old ones until the re-read, so a
todo ticked and then reworded keeps its row. Hiding the done todos drops the
holds under the folds, or an untick held there would vanish with them; when
that leaves a run nothing under its fold, the fold goes, and the cursor goes
to the run's last todo, the row just above it, rather than to the add line
at the end of the last run. `App::pane_rows` also applies a hold only while
one of its texts matches. A todo that went into its fold under the cursor — ticked elsewhere — leaves the cursor on that fold
(`find_row`). **`+` on a fold is `+` in its run** (`place_at`), and the add
line goes at the end of the run's open todos, above the fold, where the new
open todo will be drawn (`with_adding`; `End` is the last run's open end);
a new phase opens below a finished run's fold and what it shows
(`new_phase_at`). `first_in_section(Todo)` prefers the first open todo over a
finished run's fold, so `<` and `>` land on work.

**`O` on a todo is its owner** (`PaneOwner`, `[Detail]` only, hidden off a todo
row): a `Pick` over the owners the project's own list names, the hat, nobody
(`pane_edit::NOBODY`) and a name to type (`pane_edit::NEW_OWNER`, a `TextPrompt`
on `TextThen::TodoOwner`), each sent as `Action::SetTodoOwner` the way a
`select` variable's pick is: the picker was the edit, so an `EditTarget::Todo`
is set for the row the answer pulses. `@` would be the key, but it is AltGr on a
German or a French layout. A todo row carries `owner` and `when` — the day it
was added, or ticked once it is — drawn dim at the row's right by
`pane::trailer_text`, and `todo_rows` wraps the first line short of them. The
hat rides in `Prefs.hat` (the summary's `Local` part, so it lands without a
base) and the header shows it after the tabs.

**The agent verbs are `x` and `X`** (`Agent`, `AgentHere`, on `ACTIONS`): `x`
is `SpawnKind::Agent`, a window running `fastf agent <id>` through
`cli::terminal::open_terminal_running` (the relaunch's builder with an argv of
its own; a new console on Windows), dimmed without a display as `t` is; `X` is
`Suspended::Agent`, run where the note editor runs — the screen given back,
`post_create::run_line_in` owning the terminal, a pause, the screen retaken —
and `Resumed::Agent` re-reads the pane. Both are `Disabled(cli::agent::NO_AGENT)`
until `Prefs.agent` names one, so the refusal is the command line's sentence.

**`t` and `$` are the same pair for the user's shell** (`OpenTerminal`,
`ShellHere`): `t` a window (`SpawnKind::Terminal`), `$`
`Suspended::ProjectShell`, run as `X` is but through
`util::term_open::run_shell_at` — `$SHELL` as a terminal tab starts it, no
`-i` and no `-l`; PowerShell on Windows — with no pause on the way back,
since the shell was left on purpose. `$` needs only a selection, so it is
the terminal that works over ssh. It never goes through `login_path`: the
shell builds its own `PATH`. The command line's `fastf term` stays a window:
a shell typed into cannot be moved by its child, and a shell inside it is
the nesting `fastf cd` was dropped for.

**While `X` or `$` holds the terminal, Ctrl-C is the program's**
(`interrupt::hand_over`): the terminal sends it to the whole foreground
group, the app included whenever the program keeps the app's process group
(`sh -c`, a shell without job control) and on Windows always, and a flag
raised then would quit the app the moment the terminal came back. A hang-up
still stops the app.

**Enter acts, F2 edits, `+` adds.** Enter on a todo ticks it, so rewording one
needs a key of its own: `PaneEditText` (F2) opens a row's text in place
(`EditTarget::Todo { ordinal, was }` on a todo, `EditTarget::Description` on the
description — the file's whole line, since the row holds what fits — what Enter
opens elsewhere, and hidden where there is nothing to type); `PaneAdd` (`+`) adds to the section the
cursor is in. `Describe` (`d`) is how the description is found from the list,
the palette and the action menu: it moves the cursor onto the row and opens it
there, as `AddTodo` opens the adding line, and asks on a `TextThen::Describe`
prompt where the pane cannot show the row. On the list the same keys are `ListRename` and `ListAddTodo`, off
the hint bar — **the pane's bar is what the pane does**: `command::hints` leaves
the verbs the pane shares with the list (open, terminal, copy, mark, new, the
tab) to the list's bar and the action menu, which is what left room for the way
back and help. **A todo is added where it will land**: `EditTarget::NewTodo` is a
line edit on a `PaneRow::Adding` that `App::pane_rows` inserts
(`pane::with_adding`) where `body::add_todos_at` will write for its `TodoPlace` —
the last run of the cursor's phase, after the loose tasks when the cursor is on
one, or the end. **The line takes keys while its write is on its way**: Enter
empties it at once and records the text in `sending`, an Enter meanwhile goes to
`queued` and is sent when the first lands (`flush_adds`), and Esc or an empty
Enter meanwhile sets `closing`, so the line goes once everything entered is
written — a line that refuses keys until the answer comes loses a fast typist
the first letters of the next todo. **Where it landed is the writer's
answer** (`ActionOutcome::todo_ordinal`), never the app's guess. A refusal puts
the text back on the line when nothing was typed after it, and otherwise names
what was not added. **Closing the line** (`close_pane_edit`, which Esc, an empty
Enter, `set_focus` and every cancel go through) puts the cursor on the row `+` was
pressed on, then on the last todo added — the line's own row goes with it, and
its index was a heading's. A paste goes in at the caret: several lines are that
many todos (what was typed before it the start of the first, list markers off,
`pane::todo_text_of`), one line is the field's, markers off when it was empty.
`on_paste` normalises a terminal's line breaks first: many send a bare `\r`, and
`str::lines` splits on `\n` alone, so a multi-line paste would arrive as one
line.
A paste the terminal does not mark can reach the add line a key at a time (a
burst is only read as a paste from eight printable keys on), so Enter on the line
also takes a leading `- [ ] `, `- [x] `, `- ` or `* ` off what was typed
(`pane::without_list_marker`); an add is always written open, so a `[x]` item
lands open either way. `run` on the add line counts the todos of a run of
writes (each one queued behind another), and `flush_adds` says the total
when the run ends, because each write's own message counted only itself.

**`Context::PaneEdit` is a text-entry context**: the field has first refusal, and
the registry answers Enter, Esc and `Ctrl-S` (`on_pane_edit_key`). So Enter on the
list is its own id, `ActionsEnter` over `[Projects]`, hidden from the bar and the
palette, because one id cannot bind different keys in different contexts; `a`
still opens the menu from the pane.

**An edit stays open until the worker answers**: `send_pane_edit` marks it
pending, and `on_action_done` closes it and pulses the row on `Ok`, or puts the
refusal on it with the text intact on `Err` (`PaneEdit::fail`). Moving the focus
or the selection drops an open edit untouched.

**The cursor follows the thing, not its index.** A tag or variable edit returns
`ListChange::Patched`, which drops the cached detail and rebuilds the rows; a note
or todo returns `DetailOnly`, which keeps the pane until the re-read lands, so no
`reading…` frame flickers. `PaneEdit::target` (`PaneTarget`: tag text, variable
slug or ordinal) lets `settle_pane_cursor` find the row after `apply_change`, and
`App.pane_return` finds it again when `Msg::Detail` lands, with a pulse.

**Everything else that rebuilds the rows finds the cursor again by what it is
on**, without a pulse, because nothing it is on changed: a re-read after an
outside edit, a re-wrap at a new width, a discovery changing the tags above.
`App.pane_anchor` (`pane::target_at`) is set by every cursor move and read by
`refind_pane`, which also puts an open edit back on its row by
`PaneEdit::anchor` — the row it was opened on, never `target`'s typed tag text,
which is no row until the write lands and moved the editor to "add a tag" on
every refresh. An anchor whose row is not there yet (the detail is being read)
is kept, not overwritten. **`App.pane_for` is the project the pane's state
belongs to**: `sync_pane` resets the cursor, scroll, pulses and an open edit only
when the selection is another project, so a list change that keeps the selection
keeps the pane. **A resize loses nothing** (`on_resize`): the focus leaves the pane
only if no pane is left, the index-keyed pulses are cleared, the viewports are
re-clamped and `refind_pane` does the rest; a resize to the size the app already
has — one follows every `$EDITOR` note and every `fg` — is no message at all.

**What the pane admits is what the file can hold**, ruled once in `core`:
`validated::Tag` at `operations::add_tags`, `vars::rendered_values` in
`set_variable`, and `body`'s grammar under `replace_note`, `toggle_todo` and
`add_todo`, which refuse a note or todo changed on disk since it was read.
`validators::tag` is the same rule for the prompts that refuse before a worker is
asked.

## Which bases the list shows

**A view, not a setting.** Each base is active or not, and the list shows every
base or only the active ones (`library::BasesView`). Both live in `state.toml`,
and outside `src/tui` one command reads the marks and none the view:
`fastf desk`'s printed list leaves the inactive bases out, since an archive's
unfinished todos are not today's work (`cli::desk::inactive_bases`,
`--every-base`). Discovery still reads every base, so switching never waits on
a rescan, and the counter, moves, reconcile and every other command cannot be
changed by a mark or a view. **The default base is always
active** — new projects land there — and a base the configuration no longer
names is forgotten; both are settled when the summary's `Bases` part lands.

**A base is named by its configured spelling** (`BaseInfo::configured`,
`LibraryState.inactive`), because an unmounted base has no real path to give;
rows carry the real path, mapped back through `LibraryState.spelled`, learned
from each base's rows as they land and from the summary, with plain path
equality for rows handed in whole. `state.toml` keeps an inactive base **by
both names** where they differ (`App::inactive_to_remember`), so rows handed in
whole by `fastf recent` match before any summary has said which path is which.
**The view is in place before the first frame** (`apply_session`, every
entry), so an inactive base's rows are never drawn and taken away. `fastf
recent` hands over every match and its limit (`Preset::default_limit`, no chip
and no Esc rung), and `recompute` cuts the list after the view — cut before,
an inactive base's newest projects would take the places of active ones. With
nothing left inactive, the view goes back to every base.

**A base somebody named beats the view**: "show only this base" (`f` in the
panel, the old `b`; still `base_filter`) and `fastf recent --base`
(`LibraryState::view_narrows`). **The view is not a filter**: Esc's ladder and
`F` take off the base shown alone and never switch the view, which is a choice
the next run starts on. **Nothing is out of view in silence**: `recompute`
counts what the view left out of the query's matches (`beyond_view`), which
the status line and the empty table name with `B`; and a project asked for by
name — a palette jump, `select_when_found` after a create — is shown with its
base alone (`show_its_base_alone`) rather than not found.

**The panel holds only its cursor** (`Modal::Bases`); its rows are
`Summary::bases_known()` each frame. Enter opens a base's menu
(`Modal::BaseMenu`, carrying the base by its configured spelling), the action
menu's renderer (`render_verb_menu`) over every `Search` verb declared on
`BaseMenu`, each row titled with the change it would make
(`bases::base_verb_title`). The verbs are declared over `BASE_VERBS`, so a key
means one thing in the panel and the menu. Unticking a base while every base is
shown switches to the active view, and ticking the last inactive one back shows
every base, so the two views are never one list under two names. The panel
draws its own key line (`modals::bases::key_pairs`), since `key_line` cuts
from the end: Space, then the way out, then Enter, the arrows in front only
where those three still fit. Its sentences are `guide::BASE_NOTES`.

## Settings, the counter, maintenance, the first run

`,` opens `Modal::Settings`: every setting on one screen, grouped, each value
beside its label. **A row's key is the configuration key**: every write runs
`cli::config::apply` — the print-free half of `fastf config set` — on a worker, so
a refusal is the command line's, word for word, and `app/settings.rs` knows
nothing about what is legal. A yes/no or a two-way choice toggles in place;
anything else edits **on its own line**, pre-filled, with the refusal under it and
the text kept. The **library bases** are one `TextArea`, a folder per line, Ctrl-S
to keep; a base's menu opens the screen on that row (`SettingsState::pending_at`).
The **ID counter** and the maintenance verbs (reindex, reconcile,
data locations) are rows too; the palette's "Reconcile now" is
`CommandId::Reconcile`. `ActionOutcome::settings()` re-reads the screen after a
write, so a normalised value shows as stored.

**`!` is what is unfinished** (`app::attention`, `CommandId::Attention`): the
summary carries `core::attention::Attention`, the header counts `need you`
(a warning, with the key) and `finishing` (dim — nobody has to act), and `!`
opens a **wide picker** (`PickState::wide`: most of the window, labels only,
the selected row's detail wrapped under a rule, the box sized to the longest
reason — `layout::wide_pick_box`) listing what needs you first, then a "Finish
now" row when fastf has anything to finish, then the rest. Enter on an item
that needs you opens its actions (`Then::AttentionAction`); Discard asks for
the word (`TextThen::DiscardAttention`); each runs
`Action::ResolveAttention` → `operations::resolve_attention` on a worker. **The
app finishes leftovers by itself**: a summary with `auto` items, nothing live,
and none started in the last minute (`AUTO_EVERY_MS`) pushes
`Effect::StartAutoReconcile` — a job whose request says `auto`, never followed
by the dialog, whose end is a status line only when it finished something or
found something that needs you (`report_auto_reconcile`); a tick reloads the
summary every five minutes while an item waits for a base.

**`/` narrows the settings** (`Editing::Filter`, the value editors' own machinery,
so `Modal::context()` needs no new answer): a case-insensitive substring over the
label, the value and the **configuration key**. A heading survives only with
something under it. The filter shows in the **title** and is edited on the
**footer**, so it costs no list row and cannot be pushed off; Esc gives the whole
screen back, since a forgotten filter hides rows for no visible reason.

**The first run is a dialog.** `tui::run` loads the `Config` before taking the
screen, so a corrupt one stops where the error can be read, and passes a folder to
suggest when no base exists anywhere; `App::request_onboarding` shows the question
before the first frame and keeps it up until the folder exists, with the text kept
on a refusal.

## Testing

`tests/CLAUDE.md` has the three layers — `tui_update` for the state machine,
`tui_snapshots` for the frames, `tui_pty` for the runtime through a real terminal
— and the rules that keep each one honest.
