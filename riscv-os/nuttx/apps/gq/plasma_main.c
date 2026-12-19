/* SPDX-License-Identifier: Apache-2.0 */
/* plasma: moving colours on the 128 x 128 screen. SELECT or q stops it. */
#include <nuttx/config.h>
#include <stdio.h>
#include <stdlib.h>
#include "gq.h"

#define CELL 2
#define GRID (SCREEN_W / CELL)

static int8_t g_sin[256]; /* about 127 * sin(2 pi i / 256) */
static uint8_t g_palette[256];

static void tables(void)
{
  int i;
  /* A parabola per half wave: close enough for colours. */
  for (i = 0; i < 128; i++)
    {
      int x = i < 64 ? i : 128 - i;           /* 0..64..0 */
      int v = (x * (128 - x) * 127) / (64 * 64); /* 0..127 */
      g_sin[i] = (int8_t)v;
      g_sin[i + 128] = (int8_t)-v;
    }
  for (i = 0; i < 256; i++)
    {
      int a = g_sin[i] + 128;                 /* 1..255 */
      int b = g_sin[(i + 85) & 255] + 128;
      int c = g_sin[(i + 170) & 255] + 128;
      g_palette[i] = RGB(a >> 5, b >> 5, c >> 6);
    }
}

int main(int argc, FAR char *argv[])
{
  uint32_t t = 0;
  struct gq_input old;

  tables();
  printf("plasma: q or SELECT to stop\n");
  old = gq_input_begin();
  for (;;)
    {
      int x;
      int y;
      int c = gq_getc();
      if (c == 'q' || c == 3 || (KEYS & KEY_SELECT)) break;
      for (y = 0; y < GRID; y++)
        {
          for (x = 0; x < GRID; x++)
            {
              unsigned v = g_sin[(x * 4 + t) & 255] +
                           g_sin[(y * 6 + t * 2) & 255] +
                           g_sin[((x + y) * 3 + t * 3) & 255] +
                           g_sin[((x - y) * 2 + 256 - t) & 255];
              uint8_t col = g_palette[(v + t) & 255];
              volatile uint8_t *p = SCREEN + y * CELL * SCREEN_W + x * CELL;
              p[0] = col;
              p[1] = col;
              p[SCREEN_W] = col;
              p[SCREEN_W + 1] = col;
            }
        }
      t += 3;
    }
  gq_input_end(old);
  for (int i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = 0;
  return 0;
}
