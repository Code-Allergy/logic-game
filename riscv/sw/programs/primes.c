/* arch: rv32im
 * Multiply and divide in hardware (the M extension): the primes below 100
 * by trial division, the digits of 355/113 (a close fraction of pi) by
 * long division, and a 64-bit product from MUL and MULHU. Everything is
 * also on the console port, one line per result.
 */
#include "gq.h"

static int is_prime(uint32_t n) {
  if (n < 2) return 0;
  for (uint32_t d = 2; d * d <= n; d++)
    if (n % d == 0) return 0;
  return 1;
}

static void both(char c) {
  term_putc(c);
  CONSOLE = c;
}

static void both_number(uint32_t value) {
  char digits[10];
  int n = 0;
  do {
    digits[n++] = '0' + value % 10;
    value /= 10;
  } while (value);
  while (n) both(digits[--n]);
}

static void both_hex(uint32_t value) {
  for (int shift = 28; shift >= 0; shift -= 4) both("0123456789ABCDEF"[value >> shift & 15]);
}

static void both_puts(const char *s) {
  while (*s) both(*s++);
}

int main(void) {
  term_clear();
  both_puts("PRIMES BELOW 100\n");
  uint32_t count = 0;
  for (uint32_t n = 2; n < 100; n++) {
    if (!is_prime(n)) continue;
    both_number(n);
    both(' ');
    count++;
  }
  both_puts("\n= ");
  both_number(count);
  both_puts(" PRIMES\n\n355/113 = 3.");
  uint32_t remainder = 355 % 113;
  for (int i = 0; i < 20; i++) {
    remainder *= 10;
    both_number(remainder / 113);
    remainder %= 113;
  }
  both_puts("\n\n");
  volatile uint32_t a = 123456789, b = 987654321;
  uint64_t product = (uint64_t)a * b;
  both_puts("123456789 * 987654321\n= 0x");
  both_hex((uint32_t)(product >> 32));
  both_hex((uint32_t)product);
  both('\n');
  LEDS = count;
  return 0;
}
