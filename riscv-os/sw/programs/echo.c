/* A line editor on the terminal, driven by the UART's interrupt: typed
 * keys come in through the trap handler, the main loop echoes them, and
 * Enter answers with the line. Backspace (DEL) rubs out.
 *
 * The handler moves bytes from the UART into a ring until the ring is
 * full; then it turns the receive interrupt off and leaves the rest in the
 * UART (the terminal's queue holds 4 KiB) until the main loop has made
 * room, so a long paste loses nothing and no byte is read twice. */
#include "gq.h"
#include "os.h"

#define RING 64
static volatile uint8_t ring[RING];
static volatile uint32_t ring_in, ring_out;
static volatile uint32_t interrupts;

/* The compiler keeps the accesses on either side where they are. */
#define BARRIER() __asm__ volatile("" ::: "memory")

__attribute__((interrupt("machine"))) static void on_trap(void) {
  uint32_t cause = csr_read(mcause);
  if (cause == CAUSE_EXTERNAL) {
    interrupts++;
    while (UART_LSR & LSR_DATA) {
      if (ring_in - ring_out == RING) {
        /* Full: no interrupt until the main loop takes some. */
        UART_IER = 0;
        return;
      }
      /* The byte first, then the count that says it is there. */
      uint32_t in = ring_in;
      ring[in % RING] = UART_RBR;
      BARRIER();
      ring_in = in + 1;
    }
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
      /* The byte first, then the count that gives its slot back: an
       * interrupt between them must not refill the slot unread. */
      uint32_t out = ring_out;
      char c = (char)ring[out % RING];
      BARRIER();
      ring_out = out + 1;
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
    /* The ring has room again: bytes left in the UART come in. */
    UART_IER = 1;
  }
}
