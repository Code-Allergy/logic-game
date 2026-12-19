/* Text on the terminal, the same text on the console port, a number on
 * the LEDs. The simplest program there is. */
#include "gq.h"

int main(void) {
  term_clear();
  term_puts("Hello from RISC-V!\n\n");
  term_puts("This text was printed by a C\nprogram running on a CPU made\nof logic gates.\n\n");
  uint32_t sum = 0;
  for (uint32_t i = 1; i <= 10; i++) sum += i * i;
  term_puts("1 + 4 + 9 + ... + 100 = ");
  term_number(sum);
  term_puts("\n\nTICKS = ");
  term_number(TICKS);
  console_puts("Hello from RISC-V!\n");
  LEDS = sum;
  return 0;
}
