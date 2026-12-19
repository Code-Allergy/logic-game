/* arch: rv32im
 * A test of the M extension from C, with the edge cases the specification
 * names: division by zero (the quotient is all ones, the remainder the
 * dividend), the signed overflow -2^31 / -1, the high halves of products
 * with every mix of signs, and the way the CPU is held while the unit
 * works. The expected values are written out by hand, not computed.
 *
 * Each check prints '.' on the console port; a failure prints its number
 * and stops. The stored test of the root circuit compares the console
 * bytes, the LEDs and the tick count with the reference model. */
#include "gq.h"

enum { MUL, MULH, MULHSU, MULHU, DIV, DIVU, REM, REMU };

/* One instruction each, with the operands in registers so that the
 * compiler cannot fold them. */
static uint32_t op(int which, uint32_t a, uint32_t b) {
  uint32_t r;
  switch (which) {
    case MUL: __asm__ volatile("mul %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case MULH: __asm__ volatile("mulh %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case MULHSU: __asm__ volatile("mulhsu %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case MULHU: __asm__ volatile("mulhu %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case DIV: __asm__ volatile("div %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case DIVU: __asm__ volatile("divu %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    case REM: __asm__ volatile("rem %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
    default: __asm__ volatile("remu %0, %1, %2" : "=r"(r) : "r"(a), "r"(b)); break;
  }
  return r;
}

typedef struct {
  uint8_t which;
  uint32_t a, b, want;
} Case;

#define MIN 0x80000000u
#define MAX 0x7FFFFFFFu
#define ALL 0xFFFFFFFFu

static const Case cases[] = {
  /* MUL: the low word, whatever the signs */
  {MUL, 7, 3, 21}, {MUL, (uint32_t)-7, 3, (uint32_t)-21}, {MUL, ALL, ALL, 1}, {MUL, MIN, 2, 0},
  {MUL, 0x10000, 0x10000, 0}, {MUL, 0x12345678, 0x9ABCDEF0, 0x242D2080}, {MUL, 0, ALL, 0},
  /* MULH: signed x signed */
  {MULH, MIN, MIN, 0x40000000}, {MULH, ALL, ALL, 0}, {MULH, ALL, 1, ALL}, {MULH, MAX, MAX, 0x3FFFFFFF},
  {MULH, MIN, MAX, 0xC0000000}, {MULH, 3, 5, 0}, {MULH, (uint32_t)-3, 5, ALL},
  /* MULHSU: signed x unsigned */
  {MULHSU, ALL, ALL, ALL}, {MULHSU, MIN, MIN, 0xC0000000}, {MULHSU, 5, ALL, 4}, {MULHSU, 0, ALL, 0},
  {MULHSU, MAX, ALL, 0x7FFFFFFE},
  /* MULHU: unsigned x unsigned */
  {MULHU, ALL, ALL, 0xFFFFFFFE}, {MULHU, MIN, 2, 1}, {MULHU, MIN, MIN, 0x40000000}, {MULHU, 3, 5, 0},
  /* DIV: truncates toward zero */
  {DIV, 7, 2, 3}, {DIV, (uint32_t)-7, 2, (uint32_t)-3}, {DIV, 7, (uint32_t)-2, (uint32_t)-3}, {DIV, (uint32_t)-7, (uint32_t)-2, 3},
  {DIV, 0, 5, 0}, {DIV, MIN, 1, MIN}, {DIV, MAX, ALL, 0x80000001},
  /* DIV by zero: all ones; overflow: the dividend */
  {DIV, 5, 0, ALL}, {DIV, (uint32_t)-5, 0, ALL}, {DIV, 0, 0, ALL}, {DIV, MIN, 0, ALL}, {DIV, MIN, ALL, MIN},
  /* DIVU */
  {DIVU, 7, 2, 3}, {DIVU, ALL, 2, MAX}, {DIVU, MIN, ALL, 0}, {DIVU, ALL, ALL, 1}, {DIVU, 5, 0, ALL},
  {DIVU, 0, 0, ALL}, {DIVU, ALL, 1, ALL},
  /* REM: the sign of the dividend */
  {REM, 7, 2, 1}, {REM, (uint32_t)-7, 2, (uint32_t)-1}, {REM, 7, (uint32_t)-2, 1}, {REM, (uint32_t)-7, (uint32_t)-2, (uint32_t)-1},
  {REM, 0, 5, 0}, {REM, MAX, ALL, 0}, {REM, 6, 3, 0},
  /* REM by zero: the dividend; overflow: 0 */
  {REM, 5, 0, 5}, {REM, (uint32_t)-5, 0, (uint32_t)-5}, {REM, MIN, 0, MIN}, {REM, 0, 0, 0}, {REM, MIN, ALL, 0},
  /* REMU */
  {REMU, 7, 2, 1}, {REMU, ALL, 16, 15}, {REMU, MIN, ALL, MIN}, {REMU, 5, 0, 5}, {REMU, ALL, 0, ALL},
  {REMU, ALL, ALL, 0},
};

static void check(int number, int ok) {
  if (ok) {
    CONSOLE = '.';
    return;
  }
  CONSOLE = 'F';
  CONSOLE = '0' + number / 10;
  CONSOLE = '0' + number % 10;
  CONSOLE = '\n';
  LEDS = 0xBAD00000 | number;
  __asm__("ebreak");
}

int main(void) {
  int n = 0;
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    const Case *c = &cases[i];
    n++;
    check(n, op(c->which, c->a, c->b) == c->want);
  }

  /* The destination may be one of the sources, or x0 (nothing is written,
   * but the CPU is held all the same), and instructions may follow one
   * another straight away. */
  uint32_t x = 6, y = 7, z, w;
  __asm__ volatile("mul %0, %0, %1" : "+r"(x) : "r"(y));
  check(++n, x == 42);
  __asm__ volatile("divu %0, %1, %0" : "+r"(y) : "r"(x));
  check(++n, y == 6);
  __asm__ volatile(
      "mul zero, %2, %2\n"
      "mul %0, %2, %2\n"
      "rem %1, %0, %3\n"
      : "=&r"(z), "=&r"(w) : "r"(x), "r"(y));
  check(++n, z == 1764 && w == 1764 % 6);

  /* A branch and a load right after a multiply see its result. */
  volatile uint32_t slot = 0;
  uint32_t t;
  __asm__ volatile(
      "mul %0, %1, %1\n"
      "beq %0, %2, 1f\n"
      "li %0, 0\n"
      "1: sw %0, 0(%3)\n"
      : "=&r"(t) : "r"(x), "r"(1764u), "r"(&slot) : "memory");
  check(++n, slot == 1764);

  /* The ticks a multiply or divide takes: 34, the same for any operands.
   * Two reads of TICKS with nothing but the instruction between them are
   * 35 apart: the second load, and the 34. */
  uint32_t t0, t1, t2, t3;
  __asm__ volatile(
      "lw %0, 0(%3)\n"
      "mul %2, %4, %5\n"
      "lw %1, 0(%3)\n"
      : "=&r"(t0), "=&r"(t1), "=&r"(z) : "r"(&TICKS), "r"(x), "r"(y) : "memory");
  __asm__ volatile(
      "lw %0, 0(%3)\n"
      "div %2, %4, %5\n"
      "lw %1, 0(%3)\n"
      : "=&r"(t2), "=&r"(t3), "=&r"(w) : "r"(&TICKS), "r"(MIN), "r"(ALL) : "memory");
  check(++n, t1 - t0 == 35 && t3 - t2 == 35 && w == MIN);

  LEDS = 0x600D0000 | n;
  console_puts("ok\n");
  return 0;
}
