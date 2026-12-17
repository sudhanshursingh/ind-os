//! INDBIN: Ind OS Native Micro-Executable Format & Loader
//! Ratified under INDOS-BIBLE-001 §8.8 and ADR-001.
//!
//! Binary layout:
//! - 80-byte fixed header (IndbinHeader)
//! - Text segment payload
//! - Data segment payload

use crate::fs::crc32::{crc32c, crc32c_update};
use crate::mm::address_space::{
    is_valid_user_address, AddressSpace, USER_SPACE_END, USER_SPACE_START,
};
use crate::mm::frame::MemoryError;
use crate::mm::page_table::{PageTableFlags, PAGE_SIZE_4K};
use crate::mm::slab::SLAB_ALLOCATOR;

pub const INDBIN_MAGIC: [u8; 4] = *b"INDB";
pub const INDBIN_VERSION: u32 = 1;
pub const INDBIN_HEADER_SIZE: usize = 80;
pub const USER_STACK_TOP: usize = 0x0000_7FFF_FFFF_0000;
pub const DEFAULT_USER_STACK_SIZE: usize = 16 * 1024; // 16 KB (4x 4KB user pages)
pub const MAX_USER_STACK_SIZE: usize = 1024 * 1024; // 1 MiB ceiling for stack allocation

/// 80-Byte Fixed Header for INDBIN executables
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndbinHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub entry_point: u64,
    pub text_vaddr: u64,
    pub text_offset: u64,
    pub text_size: u64,
    pub data_vaddr: u64,
    pub data_offset: u64,
    pub data_size: u64,
    pub stack_size: u64,
    pub flags: u32,
    pub checksum: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderError {
    InvalidMagic,
    UnsupportedVersion,
    InvalidHeader,
    ChecksumMismatch { expected: u32, actual: u32 },
    ArithmeticOverflow,
    MisalignedSegment(usize),
    InvalidEntryPoint(usize),
    InvalidStackSize(u64),
    AddressOutOfBounds(usize),
    NullTrapViolation(usize),
    SegmentOverlap,
    ImageTruncated,
    Memory(MemoryError),
}

impl From<MemoryError> for LoaderError {
    fn from(err: MemoryError) -> Self {
        LoaderError::Memory(err)
    }
}

#[inline]
fn align_up_4k_checked(val: usize) -> Result<usize, LoaderError> {
    let rem = val & (PAGE_SIZE_4K - 1);
    if rem == 0 {
        Ok(val)
    } else {
        val.checked_add(PAGE_SIZE_4K - rem)
            .ok_or(LoaderError::ArithmeticOverflow)
    }
}

#[inline]
fn check_user_vaddr(vaddr: usize) -> Result<(), LoaderError> {
    if vaddr < USER_SPACE_START {
        Err(LoaderError::NullTrapViolation(vaddr))
    } else if !is_valid_user_address(vaddr) {
        Err(LoaderError::AddressOutOfBounds(vaddr))
    } else {
        Ok(())
    }
}

/// Computes the canonical CRC32C checksum over an INDBIN byte image with the checksum slot zeroed.
pub fn compute_indbin_checksum(image: &[u8]) -> Result<u32, LoaderError> {
    if image.len() < INDBIN_HEADER_SIZE {
        return Err(LoaderError::ImageTruncated);
    }
    let crc1 = crc32c(&image[..76]);
    let crc2 = crc32c_update(crc1, &[0u8; 4]);
    Ok(crc32c_update(crc2, &image[80..]))
}

/// Validates and parses an INDBIN header from a byte slice.
/// Enforces magic, version, non-zero CRC32C integrity, checked arithmetic,
/// page alignment, entry containment, stack/segment non-overlap, and file bounds.
pub fn parse_header(image: &[u8]) -> Result<IndbinHeader, LoaderError> {
    if image.len() < core::mem::size_of::<IndbinHeader>() || image.len() < INDBIN_HEADER_SIZE {
        return Err(LoaderError::ImageTruncated);
    }

    // SAFETY: We checked that image has at least size_of::<IndbinHeader>() bytes.
    let header = unsafe { core::ptr::read_unaligned(image.as_ptr() as *const IndbinHeader) };

    if header.magic != INDBIN_MAGIC {
        return Err(LoaderError::InvalidMagic);
    }

    if header.version != INDBIN_VERSION {
        return Err(LoaderError::UnsupportedVersion);
    }

    let actual_checksum = compute_indbin_checksum(image)?;
    if header.checksum == 0 || actual_checksum != header.checksum {
        return Err(LoaderError::ChecksumMismatch {
            expected: header.checksum,
            actual: actual_checksum,
        });
    }

    let entry_point = usize::try_from(header.entry_point).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let text_vaddr = usize::try_from(header.text_vaddr).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let text_offset = usize::try_from(header.text_offset).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let text_size = usize::try_from(header.text_size).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let data_vaddr = usize::try_from(header.data_vaddr).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let data_offset = usize::try_from(header.data_offset).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let data_size = usize::try_from(header.data_size).map_err(|_| LoaderError::ArithmeticOverflow)?;
    let req_stack_size = usize::try_from(header.stack_size).map_err(|_| LoaderError::InvalidStackSize(header.stack_size))?;

    if text_size == 0 || text_offset < INDBIN_HEADER_SIZE {
        return Err(LoaderError::InvalidHeader);
    }

    // Validate entry point and text segment bounds
    check_user_vaddr(entry_point)?;
    check_user_vaddr(text_vaddr)?;

    if (text_vaddr & (PAGE_SIZE_4K - 1)) != 0 {
        return Err(LoaderError::MisalignedSegment(text_vaddr));
    }

    let text_end = text_vaddr
        .checked_add(text_size)
        .ok_or(LoaderError::ArithmeticOverflow)?;
    if text_end > USER_SPACE_END {
        return Err(LoaderError::AddressOutOfBounds(text_end));
    }

    let text_map_end = align_up_4k_checked(text_end)?;

    // Check file bounds for text
    let text_file_end = text_offset
        .checked_add(text_size)
        .ok_or(LoaderError::ArithmeticOverflow)?;
    if text_file_end > image.len() {
        return Err(LoaderError::ImageTruncated);
    }

    // Validate entry point lies within text segment and is 4-byte aligned
    if entry_point < text_vaddr || entry_point >= text_end || (entry_point & 0x3) != 0 {
        return Err(LoaderError::InvalidEntryPoint(entry_point));
    }

    // Validate stack size & address window against text segment
    if header.stack_size > MAX_USER_STACK_SIZE as u64 {
        return Err(LoaderError::InvalidStackSize(header.stack_size));
    }
    let stack_size = if req_stack_size > 0 {
        align_up_4k_checked(req_stack_size)?
    } else {
        DEFAULT_USER_STACK_SIZE
    };
    if stack_size > MAX_USER_STACK_SIZE {
        return Err(LoaderError::InvalidStackSize(header.stack_size));
    }
    let stack_bottom = USER_STACK_TOP
        .checked_sub(stack_size)
        .ok_or(LoaderError::ArithmeticOverflow)?;
    if text_vaddr < USER_STACK_TOP && text_map_end > stack_bottom {
        return Err(LoaderError::SegmentOverlap);
    }

    // Validate data segment if present
    if data_size > 0 {
        if data_offset < INDBIN_HEADER_SIZE {
            return Err(LoaderError::InvalidHeader);
        }
        check_user_vaddr(data_vaddr)?;
        if (data_vaddr & (PAGE_SIZE_4K - 1)) != 0 {
            return Err(LoaderError::MisalignedSegment(data_vaddr));
        }
        let data_end = data_vaddr
            .checked_add(data_size)
            .ok_or(LoaderError::ArithmeticOverflow)?;
        if data_end > USER_SPACE_END {
            return Err(LoaderError::AddressOutOfBounds(data_end));
        }
        let data_map_end = align_up_4k_checked(data_end)?;
        let data_file_end = data_offset
            .checked_add(data_size)
            .ok_or(LoaderError::ArithmeticOverflow)?;
        if data_file_end > image.len() {
            return Err(LoaderError::ImageTruncated);
        }

        // Check page-level overlap between text/data and data/stack
        if text_vaddr < data_map_end && text_map_end > data_vaddr {
            return Err(LoaderError::SegmentOverlap);
        }
        if data_vaddr < USER_STACK_TOP && data_map_end > stack_bottom {
            return Err(LoaderError::SegmentOverlap);
        }
    }

    Ok(header)
}

/// Pre-allocation validation of INDBIN binary image structure and bounds.
/// Fails closed if the image header, magic, checksum, segment bounds, or entry point are invalid.
pub fn validate_indbin(image: &[u8]) -> Result<(), LoaderError> {
    parse_header(image).map(|_| ())
}

fn rollback_mapped_pages(address_space: &mut AddressSpace, mapped_vaddrs: &mut alloc::vec::Vec<usize>) {
    while let Some(vaddr) = mapped_vaddrs.pop() {
        let _ = address_space.unmap_user(vaddr);
        let _ = address_space.page_table_mut().prune_empty_tables(vaddr);
    }
}

/// Loads an INDBIN executable image into a per-process address space.
/// Allocates physical frames, copies segments, enforces permissions (INV-MEM-002),
/// and maps the user stack. Rolls back all mapped pages, frames, and pruned page
/// tables atomically if any allocation or mapping fails mid-load.
pub fn load_indbin(
    address_space: &mut AddressSpace,
    image: &[u8],
) -> Result<(usize, usize), LoaderError> {
    let header = parse_header(image)?;
    let mut mapped_vaddrs: alloc::vec::Vec<usize> = alloc::vec::Vec::new();

    // 1. Load Text Segment (USER_CODE permissions: RO, UXN=0, PXN=1)
    let text_size = header.text_size as usize;
    let text_offset = header.text_offset as usize;
    let text_pages = align_up_4k_checked(text_size)? / PAGE_SIZE_4K;
    let mut file_offset = text_offset;
    let text_file_end = text_offset + text_size;
    let mut vaddr = header.text_vaddr as usize;

    for _ in 0..text_pages {
        let phys = {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            match slab.allocate(PAGE_SIZE_4K) {
                Ok(p) => p,
                Err(e) => {
                    drop(slab);
                    rollback_mapped_pages(address_space, &mut mapped_vaddrs);
                    return Err(LoaderError::Memory(e));
                }
            }
        };

        let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);

        // SAFETY: frame_ptr points to a newly allocated 4KB slot.
        unsafe {
            core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
            let bytes_to_copy = core::cmp::min(PAGE_SIZE_4K, text_file_end.saturating_sub(file_offset));
            if bytes_to_copy > 0 {
                core::ptr::copy_nonoverlapping(image.as_ptr().add(file_offset), frame_ptr, bytes_to_copy);
                file_offset += bytes_to_copy;
            }
        }

        if let Err(e) = address_space.map_user(vaddr, phys, PageTableFlags::USER_CODE) {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
            drop(slab);
            rollback_mapped_pages(address_space, &mut mapped_vaddrs);
            return Err(LoaderError::Memory(e));
        }
        mapped_vaddrs.push(vaddr);
        vaddr += PAGE_SIZE_4K;
    }

    // 2. Load Data Segment if present (USER_DATA permissions: RW, UXN=1, PXN=1)
    if header.data_size > 0 {
        let data_size = header.data_size as usize;
        let data_offset = header.data_offset as usize;
        let data_pages = align_up_4k_checked(data_size)? / PAGE_SIZE_4K;
        let mut data_file_offset = data_offset;
        let data_file_end = data_offset + data_size;
        let mut data_vaddr = header.data_vaddr as usize;

        for _ in 0..data_pages {
            let phys = {
                let mut slab = SLAB_ALLOCATOR.lock_irqsave();
                match slab.allocate(PAGE_SIZE_4K) {
                    Ok(p) => p,
                    Err(e) => {
                        drop(slab);
                        rollback_mapped_pages(address_space, &mut mapped_vaddrs);
                        return Err(LoaderError::Memory(e));
                    }
                }
            };

            let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);

            // SAFETY: frame_ptr points to a newly allocated 4KB slot.
            unsafe {
                core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
                let bytes_to_copy = core::cmp::min(
                    PAGE_SIZE_4K,
                    data_file_end.saturating_sub(data_file_offset),
                );
                if bytes_to_copy > 0 {
                    core::ptr::copy_nonoverlapping(image.as_ptr().add(data_file_offset), frame_ptr, bytes_to_copy);
                    data_file_offset += bytes_to_copy;
                }
            }

            if let Err(e) = address_space.map_user(data_vaddr, phys, PageTableFlags::USER_DATA) {
                let mut slab = SLAB_ALLOCATOR.lock_irqsave();
                let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
                drop(slab);
                rollback_mapped_pages(address_space, &mut mapped_vaddrs);
                return Err(LoaderError::Memory(e));
            }
            mapped_vaddrs.push(data_vaddr);
            data_vaddr += PAGE_SIZE_4K;
        }
    }

    // 3. Allocate and map User Stack (anchored at USER_STACK_TOP, growing downwards)
    let stack_size = if header.stack_size > 0 {
        align_up_4k_checked(header.stack_size as usize)?
    } else {
        DEFAULT_USER_STACK_SIZE
    };
    let stack_pages = stack_size / PAGE_SIZE_4K;
    let stack_bottom = USER_STACK_TOP - stack_size;

    for i in 0..stack_pages {
        let page_vaddr = stack_bottom + (i * PAGE_SIZE_4K);
        let phys = {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            match slab.allocate(PAGE_SIZE_4K) {
                Ok(p) => p,
                Err(e) => {
                    drop(slab);
                    rollback_mapped_pages(address_space, &mut mapped_vaddrs);
                    return Err(LoaderError::Memory(e));
                }
            }
        };

        let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
        // SAFETY: frame_ptr points to a newly allocated 4KB slot.
        unsafe {
            core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
        }

        if let Err(e) = address_space.map_user(page_vaddr, phys, PageTableFlags::USER_DATA) {
            let mut slab = SLAB_ALLOCATOR.lock_irqsave();
            let _ = slab.deallocate_checked(phys, PAGE_SIZE_4K);
            drop(slab);
            rollback_mapped_pages(address_space, &mut mapped_vaddrs);
            return Err(LoaderError::Memory(e));
        }
        mapped_vaddrs.push(page_vaddr);
    }

    Ok((header.entry_point as usize, USER_STACK_TOP))
}

/// Helper to build an in-memory INDBIN executable image with a valid CRC32C checksum.
pub fn build_indbin_image(
    entry_point: usize,
    text_vaddr: usize,
    text_payload: &[u8],
    data_vaddr: usize,
    data_payload: &[u8],
    stack_size: usize,
) -> alloc::vec::Vec<u8> {
    use alloc::vec::Vec;
    let header_size = core::mem::size_of::<IndbinHeader>();
    let text_offset = header_size;
    let data_offset = text_offset + text_payload.len();
    let total_size = data_offset + data_payload.len();

    let mut image = Vec::with_capacity(total_size);
    let header = IndbinHeader {
        magic: INDBIN_MAGIC,
        version: INDBIN_VERSION,
        entry_point: entry_point as u64,
        text_vaddr: text_vaddr as u64,
        text_offset: text_offset as u64,
        text_size: text_payload.len() as u64,
        data_vaddr: data_vaddr as u64,
        data_offset: data_offset as u64,
        data_size: data_payload.len() as u64,
        stack_size: stack_size as u64,
        flags: 1, // AArch64
        checksum: 0,
    };

    // SAFETY: IndbinHeader is repr(C) and contains Plain Old Data.
    let header_slice = unsafe {
        core::slice::from_raw_parts(&header as *const _ as *const u8, header_size)
    };
    image.extend_from_slice(header_slice);
    image.extend_from_slice(text_payload);
    image.extend_from_slice(data_payload);

    let checksum = crc32c(&image);
    image[76..80].copy_from_slice(&checksum.to_le_bytes());
    image
}

/// Embedded AArch64 machine code for first user-mode "Hello" process
/// Executes:
///   1. SYS_WRITE(1, "Hello from Ind OS User Mode (EL0)!\n", 35) via SVC #0
///   2. SYS_EXIT(0) via SVC #0
pub const HELLO_USER_CODE: [u8; 71] = [
    0x28, 0x00, 0x80, 0xd2, // mov x8, #1 (SYS_WRITE)
    0x20, 0x00, 0x80, 0xd2, // mov x0, #1 (stdout)
    0xe1, 0x00, 0x00, 0x10, // adr x1, msg
    0x62, 0x04, 0x80, 0xd2, // mov x2, #35 (length)
    0x01, 0x00, 0x00, 0xd4, // svc #0
    0x48, 0x00, 0x80, 0xd2, // mov x8, #2 (SYS_EXIT)
    0x00, 0x00, 0x80, 0xd2, // mov x0, #0 (status = 0)
    0x01, 0x00, 0x00, 0xd4, // svc #0
    0x00, 0x00, 0x00, 0x14, // b .
    b'H', b'e', b'l', b'l', b'o', b' ', b'f', b'r', b'o', b'm', b' ', b'I', b'n', b'd', b' ',
    b'O', b'S', b' ', b'U', b's', b'e', b'r', b' ', b'M', b'o', b'd', b'e', b' ', b'(', b'E',
    b'L', b'0', b')', b'!', b'\n',
];

extern "C" {
    static user_task_alpha_start: u8;
    static user_task_alpha_end: u8;
    static user_task_beta_start: u8;
    static user_task_beta_end: u8;
    static native_init_start: u8;
    static native_init_end: u8;
    static native_service_start: u8;
    static native_service_end: u8;
    static sp42_init_start: u8;
    static sp42_init_end: u8;
    static sp42_service_start: u8;
    static sp42_service_end: u8;
    static sp42_cpu_worker_start: u8;
    static sp42_cpu_worker_end: u8;
    static sp42_fault_worker_start: u8;
    static sp42_fault_worker_end: u8;
    static sp42_lifecycle_worker_start: u8;
    static sp42_lifecycle_worker_end: u8;
    static m3_cow_worker_start: u8;
    static m3_cow_worker_end: u8;
    static m4_spawn_child_start: u8;
    static m4_spawn_child_end: u8;
    static m4_el0_supervisor_start: u8;
    static m4_el0_supervisor_end: u8;
    static m5_el0_coexist_worker_start: u8;
    static m5_el0_coexist_worker_end: u8;
    static m6_smp_el0_worker_start: u8;
    static m6_smp_el0_worker_end: u8;
    static m7_storage_el0_worker_start: u8;
    static m7_storage_el0_worker_end: u8;
}

/// Returns the embedded machine code slice for test user process Alpha
pub fn get_alpha_user_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(user_task_alpha_start) as usize;
    let end = core::ptr::addr_of!(user_task_alpha_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: user_task_alpha is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for test user process Beta
pub fn get_beta_user_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(user_task_beta_start) as usize;
    let end = core::ptr::addr_of!(user_task_beta_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: user_task_beta is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for autonomous native PID 1 (Init)
pub fn get_native_init_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(native_init_start) as usize;
    let end = core::ptr::addr_of!(native_init_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: native_init is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for autonomous native PID 2 (Service)
pub fn get_native_service_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(native_service_start) as usize;
    let end = core::ptr::addr_of!(native_service_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: native_service is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for persistent PID 1 supervisor (SP-42)
pub fn get_sp42_init_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp42_init_start) as usize;
    let end = core::ptr::addr_of!(sp42_init_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp42_init is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for child service worker (SP-42)
pub fn get_sp42_service_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp42_service_start) as usize;
    let end = core::ptr::addr_of!(sp42_service_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp42_service is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for CPU-bound worker (SP-42)
pub fn get_sp42_cpu_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp42_cpu_worker_start) as usize;
    let end = core::ptr::addr_of!(sp42_cpu_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp42_cpu_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for isolation fault worker (SP-42)
pub fn get_sp42_fault_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp42_fault_worker_start) as usize;
    let end = core::ptr::addr_of!(sp42_fault_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp42_fault_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for repeated lifecycle worker (SP-42)
pub fn get_sp42_lifecycle_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp42_lifecycle_worker_start) as usize;
    let end = core::ptr::addr_of!(sp42_lifecycle_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp42_lifecycle_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for M3 EL0 Copy-on-Write verification worker
pub fn get_m3_cow_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m3_cow_worker_start) as usize;
    let end = core::ptr::addr_of!(m3_cow_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m3_cow_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for M4 EL0 `SYS_SPAWN` child worker.
pub fn get_m4_spawn_child_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m4_spawn_child_start) as usize;
    let end = core::ptr::addr_of!(m4_spawn_child_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m4_spawn_child is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for the M4 EL0 foundation supervisor.
pub fn get_m4_el0_supervisor_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m4_el0_supervisor_start) as usize;
    let end = core::ptr::addr_of!(m4_el0_supervisor_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m4_el0_supervisor is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for M5 display/touch coexisting EL0 worker.
pub fn get_m5_el0_coexist_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m5_el0_coexist_worker_start) as usize;
    let end = core::ptr::addr_of!(m5_el0_coexist_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m5_el0_coexist_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for M6 simultaneous parallel SMP EL0 worker.
pub fn get_m6_smp_el0_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m6_smp_el0_worker_start) as usize;
    let end = core::ptr::addr_of!(m6_smp_el0_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m6_smp_el0_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for M7 EL0 persistent VFS/isolation worker.
pub fn get_m7_storage_el0_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(m7_storage_el0_worker_start) as usize;
    let end = core::ptr::addr_of!(m7_storage_el0_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: m7_storage_el0_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}
