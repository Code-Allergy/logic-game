/****************************************************************************
 * riscv-os/nuttx/chip/gq_timerisr.c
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

/* Derived from arch/risc-v/src/qemu-rv/qemu_rv_timerisr.c (Apache NuttX). */

#include <nuttx/config.h>
#include <nuttx/arch.h>
#include <nuttx/timers/arch_alarm.h>

#include <assert.h>

#include "riscv_internal.h"
#include "riscv_mtimer.h"
#include "chip.h"

void up_timer_initialize(void)
{
  struct oneshot_lowerhalf_s *lower = riscv_mtimer_initialize(
    GQ_CLINT_MTIME, GQ_CLINT_MTIMECMP, RISCV_IRQ_TIMER,
    CONFIG_GQ_MTIME_FREQ);

  DEBUGASSERT(lower);
  up_alarm_set_lowerhalf(lower);
}
