/* SPDX-License-Identifier: Apache-2.0
 *
 * The devices of the riscv-os computer, as the demo programs see them
 * (riscv/README.md, "memory map"). NuttX runs in machine mode with no
 * memory protection, so a program can read and write them directly.
 */
#ifndef GQ_DEMO_H
#define GQ_DEMO_H

#include <stdint.h>
#include <stdbool.h>
#include <fcntl.h>
#include <unistd.h>
#include <termios.h>

#define SCREEN_W 128
#define SCREEN_H 128
#define SCREEN ((volatile uint8_t *)0x20000000)
/* A colour is RRRGGGBB: r and g 0..7, b 0..3. */
#define RGB(r, g, b) ((uint8_t)((r) << 5 | (g) << 2 | (b)))

#define KEYS (*(volatile uint32_t *)0x40000000)
#define KEY_UP 1
#define KEY_DOWN 2
#define KEY_LEFT 4
#define KEY_RIGHT 8
#define KEY_A 16
#define KEY_B 32
#define KEY_START 64
#define KEY_SELECT 128
#define TICKS (*(volatile uint32_t *)0x40000004)
#define RANDOM (*(volatile uint32_t *)0x40000008)
#define LEDS (*(volatile uint32_t *)0x40000010)
/* The loudspeaker's half period in ticks (0 = silent); a tick is a
 * microsecond at the workspace's nominal speed. */
#define TONE (*(volatile uint32_t *)0x40000014)

/* Read the keyboard without waiting: the next typed byte, or -1. */
static inline int gq_getc(void)
{
  unsigned char c;
  return read(0, &c, 1) == 1 ? c : -1;
}

/* Make reading the console not wait and stop echoing what is typed; give
 * it back with gq_input_end. */
struct gq_input
{
  int flags;
  struct termios tio;
  bool tty;
};

static inline struct gq_input gq_input_begin(void)
{
  struct gq_input in;
  in.flags = fcntl(0, F_GETFL);
  fcntl(0, F_SETFL, in.flags | O_NONBLOCK);
  in.tty = tcgetattr(0, &in.tio) == 0;
  if (in.tty)
    {
      struct termios raw = in.tio;
      raw.c_lflag &= ~ECHO;
      tcsetattr(0, TCSANOW, &raw);
    }
  return in;
}

static inline void gq_input_end(struct gq_input in)
{
  if (in.tty) tcsetattr(0, TCSANOW, &in.tio);
  fcntl(0, F_SETFL, in.flags);
}

/* A note's half period in ticks for a frequency in Hz. */
static inline uint32_t gq_half_period(uint32_t hz)
{
  return hz ? 500000u / hz : 0;
}

#endif
