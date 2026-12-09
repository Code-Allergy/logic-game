/* The `riscv` computer, as C sees it (riscv/README.md).
 *
 * Everything here is either a memory-mapped register or a small helper
 * in gq.c. There is no operating system and no C library beyond libc.c:
 * `main` is called once, and returning from it stops the machine.
 */
#ifndef GQ_H
#define GQ_H

#include <stdint.h>

/* ── Screen: 128 x 128 pixels, one byte each, write only ─────────────── */
#define SCREEN_W 128
#define SCREEN_H 128
#define SCREEN ((volatile uint8_t *)0x20000000)
/* A colour is RRRGGGBB: r and g 0..7, b 0..3. Colour 0 is the unlit screen. */
#define RGB(r, g, b) ((uint8_t)((r) << 5 | (g) << 2 | (b)))
enum {
  BLACK = 0, WHITE = 0xFF, RED = 0xE0, GREEN = 0x1C, BLUE = 0x03, YELLOW = 0xFC,
  CYAN = 0x1F, MAGENTA = 0xE3, ORANGE = 0xF0, GREY = 0x92, DARK = 0x49,
};

static inline void pixel(int x, int y, uint8_t colour) { SCREEN[y * SCREEN_W + x] = colour; }
void rect(int x, int y, int w, int h, uint8_t colour); /* filled */
void clear(uint8_t colour);
/* Digits and capital letters in a 3 x 5 font, 4 pixels apart. */
void draw_char(int x, int y, char c, uint8_t colour);
void draw_text(int x, int y, const char *s, uint8_t colour);
void draw_number(int x, int y, uint32_t value, int digits, uint8_t colour);

/* ── Terminal: 32 x 16 characters (ASCII; +0x80 for inverse video) ───── */
#define TERM_W 32
#define TERM_H 16
#define TERMINAL ((volatile uint8_t *)0x30000000)
void term_clear(void);
void term_at(int column, int row);
void term_putc(char c); /* '\n' starts a new line; the page wraps to the top */
void term_puts(const char *s);
void term_number(uint32_t value);
void term_hex(uint32_t value);

/* ── Keys, time, chance ──────────────────────────────────────────────── */
#define KEYS (*(volatile uint32_t *)0x40000000)
enum {
  KEY_UP = 1, KEY_DOWN = 2, KEY_LEFT = 4, KEY_RIGHT = 8,
  KEY_A = 16, KEY_B = 32, KEY_START = 64, KEY_SELECT = 128,
};
/* Ticks since power-on: one per instruction, 1 000 000 a second at the
 * machine's nominal speed. */
#define TICKS (*(volatile uint32_t *)0x40000004)
#define TICKS_PER_SECOND 1000000u
#define MS(n) ((n) * (TICKS_PER_SECOND / 1000u))
/* Wait until TICKS reaches *deadline, then move the deadline `period`
 * on: call it once per frame for a steady frame rate. */
void wait_frame(uint32_t *deadline, uint32_t period);
void sleep_ms(uint32_t ms);
/* A new 32-bit number every tick. */
#define RANDOM (*(volatile uint32_t *)0x40000008)
static inline uint32_t random_below(uint32_t n) { return RANDOM % n; }

/* ── Speaker ─────────────────────────────────────────────────────────────
 * One loudspeaker, declared at the CPU's 1 MHz, so a tick is a microsecond
 * of sound whatever the transport shows. TONE takes the half period of a
 * square wave in ticks (0: no tone); while there is none the speaker plays
 * SAMPLE, an 8-bit level, so a program can also play samples of its own
 * at whatever rate it keeps. Both are write only. */
#define TONE (*(volatile uint32_t *)0x40000014)
#define SAMPLE (*(volatile uint32_t *)0x40000018)
/* Start a square wave of `hz` (about 7.6 Hz to 500 kHz) and go on; 0 is
 * silence. The pitch is the nearest a whole half period gives: within
 * 0.2% from 100 Hz to 2 kHz, 0.25% to 2.5 kHz. */
void tone_on(uint32_t hz);
void silence(void);
/* Play `hz` for `ms` milliseconds, then silence (`hz` 0 is a rest). */
void tone(uint32_t hz, uint32_t ms);
/* Set the level the speaker plays when there is no tone (0..255). */
static inline void sample_out(uint8_t level) { SAMPLE = level; }

/* ── Test bench outputs ──────────────────────────────────────────────── */
#define CONSOLE (*(volatile uint8_t *)0x4000000C) /* a byte to the root's `console` */
#define LEDS (*(volatile uint32_t *)0x40000010)   /* a number shown on the root */
void console_puts(const char *s);

#endif
