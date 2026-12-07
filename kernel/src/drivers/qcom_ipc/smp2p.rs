//! SMP2P (`$PMS`) shared state flags and modem runtime state detection.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Smp2pSummary {
    pub valid: bool,
    pub valid_entries: u16,
    pub slave_state: u32,
    pub wlan_state: u32,
}

impl Smp2pSummary {
    pub const fn empty() -> Self {
        Self {
            valid: false,
            valid_entries: 0,
            slave_state: 0,
            wlan_state: 0,
        }
    }

    pub const fn is_slave_fatal(&self) -> bool {
        self.valid && (self.slave_state & 0x1) != 0
    }

    pub const fn is_slave_ready(&self) -> bool {
        self.valid && (self.slave_state & 0x6) != 0
    }

    pub const fn is_wlan_fatal(&self) -> bool {
        self.valid && (self.wlan_state & 0x1) != 0
    }
}

pub fn parse_smp2p_item<B: SmemHwBus>(bus: &B, span: SmemItemSpan) -> Result<Smp2pSummary, IpcError> {
    if span.size < 20 {
        return Err(IpcError::InvalidFrame);
    }
    let mut hdr = [0u8; 20];
    bus.read_bytes(span.offset, &mut hdr)?;
    if le32(&hdr, 0) != SMP2P_MAGIC {
        return Err(IpcError::InvalidSmemHeader);
    }
    let total_entries = le16(&hdr, 12).min(16);
    let valid_entries = le16(&hdr, 14).min(total_entries);
    let mut out = Smp2pSummary {
        valid: true,
        valid_entries,
        slave_state: 0,
        wlan_state: 0,
    };

    for i in 0..valid_entries as usize {
        let eoff = 20 + i * 20;
        if eoff + 20 > span.size {
            break;
        }
        let mut entry = [0u8; 20];
        bus.read_bytes(span.offset + eoff, &mut entry)?;
        let val = le32(&entry, 16);
        let name = &entry[0..16];
        if name.starts_with(b"slave-kernel\0") {
            out.slave_state = val;
        } else if name.starts_with(b"wlan\0") {
            out.wlan_state = val;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemRuntimeState {
    Unprobed,
    SmemUnavailable,
    ModemOffline,
    ModemOnline,
    ModemCrashed(u32),
    PendingSubsystemStart,
}

impl ModemRuntimeState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unprobed => "UNPROBED",
            Self::SmemUnavailable => "SMEM UNAVAILABLE",
            Self::ModemOffline => "MODEM OFFLINE",
            Self::ModemOnline => "MODEM ONLINE",
            Self::ModemCrashed(_) => "MODEM CRASHED",
            Self::PendingSubsystemStart => "PENDING SUBSYSTEM START",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModemOwnership {
    AblPrebooted,
    IndosPilStarted,
    IndosPilRequired,
    SubsystemStarting,
    Indeterminate,
}

impl ModemOwnership {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AblPrebooted => "ABL PRE-BOOTED",
            Self::IndosPilStarted => "INDOS TZ PAS BOOTED",
            Self::IndosPilRequired => "INDOS PIL REQUIRED",
            Self::SubsystemStarting => "MODEM STARTING",
            Self::Indeterminate => "INDETERMINATE",
        }
    }
}

pub const fn resolve_modem_ownership(
    state: ModemRuntimeState,
    booted_by_indos: bool,
    fw_available: bool,
    pas_supported: bool,
) -> ModemOwnership {
    match state {
        ModemRuntimeState::ModemOnline => {
            if booted_by_indos {
                ModemOwnership::IndosPilStarted
            } else {
                ModemOwnership::AblPrebooted
            }
        }
        ModemRuntimeState::PendingSubsystemStart => ModemOwnership::SubsystemStarting,
        ModemRuntimeState::ModemOffline => {
            if fw_available && pas_supported {
                ModemOwnership::IndosPilRequired
            } else {
                ModemOwnership::Indeterminate
            }
        }
        ModemRuntimeState::Unprobed
        | ModemRuntimeState::SmemUnavailable
        | ModemRuntimeState::ModemCrashed(_) => ModemOwnership::Indeterminate,
    }
}

/// Inspects SMEM global header, `$TOC`, `APPS<->MODEM` partition, SMP2P (`0x1AC`), and GLINK items (`478..480`)
/// to determine whether ABL/earlier stage already booted the modem DSP, whether it is mid-startup, or offline.
pub fn diagnose_smem_state<B: SmemHwBus>(bus: &B) -> &'static str {
    let global = match probe_smem_global_status(bus) {
        Ok(g) => g,
        Err(IpcError::RegionUnmapped) => return "SMEM NOMAP UNMAPPED",
        Err(_) => return "SMEM GLBL HDR ERR",
    };
    let toc = match probe_smem_toc_via_bus(bus) {
        Ok(t) => t,
        Err(IpcError::RegionUnmapped) => return "SMEM NOMAP UNMAPPED",
        Err(IpcError::InvalidSmemHeader) => return "SMEM $TOC NO MAGIC/HDR",
        Err(IpcError::SmemBoundsOverflow) => return "SMEM $TOC BOUNDS/OVLP",
        Err(_) => return "SMEM $TOC READ ERR",
    };
    if !global.initialized && !toc.modem_partition_found {
        return "SMEM UNINIT (HDR!=1)";
    }
    if !toc.modem_partition_found {
        return "SMEM NO APPS<->MODEM";
    }
    if validate_partition_header(bus, toc.modem_part_offset as usize, toc.modem_part_size as usize).is_err() {
        return "SMEM $PRT HDR INVALID";
    }
    "SMEM $TOC OK"
}

pub fn detect_modem_runtime_state<B: SmemHwBus>(
    bus: &B,
) -> (ModemRuntimeState, SmemTocSummary, Smp2pSummary) {
    let global = match probe_smem_global_status(bus) {
        Ok(g) => g,
        Err(_) => return (ModemRuntimeState::SmemUnavailable, SmemTocSummary::empty(), Smp2pSummary::empty()),
    };
    let toc = match probe_smem_toc_via_bus(bus) {
        Ok(t) => t,
        Err(_) => return (ModemRuntimeState::SmemUnavailable, SmemTocSummary::empty(), Smp2pSummary::empty()),
    };
    if (!global.initialized && !toc.modem_partition_found) || !toc.modem_partition_found {
        return (ModemRuntimeState::SmemUnavailable, toc, Smp2pSummary::empty());
    }

    let part_off = toc.modem_part_offset as usize;
    let part_size = toc.modem_part_size as usize;
    if validate_partition_header(bus, part_off, part_size).is_err() {
        return (ModemRuntimeState::SmemUnavailable, toc, Smp2pSummary::empty());
    }

    let smp2p = match find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_SMP2P_MODEM_TO_APPS)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_SMP2P_MODEM_TO_APPS))
        .and_then(|span| parse_smp2p_item(bus, span))
    {
        Ok(s) => s,
        Err(_) => Smp2pSummary::empty(),
    };

    if smp2p.is_slave_fatal() {
        return (ModemRuntimeState::ModemCrashed(smp2p.slave_state), toc, smp2p);
    }

    let rx_fifo = find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_RX_FIFO)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_GLINK_RX_FIFO));
    let glink_desc = find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_XPRT_DESC)
        .or_else(|_| find_global_smem_item(bus, SMEM_ITEM_GLINK_XPRT_DESC));

    if smp2p.is_slave_ready() {
        return (ModemRuntimeState::ModemOnline, toc, smp2p);
    }
    if let (Ok(desc), Ok(rx)) = (&glink_desc, &rx_fifo) {
        if desc.size >= 16 && rx.size > 0 {
            let rx_head = bus.read_u32(desc.offset + 12).unwrap_or(0) as usize;
            if rx_head > 0 && rx_head < rx.size {
                return (ModemRuntimeState::ModemOnline, toc, smp2p);
            }
        }
    }

    // Distinguish "modem still starting" (modem-side SMP2P or GLINK RX FIFO exists without
    // ready/active frames yet) from "genuinely offline" (valid empty APPS<->MODEM partition).
    if smp2p.valid || rx_fifo.is_ok() {
        return (ModemRuntimeState::PendingSubsystemStart, toc, smp2p);
    }

    (ModemRuntimeState::ModemOffline, toc, smp2p)
}
