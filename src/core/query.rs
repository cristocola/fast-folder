//! Simple query parser for `fastf search`.
//!
//! Grammar (all clauses AND-together; no OR, no parentheses):
//!
//! | Syntax       | Meaning                                         |
//! |---|---|
//! | `<term>`     | bare term — case-insensitive substring across   |
//! |              | tags, all variable values, the description,     |
//! |              | folder, template, template_name, and id         |
//! | `key=value`  | exact match on frontmatter field or variable    |
//! | `key=pat*`   | wildcard match: `pre*`, `*post`, `*mid*`        |
//! | `key>date`   | ISO-date comparison: field is after date        |
//! | `key<date`   | ISO-date comparison: field is before date       |
//! | `tag:value`  | exact tag match                                 |
//! | `tag:pat*`   | tag wildcard match, the same three shapes       |
//!
//! `evaluate` answers false for a key it does not know, which keeps a script
//! that names a field a later release adds from failing.  `fastf search`
//! refuses such a key by name before it evaluates (`diagnose_field`), once it
//! has read which template variables exist.  Bare terms are the "default"
//! fallthrough, so `fastf search ariana` works without remembering the
//! explicit grammar.

use crate::core::naming::loose_name;
use crate::core::project_info::Metadata;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// One parsed search clause.
#[derive(Debug, Clone, PartialEq)]
pub enum Predicate {
    /// `key=value` or `key=prefix*`
    Field { key: String, pattern: Pattern },
    /// `key>date`
    After { key: String, value: String },
    /// `key<date`
    Before { key: String, value: String },
    /// `tag:value` or `tag:prefix*`
    Tag(Pattern),
    /// Bare term (no operator) — case-insensitive substring match across
    /// all variable values, all tags, the description, the folder name, the
    /// template slug, the template display name, and the project ID.  `path`
    /// is excluded.
    Free(String),
}

/// What a `key=` or `tag:` value matches, once its `*`s have been read.
///
/// `*` is read at either end, because `--help` and `docs/cli.md` both call the
/// value a glob: `key=*value*` is a substring match, never the prefix
/// `*value`.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Exact(String),
    Prefix(String),
    Suffix(String),
    Contains(String),
}

impl Pattern {
    fn matches(&self, candidate: &str) -> bool {
        let candidate = candidate.to_ascii_lowercase();
        match self {
            Pattern::Exact(v) => candidate.eq_ignore_ascii_case(v),
            Pattern::Prefix(p) => candidate.starts_with(&p.to_ascii_lowercase()),
            Pattern::Suffix(p) => candidate.ends_with(&p.to_ascii_lowercase()),
            Pattern::Contains(p) => candidate.contains(&p.to_ascii_lowercase()),
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Parse a slice of raw query terms into predicates.
///
/// Unrecognised or empty terms are silently skipped so callers can pass
/// `args.collect::<Vec<_>>()` without pre-validation.
pub fn parse(terms: &[String]) -> Vec<Predicate> {
    terms.iter().filter_map(|t| parse_term(t.trim())).collect()
}

fn parse_term(term: &str) -> Option<Predicate> {
    if term.is_empty() {
        return None;
    }

    // tag:value  or  tag:prefix*
    if let Some(rest) = term.strip_prefix("tag:") {
        return Some(Predicate::Tag(to_pattern(rest)));
    }

    // key>value
    if let Some((key, val)) = term.split_once('>')
        && !key.is_empty()
        && !val.is_empty()
    {
        return Some(Predicate::After {
            key: key.to_string(),
            value: val.to_string(),
        });
    }

    // key<value
    if let Some((key, val)) = term.split_once('<')
        && !key.is_empty()
        && !val.is_empty()
    {
        return Some(Predicate::Before {
            key: key.to_string(),
            value: val.to_string(),
        });
    }

    // key=value or key=prefix*
    if let Some((key, val)) = term.split_once('=')
        && !key.is_empty()
    {
        return Some(Predicate::Field {
            key: key.to_string(),
            pattern: to_pattern(val),
        });
    }

    // Fallthrough: any other non-empty term becomes a free-text predicate.
    // Substring match (case-insensitive) across the searchable fields.
    Some(Predicate::Free(term.to_string()))
}

/// Why a term cannot mean what it looks like it means, if it cannot. `parse`
/// never refuses a term — a script may pass anything — but a person typing
/// `created>` or `template=` into the search bar is better told than shown
/// an empty list. `None` for a term the grammar is happy with.
pub fn diagnose(term: &str) -> Option<String> {
    let term = term.trim();
    if term.is_empty() {
        return None;
    }
    if term == "tag:" {
        return Some("tag: needs a tag, like tag:draft or tag:client/*".to_string());
    }
    if let Some(message) = field_with_a_colon(term) {
        return Some(message);
    }
    for (op, name) in [('>', "after"), ('<', "before")] {
        if let Some((key, value)) = term.split_once(op) {
            if key.is_empty() {
                return Some(format!(
                    "{op} needs a field before it, like created{op}2026-01-01"
                ));
            }
            if value.is_empty() {
                return Some(format!(
                    "{key}{op} needs a value ({name} what?), like {key}{op}2026-01-01"
                ));
            }
            if key == "created" && !looks_like_a_date(value) {
                return Some(format!(
                    "created{op} needs a date like 2026-01-01, not '{value}'"
                ));
            }
            return None;
        }
    }
    if let Some((key, value)) = term.split_once('=') {
        if key.is_empty() {
            return Some("= needs a field before it, like template=music-video".to_string());
        }
        if value.is_empty() {
            return Some(format!("{key}= needs a value, like {key}=something"));
        }
    }
    None
}

/// The fields a clause may name without any template declaring them: what
/// `resolve_field` answers from the metadata itself. Every other key is a
/// template variable.
pub const FIELDS: [&str; 8] = [
    "id",
    "template",
    "template_name",
    "description",
    "created",
    "folder",
    "name",
    "path",
];

fn is_field(key: &str) -> bool {
    FIELDS.contains(&key)
}

/// `template:music-video`, written the way `tag:draft` is: a field name, a
/// colon and a value. Only `tag` is read with a colon; a field takes `=`, and
/// a date field `>` or `<`, so this term would be a free-text search for a
/// word no project holds. A word with a colon whose left side is not a field
/// (`10:30`, `note:x`) is still free text.
fn field_with_a_colon(term: &str) -> Option<String> {
    let at = term.find([':', '=', '<', '>'])?;
    if !term[at..].starts_with(':') {
        return None;
    }
    let field = term[..at].to_ascii_lowercase();
    if !is_field(&field) {
        return None;
    }
    let value = &term[at + 1..];
    let instead = if field == "created" {
        let day = if value.is_empty() { "2026-12" } else { value };
        let day = day.trim_end_matches('*');
        format!("created>2026-01-01, created<2027-01-01 or created={day}*")
    } else {
        let value = if value.is_empty() { "something" } else { value };
        format!("{field}={value}")
    };
    Some(format!(
        "{field}: is not a clause; a field is searched with =, like {instead}"
    ))
}

/// The refusal for a clause whose field is neither one of [`FIELDS`] nor a
/// variable `is_variable` knows: `nonexistentfield=x`, `foo>bar`. `None` for
/// every other term, and for a term whose field is known.
///
/// `diagnose` cannot say this alone, because which variables exist is not in
/// the term: a template declares them, and a project's `PROJECT_INFO.md`
/// holds their values. The caller that has read those passes what it found.
/// `evaluate` still answers false for an unknown key, so a caller that never
/// asks keeps the search it had.
pub fn diagnose_field(term: &str, is_variable: &dyn Fn(&str) -> bool) -> Option<String> {
    let key = clause_key(term)?;
    if is_field(&key) || is_variable(&key) {
        return None;
    }
    if key.eq_ignore_ascii_case("tag") || key.eq_ignore_ascii_case("tags") {
        return Some(format!(
            "{key} is not a field; a tag is searched with a colon, like tag:draft"
        ));
    }
    Some(format!(
        "no field or template variable is called '{key}'; a clause names one of {} \
         or a variable of a template",
        FIELDS.join(", ")
    ))
}

/// The key a `key=value`, `key>value` or `key<value` term names.
pub fn clause_key(term: &str) -> Option<String> {
    match parse(&[term.to_string()]).into_iter().next()? {
        Predicate::Field { key, .. }
        | Predicate::After { key, .. }
        | Predicate::Before { key, .. } => Some(key),
        Predicate::Tag(_) | Predicate::Free(_) => None,
    }
}

/// `YYYY-MM-DD`, or a prefix of it (`2026`, `2026-05`): what `created` holds
/// and what a comparison against it can mean.
///
/// Public because `fastf recent --since` compares the same field the same way
/// and must ask the same question: `2026-6-1` is not a date fastf ever wrote,
/// so as text it sorts after every `2026-0…` project and hides the year.
pub fn looks_like_a_date(value: &str) -> bool {
    let value = value.trim();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = value.splitn(3, '-');
    let year = parts.next().unwrap_or_default();
    if !digits(year, 4) {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, _) => true,
        (Some(month), None) => digits(month, 2),
        (Some(month), Some(day)) => {
            digits(month, 2)
                && (digits(day, 2) || day.len() > 2 && day.get(..2).is_some_and(|d| digits(d, 2)))
        }
    }
}

/// Read the `*`s off a value.
///
/// A bare `*` is every value that exists rather than the empty `Contains`,
/// which is the same thing said less clearly. A `*` in the middle is not a
/// wildcard — the grammar has three shapes, not a glob engine, and a literal
/// `*` inside a tag stays literal.
fn to_pattern(s: &str) -> Pattern {
    if s == "*" {
        return Pattern::Contains(String::new());
    }
    match (s.strip_prefix('*'), s.strip_suffix('*')) {
        (Some(_), Some(_)) => Pattern::Contains(s[1..s.len() - 1].to_string()),
        (Some(rest), None) => Pattern::Suffix(rest.to_string()),
        (None, Some(rest)) => Pattern::Prefix(rest.to_string()),
        (None, None) => Pattern::Exact(s.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

/// Return `true` when every predicate in `predicates` matches the given
/// project metadata.
///
/// Fields are resolved in this order:
/// 1. Top-level `Metadata` scalar fields (`id`, `template`, `template_name`,
///    `description`, `created`, `folder`, `path`).
/// 2. `variables.<slug>` — looked up in `meta.variables`.
///
/// Unknown field keys never match (returns false for that predicate).
pub fn evaluate(predicates: &[Predicate], meta: &Metadata) -> bool {
    predicates.iter().all(|p| eval_one(p, meta))
}

fn eval_one(pred: &Predicate, meta: &Metadata) -> bool {
    match pred {
        Predicate::Tag(pat) => meta.tags.iter().any(|t| pat.matches(t)),

        Predicate::Field { key, pattern } => {
            let val = resolve_field(key, meta);
            val.map(|v| pattern.matches(&v)).unwrap_or(false)
        }

        Predicate::After { key, value } => {
            let val = resolve_field(key, meta);
            val.map(|v| v.as_str() > value.as_str()).unwrap_or(false)
        }

        Predicate::Before { key, value } => {
            let val = resolve_field(key, meta);
            val.map(|v| v.as_str() < value.as_str()).unwrap_or(false)
        }

        Predicate::Free(needle) => {
            // Compared as a name query compares: a quoted `spring campaign`
            // has to find the `Spring_Campaign` a transform wrote.
            let needle = loose_name(needle);
            // Check tags first — usually the smallest set.
            if meta.tags.iter().any(|t| loose_name(t).contains(&needle)) {
                return true;
            }
            // All variable values
            if meta
                .variables
                .values()
                .any(|v| loose_name(v).contains(&needle))
            {
                return true;
            }
            // Description, folder/name, template slug, template display
            // name, ID. `path` is intentionally excluded — leaks home-dir noise.
            for field in [
                meta.description.as_str(),
                meta.folder.as_str(),
                meta.template.as_str(),
                meta.template_name.as_str(),
                meta.id.as_str(),
            ] {
                if loose_name(field).contains(&needle) {
                    return true;
                }
            }
            false
        }
    }
}

/// Look up a field value from the project metadata.
fn resolve_field(key: &str, meta: &Metadata) -> Option<String> {
    match key {
        "id" => Some(meta.id.clone()),
        "template" => Some(meta.template.clone()),
        "template_name" => Some(meta.template_name.clone()),
        "description" => Some(meta.description.clone()),
        "created" => Some(meta.created.clone()),
        "folder" | "name" => Some(meta.folder.clone()),
        "path" => Some(meta.path.clone()),
        // Check user-defined template variables
        other => meta.variables.get(other).cloned(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::diagnose;

    #[test]
    fn a_field_with_a_colon_is_refused_by_the_form_it_takes() {
        let said = |term| diagnose(term).unwrap_or_default();
        assert!(said("template:music-video").contains("template=music-video"));
        assert!(said("id:ID0002").contains("id=ID0002"));
        assert!(said("created:2026-12").contains("created=2026-12*"));
        assert!(said("ID:x").contains("id=x"), "a field name in any case");
        assert!(said("template:").contains("template=something"));
        // Free text with a colon, and `tag:`, stay what they were.
        for term in [
            "10:30",
            "note:x",
            "tag:draft",
            "tag:client/*",
            ":x",
            "a=b:c",
        ] {
            assert_eq!(diagnose(term), None, "{term}");
        }
    }

    #[test]
    fn a_clause_naming_no_field_is_refused_unless_a_variable_has_the_name() {
        let none = |_: &str| false;
        let artist = |key: &str| key == "artist";
        assert!(
            diagnose_field("nonexistentfield=x", &none)
                .unwrap()
                .contains("'nonexistentfield'")
        );
        assert!(diagnose_field("foo>bar", &none).unwrap().contains("'foo'"));
        assert!(diagnose_field("foo<bar", &none).unwrap().contains("'foo'"));
        assert!(
            diagnose_field("tag=draft", &none)
                .unwrap()
                .contains("tag:draft")
        );
        assert_eq!(diagnose_field("artist=Aria*", &artist), None);
        for term in [
            "template=x",
            "created>2026",
            "name=a",
            "path=/x",
            "tag:x",
            "word",
            "10:30",
        ] {
            assert_eq!(diagnose_field(term, &none), None, "{term}");
        }
    }

    #[test]
    fn every_named_field_is_one_the_search_resolves() {
        let meta = make_meta("ID0001", "general", &[]);
        for field in FIELDS {
            assert!(resolve_field(field, &meta).is_some(), "{field}");
        }
        assert!(resolve_field("artist", &meta).is_none());
    }

    #[test]
    fn a_term_the_grammar_cannot_mean_anything_by_is_named() {
        assert_eq!(diagnose("lullaby"), None);
        assert_eq!(diagnose("tag:draft"), None);
        assert_eq!(diagnose("template=music-video"), None);
        assert_eq!(diagnose("created>2026-01-01"), None);
        assert_eq!(diagnose("created>2026"), None);
        assert_eq!(diagnose("created<2026-05"), None);
        assert_eq!(diagnose("artist=Aria*"), None);
        assert!(diagnose("tag:").unwrap().contains("tag:draft"));
        assert!(diagnose("created>").unwrap().contains("needs a value"));
        assert!(
            diagnose("created>notadate")
                .unwrap()
                .contains("needs a date like 2026-01-01")
        );
        assert!(diagnose("template=").unwrap().contains("needs a value"));
        assert!(diagnose("=x").unwrap().contains("needs a field"));
        assert!(diagnose(">2026").unwrap().contains("needs a field"));
    }

    /// The search bar asks this on every keystroke, so a day that is a digit
    /// and then a character wider than a byte is a message, not a crash.
    #[test]
    fn a_day_cut_by_a_wide_character_is_named_not_a_panic() {
        assert!(
            diagnose("created>2026-01-1€")
                .unwrap()
                .contains("needs a date like 2026-01-01")
        );
        assert!(!looks_like_a_date("2026-05-0…"));
        assert!(looks_like_a_date("2026-05-01T10:00:00Z"));
    }

    use super::*;
    use std::collections::BTreeMap;

    fn make_meta(id: &str, template: &str, tags: &[&str]) -> Metadata {
        Metadata {
            id: id.to_string(),
            id_number: None,
            template: template.to_string(),
            template_name: template.to_string(),
            description: String::new(),
            created: "2026-01-15T10:00:00Z".to_string(),
            folder: "ID0001_My_Project".to_string(),
            path: "/projects/ID0001_My_Project".to_string(),
            variables: BTreeMap::new(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            auto_tags: Vec::new(),
            provisioning: false,
        }
    }

    #[test]
    fn parse_exact_field() {
        let terms: Vec<String> = vec!["template=music-video".to_string()];
        let preds = parse(&terms);
        assert_eq!(preds.len(), 1);
        assert!(matches!(
            &preds[0],
            Predicate::Field { key, pattern: Pattern::Exact(v) }
            if key == "template" && v == "music-video"
        ));
    }

    #[test]
    fn parse_prefix_field() {
        let terms: Vec<String> = vec!["artist=Aria*".to_string()];
        let preds = parse(&terms);
        assert!(matches!(
            &preds[0],
            Predicate::Field { key, pattern: Pattern::Prefix(p) }
            if key == "artist" && p == "Aria"
        ));
    }

    #[test]
    fn parse_date_after() {
        let terms: Vec<String> = vec!["created>2026-01-01".to_string()];
        let preds = parse(&terms);
        assert!(matches!(
            &preds[0],
            Predicate::After { key, value } if key == "created" && value == "2026-01-01"
        ));
    }

    #[test]
    fn parse_tag() {
        let terms: Vec<String> = vec!["tag:draft".to_string()];
        let preds = parse(&terms);
        assert!(matches!(&preds[0], Predicate::Tag(Pattern::Exact(v)) if v == "draft"));
    }

    #[test]
    fn parse_tag_glob() {
        let terms: Vec<String> = vec!["tag:client/*".to_string()];
        let preds = parse(&terms);
        assert!(matches!(&preds[0], Predicate::Tag(Pattern::Prefix(p)) if p == "client/"));
    }

    #[test]
    fn evaluate_exact_tag_match() {
        let meta = make_meta("ID0001", "music-video", &["draft", "client/Acme"]);
        let preds = parse(&["tag:draft".to_string()]);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_tag_glob_match() {
        let meta = make_meta("ID0001", "music-video", &["client/Acme_Corp"]);
        let preds = parse(&["tag:client/*".to_string()]);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_tag_no_match() {
        let meta = make_meta("ID0001", "music-video", &["draft"]);
        let preds = parse(&["tag:urgent".to_string()]);
        assert!(!evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_field_exact() {
        let meta = make_meta("ID0001", "music-video", &[]);
        let preds = parse(&["template=music-video".to_string()]);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_date_after() {
        let meta = make_meta("ID0001", "music-video", &[]);
        let preds = parse(&["created>2026-01-01".to_string()]);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_date_before() {
        let meta = make_meta("ID0001", "music-video", &[]);
        let preds = parse(&["created<2027-01-01".to_string()]);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_multi_clause_and() {
        let meta = make_meta("ID0001", "music-video", &["draft"]);
        let terms: Vec<String> = vec!["template=music-video".to_string(), "tag:draft".to_string()];
        let preds = parse(&terms);
        assert!(evaluate(&preds, &meta));
    }

    #[test]
    fn evaluate_unknown_key_is_false() {
        let meta = make_meta("ID0001", "test", &[]);
        let preds = parse(&["nonexistent_field=anything".to_string()]);
        assert!(!evaluate(&preds, &meta));
    }

    // ---------------------------------------------------------------------
    // Free-text (default) mode
    // ---------------------------------------------------------------------

    fn make_full_meta(
        id: &str,
        template: &str,
        template_name: &str,
        folder: &str,
        path: &str,
        tags: &[&str],
        vars: &[(&str, &str)],
    ) -> Metadata {
        Metadata {
            id: id.to_string(),
            id_number: None,
            template: template.to_string(),
            template_name: template_name.to_string(),
            description: String::new(),
            created: "2026-01-15T10:00:00Z".to_string(),
            folder: folder.to_string(),
            path: path.to_string(),
            variables: vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            auto_tags: Vec::new(),
            provisioning: false,
        }
    }

    #[test]
    fn parse_bare_term_becomes_free_predicate() {
        let preds = parse(&["ariana".to_string()]);
        assert!(matches!(&preds[0], Predicate::Free(s) if s == "ariana"));
    }

    #[test]
    fn parse_empty_term_is_skipped() {
        let preds = parse(&["".to_string(), "   ".to_string()]);
        assert!(preds.is_empty());
    }

    #[test]
    fn free_matches_variable_value() {
        let meta = make_full_meta(
            "ID0001",
            "music-video",
            "Music Video",
            "ID0001_Lullaby",
            "/projects/ID0001_Lullaby",
            &[],
            &[("artist", "Ariana_Grande"), ("title", "Lullaby")],
        );
        assert!(evaluate(&parse(&["ariana".to_string()]), &meta));
        assert!(evaluate(&parse(&["lullaby".to_string()]), &meta));
    }

    #[test]
    fn free_matches_tag() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "ID0001",
            "/projects/x",
            &["draft", "client/Acme"],
            &[],
        );
        assert!(evaluate(&parse(&["draft".to_string()]), &meta));
        assert!(evaluate(&parse(&["acme".to_string()]), &meta));
    }

    #[test]
    fn free_matches_folder_template_id() {
        let meta = make_full_meta(
            "ID0042",
            "music-video",
            "Music Video",
            "ID0042_Cool_Track",
            "/projects/ID0042_Cool_Track",
            &[],
            &[],
        );
        // folder
        assert!(evaluate(&parse(&["cool_track".to_string()]), &meta));
        // template slug
        assert!(evaluate(&parse(&["music-video".to_string()]), &meta));
        // template display name (case-insensitive)
        assert!(evaluate(&parse(&["MUSIC VIDEO".to_string()]), &meta));
        // ID
        assert!(evaluate(&parse(&["ID0042".to_string()]), &meta));
    }

    #[test]
    fn free_is_case_insensitive() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "Lullaby",
            "/projects/Lullaby",
            &[],
            &[("artist", "Ariana_Grande")],
        );
        assert!(evaluate(&parse(&["ARIANA".to_string()]), &meta));
        assert!(evaluate(&parse(&["ariana_grande".to_string()]), &meta));
    }

    #[test]
    fn free_substring_not_just_prefix() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "ID0001",
            "/projects/x",
            &[],
            &[("artist", "Bad_Bunny")],
        );
        // Substring inside the value
        assert!(evaluate(&parse(&["bunny".to_string()]), &meta));
        // Also middle of word
        assert!(evaluate(&parse(&["d_b".to_string()]), &meta));
    }

    #[test]
    fn free_does_not_match_path() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "ProjectFolder",
            "/home/alice/Documents/secret-stash",
            &[],
            &[],
        );
        // The substring "stash" appears only in path — should NOT match
        assert!(!evaluate(&parse(&["stash".to_string()]), &meta));
        // The home-directory name appears only in path — should NOT match
        assert!(!evaluate(&parse(&["alice".to_string()]), &meta));
    }

    #[test]
    fn free_no_match_returns_false() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "Hello",
            "/x",
            &[],
            &[("name", "World")],
        );
        assert!(!evaluate(&parse(&["xyzzy".to_string()]), &meta));
    }

    #[test]
    fn free_multi_term_ands_together() {
        let meta = make_full_meta(
            "ID0001",
            "test",
            "Test",
            "ID0001",
            "/x",
            &[],
            &[("artist", "Ariana_Grande"), ("title", "Lullaby")],
        );
        // Both terms match (different fields) → true
        assert!(evaluate(
            &parse(&["ariana".to_string(), "lullaby".to_string()]),
            &meta
        ));
        // One missing → false
        assert!(!evaluate(
            &parse(&["ariana".to_string(), "absent".to_string()]),
            &meta
        ));
    }

    #[test]
    fn free_combines_with_explicit_clauses() {
        let meta = make_full_meta(
            "ID0001",
            "music-video",
            "Music Video",
            "ID0001_Lullaby",
            "/x",
            &["draft"],
            &[("artist", "Ariana_Grande")],
        );
        // Free + tag clause both match
        assert!(evaluate(
            &parse(&["ariana".to_string(), "tag:draft".to_string()]),
            &meta
        ));
        // Free + tag clause where tag doesn't match
        assert!(!evaluate(
            &parse(&["ariana".to_string(), "tag:urgent".to_string()]),
            &meta
        ));
        // Free + field clause both match
        assert!(evaluate(
            &parse(&["ariana".to_string(), "template=music-video".to_string()]),
            &meta
        ));
    }
}
