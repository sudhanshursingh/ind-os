//! M1-E Verification Suite (`DEF-P0-18`):
//! Exercises `kernel/src/arch/aarch64/errata.rs` and `cpu.rs` across:
//! - ARM Cortex-A55 / Cortex-A76 revision stepping matrices
//! - Qualcomm Kryo 470 Silver (`0x51/0x805`) and Gold (`0x51/0x804`) variant matrices
//! - `MIDR_EL1`, `REVIDR_EL1`, and `MPIDR_EL1` decoding
//! - Scoped BBM repeat-TLBI workaround execution invariants

#![allow(dead_code)]

#[path = "../kernel/src/arch/aarch64/errata.rs"]
pub mod errata;

#[path = "../kernel/src/arch/aarch64/cpu.rs"]
pub mod cpu;

#[cfg(test)]
mod m1e_tests {
    use super::cpu::{CpuFeatures, CpuImplementer, CpuPart};
    use super::errata::{
        apply_bbm_tlbi_workaround_broadcast, apply_bbm_tlbi_workaround_local,
        check_cortex_a55_2441007, check_cortex_a76_1286807, classify_cortex_a55_2441007,
        classify_cortex_a76_1286807, ErratumStatus,
    };

    const MMFR0_16K_4K_40B_ASID16: u64 = 0x0000_0000_0010_0022;

    #[test]
    fn test_a55_and_kryo470_silver_2441007_matrix() {
        // ARM Cortex-A55 (0x41, 0xD05): r0p0..r2p0 Mitigated, r2p1+ Unaffected
        assert_eq!(classify_cortex_a55_2441007(0x41, 0xD05, 0, 0, 0), ErratumStatus::Mitigated);
        assert_eq!(classify_cortex_a55_2441007(0x41, 0xD05, 1, 0, 0), ErratumStatus::Mitigated);
        assert_eq!(classify_cortex_a55_2441007(0x41, 0xD05, 2, 0, 0), ErratumStatus::Mitigated);
        assert_eq!(classify_cortex_a55_2441007(0x41, 0xD05, 2, 1, 0), ErratumStatus::Unaffected);
        assert!(check_cortex_a55_2441007(0x41, 0xD05, 1, 0));
        assert!(!check_cortex_a55_2441007(0x41, 0xD05, 2, 1));

        // Qualcomm Kryo 470 Silver (0x51, 0x805): explicitly UnresolvedVendorDocRequired & false
        for var in [0x0u8, 0x0B, 0x0C, 0x0E] {
            for rev in [0x0u8, 0x1, 0xE] {
                assert_eq!(
                    classify_cortex_a55_2441007(0x51, 0x805, var, rev, 0),
                    ErratumStatus::UnresolvedVendorDocRequired
                );
                assert!(!check_cortex_a55_2441007(0x51, 0x805, var, rev));
            }
        }
    }

    #[test]
    fn test_a76_and_kryo470_gold_1286807_matrix() {
        // ARM Cortex-A76 (0x41, 0xD0B): r0p0..r3p0 Mitigated, r4p0+ Unaffected (QEMU r4p1 Unaffected)
        for v in 0..=3u8 {
            assert_eq!(classify_cortex_a76_1286807(0x41, 0xD0B, v, 0, 0), ErratumStatus::Mitigated);
            assert!(check_cortex_a76_1286807(0x41, 0xD0B, v, 0));
        }
        assert_eq!(classify_cortex_a76_1286807(0x41, 0xD0B, 4, 1, 0), ErratumStatus::Unaffected);
        assert!(!check_cortex_a76_1286807(0x41, 0xD0B, 4, 1));

        // Qualcomm Kryo 470 Gold (0x51, 0x804): variant 0x0 and 0x0C..=0x0F Mitigated; others Unaffected
        for v in 0..=15u8 {
            let expected = if v == 0 || (0x0C..=0x0F).contains(&v) {
                ErratumStatus::Mitigated
            } else {
                ErratumStatus::Unaffected
            };
            assert_eq!(classify_cortex_a76_1286807(0x51, 0x804, v, 0, 0), expected);
        }
    }

    #[test]
    fn test_full_sysreg_decoding_midr_revidr_mpidr() {
        // Simulated SM7150 cluster 0 core 6 Kryo 470 Gold (0x51/0x804, r14p14), REVIDR=0x1, MPIDR=0x8100_0600
        let gold = CpuFeatures::from_full_regs(
            0x51EF_804E,
            0x0000_0001,
            0x0000_0000_8100_0600,
            MMFR0_16K_4K_40B_ASID16,
        );
        assert_eq!(gold.decoded_implementer, CpuImplementer::Qualcomm);
        assert_eq!(gold.decoded_part, CpuPart::Kryo470Gold);
        assert_eq!(gold.variant, 0xE);
        assert_eq!(gold.revision, 0xE);
        assert_eq!(gold.revidr_raw, 0x1);
        assert_eq!(gold.mpidr_aff1, 0x06);
        assert_eq!(gold.mpidr_aff0, 0x00);
        assert!(gold.mpidr_mt, "SM7150 cluster MPIDR 0x8100_0600 sets MT bit (bit 24)");
        assert!(gold.erratum_a76_1286807);
        assert_eq!(gold.erratum_a76_1286807_status, ErratumStatus::Mitigated);
        assert!(gold.has_bbm_tlbi_erratum());

        // Simulated SM7150 Kryo 470 Silver core 0 (0x51/0x805, r14p14)
        let silver = CpuFeatures::from_full_regs(
            0x51EF_805E,
            0x0000_0002,
            0x0000_0000_8100_0000,
            MMFR0_16K_4K_40B_ASID16,
        );
        assert_eq!(silver.decoded_part, CpuPart::Kryo470Silver);
        assert_eq!(silver.revidr_raw, 0x2);
        assert_eq!(silver.mpidr_aff1, 0x00);
        assert!(!silver.erratum_a55_2441007);
        assert_eq!(silver.erratum_a55_2441007_status, ErratumStatus::UnresolvedVendorDocRequired);
        assert!(!silver.has_bbm_tlbi_erratum());
    }

    #[test]
    fn test_bbm_tlbi_workaround_scoping() {
        let mut count = 0u32;
        apply_bbm_tlbi_workaround_broadcast(false, false, || count += 1);
        assert_eq!(count, 0, "Unaffected core must not repeat TLBI");

        apply_bbm_tlbi_workaround_broadcast(false, true, || count += 1);
        assert_eq!(count, 1, "Affected A76/Kryo Gold core must repeat broadcast TLBI once");

        apply_bbm_tlbi_workaround_local(true, false, || count += 1);
        assert_eq!(count, 2, "Affected A55 core must repeat local TLBI once");
    }
}
