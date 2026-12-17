//! Modem TZ PAS PIL loader, RPMH power/SMEM IPC handshake, and QMI telemetry polling.

use super::target_rt::*; use super::*;

fn format_modem_b_ext(seg_idx: u16, out: &mut [u8; 10]) -> &str {
    out[..7].copy_from_slice(b"modem.b");
    out[7] = b'0' + ((seg_idx / 10) % 10) as u8;
    out[8] = b'0' + (seg_idx % 10) as u8;
    out[9] = 0;
    core::str::from_utf8(&out[..9]).unwrap_or("modem.b00")
}

pub fn begin_shared_power_and_pil(coord: &mut Coordinator) {
    if !coord.power.rsc.cmd_db.valid || coord.power.rsc.drv_id_raw == 0 {
        emit_boot_trace("W-IPC P0: RPMH DB...");
        let db = match rpmh::find_and_parse_live_cmd_db() {
            Ok(d) => d,
            Err(e) => {
                coord.rpmh_err = Some(e);
                CmdDbSummary::empty()
            }
        };
        if let Err(e) = coord.power.rsc.init(db) {
            coord.rpmh_err = Some(e);
        }
    }

    // Assert shared wireless + modem proxy rails before probing/booting modem IPC
    let was_pwr = coord.power.is_wifi_powered();
    emit_boot_trace("W-IPC P1: RPMH PROXY...");
    let proxy_res = coord.power.power_up_modem_proxy();
    let proxy_ok = proxy_res.is_ok();
    emit_boot_trace("W-IPC P2: RPMH WIFI...");
    let wifi_res = coord.power.power_up_wifi();
    let wifi_ok = wifi_res.is_ok();
    if let Err(e) = proxy_res {
        coord.rpmh_err = Some(e);
    } else if let Err(e) = wifi_res {
        coord.rpmh_err = Some(e);
    } else {
        coord.rpmh_err = None;
    }
    if !was_pwr && (proxy_ok || wifi_ok) {
        delay_ms_with_wdt(10);
    }
    if !proxy_ok || !wifi_ok {
        coord.snap.modem_boot_action_label =
            coord.rpmh_err.map_or("PIL SKIP: RPMH PWR ERR", |e| e.as_str());
        coord.wifi_bringup_active = false;
        return;
    }

    if coord.pil_session.is_some() {
        coord.wifi_bringup_active = true;
        return;
    }

    emit_boot_trace("W-IPC P3: SMEM READ...");
    let smem_bus = Sm7150SmemBus;
    coord.smem_diag_label = qcom_ipc::diagnose_smem_state(&smem_bus);
    let (runtime_state, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
    coord.modem_runtime = runtime_state;
    coord.ipc.smem = toc;
    coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
    emit_boot_trace("W-IPC P4: TZ PAS SMC...");
    coord.ipc.tz_pas_supported = qcom_ipc::query_tz_pas_modem_supported();

    match runtime_state {
        ModemRuntimeState::ModemOnline => {
            coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
            coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
        }
        ModemRuntimeState::SmemUnavailable | ModemRuntimeState::Unprobed => {
            coord.ipc.stage = ModemWlanStage::SmemUnmappedOrBlank;
            coord.snap.modem_boot_action_label = "SMEM UNAVAILABLE";
            coord.wifi_bringup_active = false;
            return;
        }
        ModemRuntimeState::ModemCrashed(_) => {
            coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
            coord.snap.modem_boot_action_label = "MODEM CRASHED";
            coord.wifi_bringup_active = false;
            return;
        }
        ModemRuntimeState::ModemOffline => {
            coord.ipc.stage = ModemWlanStage::SmemTocValidModemOffline;
            coord.snap.modem_boot_action_label = "MODEM OFFLINE";
        }
        ModemRuntimeState::PendingSubsystemStart => {
            coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
            coord.snap.modem_boot_action_label = "PENDING (STARTING UP)";
        }
    }

    // Scan active slot `modem_a`/`modem_b` (EXT4 or FAT) to cache BDF and stage modem PIL metadata
    if coord.wlan_bdf_len == 0 || coord.modem_runtime == ModemRuntimeState::ModemOffline {
        let modem_names: [&str; 4] = if coord.prefer_slot_b {
            ["modem_b", "modem_a", "modem", "vendor_firmware_mnt"]
        } else {
            ["modem_a", "modem_b", "modem", "vendor_firmware_mnt"]
        };
        emit_boot_trace("W-IPC P5: UFS MODEM...");
        if let Some(modem_part) = ufs_hanoip::find_ro_firmware_partition(&modem_names) {
            coord.pil_part = Some(modem_part);
            let mut reader = UfsRoFirmwareReader { part: modem_part };
            emit_boot_trace("W-IPC P6: FS SCAN...");
            let use_ext4 = ext4_ro::is_ext4(&mut reader);
            let pres_res = if use_ext4 {
                ext4_ro::scan_modem_wlan_firmware_presence(&mut reader)
            } else {
                vfat_ro::scan_modem_wlan_firmware_presence(&mut reader)
            };
            if let Ok((cnt, elf_opt)) = pres_res {
                coord.ipc.modem_fw_files_found = cnt;
                coord.snap.modem_elf_valid = elf_opt.is_some();
            }

            if coord.wlan_bdf_len == 0 {
                emit_boot_trace("W-IPC P6B: BDF READ...");
                let mut bdf_buf = WLAN_BDF_SCRATCH.lock();
                const BDF_CANDIDATES: [&str; 7] = [
                    "bdwlan_hanoip_ipa.bin",
                    "bdwlan.bin",
                    "bdwlan_hanoip.bin",
                    "bdwlan.elf",
                    "bdwlan.b20",
                    "bdwlan.b10",
                    "bdwlan20.bin",
                ];
                if use_ext4 {
                    if let Ok((vol, dir_ino)) = ext4_ro::open_image_directory(&mut reader) {
                        for &cand in &BDF_CANDIDATES {
                            if let Ok(len) = ext4_ro::read_named_file_in_dir(&mut reader, &vol, dir_ino, cand, &mut *bdf_buf) {
                                if len > 0 && len <= bdf_buf.len() {
                                    coord.wlan_bdf_len = len;
                                    break;
                                }
                            }
                        }
                    }
                } else if let Ok((vol, dir_clus)) = vfat_ro::open_image_directory(&mut reader) {
                    for &cand in &BDF_CANDIDATES {
                        if let Ok(len) = vfat_ro::read_named_file_in_dir(&mut reader, &vol, dir_clus, cand, &mut *bdf_buf) {
                            if len > 0 && len <= bdf_buf.len() {
                                coord.wlan_bdf_len = len;
                                break;
                            }
                        }
                    }
                }
                crate::hal::platform::qcom_watchdog::pet();
            }

            if coord.modem_runtime == ModemRuntimeState::ModemOffline {
                if !coord.ipc.tz_pas_supported {
                    coord.snap.modem_boot_action_label = "TZ PAS UNSUPPORTED";
                    coord.wifi_bringup_active = false;
                    return;
                }
                let mut mdt_buf = PIL_MDT_SCRATCH.lock();
                let mdt_load = if use_ext4 {
                    match ext4_ro::open_image_directory(&mut reader) {
                        Ok((vol, dir_ino)) => {
                            match ext4_ro::read_named_file_in_dir(&mut reader, &vol, dir_ino, "modem.mdt", &mut *mdt_buf) {
                                Ok(len) => Ok((None, Some((vol, dir_ino)), len)),
                                Err(_) => Err("MODEM.MDT NOT FOUND"),
                            }
                        }
                        Err(_) => Err("MODEM EXT4 DIR ERR"),
                    }
                } else {
                    match vfat_ro::open_image_directory(&mut reader) {
                        Ok((vol, dir_clus)) => {
                            match vfat_ro::read_named_file_in_dir(&mut reader, &vol, dir_clus, "modem.mdt", &mut *mdt_buf) {
                                Ok(len) => Ok((Some((vol, dir_clus)), None, len)),
                                Err(_) => Err("MODEM.MDT NOT FOUND"),
                            }
                        }
                        Err(_) => Err("MODEM FS OPEN ERR"),
                    }
                };
                match mdt_load {
                    Err(lbl) => {
                        coord.snap.modem_boot_action_label = lbl;
                        coord.wifi_bringup_active = false;
                        return;
                    }
                    Ok((fat_dir, ext4_dir, mdt_len)) => {
                        let mut phdrs = [Elf32ProgramHeader::empty(); 64];
                        if let Ok((ehdr, ph_count)) = vfat_ro::parse_elf32_program_headers(&mdt_buf[..mdt_len], &mut phdrs) {
                            coord.snap.modem_elf_valid = true;
                            let mut seg_tuples = [(0u16, 0u32, 0u32, 0u32, 0u32, 0u32); 64];
                            let mut hash_seg_opt: Option<(u16, usize)> = None;
                            for i in 0..ph_count {
                                let p = phdrs[i];
                                seg_tuples[i] = (p.index, p.p_type, p.p_paddr, p.p_filesz, p.p_memsz, p.p_flags);
                                if (p.p_flags & vfat_ro::QCOM_MDT_TYPE_MASK) == vfat_ro::QCOM_MDT_TYPE_HASH && p.p_filesz > 0 {
                                    hash_seg_opt = Some((p.index, p.p_filesz as usize));
                                }
                            }
                            let hdr_tbl_len = (ehdr.e_phoff as usize).saturating_add(ph_count.saturating_mul(ehdr.e_phentsize as usize));
                            let mut meta_len = mdt_len;
                            if let Some((hash_idx, hash_filesz)) = hash_seg_opt {
                                if ehdr.e_phoff == 52
                                    && ehdr.e_phentsize == 32
                                    && hdr_tbl_len <= mdt_len
                                    && hdr_tbl_len.saturating_add(hash_filesz) <= mdt_buf.len()
                                {
                                    let mut hname_buf = [0u8; 10];
                                    let hash_name = format_modem_b_ext(hash_idx, &mut hname_buf);
                                    let dst = &mut mdt_buf[hdr_tbl_len..hdr_tbl_len + hash_filesz];
                                    let hash_read = if let Some((ref vol, dir_ino)) = ext4_dir {
                                        ext4_ro::stream_named_file_in_dir(&mut reader, vol, dir_ino, hash_name, |off, chunk| {
                                            crate::hal::platform::qcom_watchdog::pet();
                                            let end = off.saturating_add(chunk.len());
                                            if end <= dst.len() {
                                                dst[off..end].copy_from_slice(chunk);
                                                Ok(())
                                            } else {
                                                Err(vfat_ro::VfatRoError::BufferTooSmall)
                                            }
                                        })
                                        .ok()
                                    } else if let Some((ref vol, dir_clus)) = fat_dir {
                                        vfat_ro::stream_named_file_in_dir(&mut reader, vol, dir_clus, hash_name, |off, chunk| {
                                            crate::hal::platform::qcom_watchdog::pet();
                                            let end = off.saturating_add(chunk.len());
                                            if end <= dst.len() {
                                                dst[off..end].copy_from_slice(chunk);
                                                Ok(())
                                            } else {
                                                Err(vfat_ro::VfatRoError::BufferTooSmall)
                                            }
                                        })
                                        .ok()
                                    } else {
                                        None
                                    };
                                    if hash_read == Some(hash_filesz) {
                                        meta_len = hdr_tbl_len + hash_filesz;
                                    }
                                }
                            }
                            coord.pil_meta_len = meta_len;
                            coord.pil_use_ext4 = use_ext4;
                            coord.pil_fat_dir = fat_dir;
                            coord.pil_ext4_dir = ext4_dir;
                            coord.pil_cur_fat = None;
                            coord.pil_cur_ext4 = None;
                            coord.pil_session = Some(ModemPilSession::new(&seg_tuples[..ph_count]));
                            coord.snap.modem_boot_action_label = "PIL: ELF STAGED";
                            coord.wifi_bringup_active = true;
                        } else {
                            coord.snap.modem_boot_action_label = "MODEM.MDT ELF ERR";
                            coord.wifi_bringup_active = false;
                            return;
                        }
                    }
                }
            }
        } else if coord.modem_runtime == ModemRuntimeState::ModemOffline {
            coord.snap.modem_boot_action_label = "NO MODEM UFS PART";
            coord.wifi_bringup_active = false;
            return;
        }
    }

    if matches!(
        coord.modem_runtime,
        ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
    ) || coord.pil_session.is_some()
    {
        coord.wifi_bringup_active = true;
    }
}

pub(super) fn map_vfat_or_cb_err(
    vfat_err: vfat_ro::VfatRoError,
    cb_err: Option<qcom_ipc::IpcError>,
) -> qcom_ipc::IpcError {
    if let Some(e) = cb_err {
        return e;
    }
    match vfat_err {
        vfat_ro::VfatRoError::FileNotFound => qcom_ipc::IpcError::ItemNotFound,
        vfat_ro::VfatRoError::CorruptClusterChain => qcom_ipc::IpcError::InvalidFrame,
        vfat_ro::VfatRoError::BufferTooSmall => qcom_ipc::IpcError::NoSpace,
        vfat_ro::VfatRoError::Io(_) => qcom_ipc::IpcError::FirmwareLoadFailed,
        _ => qcom_ipc::IpcError::InvalidSmemHeader,
    }
}

pub fn step_modem_pil_once(coord: &mut Coordinator) -> bool {
    let Some(mut sess) = coord.pil_session.take() else {
        return false;
    };
    let modem_names: [&str; 4] = if coord.prefer_slot_b {
        ["modem_b", "modem_a", "modem", "vendor_firmware_mnt"]
    } else {
        ["modem_a", "modem_b", "modem", "vendor_firmware_mnt"]
    };
    let modem_part = match coord.pil_part {
        Some(p) => p,
        None => {
            let Some(p) = ufs_hanoip::find_ro_firmware_partition(&modem_names) else {
                coord.snap.modem_boot_action_label = "NO MODEM UFS PART";
                coord.wifi_bringup_active = false;
                return true;
            };
            coord.pil_part = Some(p);
            p
        }
    };
    let mut reader = UfsRoFirmwareReader { part: modem_part };
    emit_boot_trace("PIL: OPEN DIR...");
    let ext4_dir = if coord.pil_use_ext4 {
        if coord.pil_ext4_dir.is_none() {
            coord.pil_ext4_dir = ext4_ro::open_image_directory(&mut reader).ok();
        }
        coord.pil_ext4_dir
    } else {
        None
    };
    let fat_dir = if !coord.pil_use_ext4 {
        if coord.pil_fat_dir.is_none() {
            coord.pil_fat_dir = vfat_ro::open_image_directory(&mut reader).ok();
        }
        coord.pil_fat_dir
    } else {
        None
    };
    let mut cur_fat = coord.pil_cur_fat.take();
    let mut cur_ext4 = coord.pil_cur_ext4.take();
    let smem_bus = Sm7150SmemBus;
    let mut pil = Sm7150ModemPilBackend;
    emit_boot_trace(sess.phase_diag_label());
    let mut step_res = Ok(ModemPilStepResult::Continue {
        segments_loaded: sess.loaded_segs,
        bytes_loaded: sess.loaded_bytes,
    });
    for sub_idx in 0..8usize {
        if sub_idx > 0
            && !matches!(
                sess.phase_diag_label(),
                "PIL: LOADING SEGMENTS" | "PIL: ZEROING BSS TAIL" | "PIL: FLUSHING CACHE"
            )
        {
            break;
        }
        step_res = {
            let mdt_buf = PIL_MDT_SCRATCH.lock();
            let meta_end = coord.pil_meta_len.min(mdt_buf.len());
            sess.step(
                &smem_bus,
                &mut pil,
                &mdt_buf[..meta_end],
                |seg_idx, range_start, range_len, _filesz, cb| {
                    let mut name_buf = [0u8; 10];
                    let seg_name = format_modem_b_ext(seg_idx, &mut name_buf);
                    if let Some((ref vol, dir_ino)) = ext4_dir {
                        let cursor_ok = cur_ext4
                            .as_ref()
                            .is_some_and(|(id, c)| *id == seg_idx && c.cur_off == range_start && !c.done);
                        if !cursor_ok && range_start == 0 {
                            if sub_idx == 0 {
                                emit_boot_trace("PIL: EXT4 CURSOR...");
                            }
                            cur_ext4 = ext4_ro::open_file_cursor_in_dir(&mut reader, vol, dir_ino, seg_name)
                                .ok()
                                .map(|c| (seg_idx, c));
                        }
                        if let Some((id, ref mut c)) = cur_ext4 {
                            if id == seg_idx && c.cur_off == range_start {
                                if sub_idx == 0 {
                                    emit_boot_trace("PIL: EXT4 READ/CPY...");
                                }
                                let mut cb_err: Option<qcom_ipc::IpcError> = None;
                                match c.read_next_chunk(&mut reader, vol, range_len, |off, chunk| {
                                    crate::hal::platform::qcom_watchdog::pet();
                                    if let Err(e) = cb(off, chunk) {
                                        cb_err = Some(e);
                                        return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                    }
                                    Ok(())
                                }) {
                                    Ok(n) => {
                                        if c.done {
                                            cur_ext4 = None;
                                        }
                                        return Ok(n);
                                    }
                                    Err(ve) => {
                                        cur_ext4 = None;
                                        return Err(map_vfat_or_cb_err(ve, cb_err));
                                    }
                                }
                            }
                        }
                        cur_ext4 = None;
                        if sub_idx == 0 {
                            emit_boot_trace("PIL: EXT4 STREAM...");
                        }
                        let mut cb_err: Option<qcom_ipc::IpcError> = None;
                        ext4_ro::stream_named_file_range_in_dir(
                            &mut reader,
                            vol,
                            dir_ino,
                            seg_name,
                            range_start,
                            range_len,
                            |off, chunk| {
                                crate::hal::platform::qcom_watchdog::pet();
                                if let Err(e) = cb(off, chunk) {
                                    cb_err = Some(e);
                                    return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                }
                                Ok(())
                            },
                        )
                        .map_err(|ve| map_vfat_or_cb_err(ve, cb_err))
                    } else if let Some((ref vol, dir_clus)) = fat_dir {
                        let cursor_ok = cur_fat
                            .as_ref()
                            .is_some_and(|(id, c)| *id == seg_idx && c.cur_off == range_start && !c.done);
                        if !cursor_ok && range_start == 0 {
                            if sub_idx == 0 {
                                emit_boot_trace("PIL: FAT CURSOR...");
                            }
                            cur_fat = vfat_ro::open_file_cursor_in_dir(&mut reader, vol, dir_clus, seg_name)
                                .ok()
                                .map(|c| (seg_idx, c));
                        }
                        if let Some((id, ref mut c)) = cur_fat {
                            if id == seg_idx && c.cur_off == range_start {
                                if sub_idx == 0 {
                                    emit_boot_trace("PIL: FAT READ/CPY...");
                                }
                                let mut cb_err: Option<qcom_ipc::IpcError> = None;
                                match c.read_next_chunk(&mut reader, vol, range_len, |off, chunk| {
                                    crate::hal::platform::qcom_watchdog::pet();
                                    if let Err(e) = cb(off, chunk) {
                                        cb_err = Some(e);
                                        return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                    }
                                    Ok(())
                                }) {
                                    Ok(n) => {
                                        if c.done {
                                            cur_fat = None;
                                        }
                                        return Ok(n);
                                    }
                                    Err(ve) => {
                                        cur_fat = None;
                                        return Err(map_vfat_or_cb_err(ve, cb_err));
                                    }
                                }
                            }
                        }
                        cur_fat = None;
                        if sub_idx == 0 {
                            emit_boot_trace("PIL: FAT STREAM...");
                        }
                        let mut cb_err: Option<qcom_ipc::IpcError> = None;
                        vfat_ro::stream_named_file_range_in_dir(
                            &mut reader,
                            vol,
                            dir_clus,
                            seg_name,
                            range_start,
                            range_len,
                            |off, chunk| {
                                crate::hal::platform::qcom_watchdog::pet();
                                if let Err(e) = cb(off, chunk) {
                                    cb_err = Some(e);
                                    return Err(vfat_ro::VfatRoError::Io("PIL OOB"));
                                }
                                Ok(())
                            },
                        )
                        .map_err(|ve| map_vfat_or_cb_err(ve, cb_err))
                    } else {
                        Err(qcom_ipc::IpcError::FirmwareLoadFailed)
                    }
                },
            )
        };
        if !matches!(step_res, Ok(ModemPilStepResult::Continue { .. })) {
            break;
        }
    }
    coord.pil_cur_fat = cur_fat;
    coord.pil_cur_ext4 = cur_ext4;

    match step_res {
        Ok(ModemPilStepResult::Continue { .. }) => {
            coord.snap.modem_boot_action_label = sess.phase_diag_label();
            coord.pil_session = Some(sess);
            coord.snap.pil_diag_tuple = qcom_ipc::last_pil_diag_tuple();
            coord.snap.pil_ipc_diag = qcom_ipc::last_pil_ipc_diag();
            true
        }
        Ok(ModemPilStepResult::Completed(action)) => {
            match action {
                ModemBootAction::BootedViaTzPas { .. } => {
                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                    coord.modem_runtime = ModemRuntimeState::ModemOnline;
                    coord.snap.modem_boot_action_label = "BOOTED VIA TZ PAS";
                }
                ModemBootAction::SkippedAlreadyOnline => {
                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                    coord.snap.modem_boot_action_label = "SKIPPED (ALREADY ONLINE)";
                }
                ModemBootAction::DeferredStillStarting => {
                    coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                    coord.snap.modem_boot_action_label = "MODEM STARTING (DEFER)";
                }
                ModemBootAction::ModemCrashed(_) => {
                    coord.snap.modem_boot_action_label = "PIL: MODEM CRASHED";
                    coord.wifi_bringup_active = false;
                }
                ModemBootAction::SmemUnavailable => {
                    coord.snap.modem_boot_action_label = "PIL: SMEM UNAVAIL";
                    coord.wifi_bringup_active = false;
                }
            }
            true
        }
        Err(_) => {
            coord.ipc.stage = ModemWlanStage::ModemElfLoadedNeedTzAuth;
            coord.snap.modem_boot_action_label = qcom_ipc::modem_pil_failure_label();
            coord.snap.pil_diag_tuple = qcom_ipc::last_pil_diag_tuple();
            coord.snap.pil_ipc_diag = qcom_ipc::last_pil_ipc_diag();
            coord.wifi_bringup_active = false;
            if let Some(wf) = coord.wifi_ctrl.as_mut() {
                wf.last_error = Some(WifiHwError::ModemMsaQmiPending);
            }
            true
        }
    }
}

/// Runs one non-blocking slice of Modem PIL / GLINK / QRTR / WLFW / Wi-Fi radio bring-up.
pub fn step_wireless_bringup_tick(coord: &mut Coordinator) -> bool {
    if coord.pil_prep_pending {
        coord.pil_prep_pending = false;
        coord.wifi_radio_init_started = false;
        begin_shared_power_and_pil(coord);
        emit_boot_trace("W-IPC P8: PREP DONE");
        return true;
    }
    if coord.pil_session.is_some() {
        let ch = step_modem_pil_once(coord);
        if coord.pil_session.is_none() {
            emit_boot_trace(coord.snap.modem_boot_action_label);
        }
        return ch;
    }
    if !coord.ipc.smem.valid
        || !matches!(
            coord.modem_runtime,
            ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
        )
    {
        coord.wifi_bringup_active = false;
        return false;
    }
    let already_wlfw_ready = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
    if already_wlfw_ready {
        let mut ch = step_modem_qmi_poll(coord);
        if !coord.snap.wifi_ready || coord.wifi_bringup_active {
            let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED
                .load(core::sync::atomic::Ordering::Acquire);
            let cfg = coord
                .wifi_ctrl
                .as_ref()
                .map_or(IcnssPlatformConfig::empty(), |w| w.cfg);
            ch |= step_wifi_controller_async(coord, icnss_ok, cfg);
        }
        return ch;
    }

    let mut changed = false;
    if coord.modem_runtime != ModemRuntimeState::ModemOnline {
        let smem_bus = Sm7150SmemBus;
        let (st, toc, smp2p) = qcom_ipc::detect_modem_runtime_state(&smem_bus);
        if st != coord.modem_runtime {
            coord.modem_runtime = st;
            coord.ipc.smem = toc;
            coord.ipc.smp2p_wlan_fatal_irq = smp2p.is_wlan_fatal();
            if st == ModemRuntimeState::ModemOnline {
                coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
                coord.snap.modem_boot_action_label = "ONLINE (LATE SMP2P)";
            } else if let ModemRuntimeState::ModemCrashed(_) = st {
                coord.snap.modem_boot_action_label = "MODEM CRASHED";
                coord.wifi_bringup_active = false;
                return true;
            }
            changed = true;
        }
    }

    if advance_ipc_step(coord, 8, 0) {
        changed = true;
    }

    if coord.qrtr.wlfw.stage.is_ready() {
        coord.wlfw_recovery_attempts = 0;
    } else if matches!(coord.qrtr.wlfw.stage, WlfwClientStage::Error(_)) {
        coord.wlfw_recovery_attempts = coord.wlfw_recovery_attempts.saturating_add(1);
        if coord.wlfw_recovery_attempts >= 3 {
            coord.wifi_bringup_active = false;
        }
        changed = true;
    }

    let wlfw_ready_now = coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready();
    if wlfw_ready_now {
        let icnss_ok = crate::drivers::wcn3990_wifi::ICNSS_MMIO_MAPPED
            .load(core::sync::atomic::Ordering::Acquire);
        let cfg = coord
            .wifi_ctrl
            .as_ref()
            .map_or(IcnssPlatformConfig::empty(), |w| w.cfg);
        let _ = step_wifi_controller_async(coord, icnss_ok, cfg);
        changed = true;
    } else if changed {
        let modem_on = coord.modem_runtime == ModemRuntimeState::ModemOnline;
        let smem_ok = coord.ipc.smem.valid;
        let glink_ok = coord.ipc.glink_ipcrtr_open;
        let qrtr_ok = coord.ipc.wlfw_endpoint.online;
        if let Some(wf) = coord.wifi_ctrl.as_mut() {
            wf.set_ipc_progress(modem_on, smem_ok, glink_ok, qrtr_ok);
        }
    }
    changed
}

pub fn init_shared_power_and_ipc(coord: &mut Coordinator) {
    begin_shared_power_and_pil(coord);
    for _ in 0..96 {
        if !coord.wifi_bringup_active
            && (coord.ipc.wlfw_endpoint.online && coord.qrtr.wlfw.stage.is_ready())
        {
            break;
        }
        if !step_wireless_bringup_tick(coord) && coord.pil_session.is_none() {
            delay_ms_with_wdt(10);
        }
    }
}

fn promote_modem_online_if_glink_active(coord: &mut Coordinator) -> bool {
    if coord.modem_runtime == ModemRuntimeState::PendingSubsystemStart
        && (coord.ipc.glink_ipcrtr_open || coord.glink_client.rx_frames > 0)
    {
        coord.modem_runtime = ModemRuntimeState::ModemOnline;
        coord.ipc.stage = ModemWlanStage::ModemOnlineWaitingGlink;
        coord.snap.modem_boot_action_label = "ONLINE (GLINK ACTIVE)";
        return true;
    }
    false
}

fn sync_modem_proc_counters(coord: &Coordinator) {
    let m_code = if coord.qrtr.modem_qmi.sim_slots_present != 0 || coord.qrtr.modem_qmi.nas_ok {
        2
    } else if coord.ipc.glink_ipcrtr_open {
        1
    } else {
        0
    };
    crate::hal::platform::ramoops::PROC_COUNTERS
        .modem_stage_code
        .store(m_code, core::sync::atomic::Ordering::Relaxed);
}

/// Runs up to `max_polls` steps of SMEM GLINK -> QRTR -> SERVREG -> WLFW handshake.
/// Returns `true` if channel/service/stage state changed.
pub fn advance_ipc_step(coord: &mut Coordinator, max_polls: usize, sleep_ms_per_poll: u32) -> bool {
    if !coord.ipc.smem.valid
        || !coord.ipc.smem.modem_partition_found
        || !matches!(
            coord.modem_runtime,
            ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
        )
    {
        return false;
    }
    let prev_open = coord.ipc.glink_ipcrtr_open;
    let prev_wlfw = coord.ipc.wlfw_endpoint.online;
    let prev_stage = coord.qrtr.wlfw.stage;
    let prev_servreg = coord.ipc.servreg_wlan_pd_up;
    let prev_hello = coord.qrtr.hello_received;
    let prev_new_svcs = coord.qrtr.total_new_servers;
    let prev_dms = coord.qrtr.modem_qmi.dms_ok;
    let prev_uim = coord.qrtr.modem_qmi.sim_slots_present;
    let prev_nas = coord.qrtr.modem_qmi.nas_ok;
    let prev_loc = coord.qrtr.modem_qmi.loc_fix;

    let mut smem_bus = Sm7150SmemBus;
    let poff = coord.ipc.smem.modem_part_offset as usize;
    let psize = coord.ipc.smem.modem_part_size as usize;
    if coord.glink_pipe.is_none() {
        if let Ok(pipe) = GlinkSmemPipePair::attach_or_alloc(&mut smem_bus, poff, psize, qcom_ipc::GLINK_DEFAULT_TX_FIFO_LEN) {
            coord.glink_pipe = Some(pipe);
        }
    }
    if let Some(mut pipe) = coord.glink_pipe {
        for _ in 0..max_polls.max(1) {
            let tx_before = coord.glink_client.tx_frames;
            if coord.wlan_bdf_len > 0 {
                let bdf_guard = WLAN_BDF_SCRATCH.lock();
                let bdf_end = coord.wlan_bdf_len.min(bdf_guard.len());
                let _ = coord.qrtr.step_tx_with_bdf(
                    &mut smem_bus,
                    &mut coord.glink_client,
                    &mut pipe,
                    &coord.ipc,
                    Some(&bdf_guard[..bdf_end]),
                );
            } else {
                let _ = coord.qrtr.step_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe, &coord.ipc);
            }
            let _ = coord.qrtr.step_modem_telemetry_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe);
            let mut glink = coord.glink_client.clone();
            let mut qrtr = coord.qrtr.clone();
            let mut ipc = coord.ipc;
            let rx_res = glink.poll_rx(&mut smem_bus, &mut pipe, 16, |payload| {
                let _ = qrtr.ingest_packet(payload, &mut ipc);
            });
            coord.glink_client = glink;
            coord.qrtr = qrtr;
            coord.ipc = ipc;
            coord.ipc.glink_ipcrtr_open = coord.glink_client.is_channel_open();
            let _ = promote_modem_online_if_glink_active(coord);
            if coord.glink_client.tx_frames != tx_before || !coord.ipc.glink_ipcrtr_open {
                let _ = qcom_ipc::ring_apcs_modem_glink_doorbell();
            }
            if matches!(rx_res, Err(qcom_ipc::IpcError::GlinkRemoteRestart) | Err(qcom_ipc::IpcError::InvalidFrame)) {
                let _ = pipe.recover_stale_pipes(&mut smem_bus);
                coord.glink_client.reset_after_remote_restart();
                coord.qrtr.reset_ctrl_sync();
                coord.ipc.glink_ipcrtr_open = false;
                break;
            }
            if coord.qrtr.wlfw.stage.is_ready() || rx_res.is_err() {
                break;
            }
            if sleep_ms_per_poll > 0 {
                delay_ms_with_wdt(sleep_ms_per_poll);
            }
        }
        coord.glink_pipe = Some(pipe);
    }
    sync_modem_proc_counters(coord);
    coord.ipc.glink_ipcrtr_open != prev_open
        || coord.ipc.wlfw_endpoint.online != prev_wlfw
        || coord.qrtr.wlfw.stage != prev_stage
        || coord.ipc.servreg_wlan_pd_up != prev_servreg
        || coord.qrtr.hello_received != prev_hello
        || coord.qrtr.total_new_servers != prev_new_svcs
        || coord.qrtr.modem_qmi.dms_ok != prev_dms
        || coord.qrtr.modem_qmi.sim_slots_present != prev_uim
        || coord.qrtr.modem_qmi.nas_ok != prev_nas
        || coord.qrtr.modem_qmi.loc_fix != prev_loc
}

pub fn step_modem_qmi_poll(coord: &mut Coordinator) -> bool {
    step_modem_qmi_poll_at(coord, 0)
}

pub fn step_modem_qmi_poll_at(coord: &mut Coordinator, now_ms: u64) -> bool {
    let _ = promote_modem_online_if_glink_active(coord);
    if !coord.ipc.smem.valid
        || !coord.ipc.smem.modem_partition_found
        || !matches!(
            coord.modem_runtime,
            ModemRuntimeState::ModemOnline | ModemRuntimeState::PendingSubsystemStart
        )
    {
        crate::hal::platform::ramoops::PROC_COUNTERS
            .modem_stage_code
            .store(0, core::sync::atomic::Ordering::Relaxed);
        return false;
    }
    let mut smem_bus = Sm7150SmemBus;
    let poff = coord.ipc.smem.modem_part_offset as usize;
    let psize = coord.ipc.smem.modem_part_size as usize;
    if coord.glink_pipe.is_none() {
        if let Ok(pipe) = GlinkSmemPipePair::attach_or_alloc(
            &mut smem_bus,
            poff,
            psize,
            qcom_ipc::GLINK_DEFAULT_TX_FIFO_LEN,
        ) {
            coord.glink_pipe = Some(pipe);
        }
    }
    let Some(mut pipe) = coord.glink_pipe else {
        return false;
    };
    let prev_open = coord.ipc.glink_ipcrtr_open;
    let prev_svcs = coord.qrtr.online_service_count();
    let prev_new = coord.qrtr.total_new_servers;
    let prev_dms = coord.qrtr.modem_qmi.dms_ok;
    let prev_loc = coord.qrtr.modem_qmi.loc_fix;
    let prev_reg = coord.qrtr.modem_qmi.nas_reg_state;
    let prev_rssi = coord.qrtr.modem_qmi.nas_rssi_dbm;
    let prev_sim = coord.qrtr.modem_qmi.sim_slots_present;
    let prev_imei = coord.qrtr.modem_qmi.dms_imei_len;

    let tx_before = coord.glink_client.tx_frames;
    if !coord.glink_client.is_channel_open() || !coord.qrtr.hello_sent {
        let _ = coord.glink_client.step_handshake(&mut smem_bus, &mut pipe);
        if coord.glink_client.is_channel_open() {
            let _ = coord.qrtr.step_tx(&mut smem_bus, &mut coord.glink_client, &mut pipe, &coord.ipc);
        }
    }
    let _ = coord
        .qrtr
        .step_modem_telemetry_tx_at(&mut smem_bus, &mut coord.glink_client, &mut pipe, now_ms);
    let mut glink = coord.glink_client.clone();
    let mut qrtr = coord.qrtr.clone();
    let mut ipc = coord.ipc;
    let rx_res = glink.poll_rx(&mut smem_bus, &mut pipe, 16, |payload| {
        let _ = qrtr.ingest_packet(payload, &mut ipc);
    });
    coord.glink_client = glink;
    coord.qrtr = qrtr;
    coord.ipc = ipc;
    coord.ipc.glink_ipcrtr_open = coord.glink_client.is_channel_open();
    let promoted = promote_modem_online_if_glink_active(coord);
    if coord.glink_client.tx_frames != tx_before || !coord.ipc.glink_ipcrtr_open {
        let _ = qcom_ipc::ring_apcs_modem_glink_doorbell();
    }
    if matches!(
        rx_res,
        Err(qcom_ipc::IpcError::GlinkRemoteRestart) | Err(qcom_ipc::IpcError::InvalidFrame)
    ) {
        let _ = pipe.recover_stale_pipes(&mut smem_bus);
        coord.glink_client.reset_after_remote_restart();
        coord.qrtr.reset_ctrl_sync();
        coord.ipc.glink_ipcrtr_open = false;
    }
    coord.glink_pipe = Some(pipe);
    sync_modem_proc_counters(coord);
    promoted
        || coord.ipc.glink_ipcrtr_open != prev_open
        || coord.qrtr.online_service_count() != prev_svcs
        || coord.qrtr.total_new_servers != prev_new
        || coord.qrtr.modem_qmi.dms_ok != prev_dms
        || coord.qrtr.modem_qmi.loc_fix != prev_loc
        || coord.qrtr.modem_qmi.nas_reg_state != prev_reg
        || coord.qrtr.modem_qmi.nas_rssi_dbm != prev_rssi
        || coord.qrtr.modem_qmi.sim_slots_present != prev_sim
        || coord.qrtr.modem_qmi.dms_imei_len != prev_imei
}
