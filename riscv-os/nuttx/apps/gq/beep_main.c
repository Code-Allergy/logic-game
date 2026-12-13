/* SPDX-License-Identifier: Apache-2.0 */
/* beep [hz [ms]]: a tone on the loudspeaker. */
#include <nuttx/config.h>
#include <stdio.h>
#include <stdlib.h>
#include "gq.h"

int main(int argc, FAR char *argv[])
{
  int hz = argc > 1 ? atoi(argv[1]) : 440;
  int ms = argc > 2 ? atoi(argv[2]) : 300;

  if (hz < 20 || hz > 20000 || ms < 1)
    {
      printf("usage: beep [hz 20..20000 [ms]]\n");
      return 1;
    }
  TONE = gq_half_period(hz);
  usleep(ms * 1000);
  TONE = 0;
  return 0;
}
