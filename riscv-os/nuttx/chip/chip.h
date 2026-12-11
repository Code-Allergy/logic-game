/****************************************************************************
 * riscv-os/nuttx/chip/chip.h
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

#ifndef __ARCH_RISCV_SRC_GQ_CHIP_H
#define __ARCH_RISCV_SRC_GQ_CHIP_H

#include <arch/chip/chip.h>

#include "riscv_internal.h"
#include "riscv_common_memorymap.h"

/* The CLINT (SiFive's layout). */

#define GQ_CLINT_BASE      0x50000000
#define GQ_CLINT_MSIP      (GQ_CLINT_BASE + 0x0000)
#define GQ_CLINT_MTIMECMP  (GQ_CLINT_BASE + 0x4000)
#define GQ_CLINT_MTIME     (GQ_CLINT_BASE + 0xbff8)

/* The idle thread's stack starts at the end of .bss. */

#ifndef __ASSEMBLY__
#  define GQ_IDLESTACK_BASE  (uintptr_t)_ebss
#else
#  define GQ_IDLESTACK_BASE  _ebss
#endif

#endif /* __ARCH_RISCV_SRC_GQ_CHIP_H */
