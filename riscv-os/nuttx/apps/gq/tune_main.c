/* SPDX-License-Identifier: Apache-2.0 */
/* tune [notes...]: play a tune. A note is a letter a..g (r is a rest), an
 * optional # for a sharp, an optional octave digit (4 is the middle one)
 * and an optional /n for n eighths (one by default): tune c4 e g c5/2 */
#include <nuttx/config.h>
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "gq.h"

/* Hz of C, C#, ..., B in octave 4, times 4 (the fraction survives the
 * shifts to the other octaves). */
static const uint16_t g_semitone[12] =
{
  1046, 1108, 1175, 1245, 1319, 1397, 1480, 1568, 1661, 1760, 1865, 1976
};

static const char g_ode[] =
  "e e f g g f e d c c d e e/3 d/1 d/2 "
  "e e f g g f e d c c d e d/3 c/1 c/2 "
  "d d e c d e/1 f/1 e c d e/1 f/1 e d c d g3/2 "
  "e e f g g f e d c c d e d/3 c/1 c/2";

static const int g_letter[7] = { 9, 11, 0, 2, 4, 5, 7 }; /* a b c d e f g */

static void play(const char *note, int len, int ms)
{
  int semitone;
  int octave = 4;
  int eighths = 1;
  const char *p = note;
  uint32_t hz4;
  char letter = (char)tolower((unsigned char)*p++);

  if (len < 1) return;
  if (letter == 'r')
    {
      TONE = 0;
    }
  else
    {
      if (letter < 'a' || letter > 'g') return;
      semitone = g_letter[letter - 'a'];
      if (p < note + len && *p == '#') { semitone++; p++; }
      if (p < note + len && isdigit((unsigned char)*p)) octave = *p++ - '0';
      hz4 = g_semitone[semitone % 12];
      if (semitone >= 12) octave++;
      hz4 = octave >= 4 ? hz4 << (octave - 4) : hz4 >> (4 - octave);
      TONE = gq_half_period(hz4 / 4);
    }
  if (p < note + len && *p == '/') eighths = atoi(p + 1);
  if (eighths < 1) eighths = 1;
  usleep(ms * 1000 * eighths);
  TONE = 0;
  usleep(ms * 150);
}

static void play_string(const char *s, int ms)
{
  while (*s)
    {
      const char *e;
      while (*s == ' ') s++;
      e = s;
      while (*e && *e != ' ') e++;
      play(s, (int)(e - s), ms);
      s = e;
    }
}

int main(int argc, FAR char *argv[])
{
  int i;
  int ms = 170;

  if (argc == 1)
    {
      play_string(g_ode, ms);
      return 0;
    }
  for (i = 1; i < argc; i++)
    {
      play(argv[i], (int)strlen(argv[i]), ms);
    }
  return 0;
}
