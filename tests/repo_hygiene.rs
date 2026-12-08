//! The repository is published. Nothing in it may describe the machine it was
//! written on.
//!
//! A file can be correct and secret-free and still be full of one developer's
//! absolute paths. Tracking a file in a public repository publishes it, and a
//! written rule in `CLAUDE.md` does not catch the next one. This does.
//!
//! Two things are deliberately allowed and must stay allowed:
//! - **Attribution.** The maintainer's name and contact belong in `LICENSE`,
//!   `Cargo.toml`, the PKGBUILDs, and the installer. AUR *requires* a
//!   `# Maintainer:` line. Removing those would be less professional, not more.
//!   Its address is `hello@argyrolabs.com`, the one email address a tracked
//!   file may carry: a personal address is personal in any file.
//! - **Placeholder paths.** `/home/user`, `/home/you`, `C:\Users\user` are how
//!   documentation shows a path. It is the *real* names that are the problem.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Files that may name the maintainer, because attribution is their job.
const ATTRIBUTION_FILES: &[&str] = &[
    "LICENSE",
    "Cargo.toml",
    "README.md",
    "packaging/wix/LICENSE.rtf",
    "packaging/wix/main.wxs",
    "packaging/aur/fast-folder/PKGBUILD",
    "packaging/aur/fast-folder-bin/PKGBUILD",
];

/// The one file that must contain every pattern it forbids: this one. It is
/// skipped whole rather than exempted per rule, because the examples in its
/// documentation are the rule.
const THIS_FILE: &str = "tests/repo_hygiene.rs";

/// Home-directory owners that are obviously stand-ins rather than real people.
const PLACEHOLDER_USERS: &[&str] = &[
    "user", "you", "u", "username", "testuser", "alice", "bob", "me", "name", "someone", "runner",
];

fn tracked_text_files() -> Option<Vec<PathBuf>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // The crate being tested must be the root of the checkout, or this is not
    // the published tree. Asking `git` from inside a directory is not enough:
    // the AUR source package unpacks the release tarball into
    // `packaging/aur/fast-folder/src/`, which sits *inside* a real checkout and
    // is ignored by it, so `git ls-files` there succeeds and returns nothing.
    // That reads as "a checkout with no files" and trips the vacuous-pass
    // assertion, which is a failing `check()` for everyone building the AUR
    // package. Comparing the top level answers the question that is meant:
    // are these bytes the ones a clone receives?
    let top_level = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(root)
        .output()
        .ok()?;
    if !top_level.status.success() {
        return None;
    }
    let top_level = PathBuf::from(
        String::from_utf8_lossy(&top_level.stdout)
            .trim()
            .to_string(),
    );
    if top_level.canonicalize().ok()? != root.canonicalize().ok()? {
        return None;
    }
    // `git ls-files` is then the exact question: what does a clone receive?
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(|name| root.join(name))
            .filter(|path| {
                // Binary assets have no prose to leak.
                !matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("png" | "ico" | "svg" | "jpg" | "gif" | "woff" | "woff2" | "rtf")
                )
            })
            .collect(),
    )
}

fn relative(path: &Path) -> String {
    path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A home path whose owner is a real name rather than a documentation
/// placeholder: `/home/cristoc`, `/Users/Cristo`, `C:\Users\Cristo`.
fn real_home_paths(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for prefix in ["/home/", "/Users/", "C:\\Users\\", "C:/Users/"] {
        let mut rest = text;
        while let Some(at) = rest.find(prefix) {
            rest = &rest[at + prefix.len()..];
            let owner: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if owner.is_empty() {
                continue;
            }
            if !PLACEHOLDER_USERS.contains(&owner.to_ascii_lowercase().as_str()) {
                hits.push(format!("{prefix}{owner}"));
            }
        }
    }
    hits
}

/// The attribution files' contact address.
const ATTRIBUTION_EMAIL: &str = "hello@argyrolabs.com";

/// Email addresses on a line other than the attribution address and the
/// reserved documentation domains. A login in a URL (`ssh://aur@host/…`) or an
/// scp-style remote (`git@host:path`) is not an address; neither is a version
/// pin (`crate@1.2.3`) or an action pin (`checkout@<sha>`).
fn personal_emails(line: &str) -> Vec<String> {
    let is_local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let is_domain = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let mut hits = Vec::new();
    for (at, _) in line.match_indices('@') {
        let before = &line[..at];
        let local_start = before
            .char_indices()
            .rev()
            .take_while(|&(_, c)| is_local(c))
            .last()
            .map_or(at, |(i, _)| i);
        let local = &line[local_start..at];
        if local.is_empty() || before[..local_start].ends_with("://") {
            continue;
        }
        let after = &line[at + 1..];
        let end = after.find(|c: char| !is_domain(c)).unwrap_or(after.len());
        let domain = after[..end].trim_end_matches(['.', '-']);
        let rest = &after[domain.len()..];
        if rest.starts_with(':') && rest[1..].starts_with(|c: char| !c.is_whitespace()) {
            continue;
        }
        let Some((_, tld)) = domain.rsplit_once('.') else {
            continue;
        };
        if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        let domain = domain.to_ascii_lowercase();
        let reserved = ["example.com", "example.org", "example.net"].contains(&domain.as_str())
            || [".example", ".invalid", ".test", ".localhost"]
                .iter()
                .any(|suffix| domain.ends_with(suffix));
        let address = format!("{local}@{domain}");
        if !reserved && !address.eq_ignore_ascii_case(ATTRIBUTION_EMAIL) {
            hits.push(address);
        }
    }
    hits
}

/// `needle` as a whole path component: `/mnt/proj` matches `/mnt/proj/01` but
/// not `/mnt/projects/clients`.
fn mentions_exact_path(line: &str, needle: &str) -> bool {
    let mut rest = line;
    while let Some(at) = rest.find(needle) {
        let after = &rest[at + needle.len()..];
        let next = after.chars().next();
        if !matches!(next, Some(c) if c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return true;
        }
        rest = after;
    }
    false
}

#[test]
fn no_tracked_file_describes_the_maintainers_machine() {
    let Some(files) = tracked_text_files() else {
        eprintln!(
            "skipping: this tree is not the root of a git checkout, \
             so nothing is published from here"
        );
        return;
    };
    assert!(
        files.len() > 20,
        "expected a populated file list, got {} — the scan would pass vacuously",
        files.len()
    );

    let mut findings: Vec<String> = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let name = relative(path);
        if name == THIS_FILE {
            continue;
        }
        for (line_number, line) in text.lines().enumerate() {
            let line_number = line_number + 1;
            let mut complain = |what: &str| {
                findings.push(format!("{name}:{line_number}: {what}\n    {}", line.trim()));
            };

            for hit in real_home_paths(line) {
                complain(&format!("home directory of a named person ({hit})"));
            }
            for address in personal_emails(line) {
                complain(&format!("a personal email address ({address})"));
            }
            // The maintainer's own drives. A published example must use a path
            // any reader could plausibly have. Matched on a word boundary, so
            // the generic `/mnt/projects/...` used in the docs is fine.
            for mount in ["/mnt/proj", "/mnt/base"] {
                if mentions_exact_path(line, mount) {
                    complain(&format!("the maintainer's mount point ({mount})"));
                }
            }
            // The dated `<date>_<Name>_ID####` project-folder scheme is this
            // machine's filing system, not the tool's.
            if line.contains("fast_folder_ID") {
                complain("a local project-folder path for this repository");
            }
            if !ATTRIBUTION_FILES.contains(&name.as_str())
                && line.to_ascii_lowercase().contains("cristo")
                // The GitHub org is the published identity of the project.
                && !line.contains("cristocola/fast-folder")
                && !line.contains("github.com/cristocola")
            {
                complain("the maintainer's name outside an attribution file");
            }
        }
    }

    assert!(
        findings.is_empty(),
        "the repository is public; these lines describe the machine it was written on \
         rather than the project:\n\n{}\n\nUse a placeholder path (/home/user, \
         /mnt/projects/...) or say \"the maintainer\". Attribution belongs in {:?}, \
         and its address is {ATTRIBUTION_EMAIL}.",
        findings.join("\n"),
        ATTRIBUTION_FILES,
    );
}

#[test]
fn the_email_rule_tells_an_address_from_a_login_or_a_pin() {
    assert_eq!(
        personal_emails("# Maintainer: Some Name <jane.doe@personal-mail.net>"),
        ["jane.doe@personal-mail.net"]
    );
    assert!(personal_emails("# Maintainer: Some Name <hello@argyrolabs.com>").is_empty());
    assert!(personal_emails("author_email: someone@example.com").is_empty());
    assert!(personal_emails("git clone ssh://aur@aur.archlinux.org/fast-folder.git").is_empty());
    assert!(personal_emails("git remote add origin git@github.com:owner/repo.git").is_empty());
    assert!(personal_emails("- uses: actions/checkout@3d3c42e5aac5 # v7.0.1").is_empty());
    assert!(personal_emails("cargo install ratatui@0.29.0").is_empty());
    assert_eq!(
        personal_emails("write to jane@mail.org: she answers"),
        ["jane@mail.org"],
        "a colon ending a sentence is not an scp-style remote"
    );
}

/// What a tracked file says about how the repository is kept: no plan file
/// (open work is `ROADMAP.md`, a decision the `CLAUDE.md` beside its code);
/// no pinned toolchain, so a source build uses the rustc it finds; no
/// `[lints.rust] warnings`, which fails a source build on the next rustc;
/// every action pinned to a commit, which a tag is not; and the installer's
/// `UpgradeCode`, Windows' identity for the product, never moved.
#[test]
fn the_repository_keeps_its_own_rules() {
    let Some(files) = tracked_text_files() else {
        eprintln!("skipping: this tree is not the root of a git checkout");
        return;
    };
    let names: Vec<String> = files.iter().map(|path| relative(path)).collect();
    assert!(names.len() > 20, "the scan would pass vacuously: {names:?}");
    let mut offenders = Vec::new();

    for name in &names {
        let file = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
        if file.ends_with(".md") && file.contains("plan") {
            offenders.push(format!(
                "{name} is a plan file: delete it; open work goes in ROADMAP.md, a \
                 decision in the CLAUDE.md beside the code it constrains"
            ));
        }
        if file == "rust-toolchain" || file == "rust-toolchain.toml" {
            offenders.push(format!(
                "{name} pins a toolchain: delete it; the AUR source build uses the rustc it \
                 finds, and `rust-version` in Cargo.toml says the oldest"
            ));
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut in_rust_lints = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_rust_lints = line == "[lints.rust]";
        } else if in_rust_lints && line.starts_with("warnings") {
            offenders.push(format!(
                "Cargo.toml: `{line}` under [lints.rust]: take it out; `-D warnings` raises \
                 the lints, and a deny there fails a source build on the next rustc"
            ));
        }
    }

    for name in names.iter().filter(|name| name.starts_with(".github/")) {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        for (number, line) in text.lines().enumerate() {
            let Some(used) = line
                .trim_start()
                .trim_start_matches("- ")
                .strip_prefix("uses:")
            else {
                continue;
            };
            let used = used.split('#').next().unwrap_or_default().trim();
            if used.starts_with("./") {
                continue;
            }
            let pinned = used
                .rsplit_once('@')
                .is_some_and(|(_, at)| at.len() == 40 && at.chars().all(|c| c.is_ascii_hexdigit()));
            if !pinned {
                offenders.push(format!(
                    "{name}:{}: `{used}` is not pinned: pin it to the full commit SHA of the \
                     release, with the tag in a comment (`@<sha> # v1.2.3`)",
                    number + 1
                ));
            }
        }
    }

    let wix = std::fs::read_to_string(root.join("packaging/wix/main.wxs")).unwrap();
    if !wix.contains(r#"UpgradeCode="8515ae1a-7ef7-4a99-8b82-f702365c3ad6""#) {
        offenders.push(
            "packaging/wix/main.wxs: the UpgradeCode moved: put back \
             8515ae1a-7ef7-4a99-8b82-f702365c3ad6, or every installed copy is a different \
             product and an upgrade installs beside it"
                .to_string(),
        );
    }

    assert!(offenders.is_empty(), "{}", offenders.join("\n"));
}
