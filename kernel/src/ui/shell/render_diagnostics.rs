//! Developer & hardware diagnostics renderer (SM7150 telemetry, UFS U0-B DMA/MMU map).

#![forbid(unsafe_code)]
#![allow(unused_imports)]

use super::state::IndosShellState;
use super::types::*;
use super::widgets::{
    draw_about_kv_row, find_target_by_action, format_count_label, render_screen_title,
    render_viewport_footer,
};
use crate::ui::clock::{format_date_and_tz, format_time_hhmm, DateTime};
use crate::ui::components::{
    draw_brand_spectrum_bar, draw_elevated_card, draw_line_segment, draw_mono_string,
    draw_pill_badge, draw_pill_button, draw_rounded_ring, draw_status_state_card, draw_string_aa,
    draw_string_centered_aa, fill_rounded_rect, fixed_ascii_str, format_bytes_hex_buf,
    format_deci_c_buf, format_hex32_buf, format_hex64_buf, format_mmss, format_u64_buf,
    ButtonRole, PixelSurface, UiConditionKind,
};
use crate::ui::font::{draw_app_icon, draw_hero_digits_aa, draw_icon, measure_str_px, AppIconKind, IconKind};
use crate::ui::notifications::AisSafetyMode;
use crate::ui::settings_store::{ConsentScope, PersistencePosture};
use crate::ui::tokens::{
    ThemePalette, CONTENT_W, HANOIP_WIDTH, RADIUS_L, RADIUS_M, RADIUS_XL, SCREEN_MARGIN_X,
    viewport_span_h,
};


pub(super) fn render_diagnostics<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    targets: &[UiTarget],
    pal: &ThemePalette,
) {
    render_screen_title(
        surf,
        "Developer Diagnostics",
        Some(if ui.diag_ufs_page {
            if snap.ufs_rw_persistent {
                "UFS registers, partition bounds & memory map"
            } else {
                "UFS U0-B DMA & memory map (Read-Only)"
            }
        } else {
            "Storage, Write Guard, Touch & SoC telemetry"
        }),
        ui,
        pal,
    );

    if !ui.is_scope_enforced(ConsentScope::DevDiagnostics) {
        draw_status_state_card(
            surf,
            SCREEN_MARGIN_X,
            260,
            CONTENT_W,
            224,
            UiConditionKind::Unavailable,
            "Developer Telemetry Revoked",
            "Enable DevDiagnostics in Privacy & Consents to inspect telemetry",
            Some("SoC registers, SPI RX buffers, and HW reprobe remain blocked"),
            ui.text_scale().body_scale(),
            pal,
        );
        return;
    }

    let sc = ui.text_scale().body_scale();
    let cap = ui.captured_target_idx;
    let k_focus = if ui.pointer_k58 { Some(ui.focus_idx) } else { None };
    for &(act, is_ufs_primary) in &[
        (UiAction::ReprobeTouchIc, false),
        (UiAction::OpenScreen(ShellScreen::TouchTest), false),
        (UiAction::ToggleDiagUfsPage, true),
    ] {
        if let Some((idx, t)) = find_target_by_action(targets, act) {
            let role = if ui.diag_ufs_page == is_ufs_primary
                && (is_ufs_primary || act == UiAction::ReprobeTouchIc)
            {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            draw_pill_button(
                surf, t.x as usize, t.y as usize, t.w as usize, t.h as usize, RADIUS_M, t.label,
                role, cap == Some(idx), k_focus == Some(idx), 2, pal,
            );
        }
    }

    if ui.diag_ufs_page {
        render_diagnostics_ufs_u0b(surf, ui, snap, pal);
        return;
    }

    let mut b_up = [0u8; 20];
    let mut b_blk = [0u8; 20];
    let mut b_pid = [0u8; 10];
    let mut b_fw = [0u8; 10];
    let mut b_core = [0u8; 10];
    let mut b_prt = [0u8; 10];
    let mut b_ok = [0u8; 20];
    let mut b_err = [0u8; 20];
    let mut b_edg = [0u8; 20];
    let mut b_lx = [0u8; 20];
    let mut b_ly = [0u8; 20];
    let mut b_f3 = [0u8; 24];
    let mut b_r24 = [0u8; 24];
    let mut b_r22 = [0u8; 24];
    let mut b_r21 = [0u8; 24];
    let mut b_ram = [0u8; 20];
    let mut b_frq = [0u8; 20];
    let mut b_tck = [0u8; 20];
    let mut b_diag = [0u8; 64];

    // Panel 1 (`y = 304..872`, h=568): UFS Storage, Persistence, Partition Policy & Write Guard
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 568, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 322, "UFS Storage, Persistence & Write Guard", pal.accent, pal.base1, 2);
    let (src_badge, src_fg) = if snap.ufs_data_live && snap.ufs_rw_persistent {
        ("LIVE HW: RW GPT", pal.ok)
    } else if snap.ufs_data_live && snap.ufs_probed_ok {
        ("LIVE HW: RO GUARD", pal.warn)
    } else if snap.ufs_data_live {
        ("LIVE HW: GATED", pal.warn)
    } else if snap.ufs_probed_ok {
        ("CACHED PROBE", pal.warn)
    } else {
        ("HW UNAVAILABLE", pal.warn)
    };
    let src_w = crate::ui::font::measure_str_px(src_badge, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(src_w),
        316,
        34,
        src_badge,
        pal.surface_alt,
        src_fg,
        2,
    );

    // A. UFS Status
    let ufs_ver_maj = (snap.ufs_ver >> 8) & 0xFF;
    let ufs_ver_min = (snap.ufs_ver >> 4) & 0x0F;
    let ufs_dp = (snap.ufs_hcs & 1) != 0;
    let ufs_hce_on = (snap.ufs_hce & 1) != 0;
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if !snap.ufs_data_live && !snap.ufs_probed_ok {
            f.push_str(snap.ufs_handoff_label);
        } else {
            f.push_str(if snap.ufs_rw_persistent { "RW ACTIVE | " } else if snap.ufs_probed_ok { "RO PROBE  | " } else { "GATED     | " });
            f.push_str("UFSHCI ");
            f.push_u64(ufs_ver_maj as u64);
            f.push_byte(b'.');
            f.push_u64(ufs_ver_min as u64);
            f.push_str(" HCE=");
            f.push_u64(u64::from(ufs_hce_on));
            f.push_str(" DP=");
            f.push_u64(u64::from(ufs_dp));
        }
        draw_mono_string(surf, 60, 368, "UFS STATUS:", pal.text1, 2);
        draw_mono_string(
            surf,
            232,
            368,
            f.finish(),
            if snap.ufs_rw_persistent || snap.ufs_probed_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 408, "OWNER/SRC :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(snap.ufs_ownership_label);
        f.push_str(if snap.ufs_data_live { " [LIVE MMIO]" } else { " [NO HW IO]" });
        draw_mono_string(
            surf,
            232,
            408,
            f.finish(),
            if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
            2,
        );
    }

    // B. Persistence Posture
    let boot_num = snap.ufs_persist_boot_count.max(ui.persisted_boot_count);
    let persist_ok = snap.persist_mounted
        && ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent;
    draw_mono_string(surf, 60, 452, "PERSIST   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if persist_ok {
            f.push_str("IndFS Active | Boot #");
            f.push_u64(boot_num.max(1));
            f.push_str(if snap.persist_restored_existing {
                " | Restored"
            } else {
                " | Fresh Format"
            });
        } else if ui.settings.persistence_posture() == PersistencePosture::IndFsPersistent {
            f.push_str("Posture=IndFS (Mount Pending)");
        } else {
            f.push_str("RAM-Only Fallback (Volatile, 0 Saved)");
        }
        draw_mono_string(
            surf,
            232,
            452,
            f.finish(),
            if persist_ok { pal.ok } else { pal.warn },
            2,
        );
    }
    draw_mono_string(surf, 60, 492, "RETENTION :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str(ui.settings.persistence_posture().short_label());
        f.push_str(" | Saves:");
        f.push_u64(ui.persist_save_seq as u64);
        f.push_str(" | ");
        f.push_str(snap.ufs_persist_note);
        draw_mono_string(surf, 232, 492, f.finish(), pal.text0, 2);
    }

    // C. Partition Protection Policy
    surf.fill_rect(60, 536, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 550, "ALLOW PART:", pal.text1, 2);
    draw_mono_string(surf, 232, 550, "indos_persist, kpan, last_parti* (>=2MiB)", pal.ok, 2);
    draw_mono_string(surf, 60, 590, "DENY PART :", pal.text1, 2);
    draw_mono_string(surf, 232, 590, "*_b SlotB, xbl/abl, modemst, persist, meta", pal.alert, 2);
    draw_mono_string(surf, 60, 630, "POLICY    :", pal.text1, 2);
    draw_mono_string(
        surf,
        232,
        630,
        if snap.ufs_rw_persistent {
            "Partition-Scoped LBA Clamp (Non-SlotB Only)"
        } else {
            "Fail-Closed Read-Only Guard (0 NAND Writes)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );

    // D. Write Guard / FLASH GUARD
    surf.fill_rect(60, 674, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 688, "FLASH GRD :", pal.text1, 2);
    let (fg_lbl, fg_col) = if snap.ufs_rw_persistent && !snap.ufs_ro_guard {
        ("SCOPED RW ARMED (BOUNDED)", pal.ok)
    } else if snap.ufs_ro_guard {
        ("LOCKED RO GUARD (0 WRITES)", pal.warn)
    } else {
        ("FAULT / UNVERIFIED GUARD", pal.alert)
    };
    draw_mono_string(surf, 232, 688, fg_lbl, fg_col, 2);

    draw_mono_string(surf, 60, 728, "ALLOW SCP :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        if snap.ufs_rw_persistent {
            let pname_len = snap.ufs_persist_part_name_len.min(snap.ufs_persist_part_name.len());
            let pname = core::str::from_utf8(&snap.ufs_persist_part_name[..pname_len]).unwrap_or("part");
            f.push_str("LUN");
            f.push_u64(snap.ufs_persist_lun as u64);
            f.push_byte(b' ');
            f.push_str(pname);
            f.push_str(" [");
            f.push_u64(snap.ufs_persist_start_lba);
            f.push_str("..");
            f.push_u64(snap.ufs_persist_start_lba.saturating_add(snap.ufs_persist_blocks));
            f.push_str("] (");
            f.push_u64(snap.ufs_persist_blocks);
            f.push_str(" blks)");
        } else {
            f.push_str("NONE (All Physical Writes Blocked)");
        }
        draw_mono_string(surf, 232, 728, f.finish(), if snap.ufs_rw_persistent { pal.ok } else { pal.warn }, 2);
    }

    draw_mono_string(surf, 60, 768, "DENY SCP  :", pal.text1, 2);
    draw_mono_string(surf, 232, 768, "All other LUNs & LBAs outside target scope", pal.text0, 2);

    draw_mono_string(surf, 60, 812, "UFS I/O   :", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_str("WR:");
        f.push_u64(snap.ufs_persist_writes as u64);
        f.push_str(" SYNC:");
        f.push_u64(snap.ufs_persist_syncs as u64);
        f.push_str(" BLK:");
        f.push_u64(snap.ufs_blocked_writes as u64);
        f.push_str(" DSI:");
        f.push_str(if snap.display_verified { "OK" } else { "PEND" });
        draw_mono_string(surf, 232, 812, f.finish(), pal.text0, 2);
    }

    // Panel 2 (`y = 888..1204`, h=316): Touch IC & Build Provenance (`ILI7807S`)
    draw_elevated_card(surf, SCREEN_MARGIN_X, 888, CONTENT_W, 316, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 906, "Touch IC & Build Provenance (ILI7807S)", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 948, "BUILD :", pal.text1, 2);
    draw_mono_string(surf, 180, 948, snap.build_hash, pal.text0, 2);
    draw_mono_string(surf, 480, 948, "FW SHA:", pal.text1, 2);
    draw_mono_string(surf, 610, 948, snap.fw_sha_short, pal.ok, 2);
    draw_mono_string(surf, 60, 988, "STAGE :", pal.text1, 2);
    draw_mono_string(surf, 180, 988, snap.touch_stage, if snap.touch_ap_ready { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 560, 988, "UP:", pal.text1, 2);
    draw_mono_string(surf, 620, 988, format_u64_buf(snap.bytes_uploaded as u64, &mut b_up), pal.ok, 2);
    draw_mono_string(surf, 790, 988, "B:", pal.text1, 2);
    draw_mono_string(surf, 830, 988, format_u64_buf(snap.blocks_uploaded as u64, &mut b_blk), pal.ok, 2);
    draw_mono_string(surf, 60, 1028, "NOTE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1028, snap.touch_note, pal.text0, 2);
    draw_mono_string(surf, 60, 1068, "PID   :", pal.text1, 2);
    draw_mono_string(surf, 180, 1068, format_hex32_buf(snap.chip_pid as u64, &mut b_pid), pal.ok, 2);
    draw_mono_string(surf, 480, 1068, "FW VER:", pal.text1, 2);
    draw_mono_string(surf, 610, 1068, format_hex32_buf(snap.fw_ver as u64, &mut b_fw), pal.text0, 2);
    draw_mono_string(surf, 60, 1108, "CORE  :", pal.text1, 2);
    draw_mono_string(surf, 180, 1108, format_hex32_buf(snap.core_ver as u64, &mut b_core), pal.text0, 2);
    draw_mono_string(surf, 480, 1108, "PROTO :", pal.text1, 2);
    draw_mono_string(surf, 610, 1108, format_hex32_buf(snap.proto_ver as u64, &mut b_prt), pal.text0, 2);
    draw_mono_string(surf, 60, 1148, "RX F3 :", pal.text1, 2);
    draw_mono_string(surf, 180, 1148, format_bytes_hex_buf(&snap.rx_f3, &mut b_f3), pal.accent, 2);
    draw_mono_string(surf, 480, 1148, "RX 24 :", pal.text1, 2);
    draw_mono_string(surf, 610, 1148, format_bytes_hex_buf(&snap.rx_24[..4], &mut b_r24), pal.text0, 2);
    draw_mono_string(surf, 60, 1178, "M9 CHK:", pal.text1, 2);
    {
        let mut m9b = [0u8; 64];
        let mut f = FixedDiagBuf::new(&mut m9b);
        f.push_str(snap.m9_tp_tag);
        f.push_str(" IRQ240:");
        f.push_str(if snap.m9_irq240_masked {
            "MASK"
        } else if snap.m9_irq240_on {
            "ON"
        } else {
            "OFF"
        });
        f.push_byte(b'/');
        f.push_u64(snap.m9_irq240_cnt as u64);
        f.push_str(" REC:");
        f.push_u64(snap.m9_bus_recov as u64);
        f.push_str(" HB:");
        f.push_u64(snap.m9_loop_hb);
        draw_mono_string(
            surf,
            180,
            1178,
            f.finish(),
            if snap.touch_ap_ready { pal.ok } else { pal.warn },
            2,
        );
    }

    // Panel 3 (`y = 1220..1744`, h=524): SoC Resources, Interrupts & Sensors
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1220, CONTENT_W, 524, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 60, 1238, "SoC Resources, Interrupts & Sensors", pal.accent, pal.base1, 2);
    draw_mono_string(surf, 60, 1280, "PKT OK:", pal.text1, 2);
    draw_mono_string(surf, 190, 1280, format_u64_buf(snap.pkt_ok as u64, &mut b_ok), pal.ok, 2);
    draw_mono_string(surf, 390, 1280, "ERR:", pal.text1, 2);
    draw_mono_string(surf, 470, 1280, format_u64_buf(snap.pkt_err as u64, &mut b_err), if snap.pkt_err == 0 { pal.ok } else { pal.alert }, 2);
    draw_mono_string(surf, 640, 1280, "EDGES:", pal.text1, 2);
    draw_mono_string(surf, 760, 1280, format_u64_buf(snap.int9_edges as u64, &mut b_edg), pal.ok, 2);
    draw_mono_string(surf, 60, 1320, "LAST X:", pal.text1, 2);
    draw_mono_string(surf, 190, 1320, format_u64_buf(snap.last_touch_x as u64, &mut b_lx), pal.text0, 2);
    draw_mono_string(surf, 390, 1320, "Y:", pal.text1, 2);
    draw_mono_string(surf, 440, 1320, format_u64_buf(snap.last_touch_y as u64, &mut b_ly), pal.text0, 2);
    draw_mono_string(surf, 640, 1320, if snap.last_touch_down { "DOWN" } else { "UP" }, pal.ok, 2);
    draw_mono_string(surf, 760, 1320, if snap.gic_live { "GIC:OK" } else { "GIC:WT" }, if snap.gic_live { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1360, "DTB RAM:", pal.text1, 2);
    draw_mono_string(surf, 200, 1360, format_u64_buf(snap.total_ram_mb, &mut b_ram), pal.text0, 2);
    draw_mono_string(surf, 330, 1360, "MB", pal.text1, 2);
    draw_mono_string(surf, 440, 1360, "CNTFRQ:", pal.text1, 2);
    draw_mono_string(surf, 580, 1360, format_u64_buf(snap.cntfrq_hz, &mut b_frq), pal.text0, 2);
    draw_mono_string(surf, 60, 1400, "TICKS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1400, format_u64_buf(snap.irq_ticks, &mut b_tck), pal.ok, 2);
    draw_mono_string(surf, 440, 1400, "CAP/PL/SM:", pal.text1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_diag);
        f.push_u64(snap.cap_irq_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.cap_poll_events as u64);
        f.push_byte(b'/');
        f.push_u64(snap.sim_events as u64);
        draw_mono_string(surf, 620, 1400, f.finish(), pal.text0, 2);
    }

    draw_mono_string(surf, 60, 1440, "KEYS  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1440, if snap.k58 == 0 { "K58=0" } else { "K58=1" }, pal.text0, 2);
    draw_mono_string(surf, 320, 1440, if snap.vol_down == 0 { "V-=0" } else { "V-=1" }, pal.text0, 2);
    draw_mono_string(surf, 440, 1440, if snap.vol_up == 0 { "V+=0" } else { "V+=1" }, pal.text0, 2);
    draw_mono_string(surf, 560, 1440, "RX22:", pal.text1, 2);
    draw_mono_string(surf, 660, 1440, format_bytes_hex_buf(&snap.rx_22[..4], &mut b_r22), pal.text0, 2);

    draw_mono_string(surf, 60, 1480, "HAL   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1480, if snap.variant_ice_exit { "geni_spi+ilitek (V1 ICE)" } else { "geni_spi+ilitek (V2)" }, pal.text1, 2);

    let mut b_spmi = [0u8; 10];
    let mut b_usb = [0u8; 10];
    let mut b_usb_ds = [0u8; 10];
    let mut b_usb_ev = [0u8; 20];
    let mut b_usb_hs = [0u8; 10];
    let mut b_tmp = [0u8; 12];
    draw_mono_string(surf, 60, 1524, "SPMI  :", pal.text1, 2);
    draw_mono_string(surf, 190, 1524, snap.spmi_status_label, if snap.spmi_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.spmi_probed_ok {
        draw_mono_string(surf, 680, 1524, format_hex32_buf(snap.spmi_arb_ver as u64, &mut b_spmi), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1564, "TSENS :", pal.text1, 2);
    draw_mono_string(surf, 190, 1564, snap.tsens_status_label, if snap.tsens_probed_ok { pal.ok } else { pal.warn }, 2);
    if let Some(deci) = snap.tsens0_deci_c {
        draw_mono_string(surf, 680, 1564, format_deci_c_buf(deci, &mut b_tmp), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1604, "USB   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1604, snap.usb_dwc3_status_label, if snap.usb_dwc3_probed_ok { pal.ok } else { pal.warn }, 2);
    if snap.usb_dwc3_probed_ok {
        draw_mono_string(surf, 680, 1604, format_hex32_buf(snap.usb_dwc3_id as u64, &mut b_usb), pal.ok, 2);
    }

    draw_mono_string(surf, 60, 1644, "RTC   :", pal.text1, 2);
    draw_mono_string(surf, 190, 1644, snap.pm6150_rtc_status, if snap.wall_source.is_valid_wall_clock() { pal.ok } else { pal.warn }, 2);

    draw_mono_string(surf, 60, 1684, "RX 21 :", pal.text1, 2);
    draw_mono_string(surf, 190, 1684, format_bytes_hex_buf(&snap.rx_21[..4], &mut b_r21), pal.text0, 2);
    if snap.usb_dwc3_probed_ok {
        draw_mono_string(surf, 436, 1684, "DS:", pal.text1, 2);
        draw_mono_string(surf, 488, 1684, format_hex32_buf(snap.usb_diag_tuple.0 as u64, &mut b_usb_ds), pal.text0, 2);
        draw_mono_string(surf, 660, 1684, "E:", pal.text1, 2);
        draw_mono_string(surf, 696, 1684, format_u64_buf(snap.usb_evt_irq_cnts.0 as u64, &mut b_usb_ev), pal.text0, 2);
        draw_mono_string(surf, 764, 1684, "H:", pal.text1, 2);
        draw_mono_string(surf, 800, 1684, format_hex32_buf(snap.usb_diag_tuple.3 as u64, &mut b_usb_hs), pal.text0, 2);
    }
    draw_mono_string(surf, 60, 1716, "BATT  :", pal.text1, 2);
    {
        let mut bb_raw = [0u8; 64];
        let mut fb = FixedDiagBuf::new(&mut bb_raw);
        if snap.battery.pmic_probed {
            let mut pb = [0u8; 12];
            fb.push_str(crate::ui::battery::format_battery_badge(&snap.battery, &mut pb));
            if let Some(mv) = snap.battery.vbat_mv {
                fb.push_str(" V=");
                fb.push_u64(mv as u64);
                fb.push_str("mV");
            }
            fb.push_str(" ");
            fb.push_str(snap.battery.charging_source.short_label());
            fb.push_str(" QG:");
            fb.push_hex_byte(snap.battery.qg_status1);
        } else {
            fb.push_str("UNPROBED (HOST/SPMI)");
        }
        draw_mono_string(
            surf,
            190,
            1716,
            fb.finish(),
            if snap.battery.telemetry_valid { pal.ok } else { pal.warn },
            2,
        );
    }

    // Panel 4 (`y = 1760..2250`, h=490): UFS Register Snapshot & Wireless Radio Probes
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1760, CONTENT_W, 490, RADIUS_L, pal.base1, false, false, pal);
    let ufs_p4_title = if snap.ufs_rw_persistent {
        "UFS Registers (Scoped RW) & Wireless"
    } else if snap.ufs_data_live {
        "UFS U0 Registers (Read-Only) & Wireless"
    } else {
        "UFS Registers (Unavailable) & Wireless"
    };
    draw_string_aa(surf, 60, 1778, ufs_p4_title, pal.accent, pal.base1, 2);
    let dtbo_tag = if snap.ufs_dtbo_merged { "DTBO:MERGED" } else { "DT:BASE/NO-DTBO" };
    let dtbo_w = crate::ui::font::measure_str_px(dtbo_tag, 2) + 28;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(dtbo_w),
        1772,
        34,
        dtbo_tag,
        pal.surface_alt,
        if snap.ufs_dtbo_merged { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 1824, "HANDOFF:", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        1824,
        snap.ufs_handoff_label,
        if snap.ufs_probed_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_rows = [
        (1860usize, "GDSC:", snap.ufs_gdsc_reg, "CLKS:", snap.ufs_clk_mask as u32, "RST:", snap.ufs_tlmm_rst),
        (1894usize, "HCE:", snap.ufs_hce, "HCS:", snap.ufs_hcs, "VER:", snap.ufs_ver),
        (1928usize, "CAP:", snap.ufs_cap, "UTL:", snap.ufs_utrlba, "RSR:", snap.ufs_utrlrsr),
        (1962usize, "IS :", snap.ufs_is, "DME:", snap.ufs_uecdme, "TM :", snap.ufs_utmrlrsr),
    ];
    let mut b_hx = [0u8; 10];
    for &(ry, l1, v1, l2, v2, l3, v3) in reg_rows.iter() {
        draw_mono_string(surf, 60, ry, l1, pal.text1, 2);
        draw_mono_string(surf, 162, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 386, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 488, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
        draw_mono_string(surf, 712, ry, l3, pal.text1, 2);
        draw_mono_string(surf, 804, ry, format_hex32_buf(v3 as u64, &mut b_hx), pal.text0, 2);
    }

    surf.fill_rect(60, 2000, CONTENT_W - 48, 1, pal.border_subtle);
    draw_mono_string(surf, 60, 2012, "WIFI  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2012,
        snap.wifi_status_label,
        if snap.wifi_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    let mut mac_w = [0u8; 17];
    let mut mac_b = [0u8; 17];
    draw_mono_string(surf, 60, 2044, "W-IPC :", pal.text1, 2);
    let (ipc_rx, ipc_tx, ipc_flags, ipc_ns) = snap.w_ipc_diag_tuple;
    let ipc_svcs = (ipc_flags >> 8) & 0xFF;
    let ipc_hello = ipc_flags & 1;
    let ipc_ri = (ipc_flags >> 16) & 0xFF;
    if !snap.wifi_driver_ready
        && (snap.pil_diag_tuple.0 != 0 || snap.pil_diag_tuple.1 != 0 || snap.pil_ipc_diag != 0)
    {
        let mut wbuf = [0u8; 64];
        let mut wb = FixedDiagBuf::new(&mut wbuf);
        let (step, smc, pa, _fid) = snap.pil_diag_tuple;
        let (meta_len, hash_w0) = snap.pil_meta_diag;
        let (g_bef, g_aft, ce1_st, prng_st) = snap.pil_gcc_diag;
        if smc == -99 && (g_bef != 0 || g_aft != 0 || ce1_st != 0 || prng_st != 0) {
            wb.push_str("E:-99 V:");
            wb.push_hex_trim32(g_bef);
            wb.push_byte(b'>');
            wb.push_hex_trim32(g_aft);
            wb.push_str(" C:");
            wb.push_hex_trim32(ce1_st);
            wb.push_str(" R:");
            wb.push_hex_trim32(prng_st);
        } else if smc == 0 && snap.pil_ipc_diag != 0 {
            let ipc_code = (snap.pil_ipc_diag >> 16) & 0xFFFF;
            let seg_idx = snap.pil_ipc_diag & 0xFFFF;
            wb.push_str("S");
            wb.push_u64(step as u64);
            wb.push_str(" I:");
            wb.push_u64(ipc_code as u64);
            wb.push_byte(b':');
            wb.push_u64(seg_idx as u64);
            wb.push_str(" P:");
            wb.push_hex_raw32(pa);
            wb.push_str(" L:");
            wb.push_u64(meta_len as u64);
            wb.push_str(" H:");
            wb.push_hex_raw32(hash_w0);
        } else {
            wb.push_str("S");
            wb.push_u64(step as u64);
            wb.push_str(" E:");
            if smc < 0 {
                wb.push_byte(b'-');
                wb.push_u64(smc.unsigned_abs() as u64);
            } else {
                wb.push_u64(smc as u64);
            }
            wb.push_str(" P:");
            wb.push_hex_raw32(pa);
            wb.push_str(" L:");
            wb.push_u64(meta_len as u64);
            wb.push_str(" H:");
            wb.push_hex_raw32(hash_w0);
        }
        draw_mono_string(surf, 196, 2044, wb.finish(), pal.warn, 2);
    } else if snap.w_ipc_diag_tuple != (0, 0, 0, 0) {
        let mut wbuf = [0u8; 72];
        let mut wb = FixedDiagBuf::new(&mut wbuf);
        wb.push_str(snap.wifi_stage_detail);
        wb.push_str(" R:");
        wb.push_u64(ipc_rx as u64);
        wb.push_str(" T:");
        wb.push_u64(ipc_tx as u64);
        wb.push_str(" H:");
        wb.push_u64(ipc_hello as u64);
        wb.push_str(" S:");
        wb.push_u64(ipc_svcs as u64);
        wb.push_str("/");
        wb.push_u64(ipc_ns as u64);
        wb.push_str(" RI:");
        wb.push_u64(ipc_ri as u64);
        draw_mono_string(surf, 196, 2044, wb.finish(), pal.text0, 2);
    } else {
        draw_mono_string(surf, 196, 2044, snap.wifi_stage_detail, pal.text0, 2);
    }
    draw_mono_string(surf, 60, 2076, "MODEM :", pal.text1, 2);
    {
        let mut mbuf = [0u8; 72];
        let mut mb = FixedDiagBuf::new(&mut mbuf);
        mb.push_str(snap.modem_status_label);
        mb.push_str(" SIM:");
        mb.push_u64(snap.modem_sim_ready as u64);
        mb.push_str(" V:");
        mb.push_u64(snap.modem_voice_online as u64);
        mb.push_str(" W:");
        mb.push_u64(snap.modem_wms_online as u64);
        mb.push_str(" S:");
        mb.push_u64(ipc_svcs as u64);
        if let Some(dbm) = snap.modem_signal_dbm {
            mb.push_str(" SIG:");
            if dbm < 0 {
                mb.push_byte(b'-');
                mb.push_u64(dbm.unsigned_abs() as u64);
            } else {
                mb.push_u64(dbm as u64);
            }
        }
        draw_mono_string(
            surf,
            196,
            2076,
            mb.finish(),
            if snap.modem_voice_online || snap.modem_sim_ready { pal.ok } else { pal.text0 },
            2,
        );
    }
    draw_mono_string(surf, 60, 2108, "BT    :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2108,
        snap.bt_status_label,
        if snap.bt_driver_ready { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 2140, "BT-HW :", pal.text1, 2);
    if !snap.bt_driver_ready && snap.bt_diag_tuple != (0, 0, 0, 0) {
        let mut bbuf = [0u8; 64];
        let mut bb = FixedDiagBuf::new(&mut bbuf);
        let (fw_and_sub, ios_raw, irq_or_evt, st_flags) = snap.bt_diag_tuple;
        let err_c = (st_flags >> 24) & 0x3F;
        let has_evt = ((st_flags >> 30) & 1) != 0;
        let err_sub = (fw_and_sub >> 16) & 0xFF;
        bb.push_str("S");
        bb.push_u64((st_flags & 0xFF) as u64);
        bb.push_str(" E:");
        bb.push_u64(err_c as u64);
        if has_evt {
            bb.push_byte(b'(');
            bb.push_hex_byte(err_sub as u8);
            bb.push_str(") EV:");
            bb.push_hex_raw32(irq_or_evt);
            bb.push_str(" I:");
            bb.push_u64(ios_raw as u64);
            bb.push_str(" T:");
            bb.push_u64(((st_flags >> 8) & 0xFFFF) as u64);
        } else {
            bb.push_str(" R:");
            bb.push_u64((fw_and_sub & 0xFFFF) as u64);
            bb.push_str(" I:");
            bb.push_u64(ios_raw as u64);
            bb.push_str(" Q:");
            bb.push_u64(irq_or_evt as u64);
            bb.push_str(" T:");
            bb.push_u64(((st_flags >> 8) & 0xFFFF) as u64);
        }
        draw_mono_string(surf, 196, 2140, bb.finish(), pal.warn, 2);
    } else {
        draw_mono_string(surf, 196, 2140, snap.bt_stage_detail, pal.text0, 2);
    }
    draw_mono_string(surf, 60, 2172, "RPMH  :", pal.text1, 2);
    draw_mono_string(
        surf,
        196,
        2172,
        snap.wireless_power_summary,
        if snap.wifi_power_on || snap.bt_power_on { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(surf, 60, 2204, "RPMH2 :", pal.text1, 2);
    if snap.rpmh_diag_tuple != (0, 0, 0, 0) {
        let mut rbuf = [0u8; 64];
        let mut rb = FixedDiagBuf::new(&mut rbuf);
        let (drv, v_tcs, dm, exec_d) = snap.rpmh_diag_tuple;
        rb.push_str("D:");
        rb.push_hex_raw32(drv);
        rb.push_str(" VT:");
        rb.push_hex_raw32(v_tcs);
        rb.push_str(" M:");
        rb.push_hex_raw32(dm);
        rb.push_str(" E:");
        rb.push_hex_raw32(exec_d);
        draw_mono_string(surf, 196, 2204, rb.finish(), pal.text0, 2);
    } else {
        draw_mono_string(surf, 196, 2204, "HOST/UNPROBED", pal.text1, 2);
    }
    let _ = (&mut mac_w, &mut mac_b);
    // Panel 5 (`y = 2258..2324`, h=66): `/proc` Performance, Touch/Pacing & Ramoops Persistence Bar
    draw_elevated_card(surf, SCREEN_MARGIN_X, 2258, CONTENT_W, 66, RADIUS_M, pal.base1, false, false, pal);
    {
        let mut pbuf = [0u8; 88];
        let mut pb = FixedDiagBuf::new(&mut pbuf);
        pb.push_str("FR:");
        pb.push_u64(snap.perf_last_frame_us as u64);
        pb.push_byte(b'/');
        pb.push_u64(snap.perf_max_frame_us as u64);
        pb.push_str("us FPS:");
        pb.push_u64(snap.perf_render_fps as u64);
        pb.push_str(" M8:");
        pb.push_u64(snap.boot_m8_scanout_ms as u64);
        pb.push_str("ms TP(R/U):");
        pb.push_u64(snap.perf_touch_report_hz as u64);
        pb.push_byte(b'/');
        pb.push_u64(snap.perf_touch_ui_hz as u64);
        pb.push_str(" B#");
        pb.push_u64(snap.ramoops_boot_seq as u64);
        if snap.ramoops_prev_panic {
            pb.push_str(" PANIC!");
        }
        draw_mono_string(surf, 60, 2266, pb.finish(), pal.cyan, 2);
    }
    let tail_s = if snap.ramoops_tail_len > 0 {
        core::str::from_utf8(&snap.ramoops_tail[..(snap.ramoops_tail_len as usize).min(snap.ramoops_tail.len())])
            .unwrap_or("kmsg: <binary>")
    } else {
        "ramoops kmsg clean (warm reboot log ring armed)"
    };
    draw_mono_string(surf, 60, 2296, tail_s, if snap.ramoops_prev_panic { pal.alert } else { pal.text1 }, 2);
    let _ = sc;
}

pub(super) struct FixedDiagBuf<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> FixedDiagBuf<'a> {
    pub(super) fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    pub(super) fn push_byte(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }

    pub(super) fn push_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            self.push_byte(b);
        }
    }

    pub(super) fn push_u64(&mut self, v: u64) {
        let mut ub = [0u8; 20];
        self.push_str(format_u64_buf(v, &mut ub));
    }

    fn push_hex_compact(&mut self, v: u64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let hi = (v >> 32) as u32;
        if hi == 0 {
            let mut hx = [0u8; 10];
            self.push_str(format_hex32_buf(v, &mut hx));
            return;
        }
        self.push_str("0x");
        let mut started = false;
        for i in 0..8 {
            let nib = ((hi >> ((7 - i) * 4)) & 0xF) as usize;
            if nib != 0 || started {
                self.push_byte(HEX[nib]);
                started = true;
            }
        }
        self.push_byte(b'_');
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            self.push_byte(HEX[nib]);
        }
    }

    fn push_hex_byte(&mut self, b: u8) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        self.push_byte(HEX[(b >> 4) as usize]);
        self.push_byte(HEX[(b & 0xF) as usize]);
    }

    fn push_hex_raw32(&mut self, v: u32) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            self.push_byte(HEX[nib]);
        }
    }

    fn push_hex_trim32(&mut self, v: u32) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        if v == 0 {
            self.push_byte(b'0');
            return;
        }
        let mut started = false;
        for i in 0..8 {
            let nib = ((v >> ((7 - i) * 4)) & 0xF) as usize;
            if nib != 0 || started {
                self.push_byte(HEX[nib]);
                started = true;
            }
        }
    }

    fn push_size_human(&mut self, size: u64) {
        if size >= (1 << 20) {
            self.push_u64(size >> 20);
            self.push_byte(b'M');
        } else {
            self.push_u64(size >> 10);
            self.push_byte(b'K');
        }
    }

    pub(super) fn finish(self) -> &'a str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

fn format_dma_flags_line(flags: u8, buf: &mut [u8; 42]) -> &str {
    let mut f = FixedDiagBuf::new(buf);
    let yn = |mask: u8| if (flags & mask) != 0 { "Y" } else { "N" };
    f.push_str("1K:");
    f.push_str(yn(DMA_FLAG_ALIGNED_1K));
    f.push_str(" RAM:");
    f.push_str(yn(DMA_FLAG_IN_RAM));
    f.push_str(" RSV:");
    f.push_str(yn(DMA_FLAG_IN_RSV));
    f.push_str(" KMAP:");
    f.push_str(yn(DMA_FLAG_IN_KMAP));
    f.push_str(" AL:");
    f.push_str(yn(DMA_FLAG_IN_ALLOC));
    f.push_str(" DRF:");
    f.push_str(if (flags & DMA_FLAG_UNSAFE_DEREF) != 0 { "NO" } else { "OK" });
    f.finish()
}

fn format_rsv_line<'a>(
    base: u64,
    size: u64,
    flags: Option<u8>,
    lbl: &[u8; 24],
    lbl_len: u8,
    none_msg: &'a str,
    buf: &'a mut [u8; 42],
) -> &'a str {
    if size == 0 {
        return none_msg;
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(fl) = flags {
        let tag = if (fl & DMA_FLAG_RSV_MEMRESERVE) != 0 {
            "MR "
        } else if (fl & DMA_FLAG_RSV_NOMAP) != 0 {
            "NM "
        } else {
            "MP "
        };
        f.push_str(tag);
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    let name = fixed_ascii_str(lbl, lbl_len);
    if !name.is_empty() {
        f.push_byte(b' ');
        f.push_str(name);
    }
    f.finish()
}

fn format_bank_row<'a>(idx: Option<usize>, base: u64, size: u64, buf: &'a mut [u8; 48]) -> &'a str {
    if size == 0 {
        return "NONE";
    }
    let mut f = FixedDiagBuf::new(buf);
    if let Some(i) = idx {
        f.push_byte(b'0' + ((i / 10) as u8));
        f.push_byte(b'0' + ((i % 10) as u8));
        f.push_str(": ");
    }
    f.push_hex_compact(base);
    f.push_str("..");
    f.push_hex_compact(base.saturating_add(size));
    f.push_str(" (");
    f.push_size_human(size);
    f.push_byte(b')');
    f.finish()
}

fn render_diagnostics_ufs_u0b<S: PixelSurface + ?Sized>(
    surf: &mut S,
    ui: &IndosShellState,
    snap: &SystemSnapshot,
    pal: &ThemePalette,
) {
    let mut b_hx = [0u8; 10];
    let mut b64 = [0u8; 19];
    let mut b_line = [0u8; 42];
    let mut b_bank = [0u8; 48];

    // Card A (`y = 304..818`, h=514): Live UFSHCI Registers & Ownership Verdict
    draw_elevated_card(surf, SCREEN_MARGIN_X, 304, CONTENT_W, 514, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(
        surf,
        56,
        320,
        if snap.ufs_rw_persistent {
            "UFS Registers (Scoped RW Armed)"
        } else {
            "UFS U0-B Registers (0 Writes)"
        },
        pal.accent,
        pal.base1,
        2,
    );
    let q_ok = (snap.ufs_hce & 1) != 0 && snap.ufs_utrldbr == 0 && snap.ufs_utmrldbr == 0 && snap.ufs_probed_ok;
    let q_w = crate::ui::font::measure_str_px(snap.ufs_queue_label, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(q_w),
        314,
        34,
        snap.ufs_queue_label,
        pal.surface_alt,
        if q_ok { pal.ok } else { pal.warn },
        2,
    );

    let reg_pairs = [
        ("UTRLBA  :", snap.ufs_utrlba, "UTRLBAU :", snap.ufs_utrlbau),
        ("UTRLRSR :", snap.ufs_utrlrsr, "UTRLDBR :", snap.ufs_utrldbr),
        ("UTRLCNR :", snap.ufs_utrlcnr, "HCE     :", snap.ufs_hce),
        ("UTMRLBA :", snap.ufs_utmrlba, "UTMRLBAU:", snap.ufs_utmrlbau),
        ("UTMRLRSR:", snap.ufs_utmrlrsr, "UTMRLDBR:", snap.ufs_utmrldbr),
        ("HCS     :", snap.ufs_hcs, "IS      :", snap.ufs_is),
        ("IE      :", snap.ufs_ie, "VER     :", snap.ufs_ver),
        ("CAP     :", snap.ufs_cap, "GDSC    :", snap.ufs_gdsc_reg),
        ("UECPA   :", snap.ufs_uecpa, "UECDL   :", snap.ufs_uecdl),
        ("UECN    :", snap.ufs_uecn, "UECT    :", snap.ufs_uect),
        ("UECDME  :", snap.ufs_uecdme, "CLKS    :", snap.ufs_clk_mask as u32),
        ("RST_CTL :", snap.ufs_tlmm_rst_ctl, "RST_IO  :", snap.ufs_tlmm_rst),
        ("HCPID   :", snap.ufs_hcpid, "HCMID   :", snap.ufs_hcmid),
    ];
    for (row_idx, &(l1, v1, l2, v2)) in reg_pairs.iter().enumerate() {
        let ry = 362 + row_idx * 34;
        if row_idx == 2 && !snap.ufs_utrlcnr_supported {
            draw_mono_string(surf, 56, ry, "0x64 RSV:", pal.text1, 2);
            draw_mono_string(surf, 236, ry, "UNSUP (VER<3.0)", pal.text1, 2);
        } else {
            draw_mono_string(surf, 56, ry, l1, pal.text1, 2);
            draw_mono_string(surf, 236, ry, format_hex32_buf(v1 as u64, &mut b_hx), pal.text0, 2);
        }
        draw_mono_string(surf, 548, ry, l2, pal.text1, 2);
        draw_mono_string(surf, 728, ry, format_hex32_buf(v2 as u64, &mut b_hx), pal.text0, 2);
    }

    // Card B (`y = 832..1372`, h=540): 64-bit UTRL/UTMRL DMA classification, reserved bounds & TTBR1 window
    draw_elevated_card(surf, SCREEN_MARGIN_X, 832, CONTENT_W, 540, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 848, "UTRL / UTMRL 64-bit DMA & Bounds", pal.accent, pal.base1, 2);
    let iommu_tag = if snap.ufs_dt_iommus { "IOMMU:PRESENT" } else { "IOMMU:NONE (1:1 PA)" };
    let iommu_w = crate::ui::font::measure_str_px(iommu_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(iommu_w),
        842,
        34,
        iommu_tag,
        pal.surface_alt,
        if snap.ufs_dt_iommus { pal.warn } else { pal.ok },
        2,
    );

    let utrl_64 = ((snap.ufs_utrlbau as u64) << 32) | (snap.ufs_utrlba as u64);
    let utmrl_64 = ((snap.ufs_utmrlbau as u64) << 32) | (snap.ufs_utmrlba as u64);
    draw_mono_string(surf, 56, 890, "UTRL64 :", pal.text1, 2);
    draw_mono_string(surf, 212, 890, format_hex64_buf(utrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 890, snap.ufs_utrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 926, "U_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 926, format_dma_flags_line(snap.ufs_utrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 962, "U_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        962,
        format_bank_row(None, snap.ufs_utrl_ram_base, snap.ufs_utrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 998, "U_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        998,
        format_rsv_line(
            snap.ufs_utrl_rsv_base,
            snap.ufs_utrl_rsv_size,
            if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utrl_rsv_label,
            snap.ufs_utrl_rsv_label_len,
            "NONE (UNRESERVED IN RAM)",
            &mut b_line,
        ),
        if (snap.ufs_utrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1034, "U_PREV :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1034,
        format_rsv_line(
            snap.ufs_utrl_prev_base,
            snap.ufs_utrl_prev_size,
            None,
            &snap.ufs_utrl_prev_label,
            snap.ufs_utrl_prev_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1070, "U_NEXT :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1070,
        format_rsv_line(
            snap.ufs_utrl_next_base,
            snap.ufs_utrl_next_size,
            None,
            &snap.ufs_utrl_next_label,
            snap.ufs_utrl_next_label_len,
            "NONE",
            &mut b_line,
        ),
        pal.text1,
        2,
    );

    draw_mono_string(surf, 56, 1108, "UTMRL64:", pal.text1, 2);
    draw_mono_string(surf, 212, 1108, format_hex64_buf(utmrl_64, &mut b64), pal.text0, 2);
    draw_mono_string(surf, 592, 1108, snap.ufs_utmrl_class_label, pal.warn, 2);

    draw_mono_string(surf, 56, 1144, "T_FLAGS:", pal.text1, 2);
    draw_mono_string(surf, 212, 1144, format_dma_flags_line(snap.ufs_utmrl_flags_mask, &mut b_line), pal.text0, 2);

    draw_mono_string(surf, 56, 1180, "T_BANK :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1180,
        format_bank_row(None, snap.ufs_utmrl_ram_base, snap.ufs_utmrl_ram_size, &mut b_bank),
        pal.text0,
        2,
    );

    draw_mono_string(surf, 56, 1216, "T_RSV  :", pal.text1, 2);
    draw_mono_string(
        surf,
        212,
        1216,
        format_rsv_line(
            snap.ufs_utmrl_rsv_base,
            snap.ufs_utmrl_rsv_size,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 {
                Some(snap.ufs_utmrl_flags_mask)
            } else {
                None
            },
            &snap.ufs_utmrl_rsv_label,
            snap.ufs_utmrl_rsv_label_len,
            if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RAM) != 0 {
                "NONE (UNRESERVED IN RAM)"
            } else {
                "NONE"
            },
            &mut b_line,
        ),
        if (snap.ufs_utmrl_flags_mask & DMA_FLAG_IN_RSV) != 0 { pal.warn } else { pal.text0 },
        2,
    );

    draw_mono_string(surf, 56, 1254, "KMAP   :", pal.text1, 2);
    draw_mono_string(surf, 212, 1254, "0x80000000..0x88000000 (128M TTBR1)", pal.text0, 2);

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_alloc_base);
        f.push_str("..");
        f.push_hex_compact(snap.ufs_alloc_base.saturating_add(snap.ufs_alloc_size));
        f.push_str(" C:");
        f.push_hex_compact(snap.ufs_safe_ceiling);
        draw_mono_string(surf, 56, 1290, "ALLOC  :", pal.text1, 2);
        draw_mono_string(surf, 212, 1290, f.finish(), pal.text0, 2);
    }

    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_hex_compact(snap.ufs_dtb_addr);
        f.push_str("+");
        f.push_hex_compact(snap.ufs_dtb_size);
        f.push_str(if snap.ufs_dtbo_merged { " DTBO:YES" } else { " DTBO:NO" });
        draw_mono_string(surf, 56, 1326, "DTB    :", pal.text1, 2);
        draw_mono_string(surf, 212, 1326, f.finish(), pal.text0, 2);
    }

    // Card C (`y = 1386..1850`, h=464): Runtime `/memory` banks `[0..10)`
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1386, CONTENT_W, 464, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1402, "Runtime /memory Banks (0..9)", pal.accent, pal.base1, 2);
    {
        let mut f = FixedDiagBuf::new(&mut b_line);
        f.push_str("BK:");
        f.push_u64(snap.ufs_ram_bank_count as u64);
        f.push_str(" RSV:");
        f.push_u64(snap.ufs_reserved_count as u64);
        f.push_str(" MR:");
        f.push_u64(snap.ufs_memreserve_count as u64);
        let cnt_str = f.finish();
        let cnt_w = crate::ui::font::measure_str_px(cnt_str, 2) + 32;
        draw_pill_badge(
            surf,
            (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(cnt_w),
            1396,
            34,
            cnt_str,
            pal.surface_alt,
            pal.text0,
            2,
        );
    }
    let bank_total = (snap.ufs_ram_bank_count as usize).min(16);
    for row in 0..bank_total.min(10) {
        let (b, s) = snap.ufs_ram_banks[row];
        draw_mono_string(
            surf,
            56,
            1444 + row * 38,
            format_bank_row(Some(row), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    if bank_total == 0 {
        draw_mono_string(surf, 56, 1444, "NO RUNTIME DTB /memory BANKS CAPTURED", pal.warn, 2);
    }

    // Card D (`y = 1864..2238`, h=374): Remaining `/memory` banks, Partition Scope & Retention Summary
    draw_elevated_card(surf, SCREEN_MARGIN_X, 1864, CONTENT_W, 374, RADIUS_L, pal.base1, false, false, pal);
    draw_string_aa(surf, 56, 1882, "Partition Protection, Policy & Banks 10..14", pal.accent, pal.base1, 2);
    let ro_tag = if snap.ufs_rw_persistent {
        "RW SCOPED GPT"
    } else if snap.ufs_ro_guard {
        "0 WRITES (RO)"
    } else {
        "GUARD FAULT"
    };
    let ro_w = crate::ui::font::measure_str_px(ro_tag, 2) + 32;
    draw_pill_badge(
        surf,
        (SCREEN_MARGIN_X + CONTENT_W - 24).saturating_sub(ro_w),
        1876,
        34,
        ro_tag,
        pal.surface_alt,
        if snap.ufs_rw_persistent {
            pal.ok
        } else if snap.ufs_ro_guard {
            pal.warn
        } else {
            pal.alert
        },
        2,
    );
    let rem_rows = bank_total.saturating_sub(10).min(4);
    for r in 0..rem_rows {
        let bi = 10 + r;
        let (b, s) = snap.ufs_ram_banks[bi];
        draw_mono_string(
            surf,
            56,
            1926 + r * 36,
            format_bank_row(Some(bi), b, s, &mut b_bank),
            pal.text0,
            2,
        );
    }
    let policy_y = 1926 + rem_rows * 36;
    draw_mono_string(
        surf,
        56,
        policy_y,
        if snap.ufs_rw_persistent {
            "ALLOW: indos_persist/kpan/last_parti*"
        } else {
            "ALLOW SCP: NONE (RO FLASH GUARD LOCKED)"
        },
        if snap.ufs_rw_persistent { pal.ok } else { pal.warn },
        2,
    );
    draw_mono_string(
        surf,
        56,
        policy_y + 38,
        "DENY : *_b SlotB, xbl/abl, modemst, persist, meta",
        pal.alert,
        2,
    );
    let mut b_p = [0u8; 48];
    let mut pf = FixedDiagBuf::new(&mut b_p);
    pf.push_str("POSTURE: ");
    pf.push_str(ui.settings.persistence_posture().short_label());
    pf.push_str(" | OWNER: ");
    pf.push_str(snap.ufs_ownership_label);
    draw_mono_string(surf, 56, policy_y + 76, pf.finish(), pal.text0, 2);
}
