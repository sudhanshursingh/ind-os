//! Bluetooth Object Push Profile (OPP) Protocol Stack (`BT-01`)
//!
//! Pure `no_std`, `#![forbid(unsafe_code)]`, zero-heap bounded implementation of:
//! - HCI ACL L2CAP segmentation/reassembly & L2CAP Signaling (`CID 0x0001`, SDP `PSM 0x0001`, RFCOMM `PSM 0x0003`)
//! - SDP Service Record Advertisement & Client Discovery for OPP (`0x1105`) with FTP (`0x1106`) fallback
//! - RFCOMM Multiplexer & DLC (`SABM`, `UA`, `DM`, `DISC`, `UIH`, `PN`, `MSC`, ETSI TS 07.10 FCS CRC-8)
//! - OBEX Session & Streaming Chunked Object Push (`CONNECT`, `PUT`, `PUT Final`, `ABORT`, `DISCONNECT`)

#![forbid(unsafe_code)]
#![allow(dead_code)]

pub const HCI_ACL_PB_FIRST_FLUSHABLE: u8 = 0x02;
pub const HCI_ACL_PB_CONTINUING: u8 = 0x01;
pub const HCI_ACL_MAX_FRAG_BYTES: usize = 251;

pub const L2CAP_CID_SIGNALING: u16 = 0x0001;
pub const L2CAP_LOCAL_CID_SDP: u16 = 0x0041;
pub const L2CAP_LOCAL_CID_RFCOMM: u16 = 0x0042;
pub const L2CAP_DEFAULT_MTU: u16 = 672;
pub const L2CAP_MAX_PDU: usize = 1088;

pub const L2CAP_PSM_SDP: u16 = 0x0001;
pub const L2CAP_PSM_RFCOMM: u16 = 0x0003;

pub const L2CAP_OP_CMD_REJECT: u8 = 0x01;
pub const L2CAP_OP_CONN_REQ: u8 = 0x02;
pub const L2CAP_OP_CONN_RSP: u8 = 0x03;
pub const L2CAP_OP_CONF_REQ: u8 = 0x04;
pub const L2CAP_OP_CONF_RSP: u8 = 0x05;
pub const L2CAP_OP_DISCONN_REQ: u8 = 0x06;
pub const L2CAP_OP_DISCONN_RSP: u8 = 0x07;
pub const L2CAP_OP_INFO_REQ: u8 = 0x0A;
pub const L2CAP_OP_INFO_RSP: u8 = 0x0B;

pub const SDP_PDU_ERROR_RSP: u8 = 0x01;
pub const SDP_PDU_SEARCH_REQ: u8 = 0x02;
pub const SDP_PDU_SEARCH_RSP: u8 = 0x03;
pub const SDP_PDU_SEARCH_ATTR_REQ: u8 = 0x06;
pub const SDP_PDU_SEARCH_ATTR_RSP: u8 = 0x07;

pub const UUID_L2CAP: u16 = 0x0100;
pub const UUID_RFCOMM: u16 = 0x0003;
pub const UUID_OBEX: u16 = 0x0008;
pub const UUID_OBEX_OPP: u16 = 0x1105;
pub const UUID_OBEX_FTP: u16 = 0x1106;
pub const INDOS_OPP_RFCOMM_CHANNEL: u8 = 12;

pub const RFCOMM_FRAME_SABM: u8 = 0x2F;
pub const RFCOMM_FRAME_UA: u8 = 0x63;
pub const RFCOMM_FRAME_DM: u8 = 0x0F;
pub const RFCOMM_FRAME_DISC: u8 = 0x43;
pub const RFCOMM_FRAME_UIH: u8 = 0xEF;
pub const RFCOMM_PF_BIT: u8 = 0x10;
pub const RFCOMM_MCC_PN: u8 = 0x80;
pub const RFCOMM_MCC_MSC: u8 = 0xE0;

pub const OBEX_VERSION_1_0: u8 = 0x10;
pub const OBEX_MAX_LOCAL_PKT: u16 = 1024;
pub const OBEX_BODY_CHUNK_CAP: usize = 480;

pub const OBEX_OP_CONNECT: u8 = 0x80;
pub const OBEX_OP_DISCONNECT: u8 = 0x81;
pub const OBEX_OP_PUT: u8 = 0x02;
pub const OBEX_OP_PUT_FINAL: u8 = 0x82;
pub const OBEX_OP_ABORT: u8 = 0xFF;

pub const OBEX_RSP_CONTINUE: u8 = 0x90;
pub const OBEX_RSP_OK: u8 = 0xA0;
pub const OBEX_RSP_BAD_REQUEST: u8 = 0xC0;
pub const OBEX_RSP_FORBIDDEN: u8 = 0xC3;
pub const OBEX_RSP_NOT_FOUND: u8 = 0xC4;
pub const OBEX_RSP_UNSUPPORTED_MEDIA: u8 = 0xCF;
pub const OBEX_RSP_INTERNAL_ERR: u8 = 0xD0;
pub const OBEX_RSP_SERVICE_UNAVAIL: u8 = 0xD3;
pub const OBEX_RSP_INSUFFICIENT_STORAGE: u8 = 0xE0;

pub const OBEX_HDR_NAME: u8 = 0x01;
pub const OBEX_HDR_TYPE: u8 = 0x42;
pub const OBEX_HDR_BODY: u8 = 0x48;
pub const OBEX_HDR_END_OF_BODY: u8 = 0x49;
pub const OBEX_HDR_LENGTH: u8 = 0xC3;

pub const BT_OP_STEP_TIMEOUT_MS: u64 = 8_000;
pub const MAX_TRANSFER_QUEUE: usize = 6;
pub const MAX_FILENAME_BYTES: usize = 24;
pub const MAX_MIME_BYTES: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtTransferProfile {
    Opp,
    Ftp,
}

impl BtTransferProfile {
    pub const fn uuid(self) -> u16 {
        match self {
            Self::Opp => UUID_OBEX_OPP,
            Self::Ftp => UUID_OBEX_FTP,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Opp => "OBEX Object Push (OPP)",
            Self::Ftp => "OBEX File Transfer (FTP)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtProtocolError {
    BufferTooSmall,
    MalformedFrame,
    InvalidFcs,
    L2capRejected(u16),
    UnsupportedProfile,
    RfcommDisconnected,
    InvalidObexResponse(u8),
    PeerDeclined,
    InsufficientStorage,
    UnsupportedFormat,
    CancelledByUser,
    LinkLost,
    TimedOut,
    NotReady,
}

impl BtProtocolError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::BufferTooSmall => "Transfer packet buffer full",
            Self::MalformedFrame => "Invalid Bluetooth transfer frame",
            Self::InvalidFcs => "RFCOMM checksum mismatch",
            Self::L2capRejected(_) => "Peer rejected L2CAP channel",
            Self::UnsupportedProfile => "Remote device does not support file transfer",
            Self::RfcommDisconnected => "Peer closed RFCOMM session",
            Self::InvalidObexResponse(_) => "Unexpected response from remote device",
            Self::PeerDeclined => "Remote device declined incoming file",
            Self::InsufficientStorage => "Not enough IndFS storage space",
            Self::UnsupportedFormat => "File format not permitted for transfer",
            Self::CancelledByUser => "Transfer cancelled",
            Self::LinkLost => "Bluetooth connection lost",
            Self::TimedOut => "Bluetooth file transfer timed out",
            Self::NotReady => "Bluetooth transfer engine busy",
        }
    }
}

/// Computes Bluetooth RFCOMM 8-bit FCS (ETSI TS 07.10 polynomial `x^8 + x^2 + x + 1`, reversed `0xE0`).
pub fn rfcomm_fcs(bytes: &[u8]) -> u8 {
    let mut fcs: u8 = 0xFF;
    for &b in bytes {
        fcs ^= b;
        for _ in 0..8 {
            if (fcs & 0x01) != 0 {
                fcs = (fcs >> 1) ^ 0xE0;
            } else {
                fcs >>= 1;
            }
        }
    }
    0xFF - fcs
}

/// Wraps an L2CAP payload (`cid`, `payload`) in standard 4-byte L2CAP header (`len_le16`, `cid_le16`, `payload`).
pub fn l2cap_encode_pdu(cid: u16, payload: &[u8], out: &mut [u8]) -> Result<usize, BtProtocolError> {
    let total = 4 + payload.len();
    if out.len() < total || payload.len() > u16::MAX as usize {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0..2].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    out[2..4].copy_from_slice(&cid.to_le_bytes());
    out[4..total].copy_from_slice(payload);
    Ok(total)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct L2capPdu<'a> {
    pub cid: u16,
    pub payload: &'a [u8],
}

pub fn l2cap_decode_pdu(pdu: &[u8]) -> Result<L2capPdu<'_>, BtProtocolError> {
    if pdu.len() < 4 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let len = u16::from_le_bytes([pdu[0], pdu[1]]) as usize;
    let cid = u16::from_le_bytes([pdu[2], pdu[3]]);
    if 4 + len > pdu.len() {
        return Err(BtProtocolError::MalformedFrame);
    }
    Ok(L2capPdu {
        cid,
        payload: &pdu[4..4 + len],
    })
}

pub fn l2cap_encode_sig_cmd(
    code: u8,
    id: u8,
    params: &[u8],
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let sig_len = 4 + params.len();
    if out.len() < 4 + sig_len || params.len() > u16::MAX as usize {
        return Err(BtProtocolError::BufferTooSmall);
    }
    let mut sig = [0u8; 64];
    if sig_len > sig.len() {
        return Err(BtProtocolError::BufferTooSmall);
    }
    sig[0] = code;
    sig[1] = id;
    sig[2..4].copy_from_slice(&(params.len() as u16).to_le_bytes());
    sig[4..sig_len].copy_from_slice(params);
    l2cap_encode_pdu(L2CAP_CID_SIGNALING, &sig[..sig_len], out)
}

pub fn l2cap_encode_conn_req(id: u8, psm: u16, scid: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 4];
    p[0..2].copy_from_slice(&psm.to_le_bytes());
    p[2..4].copy_from_slice(&scid.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_CONN_REQ, id, &p, out)
}

pub fn l2cap_encode_conn_rsp(
    id: u8,
    dcid: u16,
    scid: u16,
    result: u16,
    status: u16,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 8];
    p[0..2].copy_from_slice(&dcid.to_le_bytes());
    p[2..4].copy_from_slice(&scid.to_le_bytes());
    p[4..6].copy_from_slice(&result.to_le_bytes());
    p[6..8].copy_from_slice(&status.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_CONN_RSP, id, &p, out)
}

pub fn l2cap_encode_conf_req(id: u8, dcid: u16, mtu: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 8];
    p[0..2].copy_from_slice(&dcid.to_le_bytes());
    p[2..4].copy_from_slice(&0u16.to_le_bytes());
    p[4] = 0x01; // MTU option
    p[5] = 0x02;
    p[6..8].copy_from_slice(&mtu.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_CONF_REQ, id, &p, out)
}

pub fn l2cap_encode_conf_rsp(
    id: u8,
    scid: u16,
    result: u16,
    mtu: u16,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 10];
    p[0..2].copy_from_slice(&scid.to_le_bytes());
    p[2..4].copy_from_slice(&0u16.to_le_bytes());
    p[4..6].copy_from_slice(&result.to_le_bytes());
    p[6] = 0x01;
    p[7] = 0x02;
    p[8..10].copy_from_slice(&mtu.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_CONF_RSP, id, &p, out)
}

pub fn l2cap_encode_disconn_req(id: u8, dcid: u16, scid: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 4];
    p[0..2].copy_from_slice(&dcid.to_le_bytes());
    p[2..4].copy_from_slice(&scid.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_DISCONN_REQ, id, &p, out)
}

pub fn l2cap_encode_disconn_rsp(id: u8, dcid: u16, scid: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    let mut p = [0u8; 4];
    p[0..2].copy_from_slice(&dcid.to_le_bytes());
    p[2..4].copy_from_slice(&scid.to_le_bytes());
    l2cap_encode_sig_cmd(L2CAP_OP_DISCONN_RSP, id, &p, out)
}

/// Builds an SDP ServiceSearchAttributeRequest (`0x06`) for the given 16-bit Service Class UUID.
pub fn sdp_build_search_attr_req(
    tid: u16,
    uuid16: u16,
    max_attr_bytes: u16,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    // Pattern: DES(5B): [0x35, 0x03, 0x19, uuid_hi, uuid_lo]
    // MaxAttrByteCount: u16 BE
    // AttrIDList: DES(7B): [0x35, 0x05, 0x0A, 0x00, 0x00, 0xFF, 0xFF]
    // Continuation: 0x00
    let params = [
        0x35,
        0x03,
        0x19,
        (uuid16 >> 8) as u8,
        uuid16 as u8,
        (max_attr_bytes >> 8) as u8,
        max_attr_bytes as u8,
        0x35,
        0x05,
        0x0A,
        0x00,
        0x00,
        0xFF,
        0xFF,
        0x00,
    ];
    let total = 5 + params.len();
    if out.len() < total {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = SDP_PDU_SEARCH_ATTR_REQ;
    out[1..3].copy_from_slice(&tid.to_be_bytes());
    out[3..5].copy_from_slice(&(params.len() as u16).to_be_bytes());
    out[5..total].copy_from_slice(&params);
    Ok(total)
}

/// Builds an SDP ServiceSearchAttributeResponse (`0x07`) advertising the requested `service_uuid16`
/// (e.g. `UUID_OBEX_OPP` `0x1105` or `UUID_OBEX_FTP` `0x1106`) on `rfcomm_channel`.
pub fn sdp_build_service_attr_response(
    tid: u16,
    service_uuid16: u16,
    rfcomm_channel: u8,
    supported: bool,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let mut rec = [0u8; 96];
    let mut pos = 0usize;
    if supported {
        let svc_name = if service_uuid16 == UUID_OBEX_FTP {
            b"IndOS FTP" as &[u8]
        } else {
            b"IndOS OPP" as &[u8]
        };
        let body: &[u8] = &[
            // 0x0001: ServiceClassIDList -> [UUID16]
            0x09, 0x00, 0x01, 0x35, 0x03, 0x19, (service_uuid16 >> 8) as u8, service_uuid16 as u8,
            // 0x0004: ProtocolDescriptorList -> L2CAP, RFCOMM(ch), OBEX
            0x09, 0x00, 0x04, 0x35, 0x11,
            0x35, 0x03, 0x19, 0x01, 0x00,
            0x35, 0x05, 0x19, 0x00, 0x03, 0x08, rfcomm_channel,
            0x35, 0x03, 0x19, 0x00, 0x08,
            // 0x0303: SupportedFormatsList -> vCard(1), All(0xFF)
            0x09, 0x03, 0x03, 0x35, 0x04, 0x08, 0x01, 0x08, 0xFF,
            // 0x0100: ServiceName
            0x09, 0x01, 0x00, 0x25, svc_name.len() as u8,
        ];
        let rec_len = body.len() + svc_name.len();
        let outer_len = 2 + rec_len;
        rec[pos] = 0x35;
        rec[pos + 1] = outer_len as u8;
        rec[pos + 2] = 0x35;
        rec[pos + 3] = rec_len as u8;
        pos += 4;
        rec[pos..pos + body.len()].copy_from_slice(body);
        pos += body.len();
        rec[pos..pos + svc_name.len()].copy_from_slice(svc_name);
        pos += svc_name.len();
    } else {
        rec[0] = 0x35;
        rec[1] = 0x00;
        pos = 2;
    }

    let param_len = 2 + pos + 1;
    let total = 5 + param_len;
    if out.len() < total {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = SDP_PDU_SEARCH_ATTR_RSP;
    out[1..3].copy_from_slice(&tid.to_be_bytes());
    out[3..5].copy_from_slice(&(param_len as u16).to_be_bytes());
    out[5..7].copy_from_slice(&(pos as u16).to_be_bytes());
    out[7..7 + pos].copy_from_slice(&rec[..pos]);
    out[7 + pos] = 0x00; // ContinuationState = 0
    Ok(total)
}

/// Builds our local SDP ServiceSearchAttributeResponse (`0x07`) advertising IndOS OBEX OPP (`0x1105`) on RFCOMM channel `INDOS_OPP_RFCOMM_CHANNEL`.
pub fn sdp_build_opp_attr_response(
    tid: u16,
    rfcomm_channel: u8,
    supports_opp: bool,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    sdp_build_service_attr_response(tid, UUID_OBEX_OPP, rfcomm_channel, supports_opp, out)
}

/// Extracts requested 16-bit ServiceClass UUID from an incoming SDP ServiceSearchAttributeRequest (`0x06`)
/// or ServiceSearchRequest (`0x02`).
pub fn sdp_parse_requested_uuid16(pdu: &[u8]) -> Result<(u8, u16, u16), BtProtocolError> {
    if pdu.len() < 10 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let op = pdu[0];
    let tid = u16::from_be_bytes([pdu[1], pdu[2]]);
    let plen = u16::from_be_bytes([pdu[3], pdu[4]]) as usize;
    if 5 + plen > pdu.len() || (op != SDP_PDU_SEARCH_ATTR_REQ && op != SDP_PDU_SEARCH_REQ) {
        return Err(BtProtocolError::MalformedFrame);
    }
    let params = &pdu[5..5 + plen];
    // Locate UUID16 descriptor (`0x19 hi lo`) in service search pattern
    let mut i = 0usize;
    while i + 2 < params.len() {
        if params[i] == 0x19 {
            return Ok((op, tid, u16::from_be_bytes([params[i + 1], params[i + 2]])));
        }
        i += 1;
    }
    Err(BtProtocolError::UnsupportedProfile)
}

/// Parses an SDP `ServiceSearchAttributeResponse` (`0x07`) to verify `expected_uuid16` is present and
/// extract the peer's RFCOMM channel number (`1..=30`) from its ProtocolDescriptorList (`UUID 0x0003, uint8 ch`).
pub fn sdp_parse_rfcomm_channel_from_attr_rsp(
    pdu: &[u8],
    expected_uuid16: u16,
) -> Result<u8, BtProtocolError> {
    if pdu.len() < 8 {
        return Err(BtProtocolError::MalformedFrame);
    }
    if pdu[0] == SDP_PDU_ERROR_RSP {
        return Err(BtProtocolError::UnsupportedProfile);
    }
    if pdu[0] != SDP_PDU_SEARCH_ATTR_RSP {
        return Err(BtProtocolError::MalformedFrame);
    }
    let plen = u16::from_be_bytes([pdu[3], pdu[4]]) as usize;
    if 5 + plen > pdu.len() || plen < 3 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let attr_byte_cnt = u16::from_be_bytes([pdu[5], pdu[6]]) as usize;
    if attr_byte_cnt == 0 || 7 + attr_byte_cnt > 5 + plen {
        return Err(BtProtocolError::UnsupportedProfile);
    }
    let attrs = &pdu[7..7 + attr_byte_cnt];
    if attrs.len() <= 2 && attrs == [0x35, 0x00] {
        return Err(BtProtocolError::UnsupportedProfile);
    }
    // Confirm expected service class UUID16 exists in record
    let mut found_svc = false;
    let mut i = 0usize;
    while i + 2 < attrs.len() {
        if attrs[i] == 0x19 && u16::from_be_bytes([attrs[i + 1], attrs[i + 2]]) == expected_uuid16 {
            found_svc = true;
            break;
        }
        i += 1;
    }
    if !found_svc {
        return Err(BtProtocolError::UnsupportedProfile);
    }
    // Extract RFCOMM (`0x19, 0x00, 0x03`, uint8 channel `0x08, ch`)
    let mut j = 0usize;
    while j + 4 < attrs.len() {
        if attrs[j] == 0x19
            && attrs[j + 1] == 0x00
            && attrs[j + 2] == 0x03
            && attrs[j + 3] == 0x08
        {
            let ch = attrs[j + 4];
            if (1..=30).contains(&ch) {
                return Ok(ch);
            }
        }
        j += 1;
    }
    Err(BtProtocolError::UnsupportedProfile)
}

/// Encodes a single RFCOMM frame (`SABM`, `UA`, `DM`, `DISC`, `UIH`).
pub fn rfcomm_encode_frame(
    dlci: u8,
    cr: bool,
    control: u8,
    pf: bool,
    info: &[u8],
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let addr = ((dlci & 0x3F) << 2) | (u8::from(cr) << 1) | 0x01;
    let ctrl = control | if pf { RFCOMM_PF_BIT } else { 0 };
    let two_byte_len = info.len() > 127;
    let hdr_len = if two_byte_len { 4 } else { 3 };
    let total = hdr_len + info.len() + 1;
    if out.len() < total || info.len() > 32767 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = addr;
    out[1] = ctrl;
    if two_byte_len {
        let v = (info.len() as u16) << 1;
        out[2] = (v & 0xFF) as u8;
        out[3] = (v >> 8) as u8;
    } else {
        out[2] = ((info.len() as u8) << 1) | 0x01;
    }
    out[hdr_len..hdr_len + info.len()].copy_from_slice(info);
    // For UIH frames, FCS covers only Address and Control (`out[..2]`). For others, Address+Control+Length (`out[..hdr_len]`).
    let fcs = if control == RFCOMM_FRAME_UIH {
        rfcomm_fcs(&out[..2])
    } else {
        rfcomm_fcs(&out[..hdr_len])
    };
    out[hdr_len + info.len()] = fcs;
    Ok(total)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RfcommFrame<'a> {
    pub dlci: u8,
    pub cr: bool,
    pub control: u8,
    pub pf: bool,
    pub info: &'a [u8],
}

pub fn rfcomm_decode_frame(frame: &[u8]) -> Result<RfcommFrame<'_>, BtProtocolError> {
    if frame.len() < 4 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let addr = frame[0];
    if (addr & 0x01) == 0 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let dlci = (addr >> 2) & 0x3F;
    let cr = (addr & 0x02) != 0;
    let ctrl_raw = frame[1];
    let pf = (ctrl_raw & RFCOMM_PF_BIT) != 0;
    let control = ctrl_raw & !RFCOMM_PF_BIT;
    let (hdr_len, info_len) = if (frame[2] & 0x01) != 0 {
        (3usize, (frame[2] >> 1) as usize)
    } else {
        if frame.len() < 5 {
            return Err(BtProtocolError::MalformedFrame);
        }
        let len = (((frame[3] as u16) << 7) | ((frame[2] >> 1) as u16)) as usize;
        (4usize, len)
    };
    let expected_total = hdr_len + info_len + 1;
    if frame.len() < expected_total {
        return Err(BtProtocolError::MalformedFrame);
    }
    let expected_fcs = if control == RFCOMM_FRAME_UIH {
        rfcomm_fcs(&frame[..2])
    } else {
        rfcomm_fcs(&frame[..hdr_len])
    };
    if frame[hdr_len + info_len] != expected_fcs {
        return Err(BtProtocolError::InvalidFcs);
    }
    Ok(RfcommFrame {
        dlci,
        cr,
        control,
        pf,
        info: &frame[hdr_len..hdr_len + info_len],
    })
}

/// Encodes RFCOMM DLCI 0 Parameter Negotiation (PN) MCC payload.
pub fn rfcomm_encode_mcc_pn(cr: bool, dlci: u8, mtu: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    if out.len() < 10 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = RFCOMM_MCC_PN | if cr { 0x02 } else { 0x00 } | 0x01;
    out[1] = (8u8 << 1) | 0x01;
    out[2] = dlci & 0x3F;
    out[3] = 0x00; // UIH, no CBFC overrides
    out[4] = 0x00; // priority
    out[5] = 0x00; // T1 default
    out[6..8].copy_from_slice(&mtu.to_le_bytes());
    out[8] = 0x00; // N2 retransmissions
    out[9] = 0x07; // initial credits
    Ok(10)
}

/// Encodes RFCOMM DLCI 0 Modem Status Command (MSC) MCC payload.
pub fn rfcomm_encode_mcc_msc(cr: bool, dlci: u8, signals: u8, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    if out.len() < 4 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = RFCOMM_MCC_MSC | if cr { 0x02 } else { 0x00 } | 0x01;
    out[1] = (2u8 << 1) | 0x01;
    out[2] = ((dlci & 0x3F) << 2) | 0x03;
    out[3] = signals | 0x01; // EA=1, RTC/RTR/DV asserted (0x8D)
    Ok(4)
}

/// Encodes OBEX `CONNECT (0x80)` packet.
pub fn obex_encode_connect(max_pkt_len: u16, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    if out.len() < 7 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = OBEX_OP_CONNECT;
    out[1..3].copy_from_slice(&7u16.to_be_bytes());
    out[3] = OBEX_VERSION_1_0;
    out[4] = 0x00;
    out[5..7].copy_from_slice(&max_pkt_len.to_be_bytes());
    Ok(7)
}

/// Encodes OBEX `CONNECT` Success response (`0xA0`).
pub fn obex_encode_connect_rsp(
    rsp_code: u8,
    max_pkt_len: u16,
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    if out.len() < 7 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = rsp_code;
    out[1..3].copy_from_slice(&7u16.to_be_bytes());
    out[3] = OBEX_VERSION_1_0;
    out[4] = 0x00;
    out[5..7].copy_from_slice(&max_pkt_len.to_be_bytes());
    Ok(7)
}

pub fn obex_decode_connect_packet(pkt: &[u8]) -> Result<(u8, u16), BtProtocolError> {
    if pkt.len() < 7 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let code = pkt[0];
    let len = u16::from_be_bytes([pkt[1], pkt[2]]) as usize;
    if len < 7 || len > pkt.len() {
        return Err(BtProtocolError::MalformedFrame);
    }
    let max_pkt = u16::from_be_bytes([pkt[5], pkt[6]]).max(255);
    Ok((code, max_pkt))
}

/// Encodes OBEX `DISCONNECT (0x81)` or `ABORT (0xFF)`.
pub fn obex_encode_simple_cmd(opcode: u8, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    if out.len() < 3 {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = opcode;
    out[1..3].copy_from_slice(&3u16.to_be_bytes());
    Ok(3)
}

pub fn obex_encode_rsp(rsp_code: u8, out: &mut [u8]) -> Result<usize, BtProtocolError> {
    obex_encode_simple_cmd(rsp_code, out)
}

pub fn obex_decode_rsp(pkt: &[u8]) -> Result<u8, BtProtocolError> {
    if pkt.len() < 3 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let len = u16::from_be_bytes([pkt[1], pkt[2]]) as usize;
    if len < 3 || len > pkt.len() {
        return Err(BtProtocolError::MalformedFrame);
    }
    Ok(pkt[0])
}

/// Encodes an OBEX `PUT` or `PUT Final` request with optional `Name` (`0x01`), `Type` (`0x42`), `Length` (`0xC3`),
/// and streaming `Body` (`0x48`) / `End-of-Body` (`0x49`) header.
pub fn obex_encode_put_chunk(
    final_bit: bool,
    filename: Option<&str>,
    mime_type: Option<&str>,
    total_length: Option<u32>,
    body_chunk: &[u8],
    out: &mut [u8],
) -> Result<usize, BtProtocolError> {
    let mut pos = 3usize;
    if out.len() < pos {
        return Err(BtProtocolError::BufferTooSmall);
    }
    if let Some(name) = filename {
        let name_bytes = name.as_bytes();
        let hdr_len = 3 + (name_bytes.len() + 1) * 2;
        if pos + hdr_len > out.len() {
            return Err(BtProtocolError::BufferTooSmall);
        }
        out[pos] = OBEX_HDR_NAME;
        out[pos + 1..pos + 3].copy_from_slice(&(hdr_len as u16).to_be_bytes());
        pos += 3;
        for &b in name_bytes {
            out[pos] = 0x00;
            out[pos + 1] = if b.is_ascii() { b } else { b'_' };
            pos += 2;
        }
        out[pos] = 0x00;
        out[pos + 1] = 0x00;
        pos += 2;
    }
    if let Some(mime) = mime_type {
        let mb = mime.as_bytes();
        let hdr_len = 3 + mb.len() + 1;
        if pos + hdr_len > out.len() {
            return Err(BtProtocolError::BufferTooSmall);
        }
        out[pos] = OBEX_HDR_TYPE;
        out[pos + 1..pos + 3].copy_from_slice(&(hdr_len as u16).to_be_bytes());
        pos += 3;
        out[pos..pos + mb.len()].copy_from_slice(mb);
        out[pos + mb.len()] = 0x00;
        pos += mb.len() + 1;
    }
    if let Some(total) = total_length {
        if pos + 5 > out.len() {
            return Err(BtProtocolError::BufferTooSmall);
        }
        out[pos] = OBEX_HDR_LENGTH;
        out[pos + 1..pos + 5].copy_from_slice(&total.to_be_bytes());
        pos += 5;
    }
    if final_bit || !body_chunk.is_empty() {
        let body_hdr_len = 3 + body_chunk.len();
        if pos + body_hdr_len > out.len() {
            return Err(BtProtocolError::BufferTooSmall);
        }
        out[pos] = if final_bit {
            OBEX_HDR_END_OF_BODY
        } else {
            OBEX_HDR_BODY
        };
        out[pos + 1..pos + 3].copy_from_slice(&(body_hdr_len as u16).to_be_bytes());
        pos += 3;
        out[pos..pos + body_chunk.len()].copy_from_slice(body_chunk);
        pos += body_chunk.len();
    }
    if pos > u16::MAX as usize {
        return Err(BtProtocolError::BufferTooSmall);
    }
    out[0] = if final_bit {
        OBEX_OP_PUT_FINAL
    } else {
        OBEX_OP_PUT
    };
    out[1..3].copy_from_slice(&(pos as u16).to_be_bytes());
    Ok(pos)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObexPutParsed<'a> {
    pub is_final: bool,
    pub name_utf8_len: usize,
    pub name_ascii: [u8; 64],
    pub has_name: bool,
    pub mime: [u8; MAX_MIME_BYTES],
    pub mime_len: usize,
    pub has_mime: bool,
    pub total_length: Option<u32>,
    pub body: &'a [u8],
    pub is_end_of_body: bool,
}

impl<'a> ObexPutParsed<'a> {
    pub fn name_str(&self) -> &str {
        core::str::from_utf8(&self.name_ascii[..self.name_utf8_len]).unwrap_or("")
    }

    pub fn mime_str(&self) -> &str {
        core::str::from_utf8(&self.mime[..self.mime_len]).unwrap_or("")
    }
}

pub fn obex_decode_put_req(pkt: &[u8]) -> Result<ObexPutParsed<'_>, BtProtocolError> {
    if pkt.len() < 3 {
        return Err(BtProtocolError::MalformedFrame);
    }
    let op = pkt[0];
    if op != OBEX_OP_PUT && op != OBEX_OP_PUT_FINAL {
        return Err(BtProtocolError::MalformedFrame);
    }
    let total_len = u16::from_be_bytes([pkt[1], pkt[2]]) as usize;
    if total_len < 3 || total_len > pkt.len() {
        return Err(BtProtocolError::MalformedFrame);
    }

    let mut parsed = ObexPutParsed {
        is_final: op == OBEX_OP_PUT_FINAL,
        name_utf8_len: 0,
        name_ascii: [0; 64],
        has_name: false,
        mime: [0; MAX_MIME_BYTES],
        mime_len: 0,
        has_mime: false,
        total_length: None,
        body: &[],
        is_end_of_body: false,
    };

    let mut pos = 3usize;
    while pos < total_len {
        let hi = pkt[pos];
        let enc = hi >> 6;
        match enc {
            0x00 => {
                // Unicode UTF-16BE null-terminated string with 2-byte length
                if pos + 3 > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                let hlen = u16::from_be_bytes([pkt[pos + 1], pkt[pos + 2]]) as usize;
                if hlen < 3 || pos + hlen > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                if hi == OBEX_HDR_NAME {
                    parsed.has_name = true;
                    parsed.name_utf8_len = 0;
                    let mut k = pos + 3;
                    while k + 1 < pos + hlen {
                        let ch_hi = pkt[k];
                        let ch_lo = pkt[k + 1];
                        if ch_hi == 0 && ch_lo == 0 {
                            break;
                        }
                        if parsed.name_utf8_len < parsed.name_ascii.len() {
                            parsed.name_ascii[parsed.name_utf8_len] = if ch_hi == 0 && ch_lo >= 0x20 && ch_lo < 0x7F {
                                ch_lo
                            } else {
                                b'_'
                            };
                            parsed.name_utf8_len += 1;
                        }
                        k += 2;
                    }
                }
                pos += hlen;
            }
            0x01 => {
                // Byte sequence with 2-byte length
                if pos + 3 > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                let hlen = u16::from_be_bytes([pkt[pos + 1], pkt[pos + 2]]) as usize;
                if hlen < 3 || pos + hlen > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                let data = &pkt[pos + 3..pos + hlen];
                match hi {
                    OBEX_HDR_TYPE => {
                        parsed.has_mime = true;
                        let trim_nul = data.split(|&b| b == 0).next().unwrap_or(data);
                        let n = trim_nul.len().min(parsed.mime.len());
                        parsed.mime[..n].copy_from_slice(&trim_nul[..n]);
                        parsed.mime_len = n;
                    }
                    OBEX_HDR_BODY | OBEX_HDR_END_OF_BODY => {
                        parsed.body = data;
                        parsed.is_end_of_body = hi == OBEX_HDR_END_OF_BODY;
                    }
                    _ => {}
                }
                pos += hlen;
            }
            0x02 => {
                // 1-byte value
                if pos + 2 > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                pos += 2;
            }
            0x03 | _ => {
                // 4-byte unsigned int
                if pos + 5 > total_len {
                    return Err(BtProtocolError::MalformedFrame);
                }
                if hi == OBEX_HDR_LENGTH {
                    parsed.total_length = Some(u32::from_be_bytes([
                        pkt[pos + 1],
                        pkt[pos + 2],
                        pkt[pos + 3],
                        pkt[pos + 4],
                    ]));
                }
                pos += 5;
            }
        }
    }

    Ok(parsed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtOppState {
    Idle,
    // Client TX sequence
    L2capSdpConnecting,
    L2capSdpConfiguring,
    SdpQueryingOpp,
    SdpQueryingFtpFallback,
    L2capRfcommConnecting,
    L2capRfcommConfiguring,
    RfcommMuxOpening,
    RfcommPnNegotiating,
    RfcommDlcOpening,
    ObexConnecting,
    ObexSendingMetaAndChunks,
    ObexAwaitingFinalAck,
    ObexDisconnecting,
    // Server RX sequence
    RxAwaitingConsent,
    RxReceivingChunks,
    RxFinalizingStorage,
    // Terminal outcomes
    Completed,
    Failed(BtProtocolError),
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtOppEvent {
    None,
    ReadyToStreamTx,
    IncomingConsentNeeded,
    RxChunkAvailable(usize),
    RxCompleteCommitNeeded,
    TxConfirmedCompleted,
    Cancelled,
    Error(BtProtocolError),
}

/// Complete, non-blocking, zero-heap state machine handling L2CAP + SDP + RFCOMM + OBEX OPP
/// for both Initiator (sending files) and Responder/Server (advertising OPP and receiving files).
pub struct BtOppSession {
    pub state: BtOppState,
    pub profile: BtTransferProfile,
    pub is_initiator: bool,
    pub sig_id: u8,
    pub sdp_tid: u16,
    pub peer_sdp_cid: u16,
    pub peer_rfcomm_cid: u16,
    pub local_rfcomm_cid: u16,
    pub local_sdp_cid: u16,
    pub rfcomm_channel: u8,
    pub rfcomm_dlci: u8,
    pub obex_max_pkt: u16,
    pub l2cap_mtu: u16,
    pub last_activity_ms: u64,
    // Outgoing file metadata
    pub tx_filename: [u8; 64],
    pub tx_filename_len: usize,
    pub tx_mime: [u8; MAX_MIME_BYTES],
    pub tx_mime_len: usize,
    pub tx_total_bytes: u32,
    pub tx_offset: u32,
    pub tx_meta_sent: bool,
    pub tx_awaiting_rsp: bool,
    pub tx_final_sent: bool,
    // Incoming file metadata
    pub rx_raw_filename: [u8; 64],
    pub rx_raw_filename_len: usize,
    pub rx_mime: [u8; MAX_MIME_BYTES],
    pub rx_mime_len: usize,
    pub rx_expected_bytes: Option<u32>,
    pub rx_bytes_received: u32,
    pub rx_consent_decided: Option<bool>,
    pub rx_staging_buf: [u8; OBEX_BODY_CHUNK_CAP],
    pub rx_staging_len: usize,
    pub rx_final_chunk_seen: bool,
    // Pending outbound L2CAP PDU queue (small fixed ring of 4 PDUs <= L2CAP_MAX_PDU)
    tx_queue: [[u8; L2CAP_MAX_PDU]; 4],
    tx_lens: [u16; 4],
    tx_head: u8,
    tx_tail: u8,
    tx_count: u8,
    // Policy option for server advertisement tests
    pub advertise_opp: bool,
    pub advertise_ftp: bool,
}

impl BtOppSession {
    pub const fn new() -> Self {
        Self {
            state: BtOppState::Idle,
            profile: BtTransferProfile::Opp,
            is_initiator: false,
            sig_id: 1,
            sdp_tid: 1,
            peer_sdp_cid: 0,
            peer_rfcomm_cid: 0,
            local_rfcomm_cid: L2CAP_LOCAL_CID_RFCOMM,
            local_sdp_cid: L2CAP_LOCAL_CID_SDP,
            rfcomm_channel: INDOS_OPP_RFCOMM_CHANNEL,
            rfcomm_dlci: INDOS_OPP_RFCOMM_CHANNEL << 1,
            obex_max_pkt: OBEX_MAX_LOCAL_PKT,
            l2cap_mtu: L2CAP_DEFAULT_MTU,
            last_activity_ms: 0,
            tx_filename: [0; 64],
            tx_filename_len: 0,
            tx_mime: [0; MAX_MIME_BYTES],
            tx_mime_len: 0,
            tx_total_bytes: 0,
            tx_offset: 0,
            tx_meta_sent: false,
            tx_awaiting_rsp: false,
            tx_final_sent: false,
            rx_raw_filename: [0; 64],
            rx_raw_filename_len: 0,
            rx_mime: [0; MAX_MIME_BYTES],
            rx_mime_len: 0,
            rx_expected_bytes: None,
            rx_bytes_received: 0,
            rx_consent_decided: None,
            rx_staging_buf: [0; OBEX_BODY_CHUNK_CAP],
            rx_staging_len: 0,
            rx_final_chunk_seen: false,
            tx_queue: [[0; L2CAP_MAX_PDU]; 4],
            tx_lens: [0; 4],
            tx_head: 0,
            tx_tail: 0,
            tx_count: 0,
            advertise_opp: true,
            advertise_ftp: false,
        }
    }

    pub fn reset(&mut self) {
        let adv_opp = self.advertise_opp;
        let adv_ftp = self.advertise_ftp;
        *self = Self::new();
        self.advertise_opp = adv_opp;
        self.advertise_ftp = adv_ftp;
    }

    fn next_sig_id(&mut self) -> u8 {
        let id = self.sig_id;
        self.sig_id = self.sig_id.wrapping_add(1).max(1);
        id
    }

    fn queue_tx_pdu(&mut self, data: &[u8]) -> Result<(), BtProtocolError> {
        if data.len() > L2CAP_MAX_PDU {
            return Err(BtProtocolError::BufferTooSmall);
        }
        if self.tx_count as usize >= self.tx_queue.len() {
            return Err(BtProtocolError::BufferTooSmall);
        }
        let idx = self.tx_tail as usize;
        self.tx_queue[idx][..data.len()].copy_from_slice(data);
        self.tx_lens[idx] = data.len() as u16;
        self.tx_tail = ((self.tx_tail + 1) as usize % self.tx_queue.len()) as u8;
        self.tx_count += 1;
        Ok(())
    }

    pub fn pop_tx_pdu(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.tx_count == 0 {
            return None;
        }
        let idx = self.tx_head as usize;
        let len = self.tx_lens[idx] as usize;
        if out.len() < len {
            return None;
        }
        out[..len].copy_from_slice(&self.tx_queue[idx][..len]);
        self.tx_head = ((self.tx_head + 1) as usize % self.tx_queue.len()) as u8;
        self.tx_count -= 1;
        Some(len)
    }

    pub fn has_pending_tx(&self) -> bool {
        self.tx_count > 0
    }

    /// Starts an outgoing file-push session (L2CAP -> SDP OPP -> RFCOMM -> OBEX CONNECT -> PUT).
    pub fn start_outgoing_push(
        &mut self,
        filename: &str,
        mime: &str,
        total_bytes: u32,
        now_ms: u64,
    ) -> Result<(), BtProtocolError> {
        if !matches!(self.state, BtOppState::Idle | BtOppState::Completed | BtOppState::Failed(_) | BtOppState::Cancelled) {
            return Err(BtProtocolError::NotReady);
        }
        self.reset();
        self.is_initiator = true;
        self.last_activity_ms = now_ms;
        let fn_b = filename.as_bytes();
        let fn_len = fn_b.len().min(self.tx_filename.len());
        self.tx_filename[..fn_len].copy_from_slice(&fn_b[..fn_len]);
        self.tx_filename_len = fn_len;
        let mb = mime.as_bytes();
        let m_len = mb.len().min(self.tx_mime.len());
        self.tx_mime[..m_len].copy_from_slice(&mb[..m_len]);
        self.tx_mime_len = m_len;
        self.tx_total_bytes = total_bytes;

        let mut pdu = [0u8; L2CAP_MAX_PDU];
        let id = self.next_sig_id();
        let len = l2cap_encode_conn_req(id, L2CAP_PSM_SDP, self.local_sdp_cid, &mut pdu)?;
        self.queue_tx_pdu(&pdu[..len])?;
        self.state = BtOppState::L2capSdpConnecting;
        Ok(())
    }

    /// Streams the next chunk of the outgoing file when OBEX session is ready (`tx_awaiting_rsp == false`).
    pub fn supply_tx_chunk(&mut self, chunk: &[u8], now_ms: u64) -> Result<(), BtProtocolError> {
        if self.state != BtOppState::ObexSendingMetaAndChunks || self.tx_awaiting_rsp {
            return Err(BtProtocolError::NotReady);
        }
        let chunk_cap = (self.obex_max_pkt as usize).saturating_sub(192).min(OBEX_BODY_CHUNK_CAP).max(32);
        if chunk.len() > chunk_cap {
            return Err(BtProtocolError::BufferTooSmall);
        }
        let next_off = self.tx_offset.saturating_add(chunk.len() as u32);
        let is_final = next_off >= self.tx_total_bytes;

        let name_opt = if !self.tx_meta_sent {
            Some(core::str::from_utf8(&self.tx_filename[..self.tx_filename_len]).unwrap_or("file.bin"))
        } else {
            None
        };
        let mime_opt = if !self.tx_meta_sent && self.tx_mime_len > 0 {
            Some(core::str::from_utf8(&self.tx_mime[..self.tx_mime_len]).unwrap_or("application/octet-stream"))
        } else {
            None
        };
        let len_opt = if !self.tx_meta_sent {
            Some(self.tx_total_bytes)
        } else {
            None
        };

        let mut obex_pkt = [0u8; 1024];
        let olen = obex_encode_put_chunk(is_final, name_opt, mime_opt, len_opt, chunk, &mut obex_pkt)?;
        let mut rf_pkt = [0u8; 1040];
        let rlen = rfcomm_encode_frame(self.rfcomm_dlci, true, RFCOMM_FRAME_UIH, false, &obex_pkt[..olen], &mut rf_pkt)?;
        let mut l2_pkt = [0u8; L2CAP_MAX_PDU];
        let llen = l2cap_encode_pdu(self.peer_rfcomm_cid, &rf_pkt[..rlen], &mut l2_pkt)?;
        self.queue_tx_pdu(&l2_pkt[..llen])?;

        self.tx_meta_sent = true;
        self.tx_offset = next_off;
        self.tx_awaiting_rsp = true;
        self.last_activity_ms = now_ms;
        if is_final {
            self.tx_final_sent = true;
            self.state = BtOppState::ObexAwaitingFinalAck;
        }
        Ok(())
    }

    pub fn cancel_transfer(&mut self, now_ms: u64) -> BtOppEvent {
        self.last_activity_ms = now_ms;
        if matches!(
            self.state,
            BtOppState::ObexSendingMetaAndChunks
                | BtOppState::ObexAwaitingFinalAck
                | BtOppState::RxReceivingChunks
        ) && self.peer_rfcomm_cid != 0
        {
            if self.is_initiator {
                let mut ob = [0u8; 4];
                if let Ok(ol) = obex_encode_simple_cmd(OBEX_OP_ABORT, &mut ob) {
                    let mut rf = [0u8; 16];
                    if let Ok(rl) = rfcomm_encode_frame(self.rfcomm_dlci, true, RFCOMM_FRAME_UIH, false, &ob[..ol], &mut rf) {
                        let mut l2 = [0u8; 32];
                        if let Ok(ll) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rf[..rl], &mut l2) {
                            let _ = self.queue_tx_pdu(&l2[..ll]);
                        }
                    }
                }
            } else {
                let _ = self.send_obex_server_rsp(OBEX_RSP_FORBIDDEN);
            }
        }
        self.state = BtOppState::Cancelled;
        BtOppEvent::Cancelled
    }

    /// Responder decision after `BtOppEvent::IncomingConsentNeeded`.
    pub fn respond_incoming_consent(
        &mut self,
        accept: bool,
        reject_code: Option<u8>,
        now_ms: u64,
    ) -> Result<BtOppEvent, BtProtocolError> {
        if self.state != BtOppState::RxAwaitingConsent {
            return Err(BtProtocolError::NotReady);
        }
        self.rx_consent_decided = Some(accept);
        self.last_activity_ms = now_ms;
        if !accept {
            let code = reject_code.unwrap_or(OBEX_RSP_FORBIDDEN);
            self.send_obex_server_rsp(code)?;
            let err = match code {
                OBEX_RSP_INSUFFICIENT_STORAGE => BtProtocolError::InsufficientStorage,
                OBEX_RSP_UNSUPPORTED_MEDIA => BtProtocolError::UnsupportedFormat,
                _ => BtProtocolError::PeerDeclined,
            };
            self.state = BtOppState::Failed(err);
            return Ok(BtOppEvent::Error(err));
        }

        if self.rx_final_chunk_seen {
            // Single-packet PUT Final already carried full body -> flush chunk & complete
            self.state = BtOppState::RxFinalizingStorage;
            if self.rx_staging_len > 0 {
                return Ok(BtOppEvent::RxChunkAvailable(self.rx_staging_len));
            }
            return Ok(BtOppEvent::RxCompleteCommitNeeded);
        }
        self.state = BtOppState::RxReceivingChunks;
        if self.rx_staging_len > 0 {
            Ok(BtOppEvent::RxChunkAvailable(self.rx_staging_len))
        } else {
            self.send_obex_server_rsp(OBEX_RSP_CONTINUE)?;
            Ok(BtOppEvent::None)
        }
    }

    /// Called by storage layer once staged RX bytes were written cleanly.
    pub fn acknowledge_rx_chunk_stored(&mut self, storage_ok: bool, now_ms: u64) -> Result<BtOppEvent, BtProtocolError> {
        self.rx_staging_len = 0;
        self.last_activity_ms = now_ms;
        if !storage_ok {
            let _ = self.send_obex_server_rsp(OBEX_RSP_INSUFFICIENT_STORAGE);
            self.state = BtOppState::Failed(BtProtocolError::InsufficientStorage);
            return Ok(BtOppEvent::Error(BtProtocolError::InsufficientStorage));
        }
        if self.rx_final_chunk_seen {
            self.state = BtOppState::RxFinalizingStorage;
            return Ok(BtOppEvent::RxCompleteCommitNeeded);
        }
        self.send_obex_server_rsp(OBEX_RSP_CONTINUE)?;
        Ok(BtOppEvent::None)
    }

    /// Called by storage layer once atomic rename/sync succeeded on IndFS.
    pub fn confirm_rx_storage_committed(&mut self, committed: bool, now_ms: u64) -> Result<(), BtProtocolError> {
        self.last_activity_ms = now_ms;
        if committed {
            self.send_obex_server_rsp(OBEX_RSP_OK)?;
            self.state = BtOppState::Completed;
        } else {
            let _ = self.send_obex_server_rsp(OBEX_RSP_INSUFFICIENT_STORAGE);
            self.state = BtOppState::Failed(BtProtocolError::InsufficientStorage);
        }
        Ok(())
    }

    fn send_obex_server_rsp(&mut self, rsp_code: u8) -> Result<(), BtProtocolError> {
        let mut ob = [0u8; 4];
        let ol = obex_encode_rsp(rsp_code, &mut ob)?;
        let mut rf = [0u8; 16];
        let rl = rfcomm_encode_frame(self.rfcomm_dlci, false, RFCOMM_FRAME_UIH, false, &ob[..ol], &mut rf)?;
        let mut l2 = [0u8; 32];
        let ll = l2cap_encode_pdu(self.peer_rfcomm_cid, &rf[..rl], &mut l2)?;
        self.queue_tx_pdu(&l2[..ll])
    }

    pub fn rx_raw_filename_str(&self) -> &str {
        core::str::from_utf8(&self.rx_raw_filename[..self.rx_raw_filename_len]).unwrap_or("")
    }

    pub fn rx_mime_str(&self) -> &str {
        core::str::from_utf8(&self.rx_mime[..self.rx_mime_len]).unwrap_or("")
    }

    pub fn check_timeout(&mut self, now_ms: u64) -> Option<BtProtocolError> {
        let active = !matches!(
            self.state,
            BtOppState::Idle
                | BtOppState::RxAwaitingConsent
                | BtOppState::Completed
                | BtOppState::Failed(_)
                | BtOppState::Cancelled
        );
        if active && now_ms.saturating_sub(self.last_activity_ms) >= BT_OP_STEP_TIMEOUT_MS {
            self.state = BtOppState::Failed(BtProtocolError::TimedOut);
            return Some(BtProtocolError::TimedOut);
        }
        None
    }

    pub fn on_link_disconnected(&mut self) -> BtOppEvent {
        if matches!(
            self.state,
            BtOppState::Idle | BtOppState::Completed | BtOppState::Cancelled | BtOppState::Failed(_)
        ) {
            return BtOppEvent::None;
        }
        self.state = BtOppState::Failed(BtProtocolError::LinkLost);
        BtOppEvent::Error(BtProtocolError::LinkLost)
    }

    /// Feeds one complete L2CAP PDU (header + payload) into the session state machine.
    pub fn on_rx_l2cap_pdu(&mut self, pdu_bytes: &[u8], now_ms: u64) -> BtOppEvent {
        let pdu = match l2cap_decode_pdu(pdu_bytes) {
            Ok(p) => p,
            Err(e) => {
                self.state = BtOppState::Failed(e);
                return BtOppEvent::Error(e);
            }
        };
        self.last_activity_ms = now_ms;

        if pdu.cid == L2CAP_CID_SIGNALING {
            return self.handle_l2cap_signaling(pdu.payload);
        }
        if pdu.cid == self.local_sdp_cid {
            return self.handle_sdp_pdu(pdu.payload);
        }
        if pdu.cid == self.local_rfcomm_cid {
            return self.handle_rfcomm_pdu(pdu.payload);
        }
        BtOppEvent::None
    }

    fn handle_l2cap_signaling(&mut self, sig: &[u8]) -> BtOppEvent {
        if sig.len() < 4 {
            return BtOppEvent::Error(BtProtocolError::MalformedFrame);
        }
        let code = sig[0];
        let id = sig[1];
        let slen = u16::from_le_bytes([sig[2], sig[3]]) as usize;
        if 4 + slen > sig.len() {
            return BtOppEvent::Error(BtProtocolError::MalformedFrame);
        }
        let params = &sig[4..4 + slen];
        let mut tx = [0u8; L2CAP_MAX_PDU];

        match code {
            L2CAP_OP_CONN_REQ if params.len() >= 4 => {
                let psm = u16::from_le_bytes([params[0], params[1]]);
                let scid = u16::from_le_bytes([params[2], params[3]]);
                let (dcid, result) = match psm {
                    L2CAP_PSM_SDP => {
                        self.peer_sdp_cid = scid;
                        (self.local_sdp_cid, 0u16)
                    }
                    L2CAP_PSM_RFCOMM => {
                        self.peer_rfcomm_cid = scid;
                        (self.local_rfcomm_cid, 0u16)
                    }
                    _ => (0, 2u16), // PSM not supported
                };
                if let Ok(n) = l2cap_encode_conn_rsp(id, dcid, scid, result, 0, &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..n]);
                }
                if result == 0 {
                    let sid = self.next_sig_id();
                    if let Ok(n) = l2cap_encode_conf_req(sid, scid, L2CAP_DEFAULT_MTU, &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..n]);
                    }
                }
                BtOppEvent::None
            }
            L2CAP_OP_CONN_RSP if params.len() >= 8 => {
                let dcid = u16::from_le_bytes([params[0], params[1]]);
                let scid = u16::from_le_bytes([params[2], params[3]]);
                let result = u16::from_le_bytes([params[4], params[5]]);
                if result != 0 {
                    let e = BtProtocolError::L2capRejected(result);
                    self.state = BtOppState::Failed(e);
                    return BtOppEvent::Error(e);
                }
                if scid == self.local_sdp_cid && self.state == BtOppState::L2capSdpConnecting {
                    self.peer_sdp_cid = dcid;
                    let sid = self.next_sig_id();
                    if let Ok(n) = l2cap_encode_conf_req(sid, dcid, L2CAP_DEFAULT_MTU, &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..n]);
                    }
                    self.state = BtOppState::L2capSdpConfiguring;
                } else if scid == self.local_rfcomm_cid && self.state == BtOppState::L2capRfcommConnecting {
                    self.peer_rfcomm_cid = dcid;
                    let sid = self.next_sig_id();
                    if let Ok(n) = l2cap_encode_conf_req(sid, dcid, L2CAP_DEFAULT_MTU, &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..n]);
                    }
                    self.state = BtOppState::L2capRfcommConfiguring;
                }
                BtOppEvent::None
            }
            L2CAP_OP_CONF_REQ if params.len() >= 4 => {
                let dcid = u16::from_le_bytes([params[0], params[1]]);
                let reply_cid = if dcid == self.local_sdp_cid {
                    self.peer_sdp_cid
                } else {
                    self.peer_rfcomm_cid
                };
                if let Ok(n) = l2cap_encode_conf_rsp(id, reply_cid, 0, L2CAP_DEFAULT_MTU, &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..n]);
                }
                BtOppEvent::None
            }
            L2CAP_OP_CONF_RSP if params.len() >= 6 => {
                let scid = u16::from_le_bytes([params[0], params[1]]);
                let result = u16::from_le_bytes([params[4], params[5]]);
                if result != 0 {
                    let e = BtProtocolError::L2capRejected(result);
                    self.state = BtOppState::Failed(e);
                    return BtOppEvent::Error(e);
                }
                if scid == self.local_sdp_cid && self.state == BtOppState::L2capSdpConfiguring {
                    self.sdp_tid = self.sdp_tid.wrapping_add(1).max(1);
                    let mut sdp = [0u8; 32];
                    if let Ok(sn) = sdp_build_search_attr_req(self.sdp_tid, UUID_OBEX_OPP, 256, &mut sdp) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_sdp_cid, &sdp[..sn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                    self.state = BtOppState::SdpQueryingOpp;
                } else if scid == self.local_rfcomm_cid && self.state == BtOppState::L2capRfcommConfiguring {
                    // Open RFCOMM multiplexer DLCI 0 (SABM)
                    let mut rf = [0u8; 8];
                    if let Ok(rn) = rfcomm_encode_frame(0, true, RFCOMM_FRAME_SABM, true, &[], &mut rf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                    self.state = BtOppState::RfcommMuxOpening;
                }
                BtOppEvent::None
            }
            L2CAP_OP_DISCONN_REQ if params.len() >= 4 => {
                let dcid = u16::from_le_bytes([params[0], params[1]]);
                let scid = u16::from_le_bytes([params[2], params[3]]);
                if let Ok(ln) = l2cap_encode_disconn_rsp(id, dcid, scid, &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..ln]);
                }
                if dcid == self.local_rfcomm_cid && matches!(self.state, BtOppState::ObexDisconnecting) {
                    self.state = BtOppState::Completed;
                    return BtOppEvent::TxConfirmedCompleted;
                }
                BtOppEvent::None
            }
            L2CAP_OP_DISCONN_RSP => {
                if matches!(self.state, BtOppState::ObexDisconnecting) {
                    self.state = BtOppState::Completed;
                    return BtOppEvent::TxConfirmedCompleted;
                }
                BtOppEvent::None
            }
            L2CAP_OP_INFO_REQ if params.len() >= 2 => {
                let mut r = [0u8; 6];
                r[0..2].copy_from_slice(&params[0..2]);
                r[2..4].copy_from_slice(&0u16.to_le_bytes()); // unsupported / minimal
                if let Ok(ln) = l2cap_encode_sig_cmd(L2CAP_OP_INFO_RSP, id, &r[..4], &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..ln]);
                }
                BtOppEvent::None
            }
            _ => BtOppEvent::None,
        }
    }

    fn handle_sdp_pdu(&mut self, sdp: &[u8]) -> BtOppEvent {
        let mut tx = [0u8; L2CAP_MAX_PDU];
        if !self.is_initiator {
            if let Ok((_op, tid, uuid)) = sdp_parse_requested_uuid16(sdp) {
                let supported = (uuid == UUID_OBEX_OPP && self.advertise_opp)
                    || (uuid == UUID_OBEX_FTP && self.advertise_ftp);
                let mut rsp = [0u8; 128];
                if let Ok(rn) = sdp_build_service_attr_response(tid, uuid, INDOS_OPP_RFCOMM_CHANNEL, supported, &mut rsp) {
                    if let Ok(ln) = l2cap_encode_pdu(self.peer_sdp_cid, &rsp[..rn], &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..ln]);
                    }
                }
            }
            return BtOppEvent::None;
        }

        let target_uuid = if self.state == BtOppState::SdpQueryingFtpFallback {
            UUID_OBEX_FTP
        } else {
            UUID_OBEX_OPP
        };
        match sdp_parse_rfcomm_channel_from_attr_rsp(sdp, target_uuid) {
            Ok(ch) => {
                self.profile = if target_uuid == UUID_OBEX_FTP {
                    BtTransferProfile::Ftp
                } else {
                    BtTransferProfile::Opp
                };
                self.rfcomm_channel = ch;
                self.rfcomm_dlci = ch << 1;
                // Tear down SDP L2CAP and open RFCOMM L2CAP
                let sid1 = self.next_sig_id();
                if self.peer_sdp_cid != 0 {
                    if let Ok(ln) = l2cap_encode_disconn_req(sid1, self.peer_sdp_cid, self.local_sdp_cid, &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..ln]);
                    }
                }
                let sid2 = self.next_sig_id();
                if let Ok(ln) = l2cap_encode_conn_req(sid2, L2CAP_PSM_RFCOMM, self.local_rfcomm_cid, &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..ln]);
                }
                self.state = BtOppState::L2capRfcommConnecting;
            }
            Err(_) if self.state == BtOppState::SdpQueryingOpp => {
                // Retry once with OBEX FTP (0x1106) fallback before giving up
                self.sdp_tid = self.sdp_tid.wrapping_add(1).max(1);
                let mut req = [0u8; 32];
                if let Ok(sn) = sdp_build_search_attr_req(self.sdp_tid, UUID_OBEX_FTP, 256, &mut req) {
                    if let Ok(ln) = l2cap_encode_pdu(self.peer_sdp_cid, &req[..sn], &mut tx) {
                        let _ = self.queue_tx_pdu(&tx[..ln]);
                    }
                }
                self.state = BtOppState::SdpQueryingFtpFallback;
            }
            Err(_) => {
                self.state = BtOppState::Failed(BtProtocolError::UnsupportedProfile);
                return BtOppEvent::Error(BtProtocolError::UnsupportedProfile);
            }
        }
        BtOppEvent::None
    }

    fn handle_rfcomm_pdu(&mut self, rf: &[u8]) -> BtOppEvent {
        let frame = match rfcomm_decode_frame(rf) {
            Ok(f) => f,
            Err(e) => {
                self.state = BtOppState::Failed(e);
                return BtOppEvent::Error(e);
            }
        };
        let mut tx = [0u8; L2CAP_MAX_PDU];
        let mut rbuf = [0u8; L2CAP_MAX_PDU - 8];

        match frame.control {
            RFCOMM_FRAME_SABM => {
                if !self.is_initiator {
                    if frame.dlci != 0 {
                        self.rfcomm_dlci = frame.dlci;
                    }
                    if let Ok(rn) = rfcomm_encode_frame(frame.dlci, false, RFCOMM_FRAME_UA, true, &[], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                    if frame.dlci != 0 {
                        let mut msc = [0u8; 8];
                        if let Ok(ml) = rfcomm_encode_mcc_msc(true, frame.dlci, 0x8C, &mut msc) {
                            if let Ok(rn) = rfcomm_encode_frame(0, false, RFCOMM_FRAME_UIH, false, &msc[..ml], &mut rbuf) {
                                if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                                    let _ = self.queue_tx_pdu(&tx[..ln]);
                                }
                            }
                        }
                    }
                }
                BtOppEvent::None
            }
            RFCOMM_FRAME_UA => {
                if self.is_initiator {
                    if frame.dlci == 0 && self.state == BtOppState::RfcommMuxOpening {
                        let mut pn = [0u8; 16];
                        if let Ok(pl) = rfcomm_encode_mcc_pn(true, self.rfcomm_dlci, self.l2cap_mtu, &mut pn) {
                            if let Ok(rn) = rfcomm_encode_frame(0, true, RFCOMM_FRAME_UIH, false, &pn[..pl], &mut rbuf) {
                                if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                                    let _ = self.queue_tx_pdu(&tx[..ln]);
                                }
                            }
                        }
                        self.state = BtOppState::RfcommPnNegotiating;
                    } else if frame.dlci == self.rfcomm_dlci && self.state == BtOppState::RfcommDlcOpening {
                        let mut msc = [0u8; 8];
                        if let Ok(ml) = rfcomm_encode_mcc_msc(true, self.rfcomm_dlci, 0x8C, &mut msc) {
                            if let Ok(rn) = rfcomm_encode_frame(0, true, RFCOMM_FRAME_UIH, false, &msc[..ml], &mut rbuf) {
                                if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                                    let _ = self.queue_tx_pdu(&tx[..ln]);
                                }
                            }
                        }
                        let mut ob = [0u8; 16];
                        if let Ok(ol) = obex_encode_connect(OBEX_MAX_LOCAL_PKT, &mut ob) {
                            if let Ok(rn) = rfcomm_encode_frame(self.rfcomm_dlci, true, RFCOMM_FRAME_UIH, false, &ob[..ol], &mut rbuf) {
                                if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                                    let _ = self.queue_tx_pdu(&tx[..ln]);
                                }
                            }
                        }
                        self.state = BtOppState::ObexConnecting;
                    } else if frame.dlci == 0 && self.state == BtOppState::ObexDisconnecting {
                        self.state = BtOppState::Completed;
                        return BtOppEvent::TxConfirmedCompleted;
                    }
                }
                BtOppEvent::None
            }
            RFCOMM_FRAME_DM | RFCOMM_FRAME_DISC => {
                if !self.is_initiator {
                    if let Ok(rn) = rfcomm_encode_frame(frame.dlci, false, RFCOMM_FRAME_UA, true, &[], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                    if !matches!(self.state, BtOppState::Completed | BtOppState::Cancelled | BtOppState::Failed(_)) && self.rx_bytes_received > 0 && !self.rx_final_chunk_seen {
                        self.state = BtOppState::Failed(BtProtocolError::RfcommDisconnected);
                        return BtOppEvent::Error(BtProtocolError::RfcommDisconnected);
                    }
                    return BtOppEvent::None;
                }
                if self.state == BtOppState::ObexDisconnecting {
                    self.state = BtOppState::Completed;
                    return BtOppEvent::TxConfirmedCompleted;
                }
                self.state = BtOppState::Failed(BtProtocolError::RfcommDisconnected);
                BtOppEvent::Error(BtProtocolError::RfcommDisconnected)
            }
            RFCOMM_FRAME_UIH => {
                if frame.dlci == 0 {
                    return self.handle_rfcomm_mcc(frame.info);
                }
                if self.is_initiator {
                    return self.handle_obex_client_rx(frame.info);
                } else {
                    return self.handle_obex_server_rx(frame.info);
                }
            }
            _ => BtOppEvent::None,
        }
    }

    fn handle_rfcomm_mcc(&mut self, mcc: &[u8]) -> BtOppEvent {
        if mcc.len() < 2 {
            return BtOppEvent::None;
        }
        let mtype = mcc[0] & 0xFC;
        let is_cmd = (mcc[0] & 0x02) != 0;
        let mut tx = [0u8; L2CAP_MAX_PDU];
        let mut rbuf = [0u8; 64];

        if !self.is_initiator && is_cmd {
            if mtype == RFCOMM_MCC_PN && mcc.len() >= 10 {
                let dlci = mcc[2] & 0x3F;
                let req_mtu = u16::from_le_bytes([mcc[6], mcc[7]]).clamp(128, L2CAP_DEFAULT_MTU);
                self.l2cap_mtu = req_mtu;
                self.rfcomm_dlci = dlci;
                let mut pn_rsp = [0u8; 16];
                if let Ok(pl) = rfcomm_encode_mcc_pn(false, dlci, req_mtu, &mut pn_rsp) {
                    if let Ok(rn) = rfcomm_encode_frame(0, false, RFCOMM_FRAME_UIH, false, &pn_rsp[..pl], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                }
            } else if mtype == RFCOMM_MCC_MSC && mcc.len() >= 4 {
                let dlci = (mcc[2] >> 2) & 0x3F;
                let mut msc_rsp = [0u8; 8];
                if let Ok(ml) = rfcomm_encode_mcc_msc(false, dlci, mcc[3], &mut msc_rsp) {
                    if let Ok(rn) = rfcomm_encode_frame(0, false, RFCOMM_FRAME_UIH, false, &msc_rsp[..ml], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                }
            }
            return BtOppEvent::None;
        }

        if self.is_initiator && !is_cmd && mtype == RFCOMM_MCC_PN && self.state == BtOppState::RfcommPnNegotiating {
            if mcc.len() >= 8 {
                let peer_mtu = u16::from_le_bytes([mcc[6], mcc[7]]).clamp(128, L2CAP_DEFAULT_MTU);
                self.l2cap_mtu = peer_mtu;
            }
            if let Ok(rn) = rfcomm_encode_frame(self.rfcomm_dlci, true, RFCOMM_FRAME_SABM, true, &[], &mut rbuf) {
                if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                    let _ = self.queue_tx_pdu(&tx[..ln]);
                }
            }
            self.state = BtOppState::RfcommDlcOpening;
        }
        BtOppEvent::None
    }

    fn handle_obex_client_rx(&mut self, obex: &[u8]) -> BtOppEvent {
        let mut tx = [0u8; L2CAP_MAX_PDU];
        let mut rbuf = [0u8; 64];
        match self.state {
            BtOppState::ObexConnecting => {
                match obex_decode_connect_packet(obex) {
                    Ok((rsp, max_pkt)) => {
                        if rsp != OBEX_RSP_OK {
                            let e = BtProtocolError::InvalidObexResponse(rsp);
                            self.state = BtOppState::Failed(e);
                            return BtOppEvent::Error(e);
                        }
                        self.obex_max_pkt = max_pkt.min(OBEX_MAX_LOCAL_PKT);
                        self.state = BtOppState::ObexSendingMetaAndChunks;
                        self.tx_awaiting_rsp = false;
                        return BtOppEvent::ReadyToStreamTx;
                    }
                    Err(e) => {
                        self.state = BtOppState::Failed(e);
                        return BtOppEvent::Error(e);
                    }
                }
            }
            BtOppState::ObexSendingMetaAndChunks => {
                let rsp = match obex_decode_rsp(obex) {
                    Ok(r) => r,
                    Err(e) => {
                        self.state = BtOppState::Failed(e);
                        return BtOppEvent::Error(e);
                    }
                };
                self.tx_awaiting_rsp = false;
                if rsp == OBEX_RSP_CONTINUE {
                    return BtOppEvent::ReadyToStreamTx;
                }
                let err = match rsp {
                    OBEX_RSP_FORBIDDEN => BtProtocolError::PeerDeclined,
                    OBEX_RSP_INSUFFICIENT_STORAGE => BtProtocolError::InsufficientStorage,
                    OBEX_RSP_UNSUPPORTED_MEDIA => BtProtocolError::UnsupportedFormat,
                    other => BtProtocolError::InvalidObexResponse(other),
                };
                self.state = BtOppState::Failed(err);
                return BtOppEvent::Error(err);
            }
            BtOppState::ObexAwaitingFinalAck => {
                let rsp = match obex_decode_rsp(obex) {
                    Ok(r) => r,
                    Err(e) => {
                        self.state = BtOppState::Failed(e);
                        return BtOppEvent::Error(e);
                    }
                };
                self.tx_awaiting_rsp = false;
                if rsp == OBEX_RSP_OK {
                    let mut dob = [0u8; 4];
                    if let Ok(ol) = obex_encode_simple_cmd(OBEX_OP_DISCONNECT, &mut dob) {
                        if let Ok(rn) = rfcomm_encode_frame(self.rfcomm_dlci, true, RFCOMM_FRAME_UIH, false, &dob[..ol], &mut rbuf) {
                            if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                                let _ = self.queue_tx_pdu(&tx[..ln]);
                            }
                        }
                    }
                    self.state = BtOppState::ObexDisconnecting;
                    return BtOppEvent::TxConfirmedCompleted;
                }
                let err = match rsp {
                    OBEX_RSP_FORBIDDEN => BtProtocolError::PeerDeclined,
                    OBEX_RSP_INSUFFICIENT_STORAGE => BtProtocolError::InsufficientStorage,
                    OBEX_RSP_UNSUPPORTED_MEDIA => BtProtocolError::UnsupportedFormat,
                    other => BtProtocolError::InvalidObexResponse(other),
                };
                self.state = BtOppState::Failed(err);
                return BtOppEvent::Error(err);
            }
            BtOppState::ObexDisconnecting => {
                if let Ok(OBEX_RSP_OK) = obex_decode_rsp(obex) {
                    if let Ok(rn) = rfcomm_encode_frame(0, true, RFCOMM_FRAME_DISC, true, &[], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                }
                BtOppEvent::None
            }
            _ => BtOppEvent::None,
        }
    }

    fn handle_obex_server_rx(&mut self, obex: &[u8]) -> BtOppEvent {
        if obex.is_empty() {
            return BtOppEvent::Error(BtProtocolError::MalformedFrame);
        }
        let op = obex[0];
        let mut tx = [0u8; L2CAP_MAX_PDU];
        let mut rbuf = [0u8; 64];

        match op {
            OBEX_OP_CONNECT => {
                let (_, peer_max) = match obex_decode_connect_packet(obex) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = self.send_obex_server_rsp(OBEX_RSP_BAD_REQUEST);
                        self.state = BtOppState::Failed(e);
                        return BtOppEvent::Error(e);
                    }
                };
                self.obex_max_pkt = peer_max.min(OBEX_MAX_LOCAL_PKT);
                let mut rsp = [0u8; 16];
                if let Ok(ol) = obex_encode_connect_rsp(OBEX_RSP_OK, self.obex_max_pkt, &mut rsp) {
                    if let Ok(rn) = rfcomm_encode_frame(self.rfcomm_dlci, false, RFCOMM_FRAME_UIH, false, &rsp[..ol], &mut rbuf) {
                        if let Ok(ln) = l2cap_encode_pdu(self.peer_rfcomm_cid, &rbuf[..rn], &mut tx) {
                            let _ = self.queue_tx_pdu(&tx[..ln]);
                        }
                    }
                }
                BtOppEvent::None
            }
            OBEX_OP_PUT | OBEX_OP_PUT_FINAL => {
                let parsed = match obex_decode_put_req(obex) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = self.send_obex_server_rsp(OBEX_RSP_BAD_REQUEST);
                        self.state = BtOppState::Failed(e);
                        return BtOppEvent::Error(e);
                    }
                };
                if parsed.has_name {
                    let nb = parsed.name_str().as_bytes();
                    let nl = nb.len().min(self.rx_raw_filename.len());
                    self.rx_raw_filename[..nl].copy_from_slice(&nb[..nl]);
                    self.rx_raw_filename_len = nl;
                }
                if parsed.has_mime {
                    self.rx_mime[..parsed.mime_len].copy_from_slice(&parsed.mime[..parsed.mime_len]);
                    self.rx_mime_len = parsed.mime_len;
                }
                if parsed.total_length.is_some() {
                    self.rx_expected_bytes = parsed.total_length;
                }
                let blen = parsed.body.len().min(self.rx_staging_buf.len());
                self.rx_staging_buf[..blen].copy_from_slice(&parsed.body[..blen]);
                self.rx_staging_len = blen;
                self.rx_bytes_received = self.rx_bytes_received.saturating_add(blen as u32);
                self.rx_final_chunk_seen = parsed.is_final || parsed.is_end_of_body;

                if self.rx_consent_decided.is_none() {
                    self.state = BtOppState::RxAwaitingConsent;
                    return BtOppEvent::IncomingConsentNeeded;
                }
                if self.rx_consent_decided == Some(false) {
                    let _ = self.send_obex_server_rsp(OBEX_RSP_FORBIDDEN);
                    self.state = BtOppState::Failed(BtProtocolError::PeerDeclined);
                    return BtOppEvent::Error(BtProtocolError::PeerDeclined);
                }
                if blen > 0 {
                    self.state = BtOppState::RxReceivingChunks;
                    return BtOppEvent::RxChunkAvailable(blen);
                }
                if self.rx_final_chunk_seen {
                    self.state = BtOppState::RxFinalizingStorage;
                    return BtOppEvent::RxCompleteCommitNeeded;
                }
                let _ = self.send_obex_server_rsp(OBEX_RSP_CONTINUE);
                BtOppEvent::None
            }
            OBEX_OP_ABORT => {
                let _ = self.send_obex_server_rsp(OBEX_RSP_OK);
                self.state = BtOppState::Cancelled;
                BtOppEvent::Cancelled
            }
            OBEX_OP_DISCONNECT => {
                let _ = self.send_obex_server_rsp(OBEX_RSP_OK);
                BtOppEvent::None
            }
            _ => {
                let _ = self.send_obex_server_rsp(OBEX_RSP_BAD_REQUEST);
                BtOppEvent::Error(BtProtocolError::InvalidObexResponse(op))
            }
        }
    }
}
