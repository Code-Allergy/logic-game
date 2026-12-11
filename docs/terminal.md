# The terminal

A **Terminal** (in the palette's Ports) is a serial console: the bytes a
circuit sends come out as text on an 80×25 screen, and the keys you type
go into the circuit as bytes. It is what a shell running on a CPU built
in the game talks to (the riscv-os computer's UART is wired to one).

![The riscv-os echo program on a terminal: two typed lines, the second
after four backspaces, and its answers](terminal-echo.png)

(`gatequest run riscv-os/workspace --load program/rom=riscv-os/sw/build/echo.bin
--ticks 300000 --type '30000:hello, terminal\r' --type
'120000:typo\x7f\x7f\x7f\x7fline two\r' --terminal terminal-echo.png`)

## The part

| Pin | Width | |
|---|---|---|
| `tx` | 8 | a byte to send |
| `tx_write` | 1 | on a tick it is 1, `tx` is sent |
| `rx_take` | 1 | on a tick it is 1, the byte at `rx` leaves the queue |
| `rx` (out) | 8 | the oldest byte typed and not yet taken (0 when there is none) |
| `rx_ready` (out) | 1 | 1 while a byte is waiting |

The outputs come from the part's state only, so wiring `rx` back to `tx`
(an echo) is not a loop. Its properties are `cols` (8 to 132, default 80),
`rows` (4 to 60, default 25) and `scale`, the screen's pixel size. In a
save it is `{"type": "Terminal"}`, every field optional.

The circuit can send a byte every tick. The screen keeps up with the last
8 KiB sent between two frames; if more was sent, the oldest is lost and
the screen shows `[...]` where it was. Typed bytes wait in a queue of 4 KiB in the circuit;
a paste longer than that waits in the app (up to 64 KiB) and goes in as
the circuit takes bytes. A reset clears the screen and both queues.

### What it understands

The screen is a teletype with the part of VT100 a shell's line editor
and a small full-screen program use (busybox `ash` and `vi`, NuttX's NSH,
a program of your own):

| Bytes | |
|---|---|
| printable ASCII | at the cursor, which moves right; past the last column the next character starts a new line |
| CR, LF, BS, TAB | to column 0; down a line (scrolling the scroll region at its bottom); left one column; to the next multiple of 8 |
| `ESC [ n A`, `B`, `C`, `D`; `E`, `F` | the cursor up, down, right, left; to the start of a line down, up |
| `ESC [ r ; c H` (or `f`), `ESC [ n G`, `ESC [ n d` | the cursor to row r, column c, from 1; to a column; to a row |
| `ESC [ n J`, `ESC [ n K` | erase in the screen, in the line (0 to the end, 1 to the cursor, 2 all) |
| `ESC [ t ; b r` | the scroll region, rows t to b |
| `ESC D`, `ESC M`, `ESC E`, `ESC [ n S`, `T` | index, reverse index, next line; scroll up, down |
| `ESC [ n L`, `M`, `@`, `P`, `X` | insert, delete lines; insert, delete, erase characters |
| `ESC [ … m` | 7 inverse, 0 and 27 plain; colours (`38;5;n`, `38;2;r;g;b`, …) are ignored |
| `ESC [ s`, `u`; `ESC 7`, `8` | save and restore the cursor |
| `ESC c` | reset |

Other control bytes and escape sequences are ignored (character sets,
window titles and other strings are read to their end, not shown), and
every character beyond ASCII shows as one `?`. A query (`ESC [ 6 n`, where
is the cursor) gets no answer: a program that waits for one must not
wait forever.

## Typing into it

**Click the terminal while the simulation runs**: it takes the keyboard
(a toast says so, and its cursor shows). Every key now goes to the
circuit and nothing else hears it: no editor shortcut, no input bound to
a key, no camera pan. Typing is not an edit and leaves nothing to undo.

The keyboard comes back on a **click anywhere else** (the interface's panels and buttons included), when the simulation
**pauses**, when the window **loses focus**, when a text field of the
interface takes the keyboard, or on **Ctrl+]** (or Ctrl with the key
where a US layout has `]`, two right of P, for a layout that types `]`
only with AltGr). Escape is not one of
them: it goes to the circuit, which a shell or an editor there needs.

| Key | Bytes |
|---|---|
| a character | its UTF-8 (whatever the keyboard layout) |
| Enter, Backspace, Tab, Escape | `\r`, 0x7F, `\t`, 0x1B |
| arrows, Home, End | `ESC [ A`/`B`/`C`/`D`, `ESC [ H`, `ESC [ F` |
| Insert, Delete, Page Up, Page Down | `ESC [ 2 ~`, `3 ~`, `5 ~`, `6 ~` |
| Ctrl + a letter, `@`, `[`, `\`, `^`, `_`, Space | 0x01 to 0x1A, 0x00, 0x1B, 0x1C, 0x1E, 0x1F, 0x00 |
| Alt (Option) + a letter, a digit or one of `.,<>/-_` | `ESC` and the character ("meta sends escape") |
| AltGr, Ctrl+Alt (Windows's AltGr), or Option typing another character | the character the layout types (`@`, `[`, `å`, ...) |
| Ctrl+Shift+V | the clipboard's text, line ends as `\r` |
| a character composed with an input method (on while a terminal has the keyboard, natively) | its UTF-8 |

**In the browser**, the same, with these limits: the browser keeps
Ctrl+W, Ctrl+T, Ctrl+N and the like for itself, so they never reach the
circuit; Ctrl+Shift+V pastes what the browser's last paste event
carried; a composed character arrives when the input method commits it.
F11 does nothing while the terminal has the keyboard: release it first
to change full screen.

## From scripts, the MCP server and the command line

A script's `type` step puts text in the terminal's queue, and
`until_text` and `expect_text` read its screen ([mcp-server.md](mcp-server.md)):

```json
{"steps": [
  {"until_text": "riscv-os echo\n>", "max_ticks": 100000},
  {"type": "hello\r"},
  {"until_text": "you typed: hello", "max_ticks": 100000}
]}
```

The `transport` tool takes `type` (and `terminal`, to name the part when
there are several). From the command line ([cli.md](cli.md)):

```sh
gatequest run riscv-os/workspace --load program/rom=riscv-os/sw/build/echo.bin \
    --ticks 120000 --type '30000:hello\r' --text --terminal tty.png
```

## How it works

In the simulator (`logi-sim`) a terminal is one memory and one state
word, lowered to ordinary operations, so every runtime (interpreter,
fused, JIT, the web worker) runs it unchanged. The memory holds a
transmit ring of 8 Ki words, a count of bytes sent, and the receive
queue with its tail; the state word is the queue's head
(`TerminalLayout` in `logi-sim/src/netlist/kind.rs`). Between ticks the
host reads the ring through the memory probe the screens use and writes
typed bytes into the queue (`logi-sim/src/terminal.rs`; `PushBytes` on
the engine and over the worker protocol). The teletype is
`src/sim/teletype.rs`, the keyboard capture `src/sim/terminal_input.rs`.
