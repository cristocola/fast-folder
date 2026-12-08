//! Which notes a reader keeps, and what kind a note is: one definition for
//! `fastf notes`, `fastf journal`, `fastf peek` and the app's notes view, so
//! "the notes that match" means the same wherever it is asked.
//!
//! Nothing here is stored. A **kind** is the writer's convention, read from
//! the note's first words (`lesson: …`, `decision: …`, `venture B03: …`);
//! fastf gives it no meaning beyond being something to filter on, and a note
//! with no kind is an ordinary note.

use super::{Note, starts_with_a_day};

/// What a reader asks of the notes. Every field left `None` keeps everything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteFilter {
    /// A dated note whose timestamp, as text, is not less than this. Dates
    /// sort as text because fastf writes ISO-8601, so `2026-05` and
    /// `2026-05-01T10:00:00Z` are both answers.
    pub since: Option<String>,
    /// A dated note whose timestamp, cut to this value's length, is not
    /// greater than it: `2026-05` keeps the whole of May.
    pub until: Option<String>,
    /// A substring of the note's whole text, any line of it, ignoring case.
    grep: Option<String>,
    /// The note's kind ([`kind_of`]), ignoring case.
    pub kind: Option<String>,
}

impl NoteFilter {
    /// A filter of these four answers; `grep` is lowered once here, not per
    /// note.
    pub fn new(
        since: Option<String>,
        until: Option<String>,
        grep: Option<String>,
        kind: Option<String>,
    ) -> Self {
        NoteFilter {
            since,
            until,
            grep: grep.map(|g| g.to_lowercase()),
            // `lesson:` is how a kind is written in a note, so it is how it
            // is typed after `--kind` too; the colon is not part of the word.
            kind: kind.map(|k| k.trim().trim_end_matches(':').trim_end().to_string()),
        }
    }

    /// Whether any question is asked at all: a reader that says "no notes
    /// match" rather than "no notes yet" needs to know.
    pub fn is_narrowing(&self) -> bool {
        self.since.is_some() || self.until.is_some() || self.grep.is_some() || self.kind.is_some()
    }

    /// Whether `note` is one of the notes asked for. A note without a date
    /// fastf can order (the undated note above the first entry, a hand-written
    /// `- Remember — …`) is left out whenever a date bound is given, since
    /// there is nothing to compare, and kept otherwise.
    pub fn keeps(&self, note: &Note) -> bool {
        let dated = note.timestamp.as_deref().filter(|_| note.is_dated());
        self.dates_keep(dated)
            && self.grep_keeps(&note.text)
            && self.kind.as_deref().is_none_or(|kind| {
                kind_of(&note.text).is_some_and(|k| k.eq_ignore_ascii_case(kind))
            })
    }

    /// Whether a dated event that is not a note (a todo ticked or added, on
    /// the journal's timeline) is asked for. Such an event has no kind, so a
    /// `kind` leaves every one of them out.
    pub fn keeps_event(&self, timestamp: &str, text: &str) -> bool {
        self.kind.is_none()
            && self.dates_keep(Some(timestamp).filter(|ts| starts_with_a_day(ts)))
            && self.grep_keeps(text)
    }

    fn dates_keep(&self, timestamp: Option<&str>) -> bool {
        if self.since.is_none() && self.until.is_none() {
            return true;
        }
        let Some(ts) = timestamp else {
            return false;
        };
        let after = self.since.as_deref().is_none_or(|since| ts >= since);
        // `get`, never a byte slice: a hand-edited file can hold any text
        // where the timestamp goes, and a cut inside a character panics. A
        // stamp shorter than the bound (a day written by hand) is compared
        // whole.
        let before = self
            .until
            .as_deref()
            .is_none_or(|until| ts.get(..until.len()).unwrap_or(ts) <= until);
        after && before
    }

    fn grep_keeps(&self, text: &str) -> bool {
        self.grep
            .as_deref()
            .is_none_or(|needle| text_contains(text, needle))
    }
}

/// Whether `text` holds `needle_lower` (already lowercased), ignoring case:
/// the one comparison `--grep` and the app's filter make.
pub fn text_contains(text: &str, needle_lower: &str) -> bool {
    text.to_lowercase().contains(needle_lower)
}

/// The longest first word a kind may be.
const KIND_MAX: usize = 20;

/// How many words may stand between the kind and its colon (`venture B01,
/// B03:`).
const QUALIFIERS_MAX: usize = 3;

/// The kind a note was written as, read from its first line: the first word
/// when it is 2 to 20 letters and is followed by a colon and then a space or
/// the end of the line. Up to three words may come between the word and its
/// colon when each holds a digit, as an id does (`venture B03:`,
/// `venture B01, B03:`), so a sentence that happens to hold a colon
/// (`we learned a lesson: …`, `meeting at 10:30`) has no kind, and neither
/// has a link (`http://…`).
///
/// The kind is returned as written; callers compare it ignoring case.
pub fn kind_of(text: &str) -> Option<&str> {
    let line = text.lines().next()?.trim_start();
    let word_end = line
        .char_indices()
        .find(|(_, c)| !c.is_alphabetic())
        .map_or(line.len(), |(i, _)| i);
    let word = &line[..word_end];
    let letters = word.chars().count();
    if !(2..=KIND_MAX).contains(&letters) {
        return None;
    }
    let mut rest = &line[word_end..];
    let mut qualifiers = 0;
    loop {
        if let Some(after) = rest.strip_prefix(':') {
            return (after.is_empty() || after.starts_with(' ')).then_some(word);
        }
        let candidate = rest.strip_prefix(' ')?;
        let end = candidate
            .char_indices()
            .find(|(_, c)| !(c.is_alphanumeric() || *c == ','))
            .map_or(candidate.len(), |(i, _)| i);
        let qualifier = &candidate[..end];
        if qualifiers == QUALIFIERS_MAX || !qualifier.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        qualifiers += 1;
        rest = &candidate[end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(timestamp: Option<&str>, text: &str) -> Note {
        Note {
            timestamp: timestamp.map(str::to_string),
            text: text.to_string(),
        }
    }

    #[test]
    fn the_kind_is_the_first_word_before_a_colon() {
        let table: &[(&str, Option<&str>)] = &[
            ("lesson: ask for the stems first", Some("lesson")),
            ("Lesson: ask again", Some("Lesson")),
            ("decision: master at 24 fps", Some("decision")),
            ("venture B03: opened the account", Some("venture")),
            ("venture B01, B03: both", Some("venture")),
            ("lesson:", Some("lesson")),
            ("lesson:\nthe rest on the next line", Some("lesson")),
            ("we learned a lesson: never", None),
            ("http://example.com is down", None),
            ("meeting at 10:30 went well", None),
            ("meeting 10:30 went well", None),
            ("a note with no colon", None),
            ("x: one letter is no kind", None),
            ("abcdefghijklmnopqrstu: twenty-one letters", None),
            ("mail desk: two words without a digit", None),
            ("venture B01 B02 B03 B04: four qualifiers", None),
            ("", None),
            ("plain first line\nlesson: on the second line", None),
        ];
        for (text, kind) in table {
            assert_eq!(kind_of(text), *kind, "kind_of({text:?})");
        }
    }

    #[test]
    fn a_kind_is_compared_ignoring_case() {
        let filter = NoteFilter::new(None, None, None, Some("LESSON".into()));
        assert!(filter.keeps(&note(Some("2026-01-01T00:00:00Z"), "lesson: x")));
        assert!(filter.keeps(&note(Some("2026-01-01T00:00:00Z"), "Lesson: x")));
        assert!(!filter.keeps(&note(Some("2026-01-01T00:00:00Z"), "a lesson: x")));
    }

    /// A kind typed as it is written in a note, colon and all, is the same
    /// kind.
    #[test]
    fn a_kind_typed_with_its_colon_is_the_kind() {
        let filter = NoteFilter::new(None, None, None, Some("lesson:".into()));
        assert!(filter.keeps(&note(Some("2026-01-01T00:00:00Z"), "lesson: x")));
        let filter = NoteFilter::new(None, None, None, Some(" Lesson : ".into()));
        assert!(filter.keeps(&note(Some("2026-01-01T00:00:00Z"), "lesson: x")));
    }

    #[test]
    fn until_keeps_the_whole_of_its_prefix() {
        let may = NoteFilter::new(None, Some("2026-05".into()), None, None);
        assert!(may.keeps(&note(Some("2026-05-31T23:59:59Z"), "x")));
        assert!(may.keeps(&note(Some("2026-04-01T00:00:00Z"), "x")));
        assert!(!may.keeps(&note(Some("2026-06-01T00:00:00Z"), "x")));
        // A day written by hand, shorter than the bound, is compared whole.
        let stamp = NoteFilter::new(None, Some("2026-05-01T10:00:00Z".into()), None, None);
        assert!(stamp.keeps(&note(Some("2026-05-01"), "x")));
    }

    #[test]
    fn since_takes_a_full_timestamp_too() {
        let filter = NoteFilter::new(Some("2026-12-08T10:00:00Z".into()), None, None, None);
        assert!(filter.keeps(&note(Some("2026-12-08T10:00:00Z"), "x")));
        assert!(!filter.keeps(&note(Some("2026-12-08T09:59:59Z"), "x")));
    }

    #[test]
    fn a_date_bound_leaves_out_what_has_no_date() {
        let since = NoteFilter::new(Some("2026".into()), None, None, None);
        assert!(!since.keeps(&note(None, "the undated note")));
        assert!(!since.keeps(&note(Some("Remember"), "a hand-written word")));
        let open = NoteFilter::default();
        assert!(open.keeps(&note(None, "the undated note")));
        assert!(open.keeps(&note(Some("Remember"), "a hand-written word")));
    }

    #[test]
    fn grep_reads_every_line_ignoring_case() {
        let filter = NoteFilter::new(None, None, Some("CoDeC".into()), None);
        assert!(filter.keeps(&note(Some("2026-01-01"), "first line\n  the codec broke")));
        assert!(!filter.keeps(&note(Some("2026-01-01"), "nothing here")));
    }

    #[test]
    fn an_event_has_no_kind() {
        let any = NoteFilter::default();
        assert!(any.keeps_event("2026-01-01T00:00:00Z", "ticked"));
        let lessons = NoteFilter::new(None, None, None, Some("lesson".into()));
        assert!(!lessons.keeps_event("2026-01-01T00:00:00Z", "lesson: ticked"));
    }
}
