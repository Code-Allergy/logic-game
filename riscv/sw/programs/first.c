/* The program of the guide's "Write your first program" (riscv/README.md):
 * a line, a caption, and a dot you draw with using the arrow keys. */
#include "gq.h"

int main(void) {
  clear(BLACK);
  for (int i = 0; i < 100; i++) pixel(14 + i, 64, GREEN);
  draw_text(32, 50, "MY FIRST PROGRAM", WHITE);
  int x = 60, y = 80;
  for (;;) {
    uint32_t keys = KEYS;
    pixel(x, y, YELLOW);
    if (keys & KEY_LEFT && x > 0) x--;
    if (keys & KEY_RIGHT && x < SCREEN_W - 1) x++;
    if (keys & KEY_UP && y > 0) y--;
    if (keys & KEY_DOWN && y < SCREEN_H - 1) y++;
    sleep_ms(20);
  }
}
