/****************************************************************************
 * riscv-os/nuttx/chip/gq_head.S
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Licensed to the Apache Software Foundation (ASF) under one or more
 * contributor license agreements.  See the NOTICE file distributed with
 * this work for additional information regarding copyright ownership.  The
 * ASF licenses this file to you under the Apache License, Version 2.0 (the
 * "License"); you may not use this file except in compliance with the
 * License.  You may obtain a copy of the License at
 *
 *   http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS, WITHOUT
 * WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.  See the
 * License for the specific language governing permissions and limitations
 * under the License.
 *
 ****************************************************************************/

/* Derived from arch/risc-v/src/qemu-rv/qemu_rv_head.S (Apache NuttX): one
 * hart, which starts here at address 0 out of reset. */

#include <nuttx/config.h>

#include <arch/arch.h>
#include <arch/irq.h>

#include "chip.h"
#include "riscv_internal.h"
#include "riscv_macros.S"

  .section .text.start
  .global __start

__start:
  /* The idle thread's stack, above .bss. */

  li   a0, 0
  riscv_set_inital_sp GQ_IDLESTACK_BASE, SMP_STACK_SIZE, a0

  /* No interrupt until NuttX asks for one; traps go to the common
   * vector. */

  csrw CSR_IE, zero
  la   t0, __trap_vec
  csrw CSR_TVEC, t0

  jal  x1, gq_start

  .global _init
  .global _fini

_init:
_fini:
  ret
