# The project model

fastf treats the filesystem as the source of truth. There is no project database. A folder is a project because it contains a `PROJECT_INFO.md` file, and everything else follows from that.

## PROJECT_INFO.md

Every project created with `fastf new` (or onboarded with `fastf register`) gets a `PROJECT_INFO.md` in its root. The file has two layers:

1. **YAML frontmatter**, machine readable. Parse it with Obsidian, Hugo, `yq`, `grep`, or your own tooling. It records the ID, template, creation time, folder, path, and every template variable.
2. **Markdown body**, human readable. A variables table, a `## Notes` section of dated notes, and a `## Todo` list once you add the first todo.

```markdown
---
id: ID0047
id_number: 47
template: music-video
template_name: Music Video
description: Music video for Lullaby, an indie single, shoot on the 28th
created: 2026-04-19T14:32:11Z
folder: 2026-04-19_Ariana_Grande_Lullaby_Indie_ID0047
path: /home/user/Projects/2026-04-19_Ariana_Grande_Lullaby_Indie_ID0047
variables:
  artist: Ariana_Grande
  client_type: Indie
  title: Lullaby
tags:
- music-video
- client_type/Indie
auto_tags:
- client_type/Indie
---

# Project Info

| Variable           | Value         |
|--------------------|---------------|
| Artist / Band Name | Ariana_Grande |
| Project Title      | Lullaby       |
| Client Type        | Indie         |

## Notes

- 2026-04-20T09:12:00Z — treatment approved, shoot on the 28th
- 2026-05-02T18:40:00Z — first cut sent
  the label wants the chorus shots held longer

## Todo

- [x] shoot @sales added:2026-04-21T09:00:00Z done:2026-04-28T18:30:00Z

### Post
- [ ] colour grade @claude added:2026-05-02T18:41:00Z
- [ ] deliver the masters
```

`description` is the project's one line: what it is, for whom, where it stands. It is written at creation (`fastf new --description`, the wizard's last question), changed any time (`fastf desc`, Enter on the row under the name in the app's pane), and absent until somebody writes it. See [Description and touched](#description-and-touched).

A new project starts with an empty `## Notes` and no `## Todo`. The two notes and the list above are what a few weeks of work leave behind: `fastf note add` or the app's quick note writes a note, `fastf todo add` and the app's pane add and tick the todos, `fastf todo edit` and `fastf todo remove` reword and remove them, and you can type either in any editor.

A `###` line inside `## Todo` is a **phase**: every task under it belongs to it, until the next one. Write them when a list grows long enough to want grouping, and leave them out when it does not. The pane draws each label over the run of tasks it names; a label is not a task, so it changes no numbering and ticking a todo never touches it.

**What a list shows first is not the order of the file.** `fastf todo list` and the pane show each phase's open todos and fold its done ones into one `✓ 2 done` line, because open work is what a list is read for. The file keeps the order you gave it, and a todo's number — what `fastf todo done` takes — is its place in the file, so folding renumbers nothing; `fastf todo list --all` prints every todo with its number in file order.

**A todo's owner and its dates are at the end of its line**, after the
task. `@claude` is the **owner**: a name you write for yourself to say who the
todo is with, such as an agent (`@claude`), a client (`@acme`) or your own
hat (`@sales`). `added:` and `done:` are when
it was added and when it was ticked, the same stamps the notes carry. The
text comes first, so a person reads the task; the three tokens name
themselves, so an agent reading the raw file needs no documentation. `fastf
todo add` writes `added:`, `done` writes `done:` and `--undo` removes it. A
`@name` at the end of the text you type is the owner; `fastf todo owner` and
the pane's `O` change it. A line written by hand without any of these, such
as `- [ ] fix the thing`, is a todo with no owner and no dates, shown as such
and **never filled in**: fastf does not know when it was written.

**Only the end of the line is read for the owner.** fastf takes the run of
`@name`, `added:` and `done:` tokens at the end of the line, in any order and
any case, and treats everything before it as the text. A day alone, as in
`added:2026-10-12`, is read as well as a full stamp. A `@word` in the middle
of the text stays text, so a todo like `- [ ] mail @acme the invoice` has no
owner, and `- [ ] mail the invoice @acme` has the owner acme. When two
`@names` end the line, the first is the owner. See
[docs/cli.md](cli.md#todos).

The frontmatter `id` is authoritative. The folder name is cosmetic, so renaming a folder never breaks tracking. Only `id` and `template` are required to read the file; the rest is repaired from the folder when it is missing (see below).

`id_number` is the number behind that id, written down rather than parsed back out of it. A template may declare any `id.prefix`, digits included, and `ID0047`, `47` and `2047` cannot all be told apart by reading their trailing digits — so the number is recorded when the project is created. Projects made before fastf stored it have their number read from the id string instead, and `fastf reindex` fills the field in for them.

`auto_tags` names which of `tags` came from the template's `tag_from`, so `fastf tag reauto` can replace exactly those and nothing else. Without it the only question re-deriving could ask was whether a tag started with a `tag_from` slug and a slash, which is also true of a literal tag the template declares and of any tag you typed yourself — so it deleted those too. The key is absent when a project has no derived tags, and a project created before fastf recorded it keeps working: re-deriving reconstructs what it can from the variables in the file, and writes the record as it goes.

After creation the file is yours. fastf rewrites the frontmatter when you tag, move, rename, or register a project, or set a variable from the app's detail pane, and every rewrite leaves the rest of the file byte for byte as it was — with the exceptions that are the point of the verb. Setting a variable also rewrites the variables table under `# Project Info`, so the table stays true, but only while it is still the table fastf wrote: reshape it, rename its header, and fastf leaves it alone. A note is appended at the end of the `## Notes` section; editing one from the pane rewrites that note's own lines; toggling a todo rewrites the one character inside its brackets and its `done:` stamp — written on a tick, taken off on an untick; rewording a todo rewrites the text after its brackets and keeps the indent, the list marker, the tick, the owner and the dates and the line ending; handing a todo over rewrites its `@owner` alone; removing a todo takes its one line, and a blank line only where one would otherwise be left doubled. A file saved with Windows line endings keeps them on every line fastf adds or rewrites. That includes **keys fastf does not recognise**: add `obsidian_folder:` or anything else your own tooling needs, and it stays where you put it, in the same position in the file.

**Notes are dated entries under `## Notes`** — `- 2026-04-20T14:32:11Z — text`, with any further lines of the note indented under it. The reader is lenient: a line at the left margin starting with `- ` and a date starts a note, with or without the `—`; every line until the next one belongs to it; text above the first entry is one undated note; the heading is matched in any case and with or without a colon. A project whose notes are under a `## Journal` heading keeps them there. **Todos** are `- [ ] text` and `- [x] text` lines under `## Todo`. See [docs/cli.md](cli.md#notes).

What the pane lets you type is what the file can hold. A tag is one word; a variable is one line, and a `select` variable is one of its options — the value lands through the same transform a create applies; an undated note may not begin a line with `##`, because a second-level heading is how the file marks where a section ends, and one inside the notes would end them there (a dated note's lines are indented, so nothing in them can). Each refusal names the rule.

This matters most when two machines share one library. A newer fastf can write a key an older one has never heard of, and the older one will not delete it.

**If you break it, fastf says so.** Only `id` and `template` are required; `created`, `folder`, `path` and `template_name` can go missing and the project is still a project (`created` falls back to the folder's own date, and the other two are read from the folder itself anyway). But a `PROJECT_INFO.md` fastf genuinely cannot read — bytes that are not UTF-8, a missing `---` line, YAML that does not parse — means the folder drops out of `recent`, `search` and the app, and every command that walks the library prints a warning naming the folder and the file. Fix the file and it comes straight back; nothing else about the project has changed.

The one to watch for on a shared drive is the encoding: a Windows editor saving as the system codepage rather than UTF-8 turns one accented character into bytes fastf cannot read.

## Description and touched

Two things every list says about a project that the file does not say in so
many words: what it is, and whether it is alive.

**The description** is one line, at most 200 characters, in the frontmatter.
It is the sentence under the name in `fastf recent --plain`, `fastf show`, the
app's pane and the JSON; free-text search matches it and `description=*…*`
names it. It is not identity: a project without one is a project, and the key
is absent until somebody writes it, so a file nobody described is byte for
byte what it was. `fastf desc ID0047 "…"` sets it, `fastf desc ID0047` prints
it, `--clear` removes it; in the app, Enter or F2 on the row under the name.
Lists read it from the base's index like the tags, so a line typed into the
file by hand, or written on another machine, shows in the list once the
project is opened in the app, shown with `fastf show`, or the base is
reindexed — `show`, `desc` and the pane always read the file.

**`touched`** is when the project was last written: the newer of its
`PROJECT_INFO.md`'s and its folder's modification time, printed beside
`created` in the plain list, in `fastf show` and in the pane, and as the same
fixed-width stamp in the JSON. It is never stored. Every write fastf makes
moves it — a note, a todo ticked, a tag, a description, and also a move's
bookkeeping, a rename and a reindex that fills in an `id_number`, so an
archived project reads as touched on the day it was archived. A file dropped
into or taken out of the folder's top level moves it too. An edit deeper in
the folder does not, which is why a note is still how work is said to have
happened. `fastf show --json` also carries `last_note`, the timestamp of the
newest dated note: when somebody last *said* something happened, as distinct
from when anything wrote the file.

### What the desk reads

`fastf desk` and the app's desk tab list every project as one line, grouped
by the owner of its first open todo, with how long the project has been
quiet. All of it is read from the folder: the owner from the todo's own
`@name`, the age from `touched` and from the newest file a walk of the folder
finds (never one under a dot-folder such as `.git`), and `active` from the
operating system's process table (Linux). Nothing is stored for it and
nothing is inferred. A project with no `## Todo` at all is listed under
`no open todos`. There is no lifecycle state to set: what the desk says about
a project is what its file and its folder say right now. See
[docs/cli.md](cli.md#the-desk).

### A project as memory

The file keeps a project's state, which is rewritten as it changes, and its
history of dated notes, which only grows. [docs/memory.md](memory.md) explains
how a person or an agent writes this memory and reads it back, with use cases.

## Discovery and bases

fastf looks for projects in your **base directory** (`base-dir`, where new projects are created) plus any extra **bases** you configure:

```bash
fastf config set bases "/mnt/projects/clients,/srv/archive"
```

Discovery scans the direct children of each base and treats every folder holding a `PROJECT_INFO.md` as a project. A base that is not mounted is skipped quietly, which makes external drives and network shares practical.

On Linux a drive named in `/etc/fstab` leaves its mount point behind as an empty folder when it is not mounted. That folder is on the disk above, and anything written there is hidden once the drive is back. fastf reads `/etc/fstab` and the table of what is mounted. When the drive that belongs above a folder is not there, a base under it counts as not mounted and fastf writes nothing there:

- its projects are not listed, and its index and counter are left alone;
- `new`, `register`, `apply`, `move` and `copy-to` refuse, naming the mount point;
- an unfinished move onto it stays recorded until the drive is back.

A network share with a `x-systemd.automount` line counts as mounted, since it mounts on first use. If you use such a folder without its drive, remove the drive's line from `/etc/fstab` or pick another folder.

**fastf cannot see a drive that no `/etc/fstab` line names.** That covers a drive you mount by hand or one your desktop mounts when you plug it in. It also covers an rclone or sshfs mount that a service starts. If such a mount leaves an empty folder behind, make the base a folder inside the drive, such as `/mnt/backup/Projects`, rather than the mount point itself. That folder disappears with the drive. On Windows a drive that is not there has no folder left to write into.

A base that is mounted but does not *answer* — a network share whose host has gone away, an sshfs or rclone mount that stalled — is a different case, and fastf names it. Every base is asked at once, and one that has not answered within a second and a half is reported as `(unresponsive)` and left out of that session's move targets, instead of blocking the app or the command for however long the operating system takes to give up on it. The other bases do not wait for it: in the app their projects are listed as soon as each answers, and the silent base's appear when it does. `(not mounted)` means the ordinary thing: nothing is there, or only the empty mount point of an `/etc/fstab` drive.

Each base carries a small `.fastf-index.json` cache at its root, next to the projects. The cache stores base-relative paths, so it stays valid when a drive is mounted at a different letter or path on another machine. It is a disposable accelerator, never an authority:

- The cache remembers the names the base held when it was written. When a
  listing of the base finds any other name — a project copied in, one moved
  away by hand — fastf rescans and rewrites it. That one listing is also all
  it asks of a base whose cache still holds, however many projects it has.
  Folder times are a second signal where they mean something; on a cloud
  mount (rclone) they do not, and the names are what notice the change.
- Cached entries whose folders disappeared are dropped automatically.
- Deleting the cache file costs one rescan and nothing else.
- **An entry can only ever point at a direct child of its own base.** The cache
  travels with the projects, which is what makes it portable — and also means a
  synced folder or an unpacked archive can bring somebody else's along. An entry
  naming anything but a plain folder name inside the base is rejected, the whole
  cache is abandoned, and the base is rescanned from the folders.
- Handing a project's path to another program — `fastf open`, `fastf copy`,
  `fastf path`, or Open project folder in the app — checks that the folder
  really is a direct child of its base and really does hold a `PROJECT_INFO.md`
  first. A cached row is a hint until it has been looked at.

There is no prune command because none is needed. For changes fastf could not observe (folders moved on another machine, hand-edited metadata), run:

```bash
fastf reindex
```

## Live folder sizes

The guided TUI shows a current Size snapshot for each project it displays, and
never waits for one: it draws its list first and fills the column in from
background workers (see [app.md](app.md#sizes)). Size is the sum of the
logical lengths of all regular files below the project folder, including hidden
files and `PROJECT_INFO.md`. Empty directories
add zero bytes. Symlinks, Windows junctions, and other links are never followed;
sockets, devices, and other special filesystem nodes are ignored.

The result is all-or-nothing. If any directory or regular file cannot be read,
the size is shown as unavailable instead of reporting a misleading partial
total. Values describe file length, not allocated disk blocks, compression, or
the size of anything reached through a link.

Sizes are deliberately absent from `PROJECT_INFO.md`, the disposable
`.fastf-index.json` cache, and the in-memory `Project` model. Project contents
can change outside fastf at any time, so a persisted value would immediately
become stale. Reopen the guided app to obtain a new snapshot. Acting
on a project in the guided app drops that project's snapshot. Tag it, rename it, or move it, and
the row is measured again when you return to the list.

## The ID counter self-heals

The counter lives inside each base, next to the projects it numbers. A new
project gets the number after the highest ID recorded anywhere, so a lost
counter file cannot cause a collision.
[config.md](config.md#the-id-counter) explains it and lists the commands.

## Moving projects between bases

```bash
fastf move ID0047 archive
```

The app's `m` does the same, over every marked project when there are marks. The rules:

- A project something is using is not moved until you say so — see
  [A project something is using](#a-project-something-is-using).
- Targets must be configured bases, so a moved project always stays discoverable.
- On the same filesystem, a move is an instant atomic rename. fastf says so —
  `renamed on the same filesystem, nothing copied` — because an instant finish
  on a large folder otherwise reads as a move that did nothing. Only the
  operating system's cross-device error starts a copy, and any other failure
  of the rename is reported as it is. A copy ends with its counts, such as
  `copied 412 files and 3 links, 199.5 GB, verified`.
- Across filesystems (or to network storage), fastf writes a record of the
  move under `.fastf-transactions/<operation-id>/` in the target base, copies
  everything but `PROJECT_INFO.md` into the project's final folder there,
  looks at the original again and copies whatever changed meanwhile, checks
  exact relative paths, entry types, byte lengths and link targets, and then
  writes `PROJECT_INFO.md`. That one file is the publish: until it lands the
  folder is not a project, and no folder on the target is ever renamed.
  **Only then does the original leave the library, in one step**: it is
  renamed, beside itself, to a hidden `.fastf-moved-<operation-id>` folder —
  or, on a cloud mount, its `PROJECT_INFO.md` is removed first (below). What is
  left of it is then merged into the moved copy and removed, entry by entry.
- Every filename is project data. Names ending in `.tmp` or `.part` are copied and verified like any other name.
- **Several entries at once.** A walk, a copy and a removal each ask the
  filesystem about several entries at the same time — a few on a local disk,
  more on a network share or sshfs, most on a cloud mount, where every one is
  a request that waits on the network.
- **Links travel as links.** A symbolic link — or, on Windows, a junction — is
  made again at the destination pointing exactly where it pointed, by the text
  of its target. It is never followed: nothing behind it is copied, and removing
  the original never deletes through it. A link whose target does not exist
  (what `node_modules/.bin` often holds) moves like any other. When a link's
  meaning may change at the new place — a relative link that climbs out of the
  project, an absolute one into the original folder — the move says which.
- **What changes while it copies is copied too.** A move goes ahead only when
  nothing uses the project, or when you forced it past what did; a change
  made to the original while it copies all the same — a file you save, a temp
  folder a build makes and removes, the log of a dev server a forced move went
  past — is brought across: fastf looks at the original again after the copy
  and copies what changed, up to three times, and what changes after that is
  carried into the moved copy when the original is removed. A program still
  running in the old folder keeps writing where it was started, though:
  restart it from the new place.
- **An empty folder at the target name gives way.** A cloud mount can leave
  one behind for a while after a folder is removed, and it holds nothing to
  lose; anything else there refuses the move, and says when it is a folder
  fastf is still removing.

A copy to another drive names each step as it happens and counts it. The live
line says what it is doing and how far it has got, and each finished step
leaves a line of its own:

```
  ✓ scanned 1473 entries
  ✓ checked the original's base
  ✓ copied 1301 files
  ✓ verified 2945 entries
  ✓ published PROJECT_INFO.md
  ✓ set the original aside 2946 entries
  ✓ checked the old copy 2946 entries
  removing the old copy  312 of 1473 entries
```

Copying also shows the bytes. Removing the old copy takes longest on a cloud
mount, where every entry is a request to the service.

**Only what fastf cannot fix stops a move**, and it says what and what to do:
no permission where it has to write or remove, **something using the project**
(below — `--force` goes past it), **on Windows, a program holding anything in
the project at all** — Windows will not move a folder while anything in it is
open, a file whatever its sharing or a folder a console works in, so the
original could never be set aside: `powershell (pid 7152) has src\main.txt
open`, or `a program is working in src` for a console — a full drive, a
read-only one, a name the drive will not take. Most of the rest is
waited out: an input/output error or a lock a moment long is asked again with
a growing pause. A mount that stops answering is waited for too, until the same
mount is back: a network or FUSE mount such as rclone or sshfs, whose calls then
fail with errors like "not connected". A move whose mount stays gone for two
minutes after its copy is under way **pauses**, keeping what it copied; moving
the project again, or `fastf reconcile` once the mount is back, takes the copy
over and copies only what is missing.

A drive that is unmounted is not that case. Its folders no longer exist, and
the filesystem says so at once: "No such file or directory". fastf reads that
as an answer and not as a silence, so the move fails within a second with that
error and does not wait. The original is untouched. With the target
unmounted, the half-made copy stays on the target until `fastf reconcile` rolls
it back once the drive is back, and with the source unmounted nothing is left on
the target. Move the project again when the drive is back.

On Linux the error says which drive went away and that the original was left as
it was. That works for a drive named in `/etc/fstab` that is no longer mounted. It
also works for a pulled stick that is still listed as mounted, however it was
mounted. A `copy-to` says the same.

**Before a byte is copied**, a cross-filesystem move checks what would
otherwise stop it at the end, and names every problem it finds at once:

- entries it cannot copy — a socket, a pipe, a device, an entry the filesystem
  lists but will not let it examine, a different filesystem mounted inside the
  project;
- that it can write and rename in the source base, by trying — a read-only
  base, or a share you can only read, is refused, since a move has to remove
  the original afterwards (`fastf copy-to` copies without removing);
- that the source base shows a link as a link — see *mounts that resolve
  links* below;
- that the target has room, when its filesystem says;
- that the target can hold every name and every file. All of it is named in
  one refusal, each name in quotes so that a space at the end shows:
  - a drive that ignores case is asked so, and the project's names are
    checked against each other;
  - on a FAT or an exFAT drive, the names it cannot keep are found in the
    record. It refuses the characters Windows refuses in a name. Under Linux
    it also drops a dot at the end, so the name would land as another one, and
    a FAT drive does not keep a space at the end;
  - on a FAT drive, a file of 4 GB or more, since FAT holds no more than 4 GB
    less one byte in a file;
  - every folder and link is made before any content is copied, so a drive
    that will not hold one says so.

  A file name that a drive refuses for another reason is found when that file
  is reached, still before anything is published. Each file is written exactly
  once, which is what a cloud mount needs: it uploads every write.

**Why no folder on the target is renamed.** A cloud mount such as rclone with
a cache uploads in the background, and renaming a folder while its uploads are
still in flight can land some of them at the old path; the mount's own view
shows nothing wrong. On a Google Drive mount, a finished copy renamed into
place left three files of the project under the folder it had just left.
Writing the copy in its final place, with `PROJECT_INFO.md` last, means there
is nothing to misplace.

**Why the original leaves in one step before it is removed.** Removing a
folder is not one step: anything that stops it part of the way — a read-only
folder inside, a file another program holds open, a dropped network connection
— would leave part of the project where it was, still holding its
`PROJECT_INFO.md`, so still listed as the project. So the original first leaves
the library in one step that either happens or does not, and only then is the
rest removed:

- On a local disk, sshfs, SMB or NFS it is **renamed** beside itself to a
  hidden `.fastf-moved-<operation-id>` folder.
- On a **cloud mount** (rclone — on Windows too, where its WinFsp drive calls
  itself `FUSE-rclone` — or a mount fastf does not know) a folder rename
  is a copy and a delete for every file in it — twelve minutes for one web
  project on an S3 bucket — and moves uploads still in flight to the old path.
  There the original is **emptied where it stands**: a small note
  `.fastf-moved-<operation-id>.json` beside it names the move, its
  `PROJECT_INFO.md` goes first, which takes it out of the library, and the rest
  follows. Its folder name stays taken until it is empty.

**What is left of the original is merged, not just deleted.** Every entry is
looked at once, and removed only when the moved copy holds it:

- something the moved copy is missing — a cloud mount that misplaced an upload,
  a file deleted there since — is put back into it from the original first;
- something that changed in the original since it was copied — a log line the
  dev server wrote a moment before the move finished — replaces the moved
  copy's version, when that one is untouched since the move and it is within
  the hour after it;
- something new in the original is copied across;
- a file whose size agrees and whose time alone moved (a cloud mount's rename
  can do that) is compared byte for byte before it is called changed.

What is left afterwards is exactly what needs you: a file changed both in the
original and in the moved copy since the move, or one that the moved copy holds
as something else. Only those stay, hidden, with the move's record, and the
report names each one; everything else is gone. Nothing is removed that exists
nowhere else, you can go on working in the moved copy while a cleanup waits,
and a moved copy restored from a backup taken before the move keeps the
original's version of what it holds older. `PROJECT_INFO.md` is never written
into the moved copy: its own is the project's.

If the original cannot leave at all — on Windows, a program opened something
in it while the move was copying — the move reports that **the original is
still there, whole, and fastf removed nothing**, and which program holds it.
The moved copy is complete and is the project. Once the program lets go,
`fastf reconcile` (or the app, by itself) finishes the move without copying
again. If removing the old copy stops part of the way, what is left is hidden,
never listed as a project, and everything in it is also in the moved copy;
`fastf reconcile` finishes it.

Copy moves keep what `mv` keeps: regular-file contents, directory topology,
links, and every file's and folder's permission bits (on Windows, the
read-only attribute) and modification and access times. A read-only folder
inside the project is made read-only again after its files have arrived. The
project folder itself keeps the target's default permissions, and its time is
the move's, since the move rewrites its `PROJECT_INFO.md`. They do not promise
hashes, ACLs, ownership, extended attributes, sparse layout, hard-link
relationships (hard-linked files arrive as separate files), or storage-level
durability. The checks are intended to prevent
application mistakes and ordinary interrupted copies; hardware failure, power
loss, bit rot, and storage corruption belong to the filesystem and backups.

**Mounts that resolve links.** fastf can only see what the filesystem shows
it. A network mount that follows links on the server — sshfs's
`follow_symlinks` option — shows a link as whatever it points to: a copy would
take in the target's content in the link's place, and removing the original
would delete through it. The source-base check makes a link and reads it back,
so on such a mount the move is refused and names the option; mount it without
that option. Every removal asks the same question first — `fastf delete`, and
reconcile removing a set-aside original or a deleted project's hidden folder —
and on such a mount removes nothing. A Samba share that follows links for a client without unix
extensions behaves the same way but cannot be checked, because the client
cannot make a link there to read back — mount it with unix extensions, or move
on the server.

sshfs has a second default in the way: `contain_symlinks` refuses to read any
link that is absolute or climbs with `..` — which is every link in a
`node_modules/.bin`. fastf cannot copy a link it cannot read, so the move names
each one and suggests mounting with `-o no_contain_symlinks`. For moving
projects over sshfs, mount with that option and without `follow_symlinks`.

## A project something is using

A move, a rename and a delete take a folder away from its path, and whatever
used it there goes on using the old path: a container started with a folder
of the project mounted makes it again, empty, the next time it starts; a dev
server writes into a copy that is about to be removed; a service whose unit
names the folder fails at the next boot. So **fastf asks what uses the folder
first, and does not go ahead until you say so**:

```
$ fastf move ID0047 archive --yes
error: ID0047 is in use, so it was not moved:
  node (pid 4242) is working in src
  python3 (pid 5150) has data/session.db open for writing
  podman (pid 7001) has v2/addon/data mounted at /app/data
  coda.service (enabled, running) names it: WorkingDirectory=/home/user/Projects/2026-07-26_Shoot_ID0047
stop them, then move it again
hint: --force moves it anyway, and the result names what used it: `fastf move ID0047 archive --yes --force`
```

It is one question, asked the same way of everything, from what the operating
system says about its processes, mounts and services — never of a tool by
name, so a container runtime, a database or a server fastf has never heard of
is seen the same way. It is asked of the same-filesystem rename as much as of
a copy: a program working in the folder follows a rename, but nothing that
names the path does.

**What counts**, on Linux:

- a program working in the folder, holding a file in it open (for writing or
  not), running from it, with a library or another file of it loaded, or
  started with a path inside it among its arguments (`--config=…/c.toml`,
  `-v …/data:/app/data`, a script in it);
- a container, a sandbox or a service that mounts a folder from inside the
  project — read from its own mount table, whoever runs it — and a bind of
  one somewhere else on this machine;
- another filesystem mounted inside the project;
- a systemd unit file — yours or the system's, and the ones generators write,
  such as Podman's Quadlet containers — that names the folder (by its path or
  as `%h/…`), or is a link into it, whether the unit runs now or something
  starts it later. Only the files systemd loads count: a unit file or a
  drop-in that one of the same name in a folder systemd reads first hides
  does not;
- processes fastf could not look at at all, because every reader it had was
  held up by processes that did not answer — `68 processes were not looked
  at: the ones before them did not answer`. Rare, and fastf does not go
  ahead without having looked; try again in a moment.

**What never counts**: fastf itself, and whoever asked — the shell that typed
the command, the agent that ran it, the app and the terminal it runs in — and
every process above them, and what the command is piped to or from
(`fastf move … | tail`). A job records that chain when it starts, so its own
look leaves it out too.

**What is only a note** in the result:

- a shell whose prompt is in the folder — `bash (pid 1234) has its prompt in
  the old folder; cd to the new one`; what it started is judged on its own;
- a terminal: a program that is not a shell, has a shell among its children
  (wherever that shell is), and is tied to the folder only by working in it
  or by having been started with the folder itself — a terminal window
  opened there (fastf's own `t` opens one), a tmux or screen server started
  there, a file manager's terminal panel, `npm run dev` with its `sh -c
  vite`: `konsole (pid 4410) has a terminal in the old folder`. What runs in
  the shell is judged on its own, so the dev server `npm run dev` started
  still keeps the project from moving;
- a program opened on the folder and holding nothing of it — a file manager
  or a viewer whose only tie is the folder itself among its arguments, such
  as the window fastf's own *Reveal* opens: `dolphin (pid 5981) was opened on
  the folder; it shows the old one`. Started with the folder and also working
  in it, holding a file of it or running from it, it counts, and so does
  another user's program started with the folder, whose files fastf cannot
  see;
- a unit that is disabled, stopped and started by nothing;
- a unit file that could not be read within a second and a half — a link
  onto a mount that stopped answering, say: `coda.service's file did not
  answer: …`;
- a process that did not answer within five seconds — one stuck behind a
  mount that stopped answering, say: fastf names it rather than wait for it.

**Going ahead anyway.** `--force` on `move`, `rename` and `delete`, or
*Move anyway* in the app, goes past what uses the folder: the result names each
thing it went past and what to do about it, and `fastf.log` keeps one line —
`forced the move of ID0047 past what used it: …` — since a job's own record is
pruned after thirty days.

On a terminal, the command line lists what uses the folder and asks `Move
anyway?` (no unless you say yes) in place of its usual question; `fastf delete`
still asks for the word `delete` after `Delete anyway?`. With `--yes` and no
`--force` it refuses, lists what uses the folder and names the command that
goes past it — what a script or an agent reads — and starts nothing. Without a
terminal and without `--yes`, it says to pass `--yes --force`. The app asks
before it starts the move, the delete or the rename: `ID0047 is in use`, what
uses it in a sentence, and *Move anyway*, *Move the 3 others* (when only some of
the marked projects are in use) or *Cancel*.

The job asks again, under the library's lock, before anything changes, and
that look is the one that decides: something that started using the folder
since the question was asked refuses the job the same way. A move that paused
waiting for a mount is asked before it goes on: while its folder is in use,
`fastf reconcile` leaves its copy and its record as they are, lists it as
*in use* with what uses it, and goes on once nothing does; `!` lists it as
waiting. Stop what uses it, or move the project again with `--force` (in the
app, *Move anyway*), which goes on from the copy.

**What it cannot see.** Linux shows a user only their own processes' folders
and files: another user's — root's, a system service's — are seen by their
arguments and their mounts alone. A root container working in a folder it
mounted from above the project — all of `~/Projects`, say — is not seen.

**On Windows** nothing is asked before the rename: Windows itself will not
rename or remove a folder while anything in it is open, and fastf names what
holds it, as above. `--force` cannot go past that, and changes nothing there.

## Copies, and two bases holding one ID

`fastf copy-to <query> <folder>` copies a project out of the library, keeping
its `PROJECT_INFO.md` — and therefore its ID — unchanged. The destination must
be outside every configured base, so a copy can never make a duplicate inside
one library.

A copy is made the way a move to another drive is made, with a private
`.fastf-transactions/` staging tree under the destination:

- the room and name checks run first;
- every path, type, size and link target is verified against a manifest;
- the source must not have changed while it copied;
- the copy is published in one step.

A copy removes nothing, so it needs no write access to the original. A
cancelled copy removes its own staging tree. A destination inside a base is
refused, and the message names that base.

Adding that folder as a base afterwards is the supported case, and it lists
both rows. Discovery is a union over the bases and does not dedupe, which is
what makes that work: the BASE column tells them apart, `s` sorts by base, and
the bases panel (`b`) shows either one alone. A query that matches both is reported as ambiguous, naming
the bases rather than telling you to be more specific about an ID that is
already exact.

Each row acts on its own. Every mutation revalidates the project by **path and
ID together** before touching anything, so tagging, renaming, moving or deleting
one copy cannot reach the other. The global counter is unaffected: the same ID
twice is still the same highest ID.

## Process-crash recovery

```bash
fastf reconcile
```

A journal authorizes only paths fastf can derive and validate. For
deferred creates, the journal stores a template slug and source/destination
paths relative to the template and new project. Reconciliation resumes missing
deferred files only when identity, type, and byte-length checks pass, then clears
the project's provisioning flag before removing the journal. A provisioning
flag without a usable journal is reported for manual inspection.

**A move, a copy, a delete and a reconcile each run in a process of their own**
— a *job* — started by the app or the command line and followed by it, but
not owned by it. Closing the terminal, quitting the app or killing either
leaves the job to finish, and any fastf started meanwhile sees it: `fastf jobs`
lists it, `L` in the app shows it. A job killed itself (a power cut, a
`kill -9`) leaves its record, and `fastf reconcile` finishes it by the table
below. While a job runs, reconcile leaves its records alone and the header does
not count them as needing attention.

A move holds the library's lock only until the original is set aside;
removing the old copy — the slow part on a cloud mount, one request per entry
— runs after, so a tag or a note added meanwhile lands at once. A change made
while the move still copies waits for it, and says which job it waits for.

When nothing has moved for 5 seconds the job's line says so, as in `no
answer from /mnt/cloud for 42 s; fastf waits for it`.

Cross-filesystem moves use a private transaction beneath the target base:

- `Copying`: the source is authoritative. A folder at the destination without
  `PROJECT_INFO.md` is fastf's own unfinished copy, and goes with the record;
  one that already holds the project's `PROJECT_INFO.md` was published the
  instant before the crash, and the move is finished from there.
- A record from an older fastf that staged the copy inside the transaction
  folder is finished too. Any file left in that folder is moved into place and
  never deleted.
- `CleanupPending`: the original is still at its path. Reconcile checks that
  it and the moved copy are both still this project, sets it aside, and merges
  it away as above.
- `Retired`: the original has been set aside. Reconcile merges what is left of
  it. More than an hour after the move, and for anything that came back after
  it was gone, the merge only removes what the move recorded, unchanged and in
  the moved copy, and writes nothing into the moved copy. If the moved copy
  has since gone, the old copy may be the only one left, and reconcile says
  where it is and how to rename it back.

A move that an older fastf left half done may have deleted part of its
original already. Reconcile finishes it when what is left is exactly what the
move recorded, and otherwise lists what differs. A move another machine began
is reported, never acted on: the source path it names means something else
here. That includes a move fastf began under Windows on a drive Linux mounts
too, and the other way round.

An interrupted **rename** is finished too. A change of capitals alone goes
through a temporary `.<name>.fastf-case` folder, because a filesystem that
ignores case would say the new name already exists. If fastf is killed in the
middle, nothing lists that folder. `reconcile` gives it the name the rename was
taking it to and reports it as `restored`. If something else has taken that
name, it says so and changes nothing. `reconcile` never removes a file merely
because its name ends in `.tmp` or `.part`.

Hidden folders fastf leaves beside the projects are handled too. A set-aside
original with no record left is finished by content: one holding nothing but
empty folders is removed, and otherwise everything in it that the project it
held (found by its ID) holds the same, byte for byte, is removed and the rest
kept and named; when fastf cannot find that project it keeps all of it and
says it may be the only copy. A deleted project's `.fastf-deleted-*` folder is
removed (you confirmed the delete), and so is a move's `.fastf-probe-*`
folder.

**A delete on a cloud mount** empties the folder where it stands, like a move's
original: a `.fastf-deleted-<operation-id>.json` beside it lists everything the
project held when you deleted it, its `PROJECT_INFO.md` goes first, and then
only what the list names — anything a program wrote there after the delete
began is kept, and named.

**A record is never lost while anything it owns is left.** fastf counts
something as gone only when the filesystem says "nothing there"; a mount that
answers with an error — dropped, restarting, not answering — says nothing, and
the record waits for it. Reconcile then reports the move as **waiting for a
base to answer**, changes nothing, and finishes it once the base is back. A
record kept on a drive that is unplugged goes away with the drive and is listed
again once the drive is back. fastf also keeps a small index of every record in its data folder, so a record in a
base you have since removed from `bases`, or beside a `copy-to` destination, is
still found and finished.

On an rclone mount a removed folder can come back: an upload still queued in
rclone's cache lands after the removal — a note saved a moment before the move
is the usual one. There, the record of a move — or of a delete — stays for ten
minutes after its old copy is removed; a reconcile in that time removes
whatever came back, and one after it clears the record. The app runs that one
itself once the ten minutes are up (`!` lists the old copy as waiting until
then; the header counts nothing for it), and an old copy the mount put back
is never listed as the project a second time meanwhile.

A rename that stopped part of the way — an S3 bucket through rclone renames
object by object — leaves part of the original at its path and part at its
hidden name. Both are the move's own: reconcile merges the hidden part, then
removes what is left at the original's path where it is what the move
recorded, and clears the record only after both.

Every line reconcile prints names the project, its transaction and what is on
disk. Missing configured bases, identity mismatches, malformed journals, and
unknown states are reported without mutation. Reconciliation is idempotent,
and the next pass notices anything you settle yourself in the meantime.

**Create and move markers from a much older fastf are only listed.**
`reconcile` never parses one or deletes anything it names. Inspect both places
it names before you remove it by hand.

## What fastf promises

fastf is a local, single-user tool for self-contained trees of ordinary
directories, regular files and links. It has two surfaces, the command line and the
guided app, and no network surface at all. Its commands may wait behind one
coarse mutation lock per data folder; it does not coordinate simultaneous
writers on two computers, so two machines writing one shared base at the same
moment can mint the same ID.

**What it starts.** fastf runs other programs on your behalf in six places,
all of them configuration rather than input: a template's `post_create`
commands, your editor, your agent (`fastf agent`, the `agent` key), the file
manager for Reveal, a clipboard tool (`wl-copy`, `xclip`, `xsel`, `clip`,
`pbcopy`), and — unix only — a terminal emulator plus `notify-send`. It also starts itself: a move, a copy, a delete
and a reconcile each run as a copy of fastf, detached from the terminal, with
nothing on its command line but the job it is to read from the data folder. On
Linux with a systemd user session it is started through `systemd-run --user
--scope`, so it belongs to no other program's unit: a desktop launcher that
stops the app's unit when the app quits does not stop the move with it. The emulator is started only when fastf has been
asked for something interactive and can prove nothing can read its output, and
it is given fastf's own arguments as arguments, never through a shell. To find
a program you named, fastf may ask your own shell (`$SHELL -i -c`) once for its
`PATH`, in a session of its own and for five seconds at most; that shell reads
your rc files as a terminal tab does.

**What it trusts.** One OS account. Bases, templates, `config.toml`, the
counters and the caches are your own files and are trusted as content — a
template's `post_create` commands run with your privileges, which is the
feature. Two things are enforced anyway, because they are the routes by which
a file that travels could start naming somewhere it should not: a cache entry
can only ever point at a direct child of its own base (above), and a write
fastf performs beneath a root it controls — a new project, an apply target, a
template's `files/` — never follows a link, junction or reparse point that is
already there. The path text cannot escape its root, and the filesystem
beneath it is checked component by component immediately before each write.

**What a move or copy does not promise.** Hashes, ACLs, ownership,
extended attributes, sparse-file layout, hard-link relationships and
storage-level durability are outside the contract; permission bits and times
are kept, as `mv` keeps them. Links are reproduced by
their target text; sockets, pipes and device files are refused before anything
is copied. A filesystem that hides links (a mount that resolves them on the
server) is outside what fastf can see — the move checks for the one kind it can
detect. Process-crash recovery is in scope; hardware failure, power loss, bit
rot and storage corruption remain the job of the filesystem and your backups.

**What stays compatible.** Command-line flags, `config.toml`, templates,
`PROJECT_INFO.md` and the caches stay compatible within a major version.
Refusing input that was once accepted but unsafe does not count as a break.

## Onboarding folders fastf did not create

See `fastf register` in the [CLI reference](cli.md#registering-existing-folders). In short: it writes a `PROJECT_INFO.md` into an existing folder, recovering an `ID####` token from the folder name when present, and `--recursive` onboards a whole base's children in one pass.
