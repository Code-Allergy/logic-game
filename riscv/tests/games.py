#!/usr/bin/env python3
"""Play the games on the reference model (riscv/model/rv32.py) and check
two things a random game seldom shows.

    python3 riscv/tests/games.py [--snake other/snake.bin]

- snake: the head may enter the cell the tail is leaving. The four-cell
  snake of a new game turns down, left and up, which takes its head round
  a 2 x 2 square into its own tail cell; it must live and go on.
- blocks: a full row clears and what is above it moves down. The well is
  written (straight into the model's RAM) so that the falling piece's
  bottom row completes the last row, and a marker cell sits above.

The programs are read from riscv/sw/build (run riscv/sw/build.sh first);
the games' variables are found by name in the .elf files (llvm-nm).
The keys are held by watching the screen, not by counting ticks.
Exits 1 when a check fails.
"""

import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "model"))
import rv32  # noqa: E402

SW = os.path.join(HERE, "..", "sw", "build")
UP, DOWN, LEFT, RIGHT, A, B, START = 1, 2, 4, 8, 16, 32, 64
YELLOW, BLUE, GREY = 0xFC, 0x03, 0x92
# Ticks until a title screen is drawn and the game waits for Start (a key
# held before that is waited out first).
TITLE = 400000


def symbols(name):
    out = subprocess.run([os.environ.get("RISCV_NM", "llvm-nm"), os.path.join(SW, name + ".elf")], capture_output=True, text=True,
                         check=True).stdout
    return {line.split()[2]: int(line.split()[0], 16) for line in out.splitlines() if len(line.split()) == 3}


def run(m, ticks):
    end = m.tick + ticks
    while m.tick < end:
        if not m.step():
            raise SystemExit("the program halted")


def run_until(m, done, limit, what):
    end = m.tick + limit
    while m.tick < end:
        run(m, 2000)
        if done():
            return
    raise AssertionError(f"{what}: not within {limit} ticks")


def word(m, addr):
    return m.ram[addr >> 2 & 0x3FFF]


def byte(m, addr):
    return word(m, addr) >> 8 * (addr & 3) & 0xFF


def set_byte(m, addr, value):
    m.write(addr, value << 8 * (addr & 3), 0xFF << 8 * (addr & 3))


def snake(path):
    m = rv32.Machine(open(path, "rb").read())

    def head():
        """The cell (column, row) drawn in the head's colour, if any."""
        for row in range(28):
            for col in range(32):
                if m.screen[(16 + row * 4) * 128 + col * 4] == YELLOW:
                    return col, row
        return None

    run(m, TITLE)
    m.keys = START
    run_until(m, lambda: m.screen[16 * 128] == BLUE, 1000000, "snake: the board")
    m.keys = 0
    run_until(m, lambda: head() is not None, 600000, "snake: the first step")
    x, y = head()
    # Down, left, up: the fourth cell of the square is the tail's.
    for keys, target in ((DOWN, (x, y + 1)), (LEFT, (x - 1, y + 1)), (UP, (x - 1, y)), (0, (x - 1, y - 1))):
        m.keys = keys
        run_until(m, lambda: head() == target, 400000, f"snake: the head at {target} (it died, or did not turn)")
    return "snake: the head entered the cell its tail was leaving and went on"


def blocks():
    sym = symbols("blocks")
    m = rv32.Machine(open(os.path.join(SW, "blocks.bin"), "rb").read())
    well = lambda row, col: sym["well"] + row * 10 + col  # noqa: E731
    run(m, TITLE)
    m.keys = START
    # In play: the well's frame is drawn and a piece has been brought in.
    run_until(m, lambda: m.screen[2 * 128 + 2] == GREY and m.screen[6 * 128 + 74] == GREY, 1000000,
              "blocks: a game")
    m.keys = 0
    run(m, 60000)
    piece, px = word(m, sym["piece"]), word(m, sym["px"])
    assert word(m, sym["turn"]) == 0 and word(m, sym["lines"]) == 0
    at = sym["SHAPES"] + piece * 8  # 16-bit entries, four turns a piece
    shape = byte(m, at) | byte(m, at + 1) << 8
    rows = [[shape >> (15 - j * 4 - i) & 1 for i in range(4)] for j in range(4)]
    bottom = max(j for j in range(4) if any(rows[j]))
    above = sum(sum(r) for r in rows[:bottom])
    # The last row is full except where the piece's bottom row will land.
    for col in range(10):
        if not (px <= col < px + 4 and rows[bottom][col - px]):
            set_byte(m, well(19, col), 7)
    set_byte(m, well(10, 9), 5)  # a marker, well above
    m.keys = B  # drop
    run_until(m, lambda: word(m, sym["lines"]) == 1, 400000, "blocks: one line cleared")
    m.keys = 0
    run(m, 100000)
    cells = {(r, c): byte(m, well(r, c)) for r in range(20) for c in range(10) if byte(m, well(r, c))}
    # Of the old contents only the marker is left, one row lower; the rest
    # of the piece (what was above its bottom row) came down with it. The
    # next piece is still in the air, not in the well.
    assert cells.get((11, 9)) == 5, f"the marker did not move down: {cells}"
    assert (10, 9) not in cells and len(cells) == 1 + above, f"after the clear: {cells}"
    assert all(v == piece + 1 for (r, _), v in cells.items() if r == 19), cells
    assert sum(1 for (r, _) in cells if r == 19) == (sum(rows[bottom - 1]) if bottom else 0), cells
    assert word(m, sym["score"]) >= 104, word(m, sym["score"])
    # And the screen shows it: the marker's cell is drawn where it now is.
    assert m.screen[(4 + 11 * 6) * 128 + 4 + 9 * 6] != 0 and m.screen[(4 + 10 * 6) * 128 + 4 + 9 * 6] == 0
    return f"blocks: piece {piece} completed the last row; it cleared and the rows above moved down"


def main():
    args = sys.argv[1:]
    path = args[args.index("--snake") + 1] if "--snake" in args else os.path.join(SW, "snake.bin")
    failed = 0
    for check in (lambda: snake(path), blocks):
        try:
            print(check())
        except AssertionError as e:
            print("FAILED", e)
            failed += 1
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
