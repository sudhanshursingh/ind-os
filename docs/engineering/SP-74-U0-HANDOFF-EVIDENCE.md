# IndOS SP-74: U0 Live Handoff Evidence & Stage U0-B Readiness Plan

**Track:** Storage Foundation (`SP-74` / `SP-75` — `REQ-STR-101..104`, `INV-UFS-JRN-003`)  
**Target Silicon / Device:** Qualcomm `SM7150-AC` / Motorola Moto G60 (`hanoip` / `XT2135-2`, serial `ZD2225QGHM`)  
**Safety Posture:** Strictly read-only hardware inspection (`0` MMIO writes during U0/U0-B; physical UFS LUN writes blocked by `INV-UFS-JRN-003` / `Rule N-06`; frozen touchscreen HAL untouched).

---

## 1. Recorded Physical Handset Evidence (Stage U0 — `c417406`)

Executed via volatile RAM boot (`fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img`) and observed directly in **Developer Diagnostics** Panel 4 (`evidence/hardware/u0_handoff_2026_11_29.json`):

- **Commit:** `c417406`
- **Image:** `target/indos-hanoip-boot.img`
- **Image SHA-256:** `687728eebe45517e9051a7b950f4c737bda0069f2d53dbaf8429f3a5d3c70673`

```text
DTBO    = MERGED
GDSC    = 0xF8222000
CLKS    = 0x000001FF
RST     = 0x00000000
HCE     = 0x00000001
HCS     = 0x0000010F
VER     = 0x00000210
CAP     = 0x1587031F
UTRLBA  = 0x99991000
UTRLRSR = 0x00000001
```

### Decoded Hardware Meaning

| Signal | Observed Value | Decoded Fact |
| :--- | :--- | :--- |
| `DTBO` | `MERGED` | ABL merged the board DTBO (`ufshc@1d84000`, `ufsphy_mem@1d87000`, `ufsice@1d90000` active in runtime FDT). |
| `GDSC` | `0xF8222000` | `GCC_UFS_PHY_GDSC` `PWR_ON` (bit 31) = `1`; `SW_COLLAPSE` (bit 0) = `0`. Power domain is ON. |
| `CLKS` | `0x000001FF` | All 9 monitored GCC UFS branch clocks are un-gated and active (`AHB`, `AXI`, `UNIPRO_CORE`, `ICE_CORE`, `AUX`, `TX_SYMBOL_0`, `RX_SYMBOL_0`, `AGGRE_UFS_PHY_AXI`, `UFS_MEM_CLKREF`). |
| `RST` | `0x00000000` | Read from `TLMM_UFS_RESET_IO` (`0x0349_F004`). Stage U0-B additionally exposes `TLMM_UFS_RESET_CTL` (`0x0349_F000`) read-only; note `HCS.DP=1` confirms the attached UFS device is out of reset and link-up. |
| `HCE` | `0x00000001` | Host Controller Enable (`HCE`, bit 0) = `1`; inline crypto general enable (`CGE`, bit 1) = `0`. |
| `HCS` | `0x0000010F` | Low nibble `0xF`: `DP=1` (Device Present), `UTRLRDY=1`, `UTMRLRDY=1`, `UCRDY=1`; `UPMCRS=1` (Power Mode Change Request Status = `PWR_OK`). |
| `VER` | `0x00000210` | UFSHCI specification version **2.1**. |
| `CAP` | `0x1587031F` | `NUTRS=31` (**32** transfer slots), `NUTMRS=7` (**8** task-management slots), `64AS=1` (64-bit DMA capable), `NORTT=3`, `AUTOH8=1`, `CS=1` (crypto supported). |
| `UTRLBA` | `0x99991000` | Lower 32 bits of the ABL-configured UTP Transfer Request List Base Address (`[63:32]` pending U0-B `UTRLBAU`). |
| `UTRLRSR` | `0x00000001` | Transfer-request list Run-Stop register enabled (`1`). This means the list engine is armed, **not** that a command is necessarily active in flight (`UTRLDBR`/`UTRLCNR` needed). |

### Explicit Non-Claims at Stage U0

- No UPIU, NOP OUT, Query Descriptor, or SCSI (`TEST UNIT READY`, `INQUIRY`, `READ CAPACITY`, `READ(10)`) command has been submitted yet.
- Physical UFS flash reads and writes remain unproven / blocked until Stage U0-B and Stage U1.
- `UTRLBA = 0x99991000` must **not** be dereferenced from EL1: IndOS's current `TTBR1` `PHYS_DIRECT_MAP` (`kernel/src/mm/page_table.rs`) maps only `0x8000_0000..0x8800_0000` (128 MiB DRAM) plus Splash framebuffer / MMIO apertures, and `FRAME_ALLOCATOR` stops below `hyp_region@85700000`.

---

## 2. Stage U0-B: Read-Only DMA Address & Queue Ownership Architecture

Stage U0-B keeps **zero hardware register writes** (`0` `write_volatile` calls to UFSHCI, PHY, ICE, GCC, or TLMM) and extends read-only telemetry ([ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs), [dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs), [shell.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell.rs)):

1. **Complete U0-B Register Capture (`Developer Diagnostics -> UFS U0-B Map`):**
   - Transfer-list registers: `UTRLBA`, `UTRLBAU`, `UTRLRSR`, `UTRLDBR`, `UTRLCNR` (`0x64`)
   - Task-management-list registers: `UTMRLBA`, `UTMRLBAU`, `UTMRLRSR`, `UTMRLDBR`
   - Controller & UIC error state: `IS`, `IE`, `HCE`, `HCS`, `VER`, `CAP`, `HCPID`, `HCMID`, `UECPA`, `UECDL`, `UECN`, `UECT`, `UECDME`
   - Clock / power / pinmux context: `GDSC`, `CLKS` (9-bit mask), `TLMM_UFS_RESET_CTL` (`0x0349_F000`), `TLMM_UFS_RESET_IO` (`0x0349_F004`)
2. **Non-Dereferencing 64-bit DMA Resolution (`DtbInventory::resolve_dma_address`):**
   - Raised `MAX_RESERVED_REGIONS` from `32` to `64` in [dtb.rs](file:///Users/dhan/IndOS/kernel/src/mm/dtb.rs) so ABL-injected `/memreserve/` and `/reserved-memory` regions do not truncate.
   - Reconstructs full 64-bit `utrl_addr64 = (UTRLBAU << 32) | UTRLBA` (`1024 B` span = `32 * 32 B`) and `utmrl_addr64 = (UTMRLBAU << 32) | UTMRLBA` (`640 B` span = `8 * 80 B`).
   - Classifies each against runtime `/memory` banks, runtime `/reserved-memory` (`no-map` vs mapped), runtime `/memreserve/`, active DT `iommus` property (`dt_iommus_present`), IndOS 128 MiB `TTBR1` direct map (`0x8000_0000..0x8800_0000`), and `FRAME_ALLOCATOR` (`allocator_window_base..+size` and `unreserved_safe_ceiling`).
   - Surfaces enclosing RAM bank, enclosing reserved region (if any), and nearest bracketing `U_PREV` / `U_NEXT` reserved regions plus all runtime `/memory` banks directly on-screen.
3. **ABL Memory Map Context (Grounded on Base DTS / Runtime SP-70B):**
   - In base `hanoip.dts` and stock `dmesg_clean.txt`, firmware `no-map` `removed-dma-pool` reservations run up to `gpu_region@97715000` (`end = 0x97717000`), and `cont_splash_region@9c000000` begins at `0x9C00_0000`, leaving `[0x9771_7000 .. 0x9C00_0000)` (~72.9 MiB) where ABL typically places BootServices/UEFI pools (`0x9999_1000`) unless covered by runtime `/memreserve/` entries.
   - Base `ufshc@1d84000` carries **no** `iommus` property (expecting 1:1 physical DMA addresses). U0-B verifies runtime `DT_IOMMU` and `UTRLBAU`/`UTMRLBA`/`/memory`/`/reserved-memory`/`/memreserve/` directly on the live handset.
4. **Queue Ownership Classification (`classify_queue_ownership`):**
   - Classifies queues read-only (`IdleReadyToAdopt` when `HCE=1`, `UTRLRDY=1`, `UTMRLRDY=1`, `UCRDY=1`, `UTRLDBR == 0`, and `UTMRLDBR == 0`; `RequestsInFlight` if either doorbell is non-zero).

---

## 3. ABL -> IndOS Handoff Strategy & Stage U1 Implementation Plan

**Preconditions required from the physical Stage U0-B boot before coding/running U1:**
1. Confirm `UTRLDBR == 0` and `UTMRLDBR == 0` (`IDLE ABL QUEUE (DBR=0)`).
2. Confirm `dt_iommus_present == false` (`IOMMU:NONE (1:1 PA)`).
3. Observe exact runtime `UTRLBAU`, `UTMRLBA`/`UTMRLBAU`/`UTMRLRSR`, `IS`, `IE`, `UEC*`, and whether `0x9999_1000` falls inside runtime `/memreserve/`, `/reserved-memory`, or unreserved ABL RAM. (In all non-IOMMU cases, IndOS will **not** reuse `0x9999_1000`; IndOS will re-home `UTRL` and `UTMRL` cleanly to kernel-owned DMA frames below `unreserved_safe_ceiling` `< 0x8570_0000`.)

### Planned Stage U1 Queue-Adoption Sequence (Non-Resetting when `HCE=1 && DP=1`)

1. **Allocate Kernel-Owned DMA Arena (`< 0x8570_0000`):** Reserve one 16 KiB aligned DMA arena inside `FRAME_ALLOCATOR` (already mapped RW inside `TTBR1` `0x8000_0000..0x8800_0000`), zero-initialize `UTRL` (`1024 B`), `UTMRL` (`640 B`), `UCD` (`>= 128 B` aligned Command/Response UPIU + PRDT), and bounce buffer, and execute `dc civac` + `dsb sy`.
2. **Verify Idle Queues & Quiesce Run-Stop Bits Safely:** Confirm `HCE=1`, `DP=1`, `UTRLRDY=1`, `UTMRLRDY=1`, `UCRDY=1`, and `UTRLDBR == 0` / `UTMRLDBR == 0`. Clear `UTRLRSR = 0` and `UTMRLRSR = 0` with bounded polling until stopped per UFSHCI specification (do **not** reset `HCE=0` -> `1`, PHY, or clocks when ABL already brought the link up). Clear stale RW1C `IS` status and stale `UTRLCNR` completion bits if set; keep `IE = 0` for U1 bounded-polling transport.
3. **Re-home List Base Registers:** Write 64-bit `UTRLBA`/`UTRLBAU` and `UTMRLBA`/`UTMRLBAU` to the new kernel DMA physical addresses inside `< 0x8570_0000` (`dc civac` already completed), then arm `UTRLRSR = 1` and `UTMRLRSR = 1`.
4. **Execute Read-Only Bring-Up Sequence (Zero Writes):**
   - `NOP OUT` / `NOP IN` (verifies UPIU round-trip + PRDT/UCD coherence + `UTRLDBR`/`UTRLCNR` completion)
   - `QUERY READ DESCRIPTOR` (`Device`, `Geometry`, `Unit` descriptors — resolves logical block size & active LUN count rather than hardcoding 4096 B)
   - `TEST UNIT READY`, `INQUIRY`, `READ CAPACITY (10)` (and `(16)` if needed), and bounded read of LBA 0/1 to parse live GPT partition tables
   - Keep physical SCSI `WRITE`/`ERASE`/`UNMAP` strictly blocked (`INV-UFS-JRN-003` / `Rule N-06`).

### Exact Files Scoped for Stage U1 (Not Modified in U0-B)

- [kernel/src/drivers/ufshci.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs) — add non-resetting ABL-adoption helper (`quiesce_and_rehome_lists`), 64-bit `UTRLBAU`/`UTMRLBAU` programming, stale `IS`/`UTRLCNR` clearing, dynamic logical block size handling, and `READ CAPACITY (16)` fallback.
- [kernel/src/hal/platform/ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs) — allocate safe kernel DMA arena `< unreserved_safe_ceiling` from `FRAME_ALLOCATOR`, gate U1 execution on `IdleReadyToAdopt` + `!dt_iommus_present`, execute read-only `NOP`/`INQUIRY`/`READ CAPACITY`/GPT LBA0-1 probe over `PhysDirectUfsBus`.
- [kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) & [kernel/src/ui/shell.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell.rs) — surface U1 physical LUN inquiry metadata, block geometry, and GPT header/partition summary in Developer Diagnostics.
