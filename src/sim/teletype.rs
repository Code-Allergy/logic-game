//! A teletype: what a [`super::GateKind::Terminal`] shows. Bytes the
//! circuit transmits come in; a grid of characters and a cursor come out.
//!
//! It understands what a shell and its line editor send (busybox `ash`,
//! NuttX's NSH, a program of our own), and ignores the rest quietly:
//!
//! | Bytes | |
//! |---|---|
//! | printable ASCII | at the cursor, which moves right; past the last column the next character starts a new line |
//! | CR, LF, BS, TAB | to column 0; down a line (the screen scrolls at the bottom); left one column; to the next multiple of 8 |
//! | BEL, other controls | ignored |
//! | `ESC [ n A`, `B`, `C`, `D` | the cursor up, down, right, left by n (1 if left out) |
//! | `ESC [ r ; c H` (or `f`) | the cursor to row r, column c, from 1 (1;1 if left out) |
//! | `ESC [ n J` | erase from the cursor to the end (0), from the start to the cursor (1), everything (2, 3) |
//! | `ESC [ n K` | the same within the line |
//! | `ESC [ … m` | 0 plain, 7 inverse, 27 not inverse; colours are ignored |
//! | `ESC [ s`, `u`; `ESC 7`, `8` | save and restore the cursor (and a wrap it had pending) |
//! | `ESC c` | everything back to the start |
//! | `ESC ( B` and the other character sets, `ESC # 8` | ignored |
//! | `ESC ]` (OSC: a window title, …), `ESC P`, `ESC X`, `ESC ^`, `ESC _` | ignored, to BEL or `ESC \` |
//! | other `ESC` sequences (`ESC [ ? 25 l`, …) | ignored |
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
const MAX_PARAMS: usize = 8;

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
                b':' => {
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
        for &v in params {
            match v {
                0 | 27 => self.inverse = false,
                7 => self.inverse = true,
                _ => {}
            }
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
        if self.y + 1 < self.rows {
            self.y += 1;
        } else {
            let w = usize::from(self.cols);
            self.cells.copy_within(w.., 0);
            let n = self.cells.len();
            self.cells[n - w..].fill(b' ');
        }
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
            b'G' => self.x = (p(0, 1) - 1).min(cols - 1),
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
