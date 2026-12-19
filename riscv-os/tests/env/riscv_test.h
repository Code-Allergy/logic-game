/* The test environment of the official riscv-tests ISA programs for the
 * `riscv-os` computer (riscv-os/tests/README.md). It follows the standard
 * "p" environment of riscv-tests (env/p/riscv_test.h: machine mode, a trap
 * vector, pass and fail by ECALL), with two differences for this machine:
 *
 * - pass and fail end in two jumps to themselves at fixed addresses, which
 *   the suite runner watches:
 *
 *     address 0: jump to the test
 *     address 4: `fail_trap`, a jump to itself
 *     address 8: `pass_trap`, a jump to itself
 *
 *   On a failure the number of the failing case is in gp (x3), shifted
 *   left by one with bit 0 set, as in the standard environment.
 * - the program is in a ROM: its data is copied to RAM first, as crt0 does.
 *
 * There is no PMP, no S-mode, no satp, no medeleg: the standard
 * environment's set-up of those is left out (on this machine their CSRs do
 * not exist, and touching them is an illegal instruction).
 */
#ifndef RISCV_TEST_H
#define RISCV_TEST_H

#include "encoding.h"

#define RVTEST_RV64U .macro init; .endm
#define RVTEST_RV32U .macro init; .endm
#define RVTEST_RV64M .macro init; RVTEST_ENABLE_MACHINE; .endm
#define RVTEST_RV32M .macro init; RVTEST_ENABLE_MACHINE; .endm
#define RVTEST_RV64S .macro init; RVTEST_ENABLE_MACHINE; .endm
#define RVTEST_RV32S .macro init; RVTEST_ENABLE_MACHINE; .endm

#define RVTEST_ENABLE_MACHINE \
  li a0, MSTATUS_MPP;         \
  csrs mstatus, a0;

#define CHECK_XLEN li a0, 1; slli a0, a0, 31; bltz a0, 1f; RVTEST_PASS; 1:

#define INTERRUPT_HANDLER j other_exception /* No interrupts should occur */

#define RVTEST_CODE_BEGIN                                       \
        .section .text.init, "ax";                              \
        .weak stvec_handler;                                    \
        .weak mtvec_handler;                                    \
        .globl _start;                                          \
_start:                                                         \
        j reset_vector;                                         \
fail_trap:                                                      \
        j fail_trap;                                            \
pass_trap:                                                      \
        j pass_trap;                                            \
        .align 2;                                               \
trap_vector:                                                    \
        /* the ECALL of RVTEST_PASS or RVTEST_FAIL? */          \
        csrr t5, mcause;                                        \
        li t6, CAUSE_MACHINE_ECALL;                             \
        beq t5, t6, report;                                     \
        /* if an mtvec_handler is defined, jump to it */        \
        la t5, mtvec_handler;                                   \
        beqz t5, 1f;                                            \
        jr t5;                                                  \
  1:    csrr t5, mcause;                                        \
        bgez t5, other_exception;                               \
        INTERRUPT_HANDLER;                                      \
  other_exception:                                              \
        ori TESTNUM, TESTNUM, 1337;                             \
        j fail_trap;                                            \
  report:                                                       \
        li t5, 1;                                               \
        beq TESTNUM, t5, pass_trap;                             \
        j fail_trap;                                            \
reset_vector:                                                   \
        li x1, 0; li x2, 0; li x3, 0; li x4, 0; li x5, 0;       \
        li x6, 0; li x7, 0; li x8, 0; li x9, 0; li x10, 0;      \
        li x11, 0; li x12, 0; li x13, 0; li x14, 0; li x15, 0;  \
        li x16, 0; li x17, 0; li x18, 0; li x19, 0; li x20, 0;  \
        li x21, 0; li x22, 0; li x23, 0; li x24, 0; li x25, 0;  \
        li x26, 0; li x27, 0; li x28, 0; li x29, 0; li x30, 0;  \
        li x31, 0;                                              \
        /* copy the data from the ROM to RAM */                 \
        la a0, __data_load;                                     \
        la a1, __data_start;                                    \
        la a2, __data_end;                                      \
  2:    bgeu a1, a2, 3f;                                        \
        lw t0, 0(a0);                                           \
        sw t0, 0(a1);                                           \
        addi a0, a0, 4;                                         \
        addi a1, a1, 4;                                         \
        j 2b;                                                   \
  3:    li a0, 0; li a1, 0; li a2, 0; li t0, 0;                 \
        csrwi mie, 0;                                           \
        li TESTNUM, 0;                                          \
        la t0, trap_vector;                                     \
        csrw mtvec, t0;                                         \
        CHECK_XLEN;                                             \
        csrwi mstatus, 0;                                       \
        init;                                                   \
        la t0, 1f;                                              \
        csrw mepc, t0;                                          \
        csrr a0, mhartid;                                       \
        mret;                                                   \
1:

#define RVTEST_CODE_END unimp

#define RVTEST_PASS                                             \
        fence;                                                  \
        li TESTNUM, 1;                                          \
        li a7, 93;                                              \
        li a0, 0;                                               \
        ecall

#define TESTNUM gp
#define RVTEST_FAIL                                             \
        fence;                                                  \
1:      beqz TESTNUM, 1b;                                       \
        sll TESTNUM, TESTNUM, 1;                                \
        or TESTNUM, TESTNUM, 1;                                 \
        li a7, 93;                                              \
        addi a0, TESTNUM, 0;                                    \
        ecall

#define EXTRA_DATA

#define RVTEST_DATA_BEGIN                                       \
        EXTRA_DATA                                              \
        .pushsection .tohost,"aw",@progbits;                    \
        .align 3; .global tohost; tohost: .dword 0;             \
        .align 3; .global fromhost; fromhost: .dword 0;         \
        .popsection;                                            \
        .align 4; .global begin_signature; begin_signature:

#define RVTEST_DATA_END .align 4; .global end_signature; end_signature:

#endif
