//! INDBIN: Ind OS Native Micro-Executable Format & Loader
//! Ratified under INDOS-BIBLE-001 §8.8 and ADR-001.
//!
//! Binary layout:
//! - 80-byte fixed header (IndbinHeader)
//! - Text segment payload
//! - Data segment payload

use crate::mm::address_space::{is_valid_user_address, AddressSpace, USER_SPACE_END};
use crate::mm::frame::MemoryError;
use crate::mm::page_table::{PageTableFlags, PAGE_SIZE_4K};
use crate::mm::slab::SLAB_ALLOCATOR;

pub const INDBIN_MAGIC: [u8; 4] = *b"INDB";
pub const INDBIN_VERSION: u32 = 1;
pub const USER_STACK_TOP: usize = 0x0000_7FFF_FFFF_0000;
pub const DEFAULT_USER_STACK_SIZE: usize = 16 * 1024; // 16 KB (4x 4KB user pages)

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

/// Validates and parses an INDBIN header from a byte slice
pub fn parse_header(image: &[u8]) -> Result<IndbinHeader, LoaderError> {
    if image.len() < core::mem::size_of::<IndbinHeader>() {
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

    // Validate entry point and text segment bounds
    if !is_valid_user_address(header.entry_point as usize) {
        return Err(LoaderError::NullTrapViolation(header.entry_point as usize));
    }

    if !is_valid_user_address(header.text_vaddr as usize) {
        return Err(LoaderError::NullTrapViolation(header.text_vaddr as usize));
    }

    let text_end = (header.text_vaddr + header.text_size) as usize;
    if text_end > USER_SPACE_END {
        return Err(LoaderError::AddressOutOfBounds(text_end));
    }

    // Check file bounds for text
    let text_file_end = (header.text_offset + header.text_size) as usize;
    if text_file_end > image.len() {
        return Err(LoaderError::ImageTruncated);
    }

    // Validate data segment if present
    if header.data_size > 0 {
        if !is_valid_user_address(header.data_vaddr as usize) {
            return Err(LoaderError::NullTrapViolation(header.data_vaddr as usize));
        }
        let data_end = (header.data_vaddr + header.data_size) as usize;
        if data_end > USER_SPACE_END {
            return Err(LoaderError::AddressOutOfBounds(data_end));
        }
        let data_file_end = (header.data_offset + header.data_size) as usize;
        if data_file_end > image.len() {
            return Err(LoaderError::ImageTruncated);
        }

        // Check for segment overlap
        if (header.text_vaddr as usize) < data_end && text_end > (header.data_vaddr as usize) {
            return Err(LoaderError::SegmentOverlap);
        }
    }

    Ok(header)
}

/// Pre-allocation validation of INDBIN binary image structure and bounds.
/// Fails closed if the image header, magic, segment bounds, or entry point are invalid.
pub fn validate_indbin(image: &[u8]) -> Result<(), LoaderError> {
    parse_header(image).map(|_| ())
}

/// Loads an INDBIN executable image into a per-process address space
/// Allocates physical frames, copies segments, enforces permissions (INV-MEM-002),
/// and maps the user stack. Returns (entry_point, stack_top).
pub fn load_indbin(
    address_space: &mut AddressSpace,
    image: &[u8],
) -> Result<(usize, usize), LoaderError> {
    let header = parse_header(image)?;

    // 1. Load Text Segment (USER_CODE permissions: RO, UXN=0, PXN=1)
    let text_pages = (header.text_size as usize + PAGE_SIZE_4K - 1) / PAGE_SIZE_4K;
    let mut file_offset = header.text_offset as usize;
    let mut vaddr = header.text_vaddr as usize;

    for _ in 0..text_pages {
        let mut slab = SLAB_ALLOCATOR.lock();
        let phys = slab.allocate(PAGE_SIZE_4K)?;
        drop(slab);

        let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);

        // SAFETY: frame_ptr points to a newly allocated 4KB slot.
        unsafe {
            core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
            let bytes_to_copy = core::cmp::min(
                PAGE_SIZE_4K,
                (header.text_offset as usize + header.text_size as usize).saturating_sub(file_offset),
            );
            if bytes_to_copy > 0 {
                core::ptr::copy_nonoverlapping(image.as_ptr().add(file_offset), frame_ptr, bytes_to_copy);
                file_offset += bytes_to_copy;
            }
        }

        if let Err(e) = address_space.map_user(vaddr, phys, PageTableFlags::USER_CODE) {
            let mut slab = SLAB_ALLOCATOR.lock();
            let _ = slab.deallocate(phys, PAGE_SIZE_4K);
            return Err(LoaderError::Memory(e));
        }
        vaddr += PAGE_SIZE_4K;
    }

    // 2. Load Data Segment if present (USER_DATA permissions: RW, UXN=1, PXN=1)
    if header.data_size > 0 {
        let data_pages = (header.data_size as usize + PAGE_SIZE_4K - 1) / PAGE_SIZE_4K;
        let mut data_file_offset = header.data_offset as usize;
        let mut data_vaddr = header.data_vaddr as usize;

        for _ in 0..data_pages {
            let mut slab = SLAB_ALLOCATOR.lock();
            let phys = slab.allocate(PAGE_SIZE_4K)?;
            drop(slab);

            let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);

            // SAFETY: frame_ptr points to a newly allocated 4KB slot.
            unsafe {
                core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
                let bytes_to_copy = core::cmp::min(
                    PAGE_SIZE_4K,
                    (header.data_offset as usize + header.data_size as usize).saturating_sub(data_file_offset),
                );
                if bytes_to_copy > 0 {
                    core::ptr::copy_nonoverlapping(image.as_ptr().add(data_file_offset), frame_ptr, bytes_to_copy);
                    data_file_offset += bytes_to_copy;
                }
            }

            if let Err(e) = address_space.map_user(data_vaddr, phys, PageTableFlags::USER_DATA) {
                let mut slab = SLAB_ALLOCATOR.lock();
                let _ = slab.deallocate(phys, PAGE_SIZE_4K);
                return Err(LoaderError::Memory(e));
            }
            data_vaddr += PAGE_SIZE_4K;
        }
    }

    // 3. Allocate and map User Stack (anchored at USER_STACK_TOP, growing downwards)
    let stack_size = if header.stack_size > 0 {
        (header.stack_size as usize + PAGE_SIZE_4K - 1) / PAGE_SIZE_4K * PAGE_SIZE_4K
    } else {
        DEFAULT_USER_STACK_SIZE
    };
    let stack_pages = stack_size / PAGE_SIZE_4K;
    let stack_bottom = USER_STACK_TOP - stack_size;

    for i in 0..stack_pages {
        let page_vaddr = stack_bottom + (i * PAGE_SIZE_4K);
        let mut slab = SLAB_ALLOCATOR.lock();
        let phys = slab.allocate(PAGE_SIZE_4K)?;
        drop(slab);

        let frame_ptr = crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys);
        // SAFETY: frame_ptr points to a newly allocated 4KB slot.
        unsafe {
            core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE_4K);
        }

        if let Err(e) = address_space.map_user(page_vaddr, phys, PageTableFlags::USER_DATA) {
            let mut slab = SLAB_ALLOCATOR.lock();
            let _ = slab.deallocate(phys, PAGE_SIZE_4K);
            return Err(LoaderError::Memory(e));
        }
    }

    Ok((header.entry_point as usize, USER_STACK_TOP))
}

/// Helper to build an in-memory INDBIN executable image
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
    static sp43_policy_worker_start: u8;
    static sp43_policy_worker_end: u8;
    static sp44_consent_worker_start: u8;
    static sp44_consent_worker_end: u8;
    static sp45_memory_worker_start: u8;
    static sp45_memory_worker_end: u8;
    static sp46_explain_worker_start: u8;
    static sp46_explain_worker_end: u8;
    static sp47_feedback_worker_start: u8;
    static sp47_feedback_worker_end: u8;
    static sp48_sentinel_worker_start: u8;
    static sp48_sentinel_worker_end: u8;
    static sp49_quality_worker_start: u8;
    static sp49_quality_worker_end: u8;
    static sp50_redteam_worker_start: u8;
    static sp50_redteam_worker_end: u8;
    static sp51_net_worker_start: u8;
    static sp51_net_worker_end: u8;
    static sp52_tls_worker_start: u8;
    static sp52_tls_worker_end: u8;
    static sp53_netservice_worker_start: u8;
    static sp53_netservice_worker_end: u8;
    static sp54_update_worker_start: u8;
    static sp54_update_worker_end: u8;
    static sp55_ceremony_worker_start: u8;
    static sp55_ceremony_worker_end: u8;
    static sp56_leak_worker_start: u8;
    static sp56_leak_worker_end: u8;
    static sp57_interop_worker_start: u8;
    static sp57_interop_worker_end: u8;
    static sp58_soak_worker_start: u8;
    static sp58_soak_worker_end: u8;
    static sp59_reliability_worker_start: u8;
    static sp59_reliability_worker_end: u8;
    static sp60_compositor_worker_start: u8;
    static sp60_compositor_worker_end: u8;
    static sp61_shell_worker_start: u8;
    static sp61_shell_worker_end: u8;
    static sp62_intent_worker_start: u8;
    static sp62_intent_worker_end: u8;
    static sp63_app_worker_start: u8;
    static sp63_app_worker_end: u8;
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

/// Returns the embedded machine code slice for native policy worker (SP-43)
pub fn get_sp43_policy_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp43_policy_worker_start) as usize;
    let end = core::ptr::addr_of!(sp43_policy_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp43_policy_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native consent worker (SP-44)
pub fn get_sp44_consent_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp44_consent_worker_start) as usize;
    let end = core::ptr::addr_of!(sp44_consent_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp44_consent_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native personal memory worker (SP-45)
pub fn get_sp45_memory_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp45_memory_worker_start) as usize;
    let end = core::ptr::addr_of!(sp45_memory_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp45_memory_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native explanation & intent worker (SP-46)
pub fn get_sp46_explain_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp46_explain_worker_start) as usize;
    let end = core::ptr::addr_of!(sp46_explain_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp46_explain_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native feedback loop worker (SP-47)
pub fn get_sp47_feedback_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp47_feedback_worker_start) as usize;
    let end = core::ptr::addr_of!(sp47_feedback_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp47_feedback_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native anomaly sentinel worker (SP-48)
pub fn get_sp48_sentinel_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp48_sentinel_worker_start) as usize;
    let end = core::ptr::addr_of!(sp48_sentinel_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp48_sentinel_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native AIS intent quality worker (SP-49)
pub fn get_sp49_quality_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp49_quality_worker_start) as usize;
    let end = core::ptr::addr_of!(sp49_quality_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp49_quality_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native AIS red-team worker (SP-50)
pub fn get_sp50_redteam_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp50_redteam_worker_start) as usize;
    let end = core::ptr::addr_of!(sp50_redteam_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp50_redteam_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native network stack core worker (SP-51)
pub fn get_sp51_net_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp51_net_worker_start) as usize;
    let end = core::ptr::addr_of!(sp51_net_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp51_net_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native TLS integration worker (SP-52)
pub fn get_sp52_tls_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp52_tls_worker_start) as usize;
    let end = core::ptr::addr_of!(sp52_tls_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp52_tls_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native network service worker (SP-53)
pub fn get_sp53_netservice_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp53_netservice_worker_start) as usize;
    let end = core::ptr::addr_of!(sp53_netservice_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp53_netservice_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native update service worker (SP-54)
pub fn get_sp54_update_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp54_update_worker_start) as usize;
    let end = core::ptr::addr_of!(sp54_update_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp54_update_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native key ceremony worker (SP-55)
pub fn get_sp55_ceremony_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp55_ceremony_worker_start) as usize;
    let end = core::ptr::addr_of!(sp55_ceremony_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp55_ceremony_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native leak sentinel worker (SP-56)
pub fn get_sp56_leak_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp56_leak_worker_start) as usize;
    let end = core::ptr::addr_of!(sp56_leak_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp56_leak_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native interop worker (SP-57)
pub fn get_sp57_interop_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp57_interop_worker_start) as usize;
    let end = core::ptr::addr_of!(sp57_interop_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp57_interop_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native integration soak worker (SP-58)
pub fn get_sp58_soak_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp58_soak_worker_start) as usize;
    let end = core::ptr::addr_of!(sp58_soak_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp58_soak_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native reliability worker (SP-59)
pub fn get_sp59_reliability_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp59_reliability_worker_start) as usize;
    let end = core::ptr::addr_of!(sp59_reliability_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp59_reliability_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native compositor worker (SP-60)
pub fn get_sp60_compositor_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp60_compositor_worker_start) as usize;
    let end = core::ptr::addr_of!(sp60_compositor_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp60_compositor_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native shell worker (SP-61)
pub fn get_sp61_shell_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp61_shell_worker_start) as usize;
    let end = core::ptr::addr_of!(sp61_shell_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp61_shell_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native intent worker (SP-62)
pub fn get_sp62_intent_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp62_intent_worker_start) as usize;
    let end = core::ptr::addr_of!(sp62_intent_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp62_intent_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}

/// Returns the embedded machine code slice for native app framework worker (SP-63)
pub fn get_sp63_app_worker_code() -> &'static [u8] {
    let start = core::ptr::addr_of!(sp63_app_worker_start) as usize;
    let end = core::ptr::addr_of!(sp63_app_worker_end) as usize;
    let len = end.saturating_sub(start);
    // SAFETY: sp63_app_worker is placed in .rodata by user_trap.s with valid start/end bounds.
    unsafe { core::slice::from_raw_parts(start as *const u8, len) }
}



