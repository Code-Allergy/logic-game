/* SPDX-License-Identifier: Apache-2.0 */
/* life: Conway's Game of Life on the 128 x 128 screen (a 64 x 64 torus).
 * r starts again from a random soup, q or SELECT quits. */
#include <nuttx/config.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "gq.h"

#define CELL 2
#define N (SCREEN_W / CELL)
#define LIVE RGB(2, 7, 1)
#define BORN RGB(7, 7, 3)

static void paint(int x, int y, uint8_t colour)
{
  volatile uint8_t *p = SCREEN + y * CELL * SCREEN_W + x * CELL;
  p[0] = colour;
  p[1] = colour;
  p[SCREEN_W] = colour;
  p[SCREEN_W + 1] = colour;
}

static void soup(uint8_t *g)
{
  int i;
  for (i = 0; i < N * N; i++) g[i] = (RANDOM % 4) == 0;
}

int main(int argc, FAR char *argv[])
{
  uint8_t *a = malloc(N * N);
  uint8_t *b = malloc(N * N);
  int gen = 0;
  struct gq_input old;
  int i;

  if (a == NULL || b == NULL)
    {
      printf("life: out of memory\n");
      free(a);
      free(b);
      return 1;
    }
  soup(a);
  for (i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = 0;
  printf("life: r for a new soup, q or SELECT to stop\n");
  old = gq_input_begin();
  for (;;)
    {
      int x;
      int y;
      int changed = 0;
      int c = gq_getc();
      if (c == 'q' || c == 3 || (KEYS & KEY_SELECT)) break;
      if (c == 'r' || (KEYS & KEY_START) || gen > 600)
        {
          soup(a);
          gen = 0;
        }
      for (y = 0; y < N; y++)
        {
          int up = ((y + N - 1) % N) * N;
          int dn = ((y + 1) % N) * N;
          for (x = 0; x < N; x++)
            {
              int l = (x + N - 1) % N;
              int r = (x + 1) % N;
              int n = a[up + l] + a[up + x] + a[up + r] +
                      a[y * N + l] + a[y * N + r] +
                      a[dn + l] + a[dn + x] + a[dn + r];
              uint8_t was = a[y * N + x];
              uint8_t now = was ? (n == 2 || n == 3) : (n == 3);
              b[y * N + x] = now;
              if (gen == 0 || now != was)
                {
                  paint(x, y, now ? BORN : 0);
                  changed++;
                }
              else if (now)
                {
                  paint(x, y, LIVE);
                }
            }
        }
      memcpy(a, b, N * N);
      gen++;
      LEDS = gen & 0xff;
      if (changed == 0) gen = 601; /* settled: a new soup next time */
      usleep(50000);
    }
  gq_input_end(old);
  LEDS = 0;
  for (i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = 0;
  free(a);
  free(b);
  return 0;
}
