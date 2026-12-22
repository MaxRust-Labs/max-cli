use unicode_width::UnicodeWidthStr;

/// Unicode-safe single/multi-line text editor with byte-aligned cursor tracking.
#[derive(Debug, Clone, Default)]
pub struct TextInput {
    text: String,
    /// Cursor position in UTF-8 bytes (always on a `char` boundary).
    cursor: usize,
}

impl TextInput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub fn set_text(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.len();
    }

    pub fn take(&mut self) -> String {
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    pub fn insert_char(&mut self, ch: char) {
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    pub fn insert_newline(&mut self) {
        self.insert_char('\n');
    }

    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let prev = self.prev_char_boundary(self.cursor);
        self.text.drain(prev..self.cursor);
        self.cursor = prev;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.text.len() {
            return false;
        }
        let next = self.next_char_boundary(self.cursor);
        self.text.drain(self.cursor..next);
        true
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor = self.prev_char_boundary(self.cursor);
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.text.len() {
            self.cursor = self.next_char_boundary(self.cursor);
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.text.len();
    }

    pub fn move_word_left(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let mut idx = self.cursor;
        // Skip whitespace before cursor
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            if self.text[prev..idx].chars().all(char::is_whitespace) {
                idx = prev;
            } else {
                break;
            }
        }
        // Skip non-whitespace word characters
        while idx > 0 {
            let prev = self.prev_char_boundary(idx);
            if self.text[prev..idx].chars().all(|c| !c.is_whitespace()) {
                idx = prev;
            } else {
                break;
            }
        }
        self.cursor = idx;
    }

    pub fn move_word_right(&mut self) {
        let len = self.text.len();
        if self.cursor >= len {
            return;
        }
        let mut idx = self.cursor;
        while idx < len {
            let next = self.next_char_boundary(idx);
            if self.text[idx..next].chars().all(|c| !c.is_whitespace()) {
                idx = next;
            } else {
                break;
            }
        }
        while idx < len {
            let next = self.next_char_boundary(idx);
            if self.text[idx..next].chars().all(char::is_whitespace) {
                idx = next;
            } else {
                break;
            }
        }
        self.cursor = idx;
    }

    pub fn delete_prev_word(&mut self) -> bool {
        let old = self.cursor;
        self.move_word_left();
        if self.cursor == old {
            return false;
        }
        self.text.drain(self.cursor..old);
        true
    }

    pub fn kill_to_start(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let line_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        if line_start == self.cursor {
            return self.backspace();
        }
        self.text.drain(line_start..self.cursor);
        self.cursor = line_start;
        true
    }

    pub fn kill_to_end(&mut self) -> bool {
        if self.cursor >= self.text.len() {
            return false;
        }
        let line_end = self.text[self.cursor..]
            .find('\n')
            .map(|rel| self.cursor + rel)
            .unwrap_or(self.text.len());
        if line_end == self.cursor {
            return self.delete();
        }
        self.text.drain(self.cursor..line_end);
        true
    }

    pub fn move_up(&mut self) -> bool {
        let before = &self.text[..self.cursor];
        let Some(cur_nl) = before.rfind('\n') else {
            return false;
        };
        let col_chars = before[cur_nl + 1..].chars().count();
        let prev_start = before[..cur_nl].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let prev_line = &self.text[prev_start..cur_nl];
        let offset = prev_line
            .char_indices()
            .nth(col_chars)
            .map(|(i, _)| i)
            .unwrap_or(prev_line.len());
        self.cursor = prev_start + offset;
        true
    }

    pub fn move_down(&mut self) -> bool {
        let Some(rel_nl) = self.text[self.cursor..].find('\n') else {
            return false;
        };
        let cur_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let col_chars = self.text[cur_start..self.cursor].chars().count();
        let next_start = self.cursor + rel_nl + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map(|rel| next_start + rel)
            .unwrap_or(self.text.len());
        let next_line = &self.text[next_start..next_end];
        let offset = next_line
            .char_indices()
            .nth(col_chars)
            .map(|(i, _)| i)
            .unwrap_or(next_line.len());
        self.cursor = next_start + offset;
        true
    }

    pub fn line_count(&self) -> usize {
        self.text.split('\n').count().max(1)
    }

    /// Returns `(line_index, display_column_width)` of the cursor for terminal placement.
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor];
        let mut line_idx = 0usize;
        let mut last_line_start = 0usize;
        for (i, ch) in before.char_indices() {
            if ch == '\n' {
                line_idx += 1;
                last_line_start = i + 1;
            }
        }
        let col = UnicodeWidthStr::width(&before[last_line_start..]);
        (line_idx, col)
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        let mut i = idx.saturating_sub(1);
        while i > 0 && !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        let mut i = idx + 1;
        while i < self.text.len() && !self.text.is_char_boundary(i) {
            i += 1;
        }
        i.min(self.text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyrillic_editing_and_cursor_movement() {
        let mut input = TextInput::new();
        for ch in "Привет мир".chars() {
            input.insert_char(ch);
        }
        assert_eq!(input.as_str(), "Привет мир");
        assert_eq!(input.cursor_line_col(), (0, 10));

        // Move left 4 chars (" мир") and insert comma
        for _ in 0..4 {
            input.move_left();
        }
        input.insert_char(',');
        assert_eq!(input.as_str(), "Привет, мир");
        assert_eq!(input.cursor_line_col(), (0, 7));

        // Backspace removes comma
        assert!(input.backspace());
        assert_eq!(input.as_str(), "Привет мир");

        // Delete removes space
        assert!(input.delete());
        assert_eq!(input.as_str(), "Приветмир");

        // Home and End
        input.move_home();
        assert_eq!(input.cursor_line_col(), (0, 0));
        input.insert_char('«');
        input.move_end();
        input.insert_char('»');
        assert_eq!(input.as_str(), "«Приветмир»");
    }

    #[test]
    fn multiline_cursor_coordinates() {
        let mut input = TextInput::new();
        input.set_text("Строка 1\nВторая");
        assert_eq!(input.line_count(), 2);
        assert_eq!(input.cursor_line_col(), (1, 6));

        input.move_left();
        input.move_left();
        assert_eq!(input.cursor_line_col(), (1, 4));
    }

    #[test]
    fn word_navigation_kill_and_vertical_cursor_movement() {
        let mut input = TextInput::new();
        input.set_text("привет мир rust");
        input.move_word_left();
        assert_eq!(input.cursor_line_col(), (0, 11));
        assert!(input.delete_prev_word());
        assert_eq!(input.as_str(), "привет rust");
        input.move_word_right();
        assert_eq!(input.cursor_line_col(), (0, 11));
        assert!(input.kill_to_start());
        assert_eq!(input.as_str(), "");

        input.set_text("первая\nвторая\nтретья");
        assert!(input.move_up());
        assert_eq!(input.cursor_line_col(), (1, 6));
        assert!(input.move_up());
        assert_eq!(input.cursor_line_col(), (0, 6));
        assert!(!input.move_up());
        assert!(input.move_down());
        assert_eq!(input.cursor_line_col(), (1, 6));
        assert!(input.kill_to_end());
        assert_eq!(input.as_str(), "первая\nвтораятретья");
    }
}
