//! UTF-8 safe multiline input buffer with full cursor editing, word deletion,
//! and bracketed-paste insertion.

/// Editable multiline text buffer backed by a `String` and char-boundary cursor.
#[derive(Debug, Clone, Default)]
pub struct InputBuffer {
    text: String,
    cursor: usize,
}

impl InputBuffer {
    /// Creates an empty input buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the full buffer contents.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Returns the byte offset of the cursor (always on a valid UTF-8 char boundary).
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Returns `true` when the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Replaces the entire contents and places the cursor at the end.
    pub fn set(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.len();
    }

    /// Takes ownership of the text and resets the cursor to 0.
    pub fn take(&mut self) -> String {
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    /// Clears the buffer and resets the cursor.
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// Inserts a single character at the cursor position.
    pub fn insert_char(&mut self, ch: char) {
        self.clamp_cursor();
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    /// Inserts an arbitrary string (e.g. from bracketed paste) at the cursor.
    pub fn insert_str(&mut self, s: &str) {
        self.clamp_cursor();
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        self.text.insert_str(self.cursor, &normalized);
        self.cursor += normalized.len();
    }

    /// Inserts a newline at the cursor position.
    pub fn insert_newline(&mut self) {
        self.insert_char('\n');
    }

    /// Deletes the character immediately before the cursor.
    pub fn backspace(&mut self) {
        self.clamp_cursor();
        if self.cursor == 0 {
            return;
        }
        let prev = prev_char_boundary(&self.text, self.cursor);
        self.text.drain(prev..self.cursor);
        self.cursor = prev;
    }

    /// Deletes the character at the cursor position.
    pub fn delete_forward(&mut self) {
        self.clamp_cursor();
        if self.cursor >= self.text.len() {
            return;
        }
        let next = next_char_boundary(&self.text, self.cursor);
        self.text.drain(self.cursor..next);
    }

    /// Moves the cursor one character left.
    pub fn move_left(&mut self) {
        self.clamp_cursor();
        self.cursor = prev_char_boundary(&self.text, self.cursor);
    }

    /// Moves the cursor one character right.
    pub fn move_right(&mut self) {
        self.clamp_cursor();
        self.cursor = next_char_boundary(&self.text, self.cursor);
    }

    /// Moves the cursor to the start of the current line (or buffer if already there).
    pub fn move_home(&mut self) {
        self.clamp_cursor();
        if let Some(pos) = self.text[..self.cursor].rfind('\n') {
            self.cursor = pos + 1;
        } else {
            self.cursor = 0;
        }
    }

    /// Moves the cursor to the end of the current line.
    pub fn move_end(&mut self) {
        self.clamp_cursor();
        if let Some(rel) = self.text[self.cursor..].find('\n') {
            self.cursor += rel;
        } else {
            self.cursor = self.text.len();
        }
    }

    /// Deletes the word immediately preceding the cursor (`Ctrl+W`).
    pub fn delete_word_back(&mut self) {
        self.clamp_cursor();
        if self.cursor == 0 {
            return;
        }
        let mut idx = self.cursor;
        while idx > 0 {
            let prev = prev_char_boundary(&self.text, idx);
            if self.text[prev..idx].chars().all(|c| c.is_whitespace()) {
                idx = prev;
            } else {
                break;
            }
        }
        while idx > 0 {
            let prev = prev_char_boundary(&self.text, idx);
            if self.text[prev..idx].chars().all(|c| !c.is_whitespace()) {
                idx = prev;
            } else {
                break;
            }
        }
        self.text.drain(idx..self.cursor);
        self.cursor = idx;
    }

    /// Deletes everything from the start of the current line to the cursor (`Ctrl+U`).
    pub fn kill_to_line_start(&mut self) {
        self.clamp_cursor();
        let line_start = self.text[..self.cursor]
            .rfind('\n')
            .map(|p| p + 1)
            .unwrap_or(0);
        self.text.drain(line_start..self.cursor);
        self.cursor = line_start;
    }

    /// Deletes from the cursor to the end of the current line.
    pub fn kill_to_line_end(&mut self) {
        self.clamp_cursor();
        let line_end = self.text[self.cursor..]
            .find('\n')
            .map(|p| self.cursor + p)
            .unwrap_or(self.text.len());
        self.text.drain(self.cursor..line_end);
    }

    /// Returns the number of explicit lines in the buffer (at least 1).
    pub fn line_count(&self) -> usize {
        self.text.split('\n').count().max(1)
    }

    /// Returns `(line_index, char_column)` of the cursor.
    pub fn line_col(&self) -> (usize, usize) {
        self.text[..self.cursor.min(self.text.len())]
            .split('\n')
            .enumerate()
            .last()
            .map(|(idx, slice)| (idx, slice.chars().count()))
            .unwrap_or((0, 0))
    }

    /// Returns the current `@token` being typed right before the cursor (if any).
    pub fn active_at_token(&self) -> Option<(usize, &str)> {
        let prefix = &self.text[..self.cursor.min(self.text.len())];
        let start = prefix
            .rfind(|c: char| c.is_whitespace())
            .map(|p| next_char_boundary(prefix, p))
            .unwrap_or(0);
        let token = &prefix[start..];
        if token.starts_with('@') && token.len() >= 1 {
            Some((start, &token[1..]))
        } else {
            None
        }
    }

    /// Replaces the byte range `start..self.cursor` with `replacement`.
    pub fn replace_before_cursor(&mut self, start: usize, replacement: &str) {
        let s = start.min(self.cursor).min(self.text.len());
        if !self.text.is_char_boundary(s) {
            return;
        }
        self.text.replace_range(s..self.cursor, replacement);
        self.cursor = s + replacement.len();
    }

    fn clamp_cursor(&mut self) {
        self.cursor = self.cursor.min(self.text.len());
        while self.cursor > 0 && !self.text.is_char_boundary(self.cursor) {
            self.cursor -= 1;
        }
    }
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len()).saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = (idx.min(s.len()) + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}
