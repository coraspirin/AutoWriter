use unicode_normalization::UnicodeNormalization;

use crate::config::TAB_WIDTH;

/// Metni yazmaya hazirlar: NFC, satir sonlari `\n`, tab'lar `TAB_WIDTH`
/// sutun duzenine acilir (Python `expandtabs` semantigi). NFC once uygulanir,
/// boylece ayrisik karakterler tek sutun sayilir.
pub fn prepare_text(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    let normalized = nfc.replace("\r\n", "\n").replace('\r', "\n");

    let mut out = String::with_capacity(normalized.len());
    let mut column = 0usize;
    for ch in normalized.chars() {
        match ch {
            '\n' => {
                out.push('\n');
                column = 0;
            }
            '\t' => {
                let spaces = TAB_WIDTH - column % TAB_WIDTH;
                out.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            // Backspace, Esc vb. denetim karakterleri hedefte tuş olarak yorumlanır.
            c if c.is_control() => {}
            _ => {
                out.push(ch);
                column += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::prepare_text;

    #[test]
    fn normalizes_line_endings() {
        assert_eq!(prepare_text("a\r\nb\rc"), "a\nb\nc");
    }

    #[test]
    fn expands_tabs_to_tab_width_stops() {
        assert_eq!(prepare_text("\tx"), "    x");
        assert_eq!(prepare_text("ab\tx"), "ab  x");
        assert_eq!(prepare_text("abcd\tx"), "abcd    x");
    }

    #[test]
    fn resets_tab_column_after_newline() {
        assert_eq!(prepare_text("ab\n\tx"), "ab\n    x");
    }

    #[test]
    fn applies_nfc_normalization() {
        assert_eq!(prepare_text("c\u{0327}"), "ç");
    }

    #[test]
    fn decomposed_char_counts_as_one_column() {
        assert_eq!(prepare_text("c\u{0327}\tx"), "ç   x");
    }

    #[test]
    fn drops_control_characters_except_newline_and_tab() {
        assert_eq!(prepare_text("a\u{8}b\u{1b}c\u{c}d\u{7f}e"), "abcde");
        assert_eq!(prepare_text("a\tb\nc"), "a   b\nc");
    }

    #[test]
    fn empty_input_gives_empty_output() {
        assert_eq!(prepare_text(""), "");
    }
}
