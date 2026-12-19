# The machine timer and software interrupts of the CLINT, and what a trap
# does to mstatus: the riscv-tests have no interrupt tests for a machine
# without S-mode, so these are ours (riscv-os/tests/README.md).
#
# CLINT (riscv-os/model/rv32os.py): msip at 0x5000_0000, mtimecmp at
# 0x5000_4000, mtime at 0x5000_BFF8; mtime counts ticks.

#include "riscv_test.h"
#include "test_macros.h"

#define CLINT 0x50000000

RVTEST_RV32M
RVTEST_CODE_BEGIN

  li s0, CLINT
  li s1, 0x4000           # mtimecmp
  add s1, s1, s0
  li s2, 0xBFF8           # mtime
  add s2, s2, s0

  # mtime counts: two reads, the second larger.
  li TESTNUM, 2
  lw t0, 0(s2)
  lw t1, 0(s2)
  bgeu t0, t1, fail
  lw t0, 4(s2)            # the high half is still 0
  bnez t0, fail

  # The time CSR is mtime.
  li TESTNUM, 3
  lw t0, 0(s2)
  csrr t1, time
  sub t1, t1, t0
  li t2, 1
  bne t1, t2, fail        # one tick later

  # mtimecmp can be written and read back, by halves and by bytes.
  li TESTNUM, 4
  li t0, 0x12345678
  sw t0, 0(s1)
  li t0, 0x9ABCDEF0
  sw t0, 4(s1)
  li t0, 0x55
  sb t0, 1(s1)
  lw t1, 0(s1)
  li t2, 0x12345578
  bne t1, t2, fail
  lw t1, 4(s1)
  li t2, 0x9ABCDEF0
  bne t1, t2, fail

  # With mtimecmp far away, MTIP is clear; with mtimecmp at 0, it is set.
  li TESTNUM, 5
  csrr t0, mip
  andi t0, t0, MIP_MTIP
  bnez t0, fail
  sw zero, 4(s1)
  sw zero, 0(s1)
  csrr t0, mip
  andi t0, t0, MIP_MTIP
  beqz t0, fail

  # Pending but not enabled: nothing happens.
  li TESTNUM, 6
  li t0, MIP_MTIP
  csrw mie, t0            # enabled in mie, but mstatus.MIE is 0
  nop
  nop
  csrwi mie, 0
  csrsi mstatus, MSTATUS_MIE  # MIE set, but nothing in mie
  nop
  nop
  csrci mstatus, MSTATUS_MIE

  # A timer interrupt, 40 ticks from now: count loop iterations until it comes.
  li TESTNUM, 7
  li s3, 0                # the handler sets s3 to mcause
  li t0, -1
  sw t0, 4(s1)            # keep it from firing while mtimecmp is half written
  lw t1, 0(s2)
  addi t1, t1, 40
  sw t1, 0(s1)
  sw zero, 4(s1)
  li t0, MIP_MTIP
  csrw mie, t0
  csrsi mstatus, MSTATUS_MIE
  li s4, 0
1:addi s4, s4, 1
  beqz s3, 1b
  li t0, 0x80000007
  bne s3, t0, fail
  li t0, 5                # it took some loops, not none and not forever
  bltu s4, t0, fail
  li t0, 40
  bgeu s4, t0, fail
  # The handler returned with mret: MIE is back on, MPIE is 1.
  csrr t0, mstatus
  andi t1, t0, MSTATUS_MIE
  beqz t1, fail
  andi t1, t0, MSTATUS_MPIE
  beqz t1, fail
  csrci mstatus, MSTATUS_MIE

  # A software interrupt: write msip, it is taken at once.
  li TESTNUM, 8
  li s3, 0
  li t0, MIP_MSIP
  csrw mie, t0
  csrsi mstatus, MSTATUS_MIE
  li t0, 1
  sw t0, 0(s0)            # msip = 1: taken before the next instruction runs
next_after_msip:
  mv s6, s3               # runs after the handler: s3 is mcause
  li t0, 0x80000003
  bne s6, t0, fail
  la t0, next_after_msip
  bne s7, t0, fail        # mepc: the instruction after the store
  lw t0, 0(s0)
  bnez t0, fail           # the handler cleared msip

  # Software and timer both pending: software first, then timer.
  li TESTNUM, 9
  csrci mstatus, MSTATUS_MIE
  li s5, 0                # the handler shifts each cause into s5
  sw zero, 4(s1)
  sw zero, 0(s1)          # timer pending
  li t0, 1
  sw t0, 0(s0)            # software pending
  li t0, MIP_MSIP | MIP_MTIP
  csrw mie, t0
  csrsi mstatus, MSTATUS_MIE
  nop
  nop
  csrci mstatus, MSTATUS_MIE
  li t0, (3 << 8) | 7
  bne s5, t0, fail

  # WFI does nothing here: the next instruction runs.
  li TESTNUM, 10
  li t0, 0
  wfi
  li t0, 1
  beqz t0, fail

  # The cycle counter counts ticks, instret instructions: a divide is 34
  # ticks and one instruction.
  li TESTNUM, 11
  csrr t0, cycle
  csrr t1, instret
  div t2, t0, t0
  csrr t3, cycle
  csrr t4, instret
  sub t3, t3, t0
  sub t4, t4, t1
  li t5, 36               # csrr instret, div (34), csrr cycle
  bne t3, t5, fail
  li t5, 3
  bne t4, t5, fail

  # mcycle and minstret can be written.
  li TESTNUM, 12
  li t0, 1000
  csrw minstret, t0
  csrr t1, minstret
  bne t1, t0, fail        # the write is done instead of the increment

  csrw mcycleh, t0
  csrr t1, mcycleh
  bne t1, t0, fail
  csrw mcycle, zero
  csrr t1, mcycle
  bnez t1, fail

  RVTEST_PASS

  TEST_PASSFAIL

  .align 2
mtvec_handler:
  csrr t6, mcause
  bgez t6, fail           # only interrupts are expected
  li t5, 0x80000003
  beq t6, t5, software
  li t5, 0x80000007
  beq t6, t5, timer
  j fail
software:
  sw zero, 0(s0)          # clear msip
  j done
timer:
  li t5, -1
  sw t5, 4(s1)            # move mtimecmp far away
done:
  mv s3, t6
  csrr s7, mepc
  andi t5, t6, 31
  slli s5, s5, 8
  or s5, s5, t5
  mret

RVTEST_CODE_END

  .data
RVTEST_DATA_BEGIN
  TEST_DATA
RVTEST_DATA_END
