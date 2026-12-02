/* Plasma: three waves added together, drawn as 64 x 64 blocks of 2 x 2
 * pixels, moving a little every frame. There is no multiply in the inner
 * loop and no floating point anywhere: a wave is a table of 64 numbers. */
#include "gq.h"

/* One period of a sine, 0..31, 64 steps. */
static const uint8_t WAVE[64] = {
  16, 18, 19, 21, 22, 24, 25, 26, 27, 28, 29, 30, 31, 31, 31, 31, 31, 31, 31, 31, 31, 30,
  29, 28, 27, 26, 25, 24, 22, 21, 19, 18, 16, 14, 13, 11, 10, 8,  7,  6,  5,  4,  3,  2,
  1,  1,  1,  0,  0,  0,  1,  1,  1,  2,  3,  4,  5,  6,  7,  8,  10, 11, 13, 14,
};
/* 64 colours around the wheel: red, yellow, green, cyan, blue, magenta. */
static uint8_t palette[64];

int main(void) {
  for (int i = 0; i < 64; i++) {
    int r = WAVE[i] >> 2, g = WAVE[(i + 21) & 63] >> 2, b = WAVE[(i + 43) & 63] >> 3;
    palette[i] = RGB(r, g, b) | 1;
  }
  for (uint32_t t = 0;; t++) {
    volatile uint8_t *p = SCREEN;
    for (int y = 0; y < 64; y++) {
      int wy = WAVE[(y + t) & 63] + WAVE[(y * 2 - t) & 63];
      for (int x = 0; x < 64; x++) {
        int v = wy + WAVE[(x + t * 2) & 63] + WAVE[(x + y + t) & 63];
        uint8_t colour = palette[(v + t) & 63];
        p[0] = colour;
        p[1] = colour;
        p[SCREEN_W] = colour;
        p[SCREEN_W + 1] = colour;
        p += 2;
      }
      p += SCREEN_W;
    }
    LEDS = t;
  }
}
