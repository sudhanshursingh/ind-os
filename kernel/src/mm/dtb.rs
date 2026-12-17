//! Pure no_std Devicetree Blob (DTB / FDT) Parser & Hardware Discovery Inventory for IndK
//! Conforms to Devicetree Specification v0.4 without external dependencies (Rule N-01).
//! Strictly read-only discovery: performs zero MMIO reads/writes and zero allocations.

const FDT_MAGIC: u32 = 0xd00d_feed;
const FDT_HEADER_SIZE: usize = 40;
const MAX_DTB_SIZE: usize = 16 * 1024 * 1024; // 16 MB upper safety bound
const MAX_DTB_DEPTH: usize = 16;

// FDT Structure Block Tokens
const FDT_BEGIN_NODE: u32 = 0x0000_0001;
const FDT_END_NODE: u32 = 0x0000_0002;
const FDT_PROP: u32 = 0x0000_0003;
const FDT_NOP: u32 = 0x0000_0004;
const FDT_END: u32 = 0x0000_0009;

pub const MAX_RAM_BANKS: usize = 16;
pub const MAX_RESERVED_REGIONS: usize = 64;
pub const MAX_MMIO_DEVICES: usize = 112;
pub const MAX_GICR_REGIONS: usize = 4;
pub const MAX_DTB_CPUS: usize = 16;
pub const MAX_TIMER_INT_WORDS: usize = 16;
pub const MAX_DTB_BUS_NODES: usize = 16;
pub const MAX_DTB_TOUCH_CANDIDATES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbBusNode {
    pub compat: [u8; 28],
    pub compat_len: u8,
    pub node_name: [u8; 24],
    pub node_name_len: u8,
    pub base: u64,
    pub size: u64,
    pub status_ok: bool,
    pub irq_word0: u32,
    pub irq_word1: u32,
    pub irq_word2: u32,
    pub irq_words: u8,
}

impl DtbBusNode {
    pub const fn empty() -> Self {
        Self {
            compat: [0; 28],
            compat_len: 0,
            node_name: [0; 24],
            node_name_len: 0,
            base: 0,
            size: 0,
            status_ok: false,
            irq_word0: 0,
            irq_word1: 0,
            irq_word2: 0,
            irq_words: 0,
        }
    }

    pub fn compat_str(&self) -> &str {
        core::str::from_utf8(&self.compat[..self.compat_len as usize]).unwrap_or("")
    }

    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.node_name[..self.node_name_len as usize]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbTouchCandidate {
    pub node_name: [u8; 24],
    pub node_name_len: u8,
    pub compat: [u8; 32],
    pub compat_len: u8,
    pub parent_name: [u8; 24],
    pub parent_name_len: u8,
    pub parent_bus_base: u64,
    pub reg_addr: u64,
    pub status_ok: bool,
    pub pinctrl_match: bool,
    pub irq_word0: u32,
    pub irq_word1: u32,
    pub irq_word2: u32,
    pub irq_words: u8,
    pub reset_gpio: u32,
    pub irq_gpio: u32,
    pub has_reset_gpio: bool,
    pub has_irq_gpio: bool,
}

impl DtbTouchCandidate {
    pub const fn empty() -> Self {
        Self {
            node_name: [0; 24],
            node_name_len: 0,
            compat: [0; 32],
            compat_len: 0,
            parent_name: [0; 24],
            parent_name_len: 0,
            parent_bus_base: 0,
            reg_addr: 0,
            status_ok: false,
            pinctrl_match: false,
            irq_word0: 0,
            irq_word1: 0,
            irq_word2: 0,
            irq_words: 0,
            reset_gpio: 0,
            irq_gpio: 0,
            has_reset_gpio: false,
            has_irq_gpio: false,
        }
    }

    pub fn node_str(&self) -> &str {
        core::str::from_utf8(&self.node_name[..self.node_name_len as usize]).unwrap_or("")
    }

    pub fn compat_str(&self) -> &str {
        core::str::from_utf8(&self.compat[..self.compat_len as usize]).unwrap_or("")
    }

    pub fn parent_str(&self) -> &str {
        core::str::from_utf8(&self.parent_name[..self.parent_name_len as usize]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbGicRegion {
    pub base: u64,
    pub size: u64,
}

impl DtbGicRegion {
    pub const fn empty() -> Self {
        Self { base: 0, size: 0 }
    }

    pub fn end(&self) -> Option<u64> {
        self.base.checked_add(self.size)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbGicInfo {
    pub found: bool,
    pub status_ok: bool,
    pub gicd_base: u64,
    pub gicd_size: u64,
    pub gicr_regions: [DtbGicRegion; MAX_GICR_REGIONS],
    pub gicr_region_count: usize,
    pub redistributor_stride: u64,
    pub dt_redistributor_regions: u32,
    pub interrupt_cells: u32,
    pub has_interrupt_cells: bool,
    pub phandle: u32,
    pub range_error: Option<DtbError>,
}

impl DtbGicInfo {
    pub const fn empty() -> Self {
        Self {
            found: false,
            status_ok: false,
            gicd_base: 0,
            gicd_size: 0,
            gicr_regions: [DtbGicRegion::empty(); MAX_GICR_REGIONS],
            gicr_region_count: 0,
            redistributor_stride: 0,
            dt_redistributor_regions: 0,
            interrupt_cells: 0,
            has_interrupt_cells: false,
            phandle: 0,
            range_error: None,
        }
    }

    pub fn gicd_end(&self) -> Option<u64> {
        self.gicd_base.checked_add(self.gicd_size)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbTimerInfo {
    pub found: bool,
    pub clock_frequency_hz: u32,
    pub raw_interrupt_words: [u32; MAX_TIMER_INT_WORDS],
    pub raw_interrupt_word_count: usize,
    pub has_interrupt_parent: bool,
    pub interrupt_parent_phandle: u32,
}

impl DtbTimerInfo {
    pub const fn empty() -> Self {
        Self {
            found: false,
            clock_frequency_hz: 0,
            raw_interrupt_words: [0; MAX_TIMER_INT_WORDS],
            raw_interrupt_word_count: 0,
            has_interrupt_parent: false,
            interrupt_parent_phandle: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalMemoryRegion {
    pub base: usize,
    pub size: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtbError {
    NullPointer,
    InvalidMagic(u32),
    TruncatedHeader,
    InvalidTotalSize,
    InvalidOffsets,
    CorruptedHeader,
    StructureMalformed,
    MemoryNodeNotFound,
    InvalidMemoryRegion,
    ArithmeticOverflow,
    OverlappingRegions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RamDiscoveryStatus {
    Populated,
    PlaceholderZero,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbRamBank {
    pub base: u64,
    pub size: u64,
}

impl DtbRamBank {
    pub const fn empty() -> Self {
        Self { base: 0, size: 0 }
    }

    pub fn end(&self) -> Option<u64> {
        self.base.checked_add(self.size)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbReservedRegion {
    pub base: u64,
    pub size: u64,
    pub no_map: bool,
    pub reusable: bool,
    pub from_memreserve: bool,
    pub label: [u8; 24],
    pub label_len: u8,
}

impl DtbReservedRegion {
    pub const fn empty() -> Self {
        Self {
            base: 0,
            size: 0,
            no_map: false,
            reusable: false,
            from_memreserve: false,
            label: [0; 24],
            label_len: 0,
        }
    }

    pub fn end(&self) -> Option<u64> {
        self.base.checked_add(self.size)
    }

    pub fn label_str(&self) -> &str {
        core::str::from_utf8(&self.label[..self.label_len as usize]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmioCategory {
    Gic,
    Pdc,
    Timer,
    Tlmm,
    Display,
    TouchOrBus,
    Uart,
    Storage,
    PmicSpmi,
    ThermalTsens,
    UsbDwc3,
    Rtc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbMmioDevice {
    pub category: MmioCategory,
    pub base: u64,
    pub size: u64,
    pub aux_base: u64,
    pub aux_size: u64,
    pub status_ok: bool,
    pub compat: [u8; 32],
    pub compat_len: u8,
}

impl DtbMmioDevice {
    pub const fn empty() -> Self {
        Self {
            category: MmioCategory::Uart,
            base: 0,
            size: 0,
            aux_base: 0,
            aux_size: 0,
            status_ok: false,
            compat: [0; 32],
            compat_len: 0,
        }
    }

    pub fn compat_str(&self) -> &str {
        core::str::from_utf8(&self.compat[..self.compat_len as usize]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaAddressClass {
    ZeroUnset,
    Misaligned,
    IovaUnderIommu,
    OutsideRuntimeMemory,
    MemreservePool,
    ReservedNoMap,
    ReservedMappedPool,
    ValidDramMappedByKernel,
    ValidDramUnmappedByKernel,
}

impl DmaAddressClass {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ZeroUnset => "ZERO_UNSET",
            Self::Misaligned => "MISALIGNED",
            Self::IovaUnderIommu => "IOVA_IOMMU",
            Self::OutsideRuntimeMemory => "OUTSIDE_MEM",
            Self::MemreservePool => "MEMRESERVE_POOL",
            Self::ReservedNoMap => "RSV_NOMAP",
            Self::ReservedMappedPool => "RSV_MAPPED",
            Self::ValidDramMappedByKernel => "DRAM_OK (KMAP)",
            Self::ValidDramUnmappedByKernel => "DRAM_OK (NO KMAP)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaAddressResolution {
    pub addr: u64,
    pub span_bytes: u64,
    pub class: DmaAddressClass,
    pub aligned_1k: bool,
    pub in_ram_bank: bool,
    pub ram_bank: DtbRamBank,
    pub in_reserved: bool,
    pub reserved: DtbReservedRegion,
    pub prev_reserved: DtbReservedRegion,
    pub next_reserved: DtbReservedRegion,
    pub in_kernel_ttbr1_map: bool,
    pub in_frame_allocator: bool,
    pub unsafe_to_dereference: bool,
}

impl DmaAddressResolution {
    pub const fn empty() -> Self {
        Self {
            addr: 0,
            span_bytes: 0,
            class: DmaAddressClass::ZeroUnset,
            aligned_1k: false,
            in_ram_bank: false,
            ram_bank: DtbRamBank::empty(),
            in_reserved: false,
            reserved: DtbReservedRegion::empty(),
            prev_reserved: DtbReservedRegion::empty(),
            next_reserved: DtbReservedRegion::empty(),
            in_kernel_ttbr1_map: false,
            in_frame_allocator: false,
            unsafe_to_dereference: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbUfsInfo {
    pub hc_found: bool,
    pub hc_status_ok: bool,
    pub hc_mem_base: u64,
    pub hc_mem_size: u64,
    pub hc_ice_base: u64,
    pub hc_ice_size: u64,
    pub hc_irq_spi: u32,
    pub hc_iommus_present: bool,
    pub hc_vcc_supply: bool,
    pub hc_vccq2_supply: bool,
    pub hc_vdd_hba_supply: bool,
    pub phy_found: bool,
    pub phy_status_ok: bool,
    pub phy_has_compat: bool,
    /// True if `vdda-phy-supply` property is present on the UFS PHY node.
    /// Only appears in a merged DTBO; never in the base `hanoip.dts`.
    pub phy_vdda_phy_supply: bool,
    /// True if `vdda-pll-supply` property is present on the UFS PHY node.
    /// Only appears in a merged DTBO; never in the base `hanoip.dts`.
    pub phy_vdda_pll_supply: bool,
    pub phy_base: u64,
    pub phy_size: u64,
    pub ice_found: bool,
    pub ice_status_ok: bool,
    pub ice_base: u64,
    pub ice_size: u64,
    pub bootargs_bootdevice_ufshc: bool,
    pub bootargs_dtbo_idx: i16,
    pub bootargs_slot_b: bool,
    pub bootargs_full_len: u16,
}

impl DtbUfsInfo {
    pub const fn empty() -> Self {
        Self {
            hc_found: false,
            hc_status_ok: false,
            hc_mem_base: 0,
            hc_mem_size: 0,
            hc_ice_base: 0,
            hc_ice_size: 0,
            hc_irq_spi: 0,
            hc_iommus_present: false,
            hc_vcc_supply: false,
            hc_vccq2_supply: false,
            hc_vdd_hba_supply: false,
            phy_found: false,
            phy_status_ok: false,
            phy_has_compat: false,
            phy_vdda_phy_supply: false,
            phy_vdda_pll_supply: false,
            phy_base: 0,
            phy_size: 0,
            ice_found: false,
            ice_status_ok: false,
            ice_base: 0,
            ice_size: 0,
            bootargs_bootdevice_ufshc: false,
            bootargs_dtbo_idx: -1,
            bootargs_slot_b: false,
            bootargs_full_len: 0,
        }
    }

    pub const fn is_runtime_dtbo_merged(&self) -> bool {
        self.hc_found
            && self.hc_status_ok
            && self.phy_found
            && self.phy_status_ok
            && self.phy_has_compat
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbWifiInfo {
    pub icnss_found: bool,
    pub icnss_status_ok: bool,
    pub icnss_base: u64,
    pub icnss_size: u64,
    pub icnss_iommus_present: bool,
    pub mac_found: bool,
    pub mac_addr: [u8; 6],
}

impl DtbWifiInfo {
    pub const fn empty() -> Self {
        Self {
            icnss_found: false,
            icnss_status_ok: false,
            icnss_base: 0,
            icnss_size: 0,
            icnss_iommus_present: false,
            mac_found: false,
            mac_addr: [0; 6],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbBtInfo {
    pub wcn3990_found: bool,
    pub wcn3990_status_ok: bool,
    pub hsuart_found: bool,
    pub hsuart_status_ok: bool,
    pub hsuart_base: u64,
    pub hsuart_size: u64,
    pub mac_found: bool,
    pub mac_addr: [u8; 6],
}

impl DtbBtInfo {
    pub const fn empty() -> Self {
        Self {
            wcn3990_found: false,
            wcn3990_status_ok: false,
            hsuart_found: false,
            hsuart_status_ok: false,
            hsuart_base: 0,
            hsuart_size: 0,
            mac_found: false,
            mac_addr: [0; 6],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbAudioInfo {
    pub lpass_found: bool,
    pub lpass_status_ok: bool,
    pub lpass_base: u64,
    pub lpass_size: u64,
    pub bolero_found: bool,
    pub bolero_status_ok: bool,
    pub wcd_mclk_found: bool,
    pub vibrator_found: bool,
    pub vibrator_status_ok: bool,
    pub vibrator_reg_base: u64,
}

impl DtbAudioInfo {
    pub const fn empty() -> Self {
        Self {
            lpass_found: false,
            lpass_status_ok: false,
            lpass_base: 0,
            lpass_size: 0,
            bolero_found: false,
            bolero_status_ok: false,
            wcd_mclk_found: false,
            vibrator_found: false,
            vibrator_status_ok: false,
            vibrator_reg_base: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbSpmiInfo {
    pub arb_found: bool,
    pub arb_status_ok: bool,
    pub core_base: u64,
    pub core_size: u64,
    pub chnls_base: u64,
    pub chnls_size: u64,
    pub obsrvr_base: u64,
    pub obsrvr_size: u64,
    pub intr_base: u64,
    pub intr_size: u64,
    pub cnfg_base: u64,
    pub cnfg_size: u64,
    pub ee: u32,
    pub has_ee: bool,
    pub channel: u32,
    pub has_channel: bool,
    pub irq_spi: u32,
    pub pm6150_sid0_found: bool,
    pub pm6150_sid1_found: bool,
    pub pm6150l_sid4_found: bool,
    pub pm6150l_sid5_found: bool,
    pub pmic_rtc_found: bool,
}

impl DtbSpmiInfo {
    pub const fn empty() -> Self {
        Self {
            arb_found: false,
            arb_status_ok: false,
            core_base: 0,
            core_size: 0,
            chnls_base: 0,
            chnls_size: 0,
            obsrvr_base: 0,
            obsrvr_size: 0,
            intr_base: 0,
            intr_size: 0,
            cnfg_base: 0,
            cnfg_size: 0,
            ee: 0,
            has_ee: false,
            channel: 0,
            has_channel: false,
            irq_spi: 0,
            pm6150_sid0_found: false,
            pm6150_sid1_found: false,
            pm6150l_sid4_found: false,
            pm6150l_sid5_found: false,
            pmic_rtc_found: false,
        }
    }
}

/// Per-CPU enable-method decoded from `/cpus/cpu@*` `enable-method`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtbCpuEnableMethod {
    Unspecified,
    Psci,
    SpinTable,
    Other,
}

/// Discovered hardware CPU entry from `/cpus/cpu@*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbCpuInfo {
    pub mpidr: u64,
    pub enable_method: DtbCpuEnableMethod,
    pub status_ok: bool,
    pub is_device_type_cpu: bool,
    pub compat: [u8; 32],
    pub compat_len: u8,
}

impl DtbCpuInfo {
    pub const fn empty() -> Self {
        Self {
            mpidr: 0,
            enable_method: DtbCpuEnableMethod::Unspecified,
            status_ok: true,
            is_device_type_cpu: false,
            compat: [0; 32],
            compat_len: 0,
        }
    }

    pub fn compat_str(&self) -> &str {
        core::str::from_utf8(&self.compat[..self.compat_len as usize]).unwrap_or("")
    }
}

/// Firmware PSCI conduit discovered from `/psci`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtbPsciConduit {
    Unknown,
    Smc,
    Hvc,
}

/// Discovered PSCI firmware descriptor from `/psci`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DtbPsciInfo {
    pub found: bool,
    pub conduit: DtbPsciConduit,
    pub cpu_on_id: u32,
    pub cpu_off_id: u32,
    pub affinity_info_id: u32,
    pub version_id: u32,
    pub is_v02_or_10: bool,
}

impl DtbPsciInfo {
    pub const fn empty() -> Self {
        Self {
            found: false,
            conduit: DtbPsciConduit::Unknown,
            cpu_on_id: 0xC400_0003,
            cpu_off_id: 0x8400_0002,
            affinity_info_id: 0xC400_0004,
            version_id: 0x8400_0000,
            is_v02_or_10: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DtbInventory {
    pub totalsize: usize,
    pub version: u32,
    pub last_comp_version: u32,
    pub ram_status: RamDiscoveryStatus,
    pub ram_banks: [DtbRamBank; MAX_RAM_BANKS],
    pub ram_bank_count: usize,
    pub total_ram_bytes: u64,
    pub reserved_regions: [DtbReservedRegion; MAX_RESERVED_REGIONS],
    pub reserved_count: usize,
    pub reserved_overflow: bool,
    pub memreserve_count: usize,
    pub total_reserved_static_bytes: u64,
    pub dynamic_reserved_count: usize,
    pub dynamic_reserved_bytes: u64,
    pub mmio_devices: [DtbMmioDevice; MAX_MMIO_DEVICES],
    pub mmio_count: usize,
    pub has_touch_pinctrl: bool,
    pub timer_clock_hz: u32,
    pub gic: DtbGicInfo,
    pub timer: DtbTimerInfo,
    pub cpu_mpidrs: [u64; MAX_DTB_CPUS],
    pub cpu_count: usize,
    pub cpus: [DtbCpuInfo; MAX_DTB_CPUS],
    pub psci: DtbPsciInfo,
    pub root_interrupt_parent: u32,
    pub ts_active_phandle: u32,
    pub bus_nodes: [DtbBusNode; MAX_DTB_BUS_NODES],
    pub bus_node_count: usize,
    pub touch_candidates: [DtbTouchCandidate; MAX_DTB_TOUCH_CANDIDATES],
    pub touch_candidate_count: usize,
    pub bootargs: [u8; 64],
    pub bootargs_len: u8,
    pub pmic_rtc_write_enabled: bool,
    pub wled_found: bool,
    pub wled_status_ok: bool,
    pub wled_cabc_enabled: bool,
    pub dsi_bl_is_dcs: bool,
    pub dsi_bl_is_wled: bool,
    pub dsi_bl_max_level: u32,
    pub dsi_bl_2bytes: bool,
    pub dispcc_found: bool,
    pub ufs: DtbUfsInfo,
    pub wifi: DtbWifiInfo,
    pub bt: DtbBtInfo,
    pub audio: DtbAudioInfo,
    pub spmi: DtbSpmiInfo,
}

impl DtbInventory {
    pub const fn empty() -> Self {
        Self {
            totalsize: 0,
            version: 0,
            last_comp_version: 0,
            ram_status: RamDiscoveryStatus::NotFound,
            ram_banks: [DtbRamBank::empty(); MAX_RAM_BANKS],
            ram_bank_count: 0,
            total_ram_bytes: 0,
            reserved_regions: [DtbReservedRegion::empty(); MAX_RESERVED_REGIONS],
            reserved_count: 0,
            reserved_overflow: false,
            memreserve_count: 0,
            total_reserved_static_bytes: 0,
            dynamic_reserved_count: 0,
            dynamic_reserved_bytes: 0,
            mmio_devices: [DtbMmioDevice::empty(); MAX_MMIO_DEVICES],
            mmio_count: 0,
            has_touch_pinctrl: false,
            timer_clock_hz: 0,
            gic: DtbGicInfo::empty(),
            timer: DtbTimerInfo::empty(),
            cpu_mpidrs: [0; MAX_DTB_CPUS],
            cpu_count: 0,
            cpus: [DtbCpuInfo::empty(); MAX_DTB_CPUS],
            psci: DtbPsciInfo::empty(),
            root_interrupt_parent: 0,
            ts_active_phandle: 0,
            bus_nodes: [DtbBusNode::empty(); MAX_DTB_BUS_NODES],
            bus_node_count: 0,
            touch_candidates: [DtbTouchCandidate::empty(); MAX_DTB_TOUCH_CANDIDATES],
            touch_candidate_count: 0,
            bootargs: [0; 64],
            bootargs_len: 0,
            pmic_rtc_write_enabled: false,
            wled_found: false,
            wled_status_ok: false,
            wled_cabc_enabled: false,
            dsi_bl_is_dcs: false,
            dsi_bl_is_wled: false,
            dsi_bl_max_level: 0,
            dsi_bl_2bytes: false,
            dispcc_found: false,
            ufs: DtbUfsInfo::empty(),
            wifi: DtbWifiInfo::empty(),
            bt: DtbBtInfo::empty(),
            audio: DtbAudioInfo::empty(),
            spmi: DtbSpmiInfo::empty(),
        }
    }

    pub fn bootargs_str(&self) -> &str {
        core::str::from_utf8(&self.bootargs[..self.bootargs_len as usize]).unwrap_or("")
    }

    pub fn bootargs_contains(&self, needle: &str) -> bool {
        self.bootargs_str().contains(needle)
    }

    pub fn find_by_category_and_compat(&self, category: MmioCategory, compat: &str) -> Option<&DtbMmioDevice> {
        let mut i = 0;
        while i < self.mmio_count {
            if self.mmio_devices[i].category == category && self.mmio_devices[i].compat_str() == compat {
                return Some(&self.mmio_devices[i]);
            }
            i += 1;
        }
        None
    }

    pub fn clear(&mut self) {
        *self = Self::empty();
    }

    pub fn find_first_by_category(&self, category: MmioCategory) -> Option<&DtbMmioDevice> {
        let mut i = 0;
        while i < self.mmio_count {
            if self.mmio_devices[i].category == category {
                return Some(&self.mmio_devices[i]);
            }
            i += 1;
        }
        None
    }

    pub fn find_first_active_or_any(&self, category: MmioCategory) -> Option<&DtbMmioDevice> {
        let mut i = 0;
        while i < self.mmio_count {
            if self.mmio_devices[i].category == category && self.mmio_devices[i].status_ok {
                return Some(&self.mmio_devices[i]);
            }
            i += 1;
        }
        self.find_first_by_category(category)
    }

    /// Classifies a controller DMA base address against runtime `/memory`,
    /// `/reserved-memory`, `/memreserve/`, active IOMMU metadata, kernel
    /// TTBR1 direct-map limits, and the frame-allocator window without
    /// dereferencing the address.
    pub fn resolve_dma_address(
        &self,
        addr: u64,
        span_bytes: u64,
        alloc_base: u64,
        alloc_size: u64,
        kernel_ram_limit: u64,
        iommus_present: bool,
    ) -> DmaAddressResolution {
        let mut out = DmaAddressResolution::empty();
        out.addr = addr;
        out.span_bytes = span_bytes;
        if addr == 0 {
            return out;
        }

        let end = addr.saturating_add(span_bytes.max(1));
        out.aligned_1k = (addr & 0x3FF) == 0;
        let kmap_base = if alloc_size > 0 && alloc_base < kernel_ram_limit {
            alloc_base
        } else {
            0x8000_0000
        };
        out.in_frame_allocator =
            alloc_size > 0 && addr >= alloc_base && end <= alloc_base.saturating_add(alloc_size);

        let mut i = 0;
        while i < self.ram_bank_count {
            let b = self.ram_banks[i];
            if let Some(b_end) = b.end() {
                if addr >= b.base && end <= b_end {
                    out.in_ram_bank = true;
                    out.ram_bank = b;
                    break;
                }
            }
            i += 1;
        }

        let mut best_overlap: Option<DtbReservedRegion> = None;
        let mut prev_end = 0u64;
        let mut next_base = u64::MAX;
        let mut j = 0;
        while j < self.reserved_count {
            let r = self.reserved_regions[j];
            if let Some(r_end) = r.end() {
                if ranges_overlap(addr, end, r.base, r_end) {
                    best_overlap = Some(match best_overlap {
                        Some(cur) if cur.from_memreserve && !r.from_memreserve => cur,
                        Some(cur) if cur.no_map && !r.from_memreserve && !r.no_map => cur,
                        _ => r,
                    });
                } else if r_end <= addr && r_end > prev_end {
                    prev_end = r_end;
                    out.prev_reserved = r;
                } else if r.base >= end && r.base < next_base {
                    next_base = r.base;
                    out.next_reserved = r;
                }
            }
            j += 1;
        }

        if let Some(rsv) = best_overlap {
            out.in_reserved = true;
            out.reserved = rsv;
        }

        let overlaps_no_map_hole =
            out.in_reserved && (out.reserved.no_map || out.reserved.from_memreserve);
        out.in_kernel_ttbr1_map =
            addr >= kmap_base && kernel_ram_limit > kmap_base && end <= kernel_ram_limit && !overlaps_no_map_hole;

        out.class = if iommus_present {
            DmaAddressClass::IovaUnderIommu
        } else if !out.aligned_1k {
            DmaAddressClass::Misaligned
        } else if out.in_reserved {
            if out.reserved.from_memreserve {
                DmaAddressClass::MemreservePool
            } else if out.reserved.no_map {
                DmaAddressClass::ReservedNoMap
            } else {
                DmaAddressClass::ReservedMappedPool
            }
        } else if !out.in_ram_bank {
            DmaAddressClass::OutsideRuntimeMemory
        } else if out.in_kernel_ttbr1_map {
            DmaAddressClass::ValidDramMappedByKernel
        } else {
            DmaAddressClass::ValidDramUnmappedByKernel
        };

        out.unsafe_to_dereference =
            !out.in_kernel_ttbr1_map || iommus_present || !out.in_ram_bank;
        out
    }

    pub fn count_overlapping_reserved(&self, start: u64, end: u64) -> usize {
        if start >= end {
            return 0;
        }
        let mut count = 0;
        let mut i = 0;
        while i < self.reserved_count {
            let r = &self.reserved_regions[i];
            if let Some(r_end) = r.end() {
                if ranges_overlap(start, end, r.base, r_end) {
                    count += 1;
                }
            }
            i += 1;
        }
        count
    }

    pub fn first_overlapping_reserved(&self, start: u64, end: u64) -> Option<&DtbReservedRegion> {
        if start >= end {
            return None;
        }
        let mut i = 0;
        while i < self.reserved_count {
            let r = &self.reserved_regions[i];
            if let Some(r_end) = r.end() {
                if ranges_overlap(start, end, r.base, r_end) {
                    return Some(r);
                }
            }
            i += 1;
        }
        None
    }

    pub fn lowest_reserved_above(&self, min_addr: u64, max_addr: u64) -> Option<u64> {
        let mut best: Option<u64> = None;
        let mut i = 0;
        while i < self.reserved_count {
            let r = &self.reserved_regions[i];
            if let Some(r_end) = r.end() {
                if r_end > min_addr && r.base < max_addr {
                    let candidate = if r.base < min_addr { min_addr } else { r.base };
                    best = Some(match best {
                        Some(cur) if cur < candidate => cur,
                        _ => candidate,
                    });
                }
            }
            i += 1;
        }
        best
    }
}

#[inline]
pub fn ranges_overlap(a_start: u64, a_end: u64, b_start: u64, b_end: u64) -> bool {
    a_start < b_end && b_start < a_end
}

#[derive(Clone, Copy)]
struct NodeFrame {
    is_root: bool,
    is_memory: bool,
    is_reserved_root: bool,
    is_reserved_child: bool,
    is_cpus_root: bool,
    is_cpu_node: bool,
    is_soc_or_child: bool,
    self_addr_cells: u32,
    self_size_cells: u32,
    child_addr_cells: u32,
    child_size_cells: u32,
    name: [u8; 32],
    name_len: u8,
    compat: [u8; 32],
    compat_len: u8,
    has_compat: bool,
    status_ok: bool,
    no_map: bool,
    reusable: bool,
    has_reg: bool,
    reg_base: u64,
    reg_size: u64,
    reg_aux_base: u64,
    reg_aux_size: u64,
    reg_bytes_offset: usize,
    reg_bytes_len: usize,
    dyn_size: u64,
    timer_freq: u32,
    gic_stride: u64,
    dt_redist_regions: u32,
    interrupt_cells: u32,
    has_interrupt_cells: bool,
    phandle: u32,
    has_int_parent: bool,
    int_parent: u32,
    timer_words: [u32; MAX_TIMER_INT_WORDS],
    timer_word_count: usize,
    cpu_mpidr: u64,
    has_cpu_mpidr: bool,
    cpu_enable_method: DtbCpuEnableMethod,
    is_cpu_device_type: bool,
    psci_method: DtbPsciConduit,
    psci_cpu_on: u32,
    has_psci_cpu_on: bool,
    psci_cpu_off: u32,
    has_psci_cpu_off: bool,
    parent_name: [u8; 24],
    parent_name_len: u8,
    parent_bus_base: u64,
    parent_is_bus: bool,
    is_bus_controller: bool,
    is_pinctrl_subtree: bool,
    compat_touch_hint: bool,
    pinctrl_0: u32,
    reset_gpio: u32,
    irq_gpio: u32,
    has_reset_gpio: bool,
    has_irq_gpio: bool,
    is_chosen: bool,
    has_iommus: bool,
    has_vcc_supply: bool,
    has_vccq2_supply: bool,
    has_vdd_hba_supply: bool,
    has_vdda_phy_supply: bool,
    has_vdda_pll_supply: bool,
    qcom_ee: u32,
    has_qcom_ee: bool,
    qcom_channel: u32,
    has_qcom_channel: bool,
}

impl NodeFrame {
    const fn empty() -> Self {
        Self {
            is_root: false,
            is_memory: false,
            is_reserved_root: false,
            is_reserved_child: false,
            is_cpus_root: false,
            is_cpu_node: false,
            is_soc_or_child: false,
            self_addr_cells: 2,
            self_size_cells: 1,
            child_addr_cells: 2,
            child_size_cells: 1,
            name: [0; 32],
            name_len: 0,
            compat: [0; 32],
            compat_len: 0,
            has_compat: false,
            status_ok: true,
            no_map: false,
            reusable: false,
            has_reg: false,
            reg_base: 0,
            reg_size: 0,
            reg_aux_base: 0,
            reg_aux_size: 0,
            reg_bytes_offset: 0,
            reg_bytes_len: 0,
            dyn_size: 0,
            timer_freq: 0,
            gic_stride: 0,
            dt_redist_regions: 0,
            interrupt_cells: 0,
            has_interrupt_cells: false,
            phandle: 0,
            has_int_parent: false,
            int_parent: 0,
            timer_words: [0; MAX_TIMER_INT_WORDS],
            timer_word_count: 0,
            cpu_mpidr: 0,
            has_cpu_mpidr: false,
            cpu_enable_method: DtbCpuEnableMethod::Unspecified,
            is_cpu_device_type: false,
            psci_method: DtbPsciConduit::Unknown,
            psci_cpu_on: 0,
            has_psci_cpu_on: false,
            psci_cpu_off: 0,
            has_psci_cpu_off: false,
            parent_name: [0; 24],
            parent_name_len: 0,
            parent_bus_base: 0,
            parent_is_bus: false,
            is_bus_controller: false,
            is_pinctrl_subtree: false,
            compat_touch_hint: false,
            pinctrl_0: 0,
            reset_gpio: 0,
            irq_gpio: 0,
            has_reset_gpio: false,
            has_irq_gpio: false,
            is_chosen: false,
            has_iommus: false,
            has_vcc_supply: false,
            has_vccq2_supply: false,
            has_vdd_hba_supply: false,
            has_vdda_phy_supply: false,
            has_vdda_pll_supply: false,
            qcom_ee: 0,
            has_qcom_ee: false,
            qcom_channel: 0,
            has_qcom_channel: false,
        }
    }
}

fn parse_dtbo_idx_from_bootargs(bs: &str) -> Option<i16> {
    let key = "androidboot.dtbo_idx=";
    let pos = bs.find(key)?;
    let rest = &bs[pos + key.len()..];
    let mut val = 0i16;
    let mut any = false;
    for b in rest.bytes() {
        if b.is_ascii_digit() {
            val = val.saturating_mul(10).saturating_add((b - b'0') as i16);
            any = true;
        } else {
            break;
        }
    }
    if any {
        Some(val)
    } else {
        None
    }
}

fn parse_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn parse_mac_from_bootargs(bs: &str, key: &str) -> Option<[u8; 6]> {
    let pos = bs.find(key)?;
    let rest = bs[pos + key.len()..].as_bytes();
    if rest.len() < 17 {
        return None;
    }
    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        let base = i * 3;
        let hi = parse_hex_nibble(rest[base])?;
        let lo = parse_hex_nibble(rest[base + 1])?;
        if i < 5 && rest[base + 2] != b':' {
            return None;
        }
        mac[i] = (hi << 4) | lo;
        i += 1;
    }
    Some(mac)
}

/// Pure, bounded Devicetree Blob reader
pub struct DtbParser<'a> {
    data: &'a [u8],
    totalsize: usize,
    struct_offset: usize,
    struct_size: usize,
    strings_offset: usize,
    strings_size: usize,
    mem_rsvmap_offset: usize,
    version: u32,
    last_comp_version: u32,
}

impl<'a> DtbParser<'a> {
    /// Construct a DTB parser from a physical memory pointer after strict header validation.
    pub unsafe fn from_raw(dtb_ptr: usize) -> Result<Self, DtbError> {
        if dtb_ptr == 0 {
            return Err(DtbError::NullPointer);
        }
        if (dtb_ptr & 3) != 0 {
            return Err(DtbError::CorruptedHeader);
        }

        let ptr = dtb_ptr as *const u8;
        let magic = u32::from_be(core::ptr::read_unaligned(ptr as *const u32));
        if magic != FDT_MAGIC {
            return Err(DtbError::InvalidMagic(magic));
        }

        let totalsize = u32::from_be(core::ptr::read_unaligned(ptr.add(4) as *const u32)) as usize;
        if totalsize < FDT_HEADER_SIZE || totalsize > MAX_DTB_SIZE {
            return Err(DtbError::InvalidTotalSize);
        }

        let slice = core::slice::from_raw_parts(ptr, totalsize);
        Self::from_bytes(slice)
    }

    /// Construct a DTB parser directly from an immutable byte slice (host-testable & bounds-checked).
    pub fn from_bytes(data: &'a [u8]) -> Result<Self, DtbError> {
        if data.len() < FDT_HEADER_SIZE {
            return Err(DtbError::TruncatedHeader);
        }

        let magic = read_be32(data, 0)?;
        if magic != FDT_MAGIC {
            return Err(DtbError::InvalidMagic(magic));
        }

        let totalsize = read_be32(data, 4)? as usize;
        if totalsize < FDT_HEADER_SIZE || totalsize > MAX_DTB_SIZE || totalsize > data.len() {
            return Err(DtbError::InvalidTotalSize);
        }

        let struct_offset = read_be32(data, 8)? as usize;
        let strings_offset = read_be32(data, 12)? as usize;
        let mem_rsvmap_offset = read_be32(data, 16)? as usize;
        let version = read_be32(data, 20)?;
        let last_comp_version = read_be32(data, 24)?;
        let strings_size = read_be32(data, 32)? as usize;
        let struct_size = read_be32(data, 36)? as usize;

        if version < 16 || last_comp_version > version || last_comp_version > 17 {
            return Err(DtbError::CorruptedHeader);
        }

        if struct_offset < FDT_HEADER_SIZE
            || (struct_offset & 3) != 0
            || struct_size < 4
        {
            return Err(DtbError::InvalidOffsets);
        }
        let struct_end = struct_offset
            .checked_add(struct_size)
            .ok_or(DtbError::ArithmeticOverflow)?;
        if struct_end > totalsize {
            return Err(DtbError::InvalidOffsets);
        }

        if strings_offset < FDT_HEADER_SIZE {
            return Err(DtbError::InvalidOffsets);
        }
        let strings_end = strings_offset
            .checked_add(strings_size)
            .ok_or(DtbError::ArithmeticOverflow)?;
        if strings_end > totalsize {
            return Err(DtbError::InvalidOffsets);
        }

        if mem_rsvmap_offset < FDT_HEADER_SIZE || (mem_rsvmap_offset & 3) != 0 {
            return Err(DtbError::InvalidOffsets);
        }
        let rsv_min_end = mem_rsvmap_offset
            .checked_add(16)
            .ok_or(DtbError::ArithmeticOverflow)?;
        if rsv_min_end > totalsize {
            return Err(DtbError::InvalidOffsets);
        }

        Ok(Self {
            data: &data[..totalsize],
            totalsize,
            struct_offset,
            struct_size,
            strings_offset,
            strings_size,
            mem_rsvmap_offset,
            version,
            last_comp_version,
        })
    }

    pub fn total_size(&self) -> usize {
        self.totalsize
    }

    fn get_string(&self, name_offset: usize) -> Result<&'a str, DtbError> {
        if name_offset >= self.strings_size {
            return Err(DtbError::StructureMalformed);
        }
        let abs_start = self
            .strings_offset
            .checked_add(name_offset)
            .ok_or(DtbError::ArithmeticOverflow)?;
        let abs_end = self.strings_offset + self.strings_size;
        let sub = &self.data[abs_start..abs_end];
        let mut len = 0;
        while len < sub.len() && sub[len] != 0 {
            len += 1;
        }
        if len == sub.len() {
            return Err(DtbError::StructureMalformed);
        }
        core::str::from_utf8(&sub[..len]).map_err(|_| DtbError::StructureMalformed)
    }

    /// Populate full hardware memory, reserved-memory, and MMIO discovery inventory without allocating.
    pub fn discover_inventory_into(&self, inv: &mut DtbInventory) -> Result<(), DtbError> {
        inv.clear();
        inv.totalsize = self.totalsize;
        inv.version = self.version;
        inv.last_comp_version = self.last_comp_version;

        // 1. Parse /memreserve/ table strictly within bounds
        let mut rsv_cur = self.mem_rsvmap_offset;
        let mut terminated = false;
        while let Some(next_end) = rsv_cur.checked_add(16) {
            if next_end > self.totalsize {
                break;
            }
            let addr = read_be64(self.data, rsv_cur)?;
            let size = read_be64(self.data, rsv_cur + 8)?;
            rsv_cur = next_end;
            if addr == 0 && size == 0 {
                terminated = true;
                break;
            }
            if addr.checked_add(size).is_none() {
                return Err(DtbError::ArithmeticOverflow);
            }
            if size == 0 {
                return Err(DtbError::InvalidMemoryRegion);
            }
            if inv.reserved_count < MAX_RESERVED_REGIONS {
                let mut reg = DtbReservedRegion::empty();
                reg.base = addr;
                reg.size = size;
                reg.no_map = true;
                reg.from_memreserve = true;
                copy_bytes(&mut reg.label, &mut reg.label_len, b"memreserve");
                inv.reserved_regions[inv.reserved_count] = reg;
                inv.reserved_count += 1;
            } else {
                inv.reserved_overflow = true;
            }
            inv.memreserve_count += 1;
            inv.total_reserved_static_bytes = inv
                .total_reserved_static_bytes
                .checked_add(size)
                .ok_or(DtbError::ArithmeticOverflow)?;
        }
        if !terminated {
            return Err(DtbError::StructureMalformed);
        }

        // 2. Walk FDT structure block with explicit node stack
        let struct_end = self.struct_offset + self.struct_size;
        let mut cursor = self.struct_offset;
        let mut stack = [NodeFrame::empty(); MAX_DTB_DEPTH];
        let mut depth: usize = 0;
        let mut saw_end = false;
        let mut saw_memory_node = false;
        let mut saw_zero_placeholder = false;

        while cursor + 4 <= struct_end {
            let token = read_be32(self.data, cursor)?;
            cursor += 4;

            match token {
                FDT_BEGIN_NODE => {
                    if depth >= MAX_DTB_DEPTH {
                        return Err(DtbError::StructureMalformed);
                    }
                    let name = read_cstr(self.data, cursor, struct_end)?;
                    let padded = align4_checked(name.len() + 1)?;
                    cursor = cursor.checked_add(padded).ok_or(DtbError::ArithmeticOverflow)?;
                    if cursor > struct_end {
                        return Err(DtbError::StructureMalformed);
                    }

                    let mut frame = NodeFrame::empty();
                    if depth == 0 {
                        frame.is_root = true;
                        frame.self_addr_cells = 2;
                        frame.self_size_cells = 1;
                        frame.child_addr_cells = 2;
                        frame.child_size_cells = 1;
                    } else {
                        let parent = &stack[depth - 1];
                        frame.self_addr_cells = parent.child_addr_cells;
                        frame.self_size_cells = parent.child_size_cells;
                        frame.child_addr_cells = 2;
                        frame.child_size_cells = 1;
                        frame.parent_bus_base = parent.reg_base;
                        frame.parent_is_bus = parent.is_bus_controller;
                        frame.is_pinctrl_subtree =
                            parent.is_pinctrl_subtree || name.starts_with("pinctrl");
                        let plen = parent.name_len as usize;
                        copy_bytes(
                            &mut frame.parent_name,
                            &mut frame.parent_name_len,
                            &parent.name[..plen],
                        );

                        if parent.is_root && (name == "memory" || name.starts_with("memory@")) {
                            frame.is_memory = true;
                            saw_memory_node = true;
                        } else if parent.is_root && name == "reserved-memory" {
                            frame.is_reserved_root = true;
                        } else if parent.is_reserved_root {
                            frame.is_reserved_child = true;
                        } else if parent.is_root && name == "cpus" {
                            frame.is_cpus_root = true;
                        } else if parent.is_cpus_root && (name == "cpu" || name.starts_with("cpu@")) {
                            frame.is_cpu_node = true;
                        } else if parent.is_root && name == "chosen" {
                            frame.is_chosen = true;
                        } else if (parent.is_root
                            && name != "chosen"
                            && name != "aliases"
                            && !name.starts_with("__"))
                            || parent.is_soc_or_child
                        {
                            frame.is_soc_or_child = true;
                        }
                    }

                    if name.starts_with("pmx_ts") || name == "ts_active" {
                        inv.has_touch_pinctrl = true;
                    }
                    copy_bytes(&mut frame.name, &mut frame.name_len, name.as_bytes());
                    stack[depth] = frame;
                    depth += 1;
                }
                FDT_END_NODE => {
                    if depth == 0 {
                        return Err(DtbError::StructureMalformed);
                    }
                    depth -= 1;
                    let frame = &stack[depth];

                    if frame.is_reserved_child {
                        if frame.has_reg {
                            let val = &self.data[frame.reg_bytes_offset
                                ..frame.reg_bytes_offset + frame.reg_bytes_len];
                            let stride =
                                ((frame.self_addr_cells + frame.self_size_cells) as usize) * 4;
                            let mut off = 0usize;
                            while off < val.len() {
                                let b = parse_cells_u64(val, off, frame.self_addr_cells)
                                    .ok_or(DtbError::InvalidMemoryRegion)?;
                                let s = if frame.self_size_cells > 0 {
                                    parse_cells_u64(
                                        val,
                                        off + (frame.self_addr_cells as usize) * 4,
                                        frame.self_size_cells,
                                    )
                                    .unwrap_or(0)
                                } else {
                                    0
                                };
                                off += stride;
                                if b.checked_add(s).is_none() {
                                    return Err(DtbError::ArithmeticOverflow);
                                }
                                if s > 0 {
                                    if inv.reserved_count < MAX_RESERVED_REGIONS {
                                        let mut r = DtbReservedRegion::empty();
                                        r.base = b;
                                        r.size = s;
                                        r.no_map = frame.no_map;
                                        r.reusable = frame.reusable;
                                        let copy_len = frame.name_len as usize;
                                        copy_bytes(
                                            &mut r.label,
                                            &mut r.label_len,
                                            &frame.name[..copy_len],
                                        );
                                        inv.reserved_regions[inv.reserved_count] = r;
                                        inv.reserved_count += 1;
                                    } else {
                                        inv.reserved_overflow = true;
                                    }
                                    inv.total_reserved_static_bytes = inv
                                        .total_reserved_static_bytes
                                        .checked_add(s)
                                        .ok_or(DtbError::ArithmeticOverflow)?;
                                }
                            }
                        } else if frame.dyn_size > 0 {
                            inv.dynamic_reserved_count += 1;
                            inv.dynamic_reserved_bytes = inv
                                .dynamic_reserved_bytes
                                .checked_add(frame.dyn_size)
                                .ok_or(DtbError::ArithmeticOverflow)?;
                        }
                    } else if frame.is_cpu_node {
                        if frame.has_cpu_mpidr && inv.cpu_count < MAX_DTB_CPUS {
                            let idx = inv.cpu_count;
                            inv.cpu_mpidrs[idx] = frame.cpu_mpidr;
                            let mut cinfo = DtbCpuInfo::empty();
                            cinfo.mpidr = frame.cpu_mpidr;
                            cinfo.enable_method = frame.cpu_enable_method;
                            cinfo.status_ok = frame.status_ok;
                            cinfo.is_device_type_cpu = frame.is_cpu_device_type;
                            if frame.has_compat {
                                let cl = frame.compat_len as usize;
                                copy_bytes(&mut cinfo.compat, &mut cinfo.compat_len, &frame.compat[..cl]);
                            }
                            inv.cpus[idx] = cinfo;
                            inv.cpu_count += 1;
                        }
                    } else if frame.is_soc_or_child {
                        if frame.timer_freq != 0 && inv.timer_clock_hz == 0 {
                            inv.timer_clock_hz = frame.timer_freq;
                        }
                        let name_s = core::str::from_utf8(&frame.name[..frame.name_len as usize]).unwrap_or("");
                        let compat_s = core::str::from_utf8(&frame.compat[..frame.compat_len as usize]).unwrap_or("");

                        if !inv.psci.found
                            && (name_s == "psci"
                                || compat_s == "arm,psci-1.0"
                                || compat_s == "arm,psci-0.2"
                                || compat_s == "arm,psci")
                        {
                            inv.psci.found = true;
                            inv.psci.conduit = frame.psci_method;
                            inv.psci.is_v02_or_10 =
                                compat_s == "arm,psci-1.0" || compat_s == "arm,psci-0.2";
                            if frame.has_psci_cpu_on {
                                inv.psci.cpu_on_id = frame.psci_cpu_on;
                            }
                            if frame.has_psci_cpu_off {
                                inv.psci.cpu_off_id = frame.psci_cpu_off;
                            }
                        }

                        if frame.has_compat && compat_s == "arm,gic-v3" && !inv.gic.found {
                            let mut gic = DtbGicInfo::empty();
                            gic.found = true;
                            gic.status_ok = frame.status_ok;
                            gic.redistributor_stride = frame.gic_stride;
                            gic.dt_redistributor_regions = if frame.dt_redist_regions > 0 {
                                frame.dt_redist_regions
                            } else {
                                1
                            };
                            gic.interrupt_cells = frame.interrupt_cells;
                            gic.has_interrupt_cells = frame.has_interrupt_cells;
                            gic.phandle = frame.phandle;

                            if frame.reg_bytes_len > 0 {
                                let reg_slice = &self.data[frame.reg_bytes_offset..frame.reg_bytes_offset + frame.reg_bytes_len];
                                if let Err(e) = parse_gic_reg_tuples(
                                    reg_slice,
                                    frame.self_addr_cells,
                                    frame.self_size_cells,
                                    gic.dt_redistributor_regions,
                                    &mut gic,
                                ) {
                                    gic.range_error = Some(e);
                                }
                            } else {
                                gic.range_error = Some(DtbError::InvalidMemoryRegion);
                            }
                            inv.gic = gic;
                        }

                        if frame.has_compat && compat_s == "arm,armv8-timer" && !inv.timer.found {
                            inv.timer.found = true;
                            inv.timer.clock_frequency_hz = frame.timer_freq;
                            inv.timer.raw_interrupt_words = frame.timer_words;
                            inv.timer.raw_interrupt_word_count = frame.timer_word_count;
                            inv.timer.has_interrupt_parent = frame.has_int_parent;
                            inv.timer.interrupt_parent_phandle = frame.int_parent;
                        }

                        if let Some(cat) = classify_mmio_node(
                            name_s,
                            compat_s,
                            frame.has_compat,
                        ) {
                            if (frame.has_reg
                                || cat == MmioCategory::Timer
                                || (cat == MmioCategory::Rtc && compat_s == "qcom,qpnp-rtc"))
                                && inv.mmio_count < MAX_MMIO_DEVICES
                            {
                                let mut dev = DtbMmioDevice::empty();
                                dev.category = cat;
                                dev.base = frame.reg_base;
                                dev.size = frame.reg_size;
                                dev.aux_base = frame.reg_aux_base;
                                dev.aux_size = frame.reg_aux_size;
                                dev.status_ok = frame.status_ok;
                                if frame.has_compat {
                                    let cl = frame.compat_len as usize;
                                    copy_bytes(&mut dev.compat, &mut dev.compat_len, &frame.compat[..cl]);
                                } else {
                                    let nl = frame.name_len as usize;
                                    copy_bytes(&mut dev.compat, &mut dev.compat_len, &frame.name[..nl]);
                                }
                                inv.mmio_devices[inv.mmio_count] = dev;
                                inv.mmio_count += 1;
                            }
                        }

                        if frame.has_compat
                            && (compat_s == "qcom,pm6150l-spmi-wled"
                                || compat_s.contains("qpnp-wled"))
                        {
                            inv.wled_found = true;
                            if frame.status_ok {
                                inv.wled_status_ok = true;
                            }
                        }
                        if frame.status_ok
                            && ((frame.has_compat && compat_s.starts_with("qcom,dispcc"))
                                || (frame.has_reg && frame.reg_base == 0x0AF0_0000))
                        {
                            inv.dispcc_found = true;
                        }

                        if !frame.is_pinctrl_subtree
                            && ((frame.has_compat && compat_s == "qcom,spmi-pmic-arb")
                                || name_s == "qcom,spmi@c440000")
                            && !inv.spmi.arb_found
                        {
                            inv.spmi.arb_found = true;
                            inv.spmi.arb_status_ok = frame.status_ok;
                            inv.spmi.ee = frame.qcom_ee;
                            inv.spmi.has_ee = frame.has_qcom_ee;
                            inv.spmi.channel = frame.qcom_channel;
                            inv.spmi.has_channel = frame.has_qcom_channel;
                            inv.spmi.irq_spi = if frame.timer_word_count >= 2 {
                                frame.timer_words[1]
                            } else {
                                0
                            };
                            if frame.reg_bytes_len > 0 {
                                let reg_slice = &self.data[frame.reg_bytes_offset
                                    ..frame.reg_bytes_offset + frame.reg_bytes_len];
                                let _ = parse_spmi_reg_tuples(
                                    reg_slice,
                                    frame.self_addr_cells,
                                    frame.self_size_cells,
                                    &mut inv.spmi,
                                );
                            }
                        }
                        if frame.has_compat && compat_s == "qcom,spmi-pmic" && frame.has_reg {
                            match frame.reg_base {
                                0 => inv.spmi.pm6150_sid0_found = true,
                                1 => inv.spmi.pm6150_sid1_found = true,
                                4 => inv.spmi.pm6150l_sid4_found = true,
                                5 => inv.spmi.pm6150l_sid5_found = true,
                                _ => {}
                            }
                        }
                        if frame.has_compat && compat_s == "qcom,qpnp-rtc" {
                            inv.spmi.pmic_rtc_found = true;
                        }

                        if !frame.is_pinctrl_subtree
                            && ((frame.has_compat && compat_s == "qcom,ufshc")
                                || name_s == "ufshc@1d84000")
                        {
                            inv.ufs.hc_found = true;
                            inv.ufs.hc_status_ok = frame.status_ok;
                            inv.ufs.hc_mem_base = frame.reg_base;
                            inv.ufs.hc_mem_size = frame.reg_size;
                            inv.ufs.hc_ice_base = frame.reg_aux_base;
                            inv.ufs.hc_ice_size = frame.reg_aux_size;
                            inv.ufs.hc_irq_spi = if frame.timer_word_count >= 2 {
                                frame.timer_words[1]
                            } else {
                                0
                            };
                            inv.ufs.hc_iommus_present = frame.has_iommus;
                            inv.ufs.hc_vcc_supply = frame.has_vcc_supply;
                            inv.ufs.hc_vccq2_supply = frame.has_vccq2_supply;
                            inv.ufs.hc_vdd_hba_supply = frame.has_vdd_hba_supply;
                        }
                        if !frame.is_pinctrl_subtree
                            && (name_s == "ufsphy_mem@1d87000"
                                || (frame.has_compat
                                    && (compat_s.contains("ufs-phy")
                                        || compat_s.contains("qmp-v3-ufs-phy"))))
                        {
                            inv.ufs.phy_found = true;
                            inv.ufs.phy_status_ok = frame.status_ok;
                            inv.ufs.phy_has_compat = frame.has_compat;
                            inv.ufs.phy_vdda_phy_supply = frame.has_vdda_phy_supply;
                            inv.ufs.phy_vdda_pll_supply = frame.has_vdda_pll_supply;
                            inv.ufs.phy_base = frame.reg_base;
                            inv.ufs.phy_size = frame.reg_size;
                        }
                        if !frame.is_pinctrl_subtree
                            && ((frame.has_compat && compat_s == "qcom,ice")
                                || name_s == "ufsice@1d90000")
                        {
                            inv.ufs.ice_found = true;
                            inv.ufs.ice_status_ok = frame.status_ok;
                            inv.ufs.ice_base = frame.reg_base;
                            inv.ufs.ice_size = frame.reg_size;
                        }
                        if !frame.is_pinctrl_subtree
                            && ((frame.has_compat && compat_s == "qcom,icnss")
                                || name_s == "qcom,icnss@18800000")
                        {
                            inv.wifi.icnss_found = true;
                            inv.wifi.icnss_status_ok = frame.status_ok;
                            inv.wifi.icnss_base = frame.reg_base;
                            inv.wifi.icnss_size = frame.reg_size;
                            inv.wifi.icnss_iommus_present = frame.has_iommus;
                        }
                        if !frame.is_pinctrl_subtree
                            && ((frame.has_compat && compat_s == "qca,wcn3990")
                                || name_s == "bt_wcn3990")
                        {
                            inv.bt.wcn3990_found = true;
                            inv.bt.wcn3990_status_ok = frame.status_ok;
                        }
                        if !frame.is_pinctrl_subtree
                            && frame.has_compat
                            && compat_s == "qcom,msm-geni-serial-hs"
                            && (frame.reg_base == 0x0088_C000 || name_s.contains("88c000"))
                        {
                            inv.bt.hsuart_found = true;
                            inv.bt.hsuart_status_ok = frame.status_ok;
                            inv.bt.hsuart_base = frame.reg_base;
                            inv.bt.hsuart_size = frame.reg_size;
                        }
                        if !frame.is_pinctrl_subtree
                            && (name_s == "qcom,lpass@62400000"
                                || (frame.has_reg && frame.reg_base == 0x6240_0000))
                        {
                            inv.audio.lpass_found = true;
                            inv.audio.lpass_status_ok = frame.status_ok;
                            inv.audio.lpass_base = frame.reg_base;
                            inv.audio.lpass_size = frame.reg_size;
                        }
                        if (frame.has_compat && compat_s == "qcom,bolero-codec") || name_s == "bolero-cdc" {
                            inv.audio.bolero_found = true;
                            inv.audio.bolero_status_ok = frame.status_ok;
                        }
                        if name_s == "wcd934x_mclk" || name_s == "wcd934x_mclk_default" {
                            inv.audio.wcd_mclk_found = true;
                        }
                        if (frame.has_compat && compat_s == "qcom,qpnp-vibrator-ldo")
                            || name_s == "qcom,vibrator@5300"
                        {
                            inv.audio.vibrator_found = true;
                            inv.audio.vibrator_status_ok = frame.status_ok;
                            inv.audio.vibrator_reg_base = frame.reg_base;
                        }

                        if !frame.is_pinctrl_subtree
                            && frame.has_compat
                            && (compat_s == "qcom,i2c-geni"
                                || compat_s == "qcom,spi-geni"
                                || compat_s == "qcom,msm-geni-serial-hs"
                                || compat_s == "qcom,ufshc"
                                || compat_s == "gpio-keys"
                                || compat_s == "qcom,qpnp-power-on")
                        {
                            let mut bus = DtbBusNode::empty();
                            copy_bytes(
                                &mut bus.compat,
                                &mut bus.compat_len,
                                &frame.compat[..frame.compat_len as usize],
                            );
                            copy_bytes(
                                &mut bus.node_name,
                                &mut bus.node_name_len,
                                &frame.name[..frame.name_len as usize],
                            );
                            bus.base = frame.reg_base;
                            bus.size = frame.reg_size;
                            bus.status_ok = frame.status_ok;
                            bus.irq_word0 = frame.timer_words[0];
                            bus.irq_word1 = frame.timer_words[1];
                            bus.irq_word2 = frame.timer_words[2];
                            bus.irq_words = core::cmp::min(frame.timer_word_count, 3) as u8;
                            if inv.bus_node_count < MAX_DTB_BUS_NODES {
                                inv.bus_nodes[inv.bus_node_count] = bus;
                                inv.bus_node_count += 1;
                            } else if bus.status_ok {
                                let mut slot = 0;
                                while slot < MAX_DTB_BUS_NODES {
                                    if !inv.bus_nodes[slot].status_ok {
                                        inv.bus_nodes[slot] = bus;
                                        break;
                                    }
                                    slot += 1;
                                }
                            }
                        }

                        let ts_pinctrl_match =
                            inv.ts_active_phandle != 0 && frame.pinctrl_0 == inv.ts_active_phandle;
                        let is_touch_candidate = !frame.is_pinctrl_subtree
                            && (frame.compat_touch_hint
                                || name_s.contains("touch")
                                || name_s.contains("gpio_keys")
                                || name_s.contains("gpio-keys")
                                || ts_pinctrl_match
                                || (frame.parent_is_bus && frame.status_ok));
                        if is_touch_candidate {
                            let mut tc = DtbTouchCandidate::empty();
                            copy_bytes(
                                &mut tc.node_name,
                                &mut tc.node_name_len,
                                &frame.name[..frame.name_len as usize],
                            );
                            if frame.has_compat {
                                copy_bytes(
                                    &mut tc.compat,
                                    &mut tc.compat_len,
                                    &frame.compat[..frame.compat_len as usize],
                                );
                            }
                            copy_bytes(
                                &mut tc.parent_name,
                                &mut tc.parent_name_len,
                                &frame.parent_name[..frame.parent_name_len as usize],
                            );
                            tc.parent_bus_base = frame.parent_bus_base;
                            tc.reg_addr = frame.reg_base;
                            tc.status_ok = frame.status_ok;
                            tc.pinctrl_match = ts_pinctrl_match;
                            tc.irq_word0 = frame.timer_words[0];
                            tc.irq_word1 = frame.timer_words[1];
                            tc.irq_word2 = frame.timer_words[2];
                            tc.irq_words = core::cmp::min(frame.timer_word_count, 3) as u8;
                            tc.reset_gpio = frame.reset_gpio;
                            tc.irq_gpio = frame.irq_gpio;
                            tc.has_reset_gpio = frame.has_reset_gpio;
                            tc.has_irq_gpio = frame.has_irq_gpio;
                            if inv.touch_candidate_count < MAX_DTB_TOUCH_CANDIDATES {
                                inv.touch_candidates[inv.touch_candidate_count] = tc;
                                inv.touch_candidate_count += 1;
                            } else if tc.status_ok {
                                let mut slot = 0;
                                while slot < MAX_DTB_TOUCH_CANDIDATES {
                                    if !inv.touch_candidates[slot].status_ok {
                                        inv.touch_candidates[slot] = tc;
                                        break;
                                    }
                                    slot += 1;
                                }
                            }
                        }
                    }
                }
                FDT_PROP => {
                    if depth == 0 || cursor + 8 > struct_end {
                        return Err(DtbError::StructureMalformed);
                    }
                    let prop_len = read_be32(self.data, cursor)? as usize;
                    let name_offset = read_be32(self.data, cursor + 4)? as usize;
                    cursor += 8;

                    let prop_name = self.get_string(name_offset)?;
                    let padded = align4_checked(prop_len)?;
                    let next_cur = cursor.checked_add(padded).ok_or(DtbError::ArithmeticOverflow)?;
                    if next_cur > struct_end {
                        return Err(DtbError::StructureMalformed);
                    }
                    let val = &self.data[cursor..cursor + prop_len];
                    cursor = next_cur;

                    let cur_idx = depth - 1;
                    let cur = &mut stack[cur_idx];

                    if prop_name == "#address-cells" && prop_len == 4 {
                        cur.child_addr_cells = read_be32(val, 0)?;
                    } else if prop_name == "#size-cells" && prop_len == 4 {
                        cur.child_size_cells = read_be32(val, 0)?;
                    } else if prop_name == "#interrupt-cells" && prop_len == 4 {
                        cur.interrupt_cells = read_be32(val, 0)?;
                        cur.has_interrupt_cells = true;
                    } else if prop_name == "phandle" && prop_len == 4 {
                        cur.phandle = read_be32(val, 0)?;
                        if cur.is_pinctrl_subtree {
                            let cur_name = core::str::from_utf8(&cur.name[..cur.name_len as usize])
                                .unwrap_or("");
                            if cur_name == "ts_active" {
                                inv.ts_active_phandle = cur.phandle;
                            }
                        }
                    } else if prop_name == "pinctrl-0" && prop_len >= 4 {
                        cur.pinctrl_0 = read_be32(val, 0)?;
                    } else if (prop_name == "reset-gpios"
                        || prop_name == "touch,reset-gpio"
                        || prop_name == "ilitek,reset-gpio"
                        || prop_name == "reset-gpio")
                        && prop_len >= 8
                    {
                        cur.reset_gpio = read_be32(val, 4)?;
                        cur.has_reset_gpio = true;
                    } else if (prop_name == "irq-gpios"
                        || prop_name == "touch-gpios"
                        || prop_name == "touch,irq-gpio"
                        || prop_name == "ilitek,irq-gpio"
                        || prop_name == "irq-gpio")
                        && prop_len >= 8
                    {
                        cur.irq_gpio = read_be32(val, 4)?;
                        cur.has_irq_gpio = true;
                    } else if prop_name == "interrupt-parent" && prop_len == 4 {
                        let ph = read_be32(val, 0)?;
                        cur.int_parent = ph;
                        cur.has_int_parent = true;
                        if cur.is_root {
                            inv.root_interrupt_parent = ph;
                        }
                    } else if prop_name == "redistributor-stride" {
                        if prop_len == 8 {
                            cur.gic_stride = read_be64(val, 0)?;
                        } else if prop_len == 4 {
                            cur.gic_stride = read_be32(val, 0)? as u64;
                        }
                    } else if prop_name == "#redistributor-regions" && prop_len == 4 {
                        cur.dt_redist_regions = read_be32(val, 0)?;
                    } else if prop_name == "interrupts" && cur.is_soc_or_child {
                        let w_count = core::cmp::min(prop_len / 4, MAX_TIMER_INT_WORDS);
                        let mut wi = 0;
                        while wi < w_count {
                            cur.timer_words[wi] = read_be32(val, wi * 4)?;
                            wi += 1;
                        }
                        cur.timer_word_count = prop_len / 4;
                    } else if prop_name == "compatible" && prop_len > 0 {
                        let first_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        copy_bytes(&mut cur.compat, &mut cur.compat_len, &val[..first_end]);
                        cur.has_compat = true;
                        let first_s = core::str::from_utf8(&val[..first_end]).unwrap_or("");
                        if first_s == "qcom,i2c-geni" || first_s == "qcom,spi-geni" {
                            cur.is_bus_controller = true;
                        }
                        if slice_contains_touch_or_key(val) {
                            cur.compat_touch_hint = true;
                        }
                    } else if prop_name == "status" && prop_len > 0 {
                        let s_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        if let Ok(st) = core::str::from_utf8(&val[..s_end]) {
                            cur.status_ok = st == "okay" || st == "ok";
                        }
                    } else if prop_name == "no-map" {
                        cur.no_map = true;
                    } else if prop_name == "reusable" {
                        cur.reusable = true;
                    } else if prop_name == "iommus" {
                        cur.has_iommus = true;
                    } else if prop_name == "vcc-supply" {
                        cur.has_vcc_supply = true;
                    } else if prop_name == "vccq2-supply" {
                        cur.has_vccq2_supply = true;
                    } else if prop_name == "vdd-hba-supply" {
                        cur.has_vdd_hba_supply = true;
                    } else if prop_name == "vdda-phy-supply" {
                        // Only present in merged DTBO, never in base hanoip.dts.
                        cur.has_vdda_phy_supply = true;
                    } else if prop_name == "vdda-pll-supply" {
                        // Only present in merged DTBO, never in base hanoip.dts.
                        cur.has_vdda_pll_supply = true;
                    } else if prop_name == "qcom,ee" && prop_len == 4 {
                        cur.qcom_ee = read_be32(val, 0)?;
                        cur.has_qcom_ee = true;
                    } else if prop_name == "qcom,channel" && prop_len == 4 {
                        cur.qcom_channel = read_be32(val, 0)?;
                        cur.has_qcom_channel = true;
                    } else if prop_name == "bootargs" && cur.is_chosen && prop_len > 0 {
                        let b_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        copy_bytes(&mut inv.bootargs, &mut inv.bootargs_len, &val[..b_end]);
                        inv.ufs.bootargs_full_len = b_end.min(u16::MAX as usize) as u16;
                        if let Ok(full_bs) = core::str::from_utf8(&val[..b_end]) {
                            inv.ufs.bootargs_bootdevice_ufshc = full_bs.contains("1d84000.ufshc");
                            inv.ufs.bootargs_slot_b = full_bs.contains("androidboot.slot_suffix=_b");
                            if let Some(idx) = parse_dtbo_idx_from_bootargs(full_bs) {
                                inv.ufs.bootargs_dtbo_idx = idx;
                            }
                            if let Some(mac) = parse_mac_from_bootargs(full_bs, "wifimacaddr=") {
                                inv.wifi.mac_found = true;
                                inv.wifi.mac_addr = mac;
                            }
                            if let Some(mac) = parse_mac_from_bootargs(full_bs, "androidboot.btmacaddr=") {
                                inv.bt.mac_found = true;
                                inv.bt.mac_addr = mac;
                            }
                        }
                    } else if prop_name == "qcom,qpnp-rtc-write" {
                        inv.pmic_rtc_write_enabled = true;
                    } else if prop_name == "qcom,mdss-dsi-bl-pmic-control-type" && prop_len > 0 {
                        let b_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        if let Ok(kind) = core::str::from_utf8(&val[..b_end]) {
                            if kind == "bl_ctrl_dcs" {
                                inv.dsi_bl_is_dcs = true;
                            } else if kind == "bl_ctrl_wled" {
                                inv.dsi_bl_is_wled = true;
                            }
                        }
                    } else if prop_name == "qcom,mdss-dsi-bl-max-level" && prop_len == 4 {
                        inv.dsi_bl_max_level = read_be32(val, 0)?;
                    } else if prop_name == "qcom,mdss-dsi-bl-2bytes-enable" {
                        inv.dsi_bl_2bytes = prop_len == 0 || read_be32(val, 0)? != 0;
                    } else if prop_name == "qcom,enable-cabc" || prop_name == "qcom,cabc" {
                        inv.wled_cabc_enabled = true;
                    } else if prop_name == "clock-frequency" && prop_len == 4 {
                        cur.timer_freq = read_be32(val, 0)?;
                    } else if prop_name == "enable-method" && cur.is_cpu_node && prop_len > 0 {
                        let s_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        if let Ok(m) = core::str::from_utf8(&val[..s_end]) {
                            cur.cpu_enable_method = match m {
                                "psci" => DtbCpuEnableMethod::Psci,
                                "spin-table" => DtbCpuEnableMethod::SpinTable,
                                _ => DtbCpuEnableMethod::Other,
                            };
                        }
                    } else if prop_name == "method" && cur.is_soc_or_child && prop_len > 0 {
                        let s_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        if let Ok(m) = core::str::from_utf8(&val[..s_end]) {
                            cur.psci_method = match m {
                                "smc" => DtbPsciConduit::Smc,
                                "hvc" => DtbPsciConduit::Hvc,
                                _ => DtbPsciConduit::Unknown,
                            };
                        }
                    } else if prop_name == "cpu_on" && cur.is_soc_or_child && prop_len == 4 {
                        cur.psci_cpu_on = read_be32(val, 0)?;
                        cur.has_psci_cpu_on = true;
                    } else if prop_name == "cpu_off" && cur.is_soc_or_child && prop_len == 4 {
                        cur.psci_cpu_off = read_be32(val, 0)?;
                        cur.has_psci_cpu_off = true;
                    } else if prop_name == "device_type" {
                        let s_end = val.iter().position(|&b| b == 0).unwrap_or(val.len());
                        let dt = core::str::from_utf8(&val[..s_end]);
                        if cur_idx == 1 && dt == Ok("memory") {
                            cur.is_memory = true;
                            saw_memory_node = true;
                        } else if cur.is_cpu_node && dt == Ok("cpu") {
                            cur.is_cpu_device_type = true;
                        }
                    } else if prop_name == "size" && cur.is_reserved_child {
                        if let Some(sz) = parse_cells_u64(val, 0, cur.self_size_cells) {
                            cur.dyn_size = sz;
                        }
                    } else if prop_name == "reg" {
                        if cur.is_memory {
                            parse_memory_reg(
                                val,
                                cur.self_addr_cells,
                                cur.self_size_cells,
                                inv,
                                &mut saw_zero_placeholder,
                            )?;
                        } else if cur.is_reserved_child {
                            if prop_len > 0 {
                                let (b, s, _) = parse_single_reg_pair(
                                    val,
                                    cur.self_addr_cells,
                                    cur.self_size_cells,
                                )?;
                                if b.checked_add(s).is_none() {
                                    return Err(DtbError::ArithmeticOverflow);
                                }
                                if cur.self_size_cells == 0 {
                                    return Err(DtbError::InvalidMemoryRegion);
                                }
                                cur.has_reg = true;
                                cur.reg_base = b;
                                cur.reg_size = s;
                                cur.reg_bytes_offset = cursor - padded;
                                cur.reg_bytes_len = prop_len;
                            }
                        } else if cur.is_cpu_node && prop_len > 0 {
                            if let Some(mpidr) = parse_cells_u64(val, 0, cur.self_addr_cells) {
                                cur.cpu_mpidr = mpidr;
                                cur.has_cpu_mpidr = true;
                            }
                        } else if cur.is_soc_or_child && prop_len > 0 {
                            cur.reg_bytes_offset = cursor - padded;
                            cur.reg_bytes_len = prop_len;
                            if let Ok((b, s, second)) = parse_single_reg_pair(
                                val,
                                cur.self_addr_cells,
                                cur.self_size_cells,
                            ) {
                                cur.has_reg = true;
                                cur.reg_base = b;
                                cur.reg_size = s;
                                if let Some((b2, s2)) = second {
                                    cur.reg_aux_base = b2;
                                    cur.reg_aux_size = s2;
                                }
                            }
                        }
                    }
                }
                FDT_NOP => {}
                FDT_END => {
                    saw_end = true;
                    break;
                }
                _ => return Err(DtbError::StructureMalformed),
            }
        }

        if !saw_end || depth != 0 {
            return Err(DtbError::StructureMalformed);
        }

        if inv.ram_bank_count > 0 {
            inv.ram_status = RamDiscoveryStatus::Populated;
        } else if saw_zero_placeholder || (saw_memory_node && inv.ram_bank_count == 0) {
            inv.ram_status = RamDiscoveryStatus::PlaceholderZero;
        } else {
            inv.ram_status = RamDiscoveryStatus::NotFound;
        }

        Ok(())
    }

    pub fn discover_inventory(&self) -> Result<DtbInventory, DtbError> {
        let mut inv = DtbInventory::empty();
        self.discover_inventory_into(&mut inv)?;
        Ok(inv)
    }

    /// Discover primary physical RAM bank (preserves existing API for QEMU virt / boot checks).
    pub fn discover_memory(&self) -> Result<PhysicalMemoryRegion, DtbError> {
        let inv = self.discover_inventory()?;
        if inv.ram_bank_count == 0 {
            return Err(DtbError::MemoryNodeNotFound);
        }
        let bank = inv.ram_banks[0];
        let base = usize::try_from(bank.base).map_err(|_| DtbError::ArithmeticOverflow)?;
        let size = usize::try_from(bank.size).map_err(|_| DtbError::ArithmeticOverflow)?;
        Ok(PhysicalMemoryRegion { base, size })
    }
}

fn parse_memory_reg(
    val: &[u8],
    addr_cells: u32,
    size_cells: u32,
    inv: &mut DtbInventory,
    saw_zero_placeholder: &mut bool,
) -> Result<(), DtbError> {
    if addr_cells == 0 || addr_cells > 2 || size_cells == 0 || size_cells > 2 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    if val.is_empty() {
        *saw_zero_placeholder = true;
        return Ok(());
    }
    let stride = ((addr_cells + size_cells) as usize) * 4;
    if val.len() % stride != 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }

    let mut off = 0;
    while off < val.len() {
        let base = parse_cells_u64(val, off, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
        let size = parse_cells_u64(val, off + (addr_cells as usize) * 4, size_cells)
            .ok_or(DtbError::InvalidMemoryRegion)?;
        off += stride;

        if base == 0 && size == 0 {
            *saw_zero_placeholder = true;
            continue;
        }
        if size == 0 {
            return Err(DtbError::InvalidMemoryRegion);
        }
        let new_end = base.checked_add(size).ok_or(DtbError::ArithmeticOverflow)?;

        let mut i = 0;
        while i < inv.ram_bank_count {
            let existing = inv.ram_banks[i];
            let ex_end = existing.base + existing.size;
            if ranges_overlap(base, new_end, existing.base, ex_end) {
                return Err(DtbError::OverlappingRegions);
            }
            i += 1;
        }

        if inv.ram_bank_count < MAX_RAM_BANKS {
            inv.ram_banks[inv.ram_bank_count] = DtbRamBank { base, size };
            inv.ram_bank_count += 1;
            inv.total_ram_bytes = inv
                .total_ram_bytes
                .checked_add(size)
                .ok_or(DtbError::ArithmeticOverflow)?;
        }
    }
    Ok(())
}

fn parse_single_reg_pair(
    val: &[u8],
    addr_cells: u32,
    size_cells: u32,
) -> Result<(u64, u64, Option<(u64, u64)>), DtbError> {
    if addr_cells == 0 || addr_cells > 2 || size_cells > 2 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let stride = ((addr_cells + size_cells) as usize) * 4;
    if val.len() < stride || val.len() % stride != 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let b0 = parse_cells_u64(val, 0, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
    let s0 = if size_cells > 0 {
        parse_cells_u64(val, (addr_cells as usize) * 4, size_cells).unwrap_or(0)
    } else {
        0
    };
    let second = if val.len() >= stride * 2 {
        let b1 = parse_cells_u64(val, stride, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
        let s1 = if size_cells > 0 {
            parse_cells_u64(val, stride + (addr_cells as usize) * 4, size_cells).unwrap_or(0)
        } else {
            0
        };
        Some((b1, s1))
    } else {
        None
    };
    Ok((b0, s0, second))
}

fn parse_gic_reg_tuples(
    val: &[u8],
    addr_cells: u32,
    size_cells: u32,
    dt_redist_regions: u32,
    gic: &mut DtbGicInfo,
) -> Result<(), DtbError> {
    if addr_cells == 0 || addr_cells > 2 || size_cells == 0 || size_cells > 2 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    if dt_redist_regions == 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let expected_regions = dt_redist_regions as usize;
    if expected_regions > MAX_GICR_REGIONS {
        return Err(DtbError::InvalidMemoryRegion);
    }

    let stride = ((addr_cells + size_cells) as usize) * 4;
    if val.len() < stride * 2 || val.len() % stride != 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let tuple_count = val.len() / stride;
    if tuple_count < 1 + expected_regions {
        return Err(DtbError::InvalidMemoryRegion);
    }

    let gicd_base = parse_cells_u64(val, 0, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
    let gicd_size = parse_cells_u64(val, (addr_cells as usize) * 4, size_cells)
        .ok_or(DtbError::InvalidMemoryRegion)?;
    if gicd_base == 0 || gicd_size == 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let gicd_end = gicd_base.checked_add(gicd_size).ok_or(DtbError::ArithmeticOverflow)?;

    let mut regions = [DtbGicRegion::empty(); MAX_GICR_REGIONS];
    for idx in 0..expected_regions {
        let off = (idx + 1) * stride;
        let base = parse_cells_u64(val, off, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
        let size = parse_cells_u64(val, off + (addr_cells as usize) * 4, size_cells)
            .ok_or(DtbError::InvalidMemoryRegion)?;
        if base == 0 || size == 0 {
            return Err(DtbError::InvalidMemoryRegion);
        }
        let end = base.checked_add(size).ok_or(DtbError::ArithmeticOverflow)?;
        if ranges_overlap(gicd_base, gicd_end, base, end) {
            return Err(DtbError::OverlappingRegions);
        }
        for prev in 0..idx {
            let pr = regions[prev];
            let pr_end = pr.base + pr.size;
            if ranges_overlap(base, end, pr.base, pr_end) {
                return Err(DtbError::OverlappingRegions);
            }
        }
        regions[idx] = DtbGicRegion { base, size };
    }

    gic.gicd_base = gicd_base;
    gic.gicd_size = gicd_size;
    gic.gicr_regions = regions;
    gic.gicr_region_count = expected_regions;
    Ok(())
}

fn parse_spmi_reg_tuples(
    val: &[u8],
    addr_cells: u32,
    size_cells: u32,
    spmi: &mut DtbSpmiInfo,
) -> Result<(), DtbError> {
    if addr_cells == 0 || addr_cells > 2 || size_cells == 0 || size_cells > 2 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let stride = ((addr_cells + size_cells) as usize) * 4;
    if val.len() < stride || val.len() % stride != 0 {
        return Err(DtbError::InvalidMemoryRegion);
    }
    let tuple_count = val.len() / stride;
    let pairs = [
        (&mut spmi.core_base, &mut spmi.core_size),
        (&mut spmi.chnls_base, &mut spmi.chnls_size),
        (&mut spmi.obsrvr_base, &mut spmi.obsrvr_size),
        (&mut spmi.intr_base, &mut spmi.intr_size),
        (&mut spmi.cnfg_base, &mut spmi.cnfg_size),
    ];
    let limit = core::cmp::min(tuple_count, pairs.len());
    let mut idx = 0usize;
    for (out_base, out_size) in pairs.into_iter().take(limit) {
        let off = idx * stride;
        let base = parse_cells_u64(val, off, addr_cells).ok_or(DtbError::InvalidMemoryRegion)?;
        let size = parse_cells_u64(val, off + (addr_cells as usize) * 4, size_cells)
            .ok_or(DtbError::InvalidMemoryRegion)?;
        if base == 0 || size == 0 {
            return Err(DtbError::InvalidMemoryRegion);
        }
        let _ = base.checked_add(size).ok_or(DtbError::ArithmeticOverflow)?;
        *out_base = base;
        *out_size = size;
        idx += 1;
    }
    Ok(())
}

fn slice_contains_touch_or_key(raw: &[u8]) -> bool {
    let mut start = 0;
    while start < raw.len() {
        let mut end = start;
        while end < raw.len() && raw[end] != 0 {
            end += 1;
        }
        if let Ok(s) = core::str::from_utf8(&raw[start..end]) {
            if s.contains("touch")
                || s.contains("ilitek")
                || s.contains("novatek")
                || s.contains("nt36")
                || s.contains("ili98")
                || s.contains("goodix")
                || s.contains("focal")
                || s.contains("ft87")
                || s.contains("synaptics")
                || s.contains("himax")
                || s.contains("chipone")
                || s.contains("elan")
                || s.contains("atmel")
                || s.contains("gpio-keys")
            {
                return true;
            }
        }
        start = end + 1;
    }
    false
}

fn classify_mmio_node(name: &str, compat: &str, has_compat: bool) -> Option<MmioCategory> {
    if has_compat {
        if compat == "arm,gic-v3" || compat == "arm,cortex-a15-gic" {
            return Some(MmioCategory::Gic);
        }
        if compat.starts_with("qcom,pdc") {
            return Some(MmioCategory::Pdc);
        }
        if compat == "arm,armv8-timer" || compat == "arm,armv7-timer-mem" {
            return Some(MmioCategory::Timer);
        }
        if compat.contains("pinctrl") && !compat.contains("spmi") {
            return Some(MmioCategory::Tlmm);
        }
        if compat == "qcom,sde-kms"
            || compat.starts_with("qcom,dsi-ctrl")
            || compat == "simple-framebuffer"
        {
            return Some(MmioCategory::Display);
        }
        if compat.contains("touch")
            || compat.contains("ilitek")
            || compat.contains("goodix")
            || compat.contains("focaltech")
            || compat.contains("novatek")
            || compat.contains("synaptics")
            || compat == "qcom,i2c-geni"
            || compat == "qcom,spi-geni"
        {
            return Some(MmioCategory::TouchOrBus);
        }
        if compat == "qcom,msm-geni-console"
            || compat == "qcom,msm-geni-serial-hs"
            || compat == "arm,pl011"
        {
            return Some(MmioCategory::Uart);
        }
        if compat == "qcom,ufshc" || compat.starts_with("qcom,sdhci") {
            return Some(MmioCategory::Storage);
        }
        if compat == "qcom,spmi-pmic-arb" {
            return Some(MmioCategory::PmicSpmi);
        }
        if compat.starts_with("qcom,tsens") {
            return Some(MmioCategory::ThermalTsens);
        }
        if compat == "snps,dwc3" {
            return Some(MmioCategory::UsbDwc3);
        }
        if compat == "arm,pl031" || compat == "qcom,qpnp-rtc" {
            return Some(MmioCategory::Rtc);
        }
    }
    if name.contains("touch") {
        return Some(MmioCategory::TouchOrBus);
    }
    None
}

fn parse_cells_u64(data: &[u8], offset: usize, cells: u32) -> Option<u64> {
    match cells {
        1 => read_be32(data, offset).ok().map(|v| v as u64),
        2 => read_be64(data, offset).ok(),
        _ => None,
    }
}

fn read_be32(data: &[u8], offset: usize) -> Result<u32, DtbError> {
    let end = offset.checked_add(4).ok_or(DtbError::ArithmeticOverflow)?;
    if end > data.len() {
        return Err(DtbError::StructureMalformed);
    }
    Ok(u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]))
}

fn read_be64(data: &[u8], offset: usize) -> Result<u64, DtbError> {
    let end = offset.checked_add(8).ok_or(DtbError::ArithmeticOverflow)?;
    if end > data.len() {
        return Err(DtbError::StructureMalformed);
    }
    Ok(u64::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ]))
}

fn read_cstr(data: &[u8], offset: usize, limit: usize) -> Result<&str, DtbError> {
    if offset >= limit || limit > data.len() {
        return Err(DtbError::StructureMalformed);
    }
    let sub = &data[offset..limit];
    let mut len = 0;
    while len < sub.len() && sub[len] != 0 {
        len += 1;
    }
    if len == sub.len() {
        return Err(DtbError::StructureMalformed);
    }
    core::str::from_utf8(&sub[..len]).map_err(|_| DtbError::StructureMalformed)
}

fn align4_checked(val: usize) -> Result<usize, DtbError> {
    val.checked_add(3)
        .map(|v| v & !3)
        .ok_or(DtbError::ArithmeticOverflow)
}

fn copy_bytes<const N: usize>(dst: &mut [u8; N], dst_len: &mut u8, src: &[u8]) {
    let n = core::cmp::min(src.len(), N);
    let mut i = 0;
    while i < n {
        dst[i] = src[i];
        i += 1;
    }
    *dst_len = n as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FdtBuilder {
        struct_buf: Vec<u8>,
        strings_buf: Vec<u8>,
        rsv_buf: Vec<u8>,
    }

    impl FdtBuilder {
        fn new() -> Self {
            Self {
                struct_buf: Vec::new(),
                strings_buf: Vec::new(),
                rsv_buf: Vec::new(),
            }
        }

        fn add_memreserve(&mut self, addr: u64, size: u64) {
            self.rsv_buf.extend_from_slice(&addr.to_be_bytes());
            self.rsv_buf.extend_from_slice(&size.to_be_bytes());
        }

        fn push_u32(buf: &mut Vec<u8>, v: u32) {
            buf.extend_from_slice(&v.to_be_bytes());
        }

        fn pad4(buf: &mut Vec<u8>) {
            while buf.len() % 4 != 0 {
                buf.push(0);
            }
        }

        fn intern_string(&mut self, s: &str) -> u32 {
            let bytes = s.as_bytes();
            let mut pos = 0;
            while pos + bytes.len() < self.strings_buf.len() {
                if &self.strings_buf[pos..pos + bytes.len()] == bytes
                    && self.strings_buf[pos + bytes.len()] == 0
                {
                    return pos as u32;
                }
                pos += 1;
            }
            let off = self.strings_buf.len() as u32;
            self.strings_buf.extend_from_slice(bytes);
            self.strings_buf.push(0);
            off
        }

        fn begin_node(&mut self, name: &str) {
            Self::push_u32(&mut self.struct_buf, FDT_BEGIN_NODE);
            self.struct_buf.extend_from_slice(name.as_bytes());
            self.struct_buf.push(0);
            Self::pad4(&mut self.struct_buf);
        }

        fn end_node(&mut self) {
            Self::push_u32(&mut self.struct_buf, FDT_END_NODE);
        }

        fn prop_bytes(&mut self, name: &str, val: &[u8]) {
            let name_off = self.intern_string(name);
            Self::push_u32(&mut self.struct_buf, FDT_PROP);
            Self::push_u32(&mut self.struct_buf, val.len() as u32);
            Self::push_u32(&mut self.struct_buf, name_off);
            self.struct_buf.extend_from_slice(val);
            Self::pad4(&mut self.struct_buf);
        }

        fn prop_u32(&mut self, name: &str, val: u32) {
            self.prop_bytes(name, &val.to_be_bytes());
        }

        fn prop_str(&mut self, name: &str, val: &str) {
            let mut v = Vec::from(val.as_bytes());
            v.push(0);
            self.prop_bytes(name, &v);
        }

        fn prop_u64_pairs(&mut self, name: &str, pairs: &[(u64, u64)]) {
            let mut v = Vec::new();
            for &(a, b) in pairs {
                v.extend_from_slice(&a.to_be_bytes());
                v.extend_from_slice(&b.to_be_bytes());
            }
            self.prop_bytes(name, &v);
        }

        fn prop_u32_pairs(&mut self, name: &str, pairs: &[(u32, u32)]) {
            let mut v = Vec::new();
            for &(a, b) in pairs {
                v.extend_from_slice(&a.to_be_bytes());
                v.extend_from_slice(&b.to_be_bytes());
            }
            self.prop_bytes(name, &v);
        }

        fn prop_u32_slice(&mut self, name: &str, words: &[u32]) {
            let mut v = Vec::new();
            for &w in words {
                v.extend_from_slice(&w.to_be_bytes());
            }
            self.prop_bytes(name, &v);
        }

        fn build(mut self, terminate_rsv: bool, emit_fdt_end: bool) -> Vec<u8> {
            if terminate_rsv {
                self.rsv_buf.extend_from_slice(&0u64.to_be_bytes());
                self.rsv_buf.extend_from_slice(&0u64.to_be_bytes());
            }
            if emit_fdt_end {
                Self::push_u32(&mut self.struct_buf, FDT_END);
            }

            let off_mem_rsvmap = FDT_HEADER_SIZE as u32;
            let off_dt_struct = off_mem_rsvmap + self.rsv_buf.len() as u32;
            let size_dt_struct = self.struct_buf.len() as u32;
            let off_dt_strings = off_dt_struct + size_dt_struct;
            let size_dt_strings = self.strings_buf.len() as u32;
            let totalsize = off_dt_strings + size_dt_strings;

            let mut out = Vec::with_capacity(totalsize as usize);
            out.extend_from_slice(&FDT_MAGIC.to_be_bytes());
            out.extend_from_slice(&totalsize.to_be_bytes());
            out.extend_from_slice(&off_dt_struct.to_be_bytes());
            out.extend_from_slice(&off_dt_strings.to_be_bytes());
            out.extend_from_slice(&off_mem_rsvmap.to_be_bytes());
            out.extend_from_slice(&17u32.to_be_bytes());
            out.extend_from_slice(&16u32.to_be_bytes());
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&size_dt_strings.to_be_bytes());
            out.extend_from_slice(&size_dt_struct.to_be_bytes());
            out.extend_from_slice(&self.rsv_buf);
            out.extend_from_slice(&self.struct_buf);
            out.extend_from_slice(&self.strings_buf);
            out
        }
    }

    #[test]
    fn test_valid_dtb_parsing_multibank_reserved_and_mmio() {
        let mut b = FdtBuilder::new();
        b.add_memreserve(0x8100_0000, 0x10_0000);
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("memory@80000000");
        b.prop_str("device_type", "memory");
        b.prop_u64_pairs(
            "reg",
            &[
                (0x8000_0000, 0x8000_0000),
                (0x1_0000_0000, 0x1_0000_0000),
            ],
        );
        b.end_node();

        b.begin_node("reserved-memory");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("hyp_region@85700000");
        b.prop_bytes("no-map", &[]);
        b.prop_u64_pairs("reg", &[(0x8570_0000, 0x0060_0000)]);
        b.end_node();
        b.begin_node("linux,cma");
        b.prop_bytes("reusable", &[]);
        b.prop_bytes("size", &0x0200_0000u64.to_be_bytes());
        b.end_node();
        b.end_node();

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);

        b.begin_node("interrupt-controller@17a00000");
        b.prop_str("compatible", "arm,gic-v3");
        b.prop_u32_pairs("reg", &[(0x17a0_0000, 0x1_0000), (0x17a6_0000, 0x10_0000)]);
        b.end_node();

        b.begin_node("pinctrl@3400000");
        b.prop_str("compatible", "qcom,sdmmagpie-pinctrl");
        b.prop_u32_pairs("reg", &[(0x0340_0000, 0x00dc_2000)]);
        b.end_node();

        b.begin_node("timer");
        b.prop_str("compatible", "arm,armv8-timer");
        b.prop_u32("clock-frequency", 19_200_000);
        b.end_node();

        b.end_node();
        b.end_node();

        let dtb = b.build(true, true);
        let parser = DtbParser::from_bytes(&dtb).expect("valid DTB must parse");
        let inv = parser.discover_inventory().expect("valid inventory");
        assert_eq!(inv.ram_status, RamDiscoveryStatus::Populated);
        assert_eq!(inv.ram_bank_count, 2);
        assert_eq!(inv.total_ram_bytes, 0x1_8000_0000);
        assert_eq!(inv.memreserve_count, 1);
        assert_eq!(inv.reserved_count, 2);
        assert_eq!(inv.dynamic_reserved_count, 1);
        assert_eq!(inv.dynamic_reserved_bytes, 0x0200_0000);
        assert_eq!(inv.timer_clock_hz, 19_200_000);

        let gic = inv.find_first_by_category(MmioCategory::Gic).expect("GIC found");
        assert_eq!(gic.base, 0x17a0_0000);
        assert_eq!(gic.aux_base, 0x17a6_0000);
        let tlmm = inv.find_first_by_category(MmioCategory::Tlmm).expect("TLMM found");
        assert_eq!(tlmm.base, 0x0340_0000);

        let primary = parser.discover_memory().expect("primary memory");
        assert_eq!(primary.base, 0x8000_0000);
        assert_eq!(primary.size, 0x8000_0000);
    }

    #[test]
    fn test_real_hanoip_dtb_asset_discovery() {
        let dtb_bytes: &[u8] = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let parser = DtbParser::from_bytes(dtb_bytes).expect("real hanoip.dtb header must parse");
        let inv = parser.discover_inventory().expect("real hanoip.dtb inventory must parse");
        assert_eq!(inv.ram_status, RamDiscoveryStatus::PlaceholderZero);
        assert_eq!(inv.ram_bank_count, 0);
        assert_eq!(inv.reserved_count, 18);
        assert_eq!(inv.dynamic_reserved_count, 6);
        assert!(inv.has_touch_pinctrl);
        assert_eq!(inv.timer_clock_hz, 19_200_000);
        assert!(inv.count_overlapping_reserved(0x8000_0000, 0x9000_0000) > 0);
        assert_eq!(inv.lowest_reserved_above(0x8000_0000, 0x9000_0000), Some(0x8570_0000));
        assert!(inv.find_first_by_category(MmioCategory::Gic).is_some());
        assert!(inv.find_first_by_category(MmioCategory::Tlmm).is_some());
        assert!(inv.find_first_by_category(MmioCategory::Display).is_some());
        assert!(inv.find_first_by_category(MmioCategory::Uart).is_some());
        assert!(inv.find_first_by_category(MmioCategory::Storage).is_some());
        let spmi = inv.find_first_by_category(MmioCategory::PmicSpmi).expect("SPMI PMIC Arbiter found");
        assert_eq!(spmi.base, 0x0C44_0000);
        let tsens = inv.find_first_by_category(MmioCategory::ThermalTsens).expect("TSENS thermal sensor found");
        assert_eq!(tsens.base, 0x0C22_2000);
        assert_eq!(tsens.aux_base, 0x0C26_3000);
        let dwc3 = inv.find_first_by_category(MmioCategory::UsbDwc3).expect("USB DWC3 controller found");
        assert_eq!(dwc3.base, 0x0A60_0000);
        assert_eq!(dwc3.size, 0xCD00);
        let rtc = inv.find_by_category_and_compat(MmioCategory::Rtc, "qcom,qpnp-rtc").expect("PM6150 QPNP RTC found");
        assert!(rtc.status_ok);
        assert!(inv.pmic_rtc_write_enabled);
        assert!(matches!(parser.discover_memory(), Err(DtbError::MemoryNodeNotFound)));
    }

    #[test]
    fn test_invalid_magic() {
        let mut dtb = FdtBuilder::new().build(true, true);
        dtb[0..4].copy_from_slice(&0xdead_beefu32.to_be_bytes());
        assert_eq!(DtbParser::from_bytes(&dtb).err(), Some(DtbError::InvalidMagic(0xdead_beef)));
    }

    #[test]
    fn test_truncated_header() {
        let dtb = [0xd0u8, 0x0d, 0xfe, 0xed, 0, 0, 0, 40];
        assert_eq!(DtbParser::from_bytes(&dtb).err(), Some(DtbError::TruncatedHeader));
    }

    #[test]
    fn test_invalid_total_size() {
        let mut dtb = FdtBuilder::new().build(true, true);
        // Declared totalsize larger than backing slice
        let bigger = (dtb.len() as u32) + 64;
        dtb[4..8].copy_from_slice(&bigger.to_be_bytes());
        assert_eq!(DtbParser::from_bytes(&dtb).err(), Some(DtbError::InvalidTotalSize));

        // Declared totalsize smaller than FDT header (40 bytes)
        dtb[4..8].copy_from_slice(&32u32.to_be_bytes());
        assert_eq!(DtbParser::from_bytes(&dtb).err(), Some(DtbError::InvalidTotalSize));
    }

    #[test]
    fn test_malformed_structure_and_offsets() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.end_node();
        // Missing FDT_END token
        let no_end = b.build(true, false);
        let p = DtbParser::from_bytes(&no_end).expect("header ok");
        assert_eq!(p.discover_inventory().err(), Some(DtbError::StructureMalformed));

        // Invalid token opcode
        let mut b2 = FdtBuilder::new();
        b2.struct_buf.extend_from_slice(&0xDEAD_0000u32.to_be_bytes());
        let bad_tok = b2.build(true, true);
        let p2 = DtbParser::from_bytes(&bad_tok).expect("header ok");
        assert_eq!(p2.discover_inventory().err(), Some(DtbError::StructureMalformed));

        // Corrupt struct offset past totalsize
        let mut bad_off = FdtBuilder::new().build(true, true);
        bad_off[8..12].copy_from_slice(&0x1000u32.to_be_bytes());
        assert_eq!(DtbParser::from_bytes(&bad_off).err(), Some(DtbError::InvalidOffsets));
    }

    #[test]
    fn test_invalid_memory_range() {
        // Non-zero base with zero size
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("memory@80000000");
        b.prop_str("device_type", "memory");
        b.prop_u64_pairs("reg", &[(0x8000_0000, 0)]);
        b.end_node();
        b.end_node();
        let dtb = b.build(true, true);
        let p = DtbParser::from_bytes(&dtb).unwrap();
        assert_eq!(p.discover_inventory().err(), Some(DtbError::InvalidMemoryRegion));

        // Misaligned reg byte count (12 bytes for #address-cells=2, #size-cells=2)
        let mut b2 = FdtBuilder::new();
        b2.begin_node("");
        b2.prop_u32("#address-cells", 2);
        b2.prop_u32("#size-cells", 2);
        b2.begin_node("memory");
        b2.prop_bytes("reg", &[0u8; 12]);
        b2.end_node();
        b2.end_node();
        let dtb2 = b2.build(true, true);
        let p2 = DtbParser::from_bytes(&dtb2).unwrap();
        assert_eq!(p2.discover_inventory().err(), Some(DtbError::InvalidMemoryRegion));
    }

    #[test]
    fn test_reserved_memory_and_overlap_checks() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("memory@80000000");
        b.prop_u64_pairs("reg", &[(0x8000_0000, 0x2000_0000)]);
        b.end_node();
        b.begin_node("reserved-memory");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("hyp_region@85700000");
        b.prop_bytes("no-map", &[]);
        b.prop_u64_pairs("reg", &[(0x8570_0000, 0x0060_0000)]);
        b.end_node();
        b.begin_node("splash@9c000000");
        b.prop_u64_pairs("reg", &[(0x9c00_0000, 0x0170_0000)]);
        b.end_node();
        b.end_node();
        b.end_node();

        let dtb = b.build(true, true);
        let inv = DtbParser::from_bytes(&dtb).unwrap().discover_inventory().unwrap();
        assert_eq!(inv.reserved_count, 2);
        assert!(inv.reserved_regions[0].no_map);
        assert_eq!(inv.count_overlapping_reserved(0x8000_0000, 0x9000_0000), 1);
        assert_eq!(inv.lowest_reserved_above(0x8000_0000, 0x9000_0000), Some(0x8570_0000));
    }

    #[test]
    fn test_overlapping_ram_banks() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("memory@80000000");
        b.prop_u64_pairs(
            "reg",
            &[(0x8000_0000, 0x1000_0000), (0x8800_0000, 0x1000_0000)],
        );
        b.end_node();
        b.end_node();
        let dtb = b.build(true, true);
        let p = DtbParser::from_bytes(&dtb).unwrap();
        assert_eq!(p.discover_inventory().err(), Some(DtbError::OverlappingRegions));
    }

    #[test]
    fn test_arithmetic_overflow() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("memory@fffff00000000000");
        b.prop_u64_pairs("reg", &[(u64::MAX - 0x1000, 0x2000)]);
        b.end_node();
        b.end_node();
        let dtb = b.build(true, true);
        let p = DtbParser::from_bytes(&dtb).unwrap();
        assert_eq!(p.discover_inventory().err(), Some(DtbError::ArithmeticOverflow));

        // Total RAM overflow across two disjoint high banks
        let mut b2 = FdtBuilder::new();
        b2.begin_node("");
        b2.prop_u32("#address-cells", 2);
        b2.prop_u32("#size-cells", 2);
        b2.begin_node("memory");
        b2.prop_u64_pairs(
            "reg",
            &[
                (0x1000, 0x8000_0000_0000_0000),
                (0x8000_0000_0000_1000, 0x8000_0000_0000_0000),
            ],
        );
        b2.end_node();
        b2.end_node();
        let dtb2 = b2.build(true, true);
        let p2 = DtbParser::from_bytes(&dtb2).unwrap();
        assert_eq!(p2.discover_inventory().err(), Some(DtbError::ArithmeticOverflow));
    }

    #[test]
    fn test_empty_memory_inventory() {
        // Missing /memory node
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.end_node();
        let dtb = b.build(true, true);
        let p = DtbParser::from_bytes(&dtb).unwrap();
        let inv = p.discover_inventory().unwrap();
        assert_eq!(inv.ram_status, RamDiscoveryStatus::NotFound);
        assert_eq!(inv.ram_bank_count, 0);
        assert_eq!(inv.total_ram_bytes, 0);
        assert_eq!(p.discover_memory().err(), Some(DtbError::MemoryNodeNotFound));

        // Zero placeholder /memory node
        let mut b2 = FdtBuilder::new();
        b2.begin_node("");
        b2.prop_u32("#address-cells", 2);
        b2.prop_u32("#size-cells", 2);
        b2.begin_node("memory");
        b2.prop_u64_pairs("reg", &[(0, 0)]);
        b2.end_node();
        b2.end_node();
        let dtb2 = b2.build(true, true);
        let inv2 = DtbParser::from_bytes(&dtb2).unwrap().discover_inventory().unwrap();
        assert_eq!(inv2.ram_status, RamDiscoveryStatus::PlaceholderZero);
        assert_eq!(inv2.ram_bank_count, 0);
    }

    #[test]
    fn test_gicv3_dt_parsing_multi_region_stride_and_timer_cells() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.prop_u32("interrupt-parent", 0x1);

        b.begin_node("cpus");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 0);
        for aff1 in 0u64..4 {
            let name = format!("cpu@{:x}", aff1 * 0x100);
            b.begin_node(&name);
            b.prop_str("device_type", "cpu");
            b.prop_bytes("reg", &(aff1 << 8).to_be_bytes());
            b.end_node();
        }
        b.end_node();

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);

        b.begin_node("interrupt-controller@b220000");
        b.prop_str("compatible", "qcom,pdc-sdmmagpie");
        b.prop_u32("phandle", 0x1);
        b.prop_u32("#interrupt-cells", 3);
        b.prop_u32("interrupt-parent", 0x1a);
        b.prop_u32_pairs("reg", &[(0x0b22_0000, 0x400)]);
        b.end_node();

        b.begin_node("interrupt-controller@17a00000");
        b.prop_str("compatible", "arm,gic-v3");
        b.prop_u32("phandle", 0x1a);
        b.prop_u32("#interrupt-cells", 3);
        b.prop_u32("#redistributor-regions", 2);
        b.prop_u32_slice("redistributor-stride", &[0x0, 0x0002_0000]);
        b.prop_u32_pairs(
            "reg",
            &[
                (0x17a0_0000, 0x0001_0000),
                (0x17a6_0000, 0x0010_0000),
                (0x17c0_0000, 0x0004_0000),
            ],
        );
        b.end_node();

        b.begin_node("timer");
        b.prop_str("compatible", "arm,armv8-timer");
        b.prop_u32("clock-frequency", 19_200_000);
        b.prop_u32_slice(
            "interrupts",
            &[1, 1, 0xf08, 1, 2, 0xf08, 1, 3, 0xf08, 1, 0, 0xf08],
        );
        b.end_node();

        b.end_node();
        b.end_node();

        let dtb = b.build(true, true);
        let inv = DtbParser::from_bytes(&dtb).unwrap().discover_inventory().unwrap();
        assert!(inv.gic.found);
        assert!(inv.gic.status_ok);
        assert_eq!(inv.gic.range_error, None);
        assert_eq!(inv.gic.gicd_base, 0x17a0_0000);
        assert_eq!(inv.gic.gicd_size, 0x0001_0000);
        assert_eq!(inv.gic.dt_redistributor_regions, 2);
        assert_eq!(inv.gic.gicr_region_count, 2);
        assert_eq!(
            inv.gic.gicr_regions[0],
            DtbGicRegion {
                base: 0x17a6_0000,
                size: 0x0010_0000
            }
        );
        assert_eq!(
            inv.gic.gicr_regions[1],
            DtbGicRegion {
                base: 0x17c0_0000,
                size: 0x0004_0000
            }
        );
        assert_eq!(inv.gic.redistributor_stride, 0x0002_0000);
        assert_eq!(inv.gic.interrupt_cells, 3);
        assert!(inv.gic.has_interrupt_cells);
        assert_eq!(inv.root_interrupt_parent, 0x1);
        assert!(inv.timer.found);
        assert_eq!(inv.timer.clock_frequency_hz, 19_200_000);
        assert_eq!(inv.timer.raw_interrupt_word_count, 12);
        assert_eq!(
            &inv.timer.raw_interrupt_words[..12],
            &[1, 1, 0xf08, 1, 2, 0xf08, 1, 3, 0xf08, 1, 0, 0xf08]
        );
    }

    #[test]
    fn test_gicv3_bounds_overflow_and_overlap_rejection() {
        // Case 1: Declared #redistributor-regions = 2 but reg only has 1 GICR tuple
        let mut b1 = FdtBuilder::new();
        b1.begin_node("");
        b1.prop_u32("#address-cells", 1);
        b1.prop_u32("#size-cells", 1);
        b1.begin_node("interrupt-controller@17a00000");
        b1.prop_str("compatible", "arm,gic-v3");
        b1.prop_u32("#redistributor-regions", 2);
        b1.prop_u32_pairs("reg", &[(0x17a0_0000, 0x1_0000), (0x17a6_0000, 0x10_0000)]);
        b1.end_node();
        b1.end_node();
        let inv1 = DtbParser::from_bytes(&b1.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert_eq!(inv1.gic.range_error, Some(DtbError::InvalidMemoryRegion));
        assert_eq!(inv1.gic.gicd_base, 0);
        assert_eq!(inv1.gic.gicr_region_count, 0);

        // Case 2: Arithmetic overflow on GICR region
        let mut b2 = FdtBuilder::new();
        b2.begin_node("");
        b2.prop_u32("#address-cells", 2);
        b2.prop_u32("#size-cells", 2);
        b2.begin_node("interrupt-controller@17a00000");
        b2.prop_str("compatible", "arm,gic-v3");
        b2.prop_u64_pairs(
            "reg",
            &[(0x17a0_0000, 0x1_0000), (u64::MAX - 0x1000, 0x4000)],
        );
        b2.end_node();
        b2.end_node();
        let inv2 = DtbParser::from_bytes(&b2.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert_eq!(inv2.gic.range_error, Some(DtbError::ArithmeticOverflow));

        // Case 3: Overlapping GICR region against GICD
        let mut b3 = FdtBuilder::new();
        b3.begin_node("");
        b3.prop_u32("#address-cells", 1);
        b3.prop_u32("#size-cells", 1);
        b3.begin_node("interrupt-controller@17a00000");
        b3.prop_str("compatible", "arm,gic-v3");
        b3.prop_u32_pairs("reg", &[(0x17a0_0000, 0x2_0000), (0x17a1_0000, 0x10_0000)]);
        b3.end_node();
        b3.end_node();
        let inv3 = DtbParser::from_bytes(&b3.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert_eq!(inv3.gic.range_error, Some(DtbError::OverlappingRegions));
    }

    #[test]
    fn test_real_hanoip_dtb_gicv3_and_timer_resolution() {
        let dtb = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let inv = DtbParser::from_bytes(dtb).unwrap().discover_inventory().unwrap();

        assert!(inv.gic.found);
        assert!(inv.gic.status_ok);
        assert_eq!(inv.gic.range_error, None);
        assert_eq!(inv.gic.gicd_base, 0x17a0_0000);
        assert_eq!(inv.gic.gicd_size, 0x0001_0000);
        assert_eq!(inv.gic.dt_redistributor_regions, 1);
        assert_eq!(inv.gic.gicr_region_count, 1);
        assert_eq!(
            inv.gic.gicr_regions[0],
            DtbGicRegion {
                base: 0x17a6_0000,
                size: 0x0010_0000
            }
        );
        assert_eq!(inv.gic.redistributor_stride, 0x0002_0000);
        assert_eq!(inv.gic.interrupt_cells, 3);
        assert!(inv.gic.has_interrupt_cells);
        assert_eq!(inv.gic.phandle, 0x1a);

        assert_eq!(inv.root_interrupt_parent, 0x1);
        assert!(inv.timer.found);
        assert_eq!(inv.timer.clock_frequency_hz, 19_200_000);
        assert_eq!(inv.timer.raw_interrupt_word_count, 12);
        assert_eq!(
            &inv.timer.raw_interrupt_words[..12],
            &[1, 1, 0xf08, 1, 2, 0xf08, 1, 3, 0xf08, 1, 0, 0xf08]
        );

        assert_eq!(inv.cpu_count, 8);
        assert_eq!(
            &inv.cpu_mpidrs[..8],
            &[0x0, 0x100, 0x200, 0x300, 0x400, 0x500, 0x600, 0x700]
        );
        assert_eq!(inv.ts_active_phandle, 0x35b);
        assert!(inv.bus_node_count >= 2);
    }

    #[test]
    fn test_dtb_touch_candidate_and_geni_bus_discovery() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);

        b.begin_node("pinctrl@3400000");
        b.begin_node("pmx_ts_active");
        b.begin_node("ts_active");
        b.prop_u32("phandle", 0x35b);
        b.end_node();
        b.end_node();
        b.end_node();

        b.begin_node("spi@888000");
        b.prop_str("compatible", "qcom,spi-geni");
        b.prop_str("status", "okay");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 0);
        b.prop_u32_pairs("reg", &[(0x0088_8000, 0x4000)]);
        b.prop_u32_slice("interrupts", &[0, 0x25b, 4]);

        b.begin_node("novatek-ts@0");
        b.prop_str("compatible", "novatek,NVT-ts-spi");
        b.prop_str("status", "okay");
        b.prop_u32("reg", 0);
        b.prop_u32("pinctrl-0", 0x35b);
        b.prop_u32_slice("reset-gpios", &[0x99, 8, 1]);
        b.prop_u32_slice("irq-gpios", &[0x99, 9, 2]);
        b.prop_u32_slice("interrupts", &[9, 2]);
        b.end_node();
        b.end_node();

        b.begin_node("gpio_keys");
        b.prop_str("compatible", "gpio-keys");
        b.prop_str("status", "okay");
        b.end_node();

        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert_eq!(inv.ts_active_phandle, 0x35b);
        assert!(inv.bus_node_count >= 2);
        assert!(inv.touch_candidate_count >= 2);

        let ts = &inv.touch_candidates[0];
        assert_eq!(ts.node_str(), "novatek-ts@0");
        assert_eq!(ts.compat_str(), "novatek,NVT-ts-spi");
        assert_eq!(ts.parent_str(), "spi@888000");
        assert_eq!(ts.parent_bus_base, 0x0088_8000);
        assert_eq!(ts.reg_addr, 0);
        assert!(ts.status_ok);
        assert!(ts.pinctrl_match);
        assert!(ts.has_reset_gpio);
        assert_eq!(ts.reset_gpio, 8);
        assert!(ts.has_irq_gpio);
        assert_eq!(ts.irq_gpio, 9);
    }

    #[test]
    fn dtb_runtime_backlight_and_dispcc_discovery() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("soc");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("qcom,dispcc@af00000");
        b.prop_str("compatible", "qcom,dispcc-sm7150");
        b.prop_str("status", "okay");
        b.prop_u32_pairs("reg", &[(0x0AF0_0000, 0x2_0000)]);
        b.end_node();

        b.begin_node("qcom,wled@d800");
        b.prop_str("compatible", "qcom,pm6150l-spmi-wled");
        b.prop_str("status", "okay");
        b.prop_bytes("qcom,cabc", &[]);
        b.end_node();

        b.begin_node("qcom,dsi-display@0");
        b.prop_str("compatible", "qcom,dsi-display");
        b.prop_str("qcom,mdss-dsi-bl-pmic-control-type", "bl_ctrl_dcs");
        b.prop_u32("qcom,mdss-dsi-bl-max-level", 255);
        b.end_node();

        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(inv.dispcc_found);
        assert!(inv.wled_found && inv.wled_status_ok && inv.wled_cabc_enabled);
        assert!(inv.dsi_bl_is_dcs && !inv.dsi_bl_is_wled);
        assert_eq!(inv.dsi_bl_max_level, 255);
    }

    #[test]
    fn dtb_ufs_base_vs_runtime_dtbo_discovery() {
        let base_dtb = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let base_inv = DtbParser::from_bytes(base_dtb).unwrap().discover_inventory().unwrap();
        assert!(base_inv.ufs.hc_found);
        assert!(!base_inv.ufs.hc_status_ok, "Base hanoip.dtb leaves ufshc@1d84000 disabled");
        assert_eq!(base_inv.ufs.hc_mem_base, 0x01D8_4000);
        assert_eq!(base_inv.ufs.hc_mem_size, 0x3000);
        assert_eq!(base_inv.ufs.hc_ice_base, 0x01D9_0000);
        assert_eq!(base_inv.ufs.hc_ice_size, 0x8000);
        assert_eq!(base_inv.ufs.hc_irq_spi, 0x109);
        assert!(!base_inv.ufs.hc_iommus_present);
        assert!(base_inv.ufs.phy_found);
        assert!(!base_inv.ufs.phy_status_ok);
        assert!(!base_inv.ufs.phy_has_compat, "Base hanoip.dtb omits ufsphy compatible");
        // vdda-phy-supply and vdda-pll-supply never appear in the base DTB (DTBO-only).
        assert!(
            !base_inv.ufs.phy_vdda_phy_supply,
            "vdda-phy-supply must be absent in base hanoip.dtb"
        );
        assert!(
            !base_inv.ufs.phy_vdda_pll_supply,
            "vdda-pll-supply must be absent in base hanoip.dtb"
        );
        assert_eq!(base_inv.ufs.phy_base, 0x01D8_7000);
        assert_eq!(base_inv.ufs.phy_size, 0x0DDC);
        assert!(base_inv.ufs.ice_found);
        assert_eq!(base_inv.ufs.ice_base, 0x01D9_0000);
        assert!(!base_inv.ufs.is_runtime_dtbo_merged());

        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("chosen");
        b.prop_str(
            "bootargs",
            "console=null androidboot.hardware=qcom androidboot.verifiedbootstate=orange androidboot.bootdevice=1d84000.ufshc androidboot.slot_suffix=_b androidboot.dtbo_idx=1",
        );
        b.end_node();

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);

        b.begin_node("ufsice@1d90000");
        b.prop_str("compatible", "qcom,ice");
        b.prop_u32_pairs("reg", &[(0x01D9_0000, 0x8000)]);
        b.end_node();

        b.begin_node("ufsphy_mem@1d87000");
        b.prop_str("compatible", "qcom,qmp-v3-ufs-phy");
        b.prop_str("status", "okay");
        b.prop_u32_pairs("reg", &[(0x01D8_7000, 0x0DDC)]);
        // These two supply properties only appear in merged DTBO (never base hanoip.dts).
        b.prop_u32("vdda-phy-supply", 0x20);
        b.prop_u32("vdda-pll-supply", 0x21);
        b.end_node();

        b.begin_node("ufshc@1d84000");
        b.prop_str("compatible", "qcom,ufshc");
        b.prop_str("status", "okay");
        b.prop_u32_pairs("reg", &[(0x01D8_4000, 0x3000), (0x01D9_0000, 0x8000)]);
        b.prop_u32_slice("interrupts", &[0, 0x109, 0]);
        b.prop_u32("vcc-supply", 0x10);
        b.prop_u32("vccq2-supply", 0x11);
        b.prop_u32("vdd-hba-supply", 0x12);
        b.end_node();

        b.end_node();
        b.end_node();

        let rt_inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(rt_inv.ufs.is_runtime_dtbo_merged());
        assert!(rt_inv.ufs.bootargs_bootdevice_ufshc);
        assert!(rt_inv.ufs.bootargs_slot_b);
        assert_eq!(rt_inv.ufs.bootargs_dtbo_idx, 1);
        assert!(rt_inv.ufs.bootargs_full_len > 120);
        assert!(rt_inv.ufs.hc_vcc_supply && rt_inv.ufs.hc_vccq2_supply && rt_inv.ufs.hc_vdd_hba_supply);
        assert!(!rt_inv.ufs.hc_iommus_present);
        // vdda-phy-supply and vdda-pll-supply should be present on the PHY node in merged DTBO.
        assert!(
            rt_inv.ufs.phy_vdda_phy_supply,
            "vdda-phy-supply must be present in runtime (DTBO-merged) DTB"
        );
        assert!(
            rt_inv.ufs.phy_vdda_pll_supply,
            "vdda-pll-supply must be present in runtime (DTBO-merged) DTB"
        );
    }

    #[test]
    fn u0b_resolves_abl_utrlba_across_ram_reserved_memreserve_and_ttbr1() {
        let mut inv = DtbInventory::empty();
        inv.ram_banks[0] = DtbRamBank {
            base: 0x8000_0000,
            size: 0x0570_0000,
        };
        inv.ram_banks[1] = DtbRamBank {
            base: 0x9771_7000,
            size: 0x048E_9000,
        };
        inv.ram_bank_count = 2;

        let mut gpu_rsv = DtbReservedRegion::empty();
        gpu_rsv.base = 0x9771_5000;
        gpu_rsv.size = 0x2000;
        gpu_rsv.no_map = true;
        gpu_rsv.label = *b"gpu_region@97715000\0\0\0\0\0";
        gpu_rsv.label_len = 19;
        inv.reserved_regions[0] = gpu_rsv;

        let mut splash = DtbReservedRegion::empty();
        splash.base = 0x9C00_0000;
        splash.size = 0x0200_0000;
        splash.label = *b"cont_splash@9c000000\0\0\0\0";
        splash.label_len = 20;
        inv.reserved_regions[1] = splash;
        inv.reserved_count = 2;

        // 1) Unreserved ABL DRAM outside current kernel 128 MiB TTBR1 direct map
        let res = inv.resolve_dma_address(0x9999_1000, 1024, 0x8000_0000, 0x0570_0000, 0x8800_0000, false);
        assert_eq!(res.class, DmaAddressClass::ValidDramUnmappedByKernel);
        assert!(res.aligned_1k);
        assert!(res.in_ram_bank);
        assert_eq!(res.ram_bank.base, 0x9771_7000);
        assert!(!res.in_reserved);
        assert!(!res.in_kernel_ttbr1_map);
        assert!(!res.in_frame_allocator);
        assert!(res.unsafe_to_dereference);
        assert_eq!(res.prev_reserved.base, 0x9771_5000);
        assert_eq!(res.next_reserved.base, 0x9C00_0000);

        // 2) Enclosing /memreserve/ at 0x9999_1000 overrides unreserved DRAM
        let mut mr = DtbReservedRegion::empty();
        mr.base = 0x9999_0000;
        mr.size = 0x10_000;
        mr.no_map = true;
        mr.from_memreserve = true;
        mr.label = *b"abl-memreserve\0\0\0\0\0\0\0\0\0\0";
        mr.label_len = 14;
        inv.reserved_regions[2] = mr;
        inv.reserved_count = 3;
        let res_mr = inv.resolve_dma_address(0x9999_1000, 1024, 0x8000_0000, 0x0570_0000, 0x8800_0000, false);
        assert_eq!(res_mr.class, DmaAddressClass::MemreservePool);
        assert!(res_mr.in_reserved);
        assert!(res_mr.reserved.from_memreserve);
        assert!(res_mr.unsafe_to_dereference);

        // 3) IndOS-owned kernel TTBR1 direct-mapped frame below 0x8570_0000
        let res_k = inv.resolve_dma_address(0x8200_0000, 1024, 0x8000_0000, 0x0570_0000, 0x8800_0000, false);
        assert_eq!(res_k.class, DmaAddressClass::ValidDramMappedByKernel);
        assert!(res_k.in_kernel_ttbr1_map);
        assert!(res_k.in_frame_allocator);
        assert!(!res_k.unsafe_to_dereference);

        // 4) Zero / IOMMU / Outside-memory edge checks
        assert_eq!(
            inv.resolve_dma_address(0, 640, 0x8000_0000, 0x0570_0000, 0x8800_0000, false).class,
            DmaAddressClass::ZeroUnset
        );
        assert_eq!(
            inv.resolve_dma_address(0x9999_1000, 1024, 0x8000_0000, 0x0570_0000, 0x8800_0000, true).class,
            DmaAddressClass::IovaUnderIommu
        );
        assert_eq!(
            inv.resolve_dma_address(0x7000_0000, 1024, 0x8000_0000, 0x0570_0000, 0x8800_0000, false).class,
            DmaAddressClass::OutsideRuntimeMemory
        );
    }

    #[test]
    fn sp86_discovers_icnss_and_wifimacaddr_from_dtb_and_bootargs() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("chosen");
        b.prop_str(
            "bootargs",
            "console=null wifimacaddr=C8:58:95:AA:B2:CD,C8:58:95:AA:B2:CE androidboot.dtbo_idx=1",
        );
        b.end_node();

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);
        b.begin_node("qcom,icnss@18800000");
        b.prop_str("compatible", "qcom,icnss");
        b.prop_u32_pairs("reg", &[(0x1880_0000, 0x0080_0000)]);
        b.prop_u32_slice("iommus", &[0x30, 0x240, 0x1]);
        b.end_node();
        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(inv.wifi.icnss_found);
        assert!(inv.wifi.icnss_status_ok);
        assert_eq!(inv.wifi.icnss_base, 0x1880_0000);
        assert_eq!(inv.wifi.icnss_size, 0x0080_0000);
        assert!(inv.wifi.icnss_iommus_present);
        assert!(inv.wifi.mac_found);
        assert_eq!(inv.wifi.mac_addr, [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCD]);
    }

    #[test]
    fn sp87_discovers_wcn3990_bt_hsuart_and_btmacaddr() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);

        b.begin_node("chosen");
        b.prop_str(
            "bootargs",
            "console=null androidboot.btmacaddr=C8:58:95:AA:B2:CC androidboot.dtbo_idx=1",
        );
        b.end_node();

        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);
        b.begin_node("bt_wcn3990");
        b.prop_str("compatible", "qca,wcn3990");
        b.end_node();
        b.begin_node("qcom,qup_uart@0x88c000");
        b.prop_str("compatible", "qcom,msm-geni-serial-hs");
        b.prop_str("status", "okay");
        b.prop_u32_pairs("reg", &[(0x0088_C000, 0x4000)]);
        b.end_node();
        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(inv.bt.wcn3990_found && inv.bt.wcn3990_status_ok);
        assert!(inv.bt.hsuart_found && inv.bt.hsuart_status_ok);
        assert_eq!(inv.bt.hsuart_base, 0x0088_C000);
        assert_eq!(inv.bt.hsuart_size, 0x4000);
        assert!(inv.bt.mac_found);
        assert_eq!(inv.bt.mac_addr, [0xC8, 0x58, 0x95, 0xAA, 0xB2, 0xCC]);
    }

    #[test]
    fn sp91_discovers_lpass_bolero_and_qpnp_vibrator() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("soc");
        b.prop_u32("#address-cells", 1);
        b.prop_u32("#size-cells", 1);
        b.begin_node("qcom,lpass@62400000");
        b.prop_str("compatible", "qcom,pil-tz-generic");
        b.prop_u32_pairs("reg", &[(0x6240_0000, 0x100)]);
        b.end_node();
        b.begin_node("bolero-cdc");
        b.prop_str("compatible", "qcom,bolero-codec");
        b.end_node();
        b.begin_node("qcom,vibrator@5300");
        b.prop_str("compatible", "qcom,qpnp-vibrator-ldo");
        b.prop_u32_pairs("reg", &[(0x5300, 0x100)]);
        b.end_node();
        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(inv.audio.lpass_found && inv.audio.lpass_status_ok);
        assert_eq!(inv.audio.lpass_base, 0x6240_0000);
        assert!(inv.audio.bolero_found && inv.audio.bolero_status_ok);
        assert!(inv.audio.vibrator_found && inv.audio.vibrator_status_ok);
        assert_eq!(inv.audio.vibrator_reg_base, 0x5300);
    }

    #[test]
    fn test_reserved_memory_multi_tuple_overflow_and_nomap_ttbr1_exclusion() {
        let mut b = FdtBuilder::new();
        b.begin_node("");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("memory@80000000");
        b.prop_u64_pairs("reg", &[(0x8000_0000, 0x2000_0000)]);
        b.end_node();
        b.begin_node("reserved-memory");
        b.prop_u32("#address-cells", 2);
        b.prop_u32("#size-cells", 2);
        b.begin_node("multi_nomap@85700000");
        // Property order: `reg` BEFORE `no-map`, with two distinct tuples in one node
        b.prop_u64_pairs(
            "reg",
            &[(0x8570_0000, 0x0010_0000), (0x8590_0000, 0x0010_0000)],
        );
        b.prop_bytes("no-map", &[]);
        b.end_node();
        b.end_node();
        b.end_node();

        let inv = DtbParser::from_bytes(&b.build(true, true))
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(!inv.reserved_overflow);
        assert_eq!(inv.reserved_count, 2);
        assert!(inv.reserved_regions[0].no_map);
        assert!(inv.reserved_regions[1].no_map);
        assert_eq!(inv.reserved_regions[0].base, 0x8570_0000);
        assert_eq!(inv.reserved_regions[1].base, 0x8590_0000);

        // Even when kernel_ram_limit = 0x9000_0000 spans past 0x8570_0000, a `no-map` hole
        // inside [alloc_base, kernel_ram_limit) must NEVER report `in_kernel_ttbr1_map`.
        let r_nomap = inv.resolve_dma_address(
            0x8590_0000,
            4096,
            0x8000_0000,
            0x1000_0000,
            0x9000_0000,
            false,
        );
        assert_eq!(r_nomap.class, DmaAddressClass::ReservedNoMap);
        assert!(!r_nomap.in_kernel_ttbr1_map);
        assert!(r_nomap.unsafe_to_dereference);

        let r_ok = inv.resolve_dma_address(
            0x8580_0000,
            4096,
            0x8000_0000,
            0x1000_0000,
            0x9000_0000,
            false,
        );
        assert_eq!(r_ok.class, DmaAddressClass::ValidDramMappedByKernel);
        assert!(r_ok.in_kernel_ttbr1_map);
        assert!(!r_ok.unsafe_to_dereference);

        // Second tuple arithmetic overflow must be rejected
        let mut b_ovf = FdtBuilder::new();
        b_ovf.begin_node("");
        b_ovf.prop_u32("#address-cells", 2);
        b_ovf.prop_u32("#size-cells", 2);
        b_ovf.begin_node("reserved-memory");
        b_ovf.prop_u32("#address-cells", 2);
        b_ovf.prop_u32("#size-cells", 2);
        b_ovf.begin_node("bad_tuple");
        b_ovf.prop_u64_pairs(
            "reg",
            &[(0x8570_0000, 0x1000), (u64::MAX - 0x1000, 0x2000)],
        );
        b_ovf.end_node();
        b_ovf.end_node();
        b_ovf.end_node();
        assert_eq!(
            DtbParser::from_bytes(&b_ovf.build(true, true))
                .unwrap()
                .discover_inventory()
                .err(),
            Some(DtbError::ArithmeticOverflow)
        );
    }

    #[test]
    fn sp80_spmi_arbiter_multi_aperture_and_hanoip_asset_discovery() {
        let bytes = include_bytes!("../../../tools/hanoip_assets/hanoip.dtb");
        let inv = DtbParser::from_bytes(bytes)
            .unwrap()
            .discover_inventory()
            .unwrap();
        assert!(inv.spmi.arb_found);
        assert!(inv.spmi.arb_status_ok);
        assert_eq!(inv.spmi.core_base, 0x0C44_0000);
        assert_eq!(inv.spmi.core_size, 0x1100);
        assert_eq!(inv.spmi.chnls_base, 0x0C60_0000);
        assert_eq!(inv.spmi.chnls_size, 0x0200_0000);
        assert_eq!(inv.spmi.obsrvr_base, 0x0E60_0000);
        assert_eq!(inv.spmi.obsrvr_size, 0x0010_0000);
        assert_eq!(inv.spmi.intr_base, 0x0E70_0000);
        assert_eq!(inv.spmi.intr_size, 0x000A_0000);
        assert_eq!(inv.spmi.cnfg_base, 0x0C40_A000);
        assert_eq!(inv.spmi.cnfg_size, 0x0002_6000);
        assert!(inv.spmi.has_ee);
        assert_eq!(inv.spmi.ee, 0);
        assert!(inv.spmi.has_channel);
        assert_eq!(inv.spmi.channel, 0);
        assert!(inv.spmi.pm6150_sid0_found);
        assert!(inv.spmi.pm6150_sid1_found);
        assert!(inv.spmi.pm6150l_sid4_found);
        assert!(inv.spmi.pm6150l_sid5_found);
        assert!(inv.spmi.pmic_rtc_found);
    }
}
