use fastf::{bootstrap, cli, tui};

/// The static musl build allocates through mimalloc; why is beside the
/// dependency in `Cargo.toml`.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use anyhow::Result;
use clap::{Parser, Subcommand};

// ---------------------------------------------------------------------------
// CLI definition
// ---------------------------------------------------------------------------

#[derive(Parser)]
#[command(
    name = "fastf",
    about = "Fast Folder Creator — a full-screen app and a command line for template-driven project folders",
    long_about = "fastf creates structured project folders from YAML templates.\n\
\n\
Templates define a folder structure, placeholder files, and variables (text inputs\n\
or select menus). Each project gets an auto-incrementing ID and a PROJECT_INFO.md\n\
that holds its description, tags, dated notes and todo list. A todo may end in\n\
@owner, a name you write for yourself to say who it is with (an agent, a client,\n\
your own hat), and the desk lists every project's next todo by that owner.\n\
Templates, config, and counters live in one data folder: next to the binary when\n\
a config.toml sits there (portable mode), otherwise in your user config\n\
directory. See `fastf paths`.\n\
\n\
Getting started:\n\
  fastf                        # the guided app: your whole library, on one screen\n\
  fastf new                    # pick a template and fill in variables\n\
  fastf open 47                # reveal a project's folder, by id or name\n\
  fastf todo add 47 \"cut the first minute @claude\"   # a todo, with its owner\n\
  fastf desk                   # every project's next todo, grouped by owner\n\
  fastf hat sales              # the owner name for your own todos\n\
  fastf agent 47               # run the configured agent in a project's folder\n\
  fastf peek 47                # a short summary of one project\n\
  fastf template list          # see available templates\n\
  fastf template new           # create a new template interactively\n\
  fastf paths                  # where fastf keeps its data\n\
  fastf config show            # view current settings",
    version,
    propagate_version = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new project from a template
    #[command(after_help = "Examples:\n  \
            fastf new                                    # interactive: pick template, fill vars\n  \
            fastf new music-video                        # use named template, fill vars interactively\n  \
            fastf new music-video --dry-run              # preview without creating anything\n  \
            fastf new music-video --artist=\"Ariana Grande\" --title=Lullaby\n  \
            fastf new music-video --base-dir=/mnt/projects/clients   # create in another base\n  \
            fastf new music-video --yes --artist=\"Bad Bunny\"   # flags + vars in any order\n\n\
            Variables must use = syntax: --artist=\"Bad Bunny\", not --artist \"Bad Bunny\".\n\
            Every flag above works before OR after the template slug, and a --word that is\n\
            neither a declared flag nor a --key=value pair is refused, not ignored.")]
    New {
        /// Template slug to use. Run 'fastf template list' to see available templates.
        /// Prompts interactively if omitted and no default-template is configured.
        template: Option<String>,

        /// Show what would be created without writing anything to disk
        #[arg(long)]
        dry_run: bool,

        /// Override the base directory for this project only (ignores config base-dir)
        #[arg(long)]
        base_dir: Option<String>,

        /// Suppress file-content previews in the dry-run / confirm output
        #[arg(long)]
        no_preview: bool,

        /// Skip post-create actions (git init / reveal / editor / custom commands)
        #[arg(long)]
        no_post: bool,

        /// Skip the confirmation prompt (for scripts). Implies --no-preview is honored.
        #[arg(short = 'y', long)]
        yes: bool,

        /// One line saying what the project is, shown in every list (change it later with 'fastf desc')
        #[arg(long, value_name = "TEXT")]
        description: Option<String>,

        /// Variable values as --slug=value flags (e.g. --artist="Ariana Grande" --title=Lullaby).
        /// Run 'fastf template show <slug>' to see a template's variables.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },

    /// Manage templates (list, create, edit, delete, from-folder)
    Template {
        #[command(subcommand)]
        action: TemplateAction,
    },

    /// View and edit fastf configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },

    /// Manage the global auto-increment project ID counter
    Id {
        #[command(subcommand)]
        action: IdAction,
    },

    /// List recent projects — opens the guided app on them by default
    #[command(
        after_help = "By default, `fastf recent` opens the guided app with these projects on\n\
        screen (the flags shown as a filter chip Esc takes off), where every verb is a\n\
        key away. Pass --plain (or pipe stdout) to get the plain list for scripts.\n\n\
        Examples:\n  \
            fastf recent                           # the app, on the recent projects\n  \
            fastf recent --plain                   # non-interactive list (script-friendly)\n  \
            fastf recent --plain --limit 5\n  \
            fastf recent --template music-video\n  \
            fastf recent --since 2026-01-01\n  \
            fastf recent --tag draft               # only projects with this tag\n  \
            fastf recent --base archive            # only one base's projects"
    )]
    Recent {
        /// Max number of projects to show (default: from config recent-limit, or 20)
        #[arg(long)]
        limit: Option<usize>,

        /// Only show projects created from this template slug
        #[arg(long)]
        template: Option<String>,

        /// Only show projects created on or after this date (YYYY-MM-DD)
        #[arg(long)]
        since: Option<String>,

        /// Only show projects that have this exact tag
        #[arg(long)]
        tag: Option<String>,

        /// Only show projects in this base, by its label or its full path
        #[arg(long)]
        base: Option<String>,

        /// Print the plain list and exit instead of entering the interactive picker.
        /// Auto-engages when stdout is not a TTY (e.g. piping to grep or a file).
        #[arg(long)]
        plain: bool,

        /// Print the matches as JSON — an array, one object per project
        #[arg(long, conflicts_with = "plain")]
        json: bool,
    },

    /// Open a previously created project folder in the system file manager
    #[command(
        after_help = "The query is matched against (in order): exact ID, the ID's\n\
        number, ID prefix, then case-insensitive substring of the project name.\n\n\
        Examples:\n  \
            fastf open ID0047\n  \
            fastf open 37                          # the ID number (finds ID0037)\n  \
            fastf open 0047                        # ID prefix match\n  \
            fastf open lullaby                     # name substring match"
    )]
    Open {
        /// Project ID (e.g. ID0047), ID prefix, or name substring
        query: String,
    },

    /// Copy a project's folder path to the clipboard
    #[command(
        after_help = "Says which clipboard tool it used, and prints the path instead\n\
        when the system has none.\n\n\
        For `cd \"$(fastf path api)\"` use `fastf path`, which prints the bare\n\
        path and nothing else. `fastf paths` (plural) is unrelated: it shows\n\
        where fastf keeps its own data.\n\n\
        Examples:\n  \
            fastf copy ID0047\n  \
            fastf copy 47                          # the ID number\n  \
            fastf copy lullaby                     # name substring match"
    )]
    Copy {
        /// Project ID (e.g. ID0047), ID number, ID prefix, or name substring
        query: String,
    },

    /// Copy a project's folder to somewhere outside your bases, keeping its ID
    #[command(after_help = "The copy is the same project on another drive: its\n\
            PROJECT_INFO.md, and its ID, are copied unchanged. Point a base at that\n\
            folder later and both list, told apart by the BASE column.\n\
            \n\
            The destination must exist and must be **outside** every configured\n\
            base. Two projects with one ID inside one library is a library that\n\
            cannot answer \"which one\", and it would be made by a keystroke.\n\
            \n\
            Links are refused, as they are for a cross-drive move: a symlink or a\n\
            junction cannot be reproduced faithfully somewhere else. The original is\n\
            never touched, and Ctrl-C leaves nothing behind but the copy's own\n\
            private transaction, which it removes.\n\
            \n\
            `fastf copy` (no dash) is unrelated: it puts a path on the clipboard.\n\
            \n\
            Examples:\n  \
            fastf copy-to ID0047 /mnt/backup\n  \
            fastf copy-to lullaby ~/archive --yes")]
    CopyTo {
        /// Project ID (e.g. ID0047), ID number, ID prefix, or name substring
        query: String,

        /// An existing folder outside every configured base
        destination: String,

        /// Skip the confirmation prompt
        #[arg(long)]
        yes: bool,

        /// Start the copy and return at once; `fastf jobs` follows it
        #[arg(long)]
        detach: bool,
    },

    /// Print a project's folder path on stdout, and nothing else
    #[command(
        after_help = "Prints the path followed by a newline, with no colour and no\n\
        decoration, so it can be substituted straight into another command.\n\n\
        To put the path on the clipboard instead, use `fastf copy`. `fastf paths`\n\
        (plural) is unrelated: it shows where fastf keeps its own data.\n\n\
        Examples:\n  \
            cd \"$(fastf path api)\"\n  \
            fastf path ID0047\n  \
            fastf path 47                          # the ID number"
    )]
    Path {
        /// Project ID (e.g. ID0047), ID number, ID prefix, or name substring
        query: String,
    },

    /// Open a terminal window at a project's folder
    #[command(
        after_help = "Opens the terminal named by the `terminal` config key, else\n\
        $TERMINAL, else probes the known emulators. `terminal = \"none\"` only\n\
        disables the automatic relaunch, not this explicit request.\n\n\
        Examples:\n  \
            fastf term ID0047\n  \
            fastf term 47                          # the ID number\n  \
            fastf term lullaby                     # name substring match"
    )]
    Term {
        /// Project ID (e.g. ID0047), ID number, ID prefix, or name substring
        query: String,
    },

    /// Start the configured agent in a project's folder
    #[command(
        after_help = "Runs the `agent` config key — one shell line, as a post-create command\n\
        is: `claude`, `codex --full-auto`, `claude \"$(fastf peek .)\"` —\n\
        with the project as its working folder and FASTF_PROJECT_PATH set, in\n\
        the terminal this was typed in, and exits with the agent's status. From\n\
        a desktop launcher it opens a terminal window and runs there.\n\n\
        Examples:\n  \
            fastf config set agent claude\n  \
            fastf agent ID0047\n  \
            fastf agent lullaby                    # name substring match"
    )]
    Agent {
        /// Project ID (e.g. ID0047), ID number, ID prefix, or name substring
        query: String,
    },

    /// Move a project folder into another configured base
    #[command(
        name = "move",
        about = "Move a project folder into another configured base directory",
        long_about = "Move a project's folder from its current base into another configured base\n\
            (base_dir or one of the `bases` list), keeping the folder name. Targets are\n\
            restricted to configured bases so the moved project stays discoverable.\n\n\
            Only the operating system's cross-device error enables the copy fallback.\n\
            It uses a private target-base transaction, copies every regular file and\n\
            empty directory, verifies exact paths/types/byte lengths plus unchanged\n\
            source metadata, publishes atomically, and only then removes the source.\n\n\
            A project something is using is not moved: a program working in it or\n\
            holding a file open, a container or sandbox mounting part of it, a service\n\
            that names it. The refusal names each one; --force moves it anyway.",
        after_help = "Examples:\n  \
            fastf move ID0047 /mnt/projects/archive   # by full base path\n  \
            fastf move ID0047 01_PROJECTS             # by base folder name\n  \
            fastf move lullaby                        # interactive base picker (TTY)\n  \
            fastf move ID0047 archive --yes --force   # even while something uses it"
    )]
    Move {
        /// Project ID (e.g. ID0047), ID prefix, or name substring
        query: String,

        /// Target base — full path or its folder name. Omit to pick interactively.
        base: Option<String>,

        /// Skip the confirmation prompt (for scripts).
        #[arg(short = 'y', long)]
        yes: bool,

        /// Move it even when something is using the folder — a program working in it or
        /// holding a file open, a container or sandbox mounting part of it, a service that
        /// names it. What used it is named in the result.
        #[arg(long)]
        force: bool,

        /// Start the move and return at once; `fastf jobs` follows it
        #[arg(long)]
        detach: bool,
    },

    /// Rename a project's folder on disk
    #[command(
        after_help = "The folder is renamed in place and the library's index updated; the project's\n\
        ID and metadata do not change. Without a name, the current one is offered to edit.\n\
        A folder something is using is not renamed; --force renames it anyway.\n\n\
        Examples:\n  \
            fastf rename ID0047 2026-07-16_Spring_Campaign_v2_ID0047\n  \
            fastf rename lullaby                    # edit the current name in a prompt\n  \
            fastf rename ID0047 New_Name --yes      # no confirmation (for scripts)"
    )]
    Rename {
        /// Project ID (e.g. ID0047), ID prefix, or name substring
        query: String,

        /// The new folder name. Omit to edit the current one interactively.
        name: Option<String>,

        /// Skip the confirmation prompt (for scripts).
        #[arg(short = 'y', long)]
        yes: bool,

        /// Rename it even when something is using the folder — a program working in it or
        /// holding a file open, a container or sandbox mounting part of it, a service that
        /// names it. What used it is named in the result.
        #[arg(long)]
        force: bool,
    },

    /// Forget a project: remove its PROJECT_INFO.md and leave the files
    #[command(
        after_help = "Only PROJECT_INFO.md is removed — the folder and everything else in it stay\n\
        exactly where they are. `fastf register` brings it back.\n\n\
        Examples:\n  \
            fastf unregister ID0047\n  \
            fastf unregister ID0047 --yes           # no confirmation (for scripts)"
    )]
    Unregister {
        /// Project ID (e.g. ID0047), ID prefix, or name substring
        query: String,

        /// Skip the confirmation prompt (for scripts).
        #[arg(short = 'y', long)]
        yes: bool,
    },

    /// Delete a project's folder and everything inside it
    #[command(
        after_help = "Permanent: there is no trash. Without --yes it names the folder and asks you\n\
        to type the word `delete`, exactly as the guided app does. A folder something is\n\
        using is not deleted; --force deletes it anyway.\n\n\
        Examples:\n  \
            fastf delete ID0047\n  \
            fastf delete ID0047 --yes               # no confirmation (for scripts)"
    )]
    Delete {
        /// Project ID (e.g. ID0047), ID prefix, or name substring
        query: String,

        /// Skip the confirmation (for scripts).
        #[arg(short = 'y', long)]
        yes: bool,

        /// Delete it even when something is using the folder — a program working in it or
        /// holding a file open, a container or sandbox mounting part of it, a service that
        /// names it. What used it is named in the result.
        #[arg(long)]
        force: bool,

        /// Start the delete and return at once; `fastf jobs` follows it
        #[arg(long)]
        detach: bool,
    },

    /// Rebuild the project-library cache by rescanning every base
    #[command(
        about = "Force a full rescan of every base and rewrite its .fastf-index.json cache",
        long_about = "Projects are discovered from each folder's PROJECT_INFO.md and accelerated\n\
            by a per-base .fastf-index.json cache that self-heals automatically. Run\n\
            `fastf reindex` only after EXTERNAL changes fastf can't observe — folders\n\
            moved or metadata hand-edited on another machine — to refresh the caches."
    )]
    Reindex,

    /// Recover scoped v2 operations and report obsolete pre-v2 markers
    #[command(
        about = "Recover scoped v2 operations and report obsolete pre-v2 markers",
        long_about = "Scoped v2 journals let `fastf reconcile` safely resume deferred creates,\n\
            discard unpublished move staging, or finish source cleanup after a\n\
            verified publication. Identity, configured-base, path, and manifest\n\
            checks must all pass before it mutates anything.\n\n\
            Pre-v2 markers contain arbitrary absolute paths, so reconcile never\n\
            parses them, copies through them, or deletes any path they name. It\n\
            lists each obsolete marker for manual inspection and leaves it plus\n\
            all related paths untouched. Reconciliation is explicit and idempotent."
    )]
    Reconcile {
        /// Start the reconcile and return at once; `fastf jobs` follows it
        #[arg(long, conflicts_with_all = ["list", "resolve"])]
        detach: bool,
        /// List what is unfinished — what fastf finishes, what waits for a
        /// base, what needs you — and change nothing
        #[arg(long, conflicts_with = "resolve")]
        list: bool,
        /// Settle one item that needs you: `--resolve <PATH> <ACTION>`, where
        /// ACTION is keep-moved, take-old, put-back, discard or finish
        #[arg(long, num_args = 2, value_names = ["PATH", "ACTION"])]
        resolve: Option<Vec<String>>,
        /// With `--resolve … discard`: discard without typing the word
        #[arg(long, requires = "resolve")]
        yes: bool,
    },

    /// Moves, copies, deletes and reconciles running now or lately
    #[command(
        about = "Moves, copies, deletes and reconciles running now or lately",
        long_about = "A move, a copy, a delete and a reconcile each run in a process of their\n\
            own, so closing the terminal or the app that started one never stops it\n\
            part of the way, and any fastf can follow it. `fastf jobs` lists them,\n\
            newest first; `watch` follows one (the newest running, by default) and\n\
            `cancel` asks one to stop — which undoes a move only until it has\n\
            published its copy. After that it finishes by itself."
    )]
    Jobs {
        #[command(subcommand)]
        action: Option<JobsAction>,
    },

    /// Show the log: every step of every move and reconcile, every warning
    #[command(
        about = "Show the log: every step of every move and reconcile, every warning",
        long_about = "The log is everything fastf did, one line per event, with a timestamp,\n\
            a level, the job it belongs to and the process that wrote it — every step\n\
            of a move with its count, every warning. It lives in the data directory\n\
            under logs/ and is rotated as it grows; `config set log-level` decides\n\
            how much it keeps. `fastf messages` is the short version: the sentences\n\
            fastf said to you."
    )]
    Log {
        /// How many events to show, newest last
        #[arg(short = 'n', long, default_value_t = 40)]
        lines: usize,
        /// Keep showing new events as they are written, until Ctrl-C
        #[arg(short, long)]
        follow: bool,
    },

    /// Show the messages fastf said, in the app and here, from every session
    #[command(
        about = "Show the messages fastf said, in the app and here, from every session",
        long_about = "Every status line the app showed and every outcome the command line\n\
            printed for a move, a copy, a delete or a reconcile, kept across sessions,\n\
            newest last. `fastf log` has everything else."
    )]
    Messages {
        /// How many to show, newest last
        #[arg(short = 'n', long, default_value_t = 20)]
        lines: usize,
    },

    /// Onboard an existing folder by writing its PROJECT_INFO.md (no folder is created)
    #[command(
        about = "Onboard an existing folder by writing its PROJECT_INFO.md (no folder is created)",
        long_about = "Adopt a pre-existing folder into fastf by writing a PROJECT_INFO.md, which\n\
            makes it discoverable (filesystem-as-truth). Use this for projects that\n\
            started before fastf, or were created outside it.\n\n\
            The ID is recovered from an `ID####` token in the folder name when present\n\
            (so a folder named `..._ID0030` keeps ID 30); otherwise a fresh ID is\n\
            minted from the self-healing counter.\n\n\
            With --template: prompts for that template's variables, writes a full\n\
            metadata file (frontmatter + tags incl. tag_from auto-derivation), and\n\
            optionally fills missing template structure (--apply) or renames the\n\
            folder to the template's naming_pattern (--rename).\n\n\
            Without --template: writes a minimal metadata file with\n\
            template = \"(registered)\". The folder is otherwise untouched.\n\n\
            With --recursive: writes a PROJECT_INFO.md into every direct child of\n\
            <path> that lacks one (use --dry-run to preview). The `created` timestamp\n\
            defaults to the folder's filesystem time; override with --use-today or\n\
            --created YYYY-MM-DD.",
        after_help = "Examples:\n  \
            fastf register ./old-project                         # minimal, no template\n  \
            fastf register ./old-project --template music-video --artist=X --title=Y\n  \
            fastf register ./old-project -t music-video --apply  # also fill template structure\n  \
            fastf register ./old-project -t music-video --rename # rename to naming_pattern\n  \
            fastf register ./old-project --use-today             # ignore folder mtime\n  \
            fastf register ~/Projects --recursive --dry-run      # preview a bulk import\n  \
            fastf register ~/Projects --recursive                # onboard every child"
    )]
    Register {
        /// Path to an existing folder to onboard (writes a PROJECT_INFO.md so it
        /// becomes discoverable). With --recursive, a base whose direct children
        /// are onboarded.
        path: String,

        /// Register every direct child of <path> that lacks a PROJECT_INFO.md.
        #[arg(long)]
        recursive: bool,

        /// Preview which folders would be registered, writing nothing.
        /// Only meaningful with --recursive (a single folder has nothing to preview).
        #[arg(long, requires = "recursive")]
        dry_run: bool,

        /// Template slug to attach (enables --apply and --rename). Omit for a minimal record.
        #[arg(short = 't', long)]
        template: Option<String>,

        /// After registering, run apply-style fill-in of missing template folders/files
        /// (requires --template). Existing files are never overwritten.
        #[arg(long, requires = "template", conflicts_with = "recursive")]
        apply: bool,

        /// Standardize the folder name by renaming on disk. With --template:
        /// renders the template's naming_pattern. Without --template: uses
        /// config.register_naming_pattern (default "{date}_{name}_{id}", where
        /// {name} is the sanitized current folder name). Confirms before
        /// moving unless --yes.
        #[arg(long, conflicts_with = "recursive")]
        rename: bool,

        /// Use today's date as the project's `created` timestamp
        /// (overrides the folder's filesystem time).
        #[arg(long, conflicts_with = "created")]
        use_today: bool,

        /// Explicit `created` date as YYYY-MM-DD (e.g. 2024-06-15).
        #[arg(long, value_name = "YYYY-MM-DD", conflicts_with = "recursive")]
        created: Option<String>,

        /// Skip confirmation prompts (PROJECT_INFO.md overwrite, rename).
        #[arg(short = 'y', long, conflicts_with = "recursive")]
        yes: bool,

        /// One line saying what the project is, shown in every list (not with --recursive)
        #[arg(long, value_name = "TEXT", conflicts_with = "recursive")]
        description: Option<String>,

        /// Variable values as --slug=value flags when --template is set.
        /// Same parsing contract as `fastf new`: vars use =; flags may appear in any order.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },

    /// Re-apply a template to an existing folder, adding missing folders/files
    #[command(after_help = "Existing files are never overwritten — only missing\n\
        folders and files are added.\n\n\
        Examples:\n  \
            fastf apply music-video ./old-project --dry-run\n  \
            fastf apply rust-project ./my-crate --artist=\"\" -y")]
    Apply {
        /// Template slug (see 'fastf template list')
        template: String,

        /// Target folder to augment
        target: String,

        /// Preview what would be added without writing anything
        #[arg(long)]
        dry_run: bool,

        /// Skip confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,

        /// Variable values as --slug=value flags (only used when templated files need interpolation)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },

    /// Add, remove, list, or re-derive tags on a project
    #[command(after_help = "Tags live in the YAML frontmatter of PROJECT_INFO.md.\n\
        Free-form tags are arbitrary strings.  Auto-derived tags follow\n\
        the `slug/value` convention (set via `tag_from:` in a template).\n\n\
        Examples:\n  \
            fastf tag add ID0047 draft urgent       # add free-form tags\n  \
            fastf tag remove ID0047 draft\n  \
            fastf tag list ID0047\n  \
            fastf tag reauto ID0047                 # re-derive from template tag_from")]
    Tag {
        #[command(subcommand)]
        action: TagAction,
    },

    /// Search projects by metadata fields and tags
    #[command(
        after_help = "Default mode: a bare term (no operator) does a case-insensitive\n\
        substring match across all variable values, tags, folder name,\n\
        template slug, template display name, and ID.  Multiple bare terms\n\
        AND together.  `path` is intentionally excluded.\n\n\
        Explicit operators (each clause ANDs with the rest):\n\
        \n  \
            key=value        exact match (case-insensitive)\n  \
            key=pat*         wildcard: pre*, *post, *mid*\n  \
            key>date         field is lexicographically after date\n  \
            key<date         field is lexicographically before date\n  \
            tag:value        exact tag match\n  \
            tag:pat*         tag wildcard, the same three shapes\n\n\
        Field names: id  template  template_name  created  folder  name  path\n\
        plus any template variable slug (e.g. artist=Aria*)\n\n\
        Examples:\n  \
            fastf search ariana                       # default: substring across fields\n  \
            fastf search ariana lullaby               # both terms must appear somewhere\n  \
            fastf search tag:draft\n  \
            fastf search tag:client/*\n  \
            fastf search template=music-video tag:draft\n  \
            fastf search artist=Aria* created>2026-01-01\n  \
            fastf search ariana template=music-video  # mix free + explicit\n  \
            fastf search tag:draft --plain"
    )]
    Search {
        /// Query clauses (e.g. tag:draft template=music-video artist=Aria*)
        #[arg(required = true)]
        terms: Vec<String>,

        /// Print non-interactive list (auto-engages when stdout is not a TTY)
        #[arg(long)]
        plain: bool,

        /// Print the matches as JSON — an array, one object per project
        #[arg(long, conflicts_with = "plain")]
        json: bool,
    },

    /// Everything fastf knows about one project
    #[command(after_help = "Examples:\n  \
            fastf show ID0047\n  \
            fastf show lullaby --json\n\n\
            The JSON carries the project's facts, its template variables, its\n\
            notes and its todos with the phase each sits under.")]
    Show {
        /// Project ID, ID prefix, or name substring
        query: String,

        /// Print JSON instead of the summary
        #[arg(long)]
        json: bool,
    },

    /// Show or set a project's one-line description
    #[command(
        after_help = "The description is one line under the project's name: what it is,\n\
        for whom, where it stands. Every list prints it, the app's pane edits\n\
        it, and 'fastf new --description' writes it at creation.\n\n\
        Examples:\n  \
            fastf desc ID0047                              # print it\n  \
            fastf desc ID0047 \"Music video for Lullaby, Indie, due in May\"\n  \
            fastf desc ID0047 --clear                      # remove it"
    )]
    Desc {
        /// Project ID, ID prefix, or name substring
        query: String,

        /// The new description (one line, at most 200 characters); omit to print the current one
        #[arg(conflicts_with = "clear")]
        text: Option<String>,

        /// Remove the description
        #[arg(long)]
        clear: bool,
    },

    /// Append a dated note to a project
    #[command(
        name = "note",
        after_help = "Three ways to supply the message:\n  \
            fastf note add ID0047 \"finished final mix\"   # inline\n  \
            fastf note add ID0047 -                       # read from stdin\n  \
            fastf note add ID0047                         # open $EDITOR"
    )]
    Note {
        #[command(subcommand)]
        action: NoteAction,
    },

    /// A project's task list
    #[command(
        name = "todo",
        after_help = "A task's number is its place in the file, counted from one over the\n\
            tasks alone — a `###` phase label is not a task and takes no number.\n\
            `list` shows each phase's open tasks with their numbers and folds the\n\
            done ones into one line, `✓ 2 done`; their numbers do not change, and\n\
            `list --all` prints every task with its number, in file order.\n\
            `done`, `edit` and `remove` read the list first and refuse a task\n\
            whose text changed meanwhile, rather than touch the wrong line.\n\n\
            A todo's line carries its owner and its dates, as\n\
            `- [ ] cut @claude added:2026-10-12T14:02:11Z`: `add` stamps\n\
            `added:`, `done` stamps `done:` and `--undo` takes it off, and a\n\
            trailing `@name` is the owner. A line written by hand without them\n\
            is a todo with no owner and no dates, and nothing fills them in.\n\n\
            Examples:\n  \
            fastf todo list ID0047\n  \
            fastf todo list ID0047 --all\n  \
            fastf todo add ID0047 \"colour grade\"\n  \
            fastf todo add ID0047 \"cut the first minute\" --phase \"Main Edit\"\n  \
            fastf todo add ID0047 \"cut the first minute @claude\"\n  \
            fastf todo add ID0047 \"call the label back\" --mine\n  \
            fastf todo owner ID0047 3 claude\n  \
            fastf todo done ID0047 3\n  \
            fastf todo done ID0047 3 --undo\n  \
            fastf todo edit ID0047 3 \"grade the colour\"\n  \
            fastf todo remove ID0047 3"
    )]
    Todo {
        #[command(subcommand)]
        action: TodoAction,
    },

    /// Print or set the hat: the owner name for your own todos
    #[command(
        after_help = "The hat is the owner name you use for your own todos, for example\n\
        @sales. When it is set, the desk\n\
        lists the todos with that owner under `yours`, `fastf todo add --mine`\n\
        gives new todos that owner, and the app's header shows it. It is the `hat`\n\
        configuration key; FASTF_HAT sets it for one shell without writing the\n\
        config file.\n\n\
        Examples:\n  \
            fastf hat                 # print the hat\n  \
            fastf hat sales           # set the hat to @sales\n  \
            fastf hat --off           # unset it"
    )]
    Hat {
        /// The owner name to set, with or without its `@`
        #[arg(conflicts_with = "off")]
        name: Option<String>,
        /// Unset the hat
        #[arg(long)]
        off: bool,
    },

    /// List every project as one line, grouped by the owner of its next open todo
    #[command(
        after_help = "Each project is one line: its first open todo, how long since anything in\n\
        the project was written, and `active` when a program is working in it. The\n\
        lines are grouped by that todo's owner: the hat (yours), each\n\
        other owner, no owner, and no open todo at all. Only the first open todo\n\
        of each project is listed, never every todo.\n\n\
        On a terminal it opens the guided app on its desk tab, carrying the group,\n\
        the order, the hat and --random; --plain and --json keep the list in the\n\
        terminal, as do --quiet, --template, --tag, --base and --every-base, and so\n\
        does a pipe.\n\n\
        The list leaves out the bases marked inactive in the app (b), and says how\n\
        many projects that left out; --every-base shows them, and --base naming one\n\
        shows that one.\n\n\
        Examples:\n  \
            fastf desk                              # the app on its desk tab\n  \
            fastf desk --mine                       # only the projects whose next todo is yours\n  \
            fastf desk --owner claude               # only the projects whose next todo is @claude's\n  \
            fastf desk --no-owner                   # only the projects whose next todo has no owner\n  \
            fastf desk --quiet 7                    # nothing written for a week\n  \
            fastf desk --random                     # one project, picked at random\n  \
            fastf desk --every-base                 # the inactive bases' projects too\n  \
            fastf desk --as sales --json"
    )]
    Desk {
        /// Use this owner name as the hat for this run, instead of the configured one
        #[arg(long = "as", value_name = "NAME")]
        as_hat: Option<String>,
        /// Only the projects whose next todo is yours (its owner is the hat)
        #[arg(long)]
        mine: bool,
        /// Only the projects whose next todo has this owner
        #[arg(long, value_name = "NAME")]
        owner: Option<String>,
        /// Only the projects whose next todo has no owner
        #[arg(long = "no-owner")]
        no_owner: bool,
        /// Only the projects with no open todo
        #[arg(long = "no-open-todos")]
        no_open_todos: bool,
        /// Only projects nothing has written in for this many days
        #[arg(long, value_name = "DAYS")]
        quiet: Option<u64>,
        /// One line, picked at random from what the other flags leave
        #[arg(long)]
        random: bool,
        /// Only projects made from this template
        #[arg(long, value_name = "SLUG")]
        template: Option<String>,
        /// Only projects that have this tag
        #[arg(long)]
        tag: Option<String>,
        /// Only projects in this base, by its label or its full path
        #[arg(long)]
        base: Option<String>,
        /// Every base, the ones marked inactive in the app too
        #[arg(long = "every-base")]
        every_base: bool,
        /// The order within a group: quiet (longest since anything was written first, the default), recent, name or id
        #[arg(long, value_name = "ORDER")]
        order: Option<String>,
        /// The plain list in the terminal, rather than the app
        #[arg(long)]
        plain: bool,
        /// Print the desk as JSON: an array, one object per project
        #[arg(long, conflicts_with = "plain")]
        json: bool,
    },

    /// The page to read first about one project, without opening its folder
    #[command(
        after_help = "The next open todo and its owner, how many todos are open\n\
        and done, which programs are working in the folder right now, the newest\n\
        file under it, the repository's branch and last commit when the folder is\n\
        one, and how long the project has been quiet. Then from the notes: the\n\
        undated note at the top, the latest decisions and lessons (notes that\n\
        start `decision:` or `lesson:`) and the last three notes, each with the\n\
        command that shows the rest. The page stays short however long the\n\
        journal is. `fastf show` prints everything fastf knows about the project.\n\n\
        Examples:\n  \
            fastf peek ID0047\n  \
            fastf peek lullaby\n  \
            fastf peek .                  # the project this folder is in"
    )]
    Peek {
        /// Project ID (e.g. ID0047), ID number, ID prefix, name substring, or a path inside the project (`.`)
        query: String,
    },

    /// Every dated note across every project, newest first
    #[command(
        after_help = "What happened lately, wherever it happened: the notes of every\n\
        project, one line each with the day and the project, newest first.\n\n\
        Examples:\n  \
            fastf journal                                  # the last 30 notes\n  \
            fastf journal --since 2026-10-01               # this month\n  \
            fastf journal --kind lesson                    # what was learned\n  \
            fastf journal --template music-video --grep codec\n  \
            fastf journal --todos                          # and what was ticked, by its date\n  \
            fastf journal --tag client/Acme -n 100 --json"
    )]
    Journal {
        /// How many notes to show (default 30)
        #[arg(short = 'n', long)]
        limit: Option<usize>,

        /// Only notes written on or after this date (YYYY-MM-DD, or a prefix like 2026-05)
        #[arg(long, value_name = "DATE")]
        since: Option<String>,

        /// Only notes of projects made from this template
        #[arg(long, value_name = "SLUG")]
        template: Option<String>,

        /// Only notes of projects that have this tag
        #[arg(long)]
        tag: Option<String>,

        /// Only notes of projects in this base, by its label or its full path
        #[arg(long)]
        base: Option<String>,

        /// Only notes whose text contains this, case-insensitively
        #[arg(long, value_name = "TEXT")]
        grep: Option<String>,

        /// Only notes written on or before this date; a prefix keeps all of it (2026-05 is the whole of May)
        #[arg(long, value_name = "DATE")]
        until: Option<String>,

        /// Only notes of this kind: the word a note starts with before a colon (lesson, decision, venture)
        #[arg(long, value_name = "WORD")]
        kind: Option<String>,

        /// Also the todos' events, by their dates: `done` for every todo
        /// ticked, `all` for the ones added too
        #[arg(long, value_name = "WHICH", num_args = 0..=1, default_missing_value = "done", value_parser = ["done", "all"])]
        todos: Option<String>,

        /// Print the entries as JSON: an array, one object per entry, each
        /// with its `kind`
        #[arg(long)]
        json: bool,
    },

    /// Show a project's notes: the newest 30, or the ones a filter asks for
    #[command(
        name = "notes",
        after_help = "The newest notes come last, as in the file; the footer says how many\n\
        there are in all. A note's kind is the word it starts with before a colon\n\
        (`lesson: ...`, `decision: ...`, `venture B03: ...`).\n\n\
        Examples:\n  \
            fastf notes ID0047                         # the newest 30\n  \
            fastf notes ID0047 --all                   # every note\n  \
            fastf notes ID0047 --since 2026-04-01\n  \
            fastf notes ID0047 --until 2026-05         # up to the end of May\n  \
            fastf notes ID0047 --kind decision         # what was decided\n  \
            fastf notes . --grep codec                 # the project this folder is in\n  \
            fastf notes ID0047 -n 5 --json"
    )]
    Notes {
        /// Project ID, ID number, ID prefix, name substring, or a path inside the project (`.`)
        query: String,

        /// Only notes written on or after this date (YYYY-MM-DD, or a prefix like 2026-05)
        #[arg(long, value_name = "DATE")]
        since: Option<String>,

        /// Only notes written on or before this date; a prefix keeps all of it (2026-05 is the whole of May)
        #[arg(long, value_name = "DATE")]
        until: Option<String>,

        /// Only notes whose text contains this, case-insensitively, on any of their lines
        #[arg(long, value_name = "TEXT")]
        grep: Option<String>,

        /// Only notes of this kind: the word a note starts with before a colon (lesson, decision, venture)
        #[arg(long, value_name = "WORD")]
        kind: Option<String>,

        /// How many of the newest notes to show (default 30)
        #[arg(short = 'n', long, conflicts_with = "all")]
        limit: Option<usize>,

        /// Every note that matches, however many
        #[arg(long)]
        all: bool,

        /// Print the notes as JSON: an array, one object per note, oldest first
        #[arg(long)]
        json: bool,
    },

    /// Print a shell completion script to stdout
    #[command(
        after_help = "Write the output into your shell's completion directory.\n\n\
        Examples:\n  \
            fastf completions bash > ~/.local/share/bash-completion/completions/fastf\n  \
            fastf completions zsh > ~/.zfunc/_fastf          # ~/.zfunc must be on $fpath\n  \
            fastf completions fish > ~/.config/fish/completions/fastf.fish"
    )]
    Completions {
        /// Target shell: bash, zsh, fish, or powershell
        shell: String,
    },

    /// Show where fastf keeps its data (config, templates, counters) and why
    #[command(after_help = "fastf resolves its data directory in this order:\n  \
            1. FASTF_INSTALL_DIR environment variable (if set)\n  \
            2. Portable mode: the binary's own directory, if it already contains\n     \
               a config.toml or templates/ folder\n  \
            3. Your user config directory (~/.config/fastf on Linux,\n     \
               %APPDATA%\\fastf on Windows)\n\n\
            For a *project's* folder path, use `fastf path <query>` (singular).")]
    Paths,

    /// Generate man pages into a directory (used by packaging)
    #[command(hide = true)]
    Mangen {
        /// Output directory for the generated .1 files
        dir: std::path::PathBuf,
    },
}

#[derive(Subcommand)]
enum TemplateAction {
    /// Create a new template in the guided app's builder
    New,
    /// List all available templates with their slugs and descriptions
    List,
    /// Show full details of a template: variables, folder structure, and placeholder files
    Show {
        /// Template slug (see 'fastf template list')
        slug: String,
    },
    /// Edit an existing template in the guided app's builder: every part of it on one list
    Edit {
        /// Template slug (see 'fastf template list')
        slug: String,
    },
    /// Permanently delete a template (asks for confirmation)
    Delete {
        /// Template slug (see 'fastf template list')
        slug: String,
        /// Skip the confirmation prompt (for scripts)
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Generate a template from an existing folder tree (structure + file contents, opt-in assets)
    #[command(
        after_help = from_folder_help()
    )]
    FromFolder {
        /// Source folder to scan
        path: String,
        /// Slug for the new template (letters, digits, '-', '_')
        slug: String,
        /// Overwrite existing template with the same slug
        #[arg(long)]
        force: bool,
        /// Bundle binary/large files byte-for-byte (default: text files only)
        #[arg(long)]
        bundle_assets: bool,
        /// Accept the bundle-size confirmation without asking (for scripts)
        #[arg(short = 'y', long)]
        yes: bool,
        /// Print what would be generated and write nothing
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Display current configuration and file locations
    Show,
    /// Set a configuration value
    #[command(after_help = "Valid keys:\n  \
            base-dir                    Directory where new projects are created (default: home directory)\n  \
            bases                       Extra project folders to index, comma-separated (empty value clears the list)\n  \
            editor                      Editor command for opening templates (default: $EDITOR)\n  \
            terminal                    Terminal emulator to open when launched without one (default: $TERMINAL, else probe; \"none\" disables)\n  \
            agent                       The agent `fastf agent` starts in a project's folder, as one shell line (default: none)\n  \
            hat                         The owner name for your own todos; the desk lists them as yours (default: none; FASTF_HAT sets one for a shell)\n  \
            theme                       The app's palette: auto, doom-one, rich, ansi or mono (default: auto — Doom One where the terminal draws 24-bit colour)\n  \
            motion                      Whether the app moves: on or off (default: on; a palette with no colour is always off)\n  \
            log-level                   How much the log keeps: debug, info, warn, error or off (default: info)\n  \
            default-template            Slug of template to use without prompting (e.g. music-video)\n  \
            date-format                 strftime format for the {date} token (default: %Y-%m-%d)\n  \
            preview-lines               Lines per file in dry-run preview (default: 8, 0 = none)\n  \
            prompt-open-after-create    Ask 'Open project folder?' after `fastf new` (default: true)\n  \
            confirm-create              Ask 'Create this project?' in `fastf new` (default: true)\n  \
            recent-limit                Default `fastf recent --limit` (default: 20)\n  \
            register-naming-pattern     Pattern for `fastf register --rename` w/o a template (default: \"{date}_{name}_{id}\")\n  \
            on-name-collision           What to do when the folder name is taken: suffix (add _2, _3…) or error (default: suffix)\n  \
            post_create.git_init        Run `git init` automatically (default: false)\n  \
            post_create.reveal          Open folder in file manager automatically (default: false)\n  \
            post_create.open_in_editor  Open folder in $EDITOR automatically (default: false)\n  \
            post_create.print_path      Print absolute path on stdout (default: false)\n\n\
            Booleans accept: true/false, on/off, yes/no, 1/0\n\n\
            Path format for base-dir and bases:\n  \
            Linux / macOS               /home/user/Projects  or  /Volumes/Drive/Projects\n  \
            Windows                     C:\\Users\\user\\Projects  or  C:/Users/user/Projects\n  \
            (Both slash styles work on Windows)\n\n\
            Examples:\n  \
            fastf config set base-dir /Volumes/Drive/Projects\n  \
            fastf config set bases \"/mnt/projects/clients,/srv/archive\"\n  \
            fastf config set default-template music-video\n  \
            fastf config set date-format %d-%m-%Y\n  \
            fastf config set terminal kitty\n  \
            fastf config set terminal none          # never open a terminal window\n  \
            fastf config set prompt-open-after-create false\n  \
            fastf config set on-name-collision error\n  \
            fastf config set post_create.reveal true")]
    Set {
        /// Config key (run `fastf config set --help` for the full list)
        key: String,
        /// New value to set
        value: String,
    },
}

#[derive(Subcommand)]
enum TagAction {
    /// Add one or more tags to a project
    Add {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// Tags to add (space-separated)
        #[arg(required = true)]
        tags: Vec<String>,
    },
    /// Remove one or more tags from a project
    Remove {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// Tags to remove (space-separated)
        #[arg(required = true)]
        tags: Vec<String>,
    },
    /// List tags on a project
    List {
        /// Project ID, ID prefix, or name substring
        query: String,
    },
    /// Re-derive auto tags from the template's tag_from variables
    Reauto {
        /// Project ID, ID prefix, or name substring
        query: String,
    },
}

#[derive(Subcommand)]
enum NoteAction {
    /// Add a dated note — several lines are kept as one note
    Add {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// Message text, or `-` to read from stdin, or omit to open $EDITOR
        message: Option<String>,
    },
}

#[derive(Subcommand)]
enum TodoAction {
    /// Show the task list by phase: the open tasks, numbered, and how many are done
    List {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// Only the open tasks, without the count of done ones
        #[arg(long, conflicts_with = "all")]
        open: bool,
        /// Every task, done ones too, in file order
        #[arg(long)]
        all: bool,
    },
    /// Add an open task: one line, dated, with an owner or without
    Add {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// The task text; a trailing `@name` is its owner
        text: String,
        /// Put it under this `###` phase label, opening one if there is none
        #[arg(long)]
        phase: Option<String>,
        /// Its owner (over a `@name` at the end of the text)
        #[arg(long, value_name = "NAME", conflicts_with = "mine")]
        owner: Option<String>,
        /// Make the hat (`fastf hat`) its owner
        #[arg(long)]
        mine: bool,
    },
    /// Show or set a task's owner
    Owner {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// The task's number: its place in the file, as `fastf todo list --all` prints it
        number: usize,
        /// The new owner, with or without its `@`
        #[arg(conflicts_with_all = ["none", "mine"])]
        owner: Option<String>,
        /// Remove the owner
        #[arg(long, conflicts_with = "mine")]
        none: bool,
        /// Make the hat (`fastf hat`) its owner
        #[arg(long)]
        mine: bool,
    },
    /// Tick a task off by its number
    Done {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// The task's number: its place in the file, as `fastf todo list --all` prints it
        number: usize,
        /// Mark it open again instead
        #[arg(long)]
        undo: bool,
    },
    /// Reword a task by its number — one line, ticked or not as it was
    Edit {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// The task's number: its place in the file, as `fastf todo list --all` prints it
        number: usize,
        /// The new text
        text: String,
    },
    /// Remove a task by its number
    #[command(visible_alias = "rm")]
    Remove {
        /// Project ID, ID prefix, or name substring
        query: String,
        /// The task's number: its place in the file, as `fastf todo list --all` prints it
        number: usize,
    },
}

#[derive(Subcommand)]
enum JobsAction {
    /// Follow a job until it ends — the newest running one, without an id
    Watch {
        /// The job's id, as `fastf jobs` lists it
        id: Option<String>,
    },
    /// Ask a job to stop — the newest running one, without an id
    Cancel {
        /// The job's id, as `fastf jobs` lists it
        id: Option<String>,
    },
}

#[derive(Subcommand)]
enum IdAction {
    /// Show the current global ID counter value and what the next project ID will be
    Show,
    /// Make every base agree on the highest ID seen anywhere
    #[command(
        long_about = "The counter is the highest ID seen in any base's counter file, this\n\
            machine's data directory, or the projects themselves — and every base\n\
            converges on that one number, so both operating systems of a dual-boot\n\
            machine hand out the same next ID.\n\n\
            This happens automatically on every create and every `fastf id show`.\n\
            Run `sync` explicitly after an external change: a base mounted for the\n\
            first time, or projects copied in from another machine."
    )]
    Sync,
    /// Raise the counter (it can never be lowered — see `fastf id sync`)
    #[command(
        after_help = "The counter only moves up: it is the highest ID seen anywhere, so a\n\
        lower value would hand out an ID that already exists. Values at or below\n\
        the current floor are refused with an explanation.\n\n\
        Examples:\n  \
            fastf id set 100        # next project becomes ID0101"
    )]
    Set {
        /// Counter value to set (e.g. 46 means next project gets ID0047)
        value: u64,
    },
    /// Removed — the counter cannot be reset. Use `fastf id sync`.
    #[command(hide = true)]
    Reset,
}

/// `template from-folder`'s long help, with the skipped names read from the
/// list the scan uses: a list written out here by hand drifts from it, and a
/// name the scan skips then goes unmentioned.
fn from_folder_help() -> String {
    format!(
        "Walks the folder, turning every directory into a FolderNode and every\n\
         text file ≤ 64 KB into a reproduced file. Binary and large files are\n\
         skipped by default; pass --bundle-assets to copy them byte-for-byte into\n\
         the template (it confirms the total size first). Common noise dirs\n\
         ({}) are skipped automatically.\n\n\
         Examples:\n  \
             fastf template from-folder ./my-crate rust-project\n  \
             fastf template from-folder ./delivery-kit client-kit --bundle-assets\n  \
             fastf template from-folder ./delivery-kit client-kit --dry-run\n  \
             fastf template from-folder ./existing-video video-project --force",
        fastf::cli::template::from_folder_ignored()
    )
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() {
    // Die quietly when stdout closes early (`fastf recent --plain | head`)
    // instead of panicking — restore the default SIGPIPE disposition that the
    // Rust runtime masks on startup.
    #[cfg(unix)]
    // SAFETY: the default disposition installs no handler, and nothing else
    // runs yet to be racing a change of it.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    // Turn Ctrl-C into a flag that long-running work polls, so an interrupted
    // create unwinds and rolls its partial folder back rather than being killed
    // part-way through copying a template's assets.
    fastf::util::interrupt::install();

    // A wait for the data lock names the job that holds it, where one does.
    fastf::util::lockfile::describe_holder_with(fastf::core::jobs::lock_holder);

    // `fastf --fastf-job <id>` is a job's worker, started detached by another
    // fastf. Taken off argv before clap, like `--relaunched`, so no shell
    // completion ever offers it.
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if argv.len() == 3 && argv[1] == fastf::core::jobs::WORKER_FLAG {
        std::process::exit(cli::job_worker::run(&argv[2].to_string_lossy()));
    }

    let outcome = run();

    if let Err(e) = &outcome {
        // A prompt that failed or was unwound past left the cursor hidden.
        fastf::util::interrupt::restore_terminal();

        // `fastf agent` passes the agent's own status through, and adds no
        // words: asked of the chain by type, as the config hint is.
        if let Some(exited) = e
            .chain()
            .find_map(|cause| cause.downcast_ref::<cli::agent::AgentExited>())
        {
            pause_before_the_window_closes();
            std::process::exit(exited.code);
        }

        // An interrupt is the user's choice, not a failure. Say so, and exit
        // 130 (the shell convention for SIGINT) so scripts can tell them apart.
        //
        // Deliberately says nothing about a partial project: this fires wherever
        // Ctrl-C lands, including the dashboard with nothing in flight. The
        // create path prints its own notice when it actually rolls a folder back.
        if fastf::util::interrupt::is_set() {
            eprintln!("{}", colored::Colorize::yellow("aborted."));
            std::process::exit(130);
        }
        let rendered = format!("{e:#}");
        eprintln!("{} {}", colored::Colorize::red("error:"), rendered);
        if is_config_parse_failure(e) {
            // The only command that could repair the file also refuses to run
            // until it is repaired, so say what actually gets the user moving.
            eprintln!("  hint: fix the file, or delete it to start over with defaults");
        }
        // `fastf 2>/dev/null`: the refusal just went nowhere. When stdout is
        // still a terminal, say it there too — an exit code with no words is
        // the one thing worse than an error.
        {
            use std::io::IsTerminal;
            if !std::io::stderr().is_terminal() && std::io::stdout().is_terminal() {
                println!("error: {rendered}");
            }
        }
        pause_before_the_window_closes();
        std::process::exit(1);
    }

    pause_before_the_window_closes();
}

/// Hold a relaunched terminal window open until the user has read it.
///
/// Only ever reached inside a window fastf opened for itself
/// (`util::relaunch`): closing on the last line of output would make the whole
/// mechanism pointless, since the text would flash past exactly as it does in
/// the journal. A window that ran a picker or the app already had the user's
/// attention and closes at once — the alternative is a keypress demanded of
/// somebody who just pressed a key.
///
/// **The claim that this is that window rides on argv, not on the environment.**
/// `FASTF_RELAUNCHED` is inherited, so a shell inside the window has it and so
/// does everything typed into that shell — so `fastf completions bash` in a
/// package build would stop and wait for an Enter nobody is there to press.
/// `cli::terminal::relaunched_window` reads the `--relaunched` flag the
/// relaunch put on this process's own command line, which nothing inherits.
///
/// After `restore_terminal` and in cooked mode, so there is no ordering hazard
/// with the interrupt module, and skipped entirely on an interrupt: Ctrl-C means
/// go away.
#[cfg(unix)]
fn pause_before_the_window_closes() {
    use std::io::{BufRead, IsTerminal, Write};

    if !fastf::cli::terminal::relaunched_window()
        || fastf::util::tty::interactive_surface_ran()
        || fastf::util::interrupt::is_set()
        || !std::io::stdin().is_terminal()
        || !std::io::stderr().is_terminal()
    {
        return;
    }
    eprint!("\n{}", colored::Colorize::dimmed("press Enter to close…"));
    let _ = std::io::stderr().flush();
    let mut discard = String::new();
    let _ = std::io::stdin().lock().read_line(&mut discard);
}

/// Windows has no relaunch machinery: a console application started from the
/// shell surface already gets a console.
#[cfg(not(unix))]
fn pause_before_the_window_closes() {}

/// Does this error chain say that the configuration file itself does not
/// parse? Asked of the chain by type (`ConfigUnreadable`), wherever a
/// `.context()` put it, never of the text: fastf parses templates, metadata
/// and journals too, any of which may sit under a folder whose name holds
/// `config.toml`, and offering to delete one of those would be terrible
/// advice.
fn is_config_parse_failure(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|cause| cause.is::<fastf::core::config::ConfigUnreadable>())
}

/// Take `--relaunched` off the command line, recording it, before clap sees it.
///
/// It is fastf's own bookkeeping — `util::relaunch` writes it, `cli::terminal`
/// reads it — and declared as a clap argument it would be in front of users:
/// `hide` keeps a flag out of `--help` and the man pages but **not** out of the
/// generated shell completions, so `fastf --<TAB>` would offer it. Off argv
/// here, it exists on no surface at all.
///
/// Only in the first position, which is exactly where `relaunch::build` puts it:
/// anywhere else it is a word the user typed, and clap should refuse it as it
/// refuses any other unknown flag rather than silently eating it.
#[cfg(unix)]
fn take_the_relaunch_flag(
    args: impl Iterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    let mut argv: Vec<std::ffi::OsString> = args.collect();
    if argv.len() > 1 && argv[1] == fastf::util::relaunch::RELAUNCHED_FLAG {
        argv.remove(1);
        cli::terminal::mark_relaunched_window();
    }
    argv
}

/// Windows has no relaunch, so nothing ever puts the flag on a command line
/// there — and `util::relaunch`, which names it, does not exist.
#[cfg(not(unix))]
fn take_the_relaunch_flag(
    args: impl Iterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    args.collect()
}

fn run() -> Result<()> {
    let cli = Cli::parse_from(take_the_relaunch_flag(std::env::args_os()));

    // Fail early with a clean error if no data directory can be resolved
    // (e.g. $HOME unset) — everything downstream assumes it exists.
    fastf::util::paths::try_install_dir()?;

    // Bootstrap on every run (idempotent — no-op after first run). Skipped for
    // completions/mangen so packaging steps never write to the user's home.
    if !matches!(
        cli.command,
        Some(Commands::Completions { .. }) | Some(Commands::Mangen { .. })
    ) {
        bootstrap::ensure_bootstrapped()?;
        start_the_log();
    }

    match cli.command {
        // No subcommand → interactive TUI
        None => run_app(),

        Some(Commands::New {
            template,
            dry_run,
            base_dir,
            no_preview,
            no_post,
            yes,
            description,
            extra,
        }) => run_new(
            cli::new::NewArgs {
                template_slug: template,
                vars: Default::default(),
                dry_run,
                base_dir_override: base_dir,
                no_preview,
                no_post,
                yes,
                description,
            },
            extra,
        ),

        Some(Commands::Template { action }) => run_template(action),

        Some(Commands::Config { action }) => run_config(action),

        Some(Commands::Id { action }) => run_id(action),

        Some(Commands::Recent {
            limit,
            template,
            since,
            tag,
            base,
            plain,
            json,
        }) => cli::recent::run(cli::recent::RecentArgs {
            limit,
            template,
            since,
            tag,
            base,
            json,
            plain,
        }),

        Some(Commands::Open { query }) => cli::recent::open(&query),
        Some(Commands::Copy { query }) => cli::copy::run(&query),
        Some(Commands::CopyTo {
            query,
            destination,
            yes,
            detach,
        }) => cli::copy_to::run(cli::copy_to::CopyToArgs {
            query,
            destination,
            yes,
            detach,
        }),
        Some(Commands::Path { query }) => cli::path_cmd::run(&query),
        Some(Commands::Term { query }) => cli::term_cmd::run(&query),
        Some(Commands::Agent { query }) => cli::agent::run(&query),
        Some(Commands::Move {
            query,
            base,
            yes,
            force,
            detach,
        }) => cli::move_project::run(cli::move_project::MoveArgs {
            query,
            base,
            yes,
            force,
            detach,
        }),
        Some(Commands::Rename {
            query,
            name,
            yes,
            force,
        }) => cli::folder_verbs::rename(&query, name, yes, force),
        Some(Commands::Unregister { query, yes }) => cli::folder_verbs::unregister(&query, yes),
        Some(Commands::Delete {
            query,
            yes,
            force,
            detach,
        }) => cli::folder_verbs::delete(&query, yes, force, detach),

        Some(Commands::Reindex) => cli::reindex::run(),
        Some(Commands::Reconcile {
            detach,
            list,
            resolve,
            yes,
        }) => match (list, resolve) {
            (true, _) => cli::reconcile::list(),
            (_, Some(resolve)) => cli::reconcile::resolve(&resolve[0], &resolve[1], yes),
            _ => cli::reconcile::run(detach),
        },
        Some(Commands::Jobs { action }) => run_jobs(action),
        Some(Commands::Log { lines, follow }) => cli::log::log(lines, follow),
        Some(Commands::Messages { lines }) => cli::log::messages(lines),

        Some(Commands::Register {
            path,
            recursive,
            dry_run,
            template,
            apply,
            rename,
            use_today,
            created,
            yes,
            description,
            extra,
        }) => run_register(
            path,
            cli::register::RegisterFlags {
                recursive,
                dry_run,
                template,
                apply,
                rename,
                use_today,
                created,
                yes,
                description,
            },
            extra,
        ),

        Some(Commands::Apply {
            template,
            target,
            dry_run,
            yes,
            extra,
        }) => run_apply(template, target, dry_run, yes, extra),

        Some(Commands::Tag { action }) => run_tag(action),

        Some(Commands::Search { terms, plain, json }) => {
            cli::search::run(cli::search::SearchArgs { terms, plain, json })
        }

        Some(Commands::Show { query, json }) => cli::show::run(cli::show::ShowArgs { query, json }),

        Some(Commands::Desc { query, text, clear }) => {
            cli::desc::run(cli::desc::DescArgs { query, text, clear })
        }

        Some(Commands::Note { action }) => run_note(action),

        Some(Commands::Todo { action }) => run_todo(action),
        Some(Commands::Hat { name, off }) => cli::hat::run(cli::hat::HatArgs { name, off }),

        Some(Commands::Desk {
            as_hat,
            mine,
            owner,
            no_owner,
            no_open_todos,
            quiet,
            random,
            template,
            tag,
            base,
            every_base,
            order,
            plain,
            json,
        }) => cli::desk::run(cli::desk::DeskArgs {
            as_hat,
            mine,
            owner,
            no_owner,
            no_open_todos,
            quiet,
            random,
            template,
            tag,
            base,
            every_base,
            order,
            plain,
            json,
        }),
        Some(Commands::Peek { query }) => cli::peek::run(&query),
        Some(Commands::Journal {
            limit,
            since,
            template,
            tag,
            base,
            grep,
            until,
            kind,
            todos,
            json,
        }) => cli::journal::run(cli::journal::JournalArgs {
            limit,
            since,
            until,
            kind,
            template,
            tag,
            base,
            grep,
            todos: match todos.as_deref() {
                None => cli::journal::Todos::None,
                Some("all") => cli::journal::Todos::All,
                Some(_) => cli::journal::Todos::Done,
            },
            json,
        }),

        Some(Commands::Notes {
            query,
            since,
            until,
            grep,
            kind,
            limit,
            all,
            json,
        }) => cli::note::notes(cli::note::NotesArgs {
            query,
            filter: fastf::core::body::NoteFilter::new(since, until, grep, kind),
            limit: if all { Some(usize::MAX) } else { limit },
            json,
        }),

        Some(Commands::Completions { shell }) => generate_completions(&shell),
        Some(Commands::Paths) => cli::paths_cmd::run(),
        Some(Commands::Mangen { dir }) => generate_man_pages(&dir),
    }
}

/// Set the log's level from the configuration, then record the command line.
fn start_the_log() {
    // The log keeps what `log_level` asks for; `util` may not read the
    // configuration, so it is told. A configuration that does not parse
    // is the command's own error to report, a moment from now.
    if let Ok(config) = fastf::core::config::Config::load()
        && let Some(level) = fastf::util::log::Level::parse(&config.log_level)
    {
        fastf::util::log::set_level(level);
    }
    // `args_os`, read lossily: `args` panics on an argument that is not
    // Unicode, and a log line is no reason to.
    fastf::util::log::debug(format!(
        "fastf {}",
        std::env::args_os()
            .skip(1)
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    ));
}

fn run_app() -> Result<()> {
    // A launcher's `fastf` has no terminal to draw on, and the app's
    // own refusal would be written to the journal. Open a window
    // and run the app in it; anywhere else this is false.
    //
    // A config that cannot be parsed is handed off too, with the
    // default terminal probe: the window is where the error can be
    // read, and the copy of fastf inside it prints it and waits.
    let cfg = match fastf::core::config::Config::load() {
        Ok(cfg) => cfg,
        Err(err) => {
            if cli::terminal::hand_off_to_a_terminal(&fastf::core::config::Config::default(), false)
            {
                return Ok(());
            }
            return Err(err);
        }
    };
    if cli::terminal::hand_off_to_a_terminal(&cfg, false) {
        return Ok(());
    }
    tui::run(tui::Entry::Menu)
}

/// `args` is what clap parsed before the first undeclared token; `extra` is
/// everything after it, variables and the flags that landed there alike.
fn run_new(mut args: cli::new::NewArgs, extra: Vec<String>) -> Result<()> {
    let classified = classify_for("new", extra)?;
    args.vars = classified.vars;
    cli::new::apply_extra(&mut args, classified.recognized)?;
    cli::new::run(args)
}

fn run_template(action: TemplateAction) -> Result<()> {
    match action {
        TemplateAction::New => cli::template::new_interactive(),
        TemplateAction::List => cli::template::list(),
        TemplateAction::Show { slug } => cli::template::show(&slug),
        TemplateAction::Edit { slug } => cli::template::edit(&slug),
        TemplateAction::Delete { slug, yes } => cli::template::delete(&slug, yes),
        TemplateAction::FromFolder {
            path,
            slug,
            force,
            bundle_assets,
            yes,
            dry_run,
        } => cli::template::run_from_folder(cli::template::FromFolderArgs {
            path,
            slug,
            force,
            bundle_assets,
            yes,
            dry_run,
        }),
    }
}

fn run_config(action: ConfigAction) -> Result<()> {
    match action {
        ConfigAction::Show => cli::config::show(),
        ConfigAction::Set { key, value } => cli::config::set(&key, &value),
    }
}

fn run_id(action: IdAction) -> Result<()> {
    match action {
        IdAction::Show => cli::id::show(),
        IdAction::Sync => cli::id::sync(),
        IdAction::Set { value } => cli::id::set(value),
        IdAction::Reset => cli::id::reset(),
    }
}

fn run_jobs(action: Option<JobsAction>) -> Result<()> {
    match action {
        None => cli::jobs::list(),
        Some(JobsAction::Watch { id }) => cli::jobs::watch(id),
        Some(JobsAction::Cancel { id }) => cli::jobs::cancel(id),
    }
}

/// `flags` as clap parsed them, before what the trailing bucket holds.
fn run_register(
    path: String,
    mut flags: cli::register::RegisterFlags,
    extra: Vec<String>,
) -> Result<()> {
    let classified = classify_for("register", extra)?;
    // clap's `requires`/`conflicts_with` never see a flag that lands in
    // the trailing bucket — everything after the first undeclared token.
    // So the flags are merged first and the constraints checked on the
    // merged set; `RegisterFlags::validate` is the authority.
    flags.apply_extra(classified.recognized)?;
    flags.validate()?;
    if flags.recursive {
        cli::register::run_recursive(cli::register::RecursiveArgs {
            base: std::path::PathBuf::from(path),
            template_slug: flags.template,
            vars: classified.vars,
            use_today: flags.use_today,
            dry_run: flags.dry_run,
        })
    } else {
        cli::register::run(cli::register::RegisterArgs {
            path: std::path::PathBuf::from(path),
            template_slug: flags.template,
            vars: classified.vars,
            apply_structure: flags.apply,
            rename: flags.rename,
            use_today: flags.use_today,
            created_override: flags.created,
            yes: flags.yes,
            description: flags.description.unwrap_or_default(),
        })
    }
}

fn run_apply(
    template: String,
    target: String,
    dry_run: bool,
    yes: bool,
    extra: Vec<String>,
) -> Result<()> {
    let classified = classify_for("apply", extra)?;
    let mut args = cli::apply::ApplyArgs {
        template_slug: template,
        target,
        dry_run,
        yes,
        vars: classified.vars,
    };
    cli::apply::apply_extra(&mut args, classified.recognized)?;
    cli::apply::run(args)
}

fn run_tag(action: TagAction) -> Result<()> {
    match action {
        TagAction::Add { query, tags } => cli::tag::add(&query, &tags),
        TagAction::Remove { query, tags } => cli::tag::remove(&query, &tags),
        TagAction::List { query } => cli::tag::list(&query),
        TagAction::Reauto { query } => cli::tag::reauto(&query),
    }
}

fn run_note(action: NoteAction) -> Result<()> {
    match action {
        NoteAction::Add { query, message } => {
            cli::note::add(cli::note::NoteAddArgs { query, message })
        }
    }
}

fn run_todo(action: TodoAction) -> Result<()> {
    match action {
        TodoAction::List { query, open, all } => cli::todo::list(cli::todo::ListArgs {
            query,
            show: match (open, all) {
                (true, _) => cli::todo::ListShow::Open,
                (false, true) => cli::todo::ListShow::All,
                (false, false) => cli::todo::ListShow::Folded,
            },
        }),
        TodoAction::Add {
            query,
            text,
            phase,
            owner,
            mine,
        } => cli::todo::add(cli::todo::AddArgs {
            query,
            text,
            phase,
            owner,
            mine,
        }),
        TodoAction::Owner {
            query,
            number,
            owner,
            none,
            mine,
        } => cli::todo::owner(cli::todo::OwnerArgs {
            query,
            number,
            owner,
            none,
            mine,
        }),
        TodoAction::Done {
            query,
            number,
            undo,
        } => cli::todo::done(cli::todo::DoneArgs {
            query,
            number,
            undo,
        }),
        TodoAction::Edit {
            query,
            number,
            text,
        } => cli::todo::edit(cli::todo::EditArgs {
            query,
            number,
            text,
        }),
        TodoAction::Remove { query, number } => {
            cli::todo::remove(cli::todo::RemoveArgs { query, number })
        }
    }
}

/// Sort one subcommand's trailing bucket, using **that subcommand's own clap
/// declarations** as the list of flags to recognize.
///
/// Reading the list from clap is the point: a list written out here drifts
/// from the declarations, and a flag it misses works before the positional
/// and is refused after it.
fn classify_for(subcommand: &str, extra: Vec<String>) -> Result<cli::extra::ClassifiedExtra> {
    use clap::CommandFactory;
    let command = Cli::command();
    let sub = command
        .find_subcommand(subcommand)
        .expect("subcommand is declared on Cli");
    cli::extra::classify_extra(extra, sub)
}

/// Generate the full man-page set (fastf.1 + one page per subcommand) into
/// `dir`. Reached only via the hidden `fastf mangen` subcommand — release
/// packaging (GitHub workflow, PKGBUILD) is the intended caller.
fn generate_man_pages(dir: &std::path::Path) -> Result<()> {
    use clap::CommandFactory;
    std::fs::create_dir_all(dir)?;
    clap_mangen::generate_to(Cli::command(), dir)?;
    Ok(())
}

fn generate_completions(shell: &str) -> Result<()> {
    use clap::CommandFactory;
    use clap_complete::{generate, shells};
    let mut cmd = Cli::command();
    let name = cmd.get_name().to_string();
    match shell.to_lowercase().as_str() {
        "bash" => {
            generate(shells::Bash, &mut cmd, &name, &mut std::io::stdout());
            Ok(())
        }
        "zsh" => {
            generate(shells::Zsh, &mut cmd, &name, &mut std::io::stdout());
            Ok(())
        }
        "fish" => {
            generate(shells::Fish, &mut cmd, &name, &mut std::io::stdout());
            Ok(())
        }
        "powershell" | "ps" => {
            generate(shells::PowerShell, &mut cmd, &name, &mut std::io::stdout());
            Ok(())
        }
        other => anyhow::bail!(
            "unknown shell '{}'. Valid: bash, zsh, fish, powershell",
            other
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, is_config_parse_failure};
    use clap::CommandFactory;
    use fastf::cli::extra::Recognized;

    /// Every flag a subcommand declares, as `classify_extra` would report it.
    fn every_declared_flag(subcommand: &str) -> Vec<Recognized> {
        let command = Cli::command();
        let sub = command.find_subcommand(subcommand).expect("declared");
        sub.get_arguments()
            .filter(|arg| arg.get_long().is_some())
            .filter(|arg| !matches!(arg.get_id().as_str(), "help" | "version"))
            .map(|arg| Recognized {
                name: arg.get_long().unwrap().to_string(),
                value: arg.get_action().takes_values().then(|| "x".to_string()),
            })
            .collect()
    }

    /// Adding a flag is two steps — declare it in clap, handle it in that
    /// command's `apply_extra` — and this test catches a forgotten second step,
    /// which would leave the flag working before the positional and refused
    /// after it.
    #[test]
    fn every_declared_flag_is_handled_after_the_positional() {
        let mut new_args = fastf::cli::new::NewArgs {
            template_slug: None,
            vars: Default::default(),
            dry_run: false,
            base_dir_override: None,
            no_preview: false,
            no_post: false,
            yes: false,
            description: None,
        };
        fastf::cli::new::apply_extra(&mut new_args, every_declared_flag("new"))
            .expect("every `new` flag must be handled after the slug");

        let mut apply_args = fastf::cli::apply::ApplyArgs {
            template_slug: String::new(),
            target: String::new(),
            dry_run: false,
            vars: Default::default(),
            yes: false,
        };
        fastf::cli::apply::apply_extra(&mut apply_args, every_declared_flag("apply"))
            .expect("every `apply` flag must be handled after the target");

        let mut register_flags = fastf::cli::register::RegisterFlags::default();
        register_flags
            .apply_extra(every_declared_flag("register"))
            .expect("every `register` flag must be handled after the path");
    }

    /// The whole point of the hint: a config that exists but does not parse
    /// stops every command, and no command can repair it — wherever a
    /// caller's `.context()` put the failure in the chain.
    #[test]
    fn a_config_parse_failure_earns_the_hint() {
        let unreadable = fastf::core::config::Config::parse(
            std::path::Path::new("/home/user/.config/fastf/config.toml"),
            "this is = not [valid toml\n",
        )
        .unwrap_err();
        assert!(is_config_parse_failure(&anyhow::Error::from(unreadable)));
        let unreadable = fastf::core::config::Config::parse(
            std::path::Path::new("/home/user/.config/fastf/config.toml"),
            "[[[",
        )
        .unwrap_err();
        let wrapped = anyhow::Error::from(unreadable).context("loading the configuration");
        assert!(is_config_parse_failure(&wrapped));
    }

    /// "Delete it to start over with defaults" would be ruinous advice about a
    /// template or a project's metadata.
    #[test]
    fn other_parse_failures_do_not() {
        assert!(!is_config_parse_failure(&anyhow::anyhow!(
            "parsing /home/user/.config/fastf/templates/general/template.yaml: mapping values are not allowed"
        )));
        assert!(!is_config_parse_failure(&anyhow::anyhow!(
            "reading /home/user/.config/fastf/config.toml: permission denied"
        )));
    }

    /// A create journal in a folder whose path happens to hold `config.toml`
    /// is no configuration file.
    #[test]
    fn a_journal_under_a_folder_named_like_the_config_does_not() {
        assert!(!is_config_parse_failure(&anyhow::anyhow!(
            "parsing /base/deploy config.toml notes/.fastf-create-v2.json: expected value"
        )));
    }
}
