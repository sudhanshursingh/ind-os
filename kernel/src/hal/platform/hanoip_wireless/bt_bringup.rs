//! WCN3990 Bluetooth UART SE3 bring-up, EDL firmware/NVM TLV upload, and async HCI steps.

use super::target_rt::*;

pub fn update_bt_uart_diag(coord: &mut Coordinator) {
    if let Some(bt) = coord.bt_ctrl.as_ref() {
        let err_code: u32 = match bt.last_error {
            None => 0,
            Some(BtHwError::UartNotReady) => 1,
            Some(BtHwError::UartTxTimeout) => 2,
            Some(BtHwError::PowerRailOff) => 3,
            Some(BtHwError::ControllerSilentTimeout) => 4,
            Some(BtHwError::NvmPatchRequired) => 5,
            Some(BtHwError::BaudSwitchFailed) => 6,
            Some(BtHwError::InvalidFirmwareBlob) => 7,
            Some(BtHwError::HciCommandFailed(_)) => 8,
            Some(BtHwError::InvalidEvent) => 9,
        };
        let live_ios = bt.transport.uart.bus.read32(geni_uart::SE_GENI_IOS);
        let has_evt = bt.last_error.is_some() && (bt.last_evt_hdr != 0 || bt.last_err_sub != 0);
        coord.bt_uart_diag = (
            (bt.transport.uart.info.fw_rev & 0xFFFF) | ((bt.last_err_sub as u32) << 16),
            live_ios,
            if has_evt {
                bt.last_evt_hdr
            } else {
                bt.transport.uart.info.last_tx_m_irq
            },
            (bt.stage as u32 & 0xFF)
                | ((bt.transport.uart.info.last_tx_status & 0xFFFF) << 8)
                | ((err_code & 0x3F) << 24)
                | ((has_evt as u32) << 30)
                | ((coord.prefer_slot_b as u32) << 31),
        );
    }
}

pub fn reload_bt_firmware_for_rom(coord: &mut Coordinator, rom_tag: u8) {
    if rom_tag == 0 {
        return;
    }
    let bt_names: [&str; 5] = if coord.prefer_slot_b {
        ["bluetooth_b", "bluetooth_a", "bt_firmware_b", "bt_firmware_a", "bt_firmware"]
    } else {
        ["bluetooth_a", "bluetooth_b", "bt_firmware_a", "bt_firmware", "bt_firmware_b"]
    };
    if let Some(bt_part) = ufs_hanoip::find_ro_firmware_partition(&bt_names) {
        let mut rdr = UfsRoFirmwareReader { part: bt_part };
        let use_ext4 = ext4_ro::is_ext4(&mut rdr);
        let cat_res = if use_ext4 {
            ext4_ro::scan_and_load_bt_firmware_for_rom(&mut rdr, None, None, Some(rom_tag))
        } else {
            vfat_ro::scan_and_load_bt_firmware_for_rom(&mut rdr, None, None, Some(rom_tag))
        };
        if let Ok(cat) = cat_res {
            let mut fw_buf_guard = BT_FW_SCRATCH.lock();
            let mut nvm_buf_guard = BT_NVM_SCRATCH.lock();
            let mut fw_len = 0usize;
            let mut nvm_len = 0usize;
            if cat.fw_file_found && cat.fw_size > 0 && (cat.fw_size as usize) <= fw_buf_guard.len() {
                let sz = cat.fw_size as usize;
                let ok = if use_ext4 {
                    ext4_ro::scan_and_load_bt_firmware_for_rom(
                        &mut rdr,
                        Some(&mut fw_buf_guard[..sz]),
                        None,
                        Some(rom_tag),
                    )
                    .is_ok()
                } else {
                    vfat_ro::scan_and_load_bt_firmware_for_rom(
                        &mut rdr,
                        Some(&mut fw_buf_guard[..sz]),
                        None,
                        Some(rom_tag),
                    )
                    .is_ok()
                };
                if ok {
                    fw_len = sz;
                }
            }
            if cat.nvm_file_found && cat.nvm_size > 0 && (cat.nvm_size as usize) <= nvm_buf_guard.len() {
                let sz = cat.nvm_size as usize;
                let ok = if use_ext4 {
                    ext4_ro::scan_and_load_bt_firmware_for_rom(
                        &mut rdr,
                        None,
                        Some(&mut nvm_buf_guard[..sz]),
                        Some(rom_tag),
                    )
                    .is_ok()
                } else {
                    vfat_ro::scan_and_load_bt_firmware_for_rom(
                        &mut rdr,
                        None,
                        Some(&mut nvm_buf_guard[..sz]),
                        Some(rom_tag),
                    )
                    .is_ok()
                };
                if ok {
                    nvm_len = sz;
                }
            }
            coord.bt_fw_cat = cat;
            if fw_len > 0 {
                coord.bt_fw_len = fw_len;
                coord.bt_fw_offset = 0;
            }
            if nvm_len > 0 {
                coord.bt_nvm_len = nvm_len;
                coord.bt_nvm_offset = 0;
            }
        }
    }
}

pub fn prepare_bt_uart_and_ufs(coord: &mut Coordinator, power_ok: bool, seeded_bd_addr: Option<[u8; 6]>) -> bool {
    let se3_mapped = geni_uart::SE3_UART_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    let tlmm_mapped = geni_uart::SE3_TLMM_MAPPED.load(core::sync::atomic::Ordering::Acquire);
    if !se3_mapped || !tlmm_mapped {
        coord.bt_uart_diag = (0xDEAD_0001, se3_mapped as u32, tlmm_mapped as u32, coord.prefer_slot_b as u32);
        coord.snap.bt_detail_label = "ENODEV: SE3 UART/TLMM MMIO unmapped";
        return false;
    }
    let (m_on, s_on, se3_on) = geni_uart::enable_se3_clocks_and_pins();
    coord.snap.bt_se3_clks_on = m_on && s_on && se3_on;
    let mut uart = GeniSeUart::new(Sm7150Se3UartBus);
    if let Some(ue) = uart.init_uart_8n1(m_on, s_on, se3_on).err() {
        let err_tag = match ue {
            geni_uart::GeniUartError::NotMapped => 1,
            geni_uart::GeniUartError::ClockGated => 2,
            geni_uart::GeniUartError::WrongProtocol(_) => 3,
            geni_uart::GeniUartError::ZeroFifo => 4,
            geni_uart::GeniUartError::TxTimeout => 5,
            geni_uart::GeniUartError::RxEmpty => 6,
        };
        coord.bt_uart_diag = (
            uart.info.fw_rev,
            uart.info.ios_raw,
            err_tag,
            ((m_on as u32) << 0) | ((s_on as u32) << 1) | ((se3_on as u32) << 2) | ((coord.prefer_slot_b as u32) << 31),
        );
        let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
        bt.last_error = Some(BtHwError::UartNotReady);
        coord.bt_ctrl = Some(bt);
        return false;
    }

    let mut fw_buf_guard = BT_FW_SCRATCH.lock();
    let mut nvm_buf_guard = BT_NVM_SCRATCH.lock();
    let mut fw_len = 0usize;
    let mut nvm_len = 0usize;
    let bt_names: [&str; 5] = if coord.prefer_slot_b {
        ["bluetooth_b", "bluetooth_a", "bt_firmware_b", "bt_firmware_a", "bt_firmware"]
    } else {
        ["bluetooth_a", "bluetooth_b", "bt_firmware_a", "bt_firmware", "bt_firmware_b"]
    };
    if let Some(bt_part) = ufs_hanoip::find_ro_firmware_partition(&bt_names) {
        coord.bt_fw_part_found = true;
        let mut rdr = UfsRoFirmwareReader { part: bt_part };
        let use_ext4 = ext4_ro::is_ext4(&mut rdr);
        let cat_res = if use_ext4 {
            ext4_ro::scan_and_load_bt_firmware(&mut rdr, None, None)
        } else {
            vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, None)
        };
        if let Ok(cat) = cat_res {
            coord.bt_fw_cat = cat;
            if cat.fw_file_found && cat.fw_size > 0 && (cat.fw_size as usize) <= fw_buf_guard.len() {
                let sz = cat.fw_size as usize;
                let ok = if use_ext4 {
                    ext4_ro::scan_and_load_bt_firmware(&mut rdr, Some(&mut fw_buf_guard[..sz]), None).is_ok()
                } else {
                    vfat_ro::scan_and_load_bt_firmware(&mut rdr, Some(&mut fw_buf_guard[..sz]), None).is_ok()
                };
                if ok {
                    fw_len = sz;
                }
            }
            if cat.nvm_file_found && cat.nvm_size > 0 && (cat.nvm_size as usize) <= nvm_buf_guard.len() {
                let sz = cat.nvm_size as usize;
                let ok = if use_ext4 {
                    ext4_ro::scan_and_load_bt_firmware(&mut rdr, None, Some(&mut nvm_buf_guard[..sz])).is_ok()
                } else {
                    vfat_ro::scan_and_load_bt_firmware(&mut rdr, None, Some(&mut nvm_buf_guard[..sz])).is_ok()
                };
                if ok {
                    nvm_len = sz;
                }
            }
        }
    }
    coord.bt_fw_len = fw_len;
    coord.bt_nvm_len = nvm_len;
    coord.bt_fw_offset = 0;
    coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
    coord.bt_switched_3m = false;
    coord.bt_edl_retried = false;

    let mut bt = Wcn3990BtController::new(OwnedGeniSe3BtTransport { uart });
    bt.power_rails_on = power_ok;
    bt.last_error = None;
    if let Some(mac) = seeded_bd_addr {
        bt.local_bd_addr = mac;
        bt.has_bd_addr = true;
    }
    if !power_ok {
        bt.stage = crate::drivers::wcn3990_bt::BtHwStage::DtbValidated;
        bt.last_error = Some(BtHwError::PowerRailOff);
        coord.bt_ctrl = Some(bt);
        update_bt_uart_diag(coord);
        return false;
    }
    bt.stage = crate::drivers::wcn3990_bt::BtHwStage::PowerEnabling;
    coord.bt_ctrl = Some(bt);
    update_bt_uart_diag(coord);
    true
}

pub(super) fn enter_nvm_or_hci_phase(coord: &mut Coordinator, seeded: Option<[u8; 6]>) {
    if coord.bt_nvm_len > 0 {
        coord.bt_nvm_raw_len = coord.bt_nvm_len;
        coord.bt_nvm_offset = 0;
        if coord.bt_nvm_len <= 8192 {
            let mut nvm_guard = BT_NVM_SCRATCH.lock();
            let mut patched = [0u8; 8192];
            let plen = crate::drivers::wcn3990_bt::patch_qca_nvm_tags(
                &nvm_guard[..coord.bt_nvm_len],
                &mut patched,
                coord.bt_oper_baud_code,
            );
            nvm_guard[..plen].copy_from_slice(&patched[..plen]);
            coord.bt_nvm_len = plen;
        }
        coord.bt_async_phase = BtAsyncPhase::UploadNvmChunks;
    } else {
        let sw3 = coord.bt_switched_3m;
        if let Some(bt) = coord.bt_ctrl.as_mut() {
            bt.start_hci_post_nvm_nb(seeded, sw3, true);
        }
        coord.bt_async_phase = BtAsyncPhase::HciInitSteps;
    }
}

pub fn step_bt_async_state(coord: &mut Coordinator, now_ms: u64) -> bool {
    let seeded = if coord.snap.bt_has_bd_addr {
        Some(coord.snap.bt_bd_addr)
    } else {
        coord.bt_seeded_bd_addr
    };
    match coord.bt_async_phase {
        BtAsyncPhase::Idle => {
            if !coord.power.rsc.cmd_db.valid || coord.power.rsc.drv_id_raw == 0 {
                if let Ok(db) = rpmh::find_and_parse_live_cmd_db() {
                    let _ = coord.power.rsc.init(db);
                }
            }
            let bt_pwr_res = coord.power.power_up_bluetooth();
            if let Err(e) = bt_pwr_res {
                coord.rpmh_err = Some(e);
            } else {
                coord.rpmh_err = None;
            }
            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(20));
            coord.bt_async_phase = BtAsyncPhase::PowerSettle;
            true
        }
        BtAsyncPhase::PowerSettle => {
            if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                return false;
            }
            let power_ok = coord.power.is_bt_powered();
            if !prepare_bt_uart_and_ufs(coord, power_ok, seeded) {
                coord.bt_bringup_pending = false;
                coord.bt_async_phase = BtAsyncPhase::Idle;
                coord.bt_power_wait_until_ms = None;
                return true;
            }
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                if let Err(e) = bt.transport.pulse_poweroff_2400() {
                    bt.last_error = Some(e);
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    return true;
                }
            }
            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
            coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
            true
        }
        BtAsyncPhase::PulseOffSettle => {
            if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                return false;
            }
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                if let Err(e) = bt.transport.pulse_poweron_115200() {
                    bt.last_error = Some(e);
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    return true;
                }
            }
            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
            coord.bt_async_phase = BtAsyncPhase::PulseOnSettle;
            true
        }
        BtAsyncPhase::PulseOnSettle => {
            if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                return false;
            }
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                bt.transport.set_manual_rfr(false);
            }
            coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(100));
            coord.bt_async_phase = BtAsyncPhase::BootSettle;
            false
        }
        BtAsyncPhase::BootSettle => {
            if coord.bt_power_wait_until_ms.is_some_and(|d| now_ms < d) {
                return false;
            }
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                bt.transport.finish_power_pulse_rx();
            }
            update_bt_uart_diag(coord);
            coord.bt_power_wait_until_ms = None;
            coord.bt_async_phase = BtAsyncPhase::EdlProbe;
            true
        }
        BtAsyncPhase::EdlProbe => {
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.start_edl_version_probe_nb(),
                None => {
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    return true;
                }
            };
            match res {
                Ok(()) => {
                    coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(350));
                    coord.bt_async_phase = BtAsyncPhase::EdlWaitRsp;
                    false
                }
                Err(e) => {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.last_error = Some(e);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    true
                }
            }
        }
        BtAsyncPhase::EdlWaitRsp => {
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.poll_edl_version_rsp_nb(),
                None => {
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    return true;
                }
            };
            match res {
                Ok(Some(_)) => {
                    let rom_tag = if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.transport.enable_cts_if_clear();
                        bt.edl_rom_tag()
                    } else {
                        0
                    };
                    reload_bt_firmware_for_rom(coord, rom_tag);
                    update_bt_uart_diag(coord);
                    coord.bt_power_wait_until_ms = None;
                    coord.bt_async_phase = BtAsyncPhase::SwitchBaud;
                    true
                }
                Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                Ok(None) | Err(BtHwError::ControllerSilentTimeout) if !coord.bt_edl_retried => {
                    coord.bt_edl_retried = true;
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        let _ = bt.transport.pulse_poweroff_2400();
                    }
                    coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                    coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                    false
                }
                Ok(None) => {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.stage = crate::drivers::wcn3990_bt::BtHwStage::UartReadyControllerSilent;
                        bt.last_error = Some(BtHwError::ControllerSilentTimeout);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    coord.bt_power_wait_until_ms = None;
                    true
                }
                Err(e) => {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        if e == BtHwError::ControllerSilentTimeout {
                            bt.stage = crate::drivers::wcn3990_bt::BtHwStage::UartReadyControllerSilent;
                        }
                        bt.last_error = Some(e);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    coord.bt_power_wait_until_ms = None;
                    true
                }
            }
        }
        BtAsyncPhase::SwitchBaud => {
            let fw_len = coord.bt_fw_len;
            coord.bt_fw_offset = 0;
            coord.bt_switched_3m = false;
            coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
            if fw_len > 4096 && !coord.bt_skip_3m {
                if let Some(bt) = coord.bt_ctrl.as_mut() {
                    if bt.start_switch_baud_3mbps_nb().unwrap_or(false) {
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(120));
                        coord.bt_async_phase = BtAsyncPhase::SwitchBaudWaitRsp;
                        update_bt_uart_diag(coord);
                        return false;
                    }
                    bt.fallback_baud_115200();
                }
            }
            if let Some(bt) = coord.bt_ctrl.as_mut() {
                bt.stage = crate::drivers::wcn3990_bt::BtHwStage::FirmwareLoading;
            }
            if fw_len > 0 {
                coord.bt_async_phase = BtAsyncPhase::EdlPatchConfig;
            } else {
                enter_nvm_or_hci_phase(coord, seeded);
            }
            update_bt_uart_diag(coord);
            true
        }
        BtAsyncPhase::SwitchBaudWaitRsp => {
            let fw_len = coord.bt_fw_len;
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.poll_switch_baud_3mbps_rsp_nb(),
                None => Ok(Some(false)),
            };
            match res {
                Ok(Some(true)) => {
                    coord.bt_switched_3m = true;
                    coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_3000000;
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.stage = crate::drivers::wcn3990_bt::BtHwStage::FirmwareLoading;
                    }
                    coord.bt_power_wait_until_ms = None;
                    if fw_len > 0 {
                        coord.bt_async_phase = BtAsyncPhase::EdlPatchConfig;
                    } else {
                        enter_nvm_or_hci_phase(coord, seeded);
                    }
                    update_bt_uart_diag(coord);
                    true
                }
                Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                _ => {
                    coord.bt_switched_3m = false;
                    coord.bt_skip_3m = true;
                    coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.fallback_baud_115200();
                        let _ = bt.transport.pulse_poweroff_2400();
                    }
                    coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                    coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                    false
                }
            }
        }
        BtAsyncPhase::EdlPatchConfig => {
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.start_edl_patch_config_nb(),
                None => Err(BtHwError::UartNotReady),
            };
            match res {
                Ok(()) => {
                    coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(180));
                    coord.bt_async_phase = BtAsyncPhase::EdlPatchConfigWaitRsp;
                    false
                }
                Err(e) => {
                    if coord.bt_switched_3m && !coord.bt_skip_3m {
                        coord.bt_switched_3m = false;
                        coord.bt_skip_3m = true;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.fallback_baud_115200();
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        false
                    } else {
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = Some(e);
                        }
                        update_bt_uart_diag(coord);
                        coord.bt_bringup_pending = false;
                        coord.bt_async_phase = BtAsyncPhase::Idle;
                        true
                    }
                }
            }
        }
        BtAsyncPhase::EdlPatchConfigWaitRsp => {
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.poll_edl_patch_config_rsp_nb(),
                None => Err(BtHwError::UartNotReady),
            };
            match res {
                Ok(Some(_)) => {
                    coord.bt_power_wait_until_ms = None;
                    coord.bt_async_phase = BtAsyncPhase::UploadFwChunks;
                    false
                }
                Ok(None) if !coord.bt_power_wait_until_ms.is_some_and(|d| now_ms >= d) => false,
                _ => {
                    if coord.bt_switched_3m && !coord.bt_skip_3m {
                        coord.bt_switched_3m = false;
                        coord.bt_skip_3m = true;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.fallback_baud_115200();
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        false
                    } else {
                        // Clear benign patch-config skip on 115200 ROMs and proceed with TLV stream.
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = None;
                            bt.clear_rx_stream();
                        }
                        coord.bt_power_wait_until_ms = None;
                        coord.bt_async_phase = BtAsyncPhase::UploadFwChunks;
                        false
                    }
                }
            }
        }
        BtAsyncPhase::UploadFwChunks => {
            let fw_len = coord.bt_fw_len;
            let mut off = coord.bt_fw_offset;
            let max_chunks = if coord.bt_switched_3m { 32 } else { 8 };
            let batch_res = {
                let fw_guard = BT_FW_SCRATCH.lock();
                match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.upload_tlv_batch(&fw_guard[..fw_len], &mut off, max_chunks),
                    None => Err(BtHwError::UartNotReady),
                }
            };
            coord.bt_fw_offset = off;
            match batch_res {
                Ok(true) => {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.fw_bytes_loaded = fw_len as u32;
                    }
                    enter_nvm_or_hci_phase(coord, seeded);
                    true
                }
                Ok(false) => false,
                Err(e) => {
                    if coord.bt_switched_3m && !coord.bt_skip_3m {
                        coord.bt_switched_3m = false;
                        coord.bt_skip_3m = true;
                        coord.bt_fw_offset = 0;
                        coord.bt_nvm_offset = 0;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = None;
                            bt.fallback_baud_115200();
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        return false;
                    }
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.last_error = Some(e);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    true
                }
            }
        }
        BtAsyncPhase::UploadNvmChunks => {
            let nvm_len = coord.bt_nvm_len;
            let raw_len = coord.bt_nvm_raw_len.max(nvm_len);
            let mut off = coord.bt_nvm_offset;
            let max_chunks = if coord.bt_switched_3m { 32 } else { 8 };
            let batch_res = {
                let nvm_guard = BT_NVM_SCRATCH.lock();
                match coord.bt_ctrl.as_mut() {
                    Some(bt) => bt.upload_tlv_batch(&nvm_guard[..nvm_len], &mut off, max_chunks),
                    None => Err(BtHwError::UartNotReady),
                }
            };
            coord.bt_nvm_offset = off;
            match batch_res {
                Ok(true) => {
                    let sw3 = coord.bt_switched_3m;
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.nvm_bytes_loaded = raw_len as u32;
                        bt.start_hci_post_nvm_nb(seeded, sw3, true);
                    }
                    coord.bt_async_phase = BtAsyncPhase::HciInitSteps;
                    true
                }
                Ok(false) => false,
                Err(e) => {
                    if coord.bt_switched_3m && !coord.bt_skip_3m {
                        coord.bt_switched_3m = false;
                        coord.bt_skip_3m = true;
                        coord.bt_fw_offset = 0;
                        coord.bt_nvm_offset = 0;
                        coord.bt_oper_baud_code = crate::drivers::wcn3990_bt::QCA_BAUDRATE_115200;
                        if let Some(bt) = coord.bt_ctrl.as_mut() {
                            bt.last_error = None;
                            bt.fallback_baud_115200();
                            let _ = bt.transport.pulse_poweroff_2400();
                        }
                        coord.bt_power_wait_until_ms = Some(now_ms.saturating_add(15));
                        coord.bt_async_phase = BtAsyncPhase::PulseOffSettle;
                        return false;
                    }
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.last_error = Some(e);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    true
                }
            }
        }
        BtAsyncPhase::HciInitSteps => {
            let res = match coord.bt_ctrl.as_mut() {
                Some(bt) => bt.poll_hci_post_nvm_step_nb(now_ms),
                None => Err(BtHwError::UartNotReady),
            };
            match res {
                Ok(true) => {
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    coord.bt_power_wait_until_ms = None;
                    true
                }
                Ok(false) => false,
                Err(e) => {
                    if let Some(bt) = coord.bt_ctrl.as_mut() {
                        bt.last_error = Some(e);
                    }
                    update_bt_uart_diag(coord);
                    coord.bt_bringup_pending = false;
                    coord.bt_async_phase = BtAsyncPhase::Idle;
                    coord.bt_power_wait_until_ms = None;
                    true
                }
            }
        }
    }
}

pub fn bring_up_bt_controller(
    coord: &mut Coordinator,
    se3_mapped: bool,
    tlmm_mapped: bool,
    seeded_bd_addr: Option<[u8; 6]>,
) {
    bring_up_bt_controller_inner(coord, se3_mapped, tlmm_mapped, seeded_bd_addr, false);
}

pub fn bring_up_bt_controller_inner(
    coord: &mut Coordinator,
    se3_mapped: bool,
    tlmm_mapped: bool,
    seeded_bd_addr: Option<[u8; 6]>,
    power_already_settled: bool,
) {
    let _ = (se3_mapped, tlmm_mapped);
    let power_ok = if power_already_settled {
        coord.power.is_bt_powered()
    } else {
        let bt_pwr_res = coord.power.power_up_bluetooth();
        let ok = bt_pwr_res.is_ok();
        if let Err(e) = bt_pwr_res {
            coord.rpmh_err = Some(e);
        }
        if ok {
            delay_ms_with_wdt(20);
        }
        ok
    };
    if !prepare_bt_uart_and_ufs(coord, power_ok, seeded_bd_addr) {
        return;
    }
    let fw_len = coord.bt_fw_len;
    let nvm_len = coord.bt_nvm_len;
    let fw_guard = BT_FW_SCRATCH.lock();
    let nvm_guard = BT_NVM_SCRATCH.lock();
    let fw_slice = if fw_len > 0 { Some(&fw_guard[..fw_len]) } else { None };
    let nvm_slice = if nvm_len > 0 { Some(&nvm_guard[..nvm_len]) } else { None };
    if let Some(bt) = coord.bt_ctrl.as_mut() {
        let _ = bt.probe_full_with_firmware(power_ok, seeded_bd_addr, fw_slice, nvm_slice);
    }
    drop(nvm_guard);
    drop(fw_guard);
    update_bt_uart_diag(coord);
}
