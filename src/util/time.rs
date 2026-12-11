//! One clock.

/// What the clock answers while the `time:frozen` decision is armed: a
/// test that checks the bytes a stamp lands in needs a stamp it knows.
pub const FROZEN: &str = "2026-01-01T00:00:00Z";

/// Current UTC timestamp, ISO-8601 with seconds precision.
///
/// Seconds, not milliseconds, because this string is compared lexicographically
/// (`created > "2026-01-01"` in a search, journal entries sorted as text) and a
/// fixed-width representation is what makes that correct.
///
/// [`FROZEN`] while `time:frozen` is armed (a debug build under test; the
/// decision is compiled out of a release).
pub fn now_iso8601() -> String {
    if crate::util::faults::is_armed("time:frozen") {
        return FROZEN.to_string();
    }
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// A file's time as the same fixed-width UTC stamp, so a `created` read from
/// a folder's own date and a `touched` read from a file's mtime sort as text
/// beside the stamps fastf wrote itself.
pub fn iso8601_of(at: std::time::SystemTime) -> String {
    let at: chrono::DateTime<chrono::Utc> = at.into();
    at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Current UTC timestamp with milliseconds, for a log line: fixed width, so a
/// log still sorts as text, and fine enough to order the steps of one move.
pub fn now_iso8601_millis() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// An ISO-8601 stamp as a person reads it here: local time, to the second,
/// `2026-09-25 16:03:11`, in the offset the system had at that instant, so a
/// stamp from the other side of a daylight-saving change reads in the offset
/// it was written in. Anything that does not parse is shown as it is.
pub fn local_readable(stamp: &str) -> String {
    use chrono::TimeZone;
    match chrono::DateTime::parse_from_rfc3339(stamp) {
        Ok(at) => readable_at(
            stamp,
            chrono::Local
                .offset_from_utc_datetime(&at.naive_utc())
                .local_minus_utc(),
        ),
        Err(_) => stamp.to_string(),
    }
}

/// [`local_readable`] at a fixed offset, `offset_seconds` east of UTC: what
/// the app shows, since `update` reads no environment and is handed the
/// offset once ([`local_offset_seconds`]). Anything that does not parse is
/// shown as it is.
pub fn readable_at(stamp: &str, offset_seconds: i32) -> String {
    at_offset(stamp, offset_seconds).unwrap_or_else(|| stamp.to_string())
}

/// `stamp` at `offset_seconds` east of UTC as `YYYY-MM-DD HH:MM:SS`, or
/// `None` when it is no ISO-8601 time (a day written by hand). An offset of
/// a day or more is no offset any zone has, and reads as UTC.
pub fn at_offset(stamp: &str, offset_seconds: i32) -> Option<String> {
    let at = chrono::DateTime::parse_from_rfc3339(stamp).ok()?;
    let offset = chrono::FixedOffset::east_opt(offset_seconds)
        .unwrap_or_else(|| chrono::FixedOffset::east_opt(0).expect("zero is an offset"));
    Some(
        at.with_timezone(&offset)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
}

/// The system's offset from UTC now, in seconds east: what the app is handed
/// once when it starts.
pub fn local_offset_seconds() -> i32 {
    chrono::Local::now().offset().local_minus_utc()
}

/// The zone a local time is read in, for a line that says so: `local time,
/// UTC+02:00`, or `local time, UTC` at no offset.
pub fn zone_label(offset_seconds: i32) -> String {
    if offset_seconds == 0 {
        return "local time, UTC".to_string();
    }
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let minutes = offset_seconds.unsigned_abs() / 60;
    format!(
        "local time, UTC{sign}{:02}:{:02}",
        minutes / 60,
        minutes % 60
    )
}

/// The local wall-clock time as `HH:MM:SS` — what a message log stamps a
/// line with, for a person reading it back a minute later.
pub fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Seconds since the Unix epoch, now.
pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// `at` as a person's strftime `format` renders it, or `None` when the format
/// holds a piece no date fills in (`%Q`, a lone `%`). The one door for a
/// format somebody typed: chrono's formatter fails on such a piece only as it
/// is written out, and `to_string` turns that failure into a panic.
pub fn format_date(at: &chrono::DateTime<chrono::Local>, format: &str) -> Option<String> {
    use chrono::format::{Item, StrftimeItems};
    let items: Vec<Item<'_>> = StrftimeItems::new(format).collect();
    if items.iter().any(|item| matches!(item, Item::Error)) {
        return None;
    }
    Some(at.format_with_items(items.into_iter()).to_string())
}

/// [`format_date`] for the local time now.
pub fn local_date(format: &str) -> Option<String> {
    format_date(&chrono::Local::now(), format)
}

#[cfg(test)]
mod tests {
    use super::{now_iso8601, zone_label};

    #[test]
    fn a_zone_is_named_by_its_offset_from_utc() {
        assert_eq!(zone_label(0), "local time, UTC");
        assert_eq!(zone_label(3600), "local time, UTC+01:00");
        assert_eq!(zone_label(19_800), "local time, UTC+05:30");
        assert_eq!(zone_label(-12_600), "local time, UTC-03:30");
    }

    #[test]
    fn the_stamp_is_fixed_width_utc_and_sorts_as_text() {
        let now = now_iso8601();
        assert_eq!(now.len(), 20, "fixed width: {now}");
        assert!(now.ends_with('Z'), "UTC: {now}");
        assert_eq!(&now[4..5], "-");
        assert_eq!(&now[10..11], "T");
        // Lexicographic order is chronological order, which is what the search
        // predicates and the journal both rely on.
        assert!("2026-01-01T00:00:00Z" < now.as_str());
    }

    /// A stamp read at an offset lands on the offset's own day and hour;
    /// what is no time is shown as written.
    #[test]
    fn a_stamp_reads_at_the_offset_it_is_handed() {
        use super::{at_offset, readable_at};
        assert_eq!(
            readable_at("2026-01-12T17:30:00Z", 14 * 3600),
            "2026-01-13 07:30:00"
        );
        assert_eq!(
            readable_at("2026-01-12T17:30:00Z", -5 * 3600),
            "2026-01-12 12:30:00"
        );
        assert_eq!(
            readable_at("2026-01-12T17:30:00Z", 0),
            "2026-01-12 17:30:00"
        );
        assert_eq!(at_offset("2026-01-13", 3600), None);
        assert_eq!(readable_at("Remember", 3600), "Remember");
        assert_eq!(
            readable_at("2026-01-12T17:30:00Z", 86_400),
            "2026-01-12 17:30:00",
            "no zone is a day from UTC"
        );
    }

    #[test]
    fn a_file_time_renders_as_the_same_stamp() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_767_225_600);
        let stamp = super::iso8601_of(at);
        assert_eq!(stamp, "2026-01-01T00:00:00Z");
        assert_eq!(stamp.len(), now_iso8601().len());
    }

    /// The formats the guides show render as chrono always rendered them, and
    /// a piece no date fills in is an answer, never a panic.
    #[test]
    fn a_date_format_renders_or_says_it_cannot() {
        use chrono::TimeZone;
        let at = chrono::Local
            .with_ymd_and_hms(2026, 3, 7, 9, 5, 0)
            .single()
            .expect("a local time with one reading");
        let render = |format: &str| super::format_date(&at, format);
        assert_eq!(render("%Y-%m-%d").as_deref(), Some("2026-03-07"));
        assert_eq!(render("%d-%m-%Y").as_deref(), Some("07-03-2026"));
        assert_eq!(render("%Y%m%d").as_deref(), Some("20260307"));
        assert_eq!(render("%y.%-m.%-d").as_deref(), Some("26.3.7"));
        assert_eq!(render("week %V").as_deref(), Some("week 10"));
        assert_eq!(render("plain words").as_deref(), Some("plain words"));
        assert_eq!(render("%Q"), None);
        assert_eq!(render("%Y-%"), None);
        assert_eq!(render("%Y-%m-%d %Q"), None);
    }
}
