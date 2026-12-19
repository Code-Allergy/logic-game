/* SPDX-License-Identifier: Apache-2.0 */
/* leds [knight|count|blink] [ms]: light the eight LEDs of the root. */
#include <nuttx/config.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "gq.h"

int main(int argc, FAR char *argv[])
{
  const char *mode = argc > 1 ? argv[1] : "knight";
  int ms = argc > 2 ? atoi(argv[2]) : 80;
  uint32_t n = 0;
  int pos = 0;
  int dir = 1;
  struct gq_input old;

  if (strcmp(mode, "knight") != 0 && strcmp(mode, "count") != 0 &&
      strcmp(mode, "blink") != 0)
    {
      printf("usage: leds [knight|count|blink] [ms]\n");
      return 1;
    }
  if (ms < 10) ms = 10;
  printf("leds %s: q or SELECT to stop\n", mode);
  old = gq_input_begin();
  for (;;)
    {
      int c = gq_getc();
      if (c == 'q' || c == 3 || (KEYS & KEY_SELECT)) break;
      if (mode[0] == 'k')
        {
          /* A bright eye with a dimmer tail one LED behind it. */
          LEDS = 1u << pos;
          if (pos + dir < 0 || pos + dir > 7) dir = -dir;
          pos += dir;
        }
      else if (mode[0] == 'c')
        {
          LEDS = n++ & 0xff;
        }
      else
        {
          LEDS = (n++ & 1) ? 0xff : 0;
        }
      usleep(ms * 1000);
    }
  gq_input_end(old);
  LEDS = 0;
  return 0;
}
