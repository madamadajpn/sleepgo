//! Conversions between egui char indices, byte offsets and LSP positions
//! (zero-based line, column in UTF-16 code units).

pub fn char_to_lsp(text: &str, char_idx: usize) -> (u32, u32) {
    let mut line = 0;
    let mut col = 0;
    for c in text.chars().take(char_idx) {
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += c.len_utf16() as u32;
        }
    }
    (line, col)
}

pub fn lsp_to_char(text: &str, line: u32, col: u32) -> usize {
    let mut idx = 0;
    let mut chars = text.chars();
    let mut current = 0;
    while current < line {
        match chars.next() {
            Some('\n') => current += 1,
            Some(_) => {}
            None => return idx,
        }
        idx += 1;
    }
    let mut units = 0;
    for c in chars {
        if c == '\n' || units >= col {
            break;
        }
        units += c.len_utf16() as u32;
        idx += 1;
    }
    idx
}

pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices().nth(char_idx).map_or(text.len(), |(b, _)| b)
}

pub fn is_ident(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Char index where the identifier ending at `char_idx` starts.
pub fn word_start(text: &str, char_idx: usize) -> usize {
    let before: Vec<char> = text.chars().take(char_idx).collect();
    let len = before.iter().rev().take_while(|c| is_ident(**c)).count();
    before.len() - len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_round_trip() {
        let text = "ab\nc😀d\n\nx";
        for idx in 0..=text.chars().count() {
            let (line, col) = char_to_lsp(text, idx);
            assert_eq!(lsp_to_char(text, line, col), idx, "idx {idx}");
        }
        // The emoji is two UTF-16 units.
        assert_eq!(char_to_lsp(text, 5), (1, 3));
    }

    #[test]
    fn lsp_to_char_clamps() {
        assert_eq!(lsp_to_char("ab\ncd", 0, 99), 2);
        assert_eq!(lsp_to_char("ab\ncd", 9, 0), 5);
    }

    #[test]
    fn words() {
        assert_eq!(word_start("fmt.Pri", 7), 4);
        assert_eq!(word_start("fmt.", 4), 4);
        assert_eq!(word_start("x := abc", 8), 5);
        assert_eq!(char_to_byte("é1", 1), 2);
    }
}
