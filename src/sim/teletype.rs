//! A teletype: what a [`super::GateKind::Terminal`] shows. Bytes the
//! circuit transmits come in; a grid of characters and a cursor come out.
//!
//! It understands what a shell and its line editor send (busybox `ash`,
//! NuttX's NSH, a program of our own) and what a small full-screen
//! program (an editor, a curses-like library) needs, and ignores the rest
//! quietly:
//!
//! | Bytes | |
//! |---|---|
//! | printable ASCII | at the cursor, which moves right; past the last column the next character starts a new line |
//! | CR, LF, BS, TAB | to column 0; down a line (the scroll region scrolls at its bottom); left one column; to the next multiple of 8 |
//! | BEL, other controls | ignored |
//! | `ESC [ n A`, `B`, `C`, `D` | the cursor up, down, right, left by n (1 if left out) |
//! | `ESC [ r ; c H` (or `f`) | the cursor to row r, column c, from 1 (1;1 if left out) |
//! | `ESC [ n G` (or `` ` ``), `ESC [ n d`; `ESC [ n E`, `F` | to column n, to row n; to the start of the line n down, n up |
//! | `ESC [ t ; b r` | the scroll region: rows t to b (the whole screen if left out); the cursor goes home |
//! | `ESC D`, `ESC M`, `ESC E`; `ESC [ n S`, `T` | down a line, up a line (scrolling the region at its edge), to the start of the next line; scroll the region up, down by n |
//! | `ESC [ n L`, `M` | insert, delete n lines at the cursor's (within the region) |
//! | `ESC [ n @`, `P`, `X` | insert n blanks at the cursor, delete n characters, erase n characters |
//! | `ESC [ n J` | erase from the cursor to the end (0), from the start to the cursor (1), everything (2, 3) |
//! | `ESC [ n K` | the same within the line |
//! | `ESC [ … m` | 0 plain, 7 inverse, 27 not inverse; colours are ignored (`38;5;n` and `38;2;r;g;b`, and the same for 48 and 58, as one; `38:2:…` with colons too) |
//! | `ESC [ s`, `u`; `ESC 7`, `8` | save and restore the cursor (and a wrap it had pending) |
//! | `ESC c` | everything back to the start |
//! | `ESC ( B` and the other character sets, `ESC # 8` | ignored |
//! | `ESC ]` (OSC: a window title, …), `ESC P`, `ESC X`, `ESC ^`, `ESC _` | ignored, to BEL or `ESC \` |
//! | other `ESC` sequences (`ESC [ ? 25 l`, …) | ignored; so are queries (`ESC [ 6 n`, `ESC [ c`): a terminal part has no way to answer them |
//! | a control byte inside a sequence | done at once (CR, LF, BS, …); ESC starts a new sequence, CAN and SUB cancel it |
//! | bytes 0x80 and up | UTF-8: one `?` per character |
//!
//! A cell holds the character's ASCII code, with bit 7 set when it is
//! shown inverse: the code a text screen ([`super::screen::glyph_pixel`])
//! draws.

/// Columns and rows of a terminal unless its part says otherwise.
pub const DEFAULT_COLS: u16 = 80;
pub const DEFAULT_ROWS: u16 = 25;

const ESC: u8 = 0x1B;
/// The most parameters a sequence keeps (more are ignored).
const MAX_PARAMS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Parse {
    Text,
    /// After `ESC`.
    Escape,
    /// After `ESC [`: the parameters so far, whether a `?` (or another
    /// private marker) came first, and whether the digits now are of a
    /// sub-parameter (after a `:`, as in `ESC [ 38:2:255:0:0 m`), which is
    /// read and dropped.
    Csi {
        params: Vec<u16>,
        private: bool,
        sub: bool,
    },
    /// After `ESC` and an intermediate byte (`ESC ( B`, a character set;
    /// `ESC # 8`): read to the final byte, then ignored.
    EscapeIntermediate,
    /// A control string (`ESC ]` an OSC such as a window title, `ESC P`,
    /// `ESC X`, `ESC ^`, `ESC _`), read to its end and ignored: BEL, or
    /// ST (`ESC \`); `esc` is set just after an `ESC` inside it.
    String {
        esc: bool,
    },
    /// Inside a UTF-8 character: continuation bytes still to skip.
    Utf8(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teletype {
    cols: u16,
    rows: u16,
    cells: Vec<u8>,
    x: u16,
    y: u16,
    /// The cursor stands past the last column: the next character wraps.
    wrap: bool,
    inverse: bool,
    /// The scroll region (`CSI t ; b r`): its first and last rows. A line
    /// feed on the last scrolls only these rows.
    top: u16,
    bottom: u16,
    /// The cursor `ESC 7` and `CSI s` saved: column, row, pending wrap.
    saved: (u16, u16, bool),
    parse: Parse,
    /// Bytes fed so far (for a test, or a status line).
    pub fed: u64,
}

impl Teletype {
    pub fn new(cols: u16, rows: u16) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        Self {
            cols,
            rows,
            cells: vec![b' '; usize::from(cols) * usize::from(rows)],
            x: 0,
            y: 0,
            wrap: false,
            inverse: false,
            top: 0,
            bottom: rows - 1,
            saved: (0, 0, false),
            parse: Parse::Text,
            fed: 0,
        }
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// The cells, row by row (see the module's notes on a cell).
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// The cursor: column and row, from 0.
    pub fn cursor(&self) -> (u16, u16) {
        (self.x.min(self.cols - 1), self.y)
    }

    /// Row `y` as text, without the spaces at its end.
    pub fn row(&self, y: u16) -> String {
        let w = usize::from(self.cols);
        let start = usize::from(y) * w;
        let s: String = self.cells[start..start + w]
            .iter()
            .map(|&c| char::from(c & 0x7F))
            .collect();
        s.trim_end().to_string()
    }

    /// Every row as text, joined by newlines, without the empty rows at
    /// the end.
    pub fn text(&self) -> String {
        let mut rows: Vec<String> = (0..self.rows).map(|y| self.row(y)).collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows.join("\n")
    }

    /// The same screen at another size: the characters that fit stay
    /// where they were, the cursor too (within the new grid); the scroll
    /// region is the whole screen again.
    pub fn resized(&self, cols: u16, rows: u16) -> Self {
        let mut out = Self::new(cols, rows);
        let (w, h) = (self.cols.min(out.cols), self.rows.min(out.rows));
        for y in 0..usize::from(h) {
            let from = y * usize::from(self.cols);
            let to = y * usize::from(out.cols);
            out.cells[to..to + usize::from(w)]
                .copy_from_slice(&self.cells[from..from + usize::from(w)]);
        }
        // Where the next character goes, against the new right margin: a
        // wrap pending at the old one is just the next column when the
        // screen widens; past the new one, the cursor waits at its last
        // column with a wrap pending.
        let next = self.x + u16::from(self.wrap);
        (out.x, out.wrap) = if next < out.cols {
            (next, false)
        } else {
            (out.cols - 1, true)
        };
        out.y = self.y.min(out.rows - 1);
        out.inverse = self.inverse;
        out.parse = self.parse.clone();
        out.fed = self.fed;
        out
    }

    /// Drop a sequence or a character cut off midway (bytes were lost):
    /// what comes next is read as text from its start.
    pub fn cancel(&mut self) {
        self.parse = Parse::Text;
    }

    /// Everything back to the start: blank, cursor at the top left.
    pub fn clear(&mut self) {
        *self = Self::new(self.cols, self.rows);
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
        self.fed += bytes.len() as u64;
    }

    fn byte(&mut self, b: u8) {
        match std::mem::replace(&mut self.parse, Parse::Text) {
            Parse::Text => self.text_byte(b),
            Parse::Utf8(left) => {
                if b & 0xC0 == 0x80 {
                    if left > 1 {
                        self.parse = Parse::Utf8(left - 1);
                    }
                } else {
                    self.text_byte(b);
                }
            }
            // A control byte inside a sequence is done at once, and the
            // sequence goes on (as on a VT100); ESC starts a new one, and
            // CAN or SUB cancel it.
            state @ (Parse::Escape | Parse::EscapeIntermediate | Parse::Csi { .. }) if b < 0x20 => {
                match b {
                    ESC => self.parse = Parse::Escape,
                    0x18 | 0x1A => {}
                    _ => {
                        self.text_byte(b);
                        self.parse = state;
                    }
                }
            }
            Parse::Escape => match b {
                b'[' => {
                    self.parse = Parse::Csi {
                        params: Vec::new(),
                        private: false,
                        sub: false,
                    }
                }
                b']' | b'P' | b'X' | b'^' | b'_' => self.parse = Parse::String { esc: false },
                0x20..=0x2F => self.parse = Parse::EscapeIntermediate,
                b'c' => self.clear(),
                // Index (down, scrolling), reverse index (up, scrolling),
                // next line.
                b'D' => self.line_feed(),
                b'M' => self.reverse_index(),
                b'E' => {
                    self.x = 0;
                    self.line_feed();
                }
                b'7' => self.save(),
                b'8' => self.restore(),
                _ => {}
            },
            Parse::EscapeIntermediate => {
                if (0x20..=0x2F).contains(&b) {
                    self.parse = Parse::EscapeIntermediate;
                }
            }
            Parse::String { esc } => match b {
                0x07 | 0x18 | 0x1A => {}
                b'\\' if esc => {}
                ESC => self.parse = Parse::String { esc: true },
                // ESC and anything else: the string ends, a sequence starts.
                _ if esc => {
                    self.parse = Parse::Escape;
                    self.byte(b);
                }
                _ => self.parse = Parse::String { esc: false },
            },
            Parse::Csi {
                mut params,
                mut private,
                mut sub,
            } => match b {
                b'0'..=b'9' => {
                    if !sub {
                        if params.is_empty() {
                            params.push(0);
                        }
                        let p = params.last_mut().expect("one at least");
                        *p = p.saturating_mul(10).saturating_add(u16::from(b - b'0'));
                    }
                    self.parse = Parse::Csi {
                        params,
                        private,
                        sub,
                    };
                }
                b';' => {
                    if params.is_empty() {
                        params.push(0);
                    }
                    if params.len() < MAX_PARAMS {
                        params.push(0);
                    }
                    sub = false;
                    self.parse = Parse::Csi {
                        params,
                        private,
                        sub,
                    };
                }
                // A parameter with sub-parameters (`38:2:r:g:b`, `4:3`) is
                // one attribute, none we show: it becomes a value nothing
                // matches, and its sub-parameters are dropped.
                b':' => {
                    if params.is_empty() {
                        params.push(0);
                    }
                    *params.last_mut().expect("one at least") = u16::MAX;
                    sub = true;
                    self.parse = Parse::Csi {
                        params,
                        private,
                        sub,
                    };
                }
                b'?' | b'>' | b'=' | b'<' => {
                    private = true;
                    self.parse = Parse::Csi {
                        params,
                        private,
                        sub,
                    };
                }
                0x40..=0x7E => {
                    if !private {
                        self.csi(b, &params);
                    }
                }
                // Intermediate bytes: keep reading to the final one.
                0x20..=0x2F => {
                    self.parse = Parse::Csi {
                        params,
                        private,
                        sub,
                    }
                }
                // Anything else (DEL, a byte from 0x80) ends it.
                _ => {}
            },
        }
    }

    fn text_byte(&mut self, b: u8) {
        match b {
            b'\r' => {
                self.x = 0;
                self.wrap = false;
            }
            b'\n' => self.line_feed(),
            0x08 => {
                self.x = self.x.saturating_sub(1);
                self.wrap = false;
            }
            b'\t' => {
                self.x = ((self.x / 8 + 1) * 8).min(self.cols - 1);
                self.wrap = false;
            }
            ESC => self.parse = Parse::Escape,
            0x20..=0x7E => self.put(b),
            0xC0..=0xDF => self.utf8(1),
            0xE0..=0xEF => self.utf8(2),
            0xF0..=0xF7 => self.utf8(3),
            0x80..=0xFF => self.put(b'?'),
            _ => {}
        }
    }

    fn attributes(&mut self, params: &[u16]) {
        if params.is_empty() {
            self.inverse = false;
        }
        let mut k = 0;
        while k < params.len() {
            match params[k] {
                0 | 27 => self.inverse = false,
                7 => self.inverse = true,
                // An extended colour (foreground, background, underline):
                // `5;n` or `2;r;g;b` follow, one attribute, ignored.
                38 | 48 | 58 => match params.get(k + 1) {
                    Some(5) => k += 2,
                    Some(2) => k += 4,
                    _ => {}
                },
                _ => {}
            }
            k += 1;
        }
    }

    fn save(&mut self) {
        self.saved = (self.x, self.y, self.wrap);
    }

    fn restore(&mut self) {
        (self.x, self.y, self.wrap) = self.saved;
        self.y = self.y.min(self.rows - 1);
        self.x = self.x.min(self.cols - 1);
    }

    fn utf8(&mut self, continuation: u8) {
        self.put(b'?');
        self.parse = Parse::Utf8(continuation);
    }

    fn put(&mut self, c: u8) {
        if self.wrap {
            self.x = 0;
            self.line_feed();
        }
        let at = usize::from(self.y) * usize::from(self.cols) + usize::from(self.x);
        self.cells[at] = c | if self.inverse { 0x80 } else { 0 };
        if self.x + 1 == self.cols {
            self.wrap = true;
        } else {
            self.x += 1;
        }
    }

    fn line_feed(&mut self) {
        self.wrap = false;
        if self.y == self.bottom {
            self.scroll_up(self.top, self.bottom, 1);
        } else if self.y + 1 < self.rows {
            self.y += 1;
        }
    }

    fn reverse_index(&mut self) {
        self.wrap = false;
        if self.y == self.top {
            self.scroll_down(self.top, self.bottom, 1);
        } else {
            self.y = self.y.saturating_sub(1);
        }
    }

    /// Rows `top..=bottom` up by `n`; blank rows come in at the bottom.
    fn scroll_up(&mut self, top: u16, bottom: u16, n: u16) {
        let w = usize::from(self.cols);
        let (t, b) = (usize::from(top), usize::from(bottom) + 1);
        let n = usize::from(n).min(b - t);
        self.cells.copy_within((t + n) * w..b * w, t * w);
        self.cells[(b - n) * w..b * w].fill(b' ');
    }

    /// Rows `top..=bottom` down by `n`; blank rows come in at the top.
    fn scroll_down(&mut self, top: u16, bottom: u16, n: u16) {
        let w = usize::from(self.cols);
        let (t, b) = (usize::from(top), usize::from(bottom) + 1);
        let n = usize::from(n).min(b - t);
        self.cells.copy_within(t * w..(b - n) * w, (t + n) * w);
        self.cells[t * w..(t + n) * w].fill(b' ');
    }

    fn csi(&mut self, op: u8, params: &[u16]) {
        // A parameter left out (or 0, for moves) counts as `default`.
        let p = |k: usize, default: u16| {
            params
                .get(k)
                .copied()
                .filter(|&v| v != 0)
                .unwrap_or(default)
        };
        match op {
            // Before anything moves: the save keeps a pending wrap.
            b's' => {
                self.save();
                return;
            }
            // Attributes move nothing: a pending wrap stays pending.
            b'm' => {
                self.attributes(params);
                return;
            }
            _ => {}
        }
        self.wrap = false;
        let (cols, rows) = (self.cols, self.rows);
        match op {
            b'A' => self.y = self.y.saturating_sub(p(0, 1)),
            b'B' => self.y = (self.y.saturating_add(p(0, 1))).min(rows - 1),
            b'C' => self.x = (self.x.saturating_add(p(0, 1))).min(cols - 1),
            b'D' => self.x = self.x.saturating_sub(p(0, 1)),
            b'H' | b'f' => {
                self.y = (p(0, 1) - 1).min(rows - 1);
                self.x = (p(1, 1) - 1).min(cols - 1);
            }
            b'G' | b'`' => self.x = (p(0, 1) - 1).min(cols - 1),
            b'E' => {
                self.y = (self.y.saturating_add(p(0, 1))).min(rows - 1);
                self.x = 0;
            }
            b'F' => {
                self.y = self.y.saturating_sub(p(0, 1));
                self.x = 0;
            }
            // The scroll region; the cursor goes home.
            b'r' => {
                let (top, bottom) = (p(0, 1) - 1, p(1, rows).min(rows) - 1);
                if top < bottom {
                    (self.top, self.bottom) = (top, bottom);
                    (self.x, self.y) = (0, 0);
                }
            }
            b'S' => self.scroll_up(self.top, self.bottom, p(0, 1)),
            b'T' => self.scroll_down(self.top, self.bottom, p(0, 1)),
            // Insert, delete lines at the cursor's (within the region).
            b'L' | b'M' if (self.top..=self.bottom).contains(&self.y) => {
                if op == b'L' {
                    self.scroll_down(self.y, self.bottom, p(0, 1));
                } else {
                    self.scroll_up(self.y, self.bottom, p(0, 1));
                }
                self.x = 0;
            }
            // Insert, delete, erase characters at the cursor's.
            b'@' | b'P' | b'X' => {
                let w = usize::from(cols);
                let start = usize::from(self.y) * w;
                let (x, end) = (start + usize::from(self.x), start + w);
                let n = usize::from(p(0, 1)).min(end - x);
                match op {
                    b'@' => {
                        self.cells.copy_within(x..end - n, x + n);
                        self.cells[x..x + n].fill(b' ');
                    }
                    b'P' => {
                        self.cells.copy_within(x + n..end, x);
                        self.cells[end - n..end].fill(b' ');
                    }
                    _ => self.cells[x..x + n].fill(b' '),
                }
            }
            b'd' => self.y = (p(0, 1) - 1).min(rows - 1),
            b'J' => {
                let here = usize::from(self.y) * usize::from(cols) + usize::from(self.x);
                let n = self.cells.len();
                match params.first().copied().unwrap_or(0) {
                    0 => self.cells[here..n].fill(b' '),
                    1 => self.cells[..=here.min(n - 1)].fill(b' '),
                    _ => self.cells.fill(b' '),
                }
            }
            b'K' => {
                let w = usize::from(cols);
                let start = usize::from(self.y) * w;
                let here = start + usize::from(self.x);
                match params.first().copied().unwrap_or(0) {
                    0 => self.cells[here..start + w].fill(b' '),
                    1 => self.cells[start..=here].fill(b' '),
                    _ => self.cells[start..start + w].fill(b' '),
                }
            }
            b'u' => self.restore(),
            _ => {}
        }
    }

    /// The RGBA8 texels of the grid, `cell` pixels a side per character,
    /// row 0 at the top, with the cursor drawn inverse when `cursor` is
    /// set (a blink is the caller's).
    pub fn rasterize(&self, cursor: bool, out: &mut Vec<u8>) {
        let cell = u32::from(super::kind::TEXT_CELL);
        let (pw, ph) = (u32::from(self.cols) * cell, u32::from(self.rows) * cell);
        let (cx, cy) = self.cursor();
        let cursor_at = cursor.then(|| usize::from(cy) * usize::from(self.cols) + usize::from(cx));
        out.clear();
        out.reserve((pw * ph * 4) as usize);
        for y in 0..ph {
            for x in 0..pw {
                let at = (y / cell) as usize * usize::from(self.cols) + (x / cell) as usize;
                let mut code = self.cells[at];
                if Some(at) == cursor_at {
                    code ^= 0x80;
                }
                out.extend(if super::screen::glyph_pixel(code, x % cell, y % cell) {
                    super::screen::PHOSPHOR
                } else {
                    super::screen::CLEAR
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tty(bytes: &[u8]) -> Teletype {
        let mut t = Teletype::new(20, 5);
        t.feed(bytes);
        t
    }

    #[test]
    fn lines_and_a_prompt() {
        let t = tty(b"hello\r\nworld\r\n# ");
        assert_eq!(t.text(), "hello\nworld\n#");
        assert_eq!(t.cursor(), (2, 2));
    }

    #[test]
    fn a_long_line_wraps_and_the_screen_scrolls() {
        let t = tty(b"0123456789abcdefghijKLM\r\n1\r\n2\r\n3\r\n4");
        assert_eq!(t.text(), "KLM\n1\n2\n3\n4");
        // The 20th character leaves the cursor on the last column, not
        // on a new line.
        let t = tty(b"0123456789abcdefghij");
        assert_eq!(t.cursor(), (19, 0));
        assert_eq!(t.text(), "0123456789abcdefghij");
    }

    #[test]
    fn backspace_erases_the_way_a_line_editor_does() {
        // A shell echoes BS, space, BS for a deleted character.
        let t = tty(b"# lss\x08 \x08");
        assert_eq!(t.text(), "# ls");
        assert_eq!(t.cursor(), (4, 0));
    }

    #[test]
    fn tabs_stop_every_eight_columns() {
        let t = tty(b"a\tb\tc");
        assert_eq!(t.text(), "a       b       c");
    }

    #[test]
    fn cursor_moves_and_erases() {
        let t = tty(b"abcdef\x1b[3D\x1b[K!");
        assert_eq!(t.text(), "abc!");
        let t = tty(b"line1\r\nline2\x1b[2;3Hx\x1b[1;1H\x1b[0J");
        assert_eq!(t.text(), "");
        let t = tty(b"1\r\n2\r\n3\x1b[2J");
        assert_eq!(t.text(), "");
        // Moves stop at the edges.
        let t = tty(b"\x1b[99A\x1b[99Dx\x1b[99B\x1b[99Cy");
        assert_eq!(t.row(0), "x");
        assert_eq!(t.row(4), "                   y");
    }

    #[test]
    fn inverse_and_ignored_sequences() {
        let t = tty(b"a\x1b[7mb\x1b[0mc\x1b[1;31md\x1b[?25l\x1b[?2004he\x07");
        assert_eq!(t.text(), "abcde");
        assert_eq!(&t.cells()[..5], &[b'a', b'b' | 0x80, b'c', b'd', b'e']);
    }

    #[test]
    fn save_restore_and_reset() {
        let t = tty(b"ab\x1b[sxyz\x1b[u!");
        assert_eq!(t.text(), "ab!yz");
        let t = tty(b"ab\x1b7cd\x1b8!");
        assert_eq!(t.text(), "ab!d");
        let t = tty(b"junk\x1bcok");
        assert_eq!(t.text(), "ok");
    }

    #[test]
    fn utf8_is_one_question_mark_a_character() {
        let t = tty("é→😀!".as_bytes());
        assert_eq!(t.text(), "???!");
    }

    #[test]
    fn bytes_can_arrive_in_any_pieces() {
        let whole = tty(b"abc\x1b[2;5Hde\x1b[7mf\x1b[mg");
        let mut pieces = Teletype::new(20, 5);
        for b in b"abc\x1b[2;5Hde\x1b[7mf\x1b[mg" {
            pieces.feed(&[*b]);
        }
        assert_eq!(whole, pieces);
    }

    #[test]
    fn restoring_the_cursor_restores_a_pending_wrap() {
        // 20 columns: 20 characters leave a wrap pending at the last one.
        let row = b"abcdefghijklmnopqrst";
        for (save, restore) in [(&b"\x1b7"[..], &b"\x1b8"[..]), (b"\x1b[s", b"\x1b[u")] {
            let mut t = Teletype::new(20, 5);
            t.feed(row);
            t.feed(save);
            t.feed(b"\x1b[3;1Hmid");
            t.feed(restore);
            t.feed(b"X");
            assert_eq!(t.row(0), "abcdefghijklmnopqrst", "{save:?}");
            assert_eq!(t.row(1), "X", "{save:?}: wrapped, as before the save");
        }
    }

    #[test]
    fn sub_parameters_are_read_to_the_final_byte() {
        // A colour by RGB (ignored), then plain again.
        assert_eq!(tty(b"\x1b[38:2:255:0:0mred\x1b[0m").text(), "red");
        // The parameter before the `:` still counts: 7 is inverse.
        let t = tty(b"\x1b[7;4:3mx");
        assert_eq!(t.cells()[0], b'x' | 0x80);
    }

    #[test]
    fn a_resize_moves_a_pending_wrap_to_the_new_margin() {
        // Wider: the wrap pending at column 8 is column 9 now.
        let mut t = Teletype::new(8, 4);
        t.feed(b"12345678");
        let mut wide = t.resized(16, 4);
        wide.feed(b"9");
        assert_eq!(wide.text(), "123456789");
        // Narrower: past the new margin, the next character wraps.
        let mut t = Teletype::new(16, 4);
        t.feed(b"123456");
        let mut narrow = t.resized(4, 4);
        narrow.feed(b"x");
        assert_eq!(narrow.text(), "1234\nx");
        // Within it: nothing changes.
        let mut t = Teletype::new(16, 4);
        t.feed(b"12");
        let mut narrow = t.resized(8, 4);
        narrow.feed(b"3");
        assert_eq!(narrow.text(), "123");
    }

    #[test]
    fn colon_groups_are_one_parameter() {
        // The colour by colons is one attribute: dim (2) and inverse (7)
        // after it still count.
        let t = tty(b"\x1b[38:2:255:0:0;2;7mX");
        assert_eq!(t.cells()[0], b'X' | 0x80);
    }

    #[test]
    fn a_cancelled_sequence_does_not_swallow_what_follows() {
        let mut t = Teletype::new(20, 5);
        t.feed(b"before\x1b]window title");
        t.cancel();
        t.feed(b"\r\n[...]\r\nafter");
        assert_eq!(t.text(), "before\n[...]\nafter");
    }

    #[test]
    fn extended_colours_are_one_attribute() {
        // 38;5;7 is a colour, not 7 (inverse) ...
        let t = tty(b"\x1b[38;5;7mX");
        assert_eq!(t.cells()[0], b'X');
        // ... and 38;2;255;0;0 does not turn inverse off (0).
        let t = tty(b"\x1b[7m\x1b[38;2;255;0;0mX\x1b[48;5;0;27mY");
        assert_eq!(t.cells()[0], b'X' | 0x80);
        assert_eq!(t.cells()[1], b'Y', "27 after the colour still counts");
        // Many at once: none dropped.
        let t = tty(b"\x1b[0;38;2;1;2;3;48;2;4;5;6;1;7mZ");
        assert_eq!(t.cells()[0], b'Z' | 0x80);
    }

    #[test]
    fn a_scroll_region_scrolls_only_its_rows() {
        // 20x5: rows 2..=4 (1-based) scroll; row 1 and 5 stay.
        let mut t = tty(b"top\x1b[5;1Hbottom\x1b[2;4r");
        assert_eq!(t.cursor(), (0, 0), "home");
        t.feed(b"\x1b[2;1Ha\r\nb\r\nc\r\nd");
        assert_eq!(t.text(), "top\nb\nc\nd\nbottom");
        // Reverse index at the region's top scrolls it down.
        t.feed(b"\x1b[2;1H\x1bMz");
        assert_eq!(t.text(), "top\nz\nb\nc\nbottom");
        // Insert and delete lines at the cursor's, within the region.
        t.feed(b"\x1b[3;1H\x1b[L");
        assert_eq!(t.text(), "top\nz\n\nb\nbottom");
        t.feed(b"\x1b[2M");
        assert_eq!(t.text(), "top\nz\n\n\nbottom");
        // A reset of the region: the whole screen.
        t.feed(b"\x1b[r\x1b[5;1H\n");
        assert_eq!(t.text(), "z\n\n\nbottom");
    }

    #[test]
    fn characters_are_inserted_deleted_and_erased() {
        let mut t = tty(b"abcdef\x1b[3G");
        t.feed(b"\x1b[2@");
        assert_eq!(t.row(0), "ab  cdef");
        t.feed(b"\x1b[3P");
        assert_eq!(t.row(0), "abdef");
        t.feed(b"\x1b[2X");
        assert_eq!(t.row(0), "ab  f");
        // Next and previous line, column by `.
        t.feed(b"\x1b[2E1\x1b[F2\x1b[5`3");
        assert_eq!(t.text(), "ab  f\n2   3\n1");
    }

    #[test]
    fn attributes_keep_a_pending_wrap() {
        let mut t = Teletype::new(8, 4);
        t.feed(b"12345678\x1b[7m9");
        assert_eq!(t.text(), "12345678\n9");
        assert_eq!(t.cells()[8], b'9' | 0x80, "inverse");
    }

    #[test]
    fn control_bytes_inside_a_sequence_are_done() {
        // CR inside a CSI moves the cursor, and the CSI still ends.
        let t = tty(b"abc\x1b[\r2Cx");
        assert_eq!(t.text(), "abx");
        // ESC inside one starts another; CAN cancels it.
        assert_eq!(tty(b"a\x1b[3\x1b[1Db").text(), "b");
        assert_eq!(tty(b"a\x1b[3\x18Cb").text(), "aCb");
    }

    #[test]
    fn charsets_and_control_strings_are_consumed() {
        assert_eq!(tty(b"\x1b(Ba\x1b)0b\x1b#8c").text(), "abc");
        // A title (OSC) ended by BEL, and by ST.
        assert_eq!(tty(b"\x1b]0;my title\x07ok").text(), "ok");
        assert_eq!(tty(b"\x1b]2;title\x1b\\ok\x1bPq#0\x1b\\!").text(), "ok!");
        // An ESC in a string that is not ST ends it and starts a sequence.
        assert_eq!(tty(b"\x1b]0;t\x1b[2Cx").text(), "  x");
    }

    #[test]
    fn the_cursor_is_drawn_inverse() {
        let t = tty(b"a");
        let (mut on, mut off) = (Vec::new(), Vec::new());
        t.rasterize(true, &mut on);
        t.rasterize(false, &mut off);
        let cell = usize::from(crate::sim::kind::TEXT_CELL);
        assert_eq!(on.len(), 20 * 5 * cell * cell * 4);
        assert_ne!(on, off);
    }
}
