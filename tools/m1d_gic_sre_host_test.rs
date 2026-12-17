//! M1-D Verification Suite (`DEF-P0-18`):
//! Tests `gicv3.rs` SRE classification helpers, readback decoders, `DtbGicInfo` redistributor
//! collection, GICD/PPI bit math, and `boot.s` EL2 `ICC_SRE_EL2` / `ICH_HCR_EL2` sequence contracts.

#![allow(dead_code)]

#[path = "../kernel/src/drivers/gicv3.rs"]
mod gicv3;

#[cfg(test)]
mod m1d_host_tests {
    use super::gicv3;

    #[test]
    fn test_boot_s_implements_el2_sre_enable_readback_and_ich_clear() {
        let boot_s = include_str!("../kernel/src/arch/aarch64/boot.s");
        assert!(boot_s.contains("mrs x21, s3_4_c12_c9_5"), "boot.s must read pre-write ICC_SRE_EL2");
        assert!(boot_s.contains("mov x3, #0x9"), "boot.s must load SRE|Enable bits (0x9)");
        assert!(boot_s.contains("orr x3, x21, x3"), "boot.s must OR SRE|Enable into ICC_SRE_EL2");
        assert!(boot_s.contains("msr s3_4_c12_c9_5, x3"), "boot.s must write ICC_SRE_EL2");
        assert!(boot_s.contains("mrs x24, s3_4_c12_c9_5"), "boot.s must read back post-write ICC_SRE_EL2");
        assert!(boot_s.contains("msr s3_4_c12_c11_0, xzr"), "boot.s must clear ICH_HCR_EL2");
        assert!(boot_s.contains("INDK_ENTRY_ICC_SRE_EL2_POST"), "boot.s must publish post-write SRE readback");
    }

    #[test]
    fn test_el2_el1_sre_access_matrix() {
        assert_eq!(
            gicv3::classify_icc_sre_access(2, 0, false, 0, 0, false, 0),
            "NO GIC SYSREG (PFR0.GIC=0)"
        );
        // EL3 trapped/pinned ICC_SRE_EL2.Enable = 0: must skip EL1 read to avoid EL2/EL3 trap
        assert_eq!(
            gicv3::classify_icc_sre_access(2, 1, true, 0x0, 0x1, false, 0),
            "SKIP EL1 ICC_SRE (EL2 ENABLE=0)"
        );
        // EL2 enabled SRE|Enable (0x9) cleanly -> EL1 ICC_SRE_EL1 read succeeds with SRE=1
        assert_eq!(
            gicv3::classify_icc_sre_access(2, 1, true, 0x0, 0x9, true, 0x1),
            "EL2 SRE|ENABLE -> ICC_SRE_EL1.SRE=1"
        );
        // EL1 handoff (e.g., hanoip QHEE or QEMU without virtualization=on)
        assert_eq!(
            gicv3::classify_icc_sre_access(1, 1, false, 0, 0, true, 0x7),
            "ICC_SRE_EL1.SRE=1"
        );
        assert_eq!(
            gicv3::classify_icc_sre_access(1, 1, false, 0, 0, true, 0x0),
            "ICC_SRE_EL1.SRE=0"
        );
    }

    #[test]
    fn test_qemu_gicv3_and_hanoip_gicd_ctlr_and_ppi_resolution() {
        assert_eq!(gicv3::compute_gicd_ctlr_ns_target(0), (true, 0x13));
        assert_eq!(gicv3::compute_gicd_ctlr_ns_target(0x10), (false, 0x13));
        assert_eq!(gicv3::extract_active_ppi_intids(1 << 30), (1, Some(30)));
        assert_eq!(gicv3::extract_active_ppi_intids(1 << 18), (1, Some(18)));
    }
}
