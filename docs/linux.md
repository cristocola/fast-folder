# fastf on Linux

The install script and the Arch packages are for x86_64. On another processor
such as ARM, [build it from source](../README.md#installation).

## The install script

```bash
curl -fsSL https://raw.githubusercontent.com/cristocola/fast-folder/main/packaging/linux/install.sh | sh
```

The script downloads the release's static binary and checks it against the
release's own `SHA256SUMS`. It installs these beside the binary:

- the man pages
- the completions for bash, zsh and fish
- the desktop entry with its icons

### Where it installs

The script puts `fastf` on your PATH. If you can use `sudo`, it asks once where
to install:

- **`/usr/local`** is the default. `fastf` works straight away in the terminal
  you ran the script from and in the app menu. `sudo` asks for your password.
- **`~/.local`** is for you alone and needs no password. The script adds
  `~/.local/bin` to your shell profile, so `fastf` works in the terminals you
  open after that.

It uses `~/.local` without asking when you have no `sudo` or when there is no
terminal to ask in. It also installs without asking as root, or when
`~/.local/bin` is already on your PATH. Running it again updates the copy you
already have, wherever that is.

### Reading it first

As with any script from the internet, you can read
[`install.sh`](../packaging/linux/install.sh) before you run it:

```bash
curl -fsSLO https://raw.githubusercontent.com/cristocola/fast-folder/main/packaging/linux/install.sh
less install.sh
sh install.sh
```

### Its options

| Variable | What it does |
|---|---|
| `FASTF_INSTALL=system` or `FASTF_INSTALL=user` | Answers the question in advance |
| `FASTF_VERSION=vX.Y.Z` | Installs that release; the `v` is optional |
| `PREFIX=$HOME/apps/fastf` | Installs into that folder, which you must be able to write to |

Pass them to the `sh` at the end of the line: `curl … | FASTF_INSTALL=user sh`.
A folder only root can write, such as `/opt/fastf`, needs `sudo` in front of
that `sh`. You then check that its `bin` folder is on your PATH.

### zsh completions

zsh looks for completions only in folders it knows. When it does not know the
one the script used, the script ends by printing one `fpath` line. Put it in
your `~/.zshrc` above the place where it runs `compinit`.

### Removing it

1. Delete `fastf` from the `bin` folder it went into.
2. Delete the `fastf` and `fast-folder` files under `share`.
3. For a `~/.local` install, delete the two lines marked
   `# added by the fast-folder installer` in your shell profiles.
4. If you use fish, delete `~/.config/fish/conf.d/fast-folder.fish`.

This leaves your data alone. `fastf paths` shows the folder with your settings
and templates. Each base also keeps a `.fastf-counter.toml` and a
`.fastf-index.json` beside your projects.

## Arch Linux

```bash
paru -S fast-folder-bin    # the prebuilt static binary
paru -S fast-folder        # build it from source
```

Both packages install the `fastf` command, the shell completions, the man pages
and a "Fast Folder" entry in the app menu that opens the terminal app.
