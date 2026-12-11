//! Text a program wrote, made safe to print into a terminal.

use std::borrow::Cow;

/// `text` with each control character (an escape, a carriage return, a tab,
/// the C1 codes) turned into a space, one for one. What fastf prints of a
/// note, a to-do, a folder name or a hand-edited file may have come from
/// another program or a cloned project; printed raw, an escape sequence in it
/// recolours or clears the user's terminal, and a carriage return draws over
/// the line. The stored text is never changed, and `--json` prints it as
/// stored.
pub fn printable(text: &str) -> Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::printable;
    use std::borrow::Cow;

    #[test]
    fn a_control_character_becomes_one_space_and_nothing_else_changes() {
        assert_eq!(
            printable("x \u{1b}[31mred\u{1b}[0m \u{1b}[2J\r\u{9b}2J\ttab"),
            "x  [31mred [0m  [2J  2J tab"
        );
    }

    #[test]
    fn text_with_none_is_not_copied() {
        assert!(matches!(printable("Café 日本語 ✓"), Cow::Borrowed(_)));
    }
}
