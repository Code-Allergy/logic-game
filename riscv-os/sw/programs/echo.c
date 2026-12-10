/* A line editor on the terminal, driven by the UART's interrupt: typed
 * keys come in through the trap handler, the main loop echoes them, and
 * Enter answers with the line. Backspace (DEL) rubs out. */
#include "gq.h"
#include "os.h"

#define RING 64
static volatile uint8_t ring[RING];
static volatile uint32_t ring_in, ring_out;
static volatile uint32_t interrupts;

__attribute__((interrupt("machine"))) static void on_trap(void) {
  uint32_t cause = csr_read(mcause);
  if (cause == CAUSE_EXTERNAL) {
    interrupts++;
    while (UART_LSR & LSR_DATA) ring[ring_in++ % RING] = UART_RBR;
    return;
  }
  /* Nothing else is expected: show the cause and stop. */
  LEDS = cause;
  for (;;) {
  }
}

static void put_number(uint32_t n) {
  char digits[10];
  int k = 0;
  do {
    digits[k++] = (char)('0' + n % 10);
    n /= 10;
  } while (n);
  while (k) uart_putc(digits[--k]);
}

int main(void) {
  char line[64];
  uint32_t len = 0;
  csr_write(mtvec, (uint32_t)on_trap);
  UART_IER = 1;
  csr_set(mie, MIE_MEIE);
  interrupts_on();
  uart_puts("riscv-os echo\r\n> ");
  for (;;) {
    __asm__ volatile("wfi");
    while (ring_out != ring_in) {
      char c = (char)ring[ring_out++ % RING];
      if (c == '\r') {
        uart_puts("\r\nyou typed: ");
        for (uint32_t k = 0; k < len; k++) uart_putc(line[k]);
        uart_puts(" (");
        put_number(len);
        uart_puts(" chars, ");
        put_number(interrupts);
        uart_puts(" interrupts)\r\n> ");
        len = 0;
      } else if (c == 0x7F || c == '\b') {
        if (len) {
          len--;
          uart_puts("\b \b");
        }
      } else if (c >= ' ' && len < sizeof line) {
        line[len++] = c;
        uart_putc(c);
      }
    }
  }
}
