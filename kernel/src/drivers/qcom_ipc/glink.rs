//! GLINK SMEM circular FIFO pipes, native protocol handshake, and QRTR packet framing.

use super::*;

/// Circular SMEM RX/TX descriptor & FIFO pipe pair (`drivers/rpmsg/qcom_glink_smem.c`).
/// SMEM item 478 stores `[tx_tail, tx_head, rx_tail, rx_head]` as 4 little-endian `u32` words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlinkSmemPipePair {
    pub part_off: usize,
    pub part_size: usize,
    pub desc_off: usize,
    pub tx_fifo_off: usize,
    pub tx_fifo_len: usize,
    pub rx_fifo_off: Option<usize>,
    pub rx_fifo_len: usize,
}

impl GlinkSmemPipePair {
    pub fn attach_or_alloc<B: SmemHwBus>(
        bus: &mut B,
        part_off: usize,
        part_size: usize,
        tx_fifo_len: usize,
    ) -> Result<Self, IpcError> {
        let desc = alloc_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_XPRT_DESC, 32)?;
        if desc.size < 16 {
            return Err(IpcError::InvalidSmemHeader);
        }
        let tx = alloc_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_TX_FIFO, tx_fifo_len)?;
        let (rx_fifo_off, rx_fifo_len) =
            match find_private_smem_item(bus, part_off, part_size, SMEM_ITEM_GLINK_RX_FIFO) {
                Ok(span) if span.size >= 64 => (Some(span.offset), span.size),
                _ => (None, 0),
            };
        Ok(Self {
            part_off,
            part_size,
            desc_off: desc.offset,
            tx_fifo_off: tx.offset,
            tx_fifo_len: tx.size,
            rx_fifo_off,
            rx_fifo_len,
        })
    }

    pub fn resolve_rx_fifo<B: SmemHwBus>(&mut self, bus: &B) -> Result<usize, IpcError> {
        if let Some(_) = self.rx_fifo_off {
            return Ok(self.rx_fifo_len);
        }
        let span = find_private_smem_item(bus, self.part_off, self.part_size, SMEM_ITEM_GLINK_RX_FIFO)?;
        if span.size < 64 {
            return Err(IpcError::InvalidSmemHeader);
        }
        self.rx_fifo_off = Some(span.offset);
        self.rx_fifo_len = span.size;
        Ok(span.size)
    }

    pub fn tx_avail<B: SmemHwBus>(&self, bus: &B) -> Result<usize, IpcError> {
        let tail = bus.read_u32(self.desc_off)? as usize;
        let head = bus.read_u32(self.desc_off + 4)? as usize;
        bus.dmb_read();
        if tail >= self.tx_fifo_len || head >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let used = if head >= tail {
            head - tail
        } else {
            self.tx_fifo_len - tail + head
        };
        let reserve = if self.tx_fifo_len > 128 { 16 } else { 1 };
        Ok(self.tx_fifo_len.saturating_sub(reserve).saturating_sub(used))
    }

    pub fn tx_write<B: SmemHwBus>(&mut self, bus: &mut B, data: &[u8]) -> Result<(), IpcError> {
        let aligned = align8(data.len());
        if aligned == 0 || aligned >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        if self.tx_avail(bus)? < aligned {
            return Err(IpcError::GlinkTxRingFull);
        }
        let head = bus.read_u32(self.desc_off + 4)? as usize;
        if head >= self.tx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let first = data.len().min(self.tx_fifo_len - head);
        bus.write_bytes(self.tx_fifo_off + head, &data[..first])?;
        if first < data.len() {
            bus.write_bytes(self.tx_fifo_off, &data[first..])?;
        }
        let pad = aligned - data.len();
        if pad > 0 {
            let zeros = [0u8; 8];
            let pad_pos = (head + data.len()) % self.tx_fifo_len;
            let pfirst = pad.min(self.tx_fifo_len - pad_pos);
            bus.write_bytes(self.tx_fifo_off + pad_pos, &zeros[..pfirst])?;
            if pfirst < pad {
                bus.write_bytes(self.tx_fifo_off, &zeros[..pad - pfirst])?;
            }
        }
        let new_head = (head + aligned) % self.tx_fifo_len;
        bus.dmb_write();
        bus.write_u32(self.desc_off + 4, new_head as u32)?;
        bus.dmb_write();
        bus.ring_glink_doorbell()
    }

    pub fn rx_avail<B: SmemHwBus>(&mut self, bus: &B) -> Result<usize, IpcError> {
        let len = match self.resolve_rx_fifo(bus) {
            Ok(l) => l,
            Err(IpcError::ItemNotFound) => return Ok(0),
            Err(e) => return Err(e),
        };
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= len || head >= len {
            return Err(IpcError::InvalidFrame);
        }
        if head >= tail {
            Ok(head - tail)
        } else {
            Ok(len - tail + head)
        }
    }

    pub fn rx_peek<B: SmemHwBus>(&self, bus: &B, offset: usize, dst: &mut [u8]) -> Result<(), IpcError> {
        let rx_base = self.rx_fifo_off.ok_or(IpcError::ItemNotFound)?;
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= self.rx_fifo_len || head >= self.rx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let avail = if head >= tail {
            head - tail
        } else {
            self.rx_fifo_len - tail + head
        };
        if offset.checked_add(dst.len()).map_or(true, |need| need > avail) {
            return Err(IpcError::WouldBlock);
        }
        let start = (tail + offset) % self.rx_fifo_len;
        let first = dst.len().min(self.rx_fifo_len - start);
        bus.read_bytes(rx_base + start, &mut dst[..first])?;
        if first < dst.len() {
            bus.read_bytes(rx_base, &mut dst[first..])?;
        }
        Ok(())
    }

    pub fn rx_advance<B: SmemHwBus>(&mut self, bus: &mut B, count: usize) -> Result<(), IpcError> {
        let _rx_base = self.rx_fifo_off.ok_or(IpcError::ItemNotFound)?;
        let aligned = align8(count);
        let tail = bus.read_u32(self.desc_off + 8)? as usize;
        let head = bus.read_u32(self.desc_off + 12)? as usize;
        bus.dmb_read();
        if tail >= self.rx_fifo_len || head >= self.rx_fifo_len {
            return Err(IpcError::InvalidFrame);
        }
        let avail = if head >= tail {
            head - tail
        } else {
            self.rx_fifo_len - tail + head
        };
        if aligned > avail {
            return Err(IpcError::InvalidFrame);
        }
        let new_tail = (tail + aligned) % self.rx_fifo_len;
        bus.dmb_write();
        bus.write_u32(self.desc_off + 8, new_tail as u32)?;
        bus.dmb_write();
        let _ = bus.ring_glink_doorbell();
        Ok(())
    }

    /// Resets stale APPS TX ring indices (`tx_tail=0, tx_head=0`) under TCSR hwlock after SSR/restart
    /// and clears cached RX FIFO attachment so the restarted subsystem can reallocate cleanly.
    pub fn recover_stale_pipes<B: SmemHwBus>(&mut self, bus: &mut B) -> Result<(), IpcError> {
        bus.acquire_hwlock()?;
        bus.dmb_write();
        let w1 = bus.write_u32(self.desc_off, 0);
        let w2 = bus.write_u32(self.desc_off + 4, 0);
        bus.dmb_write();
        bus.release_hwlock();
        w1?;
        w2?;
        self.rx_fifo_off = None;
        self.rx_fifo_len = 0;
        let _ = bus.ring_glink_doorbell();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlinkIntent {
    pub active: bool,
    pub cid: u16,
    pub id: u32,
    pub size: u32,
}

impl GlinkIntent {
    pub const fn empty() -> Self {
        Self {
            active: false,
            cid: 0,
            id: 0,
            size: 0,
        }
    }
}

/// GLINK native protocol client managing `"IPCRTR"` control & QRTR data channel over SMEM pipes.
#[derive(Debug, Clone)]
pub struct GlinkNativeClient {
    pub version_negotiated: bool,
    pub version_sent: bool,
    pub local_open: bool,
    pub local_open_ack: bool,
    pub remote_open: bool,
    pub remote_closed: bool,
    pub lcid: u16,
    pub rcid: u16,
    pub intents_advertised: bool,
    pub remote_signals: u32,
    pub handshake_ticks: u32,
    pub ssr_reset_count: u32,
    pub remote_intents: [GlinkIntent; 16],
    pub local_intents: [GlinkIntent; GLINK_RX_INTENT_COUNT],
    pub next_local_iid: u32,
    pub intent_req_pending: bool,
    pub rx_intent_reqs_handled: u32,
    pub rx_assembly: [u8; GLINK_MAX_FRAME_BYTES],
    pub rx_assembly_len: usize,
    pub rx_assembly_expected: usize,
    pub rx_active_iid: u32,
    pub tx_frames: u32,
    pub rx_frames: u32,
}

impl GlinkNativeClient {
    pub const fn new() -> Self {
        Self {
            version_negotiated: false,
            version_sent: false,
            local_open: false,
            local_open_ack: false,
            remote_open: false,
            remote_closed: false,
            lcid: 1,
            rcid: 0,
            intents_advertised: false,
            remote_signals: 0,
            handshake_ticks: 0,
            ssr_reset_count: 0,
            remote_intents: [GlinkIntent::empty(); 16],
            local_intents: [GlinkIntent::empty(); GLINK_RX_INTENT_COUNT],
            next_local_iid: (GLINK_RX_INTENT_COUNT + 1) as u32,
            intent_req_pending: false,
            rx_intent_reqs_handled: 0,
            rx_assembly: [0u8; GLINK_MAX_FRAME_BYTES],
            rx_assembly_len: 0,
            rx_assembly_expected: 0,
            rx_active_iid: 0,
            tx_frames: 0,
            rx_frames: 0,
        }
    }

    pub const fn is_channel_open(&self) -> bool {
        self.version_negotiated && self.local_open_ack && self.remote_open && !self.remote_closed
    }

    /// Resets channel state after remote subsystem restart (GLINK SSR/CLOSE) so handshake can restart cleanly.
    pub fn reset_after_remote_restart(&mut self) {
        self.version_negotiated = false;
        self.version_sent = false;
        self.local_open = false;
        self.local_open_ack = false;
        self.remote_open = false;
        self.remote_closed = true;
        self.rcid = 0;
        self.intents_advertised = false;
        self.remote_signals = 0;
        self.handshake_ticks = 0;
        self.remote_intents = [GlinkIntent::empty(); 16];
        self.local_intents = [GlinkIntent::empty(); GLINK_RX_INTENT_COUNT];
        self.next_local_iid = (GLINK_RX_INTENT_COUNT + 1) as u32;
        self.intent_req_pending = false;
        self.rx_assembly_len = 0;
        self.rx_assembly_expected = 0;
        self.rx_active_iid = 0;
        self.ssr_reset_count = self.ssr_reset_count.wrapping_add(1);
    }

    pub fn send_signals<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        signals: u32,
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        let mut msg = [0u8; 8];
        msg[0..2].copy_from_slice(&GLINK_CMD_SIGNALS.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&signals.to_le_bytes());
        pipe.tx_write(bus, &msg)
    }

    pub fn send_version<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        let mut msg = [0u8; 8];
        msg[0..2].copy_from_slice(&GLINK_CMD_VERSION.to_le_bytes());
        msg[2..4].copy_from_slice(&GLINK_PROTO_VERSION.to_le_bytes());
        msg[4..8].copy_from_slice(&0u32.to_le_bytes());
        pipe.tx_write(bus, &msg)?;
        self.version_sent = true;
        Ok(())
    }

    pub fn open_ipcrtr<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        let name = b"IPCRTR\0";
        let mut msg = [0u8; 16];
        msg[0..2].copy_from_slice(&GLINK_CMD_OPEN.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&(name.len() as u32).to_le_bytes());
        msg[8..8 + name.len()].copy_from_slice(name);
        pipe.tx_write(bus, &msg)?;
        self.local_open = true;
        self.remote_closed = false;
        Ok(())
    }

    pub fn advertise_rx_intents<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        let mut buf = [0u8; 8 + GLINK_RX_INTENT_COUNT * 8];
        buf[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        buf[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        buf[4..8].copy_from_slice(&(GLINK_RX_INTENT_COUNT as u32).to_le_bytes());
        for (i, slot) in self.local_intents.iter_mut().enumerate() {
            let iid = (i + 1) as u32;
            *slot = GlinkIntent {
                active: true,
                cid: self.lcid,
                id: iid,
                size: GLINK_MAX_FRAME_BYTES as u32,
            };
            let off = 8 + i * 8;
            buf[off..off + 4].copy_from_slice(&(GLINK_MAX_FRAME_BYTES as u32).to_le_bytes());
            buf[off + 4..off + 8].copy_from_slice(&iid.to_le_bytes());
        }
        pipe.tx_write(bus, &buf)?;
        self.intents_advertised = true;
        Ok(())
    }

    pub fn step_handshake<B: SmemHwBus>(&mut self, bus: &mut B, pipe: &mut GlinkSmemPipePair) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            self.handshake_ticks = self.handshake_ticks.saturating_add(1);
        }
        if !self.version_sent {
            self.send_version(bus, pipe)?;
        }
        if self.version_negotiated && !self.local_open {
            self.open_ipcrtr(bus, pipe)?;
        }
        if self.is_channel_open() && !self.intents_advertised {
            self.advertise_rx_intents(bus, pipe)?;
        }
        Ok(())
    }

    pub(super) fn take_remote_intent(&mut self, needed: usize) -> Option<(u32, usize)> {
        // Prefer an active intent matching `"IPCRTR"` (`cid == rcid` or legacy `cid == 0`) with `size >= needed`.
        let mut exact_idx = None;
        let mut best_idx = None;
        let mut best_sz = 0usize;
        for (i, slot) in self.remote_intents.iter().enumerate() {
            if slot.active && slot.size > 0 && (!self.remote_open || slot.cid == 0 || slot.cid == self.rcid) {
                let sz = slot.size as usize;
                if sz >= needed && exact_idx.is_none() {
                    exact_idx = Some(i);
                }
                if sz > best_sz {
                    best_sz = sz;
                    best_idx = Some(i);
                }
            }
        }
        let idx = exact_idx.or(best_idx)?;
        let slot = &mut self.remote_intents[idx];
        slot.active = false;
        Some((slot.id, slot.size as usize))
    }

    /// Respond to a remote `GLINK_CMD_RX_INTENT_REQ` with a freshly allocated `GLINK_CMD_RX_INTENT`
    /// of at least `req_size` bytes plus the required `GLINK_CMD_RX_INTENT_REQ_ACK (granted=1)`.
    pub fn respond_rx_intent_req<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        remote_cid: u16,
        req_size: u32,
    ) -> Result<(), IpcError> {
        let size = req_size.clamp(4096, GLINK_MAX_FRAME_BYTES as u32);
        let iid = self.next_local_iid.max((GLINK_RX_INTENT_COUNT + 1) as u32);
        self.next_local_iid = iid.saturating_add(1);
        if let Some(slot) = self.local_intents.iter_mut().find(|s| !s.active) {
            *slot = GlinkIntent { active: true, cid: self.lcid, id: iid, size };
        }
        let mut msg = [0u8; 16];
        msg[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT.to_le_bytes());
        msg[2..4].copy_from_slice(&self.lcid.to_le_bytes());
        msg[4..8].copy_from_slice(&1u32.to_le_bytes());
        msg[8..12].copy_from_slice(&size.to_le_bytes());
        msg[12..16].copy_from_slice(&iid.to_le_bytes());
        pipe.tx_write(bus, &msg)?;

        let mut ack = [0u8; 8];
        ack[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT_REQ_ACK.to_le_bytes());
        ack[2..4].copy_from_slice(&remote_cid.to_le_bytes());
        ack[4..8].copy_from_slice(&1u32.to_le_bytes());
        pipe.tx_write(bus, &ack)?;
        self.rx_intent_reqs_handled = self.rx_intent_reqs_handled.saturating_add(1);
        Ok(())
    }

    /// Sends a payload over `"IPCRTR"` using a remote TX intent (`GLINK_CMD_TX_DATA` + `GLINK_CMD_TX_DATA_CONT`
    /// fragmentation if the intent capacity is smaller than `payload.len()`).
    pub fn send_data<B: SmemHwBus>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        payload: &[u8],
    ) -> Result<(), IpcError> {
        if !self.is_channel_open() {
            return Err(IpcError::GlinkNotOpen);
        }
        if payload.is_empty() || payload.len() > GLINK_MAX_FRAME_BYTES {
            return Err(IpcError::InvalidFrame);
        }
        let Some((riid, intent_cap)) = self.take_remote_intent(payload.len()) else {
            if !self.intent_req_pending {
                let mut req = [0u8; 8];
                req[0..2].copy_from_slice(&GLINK_CMD_RX_INTENT_REQ.to_le_bytes());
                req[2..4].copy_from_slice(&self.lcid.to_le_bytes());
                req[4..8].copy_from_slice(&(payload.len().max(2048) as u32).to_le_bytes());
                let _ = pipe.tx_write(bus, &req);
                self.intent_req_pending = true;
            }
            return Err(IpcError::WouldBlock);
        };
        self.intent_req_pending = false;
        let mut sent = 0usize;
        let mut is_first = true;
        while sent < payload.len() {
            let chunk_cap = intent_cap.clamp(64, GLINK_MAX_FRAME_BYTES);
            let chunk = (payload.len() - sent).min(chunk_cap);
            let left = payload.len() - sent - chunk;
            let cmd = if is_first { GLINK_CMD_TX_DATA } else { GLINK_CMD_TX_DATA_CONT };
            let mut frame = [0u8; 16 + GLINK_MAX_FRAME_BYTES];
            frame[0..2].copy_from_slice(&cmd.to_le_bytes());
            frame[2..4].copy_from_slice(&self.lcid.to_le_bytes());
            frame[4..8].copy_from_slice(&riid.to_le_bytes());
            frame[8..12].copy_from_slice(&(chunk as u32).to_le_bytes());
            frame[12..16].copy_from_slice(&(left as u32).to_le_bytes());
            frame[16..16 + chunk].copy_from_slice(&payload[sent..sent + chunk]);
            pipe.tx_write(bus, &frame[..16 + chunk])?;
            sent += chunk;
            is_first = false;
        }
        self.tx_frames = self.tx_frames.wrapping_add(1);
        Ok(())
    }

    /// Polls up to `max_frames` incoming GLINK packets, advancing RX ring and delivering complete
    /// `"IPCRTR"` data payloads to `on_payload`. Sends `VERSION_ACK`, `OPEN_ACK`, `CLOSE_ACK`, and `RX_DONE`.
    pub fn poll_rx<B, F>(
        &mut self,
        bus: &mut B,
        pipe: &mut GlinkSmemPipePair,
        max_frames: usize,
        mut on_payload: F,
    ) -> Result<usize, IpcError>
    where
        B: SmemHwBus,
        F: FnMut(&[u8]),
    {
        let mut processed = 0usize;
        for _ in 0..max_frames {
            let avail = pipe.rx_avail(bus)?;
            if avail < 8 {
                break;
            }
            let mut hdr = [0u8; 8];
            pipe.rx_peek(bus, 0, &mut hdr)?;
            let cmd = le16(&hdr, 0);
            let param1 = le16(&hdr, 2);
            let param2 = le32(&hdr, 4);

            match cmd {
                GLINK_CMD_VERSION => {
                    pipe.rx_advance(bus, 8)?;
                    if param1 == 0 {
                        return Err(IpcError::GlinkVersionMismatch);
                    }
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_VERSION_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.min(GLINK_PROTO_VERSION).to_le_bytes());
                    ack[4..8].copy_from_slice(&0u32.to_le_bytes());
                    pipe.tx_write(bus, &ack)?;
                    self.version_negotiated = true;
                }
                GLINK_CMD_VERSION_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    if param1 < 1 || param1 > GLINK_PROTO_VERSION {
                        return Err(IpcError::GlinkVersionMismatch);
                    }
                    self.version_negotiated = true;
                }
                GLINK_CMD_OPEN => {
                    let name_len = param2 as usize;
                    if param1 == 0 || name_len == 0 || name_len > 64 {
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 8 + align8(name_len);
                    if avail < frame_len {
                        break;
                    }
                    let mut name_buf = [0u8; 64];
                    pipe.rx_peek(bus, 8, &mut name_buf[..name_len])?;
                    pipe.rx_advance(bus, frame_len)?;
                    let trimmed = name_buf[..name_len].split(|&b| b == 0).next().unwrap_or(&[]);
                    let is_ipcrtr = trimmed == b"IPCRTR";
                    if is_ipcrtr {
                        self.rcid = param1;
                        self.remote_open = true;
                        self.remote_closed = false;
                        let mut ack = [0u8; 8];
                        ack[0..2].copy_from_slice(&GLINK_CMD_OPEN_ACK.to_le_bytes());
                        ack[2..4].copy_from_slice(&self.rcid.to_le_bytes());
                        pipe.tx_write(bus, &ack)?;
                    }
                }
                GLINK_CMD_OPEN_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    if !self.local_open || param1 != self.lcid {
                        return Err(IpcError::InvalidFrame);
                    }
                    self.local_open_ack = true;
                }
                GLINK_CMD_CLOSE => {
                    pipe.rx_advance(bus, 8)?;
                    let mut ack = [0u8; 8];
                    ack[0..2].copy_from_slice(&GLINK_CMD_CLOSE_ACK.to_le_bytes());
                    ack[2..4].copy_from_slice(&param1.to_le_bytes());
                    let _ = pipe.tx_write(bus, &ack);
                    if param1 == self.rcid && self.remote_open {
                        self.reset_after_remote_restart();
                        return Err(IpcError::GlinkRemoteRestart);
                    }
                }
                GLINK_CMD_CLOSE_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    self.local_open = false;
                    self.local_open_ack = false;
                }
                GLINK_CMD_RX_INTENT => {
                    let raw_count = (param2 as usize).min(256);
                    let frame_len = 8 + raw_count * 8;
                    if avail < frame_len {
                        break;
                    }
                    let mut entry = [0u8; 8];
                    let accept_channel = !self.remote_open || param1 == self.rcid;
                    for i in 0..raw_count {
                        pipe.rx_peek(bus, 8 + i * 8, &mut entry)?;
                        if !accept_channel {
                            continue;
                        }
                        let size = le32(&entry, 0);
                        let iid = le32(&entry, 4);
                        if size > 0 && iid != 0 {
                            if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == iid && s.cid == param1) {
                                slot.active = true;
                                slot.size = size;
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active && s.id == 0) {
                                *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                                *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                            } else if self.remote_open && param1 == self.rcid {
                                // Evict stale pre-open intent from another GLINK channel so IPCRTR never starves.
                                if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.cid != self.rcid) {
                                    *slot = GlinkIntent { active: true, cid: param1, id: iid, size };
                                }
                            }
                        }
                    }
                    pipe.rx_advance(bus, frame_len)?;
                }
                GLINK_CMD_RX_DONE | GLINK_CMD_RX_DONE_W_REUSE => {
                    pipe.rx_advance(bus, 8)?;
                    if param2 != 0 && (!self.remote_open || param1 == self.rcid) {
                        if cmd == GLINK_CMD_RX_DONE_W_REUSE {
                            if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == param2 && (s.cid == 0 || s.cid == param1)) {
                                slot.active = true;
                                slot.cid = param1;
                                if slot.size == 0 {
                                    slot.size = GLINK_MAX_FRAME_BYTES as u32;
                                }
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active && s.id == 0) {
                                *slot = GlinkIntent {
                                    active: true,
                                    cid: param1,
                                    id: param2,
                                    size: GLINK_MAX_FRAME_BYTES as u32,
                                };
                            } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| !s.active) {
                                *slot = GlinkIntent {
                                    active: true,
                                    cid: param1,
                                    id: param2,
                                    size: GLINK_MAX_FRAME_BYTES as u32,
                                };
                            }
                        } else if let Some(slot) = self.remote_intents.iter_mut().find(|s| s.id == param2 && (s.cid == 0 || s.cid == param1)) {
                            *slot = GlinkIntent::empty();
                        }
                    }
                }
                GLINK_CMD_RX_INTENT_REQ => {
                    pipe.rx_advance(bus, 8)?;
                    if self.remote_open && param1 == self.rcid {
                        let _ = self.respond_rx_intent_req(bus, pipe, param1, param2);
                    }
                }
                GLINK_CMD_RX_INTENT_REQ_ACK => {
                    pipe.rx_advance(bus, 8)?;
                    self.intent_req_pending = false;
                }
                GLINK_CMD_TX_DATA | GLINK_CMD_TX_DATA_CONT | 10 | 16 => {
                    if avail < 16 {
                        break;
                    }
                    let mut dhdr = [0u8; 8];
                    pipe.rx_peek(bus, 8, &mut dhdr)?;
                    let chunk_size = le32(&dhdr, 0) as usize;
                    let left_size = le32(&dhdr, 4) as usize;
                    let total_need = chunk_size.checked_add(left_size);
                    if chunk_size == 0 {
                        let _ = pipe.rx_advance(bus, 16);
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        return Err(IpcError::InvalidFrame);
                    }
                    let frame_len = 16 + align8(chunk_size);
                    if chunk_size > GLINK_MAX_FRAME_BYTES || total_need.map_or(true, |t| t > GLINK_MAX_FRAME_BYTES) {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        if avail >= frame_len {
                            pipe.rx_advance(bus, frame_len)?;
                        }
                        return Err(IpcError::InvalidFrame);
                    }
                    if avail < frame_len {
                        break;
                    }
                    if cmd == 10 || cmd == 16 || !self.is_channel_open() || (self.remote_open && self.rcid != 0 && param1 != self.rcid) {
                        pipe.rx_advance(bus, frame_len)?;
                        processed += 1;
                        continue;
                    }
                    if cmd == GLINK_CMD_TX_DATA {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = chunk_size + left_size;
                        self.rx_active_iid = param2;
                    } else {
                        if self.rx_assembly_expected == 0
                            || param2 != self.rx_active_iid
                            || self.rx_assembly_len + chunk_size + left_size != self.rx_assembly_expected
                        {
                            self.rx_assembly_len = 0;
                            self.rx_assembly_expected = 0;
                            pipe.rx_advance(bus, frame_len)?;
                            return Err(IpcError::InvalidFrame);
                        }
                    }
                    if self.rx_assembly_len + chunk_size > self.rx_assembly.len() {
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        pipe.rx_advance(bus, frame_len)?;
                        return Err(IpcError::InvalidFrame);
                    }
                    pipe.rx_peek(
                        bus,
                        16,
                        &mut self.rx_assembly[self.rx_assembly_len..self.rx_assembly_len + chunk_size],
                    )?;
                    pipe.rx_advance(bus, frame_len)?;
                    self.rx_assembly_len += chunk_size;
                    if left_size == 0 {
                        let done_len = self.rx_assembly_len;
                        let iid = self.rx_active_iid;
                        self.rx_assembly_len = 0;
                        self.rx_assembly_expected = 0;
                        self.rx_frames = self.rx_frames.wrapping_add(1);
                        on_payload(&self.rx_assembly[..done_len]);
                        let mut done = [0u8; 8];
                        done[0..2].copy_from_slice(&GLINK_CMD_RX_DONE_W_REUSE.to_le_bytes());
                        done[2..4].copy_from_slice(&self.lcid.to_le_bytes());
                        done[4..8].copy_from_slice(&iid.to_le_bytes());
                        let _ = pipe.tx_write(bus, &done);
                    }
                }
                GLINK_CMD_READ_NOTIF => {
                    pipe.rx_advance(bus, 8)?;
                }
                GLINK_CMD_SIGNALS => {
                    pipe.rx_advance(bus, 8)?;
                    if !self.remote_open || param1 == self.rcid {
                        self.remote_signals = param2;
                    }
                }
                _ => {
                    pipe.rx_advance(bus, 8)?;
                    return Err(IpcError::InvalidFrame);
                }
            }
            processed += 1;
        }
        Ok(processed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrtrPacketHeader {
    pub version: u8,
    pub pkt_type: u8,
    pub src_node: u32,
    pub src_port: u32,
    pub size: u32,
    pub dst_node: u32,
    pub dst_port: u32,
}

impl QrtrPacketHeader {
    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        if out.len() < 32 {
            return None;
        }
        out[0..4].copy_from_slice(&(QRTR_PROTO_VER_1).to_le_bytes());
        out[4..8].copy_from_slice(&(self.pkt_type as u32).to_le_bytes());
        out[8..12].copy_from_slice(&self.src_node.to_le_bytes());
        out[12..16].copy_from_slice(&self.src_port.to_le_bytes());
        out[16..20].copy_from_slice(&0u32.to_le_bytes()); // confirm_rx=0
        out[20..24].copy_from_slice(&self.size.to_le_bytes());
        out[24..28].copy_from_slice(&self.dst_node.to_le_bytes());
        out[28..32].copy_from_slice(&self.dst_port.to_le_bytes());
        Some(32)
    }

    pub fn decode(raw: &[u8]) -> Option<Self> {
        if raw.len() < 32 {
            return None;
        }
        let ver = le32(raw, 0);
        let pkt_type = le32(raw, 4);
        if ver != QRTR_PROTO_VER_1 || pkt_type == 0 || pkt_type > QRTR_TYPE_RESUME_TX {
            return None;
        }
        let hdr = Self {
            version: ver as u8,
            pkt_type: pkt_type as u8,
            src_node: le32(raw, 8),
            src_port: le32(raw, 12),
            size: le32(raw, 20),
            dst_node: le32(raw, 24),
            dst_port: le32(raw, 28),
        };
        if hdr.pkt_type as u32 == QRTR_TYPE_DATA && (hdr.src_port == 0 || hdr.dst_port == 0) {
            return None;
        }
        Some(hdr)
    }

    pub fn decode_checked(raw: &[u8]) -> Result<Self, IpcError> {
        let hdr = Self::decode(raw).ok_or(IpcError::QrtrMalformedPacket)?;
        let need = 32usize.checked_add(hdr.size as usize).ok_or(IpcError::QrtrMalformedPacket)?;
        if need > raw.len() || (hdr.size as usize) > GLINK_MAX_FRAME_BYTES {
            return Err(IpcError::QrtrMalformedPacket);
        }
        Ok(hdr)
    }

    pub fn packet_has_confirm_rx(raw: &[u8]) -> bool {
        raw.len() >= 20 && le32(raw, 16) != 0
    }
}

/// Encodes a 16-byte GLINK header/payload helper (compat export).
pub fn encode_glink_cmd(cmd: u16, param1: u16, param2: u32, param3: u64, out: &mut [u8]) -> Option<usize> {
    if out.len() < 16 {
        return None;
    }
    out[0..2].copy_from_slice(&cmd.to_le_bytes());
    out[2..4].copy_from_slice(&param1.to_le_bytes());
    out[4..8].copy_from_slice(&param2.to_le_bytes());
    out[8..16].copy_from_slice(&param3.to_le_bytes());
    Some(16)
}
