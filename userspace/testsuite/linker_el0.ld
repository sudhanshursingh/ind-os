ENTRY(indus_el0_start)

SECTIONS
{
    . = 0x00400000;

    .text : ALIGN(4) {
        KEEP(*(.text.start))
        *(.text .text.*)
        . = ALIGN(16);
        *(.rodata .rodata.*)
    }

    . = ALIGN(4096);
    __el0_data_start = .;
    .data : ALIGN(16) {
        *(.data .data.*)
    }

    .bss : ALIGN(16) {
        *(.bss .bss.*)
        *(COMMON)
    }

    /DISCARD/ : {
        *(.comment)
        *(.note.*)
        *(.eh_frame*)
    }
}
