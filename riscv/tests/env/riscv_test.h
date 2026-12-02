/* The test environment of the official riscv-tests ISA programs for the
 * `riscv` computer (riscv/tests/README.md). The programs include this
 * file and test_macros.h; this one says how a test starts and how it
 * reports. There is no privileged mode here, so:
 *
 *   address 0: jump to the test
 *   address 4: `fail_trap`, a jump to itself
 *   address 8: `pass_trap`, a jump to itself
 *
 * The suite runner watches the PC: staying at 8 is a pass. On a failure
 * the number of the failing case is in gp (x3).
 */
#ifndef RISCV_TEST_H
#define RISCV_TEST_H

#define RVTEST_RV32U
#define RVTEST_RV64U
#define TESTNUM gp

/* Start: copy the test's data from the ROM to RAM, as crt0 does. */
#define RVTEST_CODE_BEGIN            \
  .section .text.start, "ax";        \
  .globl _start;                     \
_start:                              \
  j 1f;                              \
fail_trap:                           \
  j fail_trap;                       \
pass_trap:                           \
  j pass_trap;                       \
1:la sp, __stack_top;                \
  la a0, __data_load;                \
  la a1, __data_start;               \
  la a2, __data_end;                 \
2:bgeu a1, a2, 3f;                   \
  lw t0, 0(a0);                      \
  sw t0, 0(a1);                      \
  addi a0, a0, 4;                    \
  addi a1, a1, 4;                    \
  j 2b;                              \
3:li a0, 0;                          \
  li a1, 0;                          \
  li a2, 0;                          \
  li t0, 0;                          \
  li gp, 0;

#define RVTEST_CODE_END
#define RVTEST_PASS j pass_trap
#define RVTEST_FAIL j fail_trap
#define RVTEST_DATA_BEGIN
#define RVTEST_DATA_END

#endif
