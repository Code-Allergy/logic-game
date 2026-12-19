/* SPDX-License-Identifier: Apache-2.0 */
/* snake: Snake on the 128 x 128 screen. Steer with w a s d or the buttons;
 * q or SELECT quits. The score goes to the terminal. */
#include <nuttx/config.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "gq.h"

#define CELL 4
#define N (SCREEN_W / CELL)
#define BODY RGB(1, 6, 0)
#define HEAD RGB(3, 7, 1)
#define FOOD RGB(7, 0, 0)
#define WALL RGB(2, 2, 1)

static uint8_t g_x[N * N];
static uint8_t g_y[N * N];

static void cell(int x, int y, uint8_t colour)
{
  int i;
  int j;
  for (j = 0; j < CELL; j++)
    {
      for (i = 0; i < CELL; i++)
        {
          SCREEN[(y * CELL + j) * SCREEN_W + x * CELL + i] = colour;
        }
    }
}

static bool on_snake(int x, int y, int len)
{
  int i;
  for (i = 0; i < len; i++)
    {
      if (g_x[i] == x && g_y[i] == y) return true;
    }
  return false;
}

static void place_food(int *fx, int *fy, int len)
{
  do
    {
      *fx = 1 + RANDOM % (N - 2);
      *fy = 1 + RANDOM % (N - 2);
    }
  while (on_snake(*fx, *fy, len));
  cell(*fx, *fy, FOOD);
}

int main(int argc, FAR char *argv[])
{
  int len = 3;
  int dx = 1;
  int dy = 0;
  int mx = 1; /* the way it last moved: a turn is checked against this */
  int my = 0;
  int fx;
  int fy;
  int score = 0;
  int delay = 120;
  struct gq_input old;
  int i;
  bool dead = false;

  for (i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = 0;
  for (i = 0; i < N; i++)
    {
      cell(i, 0, WALL);
      cell(i, N - 1, WALL);
      cell(0, i, WALL);
      cell(N - 1, i, WALL);
    }
  for (i = 0; i < len; i++)
    {
      g_x[i] = N / 2 - i;
      g_y[i] = N / 2;
      cell(g_x[i], g_y[i], i ? BODY : HEAD);
    }
  place_food(&fx, &fy, len);
  printf("snake: w a s d or the buttons to steer, q or SELECT to quit\n");
  old = gq_input_begin();
  while (!dead)
    {
      int c;
      int nx;
      int ny;
      bool grow;
      uint32_t keys = KEYS;

      while ((c = gq_getc()) >= 0)
        {
          if (c == 'q' || c == 3) goto out;
          if ((c == 'w' || c == 'k') && my == 0) { dx = 0; dy = -1; }
          if ((c == 's' || c == 'j') && my == 0) { dx = 0; dy = 1; }
          if ((c == 'a' || c == 'h') && mx == 0) { dx = -1; dy = 0; }
          if ((c == 'd' || c == 'l') && mx == 0) { dx = 1; dy = 0; }
        }
      if (keys & KEY_SELECT) break;
      if ((keys & KEY_UP) && my == 0) { dx = 0; dy = -1; }
      if ((keys & KEY_DOWN) && my == 0) { dx = 0; dy = 1; }
      if ((keys & KEY_LEFT) && mx == 0) { dx = -1; dy = 0; }
      if ((keys & KEY_RIGHT) && mx == 0) { dx = 1; dy = 0; }

      nx = g_x[0] + dx;
      ny = g_y[0] + dy;
      grow = nx == fx && ny == fy;
      if (nx <= 0 || ny <= 0 || nx >= N - 1 || ny >= N - 1 ||
          on_snake(nx, ny, grow ? len : len - 1))
        {
          dead = true;
          break;
        }
      cell(g_x[0], g_y[0], BODY);
      if (grow)
        {
          if (len < N * N - 1) len++;
          score++;
          if (delay > 40) delay -= 4;
        }
      else
        {
          cell(g_x[len - 1], g_y[len - 1], 0);
        }
      memmove(g_x + 1, g_x, len - 1);
      memmove(g_y + 1, g_y, len - 1);
      g_x[0] = nx;
      mx = dx;
      my = dy;
      g_y[0] = ny;
      cell(nx, ny, HEAD);
      if (grow)
        {
          place_food(&fx, &fy, len);
          TONE = gq_half_period(880);
          usleep(30000);
          TONE = 0;
        }
      LEDS = (1u << (score > 8 ? 8 : score)) - 1;
      usleep(delay * 1000);
    }
  if (dead)
    {
      for (i = 0; i < len; i++) cell(g_x[i], g_y[i], FOOD);
      TONE = gq_half_period(110);
      usleep(400000);
      TONE = 0;
      usleep(600000);
    }
out:
  gq_input_end(old);
  LEDS = 0;
  for (i = 0; i < SCREEN_W * SCREEN_H; i++) SCREEN[i] = 0;
  printf("snake: score %d\n", score);
  return 0;
}
