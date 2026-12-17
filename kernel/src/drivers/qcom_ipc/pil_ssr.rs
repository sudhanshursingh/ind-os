//! Qualcomm TZ PAS Peripheral Image Loader (PIL) session and SM7150 crypto/PRNG setup.

#[cfg(not(test))]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, AtomicU8, Ordering};
use super::*;

pub static LAST_PIL_FAIL_STEP: AtomicU8 = AtomicU8::new(0);
pub static LAST_PIL_ACTIVE_STEP: AtomicU8 = AtomicU8::new(0);
pub static LAST_PIL_SMC_ERR: AtomicI64 = AtomicI64::new(0);
pub static LAST_PIL_IPC_ERR: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_MDT_PA: AtomicU64 = AtomicU64::new(0);
pub static LAST_PIL_SMC_FID: AtomicU64 = AtomicU64::new(0);
pub static LAST_PIL_META_LEN: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_HASH_W0: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_GCC_BEFORE: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_GCC_AFTER: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_CE1_CBCR: AtomicU32 = AtomicU32::new(0);
pub static LAST_PIL_PRNG_CBCR: AtomicU32 = AtomicU32::new(0);
#[cfg(not(test))]
static STAGED_MDT_ALLOC: AtomicU64 = AtomicU64::new(0);
#[cfg(not(test))]
static PREFER_SMC64: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static ALLOW_MODEM_PAS_SMC: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static PIL_TRACE_HOOK: crate::sync::Spinlock<Option<fn(&'static str)>> =
    crate::sync::Spinlock::new(None);

pub fn set_allow_modem_pas_smc(allow: bool) {
    #[cfg(not(test))]
    ALLOW_MODEM_PAS_SMC.store(allow, Ordering::Release);
    #[cfg(test)]
    let _ = allow;
}

pub fn last_pil_gcc_diag() -> (u32, u32, u32, u32) {
    (
        LAST_PIL_GCC_BEFORE.load(Ordering::Acquire),
        LAST_PIL_GCC_AFTER.load(Ordering::Acquire),
        LAST_PIL_CE1_CBCR.load(Ordering::Acquire),
        LAST_PIL_PRNG_CBCR.load(Ordering::Acquire),
    )
}

#[cfg(not(test))]
pub fn set_pil_trace_hook(cb: Option<fn(&'static str)>) {
    *PIL_TRACE_HOOK.lock() = cb;
}

#[inline]
fn emit_pil_trace(label: &'static str) {
    #[cfg(not(test))]
    {
        if let Some(cb) = *PIL_TRACE_HOOK.lock() {
            cb(label);
        }
    }
    #[cfg(test)]
    let _ = label;
}

pub const PIL_STEP_PAS_UNSUP: u8 = 1;
pub const PIL_STEP_CARVEOUT_BOUNDS: u8 = 2;
pub const PIL_STEP_PHDR_BOUNDS: u8 = 3;
pub const PIL_STEP_STAGE_MDT: u8 = 4;
pub const PIL_STEP_INIT_IMAGE: u8 = 5;
pub const PIL_STEP_MEM_SETUP: u8 = 6;
pub const PIL_STEP_SEG_STREAM: u8 = 7;
pub const PIL_STEP_AUTH_RESET: u8 = 8;

pub fn last_pil_diag_tuple() -> (u8, i32, u32, u32) {
    (
        LAST_PIL_FAIL_STEP.load(Ordering::Acquire),
        LAST_PIL_SMC_ERR.load(Ordering::Acquire) as i32,
        LAST_PIL_MDT_PA.load(Ordering::Acquire) as u32,
        LAST_PIL_SMC_FID.load(Ordering::Acquire) as u32,
    )
}

pub fn last_pil_meta_diag() -> (u32, u32) {
    (
        LAST_PIL_META_LEN.load(Ordering::Acquire),
        LAST_PIL_HASH_W0.load(Ordering::Acquire),
    )
}

pub fn last_pil_ipc_diag() -> u32 {
    LAST_PIL_IPC_ERR.load(Ordering::Acquire)
}

pub fn modem_pil_failure_label() -> &'static str {
    let step = LAST_PIL_FAIL_STEP.load(Ordering::Acquire);
    let smc = LAST_PIL_SMC_ERR.load(Ordering::Acquire);
    match (step, smc) {
        (PIL_STEP_PAS_UNSUP, _) => "TZ PAS UNSUPPORTED",
        (PIL_STEP_CARVEOUT_BOUNDS, _) => "PIL CARVEOUT BOUNDS",
        (PIL_STEP_PHDR_BOUNDS, _) => "PIL PHDR SPAN BOUNDS",
        (PIL_STEP_STAGE_MDT, _) => "PIL STAGE MDT PA ERR",
        (PIL_STEP_INIT_IMAGE, -1) => "PAS INIT_IMG -1 ERR",
        (PIL_STEP_INIT_IMAGE, -2) => "PAS INIT_IMG -2 EINVAL",
        (PIL_STEP_INIT_IMAGE, -3) => "PAS INIT_IMG -3 EADDR",
        (PIL_STEP_INIT_IMAGE, -4) => "PAS INIT_IMG -4 UNSUP",
        (PIL_STEP_INIT_IMAGE, -5) => "PAS INIT_IMG -5 ENOMEM",
        (PIL_STEP_INIT_IMAGE, -6) => "PAS INIT_IMG -6 EBUSY",
        (PIL_STEP_INIT_IMAGE, -13) => "PAS INIT_IMG -13 EACCES",
        (PIL_STEP_INIT_IMAGE, -22) => "PAS INIT_IMG -22 EINVAL",
        (PIL_STEP_INIT_IMAGE, 1) => "PAS INIT_IMG +1 INTR",
        (PIL_STEP_INIT_IMAGE, _) => "PAS INIT_IMG ERR",
        (PIL_STEP_MEM_SETUP, -1) => "PAS MEM_SETUP -1 ERR",
        (PIL_STEP_MEM_SETUP, -3) => "PAS MEM_SETUP -3 EADDR",
        (PIL_STEP_MEM_SETUP, -22) => "PAS MEM_SETUP -22 EINVAL",
        (PIL_STEP_MEM_SETUP, _) => "PAS MEM_SETUP ERR",
        (PIL_STEP_SEG_STREAM, _) => "PIL SEG .bXX STREAM ERR",
        (PIL_STEP_AUTH_RESET, -1) => "PAS AUTH_RST -1 ERR",
        (PIL_STEP_AUTH_RESET, -3) => "PAS AUTH_RST -3 EADDR",
        (PIL_STEP_AUTH_RESET, -13) => "PAS AUTH_RST -13 EACCES",
        (PIL_STEP_AUTH_RESET, -22) => "PAS AUTH_RST -22 EINVAL",
        (PIL_STEP_AUTH_RESET, _) => "PAS AUTH_RST ERR",
        _ => "TZ PAS AUTH/RESET ERR",
    }
}

// TZ PAS SCM Fastcall IDs (ARM SMCCC FASTCALL | SMC32 | SIP_SVC=0x02, QCOM_SCM_SVC_PIL=0x02)
pub const TZ_PAS_ADSP_ID: u64 = 1;
pub const TZ_PAS_MODEM_ID: u64 = 4;
pub const TZ_PAS_CDSP_ID: u64 = 6;
pub const TZ_PAS_VENUS_ID: u64 = 9;
pub const SCM_SMC_PAS_INIT_IMAGE: u64 = 0x8200_0201;
pub const SCM_SMC_PAS_MEM_SETUP: u64 = 0x8200_0202;
pub const SCM_SMC_PAS_AUTH_AND_RESET: u64 = 0x8200_0205;
pub const SCM_SMC_PAS_SHUTDOWN: u64 = 0x8200_0206;
pub const SCM_SMC_PAS_IS_SUPPORTED: u64 = 0x8200_0207;
pub const SCM_SMC_INFO_IS_CALL_AVAIL: u64 = 0x8200_0601;
pub const SCM_ARGS_PAS_INIT_IMAGE: u64 = 0x82; // 2 args: VAL, RW
pub const SCM_ARGS_PAS_MEM_SETUP: u64 = 0x03;  // 3 args: VAL, VAL, VAL
pub const SCM_ARGS_PAS_AUTH_RESET: u64 = 0x01; // 1 arg:  VAL
pub const SCM_ARGS_PAS_SHUTDOWN: u64 = 0x01;   // 1 arg:  VAL

pub const HANOIP_MODEM_REGION_PHYS_BASE: usize = 0x8B00_0000;
pub const HANOIP_MODEM_REGION_SIZE: usize = 0x0840_0000; // 132 MiB (`modem_region@8b000000`)
pub const HANOIP_WLAN_MSA_PHYS_BASE: usize = 0x9750_0000;
pub const HANOIP_WLAN_MSA_SIZE: usize = 0x0018_0000;     // 1.5 MiB (`wlan_msa_region@97500000`)

/// Modem Peripheral Image Loader (PIL) & TZ PAS execution abstraction (`qcom,mss@4080000`, `pas-id = 4`).
pub trait ModemPilBackend {
    fn region_size(&self) -> usize;
    fn query_pas_supported(&self, pas_id: u64) -> bool;
    fn stage_mdt_and_get_phys(&mut self, mdt_bytes: &[u8]) -> Result<u64, IpcError>;
    fn pas_init_image(&mut self, pas_id: u64, metadata_phys: u64) -> Result<(), IpcError>;
    fn pas_mem_setup(&mut self, pas_id: u64, phys_base: u64, size: u64) -> Result<(), IpcError>;
    fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError>;
    fn zero_segment_tail(&mut self, rel_off: usize, len: usize) -> Result<(), IpcError>;
    fn flush_segment_range(&self, rel_off: usize, len: usize);
    fn pas_auth_and_reset(&mut self, pas_id: u64) -> Result<(), IpcError>;
    /// Tears down TZ PAS state ONLY if IndOS's own in-progress PIL boot fails after INIT_IMAGE.
    fn pas_shutdown_on_failure(&mut self, _pas_id: u64) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemBootAction {
    SkippedAlreadyOnline,
    DeferredStillStarting,
    SmemUnavailable,
    ModemCrashed(u32),
    BootedViaTzPas { segments_loaded: u16, bytes_loaded: usize },
}

/// Validates that the reserved modem carveout `[phys_base .. phys_base + size)` is page-aligned
/// and does not overlap kernel DRAM, SMEM, or WCN3990 WLAN MSA regions.
pub const fn validate_modem_carveout_bounds(phys_base: u64, size: u64) -> bool {
    if phys_base == 0 || size == 0 || (phys_base & 0xFFF) != 0 || (size & 0xFFF) != 0 {
        return false;
    }
    let Some(end) = phys_base.checked_add(size) else {
        return false;
    };
    if size > HANOIP_MODEM_REGION_SIZE as u64 {
        return false;
    }
    // Must stay inside reserved carveout [HANOIP_MODEM_REGION_PHYS_BASE .. +HANOIP_MODEM_REGION_SIZE)
    let allowed_base = HANOIP_MODEM_REGION_PHYS_BASE as u64;
    let allowed_end = allowed_base + HANOIP_MODEM_REGION_SIZE as u64;
    if phys_base < allowed_base || end > allowed_end {
        return false;
    }
    // Explicitly assert disjointness from SMEM and WLAN MSA
    let smem_base = HANOIP_SMEM_PHYS_BASE as u64;
    let smem_end = smem_base + HANOIP_SMEM_PHYS_SIZE as u64;
    let msa_base = HANOIP_WLAN_MSA_PHYS_BASE as u64;
    let msa_end = msa_base + HANOIP_WLAN_MSA_SIZE as u64;
    !(smem_base < end && phys_base < smem_end) && !(msa_base < end && phys_base < msa_end)
}

/// Validates and maps an ELF32 `PT_LOAD` segment's physical placement strictly within `[0 .. region_size)`.
pub fn plan_modem_segment_placement(
    min_paddr: u32,
    p_paddr: u32,
    p_filesz: u32,
    p_memsz: u32,
    relocatable: bool,
    region_phys_base: u64,
    region_size: u64,
) -> Result<(usize, usize), IpcError> {
    if p_memsz == 0 || p_filesz > p_memsz {
        return Err(IpcError::MsaBoundsInvalid);
    }
    let anchor = if relocatable {
        (min_paddr as u64) & !0xFFF
    } else {
        region_phys_base
    };
    let rel_off = (p_paddr as u64)
        .checked_sub(anchor)
        .ok_or(IpcError::MsaBoundsInvalid)?;
    let end = rel_off
        .checked_add(p_memsz as u64)
        .ok_or(IpcError::MsaBoundsInvalid)?;
    if end > region_size {
        return Err(IpcError::MsaBoundsInvalid);
    }
    Ok((rel_off as usize, p_memsz as usize))
}

/// Validates every loadable segment header before copying bytes or issuing TZ SMCs.
pub fn compute_min_loadable_paddr(phdrs: &[(u32, u32, u32, u32, u32)]) -> Option<(u32, bool)> {
    // Each tuple: (p_type, p_paddr, p_filesz, p_memsz, p_flags)
    const PT_LOAD: u32 = 1;
    const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
    const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
    const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

    let mut min_addr = u32::MAX;
    let mut reloc = false;
    let mut found = false;
    for &(ptype, ppaddr, pfilesz, pmemsz, pflags) in phdrs {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 && pfilesz <= pmemsz {
            found = true;
            if ppaddr < min_addr {
                min_addr = ppaddr;
            }
            if (pflags & QCOM_MDT_RELOCATABLE) != 0 {
                reloc = true;
            }
        }
    }
    if found { Some((min_addr, reloc)) } else { None }
}

/// Runs HLOS TZ PAS PIL boot for Moto G60 modem (`qcom,mss@4080000`, `pas-id = 4`) ONLY when
/// SMEM/SMP2P/GLINK probe confirms the modem DSP is offline (never resets an already-running modem).
pub fn execute_modem_pil_boot_if_offline<B, P, F>(
    smem_bus: &B,
    pil: &mut P,
    mdt_bytes: &[u8],
    segments: &[(u16, u32, u32, u32, u32, u32)], // (seg_idx, p_type, p_paddr, p_filesz, p_memsz, p_flags)
    mut stream_seg: F,
) -> Result<ModemBootAction, IpcError>
where
    B: SmemHwBus,
    P: ModemPilBackend,
    F: FnMut(u16, usize, &mut dyn FnMut(usize, &[u8]) -> Result<(), IpcError>) -> Result<usize, IpcError>,
{
    let (runtime_state, _, _) = detect_modem_runtime_state(smem_bus);
    match runtime_state {
        ModemRuntimeState::ModemOnline => return Ok(ModemBootAction::SkippedAlreadyOnline),
        ModemRuntimeState::PendingSubsystemStart => return Ok(ModemBootAction::DeferredStillStarting),
        ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
            return Ok(ModemBootAction::SmemUnavailable);
        }
        ModemRuntimeState::ModemCrashed(code) => return Ok(ModemBootAction::ModemCrashed(code)),
        ModemRuntimeState::ModemOffline => {}
    }

    LAST_PIL_FAIL_STEP.store(0, Ordering::Release);
    LAST_PIL_SMC_ERR.store(0, Ordering::Release);
    let record_err = |step: u8, e: IpcError| -> IpcError {
        LAST_PIL_FAIL_STEP.store(step, Ordering::Release);
        if let IpcError::TzSmcDenied(code) = e {
            LAST_PIL_SMC_ERR.store(code, Ordering::Release);
        }
        e
    };

    if !pil.query_pas_supported(TZ_PAS_MODEM_ID) {
        return Err(record_err(PIL_STEP_PAS_UNSUP, IpcError::TzSmcDenied(-1)));
    }

    let reg_size = pil.region_size() as u64;
    if !validate_modem_carveout_bounds(HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
        return Err(record_err(PIL_STEP_CARVEOUT_BOUNDS, IpcError::MsaBoundsInvalid));
    }

    // Extract PHDR summary tuples to compute min_paddr, verify HASH segment presence,
    // and validate non-overlapping loadable segment bounds BEFORE issuing any TZ SMCs.
    const PT_LOAD: u32 = 1;
    const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
    const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
    const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

    let mut min_paddr = u32::MAX;
    let mut reloc = false;
    let mut loadable_count = 0usize;
    let mut has_hash_seg = false;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            has_hash_seg = true;
        }
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            if pfilesz > pmemsz {
                return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::MsaBoundsInvalid));
            }
            if ppaddr < min_paddr {
                min_paddr = ppaddr;
            }
            if (pflags & QCOM_MDT_RELOCATABLE) != 0 {
                reloc = true;
            }
            loadable_count += 1;
        }
    }
    if loadable_count == 0 || !has_hash_seg || mdt_bytes.len() < 52 {
        return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::FirmwareLoadFailed));
    }

    let mut placed_spans = [(0usize, 0usize); 64];
    let mut placed_cnt = 0usize;
    for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
            let (rel_off, memsz) = plan_modem_segment_placement(
                min_paddr,
                ppaddr,
                pfilesz,
                pmemsz,
                reloc,
                HANOIP_MODEM_REGION_PHYS_BASE as u64,
                reg_size,
            )
            .map_err(|e| record_err(PIL_STEP_PHDR_BOUNDS, e))?;
            let end = rel_off + memsz;
            for &(s0, e0) in &placed_spans[..placed_cnt] {
                if s0 < end && rel_off < e0 {
                    return Err(record_err(PIL_STEP_PHDR_BOUNDS, IpcError::MsaBoundsInvalid));
                }
            }
            if placed_cnt < placed_spans.len() {
                placed_spans[placed_cnt] = (rel_off, end);
                placed_cnt += 1;
            }
        }
    }

    // 1. TZ PAS INIT_IMAGE (`modem.mdt`) + MEM_SETUP (`0x8B00_0000`, `0x0840_0000`)
    let mdt_phys = pil
        .stage_mdt_and_get_phys(mdt_bytes)
        .map_err(|e| record_err(PIL_STEP_STAGE_MDT, e))?;
    pil.pas_init_image(TZ_PAS_MODEM_ID, mdt_phys)
        .map_err(|e| record_err(PIL_STEP_INIT_IMAGE, e))?;
    if let Err(e) = pil.pas_mem_setup(TZ_PAS_MODEM_ID, HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
        return Err(record_err(PIL_STEP_MEM_SETUP, e));
    }

    // 2. Copy validated ELF PT_LOAD `.bXX` segments + zero-fill BSS tails + flush cache
    let mut loaded_segs = 0u16;
    let mut loaded_bytes = 0usize;
    for &(seg_idx, ptype, ppaddr, pfilesz, pmemsz, pflags) in segments {
        if ptype != PT_LOAD || (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH || pmemsz == 0 {
            continue;
        }
        let (rel_off, memsz) = plan_modem_segment_placement(
            min_paddr,
            ppaddr,
            pfilesz,
            pmemsz,
            reloc,
            HANOIP_MODEM_REGION_PHYS_BASE as u64,
            reg_size,
        )
        .map_err(|e| record_err(PIL_STEP_SEG_STREAM, e))?;
        let filesz = pfilesz as usize;
        if filesz > 0 {
            let mut copy_err: Option<IpcError> = None;
            let got = match stream_seg(seg_idx, filesz, &mut |off_in_seg, chunk| {
                if off_in_seg + chunk.len() > filesz {
                    copy_err = Some(IpcError::MsaBoundsInvalid);
                    return Err(IpcError::MsaBoundsInvalid);
                }
                pil.write_segment_chunk(rel_off + off_in_seg, chunk)
            }) {
                Ok(n) => n,
                Err(e) => {
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    return Err(record_err(PIL_STEP_SEG_STREAM, e));
                }
            };
            if let Some(e) = copy_err {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, e));
            }
            if got < filesz {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, IpcError::FirmwareLoadFailed));
            }
            loaded_bytes += got;
        }
        if memsz > filesz {
            if let Err(e) = pil.zero_segment_tail(rel_off + filesz, memsz - filesz) {
                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                return Err(record_err(PIL_STEP_SEG_STREAM, e));
            }
        }
        pil.flush_segment_range(rel_off, memsz);
        loaded_segs = loaded_segs.saturating_add(1);
    }

    // 3. TZ PAS AUTH_AND_RESET (`pas_id = 4`)
    if let Err(e) = pil.pas_auth_and_reset(TZ_PAS_MODEM_ID) {
        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
        return Err(record_err(PIL_STEP_AUTH_RESET, e));
    }
    Ok(ModemBootAction::BootedViaTzPas {
        segments_loaded: loaded_segs,
        bytes_loaded: loaded_bytes,
    })
}

/// Result of advancing a non-blocking incremental `ModemPilSession`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemPilStepResult {
    Continue { segments_loaded: u16, bytes_loaded: usize },
    Completed(ModemBootAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PilSessPhase {
    InitImage,
    MemSetup,
    LoadSegments,
    ZeroTailChunk,
    FlushRangeChunk,
    AuthAndReset,
    Done,
}

/// Incremental non-blocking TZ PAS Modem PIL loader that advances one tiny chunk or single SMC per tick
/// so UI touch polling never stalls during modem bring-up.
pub struct ModemPilSession {
    pub(super) phase: PilSessPhase,
    pub(super) min_paddr: u32,
    reloc: bool,
    segments: [(u16, u32, u32, u32, u32, u32); 64],
    seg_count: usize,
    cur_idx: usize,
    cur_rel_off: usize,
    cur_memsz: usize,
    cur_filesz: usize,
    seg_file_off: usize,
    chunk_off: usize,
    pub loaded_segs: u16,
    pub loaded_bytes: usize,
}

impl ModemPilSession {
    const SEG_CHUNK_BYTES: usize = 512 * 1024;
    const BSS_CHUNK_BYTES: usize = 1024 * 1024;
    const FLUSH_CHUNK_BYTES: usize = 2048 * 1024;

    pub fn new(segments: &[(u16, u32, u32, u32, u32, u32)]) -> Self {
        let mut copy = [(0u16, 0u32, 0u32, 0u32, 0u32, u32::default()); 64];
        let n = segments.len().min(64);
        copy[..n].copy_from_slice(&segments[..n]);
        Self {
            phase: PilSessPhase::InitImage,
            min_paddr: u32::MAX,
            reloc: false,
            segments: copy,
            seg_count: n,
            cur_idx: 0,
            cur_rel_off: 0,
            cur_memsz: 0,
            cur_filesz: 0,
            seg_file_off: 0,
            chunk_off: 0,
            loaded_segs: 0,
            loaded_bytes: 0,
        }
    }

    pub const fn is_done(&self) -> bool {
        matches!(self.phase, PilSessPhase::Done)
    }

    pub const fn needs_tz_shutdown(&self) -> bool {
        matches!(
            self.phase,
            PilSessPhase::MemSetup
                | PilSessPhase::LoadSegments
                | PilSessPhase::ZeroTailChunk
                | PilSessPhase::FlushRangeChunk
                | PilSessPhase::AuthAndReset
        )
    }

    pub const fn active_segment_load(&self) -> Option<(u16, usize, usize)> {
        if !matches!(self.phase, PilSessPhase::LoadSegments) || self.cur_idx >= self.seg_count {
            return None;
        }
        let (seg_idx, ptype, _, pfilesz, pmemsz, pflags) = self.segments[self.cur_idx];
        const PT_LOAD: u32 = 1;
        const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
        const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
        if ptype == PT_LOAD
            && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH
            && pmemsz > 0
            && self.seg_file_off < (pfilesz as usize)
        {
            Some((seg_idx, self.seg_file_off, pfilesz as usize))
        } else {
            None
        }
    }

    pub const fn phase_diag_label(&self) -> &'static str {
        match self.phase {
            PilSessPhase::InitImage => "PIL: INIT_IMAGE SMC",
            PilSessPhase::MemSetup => "PIL: MEM_SETUP SMC",
            PilSessPhase::LoadSegments => "PIL: LOADING SEGMENTS",
            PilSessPhase::ZeroTailChunk => "PIL: ZEROING BSS TAIL",
            PilSessPhase::FlushRangeChunk => "PIL: FLUSHING CACHE",
            PilSessPhase::AuthAndReset => "PIL: AUTH_AND_RESET SMC",
            PilSessPhase::Done => "PIL: DONE",
        }
    }

    pub fn step<B, P, F>(
        &mut self,
        smem_bus: &B,
        pil: &mut P,
        mdt_bytes: &[u8],
        mut stream_seg: F,
    ) -> Result<ModemPilStepResult, IpcError>
    where
        B: SmemHwBus,
        P: ModemPilBackend,
        F: FnMut(u16, usize, usize, usize, &mut dyn FnMut(usize, &[u8]) -> Result<(), IpcError>) -> Result<usize, IpcError>,
    {
        const PT_LOAD: u32 = 1;
        const QCOM_MDT_TYPE_MASK: u32 = 0x0700_0000;
        const QCOM_MDT_TYPE_HASH: u32 = 0x0200_0000;
        const QCOM_MDT_RELOCATABLE: u32 = 0x0800_0000;

        let record_err = |step: u8, seg_idx: u16, e: IpcError| -> IpcError {
            LAST_PIL_FAIL_STEP.store(step, Ordering::Release);
            if let IpcError::TzSmcDenied(code) = e {
                LAST_PIL_SMC_ERR.store(code, Ordering::Release);
            }
            let packed = ((e.err_code() as u32) << 16) | (seg_idx as u32);
            LAST_PIL_IPC_ERR.store(packed, Ordering::Release);
            e
        };

        match self.phase {
            PilSessPhase::InitImage => {
                emit_pil_trace("PIL I0: DET+SUPP");
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_PAS_UNSUP, Ordering::Release);
                let (runtime_state, _, _) = detect_modem_runtime_state(smem_bus);
                match runtime_state {
                    ModemRuntimeState::ModemOnline => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::SkippedAlreadyOnline));
                    }
                    ModemRuntimeState::PendingSubsystemStart => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::DeferredStillStarting));
                    }
                    ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::SmemUnavailable));
                    }
                    ModemRuntimeState::ModemCrashed(code) => {
                        self.phase = PilSessPhase::Done;
                        return Ok(ModemPilStepResult::Completed(ModemBootAction::ModemCrashed(code)));
                    }
                    ModemRuntimeState::ModemOffline => {}
                }

                LAST_PIL_FAIL_STEP.store(0, Ordering::Release);
                LAST_PIL_SMC_ERR.store(0, Ordering::Release);
                LAST_PIL_IPC_ERR.store(0, Ordering::Release);

                if !pil.query_pas_supported(TZ_PAS_MODEM_ID) {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_PAS_UNSUP, 0, IpcError::TzSmcDenied(-1)));
                }
                emit_pil_trace("PIL I1: SCAN PHDRS");
                let reg_size = pil.region_size() as u64;
                if !validate_modem_carveout_bounds(HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_CARVEOUT_BOUNDS, 0, IpcError::MsaBoundsInvalid));
                }

                let mut min_paddr = u32::MAX;
                let mut reloc = false;
                let mut loadable_count = 0usize;
                let mut has_hash_seg = false;
                for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in &self.segments[..self.seg_count] {
                    if (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        has_hash_seg = true;
                    }
                    if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        if pfilesz > pmemsz {
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::MsaBoundsInvalid));
                        }
                        if ppaddr < min_paddr {
                            min_paddr = ppaddr;
                        }
                        if (pflags & QCOM_MDT_RELOCATABLE) != 0 {
                            reloc = true;
                        }
                        loadable_count += 1;
                    }
                }
                if loadable_count == 0 || !has_hash_seg || mdt_bytes.len() < 52 {
                    self.phase = PilSessPhase::Done;
                    return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::FirmwareLoadFailed));
                }
                let mut placed_spans = [(0usize, 0usize); 64];
                let mut placed_cnt = 0usize;
                for &(_, ptype, ppaddr, pfilesz, pmemsz, pflags) in &self.segments[..self.seg_count] {
                    if ptype == PT_LOAD && (pflags & QCOM_MDT_TYPE_MASK) != QCOM_MDT_TYPE_HASH && pmemsz > 0 {
                        let (rel_off, memsz) = plan_modem_segment_placement(
                            min_paddr,
                            ppaddr,
                            pfilesz,
                            pmemsz,
                            reloc,
                            HANOIP_MODEM_REGION_PHYS_BASE as u64,
                            reg_size,
                        )
                        .map_err(|e| {
                            self.phase = PilSessPhase::Done;
                            record_err(PIL_STEP_PHDR_BOUNDS, 0, e)
                        })?;
                        let end = rel_off + memsz;
                        for &(s0, e0) in &placed_spans[..placed_cnt] {
                            if s0 < end && rel_off < e0 {
                                self.phase = PilSessPhase::Done;
                                return Err(record_err(PIL_STEP_PHDR_BOUNDS, 0, IpcError::MsaBoundsInvalid));
                            }
                        }
                        if placed_cnt < placed_spans.len() {
                            placed_spans[placed_cnt] = (rel_off, end);
                            placed_cnt += 1;
                        }
                    }
                }
                self.min_paddr = min_paddr;
                self.reloc = reloc;

                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_STAGE_MDT, Ordering::Release);
                let mdt_phys = pil.stage_mdt_and_get_phys(mdt_bytes).map_err(|e| {
                    self.phase = PilSessPhase::Done;
                    record_err(PIL_STEP_STAGE_MDT, 0, e)
                })?;
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_INIT_IMAGE, Ordering::Release);
                pil.pas_init_image(TZ_PAS_MODEM_ID, mdt_phys).map_err(|e| {
                    self.phase = PilSessPhase::Done;
                    record_err(PIL_STEP_INIT_IMAGE, 0, e)
                })?;
                self.phase = PilSessPhase::MemSetup;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::MemSetup => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_MEM_SETUP, Ordering::Release);
                let reg_size = pil.region_size() as u64;
                if let Err(e) = pil.pas_mem_setup(TZ_PAS_MODEM_ID, HANOIP_MODEM_REGION_PHYS_BASE as u64, reg_size) {
                    let recorded = record_err(PIL_STEP_MEM_SETUP, 0, e);
                    let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                    self.phase = PilSessPhase::Done;
                    return Err(recorded);
                }
                self.phase = PilSessPhase::LoadSegments;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::LoadSegments => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_SEG_STREAM, Ordering::Release);
                let reg_size = pil.region_size() as u64;
                while self.cur_idx < self.seg_count {
                    let (seg_idx, ptype, ppaddr, pfilesz, pmemsz, pflags) = self.segments[self.cur_idx];
                    if ptype != PT_LOAD || (pflags & QCOM_MDT_TYPE_MASK) == QCOM_MDT_TYPE_HASH || pmemsz == 0 {
                        self.cur_idx += 1;
                        self.seg_file_off = 0;
                        continue;
                    }
                    let (rel_off, memsz) = plan_modem_segment_placement(
                        self.min_paddr,
                        ppaddr,
                        pfilesz,
                        pmemsz,
                        self.reloc,
                        HANOIP_MODEM_REGION_PHYS_BASE as u64,
                        reg_size,
                    )
                    .map_err(|e| {
                        self.phase = PilSessPhase::Done;
                        record_err(PIL_STEP_SEG_STREAM, seg_idx, e)
                    })?;
                    let filesz = pfilesz as usize;
                    if self.seg_file_off < filesz {
                        let start_off = self.seg_file_off;
                        let take = (filesz - start_off).min(Self::SEG_CHUNK_BYTES);
                        let mut copy_err: Option<IpcError> = None;
                        let got = match stream_seg(
                            seg_idx,
                            start_off,
                            take,
                            filesz,
                            &mut |off_in_seg, chunk| {
                                if off_in_seg < start_off || off_in_seg + chunk.len() > filesz {
                                    copy_err = Some(IpcError::MsaBoundsInvalid);
                                    return Err(IpcError::MsaBoundsInvalid);
                                }
                                if let Err(e) = pil.write_segment_chunk(rel_off + off_in_seg, chunk) {
                                    copy_err = Some(e);
                                    return Err(e);
                                }
                                Ok(())
                            },
                        ) {
                            Ok(n) => n,
                            Err(e) => {
                                let final_err = copy_err.unwrap_or(e);
                                let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                                pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                                LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                                self.phase = PilSessPhase::Done;
                                return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, final_err));
                            }
                        };
                        if let Some(e) = copy_err {
                            let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                            pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                            LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, e));
                        }
                        if got < take {
                            let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                            pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                            LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                            self.phase = PilSessPhase::Done;
                            return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, IpcError::FirmwareLoadFailed));
                        }
                        self.seg_file_off += got;
                        self.loaded_bytes += got;
                        if self.seg_file_off < filesz {
                            return Ok(ModemPilStepResult::Continue {
                                segments_loaded: self.loaded_segs,
                                bytes_loaded: self.loaded_bytes,
                            });
                        }
                    }
                    self.cur_rel_off = rel_off;
                    self.cur_memsz = memsz;
                    self.cur_filesz = filesz;
                    self.chunk_off = 0;
                    self.seg_file_off = 0;
                    if memsz > filesz {
                        self.phase = PilSessPhase::ZeroTailChunk;
                    } else {
                        self.phase = PilSessPhase::FlushRangeChunk;
                    }
                    return Ok(ModemPilStepResult::Continue {
                        segments_loaded: self.loaded_segs,
                        bytes_loaded: self.loaded_bytes,
                    });
                }
                self.phase = PilSessPhase::AuthAndReset;
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::ZeroTailChunk => {
                let tail_len = self.cur_memsz - self.cur_filesz;
                let step = (tail_len - self.chunk_off).min(Self::BSS_CHUNK_BYTES);
                if step > 0 {
                    if let Err(e) = pil.zero_segment_tail(self.cur_rel_off + self.cur_filesz + self.chunk_off, step) {
                        let seg_idx = self.segments[self.cur_idx].0;
                        let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                        LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                        self.phase = PilSessPhase::Done;
                        return Err(record_err(PIL_STEP_SEG_STREAM, seg_idx, e));
                    }
                    self.chunk_off += step;
                }
                if self.chunk_off >= tail_len {
                    self.chunk_off = 0;
                    self.phase = PilSessPhase::FlushRangeChunk;
                }
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::FlushRangeChunk => {
                let step = (self.cur_memsz - self.chunk_off).min(Self::FLUSH_CHUNK_BYTES);
                if step > 0 {
                    pil.flush_segment_range(self.cur_rel_off + self.chunk_off, step);
                    self.chunk_off += step;
                }
                if self.chunk_off >= self.cur_memsz {
                    self.loaded_segs = self.loaded_segs.saturating_add(1);
                    self.cur_idx += 1;
                    self.phase = if self.cur_idx < self.seg_count {
                        PilSessPhase::LoadSegments
                    } else {
                        PilSessPhase::AuthAndReset
                    };
                }
                Ok(ModemPilStepResult::Continue {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                })
            }
            PilSessPhase::AuthAndReset => {
                LAST_PIL_ACTIVE_STEP.store(PIL_STEP_AUTH_RESET, Ordering::Release);
                if let Err(e) = pil.pas_auth_and_reset(TZ_PAS_MODEM_ID) {
                    let recorded = record_err(PIL_STEP_AUTH_RESET, 0, e);
                    let saved_fid = LAST_PIL_SMC_FID.load(Ordering::Acquire);
                    pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
                    LAST_PIL_SMC_FID.store(saved_fid, Ordering::Release);
                    self.phase = PilSessPhase::Done;
                    return Err(recorded);
                }
                self.phase = PilSessPhase::Done;
                Ok(ModemPilStepResult::Completed(ModemBootAction::BootedViaTzPas {
                    segments_loaded: self.loaded_segs,
                    bytes_loaded: self.loaded_bytes,
                }))
            }
            PilSessPhase::Done => Ok(ModemPilStepResult::Completed(ModemBootAction::BootedViaTzPas {
                segments_loaded: self.loaded_segs,
                bytes_loaded: self.loaded_bytes,
            })),
        }
    }
}

/// Hardware TZ PAS + `modem_region@8b000000` PIL backend for Moto G60 (`hanoip`).
#[cfg(not(test))]
pub struct Sm7150ModemPilBackend;

#[cfg(not(test))]
#[repr(C, align(16384))]
struct AlignedMdtStage([u8; 65536]);

#[cfg(not(test))]
static mut MDT_STAGE_BUFFER: AlignedMdtStage = AlignedMdtStage([0u8; 65536]);

#[cfg(not(test))]
#[inline(never)]
fn smc_call_raw(fid: u64, arginfo: u64, a0: u64, a1: u64, a2: u64) -> Result<u64, IpcError> {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut cur_fid = if PREFER_SMC64.load(Ordering::Acquire) {
            fid | 0x4000_0000
        } else {
            fid
        };
        let mut tried_alt_conv = false;
        let mut session_id: u64 = 0;
        let smc_freq: u64;
        let smc_t0: u64;
        core::arch::asm!(
            "mrs {f}, cntfrq_el0",
            "mrs {c}, cntpct_el0",
            f = out(reg) smc_freq,
            c = out(reg) smc_t0,
            options(nomem, nostack)
        );
        let max_wait_ticks = smc_freq.saturating_mul(3); // Up to 3 s for TZ RSA + MSS auth/reset retries
        for retry_idx in 0..65_536usize {
            LAST_PIL_SMC_FID.store(cur_fid, Ordering::Release);
            let ret0: i64;
            let ret1: u64;
            let x2_v = a0;
            let x3_v = a1;
            let x4_v = a2;
            let x5_v: u64 = 0;
            let x7_v: u64 = 0;
            // SAFETY: SMCCC QTI SCM requires `x0..x7` explicitly bound via `inout` so retries
            // after `QCOM_SCM_INTERRUPTED` (`ret0 == 1`) reload clobbered registers and preserve `x6` session_id;
            // `x8..x17` + flags must be marked clobbered per AAPCS64/SMCCC when entering QHEE/TZ.
            core::arch::asm!(
                "dsb sy",
                "smc #0",
                inout("x0") cur_fid => ret0,
                inout("x1") arginfo => ret1,
                inout("x2") x2_v => _,
                inout("x3") x3_v => _,
                inout("x4") x4_v => _,
                inout("x5") x5_v => _,
                inout("x6") session_id => session_id,
                inout("x7") x7_v => _,
                lateout("x8") _,
                lateout("x9") _,
                lateout("x10") _,
                lateout("x11") _,
                lateout("x12") _,
                lateout("x13") _,
                lateout("x14") _,
                lateout("x15") _,
                lateout("x16") _,
                lateout("x17") _,
                options(nostack)
            );
            if ret0 == 0 {
                return Ok(ret1);
            }
            if ret0 == 1 {
                if (retry_idx & 0x3F) == 0 {
                    crate::hal::platform::qcom_watchdog::pet();
                }
                if max_wait_ticks > 0 {
                    let now_c: u64;
                    core::arch::asm!("mrs {}, cntpct_el0", out(reg) now_c, options(nomem, nostack));
                    if now_c.wrapping_sub(smc_t0) >= max_wait_ticks {
                        return Err(IpcError::TzSmcDenied(1));
                    }
                }
                continue;
            }
            if !tried_alt_conv && (ret0 == -1 || ret0 == -3 || ret0 == -4 || ret0 == -5) {
                tried_alt_conv = true;
                cur_fid ^= 0x4000_0000;
                session_id = 0;
                continue;
            }
            return Err(IpcError::TzSmcDenied(ret0));
        }
        Err(IpcError::TzSmcDenied(1))
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (fid, arginfo, a0, a1, a2);
        Err(IpcError::TzSmcDenied(-38))
    }
}

#[cfg(not(test))]
fn translate_el1_va_to_pa(va: usize) -> Option<u64> {
    #[cfg(target_arch = "aarch64")]
    {
        crate::interrupts::without_interrupts(|| {
            let par: u64;
            // SAFETY: `at s1e1r` queries the current EL1 stage-1 translation table non-destructively.
            unsafe {
                core::arch::asm!(
                    "at s1e1r, {va}",
                    "isb",
                    "mrs {par}, par_el1",
                    va = in(reg) va,
                    par = out(reg) par,
                    options(nomem, nostack)
                );
            }
            if (par & 1) != 0 {
                None
            } else {
                Some((par & 0x0000_FFFF_FFFF_F000) | ((va as u64) & 0xFFF))
            }
        })
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = va;
        None
    }
}

/// Reads and votes SM7150 GCC CE1 (`gcc_ce1_ahb/axi/clk`, bits 3/4/5) + Boot ROM (`bit 10`) +
/// PRNG (`gcc_prng_ahb_clk`, bit 13) in `GCC_APCS_CLOCK_BRANCH_ENA_VOTE` (`0x0015_2004`)
/// per `gcc-sm7150.c` before TZ PIL crypto verification (`PAS_INIT_IMAGE`).
#[cfg(not(test))]
pub fn ensure_sm7150_crypto_prng_clocks() -> (u32, u32, u32, u32) {
    const GCC_BASE: usize = 0x0010_0000;
    const GCC_APCS_VOTE_0: usize = GCC_BASE + 0x52004;
    const GCC_CE1_CBCR: usize = GCC_BASE + 0x41004;
    const GCC_CE1_AXI_CBCR: usize = GCC_BASE + 0x41008;
    const GCC_CE1_AHB_CBCR: usize = GCC_BASE + 0x4100C;
    const GCC_PRNG_AHB_CBCR: usize = GCC_BASE + 0x34004;
    const CLK_OFF: u32 = 1 << 31;
    const VOTE_MASK: u32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 10) | (1 << 13);

    if !APCS_IPC_MAPPED.load(Ordering::Acquire) {
        return (0, 0, 0, 0);
    }
    let dm = crate::mm::PHYS_DIRECT_MAP;
    // SAFETY: `0x0010_0000..0x0016_0000` is mapped DEVICE_MMIO in TTBR1 on `hanoip`.
    let (v_before, v_after, ce1, prng) = unsafe {
        let before = core::ptr::read_volatile((dm + GCC_APCS_VOTE_0) as *const u32);
        core::ptr::write_volatile((dm + GCC_APCS_VOTE_0) as *mut u32, before | VOTE_MASK);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        let mut c1 = core::ptr::read_volatile((dm + GCC_CE1_CBCR) as *const u32);
        let mut c_axi = core::ptr::read_volatile((dm + GCC_CE1_AXI_CBCR) as *const u32);
        let mut c_ahb = core::ptr::read_volatile((dm + GCC_CE1_AHB_CBCR) as *const u32);
        let mut p0 = core::ptr::read_volatile((dm + GCC_PRNG_AHB_CBCR) as *const u32);
        for _ in 0..1_000 {
            c1 = core::ptr::read_volatile((dm + GCC_CE1_CBCR) as *const u32);
            c_axi = core::ptr::read_volatile((dm + GCC_CE1_AXI_CBCR) as *const u32);
            c_ahb = core::ptr::read_volatile((dm + GCC_CE1_AHB_CBCR) as *const u32);
            p0 = core::ptr::read_volatile((dm + GCC_PRNG_AHB_CBCR) as *const u32);
            if ((c1 | c_axi | c_ahb | p0) & CLK_OFF) == 0 {
                break;
            }
            core::hint::spin_loop();
        }
        let after = core::ptr::read_volatile((dm + GCC_APCS_VOTE_0) as *const u32);
        let ce1_packed = (c1 & 0xFFFF_FFF8)
            | (if (c1 & CLK_OFF) == 0 { 1 } else { 0 })
            | (if (c_axi & CLK_OFF) == 0 { 2 } else { 0 })
            | (if (c_ahb & CLK_OFF) == 0 { 4 } else { 0 });
        (before, after, ce1_packed, p0)
    };
    LAST_PIL_GCC_BEFORE.store(v_before, Ordering::Release);
    LAST_PIL_GCC_AFTER.store(v_after, Ordering::Release);
    LAST_PIL_CE1_CBCR.store(ce1, Ordering::Release);
    LAST_PIL_PRNG_CBCR.store(prng, Ordering::Release);
    (v_before, v_after, ce1, prng)
}

#[cfg(not(test))]
impl ModemPilBackend for Sm7150ModemPilBackend {
    fn region_size(&self) -> usize {
        HANOIP_MODEM_REGION_SIZE
    }

    fn query_pas_supported(&self, pas_id: u64) -> bool {
        smc_call_raw(SCM_SMC_PAS_IS_SUPPORTED, 1, pas_id, 0, 0).is_ok_and(|v| v != 0)
            || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE, 0, 0)
                .is_ok_and(|v| v != 0)
    }

    fn stage_mdt_and_get_phys(&mut self, mdt_bytes: &[u8]) -> Result<u64, IpcError> {
        emit_pil_trace("PIL I2: STAGE ALLOC");
        if mdt_bytes.is_empty() || mdt_bytes.len() > 131_072 {
            return Err(IpcError::NoSpace);
        }
        LAST_PIL_META_LEN.store(mdt_bytes.len() as u32, Ordering::Release);
        let hash_w0 = if mdt_bytes.len() >= 52 {
            let phoff = u32::from_le_bytes([mdt_bytes[28], mdt_bytes[29], mdt_bytes[30], mdt_bytes[31]]) as usize;
            let phent = u16::from_le_bytes([mdt_bytes[42], mdt_bytes[43]]) as usize;
            let phnum = u16::from_le_bytes([mdt_bytes[44], mdt_bytes[45]]) as usize;
            let h_off = phoff.saturating_add(phnum.saturating_mul(phent));
            if h_off + 4 <= mdt_bytes.len() {
                u32::from_le_bytes([mdt_bytes[h_off], mdt_bytes[h_off + 1], mdt_bytes[h_off + 2], mdt_bytes[h_off + 3]])
            } else {
                0
            }
        } else {
            0
        };
        LAST_PIL_HASH_W0.store(hash_w0, Ordering::Release);

        // Allocate clean, zero-filled contiguous 16 KiB DMA frames from `FRAME_ALLOCATOR`
        // outside static kernel `.bss` (`0x801C_0000`), matching Linux `dma_alloc_coherent`.
        let pages_needed = mdt_bytes.len().div_ceil(16384);
        let staged_alloc = {
            let prev = STAGED_MDT_ALLOC.load(Ordering::Acquire);
            let prev_phys = (prev & 0x0000_FFFF_FFFF_FFFF) as usize;
            let prev_pages = (prev >> 48) as usize;
            if prev != 0 && prev_pages >= pages_needed {
                Some((prev_phys, prev_pages))
            } else {
                let mut alloc = crate::mm::FRAME_ALLOCATOR.lock_irqsave();
                if prev != 0 && prev_pages > 0 {
                    for p in 0..prev_pages {
                        let _ = alloc.free_frame(crate::mm::frame::PhysFrame::from_addr(prev_phys + p * 16384));
                    }
                    STAGED_MDT_ALLOC.store(0, Ordering::Release);
                }
                match alloc.alloc_contiguous_frames(pages_needed) {
                    Ok(frame) => {
                        let phys = frame.addr();
                        let packed = ((pages_needed as u64) << 48) | ((phys as u64) & 0x0000_FFFF_FFFF_FFFF);
                        STAGED_MDT_ALLOC.store(packed, Ordering::Release);
                        Some((phys, pages_needed))
                    }
                    Err(_) => None,
                }
            }
        };

        let (va_base, total_span) = if let Some((phys, pages)) = staged_alloc {
            (crate::mm::page_table::phys_to_kernel_ptr::<u8>(phys), pages * 16384)
        } else {
            if mdt_bytes.len() > 65536 {
                return Err(IpcError::NoSpace);
            }
            // SAFETY: Single-threaded boot/wireless bring-up fallback when frame pool is not initialized.
            (unsafe { core::ptr::addr_of_mut!(MDT_STAGE_BUFFER.0) as *mut u8 }, 65536)
        };

        // SAFETY: Zero-fill full 16 KiB frame span and copy bounded `mdt_bytes.len() <= total_span`.
        emit_pil_trace("PIL I3: COPY+TRANSL");
        unsafe {
            core::ptr::write_bytes(va_base, 0, total_span);
            core::ptr::copy_nonoverlapping(mdt_bytes.as_ptr(), va_base, mdt_bytes.len());
        }
        let va = va_base as usize;
        let p0 = translate_el1_va_to_pa(va).ok_or(IpcError::MsaBoundsInvalid)?;
        if p0 < 0x4000_0000 {
            return Err(IpcError::MsaBoundsInvalid);
        }
        // Verify physical contiguity at 4 KiB page granularity across the entire zero-padded span before TZ SMC.
        let mut off = 4096usize;
        while off < total_span {
            let pn = translate_el1_va_to_pa(va + off).ok_or(IpcError::MsaBoundsInvalid)?;
            if pn != p0 + off as u64 {
                return Err(IpcError::MsaBoundsInvalid);
            }
            off += 4096;
        }
        LAST_PIL_MDT_PA.store(p0, Ordering::Release);
        emit_pil_trace("PIL I4: DC CIVAC");
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Clean + invalidate D-cache lines across full zero-padded span to PoC for TrustZone RW DMA coherency.
        unsafe {
            let mut c = 0usize;
            while c < total_span {
                core::arch::asm!("dc civac, {0}", in(reg) (va + c), options(nostack, preserves_flags));
                c += 64;
            }
            core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
        }
        Ok(p0)
    }

    fn pas_init_image(&mut self, pas_id: u64, metadata_phys: u64) -> Result<(), IpcError> {
        let fid = if PREFER_SMC64.load(Ordering::Acquire) {
            SCM_SMC_PAS_INIT_IMAGE | 0x4000_0000
        } else {
            SCM_SMC_PAS_INIT_IMAGE
        };
        LAST_PIL_SMC_FID.store(fid, Ordering::Release);
        let _ = ensure_sm7150_crypto_prng_clocks();
        if !ALLOW_MODEM_PAS_SMC.load(Ordering::Acquire) {
            return Err(IpcError::TzSmcDenied(-99));
        }
        emit_pil_trace("PIL I5: SMC PAS_INIT");
        let res = crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_INIT_IMAGE, SCM_ARGS_PAS_INIT_IMAGE, pas_id, metadata_phys, 0)
        })
        .map(|_| ());
        emit_pil_trace("PIL I6: SMC RETURNED");
        res
    }

    fn pas_mem_setup(&mut self, pas_id: u64, phys_base: u64, size: u64) -> Result<(), IpcError> {
        crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_MEM_SETUP, SCM_ARGS_PAS_MEM_SETUP, pas_id, phys_base, size)
        })
        .map(|_| ())
    }

    fn write_segment_chunk(&mut self, rel_off: usize, data: &[u8]) -> Result<(), IpcError> {
        if !MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if rel_off.checked_add(data.len()).map_or(true, |e| e > HANOIP_MODEM_REGION_SIZE) {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let dst = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
        let mut i = 0usize;
        let n = data.len();
        while i < n && ((dst + i) & 7) != 0 {
            // SAFETY: `MODEM_PIL_REGION_MAPPED` maps `0x8B00_0000..0x9340_0000` under `NOMAP_SHMEM_VA_BASE`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, data[i]) };
            i += 1;
        }
        while i + 8 <= n {
            if (i & 0xFFFF) < 8 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            let word = u64::from_le_bytes([
                data[i],
                data[i + 1],
                data[i + 2],
                data[i + 3],
                data[i + 4],
                data[i + 5],
                data[i + 6],
                data[i + 7],
            ]);
            // SAFETY: `(dst + i)` is 8-byte aligned and within `0x8B00_0000..0x9340_0000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u64, word) };
            i += 8;
        }
        while i < n {
            // SAFETY: Remaining tail byte within bounds.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, data[i]) };
            i += 1;
        }
        Ok(())
    }

    fn zero_segment_tail(&mut self, rel_off: usize, len: usize) -> Result<(), IpcError> {
        if !MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) {
            return Err(IpcError::RegionUnmapped);
        }
        if rel_off.checked_add(len).map_or(true, |e| e > HANOIP_MODEM_REGION_SIZE) {
            return Err(IpcError::MsaBoundsInvalid);
        }
        let dst = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
        let mut i = 0usize;
        while i < len && ((dst + i) & 7) != 0 {
            // SAFETY: Bounds verified strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, 0) };
            i += 1;
        }
        while i + 8 <= len {
            #[cfg(not(test))]
            if (i & 0xFFFF) < 8 {
                crate::hal::platform::qcom_watchdog::pet();
            }
            // SAFETY: `(dst + i)` is 8-byte aligned and strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u64, 0) };
            i += 8;
        }
        while i < len {
            // SAFETY: Bounds verified strictly within `modem_region@8b000000`.
            unsafe { core::ptr::write_volatile((dst + i) as *mut u8, 0) };
            i += 1;
        }
        Ok(())
    }

    fn flush_segment_range(&self, rel_off: usize, len: usize) {
        #[cfg(target_arch = "aarch64")]
        if MODEM_PIL_REGION_MAPPED.load(Ordering::Acquire) && rel_off + len <= HANOIP_MODEM_REGION_SIZE {
            let va_start = crate::mm::page_table::NOMAP_SHMEM_VA_BASE + HANOIP_MODEM_REGION_PHYS_BASE + rel_off;
            let start_line = va_start & !63usize;
            let end_line = (va_start + len + 63) & !63usize;
            // SAFETY: Clean + invalidate D-cache lines covering full range before TZ signature verification.
            unsafe {
                let mut c = start_line;
                while c < end_line {
                    #[cfg(not(test))]
                    if ((c - start_line) & 0xFFFF) == 0 {
                        crate::hal::platform::qcom_watchdog::pet();
                    }
                    core::arch::asm!("dc civac, {0}", in(reg) c, options(nostack, preserves_flags));
                    c += 64;
                }
                core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
            }
        }
        #[cfg(not(target_arch = "aarch64"))]
        let _ = (rel_off, len);
    }

    fn pas_auth_and_reset(&mut self, pas_id: u64) -> Result<(), IpcError> {
        let _ = ensure_sm7150_crypto_prng_clocks();
        crate::hal::platform::qcom_watchdog::pet();
        let res = crate::interrupts::without_interrupts(|| {
            smc_call_raw(SCM_SMC_PAS_AUTH_AND_RESET, SCM_ARGS_PAS_AUTH_RESET, pas_id, 0, 0)
        })
        .map(|_| ());
        crate::hal::platform::qcom_watchdog::pet();
        res
    }

    fn pas_shutdown_on_failure(&mut self, pas_id: u64) {
        let _ = smc_call_raw(SCM_SMC_PAS_SHUTDOWN, SCM_ARGS_PAS_SHUTDOWN, pas_id, 0, 0);
    }
}

/// Executes bounded read-only TZ PAS support query (`SCM_SMC_PAS_IS_SUPPORTED`) for any QTI `pas_id`
/// (e.g. `1` = ADSP, `4` = Modem, `6` = CDSP, `9` = Venus).
#[cfg(not(test))]
pub fn abort_active_modem_pil_if_needed(sess: &ModemPilSession) {
    if sess.needs_tz_shutdown() {
        let mut pil = Sm7150ModemPilBackend;
        pil.pas_shutdown_on_failure(TZ_PAS_MODEM_ID);
    }
}

#[cfg(not(test))]
pub fn query_tz_pas_supported(pas_id: u64) -> bool {
    if smc_call_raw(
        SCM_SMC_INFO_IS_CALL_AVAIL | 0x4000_0000,
        1,
        SCM_SMC_PAS_INIT_IMAGE | 0x4000_0000,
        0,
        0,
    )
    .is_ok_and(|v| v != 0)
        || smc_call_raw(
            SCM_SMC_INFO_IS_CALL_AVAIL | 0x4000_0000,
            1,
            SCM_SMC_PAS_INIT_IMAGE & 0x0FFF_FFFF,
            0,
            0,
        )
        .is_ok_and(|v| v != 0)
    {
        PREFER_SMC64.store(true, Ordering::Release);
    }
    smc_call_raw(SCM_SMC_PAS_IS_SUPPORTED, 1, pas_id, 0, 0).is_ok_and(|v| v != 0)
        || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE, 0, 0)
            .is_ok_and(|v| v != 0)
        || smc_call_raw(SCM_SMC_INFO_IS_CALL_AVAIL, 1, SCM_SMC_PAS_INIT_IMAGE & 0x0FFF_FFFF, 0, 0)
            .is_ok_and(|v| v != 0)
}

#[cfg(test)]
pub fn query_tz_pas_supported(_pas_id: u64) -> bool {
    false
}

/// Executes bounded read-only TZ PAS support query for Modem (`pas_id = 4`).
#[cfg(not(test))]
pub fn query_tz_pas_modem_supported() -> bool {
    query_tz_pas_supported(TZ_PAS_MODEM_ID)
}
