//! UTF-8 safe multiline input buffer with bounded undo/redo, word navigation,
//! visual Unicode-aware wrapping, and click/tap `(col, row) <-> byte` mapping.

use ratatui::text::Span;

const MAX_UNDO_HISTORY: usize = 100;

/// Visual metadata for one soft/hard-wrapped row inside the prompt input box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedInputRow {
    /// Rendered plain text for this row (includes `prefix` on row 0).
    pub text: String,
    /// `(col_start, col_end, byte_offset)` for each character of user text on this row.
    pub cell_bytes: Vec<(u16, u16, usize)>,
    /// Display column width of any non-editable prefix (`"› "`) on this row.
    pub prefix_cols: u16,
    /// Total display column width of the entire rendered row (prefix + text).
    pub total_cols: u16,
    /// UTF-8 byte offset at the start of user text on this row.
    pub start_byte: usize,
    /// UTF-8 byte offset at the end of user text on this row (before any `\n`).
    pub end_byte: usize,
    /// `true` when this row soft-wrapped before the end of a logical paragraph.
    pub is_soft_wrap: bool,
}

/// Complete wrapped visual layout and cursor coordinates for an [`InputBuffer`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WrappedInputLayout {
    /// Wrapped visual rows.
    pub rows: Vec<WrappedInputRow>,
    /// 0-based visual row index containing the active cursor.
    pub cursor_row: usize,
    /// 0-based visual column containing the active cursor.
    pub cursor_col: u16,
}

/// Editable multiline text buffer backed by a `String` and char-boundary cursor.
#[derive(Debug, Clone, Default)]
pub struct InputBuffer {
    text: String,
    cursor: usize,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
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

    fn push_undo_snapshot(&mut self) {
        self.clamp_cursor();
        let snap = (self.text.clone(), self.cursor);
        if self.undo_stack.last() != Some(&snap) {
            if self.undo_stack.len() >= MAX_UNDO_HISTORY {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(snap);
        }
        self.redo_stack.clear();
    }

    /// Undoes the previous editing mutation (`Ctrl+Z`).
    pub fn undo(&mut self) -> bool {
        let Some((prev_text, prev_cursor)) = self.undo_stack.pop() else {
            return false;
        };
        if self.redo_stack.len() >= MAX_UNDO_HISTORY {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push((self.text.clone(), self.cursor));
        self.text = prev_text;
        self.cursor = prev_cursor;
        self.clamp_cursor();
        true
    }

    /// Redoes the most recently undone mutation (`Ctrl+Y`).
    pub fn redo(&mut self) -> bool {
        let Some((next_text, next_cursor)) = self.redo_stack.pop() else {
            return false;
        };
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((self.text.clone(), self.cursor));
        self.text = next_text;
        self.cursor = next_cursor;
        self.clamp_cursor();
        true
    }

    /// Replaces the entire contents and places the cursor at the end.
    pub fn set(&mut self, value: impl Into<String>) {
        let next = value.into();
        if next != self.text {
            self.push_undo_snapshot();
        }
        self.text = next;
        self.cursor = self.text.len();
    }

    /// Takes ownership of the text and resets the cursor to 0.
    pub fn take(&mut self) -> String {
        if !self.text.is_empty() {
            self.push_undo_snapshot();
        }
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    /// Clears the buffer and resets the cursor.
    pub fn clear(&mut self) {
        if !self.text.is_empty() {
            self.push_undo_snapshot();
        }
        self.text.clear();
        self.cursor = 0;
    }

    /// Places the cursor at `byte_idx`, clamped safely to the nearest valid UTF-8 char boundary.
    pub fn set_cursor_byte(&mut self, byte_idx: usize) {
        self.cursor = byte_idx.min(self.text.len());
        self.clamp_cursor();
    }

    /// Inserts a single character at the cursor position.
    pub fn insert_char(&mut self, ch: char) {
        self.push_undo_snapshot();
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    /// Inserts an arbitrary string (e.g. from bracketed paste) at the cursor.
    pub fn insert_str(&mut self, s: &str) {
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        if normalized.is_empty() {
            return;
        }
        self.push_undo_snapshot();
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
        self.push_undo_snapshot();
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
        self.push_undo_snapshot();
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

    /// Moves the cursor to the start of the previous word (`Ctrl+Left`).
    pub fn move_word_left(&mut self) {
        self.clamp_cursor();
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
        self.cursor = idx;
    }

    /// Moves the cursor to the end/start of the next word (`Ctrl+Right`).
    pub fn move_word_right(&mut self) {
        self.clamp_cursor();
        let len = self.text.len();
        let mut idx = self.cursor;
        while idx < len {
            let next = next_char_boundary(&self.text, idx);
            if self.text[idx..next].chars().all(|c| !c.is_whitespace()) {
                idx = next;
            } else {
                break;
            }
        }
        while idx < len {
            let next = next_char_boundary(&self.text, idx);
            if self.text[idx..next].chars().all(|c| c.is_whitespace()) {
                idx = next;
            } else {
                break;
            }
        }
        self.cursor = idx;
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
        self.push_undo_snapshot();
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
        if line_start < self.cursor {
            self.push_undo_snapshot();
            self.text.drain(line_start..self.cursor);
            self.cursor = line_start;
        }
    }

    /// Deletes from the cursor to the end of the current line.
    pub fn kill_to_line_end(&mut self) {
        self.clamp_cursor();
        let line_end = self.text[self.cursor..]
            .find('\n')
            .map(|p| self.cursor + p)
            .unwrap_or(self.text.len());
        if self.cursor < line_end {
            self.push_undo_snapshot();
            self.text.drain(self.cursor..line_end);
        }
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
        if token.starts_with('@') {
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
        self.push_undo_snapshot();
        self.text.replace_range(s..self.cursor, replacement);
        self.cursor = s + replacement.len();
    }

    /// Computes exact Unicode-aware word wrapping and cursor coordinates for `inner_width`.
    pub fn wrap_layout(&self, prefix: &str, inner_width: u16) -> WrappedInputLayout {
        let max_w = (inner_width as usize).max(3);
        let mut rows = Vec::new();
        let bytes_len = self.text.len();

        // Split into `\n`-delimited paragraphs keeping byte offsets exact.
        let mut para_start = 0usize;
        let mut first_row = true;
        loop {
            let para_end = self.text[para_start..]
                .find('\n')
                .map(|rel| para_start + rel)
                .unwrap_or(bytes_len);
            let para = &self.text[para_start..para_end];

            wrap_paragraph(
                para,
                para_start,
                if first_row { prefix } else { "" },
                max_w,
                &mut rows,
            );
            first_row = false;

            if para_end >= bytes_len {
                break;
            }
            para_start = para_end + 1;
        }

        let cur = self.cursor.min(bytes_len);
        let (cursor_row, cursor_col) = locate_cursor(&rows, cur);

        WrappedInputLayout {
            rows,
            cursor_row,
            cursor_col,
        }
    }

    /// Maps a visual `(vis_row, vis_col)` coordinate inside the wrapped box to a UTF-8 byte offset.
    pub fn byte_at_visual_pos(
        &self,
        prefix: &str,
        inner_width: u16,
        vis_row: usize,
        vis_col: u16,
    ) -> usize {
        let layout = self.wrap_layout(prefix, inner_width);
        byte_at_visual_in_layout(&layout.rows, vis_row, vis_col, self.text.len())
    }

    /// Positions the cursor at the visual `(vis_row, vis_col)` coordinate inside the input box.
    pub fn set_cursor_visual(
        &mut self,
        prefix: &str,
        inner_width: u16,
        vis_row: usize,
        vis_col: u16,
    ) {
        let b = self.byte_at_visual_pos(prefix, inner_width, vis_row, vis_col);
        self.set_cursor_byte(b);
    }

    /// Moves the cursor one visual wrapped row up, preserving column when possible.
    /// Returns `false` if already on the top visual row.
    pub fn move_visual_up(&mut self, prefix: &str, inner_width: u16) -> bool {
        let layout = self.wrap_layout(prefix, inner_width);
        if layout.cursor_row == 0 {
            return false;
        }
        let target_row = layout.cursor_row - 1;
        let b = byte_at_visual_in_layout(&layout.rows, target_row, layout.cursor_col, self.text.len());
        self.set_cursor_byte(b);
        true
    }

    /// Moves the cursor one visual wrapped row down, preserving column when possible.
    /// Returns `false` if already on the bottom visual row.
    pub fn move_visual_down(&mut self, prefix: &str, inner_width: u16) -> bool {
        let layout = self.wrap_layout(prefix, inner_width);
        if layout.cursor_row + 1 >= layout.rows.len() {
            return false;
        }
        let target_row = layout.cursor_row + 1;
        let b = byte_at_visual_in_layout(&layout.rows, target_row, layout.cursor_col, self.text.len());
        self.set_cursor_byte(b);
        true
    }

    fn clamp_cursor(&mut self) {
        self.cursor = self.cursor.min(self.text.len());
        while self.cursor > 0 && !self.text.is_char_boundary(self.cursor) {
            self.cursor -= 1;
        }
    }
}

fn byte_at_visual_in_layout(
    rows: &[WrappedInputRow],
    vis_row: usize,
    vis_col: u16,
    text_len: usize,
) -> usize {
    let Some(row) = rows.get(vis_row) else {
        return text_len;
    };
    if vis_col < row.prefix_cols {
        return row.start_byte;
    }
    for &(c0, c1, b) in &row.cell_bytes {
        if vis_col >= c0 && vis_col < c1 {
            return b;
        }
    }
    row.end_byte
}

fn locate_cursor(rows: &[WrappedInputRow], cursor: usize) -> (usize, u16) {
    for (r_idx, row) in rows.iter().enumerate() {
        for &(c0, _, b) in &row.cell_bytes {
            if b == cursor {
                return (r_idx, c0);
            }
        }
        if cursor == row.end_byte && !row.is_soft_wrap {
            return (r_idx, row.total_cols);
        }
    }
    if let Some((last_idx, last)) = rows.iter().enumerate().last() {
        (last_idx, last.total_cols)
    } else {
        (0, 0)
    }
}

fn wrap_paragraph(
    para: &str,
    base_byte: usize,
    row0_prefix: &str,
    max_w: usize,
    out: &mut Vec<WrappedInputRow>,
) {
    let mut cur_text = row0_prefix.to_string();
    let mut cur_cells: Vec<(u16, u16, usize)> = Vec::new();
    let prefix_cols = display_str_width(row0_prefix) as u16;
    let mut cur_prefix_cols = prefix_cols;
    let mut cur_cols: u16 = prefix_cols;
    let mut row_start_byte = base_byte;

    let mut word: Vec<(char, usize, u16)> = Vec::new();
    let mut word_cols: u16 = 0;

    let flush_row = |text: &mut String,
                     cells: &mut Vec<(u16, u16, usize)>,
                     pcols: &mut u16,
                     cols: &mut u16,
                     start_b: &mut usize,
                     end_b: usize,
                     soft: bool,
                     out: &mut Vec<WrappedInputRow>| {
        out.push(WrappedInputRow {
            text: std::mem::take(text),
            cell_bytes: std::mem::take(cells),
            prefix_cols: *pcols,
            total_cols: *cols,
            start_byte: *start_b,
            end_byte: end_b,
            is_soft_wrap: soft,
        });
        *pcols = 0;
        *cols = 0;
        *start_b = end_b;
    };

    let flush_word = |word: &mut Vec<(char, usize, u16)>,
                      word_cols: &mut u16,
                      cur_text: &mut String,
                      cur_cells: &mut Vec<(u16, u16, usize)>,
                      cur_prefix_cols: &mut u16,
                      cur_cols: &mut u16,
                      row_start_byte: &mut usize,
                      out: &mut Vec<WrappedInputRow>| {
        if word.is_empty() {
            return;
        }
        let w = *word_cols as usize;
        if (*cur_cols as usize) + w <= max_w {
            for (ch, byte_off, cw) in word.drain(..) {
                let c0 = *cur_cols;
                cur_text.push(ch);
                cur_cells.push((c0, c0 + cw, byte_off));
                *cur_cols += cw;
            }
            *word_cols = 0;
            return;
        }
        if w <= max_w && !cur_cells.is_empty() {
            let split_byte = word[0].1;
            flush_row(
                cur_text,
                cur_cells,
                cur_prefix_cols,
                cur_cols,
                row_start_byte,
                split_byte,
                true,
                out,
            );
            for (ch, byte_off, cw) in word.drain(..) {
                let c0 = *cur_cols;
                cur_text.push(ch);
                cur_cells.push((c0, c0 + cw, byte_off));
                *cur_cols += cw;
            }
            *word_cols = 0;
            return;
        }
        // Unbreakable token wider than max_w: break on char boundary.
        if (*cur_cols as usize) > (*cur_prefix_cols as usize) + 4 && !cur_cells.is_empty() {
            let split_byte = word[0].1;
            flush_row(
                cur_text,
                cur_cells,
                cur_prefix_cols,
                cur_cols,
                row_start_byte,
                split_byte,
                true,
                out,
            );
        }
        for (ch, byte_off, cw) in word.drain(..) {
            if *cur_cols > *cur_prefix_cols && (*cur_cols as usize) + (cw as usize) > max_w {
                flush_row(
                    cur_text,
                    cur_cells,
                    cur_prefix_cols,
                    cur_cols,
                    row_start_byte,
                    byte_off,
                    true,
                    out,
                );
            }
            let c0 = *cur_cols;
            cur_text.push(ch);
            cur_cells.push((c0, c0 + cw, byte_off));
            *cur_cols += cw;
        }
        *word_cols = 0;
    };

    for (rel_byte, ch) in para.char_indices() {
        let abs_byte = base_byte + rel_byte;
        let render_ch = if ch == '\t' { ' ' } else { ch };
        let cw = (char_display_width(render_ch) as u16).max(1);
        if render_ch.is_whitespace() {
            flush_word(
                &mut word,
                &mut word_cols,
                &mut cur_text,
                &mut cur_cells,
                &mut cur_prefix_cols,
                &mut cur_cols,
                &mut row_start_byte,
                out,
            );
            if (cur_cols as usize) + (cw as usize) <= max_w {
                let c0 = cur_cols;
                cur_text.push(render_ch);
                cur_cells.push((c0, c0 + cw, abs_byte));
                cur_cols += cw;
            } else {
                flush_row(
                    &mut cur_text,
                    &mut cur_cells,
                    &mut cur_prefix_cols,
                    &mut cur_cols,
                    &mut row_start_byte,
                    abs_byte,
                    true,
                    out,
                );
                let c0 = cur_cols;
                cur_text.push(render_ch);
                cur_cells.push((c0, c0 + cw, abs_byte));
                cur_cols += cw;
            }
        } else {
            word.push((render_ch, abs_byte, cw));
            word_cols = word_cols.saturating_add(cw);
        }
    }

    flush_word(
        &mut word,
        &mut word_cols,
        &mut cur_text,
        &mut cur_cells,
        &mut cur_prefix_cols,
        &mut cur_cols,
        &mut row_start_byte,
        out,
    );

    let para_end = base_byte + para.len();
    out.push(WrappedInputRow {
        text: cur_text,
        cell_bytes: cur_cells,
        prefix_cols: cur_prefix_cols,
        total_cols: cur_cols,
        start_byte: row_start_byte,
        end_byte: para_end,
        is_soft_wrap: false,
    });
}

#[inline]
fn char_display_width(c: char) -> usize {
    if c.is_ascii() {
        return if c.is_control() { 0 } else { 1 };
    }
    let mut buf = [0u8; 4];
    let s: &str = &*c.encode_utf8(&mut buf);
    Span::raw(s).width()
}

#[inline]
fn display_str_width(s: &str) -> usize {
    s.chars().map(char_display_width).sum()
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
