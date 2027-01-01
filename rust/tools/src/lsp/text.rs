#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

#[derive(Clone, Copy, Default)]
struct Line {
    byte: usize,
    start: usize,
    end: usize,
}

#[derive(Clone)]
pub struct Text {
    text: String,
    lines: Vec<Line>,
    units: usize,
    bare_crs: usize,
    editor: bool,
}

impl Text {
    pub fn new(text: String) -> Self {
        let mut this = Self {
            text,
            lines: Vec::new(),
            units: 0,
            bare_crs: 0,
            editor: false,
        };
        this.index();
        this
    }

    pub(super) fn from_editor(text: String) -> Self {
        Self {
            editor: true,
            ..Self::new(text)
        }
    }

    fn index(&mut self) {
        self.lines.clear();
        self.bare_crs = 0;
        let mut current = Line::default();
        let mut offset = 0;
        let mut chars = self.text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if c == '\n' || c == '\r' {
                current.end = offset;
                self.lines.push(current);
                let crlf = c == '\r' && chars.next_if(|(_, next)| *next == '\n').is_some();
                self.bare_crs += usize::from(c == '\r' && !crlf);
                offset += 1 + usize::from(crlf);
                current = Line {
                    start: offset,
                    byte: at + 1 + usize::from(crlf),
                    end: offset,
                };
            } else {
                offset += c.len_utf16()
            }
        }
        current.end = offset;
        self.lines.push(current);
        self.units = offset;
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
    pub fn units(&self) -> usize {
        self.units
    }

    // Files read from disk have already lost one BOM. In a live buffer it still
    // occupies one UTF-16 unit for edits, but is not part of the compiler input.
    pub(super) fn source(&self) -> &str {
        if self.editor {
            self.text.strip_prefix('\u{feff}').unwrap_or(&self.text)
        } else {
            &self.text
        }
    }

    pub(super) fn bom_units(&self) -> usize {
        usize::from(self.source().len() != self.text.len())
    }

    pub(super) fn diagnostic_line(&self, row: usize) -> (usize, &str) {
        let line = if self.bare_crs != 0 {
            self.lines
                .iter()
                .filter(|l| l.byte == 0 || self.text.as_bytes()[l.byte - 1] == b'\n')
                .nth(row)
        } else {
            self.lines.get(row)
        };
        let Some(line) = line else {
            return (self.units - self.bom_units(), "");
        };
        let rest = if line.byte == 0 {
            self.source()
        } else {
            &self.text[line.byte..]
        };
        let raw = rest.split('\n').next().unwrap();
        (
            line.start.saturating_sub(self.bom_units()),
            raw.strip_suffix('\r').unwrap_or(raw),
        )
    }

    pub fn offset(&self, p: Position) -> usize {
        self.lines
            .get(p.line)
            .map_or(self.units, |l| l.start + p.character.min(l.end - l.start))
    }

    fn line(&self, offset: usize) -> usize {
        self.lines
            .partition_point(|l| l.start <= offset)
            .saturating_sub(1)
    }

    pub fn position(&self, offset: usize) -> Position {
        let line = self.line(offset);
        Position {
            line,
            character: offset.min(self.lines[line].end) - self.lines[line].start,
        }
    }

    fn boundary(&self, offset: usize, number: usize) -> (usize, bool) {
        let line = self.lines[number];
        // A line break takes the same number of bytes and UTF-16 units.
        let end = self
            .lines
            .get(number + 1)
            .map_or(self.text.len(), |next| next.byte - (next.start - line.end));
        if offset == line.end {
            return (end, false);
        }
        // Only ASCII can have equal byte and UTF-16 lengths.
        if end - line.byte == line.end - line.start {
            return (line.byte + (offset - line.start), false);
        }
        if line.end - offset < offset - line.start {
            let mut units = line.end;
            for (byte, c) in self.text[line.byte..end].char_indices().rev() {
                units -= c.len_utf16();
                if units <= offset {
                    return (line.byte + byte, units < offset);
                }
            }
        }
        let mut units = line.start;
        for (byte, c) in self.text[line.byte..end].char_indices() {
            if units == offset {
                return (line.byte + byte, false);
            }
            units += c.len_utf16();
            if units > offset {
                return (line.byte + byte, true);
            }
        }
        (end, false)
    }

    fn replace_breaks(
        &mut self,
        first: usize,
        last: usize,
        mut byte: usize,
        mut offset: usize,
        new: &str,
    ) -> usize {
        let mut current = self.lines[first];
        let suffix = self.lines.len() - last;
        let mut parts = new
            .split_inclusive('\r')
            .flat_map(|part| part.split_inclusive('\n'))
            .peekable();
        let breaks = std::iter::from_fn(|| {
            let part = parts.next()?;
            if !part.ends_with(['\r', '\n']) {
                return None;
            }
            byte += part.len();
            offset += part.encode_utf16().count();
            current.end = offset - 1;
            if part.ends_with('\r') {
                if parts.next_if_eq(&"\n").is_some() {
                    byte += 1;
                    offset += 1;
                } else {
                    self.bare_crs += 1;
                }
            }
            let line = current;
            current.byte = byte;
            current.start = offset;
            Some(line)
        });
        self.lines.splice(first..last, breaks);
        let changed = self.lines.len() - suffix;
        self.lines[changed].byte = current.byte;
        self.lines[changed].start = current.start;
        changed
    }

    pub fn replace(&mut self, from: Position, to: Position, new: &str) -> bool {
        let start = self.offset(from);
        let end = self.offset(to);
        if start > end {
            return false;
        }
        let line = self.line(start);
        let last = self.line(end);
        let (a, split_a) = self.boundary(start, line);
        let (b, split_b) = if start == end {
            (a, split_a)
        } else {
            self.boundary(end, last)
        };
        let after = if split_b {
            b + self.text[b..].chars().next().unwrap().len_utf8()
        } else {
            b
        };
        if split_a || split_b {
            let mut units = Vec::new();
            if split_a {
                units.push(self.text[a..].encode_utf16().next().unwrap())
            }
            units.extend(new.encode_utf16());
            if split_b {
                units.push(self.text[b..].encode_utf16().nth(1).unwrap())
            }
            self.text
                .replace_range(a..after, &String::from_utf16_lossy(&units));
            self.index();
        } else {
            let large_cut = self.bare_crs != 0 && last - line > self.lines.len() / 2;
            if self.bare_crs != 0 && line != last && !large_cut {
                self.bare_crs -= self.lines[line + 1..=last]
                    .iter()
                    .filter(|l| self.text.as_bytes()[l.byte - 1] == b'\r')
                    .count();
            }
            self.text.replace_range(a..b, new);
            let units = new.encode_utf16().count();
            let removed = end - start;
            let changed = if line == last
                && !new.contains(['\r', '\n'])
                && self.lines[line].end - self.lines[line].start + units > removed
            {
                line
            } else if large_cut
                || new.len() >= self.text.len() / 2
                || self.text[..a].ends_with('\r') && self.text[a..].starts_with('\n')
                || new.ends_with('\r') && self.text[a + new.len()..].starts_with('\n')
            {
                self.index();
                return true;
            } else {
                self.replace_breaks(line, last, a, start, new)
            };
            self.units = self.units - removed + units;
            self.lines[changed].end = self.lines[changed].end - removed + units;
            // Later lines move only if a byte or UTF-16 offset changes.
            if b - a == new.len() && removed == units {
                return true;
            }
            for l in &mut self.lines[changed + 1..] {
                l.start = l.start - removed + units;
                l.end = l.end - removed + units;
                l.byte = l.byte - (b - a) + new.len();
            }
        }
        true
    }
}
