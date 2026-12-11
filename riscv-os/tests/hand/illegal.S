# Every kind of illegal instruction traps (cause 2, mtval the instruction,
# mepc its address) and legal ones that look close do not
# (riscv-os/tests/README.md). riscv-tests' `illegal` checks only `.word 0`
# on a machine without S-mode.

#include "riscv_test.h"
#include "test_macros.h"

# Run `inst` and expect an illegal-instruction trap.
#define ILLEGAL(n, inst)        \
  li TESTNUM, n;                \
  li s2, 0;                     \
  la s3, 1f;                    \
1:.word inst;                   \
  li t0, 1;                     \
  bne s2, t0, fail;             \
  li t0, inst;                  \
  bne s4, t0, fail;

# Run `code` and expect no trap.
#define LEGAL(n, code...)       \
  li TESTNUM, n;                \
  li s2, 0;                     \
  code;                         \
  bnez s2, fail;

RVTEST_RV32M
RVTEST_CODE_BEGIN

  ILLEGAL(2, 0x00000000)        # all zeros
  ILLEGAL(3, 0xFFFFFFFF)        # all ones
  ILLEGAL(4, 0x00000001)        # a compressed instruction (no C here)
  ILLEGAL(5, 0x00001067)        # jalr with funct3 1
  ILLEGAL(6, 0x00002063)        # branch funct3 2
  ILLEGAL(7, 0x00003063)        # branch funct3 3
  ILLEGAL(8, 0x00003003)        # load funct3 3 (ld)
  ILLEGAL(9, 0x00006003)        # load funct3 6 (lwu)
  ILLEGAL(10, 0x00007003)       # load funct3 7
  ILLEGAL(11, 0x00003023)       # store funct3 3 (sd)
  ILLEGAL(12, 0x02001013)       # slli with funct7 1 (an RV64 shift amount)
  ILLEGAL(13, 0x40001013)       # slli with funct7 0x20
  ILLEGAL(14, 0x80005013)       # srli with funct7 0x40
  ILLEGAL(15, 0x40001033)       # sll with funct7 0x20
  ILLEGAL(16, 0x40002033)       # slt with funct7 0x20
  ILLEGAL(17, 0x08000033)       # add with funct7 4 (Zba/Zbb space)
  ILLEGAL(18, 0x0000200F)       # fence funct3 2
  ILLEGAL(19, 0x00004073)       # system funct3 4
  ILLEGAL(20, 0x10200073)       # sret
  ILLEGAL(21, 0x00200073)       # uret
  ILLEGAL(22, 0x12000073)       # sfence.vma
  ILLEGAL(23, 0x7A0022F3)       # csrr t0, tselect: no such CSR
  ILLEGAL(24, 0x180022F3)       # csrr t0, satp: no S-mode
  ILLEGAL(25, 0x3A0022F3)       # csrr t0, pmpcfg0: no PMP
  ILLEGAL(26, 0xF1401073)       # csrw mhartid, zero: read-only
  ILLEGAL(27, 0xC0001073)       # csrw cycle, zero: read-only
  ILLEGAL(28, 0xC0105073)       # csrrwi x0, time, 0: CSRRW writes even with 0
  ILLEGAL(29, 0x0000007B)       # opcode 0x7B (custom-3)
  ILLEGAL(30, 0x00000053)       # an F instruction (no F here)
  ILLEGAL(31, 0x0000202F)       # an A instruction (no A here)
  ILLEGAL(32, 0x00100074)       # opcode 0x74 (bits 1..0 = 00)
  ILLEGAL(33, 0x00000173)       # ecall with rd = 2

  LEGAL(40, csrr t0, mhartid)
  LEGAL(41, csrrs t0, cycle, x0)
  LEGAL(42, csrrc t0, instret, x0)
  LEGAL(43, csrrsi t0, time, 0)
  LEGAL(44, csrw mstatush, zero)
  LEGAL(45, csrw misa, zero)
  LEGAL(46, csrw mip, zero)
  LEGAL(47, fence.i)
  LEGAL(48, fence rw, rw)
  LEGAL(49, wfi)
  LEGAL(50, srai t0, t0, 31)
  LEGAL(51, sub t0, t0, t0; sra t0, t0, t0)
  LEGAL(52, mulhsu t0, t0, t0; remu t0, t0, t0)

  # misa and the ID registers read as they should; misa ignores writes.
  li TESTNUM, 60
  csrr t0, misa
  li t1, 0x40001100
  bne t0, t1, fail
  csrr t0, mvendorid
  bnez t0, fail
  csrr t0, mconfigptr
  bnez t0, fail
  # mstatus keeps only MIE and MPIE, and MPP reads as machine mode.
  li TESTNUM, 61
  li t0, -1
  csrw mstatus, t0
  csrr t1, mstatus
  li t2, MSTATUS_MIE | MSTATUS_MPIE | MSTATUS_MPP
  bne t1, t2, fail
  csrw mstatus, zero
  csrr t1, mstatus
  li t2, MSTATUS_MPP
  bne t1, t2, fail
  # mtvec and mepc keep word addresses; mie its three bits.
  li TESTNUM, 62
  csrr s5, mtvec
  li t0, -1
  csrw mie, t0
  csrr t1, mie
  li t2, MIP_MSIP | MIP_MTIP | MIP_MEIP
  bne t1, t2, fail
  csrw mie, zero
  csrw mepc, t0
  csrr t1, mepc
  li t2, -4
  bne t1, t2, fail
  li t0, 0x123457
  csrw mtvec, t0
  csrr t1, mtvec
  csrw mtvec, s5
  li t2, 0x123454
  bne t1, t2, fail

  RVTEST_PASS

  TEST_PASSFAIL

  .align 2
mtvec_handler:
  # Count the trap, check it, and go on after the trapping instruction.
  addi s2, s2, 1
  csrr t5, mcause
  li t6, CAUSE_ILLEGAL_INSTRUCTION
  bne t5, t6, fail
  csrr t5, mepc
  bne t5, s3, fail
  csrr s4, mtval
  addi t5, t5, 4
  csrw mepc, t5
  mret

RVTEST_CODE_END

  .data
RVTEST_DATA_BEGIN
  TEST_DATA
RVTEST_DATA_END
