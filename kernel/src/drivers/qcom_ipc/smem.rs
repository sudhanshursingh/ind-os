//! SMEM `$TOC`/`$PRT` item allocation, `SmemHwBus` trait, and APCS IPC doorbells.

#[cfg(not(test))]
use core::sync::atomic::Ordering;
use super::*;

/// Hardware bus abstraction over SMEM `no-map` memory, TCSR hwspinlock, and APCS IPC doorbells.
/// Both silicon MMIO/shmem and deterministic host loopback fixtures run through this trait.
pub trait SmemHwBus {
    fn smem_len(&self) -> usize;
    fn read_u32(&self, offset: usize) -> Result<u32, IpcError>;
    fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), IpcError>;
    fn read_bytes(&self, offset: usize, dst: &mut [u8]) -> Result<(), IpcError>;
    fn write_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), IpcError>;
    fn acquire_hwlock(&mut self) -> Result<(), IpcError>;
    fn release_hwlock(&mut self);
    fn ring_glink_doorbell(&mut self) -> Result<(), IpcError>;
    fn ring_smp2p_doorbell(&mut self) -> Result<(), IpcError>;
    fn dmb_read(&self);
    fn dmb_write(&self);
}

#[cfg(not(test))]
pub struct Sm7150SmemBus;

#[cfg(not(test))]
impl SmemHwBus for Sm7150SmemBus {
    fn smem_len(&self) -> usize {
        HANOIP_SMEM_PHYS_SIZE
    }

    fn read_u32(&self, offset: usize) -> Result<u32, IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(4).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset) as *const u32;
        // SAFETY: `SMEM_SHMEM_MAPPED` maps `0x8600_0000..0x8620_0000` under `NOMAP_SHMEM_VA_BASE`; bounds checked above.
        Ok(unsafe { core::ptr::read_volatile(ptr) }.to_le())
    }

    fn write_u32(&mut self, offset: usize, val: u32) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(4).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let ptr = (crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset) as *mut u32;
        // SAFETY: `SMEM_SHMEM_MAPPED` maps `0x8600_0000..0x8620_0000` under `NOMAP_SHMEM_VA_BASE`; bounds checked above.
        unsafe { core::ptr::write_volatile(ptr, val.to_le()) };
        Ok(())
    }

    fn read_bytes(&self, offset: usize, dst: &mut [u8]) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(dst.len()).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let base = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset;
        for (i, slot) in dst.iter_mut().enumerate() {
            // SAFETY: Bounds checked within mapped SMEM Normal-NC shmem region.
            *slot = unsafe { core::ptr::read_volatile((base + i) as *const u8) };
        }
        Ok(())
    }

    fn write_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), IpcError> {
        if !SMEM_SHMEM_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if offset.checked_add(src.len()).map_or(true, |end| end > HANOIP_SMEM_PHYS_SIZE) {
            return Err(IpcError::InvalidFrame);
        }
        let base = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_SMEM_PHYS_BASE + offset;
        for (i, &b) in src.iter().enumerate() {
            // SAFETY: Bounds checked within mapped SMEM Normal-NC shmem region.
            unsafe { core::ptr::write_volatile((base + i) as *mut u8, b) };
        }
        Ok(())
    }

    fn acquire_hwlock(&mut self) -> Result<(), IpcError> {
        if !TCSR_MUTEX_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        let reg = (crate::mm::PHYS_DIRECT_MAP + HANOIP_TCSR_MUTEX_BASE + SMEM_HWLOCK_OFFSET) as *mut u32;
        const APPS_LOCK_ID: u32 = 1;
        for _ in 0..4096 {
            // SAFETY: `TCSR_MUTEX_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x01F4_0000..0x01F4_4000`.
            unsafe {
                core::ptr::write_volatile(reg, APPS_LOCK_ID);
                if core::ptr::read_volatile(reg) == APPS_LOCK_ID {
                    self.dmb_read();
                    return Ok(());
                }
            }
        }
        Err(IpcError::HwLockBusy)
    }

    fn release_hwlock(&mut self) {
        if !TCSR_MUTEX_MAPPED.load(Ordering::Acquire) {
            return;
        }
        self.dmb_write();
        let reg = (crate::mm::PHYS_DIRECT_MAP + HANOIP_TCSR_MUTEX_BASE + SMEM_HWLOCK_OFFSET) as *mut u32;
        // SAFETY: `TCSR_MUTEX_MAPPED` confirms TTBR1 DEVICE_MMIO covers `0x01F4_3000`.
        unsafe { core::ptr::write_volatile(reg, 0) };
    }

    fn ring_glink_doorbell(&mut self) -> Result<(), IpcError> {
        ring_apcs_doorbell_bit(APCS_GLINK_MODEM_BIT)
    }

    fn ring_smp2p_doorbell(&mut self) -> Result<(), IpcError> {
        ring_apcs_doorbell_bit(APCS_SMP2P_MODEM_BIT)
    }

    fn dmb_read(&self) {
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Architectural read barrier ordering SMEM FIFO head read before payload copy.
        unsafe { core::arch::asm!("dmb ishld", options(nostack, preserves_flags)) };
        #[cfg(not(target_arch = "aarch64"))]
        core::sync::atomic::fence(Ordering::Acquire);
    }

    fn dmb_write(&self) {
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Architectural write barrier ordering payload store before SMEM FIFO head update.
        unsafe { core::arch::asm!("dmb ishst", options(nostack, preserves_flags)) };
        #[cfg(not(target_arch = "aarch64"))]
        core::sync::atomic::fence(Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemTocSummary {
    pub valid: bool,
    pub num_entries: u32,
    pub modem_partition_found: bool,
    pub modem_part_offset: u32,
    pub modem_part_size: u32,
}

impl SmemTocSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            num_entries: 0,
            modem_partition_found: false,
            modem_part_offset: 0,
            modem_part_size: 0,
        }
    }
}

/// Parses SMEM master Table of Contents (`smem_ptable` at last 4 KB of SMEM region).
/// Layout (`drivers/soc/qcom/smem.c`): `u32 magic ("$TOC"), version, num_entries, reserved[5]`,
/// followed by 48-byte `smem_ptable_entry` records (`offset, size, flags, host0, host1, cacheline, reserved[7]`).
pub fn parse_smem_toc(toc_page: &[u8]) -> Result<SmemTocSummary, IpcError> {
    if toc_page.len() < 32 {
        return Err(IpcError::InvalidFrame);
    }
    if le32(toc_page, 0) != SMEM_TOC_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let raw_entries = le32(toc_page, 8);
    if raw_entries == 0 || raw_entries > 64 {
        return Err(IpcError::InvalidSmemHeader);
    }
    let num_entries = raw_entries as usize;
    if 32 + num_entries * SMEM_PTABLE_ENTRY_STRIDE > toc_page.len() {
        return Err(IpcError::InvalidSmemHeader);
    }

    let mut out = SmemTocSummary::empty();
    out.valid = true;
    out.num_entries = raw_entries;

    let mut seen_spans = [(0usize, 0usize); 64];
    let mut seen_cnt = 0usize;
    let toc_guard_floor = HANOIP_SMEM_PHYS_SIZE.saturating_sub(0x1000);

    for i in 0..num_entries {
        let off = 32 + i * SMEM_PTABLE_ENTRY_STRIDE;
        let p_offset = le32(toc_page, off) as usize;
        let p_size = le32(toc_page, off + 4) as usize;
        let host0 = le16(toc_page, off + 12);
        let host1 = le16(toc_page, off + 14);

        if p_size == 0 || (host0 == SMEM_HOST_INVALID && host1 == SMEM_HOST_INVALID) {
            continue;
        }
        let is_global_or_legacy =
            host0 == SMEM_HOST_GLOBAL || host1 == SMEM_HOST_GLOBAL || (p_offset == 0 && host0 == host1);
        if is_global_or_legacy {
            if !validate_smem_item_bounds(p_offset, p_size, toc_guard_floor) {
                return Err(IpcError::SmemBoundsOverflow);
            }
            continue;
        }
        if !validate_smem_item_bounds(p_offset, p_size, toc_guard_floor) || p_offset < 512 {
            return Err(IpcError::SmemBoundsOverflow);
        }
        let cur_end = p_offset + p_size;
        for &(s0, e0) in &seen_spans[..seen_cnt] {
            if s0 < cur_end && p_offset < e0 {
                return Err(IpcError::SmemBoundsOverflow);
            }
        }
        seen_spans[seen_cnt] = (p_offset, cur_end);
        seen_cnt += 1;

        if (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
            || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS)
        {
            if p_size < SMEM_PART_HDR_SIZE {
                return Err(IpcError::InvalidSmemHeader);
            }
            out.modem_partition_found = true;
            out.modem_part_offset = p_offset as u32;
            out.modem_part_size = p_size as u32;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemGlobalHeaderStatus {
    pub initialized: bool,
    pub free_offset: u32,
    pub available: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmemItemSpan {
    pub offset: usize,
    pub size: usize,
    pub cached: bool,
}

/// Returns `true` if `offset + size` is within `smem_size` without usize overflow.
/// Zero-size items are considered invalid.
pub fn validate_smem_item_bounds(offset: usize, size: usize, smem_size: usize) -> bool {
    size > 0 && offset.checked_add(size).map(|end| end <= smem_size).unwrap_or(false)
}

pub fn probe_smem_global_status<B: SmemHwBus>(bus: &B) -> Result<SmemGlobalHeaderStatus, IpcError> {
    if bus.smem_len() < SMEM_GLOBAL_TOC_OFF {
        return Err(IpcError::InvalidSmemHeader);
    }
    let init = bus.read_u32(SMEM_GLOBAL_HDR_INITIALIZED_OFF)?;
    let free_offset = bus.read_u32(SMEM_GLOBAL_HDR_FREE_OFF)?;
    let available = bus.read_u32(SMEM_GLOBAL_HDR_AVAIL_OFF)?;
    Ok(SmemGlobalHeaderStatus {
        initialized: init == 1,
        free_offset,
        available,
    })
}

pub fn probe_smem_toc_via_bus<B: SmemHwBus>(bus: &B) -> Result<SmemTocSummary, IpcError> {
    if bus.smem_len() < 0x1000 {
        return Err(IpcError::InvalidFrame);
    }
    let mut page = [0u8; 4096];
    bus.read_bytes(bus.smem_len() - 0x1000, &mut page)?;
    parse_smem_toc(&page)
}

pub fn find_global_smem_item<B: SmemHwBus>(bus: &B, item_id: u16) -> Result<SmemItemSpan, IpcError> {
    if (item_id as usize) >= SMEM_GLOBAL_ITEM_COUNT {
        return Err(IpcError::ItemNotFound);
    }
    let off = SMEM_GLOBAL_TOC_OFF + (item_id as usize) * 16;
    let allocated = bus.read_u32(off)?;
    if allocated != 1 {
        return Err(IpcError::ItemNotFound);
    }
    let item_off = bus.read_u32(off + 4)? as usize;
    let item_size = bus.read_u32(off + 8)? as usize;
    if !validate_smem_item_bounds(item_off, item_size, bus.smem_len()) {
        return Err(IpcError::SmemBoundsOverflow);
    }
    Ok(SmemItemSpan {
        offset: item_off,
        size: item_size,
        cached: false,
    })
}

pub(super) fn validate_partition_header<B: SmemHwBus>(bus: &B, part_off: usize, part_size: usize) -> Result<(u32, u32), IpcError> {
    if part_size < SMEM_PART_HDR_SIZE || part_off.checked_add(part_size).map_or(true, |e| e > bus.smem_len()) {
        return Err(IpcError::PartitionNotFound);
    }
    let mut hdr = [0u8; SMEM_PART_HDR_SIZE];
    bus.read_bytes(part_off, &mut hdr)?;
    if le32(&hdr, 0) != SMEM_PART_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let host0 = le16(&hdr, 4);
    let host1 = le16(&hdr, 6);
    let valid_pair = (host0 == SMEM_HOST_APPS && host1 == SMEM_HOST_MODEM)
        || (host0 == SMEM_HOST_MODEM && host1 == SMEM_HOST_APPS);
    if !valid_pair {
        return Err(IpcError::PartitionNotFound);
    }
    let size_field = le32(&hdr, 8) as usize;
    let free_uncached = le32(&hdr, 12);
    let free_cached = le32(&hdr, 16);
    if size_field > part_size
        || (free_uncached as usize) < SMEM_PART_HDR_SIZE
        || (free_uncached as usize) > free_cached as usize
        || (free_cached as usize) > part_size
    {
        return Err(IpcError::InvalidSmemHeader);
    }
    Ok((free_uncached, free_cached))
}

/// Scans an SMEM private partition (`APPS<->MODEM`) for `item_id` across uncached and cached zones.
pub fn find_private_smem_item<B: SmemHwBus>(
    bus: &B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
) -> Result<SmemItemSpan, IpcError> {
    let (free_uncached, free_cached) = validate_partition_header(bus, part_off, part_size)?;
    // 1. Scan uncached allocations growing upward from offset 32.
    let mut cur = SMEM_PART_HDR_SIZE;
    let limit = free_uncached as usize;
    for _ in 0..512 {
        if cur + SMEM_PRIV_ENTRY_HDR_SIZE > limit {
            break;
        }
        let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
        bus.read_bytes(part_off + cur, &mut ehdr)?;
        if le16(&ehdr, 0) != SMEM_PRIVATE_CANARY {
            return Err(IpcError::InvalidSmemHeader);
        }
        let item = le16(&ehdr, 2);
        let size = le32(&ehdr, 4) as usize;
        let padding_data = le16(&ehdr, 8) as usize;
        let padding_hdr = le16(&ehdr, 10) as usize;
        if padding_data > size {
            return Err(IpcError::InvalidSmemHeader);
        }
        let data_off = cur
            .checked_add(SMEM_PRIV_ENTRY_HDR_SIZE)
            .and_then(|x| x.checked_add(padding_hdr))
            .ok_or(IpcError::InvalidSmemHeader)?;
        let next = data_off.checked_add(size).ok_or(IpcError::InvalidSmemHeader)?;
        if next > limit || !validate_smem_item_bounds(part_off + data_off, size.max(1), bus.smem_len()) {
            return Err(IpcError::SmemBoundsOverflow);
        }
        if item == item_id {
            let payload_len = size - padding_data;
            return Ok(SmemItemSpan {
                offset: part_off + data_off,
                size: payload_len,
                cached: false,
            });
        }
        cur = next;
    }

    // 2. Scan cached allocations growing downward from `part_size` toward `free_cached`.
    let cached_floor = free_cached as usize;
    if cached_floor < part_size {
        let mut cpos = part_size;
        for _ in 0..512 {
            if cpos < cached_floor + SMEM_PRIV_ENTRY_HDR_SIZE {
                break;
            }
            let ehdr_off = cpos - SMEM_PRIV_ENTRY_HDR_SIZE;
            let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
            bus.read_bytes(part_off + ehdr_off, &mut ehdr)?;
            if le16(&ehdr, 0) != SMEM_PRIVATE_CANARY {
                break;
            }
            let item = le16(&ehdr, 2);
            let size = le32(&ehdr, 4) as usize;
            let padding_data = le16(&ehdr, 8) as usize;
            let entry_bottom = ehdr_off.checked_sub(size).ok_or(IpcError::InvalidSmemHeader)?;
            if entry_bottom < cached_floor {
                break;
            }
            if item == item_id {
                return Ok(SmemItemSpan {
                    offset: part_off + entry_bottom,
                    size: size.saturating_sub(padding_data),
                    cached: true,
                });
            }
            cpos = entry_bottom;
        }
    }

    Err(IpcError::ItemNotFound)
}

/// Allocates an uncached SMEM item in the `APPS<->MODEM` partition under TCSR hardware mutex.
/// Returns existing span unchanged if already allocated (matches `qcom_smem_alloc` idempotency).
pub fn alloc_private_smem_item<B: SmemHwBus>(
    bus: &mut B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
    byte_len: usize,
) -> Result<SmemItemSpan, IpcError> {
    if byte_len == 0 || byte_len > part_size {
        return Err(IpcError::InvalidFrame);
    }
    bus.acquire_hwlock()?;
    let res = alloc_private_smem_item_locked(bus, part_off, part_size, item_id, byte_len);
    bus.release_hwlock();
    res
}

fn alloc_private_smem_item_locked<B: SmemHwBus>(
    bus: &mut B,
    part_off: usize,
    part_size: usize,
    item_id: u16,
    byte_len: usize,
) -> Result<SmemItemSpan, IpcError> {
    match find_private_smem_item(bus, part_off, part_size, item_id) {
        Ok(existing) => return Ok(existing),
        Err(IpcError::ItemNotFound) => {}
        Err(e) => return Err(e),
    }

    let (free_uncached, free_cached) = validate_partition_header(bus, part_off, part_size)?;
    let aligned = align8(byte_len);
    let pad_data = (aligned - byte_len) as u16;
    let total = SMEM_PRIV_ENTRY_HDR_SIZE + aligned;
    let cur = free_uncached as usize;
    if cur + total > free_cached as usize {
        return Err(IpcError::NoSpace);
    }

    let mut ehdr = [0u8; SMEM_PRIV_ENTRY_HDR_SIZE];
    ehdr[0..2].copy_from_slice(&SMEM_PRIVATE_CANARY.to_le_bytes());
    ehdr[2..4].copy_from_slice(&item_id.to_le_bytes());
    ehdr[4..8].copy_from_slice(&(aligned as u32).to_le_bytes());
    ehdr[8..10].copy_from_slice(&pad_data.to_le_bytes());
    ehdr[10..12].copy_from_slice(&0u16.to_le_bytes());
    ehdr[12..16].copy_from_slice(&0u32.to_le_bytes());
    bus.write_bytes(part_off + cur, &ehdr)?;

    let zeros = [0u8; 64];
    let mut rem = aligned;
    let mut zoff = part_off + cur + SMEM_PRIV_ENTRY_HDR_SIZE;
    while rem > 0 {
        let chunk = rem.min(zeros.len());
        bus.write_bytes(zoff, &zeros[..chunk])?;
        zoff += chunk;
        rem -= chunk;
    }

    bus.dmb_write();
    bus.write_u32(part_off + 12, (cur + total) as u32)?;
    bus.dmb_write();

    Ok(SmemItemSpan {
        offset: part_off + cur + SMEM_PRIV_ENTRY_HDR_SIZE,
        size: byte_len,
        cached: false,
    })
}

/// Probes live SMEM `$TOC` (`0x861F_F000`) read-only on `hanoip` when `SMEM_SHMEM_MAPPED` is true.
#[cfg(not(test))]
pub fn probe_live_smem_toc() -> Result<SmemTocSummary, IpcError> {
    probe_smem_toc_via_bus(&Sm7150SmemBus)
}

#[cfg(not(test))]
fn ring_apcs_doorbell_bit(bit: u32) -> Result<(), IpcError> {
    if !APCS_IPC_MAPPED.load(Ordering::Acquire) {
        return Err(IpcError::RegionUnmapped);
    }
    // SAFETY: `APCS_IPC_MAPPED` ensures TTBR1 DEVICE_MMIO covers `0x17C0_0000..0x17C0_4000`.
    unsafe {
        core::ptr::write_volatile(
            (crate::mm::PHYS_DIRECT_MAP + HANOIP_APCS_IPC_BASE + APCS_HMSS_IPC_REG_OFFSET) as *mut u32,
            bit,
        );
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
    Ok(())
}

/// Rings the SM7150 APCS HMSS -> Modem GLINK IPC doorbell (`0x17C0_000C` bit 12).
#[cfg(not(test))]
pub fn ring_apcs_modem_glink_doorbell() -> Result<(), IpcError> {
    ring_apcs_doorbell_bit(APCS_GLINK_MODEM_BIT)
}
