/* Helpers of gq.h. */
#include "gq.h"

void rect(int x, int y, int w, int h, uint8_t colour) {
  volatile uint8_t *row = SCREEN + y * SCREEN_W + x;
  for (int j = 0; j < h; j++, row += SCREEN_W)
    for (int i = 0; i < w; i++) row[i] = colour;
}

void clear(uint8_t colour) {
  for (int i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = colour;
}

/* 3 x 5 glyphs, 15 bits each: bit 14 is the top left pixel, rows down. */
static const uint16_t DIGITS[10] = {
  075557, 026227, 071747, 071717, 055711, 074717, 074757, 071111, 075757, 075717,
};
static const uint16_t LETTERS[26] = {
  075755, 065656, 074447, 065556, 074647, 074644, 074557, 055755, 072227, 011157, 055655,
  044447, 057555, 065555, 075557, 075744, 075573, 075655, 074717, 072222, 055557, 055552,
  055775, 055255, 055222, 071247,
};

void draw_char(int x, int y, char c, uint8_t colour) {
  uint16_t glyph;
  if (c >= '0' && c <= '9') glyph = DIGITS[c - '0'];
  else if (c >= 'A' && c <= 'Z') glyph = LETTERS[c - 'A'];
  else if (c >= 'a' && c <= 'z') glyph = LETTERS[c - 'a'];
  else return;
  for (int row = 0; row < 5; row++)
    for (int col = 0; col < 3; col++)
      if (glyph >> (14 - row * 3 - col) & 1) pixel(x + col, y + row, colour);
}

void draw_text(int x, int y, const char *s, uint8_t colour) {
  for (; *s; s++, x += 4) draw_char(x, y, *s, colour);
}

void draw_number(int x, int y, uint32_t value, int digits, uint8_t colour) {
  for (int i = digits - 1; i >= 0; i--) {
    draw_char(x + 4 * i, y, '0' + value % 10, colour);
    value /= 10;
  }
}

static int cursor;

void term_clear(void) {
  for (int i = 0; i < TERM_W * TERM_H; i++) TERMINAL[i] = ' ';
  cursor = 0;
}

void term_at(int column, int row) { cursor = row * TERM_W + column; }

void term_putc(char c) {
  if (c == '\n') cursor = (cursor / TERM_W + 1) * TERM_W;
  else TERMINAL[cursor++] = c;
  if (cursor >= TERM_W * TERM_H) cursor = 0;
}

void term_puts(const char *s) {
  while (*s) term_putc(*s++);
}

void term_number(uint32_t value) {
  char digits[10];
  int n = 0;
  do {
    digits[n++] = '0' + value % 10;
    value /= 10;
  } while (value);
  while (n) term_putc(digits[--n]);
}

void term_hex(uint32_t value) {
  for (int shift = 28; shift >= 0; shift -= 4) term_putc("0123456789ABCDEF"[value >> shift & 15]);
}

void wait_frame(uint32_t *deadline, uint32_t period) {
  while ((int32_t)(TICKS - *deadline) < 0) {}
  *deadline += period;
}

void sleep_ms(uint32_t ms) {
  uint32_t deadline = TICKS + MS(ms);
  wait_frame(&deadline, 0);
}

void tone_on(uint32_t hz) {
  if (hz == 0) {
    TONE = 0;
    return;
  }
  /* Half a period in ticks, rounded to the nearest. */
  uint32_t half = (TICKS_PER_SECOND / 2 + hz / 2) / hz;
  TONE = half < 1 ? 1 : half > 0xFFFF ? 0xFFFF : half;
}

void silence(void) { TONE = 0; }

void tone(uint32_t hz, uint32_t ms) {
  tone_on(hz);
  sleep_ms(ms);
  silence();
}

void console_puts(const char *s) {
  while (*s) CONSOLE = *s++;
}
