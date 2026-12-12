/****************************************************************************
 * riscv-os/nuttx/chip/gq_irq.c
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

/* Derived from arch/risc-v/src/qemu-rv/qemu_rv_irq.c (Apache NuttX), with
 * no PLIC: three interrupts, each its own bit of mie. */

#include <nuttx/config.h>
#include <nuttx/arch.h>
#include <nuttx/irq.h>

#include <assert.h>

#include "riscv_internal.h"
#include "chip.h"

void up_irqinitialize(void)
{
  up_irq_save();

#if defined(CONFIG_STACK_COLORATION) && CONFIG_ARCH_INTERRUPTSTACK > 15
  riscv_stack_color(g_intstackalloc, CONFIG_ARCH_INTERRUPTSTACK & ~15);
#endif

  riscv_exception_attach();

#ifndef CONFIG_SUPPRESS_INTERRUPTS
  riscv_color_intstack();
  up_irq_enable();
#endif
}

static uintreg_t ie_bit(int irq)
{
  switch (irq)
    {
      case RISCV_IRQ_SOFT:
        return IE_SIE;
      case RISCV_IRQ_TIMER:
        return IE_TIE;
      case RISCV_IRQ_EXT:
        return IE_EIE;
      default:
        PANIC();
    }

  return 0;
}

void up_disable_irq(int irq)
{
  CLEAR_CSR(CSR_IE, ie_bit(irq));
}

void up_enable_irq(int irq)
{
  SET_CSR(CSR_IE, ie_bit(irq));
}

irqstate_t up_irq_enable(void)
{
  return READ_AND_SET_CSR(CSR_STATUS, STATUS_IE);
}
