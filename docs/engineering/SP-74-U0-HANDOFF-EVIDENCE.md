# IndOS SP-74: U0 Physical Handoff Evidence & Stage U0-B Readiness

**Track:** Storage Foundation (`SP-74` / `SP-75` — `REQ-STR-101..104`, `INV-UFS-JRN-003`)  
**Target Silicon / Device:** Qualcomm `SM7150-AC` / Motorola Moto G60 (`hanoip` / `XT2135-2`, serial `ZD2225QGHM`)  
**Safety Posture:** Strictly read-only inspection (`0` MMIO writes; U1 stop/reprogram/restart **not started**; physical UFS media writes prohibited by `INV-UFS-JRN-003` / `Rule N-06`; frozen touchscreen HAL untouched).

---

## 1. Recorded Physical Handset Evidence — Stage U0 (`c417406`)

Executed via volatile RAM boot (`fastboot -s ZD2225QGHM boot target/indos-hanoip-boot.img`) on commit `c417406` (SHA-256 `687728eebe45517e9051a7b950f4c737bda0069f2d53dbaf8429f3a5d3c70673`) and recorded exclusively in [u0_handoff_2026_11_29.json](file:///Users/dhan/IndOS/evidence/hardware/u0_handoff_2026_11_29.json):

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

### Decoded Stage U0 Facts & Non-Claims

- **Controller & Link State:** `DTBO` is merged (`ufshc@1d84000`, `ufsphy_mem@1d87000`, `ufsice@1d90000`), `GDSC` `PWR_ON` is `1` (`SW_COLLAPSE = 0`), all 9 monitored GCC UFS branch clocks (`0x01FF`) are active, `HCE = 1` (`CGE = 0`), `HCS` indicates `DP = 1`, `UTRLRDY = 1`, `UTMRLRDY = 1`, `UCRDY = 1`, `UPMCRS = 1`, `CAP = 0x1587031F` reports `32` transfer slots, `8` task-management slots, 64-bit DMA support, `NORTT = 3`, `AUTOH8 = 1`, and `CS = 1`. `VER = 0x00000210` identifies a **UFSHCI 2.1** controller.
- **`UTRLRSR = 1` vs In-Flight Requests:** `UTRLRSR = 1` shows the transfer-list engine is armed, **not** whether commands are active or stalled. No extended registers (`UTRLBAU`, `UTRLDBR`, `UTMRL*`, `IS`, `IE`, `UEC*`) or SCSI/UPIU commands have been observed on the phone yet.
- **DMA Address Conclusion Correction (`0x99991000`):** Lower address `0x99991000` lies outside IndOS's current `128 MiB` `TTBR1` direct map (`0x8000_0000..0x8800_0000`, [page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs)), which prevents safe EL1 dereferencing via `PHYS_DIRECT_MAP` today — **it does not by itself prove `0x99991000` is invalid physical DRAM**. Complete 64-bit address (`UTRLBA`+`UTRLBAU`), IOMMU/address-space mode, `/memory` bank membership, and `/reserved-memory`/`/memreserve/` status must all be resolved on hardware before dereferencing. `UTMRL` requires the exact same independent validation.

---

## 2. Provenance Separation & UFSHCI 2.1 U0-B Correction (Pending Physical Boot)

Extended physical register values are **not** recorded here because neither `f6f3f4b` nor the UFSHCI 2.1 compatibility fix has been physically booted yet ([u0b_handoff_pending.json](file:///Users/dhan/IndOS/evidence/hardware/u0b_handoff_pending.json)):

| Build / Commit | Scope | Physical Observation Status |
| :--- | :--- | :--- |
| `c417406` | Stage U0 base RO telemetry | **Observed on `ZD2225QGHM`** (`10` Panel 4 values above) |
| `f6f3f4b` | Initial U0-B UI + `MAX_RESERVED_REGIONS=64` + DMA/queue classifier | Pending observation; superseded because `0x64` (`UTRLCNR`) was read without UFSHCI `>= 3.0` version gating |
| Current `U0-B` UFSHCI 2.1 fix | Version-gates `0x64` (`ufshci_supports_utrlcnr`), clarifies `DRAM_OK (NO KMAP)`, keeps `0` MMIO writes | **Pending physical RAM boot on `ZD2225QGHM`** |

### UFSHCI 2.1 (`VER = 0x00000210`) Compatibility Rules Enforced

1. **Offset `0x64` (`UTRLCNR`) is UFSHCI >= 3.0 only:** On `VER = 0x00000210`, offset `0x64` is Reserved. [ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs) reads `REG_VER` first and skips touching MMIO offset `0x64` whenever `ufshci_supports_utrlcnr(ver)` (`major >= 3`) is false. [ufshci.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs) exposes `read_utrlcnr_if_supported()` and `clear_utrl_completion()` gated cleanly by controller version and forbids reading or writing `0x64` on UFSHCI `< 3.0` in driver tests.
2. **UI Honest Labeling (`0x64 RSV`):** In [shell.rs](file:///Users/dhan/IndOS/kernel/src/ui/shell.rs) `Developer Diagnostics -> UFS U0-B Map`, when `VER < 3.0` (`ufs_utrlcnr_supported == false`), offset `0x64` renders explicitly as `0x64 RSV: UNSUP (VER<3.0)` rather than reporting a fake `0x00000000` register reading.
3. **UFSHCI 2.1 Completion Detection Mechanism:** Slot completion in [ufshci.rs](file:///Users/dhan/IndOS/kernel/src/drivers/ufshci.rs) (`submit_slot0_transfer`) uses the UFSHCI 2.1 standard mechanism — `REG_IS` (`IS.UTRCS` bit `0`), `REG_UTRLDBR` doorbell bit transition to `0`, and `UTRD.OCS` — without accessing offset `0x64`.
4. **Controller Preservation During U0-B:** U0-B performs strictly read-only inspection (`0` writes) of `UTRLBA`, `UTRLBAU`, `UTRLDBR`, `UTRLRSR`, `UTMRLBA`, `UTMRLBAU`, `UTMRLDBR`, `UTMRLRSR`, `IS`, `IE`, `HCE`, `HCS`, `VER`, `CAP`, `UEC*`, `GDSC`, `CLKS`, `TLMM_UFS_RESET_*`, runtime `/memory` banks, runtime `/reserved-memory`/`/memreserve/`, and DTB `iommus` state. No queue is stopped, no register cleared, no reset issued, and no clock altered.

---

## 3. Mandatory Stage U1 Entry Conditions (Gated — Not Implemented Yet)

Stage U1 stop/reprogram/restart queue reconfiguration MUST NOT be implemented until all five conditions below are satisfied from physical U0-B handset evidence:

1. **UFSHCI 2.1 register compatibility is established** (confirmed `VER = 0x00000210` with `0x64` unused/unwritten and `IS.UTRCS` + `UTRLDBR` + `UTRD.OCS` validated).
2. **Both DMA list addresses (`UTRL` and `UTMRL`) are fully resolved independently** (`UTRLBA`+`UTRLBAU`, `UTMRLBA`+`UTMRLBAU`, `dt_iommus_present` address-space interpretation, `/memory` bank membership, and `/reserved-memory`/`/memreserve/` status).
3. **Queue doorbells and outstanding requests are observed on physical hardware** (`UTRLDBR`, `UTMRLDBR`, `IS`, `IE`, and `UEC*` non-zero/zero states recorded from the booted handset).
4. **Existing ABL queue ownership is understood** (whether queues are idle or hold active firmware requests, and whether kernel DMA re-homing inside `FRAME_ALLOCATOR` `< unreserved_safe_ceiling` is clean).
5. **A safe, specification-compliant UFSHCI 2.1 handoff sequence is documented** and verified before writing any U1 queue reconfiguration (`UTRLRSR`/`UTMRLRSR`/`UTRLBA*`/`UTMRLBA*`) or submitting the first read-only SCSI (`INQUIRY` / `READ CAPACITY` / LBA read) command.

All physical UFS media writes remain strictly prohibited under `INV-UFS-JRN-003` / `Rule N-06`.
