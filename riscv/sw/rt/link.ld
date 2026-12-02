/* The memory of the `riscv` computer (riscv/README.md, "Memory map").
 * Code stays in the ROM. Everything a program reads or writes as data
 * (constants too) lives in RAM: crt0 copies it there from the ROM at
 * start, because reading data out of the ROM costs an extra tick. */
MEMORY {
  ROM (rx) : ORIGIN = 0x00000000, LENGTH = 64K
  RAM (rw) : ORIGIN = 0x10000000, LENGTH = 64K
}
ENTRY(_start)
SECTIONS {
  .text : { KEEP(*(.text.start)) *(.text .text.*) . = ALIGN(4); } > ROM
  .data : {
    __data_start = .;
    *(.rodata .rodata.* .srodata .srodata.*)
    *(.data .data.* .sdata .sdata.*)
    . = ALIGN(4);
    __data_end = .;
  } > RAM AT > ROM
  __data_load = LOADADDR(.data);
  .bss (NOLOAD) : {
    __bss_start = .;
    *(.bss .bss.* .sbss .sbss.* COMMON)
    . = ALIGN(4);
    __bss_end = .;
  } > RAM
  __stack_top = ORIGIN(RAM) + LENGTH(RAM);
  /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) *(.comment) *(.note.*) *(.riscv.attributes) }
}
