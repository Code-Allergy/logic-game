/* What riscv-os adds to the riscv computer, for C programs
 * (riscv-os/README.md): the CSRs, the CLINT and the UART. Use with gq.h. */
#ifndef OS_H
#define OS_H

#include <stdint.h>

/* ── CSRs ─────────────────────────────────────────────────────────────── */
#define csr_read(csr) ({ uint32_t v_; __asm__ volatile("csrr %0, " #csr : "=r"(v_)); v_; })
#define csr_write(csr, v) __asm__ volatile("csrw " #csr ", %0" : : "r"((uint32_t)(v)))
#define csr_set(csr, v) __asm__ volatile("csrs " #csr ", %0" : : "r"((uint32_t)(v)))
#define csr_clear(csr, v) __asm__ volatile("csrc " #csr ", %0" : : "r"((uint32_t)(v)))

#define MSTATUS_MIE (1u << 3)
#define MIE_MSIE (1u << 3)
#define MIE_MTIE (1u << 7)
#define MIE_MEIE (1u << 11)
#define CAUSE_INTERRUPT 0x80000000u
#define CAUSE_EXTERNAL (CAUSE_INTERRUPT | 11)
#define CAUSE_TIMER (CAUSE_INTERRUPT | 7)

static inline void interrupts_on(void) { csr_set(mstatus, MSTATUS_MIE); }
static inline void interrupts_off(void) { csr_clear(mstatus, MSTATUS_MIE); }

/* ── CLINT ────────────────────────────────────────────────────────────── */
#define CLINT_MSIP (*(volatile uint32_t *)0x50000000)
#define CLINT_MTIMECMP_LO (*(volatile uint32_t *)0x50004000)
#define CLINT_MTIMECMP_HI (*(volatile uint32_t *)0x50004004)
#define CLINT_MTIME_LO (*(volatile uint32_t *)0x5000BFF8)

/* ── UART (a 16550 as far as a driver needs one) ──────────────────────── */
#define UART ((volatile uint8_t *)0x60000000)
#define UART_RBR UART[0] /* read: the next byte typed; reading takes it */
#define UART_THR UART[0] /* write: a byte out */
#define UART_IER UART[1] /* bit 0: interrupt while a byte is in */
#define UART_IIR UART[2]
#define UART_LCR UART[3]
#define UART_LSR UART[5] /* bit 0: a byte is in; bit 5: room to send */
#define UART_SCR UART[7]
#define LSR_DATA 0x01
#define LSR_THRE 0x20

static inline void uart_putc(char c) {
  while (!(UART_LSR & LSR_THRE)) {
  }
  UART_THR = (uint8_t)c;
}

static inline void uart_puts(const char *s) {
  while (*s) uart_putc(*s++);
}

/* The next byte typed, or -1 if none is waiting. */
static inline int uart_getc(void) { return (UART_LSR & LSR_DATA) ? UART_RBR : -1; }

#endif
