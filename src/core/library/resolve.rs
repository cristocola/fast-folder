//! Turning a query into a project, and reading the library's highest ID.

use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::core::config::Config;
use crate::util::paths;

use super::cache::*;
use super::discovery::*;
use super::model::*;

// ---------------------------------------------------------------------------
// Resolution + counter self-heal
// ---------------------------------------------------------------------------

/// What a query resolved to, as data rather than as a `Result`.
///
/// [`resolve`] collapses this into a `Result<Project>` for the callers that
/// only ever want one project. The surfaces that can *offer* a choice — the
/// verbs that may open an ambiguity picker — match on this instead, because an
/// error string cannot be shown in a picker.
#[derive(Debug)]
pub enum Resolution {
    /// The library is empty — no base holds a project at all.
    NoProjects,
    /// Projects exist; none matched the query.
    NoMatch,
    /// Exactly one match. **Boxed**: `Project` is large, and the Windows clippy
    /// leg fires `large_enum_variant` on the unboxed form where Linux does not.
    One(Box<Project>),
    /// Several matches, in discovery order (newest first). The full list, not
    /// the truncated one the ambiguity *message* shows.
    Many(Vec<Project>),
    /// The query is a path ([`is_path_query`]) and no project holds it: it is
    /// outside every base, a base itself, a folder directly in a base that is
    /// no project, or a path that cannot be read. `why` finishes the sentence
    /// the refusal begins with.
    NotInAProject { path: String, why: String },
}

/// What a project is, said when a path is not inside one.
const WHAT_A_PROJECT_IS: &str =
    "a project is a folder directly inside a base that holds PROJECT_INFO.md";

/// Resolve a query against the library, reporting the candidates as data.
///
/// Tiers, first non-empty wins: exact ID → **numeric** → ID prefix →
/// name substring, ignoring case and which separator a name was written with.
///
/// The numeric tier is what makes `fastf open 37` find `ID0037`: an all-digits
/// query is read as an ID *number* and compared with [`Project::number`], so
/// it is prefix-agnostic and immune to padding width. It sits *below* the exact
/// tier because a template may declare a digits-only ID prefix, which makes an
/// all-digits string a legal complete ID; it sits *above* the prefix tier
/// because otherwise `4` matches everything from ID0040 to ID0049.
pub fn resolve_matches(cfg: &Config, query: &str) -> Resolution {
    if is_path_query(query) {
        return resolve_path(cfg, query);
    }
    let projects = discover(cfg);
    if projects.is_empty() {
        return Resolution::NoProjects;
    }

    // 1. Exact ID.
    let mut matches: Vec<&Project> = projects.iter().filter(|p| p.id == query).collect();
    // 2. ID number.
    if matches.is_empty()
        && let Some(n) = numeric_query(query)
    {
        matches = projects.iter().filter(|p| p.number() == Some(n)).collect();
    }
    // 3. ID prefix.
    if matches.is_empty() {
        matches = projects
            .iter()
            .filter(|p| p.id.starts_with(query))
            .collect();
    }
    // 4. Name substring (case-insensitive, any separator for any other).
    if matches.is_empty() {
        let q = loose_name(query);
        matches = projects
            .iter()
            .filter(|p| loose_name(&p.name).contains(&q))
            .collect();
    }

    match matches.len() {
        0 => Resolution::NoMatch,
        1 => Resolution::One(Box::new(matches[0].clone())),
        _ => Resolution::Many(matches.into_iter().cloned().collect()),
    }
}

/// Whether a query is a path rather than an id or a name: `.`, `..` or `~`,
/// or one starting `./`, `../`, `/` or `~/`, and on Windows also `.\`, `..\`,
/// `~\`, a drive (`C:\`, `C:/`) or `\\`. No id and no folder name a base can
/// list starts that way, so the only queries this takes from the other tiers
/// are a bare `.` and a bare `~`, which the name tier would match against
/// every name holding the character.
pub fn is_path_query(query: &str) -> bool {
    path_query_for(query, cfg!(windows))
}

/// [`is_path_query`] by the rules of either system, so both are tested on
/// each.
fn path_query_for(query: &str, windows: bool) -> bool {
    if query == "." || query == ".." || query == "~" {
        return true;
    }
    if ["./", "../", "/", "~/"]
        .iter()
        .any(|p| query.starts_with(p))
    {
        return true;
    }
    if !windows {
        return false;
    }
    if [".\\", "..\\", "~\\", "\\\\"]
        .iter()
        .any(|p| query.starts_with(p))
    {
        return true;
    }
    let b = query.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// The project a path is inside: the folder on its way that is directly in
/// a base, when discovery lists it as a project. Not "the nearest folder
/// holding a `PROJECT_INFO.md`": a folder inside a project may hold a file
/// of that name, and it is still the outer project's.
///
/// **The path is tried as typed before it is tried with its links
/// followed.** As typed (`..` read as `cd` reads it, a relative path from
/// the folder the shell names, [`paths::working_folder`]) it finds a
/// project folder that is a link inside a base, which discovery lists by
/// the link's own path; followed (`paths::canonical_in_time`, inside the
/// deadline every typed path gets, so a mount that stopped answering is
/// refused rather than waited on) it finds a project reached through a
/// link outside the bases. Each is compared with every base under each
/// spelling it has ([`base_spellings`]), and the **deepest** base that
/// holds it wins, so a base inside another base keeps its own projects.
fn resolve_path(cfg: &Config, query: &str) -> Resolution {
    let not_in = |why: String| Resolution::NotInAProject {
        path: query.to_string(),
        why,
    };
    let typed = match whole_path(query) {
        Ok(typed) => typed,
        Err(err) => return not_in(format!("{err:#}")),
    };
    let followed = match paths::canonical_in_time(&typed) {
        Ok(followed) => followed,
        Err(err) => return not_in(format!("it cannot be read ({err})")),
    };
    let bases = base_spellings(cfg);
    let projects = discover(cfg);
    for path in [&typed, &followed] {
        let Some((base, folder)) = deepest_base(&bases, path) else {
            continue;
        };
        let found: Vec<Project> = projects
            .iter()
            .filter(|project| project.base == *base && project.path.file_name() == Some(folder))
            .cloned()
            .collect();
        match found.len() {
            0 => continue,
            1 => return Resolution::One(Box::new(found.into_iter().next().expect("one"))),
            _ => return Resolution::Many(found),
        }
    }
    not_in(WHAT_A_PROJECT_IS.to_string())
}

/// Every base that answers, under each spelling a typed path may reach it
/// by, paired with the form discovery lists its projects under: that form
/// itself, and the base as configured when a link makes the two differ.
fn base_spellings(cfg: &Config) -> Vec<(PathBuf, PathBuf)> {
    let answering = cfg.answering_bases();
    let mut spellings: Vec<(PathBuf, PathBuf)> = answering
        .iter()
        .map(|base| (base.clone(), base.clone()))
        .collect();
    for configured in cfg.base_candidates() {
        let Ok(configured) = crate::core::config::expand_base_path(&configured.to_string_lossy())
        else {
            continue;
        };
        if let Ok(base) = paths::canonical_in_time(&configured)
            && base != configured
            && answering.contains(&base)
        {
            spellings.push((paths::lexically_normal(&configured), base));
        }
    }
    spellings
}

/// The base holding `path` under the most components, and the name of the
/// folder directly in it on the way to `path`.
fn deepest_base<'a>(
    bases: &'a [(PathBuf, PathBuf)],
    path: &'a Path,
) -> Option<(&'a PathBuf, &'a std::ffi::OsStr)> {
    bases
        .iter()
        .filter_map(|(spelling, base)| {
            let rest = path.strip_prefix(spelling).ok()?;
            match rest.components().next()? {
                std::path::Component::Normal(folder) => {
                    Some((spelling.components().count(), base, folder))
                }
                _ => None,
            }
        })
        .max_by_key(|(depth, ..)| *depth)
        .map(|(_, base, folder)| (base, folder))
}

/// A typed path made absolute, as typed: `~` and `~/…` from the home folder,
/// a relative one from the working folder, `.` and `..` read by their text.
fn whole_path(query: &str) -> Result<PathBuf> {
    let path = if query == "~" || query.starts_with("~/") || query.starts_with("~\\") {
        let home = paths::home_dir()
            .ok_or_else(|| anyhow::anyhow!("'~' cannot be read: no home folder is set"))?;
        match query.get(2..) {
            Some(rest) if !rest.is_empty() => home.join(rest),
            _ => home,
        }
    } else if Path::new(query).is_absolute() {
        PathBuf::from(query)
    } else {
        paths::working_folder()
            .map_err(|err| anyhow::anyhow!("the working folder cannot be read ({err})"))?
            .join(query)
    };
    Ok(paths::lexically_normal(&path))
}

/// A name as a query compares it: lowercase, with a space, `_` or `-` all the
/// same separator — a transform wrote `Cloud_One` for the `Cloud One` that was
/// typed, and typing it again has to find it.
fn loose_name(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c == ' ' || c == '-' { '_' } else { c })
        .collect()
}

/// An all-ASCII-digits query as a number, or `None` when it is not one — which
/// includes a digit run too long for `u64`, so an absurd query falls through to
/// the ordinary tiers instead of matching nothing forever.
fn numeric_query(query: &str) -> Option<u64> {
    if query.is_empty() || !query.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    query.parse::<u64>().ok()
}

/// Resolve a project by query, or fail with the message that names the reason.
///
/// A thin wrapper over [`resolve_matches`] and the three error builders below —
/// which is where the messages live, exactly once each, so a picker-driven
/// caller and a piped one report identical text.
pub fn resolve(cfg: &Config, query: &str) -> Result<Project> {
    match resolve_matches(cfg, query) {
        Resolution::NoProjects => Err(no_projects_error()),
        Resolution::NoMatch => Err(no_match_error(query)),
        Resolution::One(project) => Ok(*project),
        Resolution::Many(candidates) => Err(ambiguous_error(query, &candidates)),
        Resolution::NotInAProject { path, why } => Err(not_in_a_project_error(&path, &why)),
    }
}

/// The query was a path, and no project holds it.
pub(crate) fn not_in_a_project_error(path: &str, why: &str) -> anyhow::Error {
    anyhow::anyhow!("'{path}' is not inside a project: {why}")
}

/// The library is empty.
pub(crate) fn no_projects_error() -> anyhow::Error {
    anyhow::anyhow!("no projects found — create one with `fastf new` first")
}

/// Projects exist, but none matched.
pub(crate) fn no_match_error(query: &str) -> anyhow::Error {
    anyhow::anyhow!("no project matches '{}' — try `fastf recent`", query)
}

/// Several matched, and the caller could not (or would not) ask which.
///
/// The listing is capped at ten in the *text* only; `Resolution::Many` carries
/// the whole set, because a picker can scroll and an error message cannot.
pub(crate) fn ambiguous_error(query: &str, candidates: &[Project]) -> anyhow::Error {
    // **When every candidate is the same project, the full ID is not the
    // answer** — it is what was typed. `fastf copy-to` puts a project on a
    // backup drive keeping its id, and adding that drive as a base lists both;
    // telling the reader to be more specific about an id that is already exact
    // sends them looking for a distinction that is not there. The base is.
    let one_id = candidates
        .first()
        .is_some_and(|first| candidates.iter().all(|p| p.id == first.id));
    let mut msg = if one_id {
        format!(
            "'{}' is in {} bases — name the base, or open it from `fastf recent`:\n",
            query,
            candidates.len()
        )
    } else {
        format!(
            "'{}' is ambiguous — {} matches. Specify a full ID:\n",
            query,
            candidates.len()
        )
    };
    for p in candidates.iter().take(10) {
        if one_id {
            msg.push_str(&format!(
                "  {}  {}  in {}\n",
                p.id,
                p.name,
                super::base_label(&p.base)
            ));
        } else {
            msg.push_str(&format!("  {}  {}  ({})\n", p.id, p.name, p.template));
        }
    }
    anyhow::anyhow!("{}", msg.trim_end())
}

/// Highest numeric ID across all bases — the floor the global counter
/// self-heals up to, so deleting `target/release/` can never drop below reality.
/// Prefix-agnostic (reads each project's trailing digit run).
///
/// **Read-only**: unlike [`discover`], this never writes a cache, so it is safe
/// to call from `plan()` / preview (which must not touch disk). It reads a fresh
/// cache when present, else scans the base directly.
pub fn max_id(cfg: &Config) -> u64 {
    cfg.answering_bases()
        .iter()
        .map(|base| max_id_in_base(base))
        .max()
        .unwrap_or(0)
}

/// The highest ID held by the projects in **one** base. Read-only, same as
/// [`max_id`]. Separate because a base's own projects are what decide whether
/// its `.fastf-counter.toml` is authoritative or needs raising.
pub(crate) fn max_id_in_base(base: &Path) -> u64 {
    read_base_readonly(base)
        .iter()
        .filter_map(|project| project.number())
        .max()
        .unwrap_or(0)
}

/// Read a base's projects **without** writing the cache: use a fresh cache if
/// one is present, else scan the directory. Never mutates disk — safe for the
/// preview/plan path.
///
/// A **rejected** entry abandons the whole cache and goes back to the folders,
/// exactly as `discovery::discover_base` does, rather than dropping only that
/// entry and reading on. `.fastf-index.json` travels with the projects by
/// design, so a synced folder or an unpacked archive can deliver one; an
/// entry naming anything but a direct child of its own base means the file is
/// no longer fastf's own bookkeeping, and the rest of it is not evidence of
/// anything.
///
/// It matters most here, of all places: this is the read behind `max_id_in_base`
/// and therefore behind `Counters::floor`. Silently dropping the entry that
/// happened to hold the highest ID leaves the floor low, and the next create
/// mints a number the library already has.
///
/// The difference from `discover_base` is only what happens afterwards: that one
/// rewrites the cache from the scan, and this one may not write at all.
pub(crate) fn read_base_readonly(base: &Path) -> Vec<Project> {
    crate::util::paths::stall_if_marked(base);
    let Some(cache) = load_cache(base) else {
        return scan_base(base);
    };
    let Cache { entries, seen, .. } = cache;
    if let Freshness::Stale = freshness(base, seen.as_ref()) {
        return scan_base(base);
    }
    // Every entry counts, a folder that has gone included: this is the
    // floor, and a number too high is untidy where one too low is a
    // duplicate.
    let mut projects = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(project) = entry.into_project(base) else {
            return scan_base(base);
        };
        projects.push(project);
    }
    projects
}

/// Force a full rescan of every base and rewrite each `.fastf-index.json`,
/// ignoring the staleness gate. The cheap recovery path for external edits
/// (files added/moved outside fastf). Returns the total project count.
pub fn reindex(cfg: &Config) -> usize {
    let mut total = 0;
    let bases = cfg.effective_bases();
    for (base, probe) in crate::util::paths::probe_dirs(&bases, crate::util::paths::PROBE_TIMEOUT) {
        if !probe.usable() {
            continue;
        }
        let scanned = scan_listing(&base);
        total += scanned.projects.len();
        if let Some(names) = scanned.names {
            let _ = write_index(&base, &scanned.projects, Some(names));
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::path_query_for;

    /// Which queries are paths, by the rules of each system, on both.
    #[test]
    fn a_query_is_a_path_only_when_it_starts_like_one() {
        let table: &[(&str, bool, bool)] = &[
            // query, a path on unix, a path on Windows
            (".", true, true),
            ("..", true, true),
            ("./sub", true, true),
            ("../x", true, true),
            ("/mnt/projects/a", true, true),
            ("~/Projects/x", true, true),
            (".\\sub", false, true),
            ("..\\x", false, true),
            ("~\\x", false, true),
            ("C:\\Projects\\x", false, true),
            ("c:/Projects/x", false, true),
            ("\\\\server\\share", false, true),
            ("ID0047", false, false),
            ("47", false, false),
            ("lullaby", false, false),
            (".hidden", false, false),
            ("..x", false, false),
            ("~x", false, false),
            ("~", true, true),
            ("C:", false, false),
            ("C:x", false, false),
            ("my.project", false, false),
            ("", false, false),
        ];
        for (query, unix, windows) in table {
            assert_eq!(path_query_for(query, false), *unix, "{query:?} on unix");
            assert_eq!(
                path_query_for(query, true),
                *windows,
                "{query:?} on Windows"
            );
        }
    }
}
