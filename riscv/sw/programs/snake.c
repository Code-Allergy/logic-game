/* Snake: steer with the arrow keys, eat, grow, don't bite yourself or
 * the wall. Start (Enter) or A (X) begins a game.
 *
 * The board is 32 x 28 cells of 4 x 4 pixels under a score line. The
 * screen cannot be read back, so the game keeps its own picture of the
 * board in `board`, and the snake's cells in a ring buffer. */
#include "gq.h"

#define CELL 4
#define COLS 32
#define ROWS 28
#define TOP 16 /* pixels above the board */
#define CELLS (COLS * ROWS)

enum { EMPTY, SNAKE, FOOD, WALL };

static uint8_t board[CELLS];
static uint16_t body[CELLS]; /* ring buffer of cell numbers, tail first */
static int head, tail, length;
static int dx, dy;
static uint32_t score, best;

static void draw_cell(int cell, uint8_t colour) {
  rect((cell % COLS) * CELL, TOP + (cell / COLS) * CELL, CELL, CELL, colour);
}

static void draw_score(void) {
  rect(0, 0, SCREEN_W, 7, BLACK);
  draw_text(2, 1, "SCORE", GREY);
  draw_number(26, 1, score, 4, WHITE);
  draw_text(82, 1, "BEST", GREY);
  draw_number(102, 1, best, 4, YELLOW);
}

static void place_food(void) {
  int cell;
  do cell = random_below(CELLS);
  while (board[cell] != EMPTY);
  board[cell] = FOOD;
  draw_cell(cell, RED);
}

static void new_game(void) {
  clear(BLACK);
  rect(0, TOP - 2, SCREEN_W, 1, DARK);
  for (int i = 0; i < CELLS; i++) {
    int x = i % COLS, y = i / COLS;
    int wall = x == 0 || y == 0 || x == COLS - 1 || y == ROWS - 1;
    board[i] = wall ? WALL : EMPTY;
    if (wall) draw_cell(i, BLUE);
  }
  head = tail = length = 0;
  for (int i = 0; i < 4; i++) {
    int cell = (ROWS / 2) * COLS + 8 + i;
    body[head] = cell;
    head = (head + 1) % CELLS;
    length++;
    board[cell] = SNAKE;
    draw_cell(cell, GREEN);
  }
  dx = 1;
  dy = 0;
  score = 0;
  draw_score();
  place_food();
}

/* One step. Returns 0 when the snake has died. */
static int step(void) {
  int old = body[(head + CELLS - 1) % CELLS];
  int cell = old + dx + dy * COLS;
  uint8_t what = board[cell];
  if (what == WALL) return 0;
  /* The cell the tail is in is free to enter: the tail leaves it in this
   * same step (unless the snake grows, but then the head is on food). */
  if (what == SNAKE && cell != body[tail]) return 0;
  /* The tail goes first, so that clearing it cannot erase the new head. */
  if (what != FOOD) {
    board[body[tail]] = EMPTY;
    draw_cell(body[tail], BLACK);
    tail = (tail + 1) % CELLS;
  }
  body[head] = cell;
  head = (head + 1) % CELLS;
  board[cell] = SNAKE;
  draw_cell(old, GREEN);
  draw_cell(cell, YELLOW);
  if (what == FOOD) {
    length++;
    score += 10;
    if (score > best) best = score;
    draw_score();
    place_food();
  }
  return 1;
}

static void wait_for_start(void) {
  while (KEYS & (KEY_START | KEY_A)) {}
  while (!(KEYS & (KEY_START | KEY_A))) {}
}

int main(void) {
  clear(BLACK);
  draw_text(52, 40, "SNAKE", GREEN);
  draw_text(30, 60, "PRESS START OR A", WHITE);
  draw_text(26, 72, "ARROW KEYS STEER", GREY);
  wait_for_start();
  for (;;) {
    new_game();
    uint32_t deadline = TICKS;
    int alive = 1;
    while (alive) {
      /* Faster as the snake grows: 120 ms a step down to 50. */
      uint32_t period = length < 39 ? MS(120) - MS(2) * (length - 4) : MS(50);
      int nx = dx, ny = dy;
      /* Watch the keys for the whole step, so a quick tap counts. */
      deadline += period;
      while ((int32_t)(TICKS - deadline) < 0) {
        uint32_t keys = KEYS;
        if (keys & KEY_UP && dy == 0) nx = 0, ny = -1;
        else if (keys & KEY_DOWN && dy == 0) nx = 0, ny = 1;
        else if (keys & KEY_LEFT && dx == 0) nx = -1, ny = 0;
        else if (keys & KEY_RIGHT && dx == 0) nx = 1, ny = 0;
      }
      dx = nx;
      dy = ny;
      alive = step();
    }
    draw_text(46, 60, "GAME OVER", RED);
    draw_text(30, 72, "PRESS START OR A", WHITE);
    wait_for_start();
  }
}
