/* The ISA tests on the `riscv-os` computer: code in the ROM from address
 * 0 (the environment's fixed pass and fail addresses first), data copied to
 * RAM by the environment at start. As riscv/sw/rt/link.ld, plus the
 * sections the riscv-tests use. */
MEMORY {
  ROM (rx) : ORIGIN = 0x00000000, LENGTH = 64K
  RAM (rw) : ORIGIN = 0x10000000, LENGTH = 64K
}
ENTRY(_start)
SECTIONS {
  .text : { KEEP(*(.text.init)) *(.text .text.*) . = ALIGN(4); } > ROM
  .data : {
    __data_start = .;
    *(.rodata .rodata.* .srodata .srodata.*)
    *(.tohost)
    *(.data .data.* .sdata .sdata.*)
    . = ALIGN(4);
    __data_end = .;
  } > RAM AT > ROM
  __data_load = LOADADDR(.data);
  .bss (NOLOAD) : {
    *(.bss .bss.* .sbss .sbss.* COMMON)
  } > RAM
  /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) *(.comment) *(.note.*) *(.riscv.attributes) }
}
