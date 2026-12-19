/* Blocks: falling four-cell pieces. Left and right move, up or A (X)
 * turns, down drops faster, B (Z) drops all the way. A full row clears.
 * Start (Enter) begins a game.
 *
 * The well is 10 x 20 cells of 6 x 6 pixels. A piece is a 4 x 4 bitmap
 * (16 bits, bit 15 the top left cell), one per quarter turn. */
#include "gq.h"

#define CELL 6
#define COLS 10
#define ROWS 20
#define LEFT 4 /* the well's left edge on the screen */
#define TOP 4

static const uint16_t SHAPES[7][4] = {
  {0x0F00, 0x2222, 0x00F0, 0x4444}, /* bar */
  {0x6600, 0x6600, 0x6600, 0x6600}, /* square */
  {0x4E00, 0x4640, 0x0E40, 0x4C40}, /* tee */
  {0x6C00, 0x4620, 0x06C0, 0x8C40}, /* step right */
  {0xC600, 0x2640, 0x0C60, 0x4C80}, /* step left */
  {0x8E00, 0x6440, 0x0E20, 0x44C0}, /* hook left */
  {0x2E00, 0x4460, 0x0E80, 0xC440}, /* hook right */
};
static const uint8_t COLOURS[8] = {BLACK, CYAN, YELLOW, MAGENTA, GREEN, RED, BLUE, ORANGE};

static uint8_t well[ROWS][COLS]; /* 0 empty, else a colour number */
static int piece, turn, px, py, next;
static uint32_t score, lines;

static void draw_cell(int x, int y, uint8_t colour) {
  rect(LEFT + x * CELL, TOP + y * CELL, CELL - 1, CELL - 1, colour);
}

static int filled(int shape, int rotation, int x, int y) {
  return SHAPES[shape][rotation] >> (15 - y * 4 - x) & 1;
}

/* Would the piece fit at (x, y) turned `rotation`? */
static int fits(int x, int y, int rotation) {
  for (int j = 0; j < 4; j++)
    for (int i = 0; i < 4; i++)
      if (filled(piece, rotation, i, j)) {
        int cx = x + i, cy = y + j;
        if (cx < 0 || cx >= COLS || cy >= ROWS) return 0;
        if (cy >= 0 && well[cy][cx]) return 0;
      }
  return 1;
}

static void draw_piece(uint8_t colour) {
  for (int j = 0; j < 4; j++)
    for (int i = 0; i < 4; i++)
      if (filled(piece, turn, i, j) && py + j >= 0) draw_cell(px + i, py + j, colour);
}

static void draw_side(void) {
  rect(72, 4, 52, 60, BLACK);
  draw_text(74, 6, "SCORE", GREY);
  draw_number(74, 14, score, 6, WHITE);
  draw_text(74, 26, "LINES", GREY);
  draw_number(74, 34, lines, 4, WHITE);
  draw_text(74, 46, "NEXT", GREY);
  for (int j = 0; j < 4; j++)
    for (int i = 0; i < 4; i++)
      if (filled(next, 0, i, j))
        rect(98 + i * 5, 44 + j * 5, 4, 4, COLOURS[next + 1]);
}

static void draw_well(void) {
  for (int y = 0; y < ROWS; y++)
    for (int x = 0; x < COLS; x++) draw_cell(x, y, COLOURS[well[y][x]]);
}

/* Fix the piece in the well and clear full rows. */
static void land(void) {
  for (int j = 0; j < 4; j++)
    for (int i = 0; i < 4; i++)
      if (filled(piece, turn, i, j) && py + j >= 0) well[py + j][px + i] = piece + 1;
  int cleared = 0;
  for (int y = ROWS - 1; y >= 0; y--) {
    int full = 1;
    for (int x = 0; x < COLS; x++) full &= well[y][x] != 0;
    if (!full) continue;
    for (int row = y; row > 0; row--)
      for (int x = 0; x < COLS; x++) well[row][x] = well[row - 1][x];
    for (int x = 0; x < COLS; x++) well[0][x] = 0;
    cleared++;
    y++; /* the row that moved down is checked again */
  }
  if (cleared) {
    static const uint16_t POINTS[5] = {0, 100, 300, 500, 800};
    score += POINTS[cleared];
    lines += cleared;
    draw_well();
  }
  score += 4;
}

/* Bring in the next piece. Returns 0 when it does not fit: game over. */
static int spawn(void) {
  piece = next;
  next = random_below(7);
  turn = 0;
  px = 3;
  py = 0;
  draw_side();
  if (!fits(px, py, turn)) return 0;
  draw_piece(COLOURS[piece + 1]);
  return 1;
}

static void move(int x, int y, int rotation) {
  if (!fits(x, y, rotation)) return;
  draw_piece(BLACK);
  px = x;
  py = y;
  turn = rotation;
  draw_piece(COLOURS[piece + 1]);
}

static void play(void) {
  clear(BLACK);
  rect(LEFT - 2, TOP - 2, COLS * CELL + 3, 1, GREY);
  rect(LEFT - 2, TOP + ROWS * CELL, COLS * CELL + 3, 1, GREY);
  rect(LEFT - 2, TOP - 2, 1, ROWS * CELL + 3, GREY);
  rect(LEFT + COLS * CELL, TOP - 2, 1, ROWS * CELL + 3, GREY);
  for (int y = 0; y < ROWS; y++)
    for (int x = 0; x < COLS; x++) well[y][x] = 0;
  score = lines = 0;
  next = random_below(7);
  uint32_t frame = TICKS, fall = 0, held = 0, repeat = 0;
  if (!spawn()) return;
  for (;;) {
    wait_frame(&frame, MS(20)); /* 50 frames a second */
    uint32_t keys = KEYS;
    uint32_t pressed = keys & ~held; /* keys that went down this frame */
    /* Held left or right repeats after a pause. */
    if (keys & (KEY_LEFT | KEY_RIGHT) & held) {
      if (++repeat >= 9) pressed |= keys & (KEY_LEFT | KEY_RIGHT), repeat = 6;
    } else {
      repeat = 0;
    }
    held = keys;
    if (pressed & KEY_LEFT) move(px - 1, py, turn);
    if (pressed & KEY_RIGHT) move(px + 1, py, turn);
    if (pressed & (KEY_UP | KEY_A)) move(px, py, (turn + 1) & 3);
    if (pressed & KEY_B) {
      while (fits(px, py + 1, turn)) move(px, py + 1, turn), score += 2;
      fall = 1000;
    }
    /* Gravity: a row every 25 frames, faster with every ten lines. */
    uint32_t rate = lines / 10 < 20 ? 25 - lines / 10 : 5;
    if (keys & KEY_DOWN) rate = 2;
    if (++fall < rate) continue;
    fall = 0;
    if (fits(px, py + 1, turn)) {
      move(px, py + 1, turn);
    } else {
      land();
      if (!spawn()) return;
    }
  }
}

int main(void) {
  clear(BLACK);
  draw_text(52, 40, "BLOCKS", CYAN);
  draw_text(40, 60, "PRESS START", WHITE);
  for (;;) {
    while (KEYS & KEY_START) {}
    while (!(KEYS & KEY_START)) {}
    play();
    draw_text(78, 80, "GAME OVER", RED);
    draw_text(74, 92, "PRESS START", WHITE);
  }
}
