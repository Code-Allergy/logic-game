/* A test of the machine from C: every kind of load and store, the
 * compiler's multiply and divide helpers, data copied from the ROM, the
 * devices. Each check prints '.' on the console port, a failure prints
 * its number and stops. The stored test of the root circuit compares the
 * console bytes, the LEDs and the tick count with the reference model. */
#include "gq.h"

static volatile uint32_t word = 0x80C0E0F1;
static volatile int16_t halves[2];
static volatile uint8_t bytes[8];
static const char greeting[] = "ok\n";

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

static uint32_t fib(uint32_t n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

int main(void) {
  volatile uint8_t *p = (volatile uint8_t *)&word;
  volatile int8_t *s = (volatile int8_t *)&word;
  check(1, p[0] == 0xF1 && p[1] == 0xE0 && p[2] == 0xC0 && p[3] == 0x80);
  check(2, s[0] == -15 && s[3] == -128);
  check(3, *(volatile uint16_t *)(p + 2) == 0x80C0 && *(volatile int16_t *)p == -7951);
  p[1] = 0x12;
  check(4, word == 0x80C012F1);
  halves[1] = -2;
  halves[0] = 0x1234;
  check(5, *(volatile uint32_t *)halves == 0xFFFE1234);
  for (int i = 0; i < 8; i++) bytes[i] = i * 31;
  uint32_t sum = 0;
  for (int i = 0; i < 8; i++) sum += bytes[i];
  check(6, sum == 31 * 28);
  volatile uint32_t a = 123456, b = 789;
  check(7, a * b == 97406784u && a / b == 156 && a % b == 372);
  volatile int32_t c = -1000, d = 7;
  check(8, c / d == -142 && c % d == -6 && c * d == -7000);
  check(9, (c >> 3) == -125 && ((uint32_t)c >> 28) == 15 && (d << 29) == (int32_t)0xE0000000);
  check(10, fib(12) == 144);
  check(11, c < d && (uint32_t)c > (uint32_t)d);
  uint32_t t0 = TICKS;
  uint32_t t1 = TICKS;
  check(12, t1 > t0 && t1 - t0 < 16);
  uint32_t r0 = RANDOM;
  check(13, RANDOM != r0);
  check(14, KEYS == 0);
  pixel(3, 2, RED);
  TERMINAL[5] = 'A';
  console_puts(greeting);
  LEDS = 0x600D;
  return 0;
}
