# irq: 300:1,420:0
# The external interrupt: the line is driven from outside (the root input
# `external_irq`; the first line above says when, for the model and the
# workspace's stored test). The program enables it and counts until it
# comes; the handler turns MEIE off, since the line stays high a while.
# Not run by the suite runner, which cannot drive the line.

#include "riscv_test.h"
#include "test_macros.h"

RVTEST_RV32M
RVTEST_CODE_BEGIN

  li TESTNUM, 2
  li s3, 0
  li t0, MIP_MEIP
  csrw mie, t0
  csrsi mstatus, MSTATUS_MIE
  li s4, 0
1:addi s4, s4, 1
  beqz s3, 1b
  li t0, 0x8000000B
  bne s3, t0, fail
  li t0, 50                 # the line rises at tick 300: well after the loop began
  bltu s4, t0, fail

  # MEIP shows in mip while the line is high, and goes when it falls.
  li TESTNUM, 3
  csrr t0, mip
  li t1, MIP_MEIP
  and t0, t0, t1
  beqz t0, fail
2:csrr t0, mip
  and t0, t0, t1
  bnez t0, 2b

  RVTEST_PASS

  TEST_PASSFAIL

  .align 2
mtvec_handler:
  csrr s3, mcause
  li t5, MIP_MEIP
  csrc mie, t5
  mret

RVTEST_CODE_END

  .data
RVTEST_DATA_BEGIN
  TEST_DATA
RVTEST_DATA_END
