use blade_syntax::TextSize;

/// Turns byte offsets into 1-based line and column numbers. Columns count
/// characters, so `é` and emoji are one column each.
#[derive(Debug, Clone)]
pub struct LineIndex {
    /// Byte offset where each line starts.
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self { starts }
    }

    /// The 1-based `(line, column)` of `offset` in `text`, the text this index was
    /// built from.
    pub fn line_col(&self, text: &str, offset: TextSize) -> (u32, u32) {
        let offset = usize::from(offset).min(text.len());
        let line = self.starts.partition_point(|&start| start <= offset);
        let start = self.starts[line - 1];
        let before = &text[start..offset];
        // A byte-order mark isn't a column, as far as editors are concerned.
        let before = before.strip_prefix('\u{feff}').unwrap_or(before);
        let col = before.chars().count() + 1;
        (line as u32, col as u32)
    }

    /// The text of 1-based `line`, without its line ending (`\n` or `\r\n`).
    pub fn line_text<'t>(&self, text: &'t str, line: u32) -> &'t str {
        let i = (line as usize).clamp(1, self.starts.len()) - 1;
        let start = self.starts[i];
        let end = self.starts.get(i + 1).map_or(text.len(), |next| next - 1);
        let line = &text[start..end];
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        line.strip_suffix('\r').unwrap_or(line)
    }
}
