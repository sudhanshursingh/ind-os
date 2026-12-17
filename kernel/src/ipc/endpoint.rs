//! Synchronous IPC Endpoints, Multi-Waiter FIFO Queues & Rendezvous Transfer (`M4`)
//! Compliant with Bible §8.8 / §10 and Machine Invariant INV-IPC-001 (Bounded Latency Synchronous IPC).

use alloc::vec::Vec;
use crate::capability::{CapHandle, CapRights, CapTable, Capability};
use crate::syscall::{EBADF, ENOMEM, EPERM, ETIMEDOUT};
use crate::task::ProcessId;

pub type EndpointId = u32;
pub const MAX_ENDPOINTS: usize = 64;

pub const IPC_TIMEOUT_INFINITE: u64 = u64::MAX;
pub const IPC_TIMEOUT_NONBLOCK: u64 = 0;

/// Inline Fast-Path Capability Validation Cache for Sub-10us IPC (INV-IPC-002)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapFastCache {
    pub cached_handle: CapHandle,
    pub cached_rights: CapRights,
    pub cached_badge: u64,
}

impl CapFastCache {
    pub const fn empty() -> Self {
        Self {
            cached_handle: CapHandle::MAX,
            cached_rights: CapRights::from_bits(0),
            cached_badge: 0,
        }
    }

    /// Fast-path capability check against cached metadata
    pub fn validate_and_cache(
        &mut self,
        handle: CapHandle,
        required_rights: CapRights,
        cap_table: &CapTable,
    ) -> Result<u64, i64> {
        if self.cached_handle == handle {
            if self.cached_rights.contains(required_rights) {
                return Ok(self.cached_badge);
            } else {
                return Err(EPERM);
            }
        }

        let cap = cap_table.get(handle)?;
        if !cap.rights.contains(required_rights) {
            return Err(EPERM);
        }

        self.cached_handle = handle;
        self.cached_rights = cap.rights;
        self.cached_badge = cap.badge;
        Ok(self.cached_badge)
    }

    pub fn invalidate(&mut self) {
        self.cached_handle = CapHandle::MAX;
        self.cached_rights = CapRights::from_bits(0);
        self.cached_badge = 0;
    }

    pub fn invalidate_handle(&mut self, handle: CapHandle) {
        if self.cached_handle == handle {
            self.invalidate();
        }
    }
}

/// Synchronous register-based IPC message
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IpcMessage {
    pub label: u64,
    pub length: usize,
    pub data: [u64; 4],
    pub cap_transfer: Option<CapHandle>,
}

impl IpcMessage {
    pub const fn empty() -> Self {
        Self {
            label: 0,
            length: 0,
            data: [0; 4],
            cap_transfer: None,
        }
    }

    pub const fn new(label: u64, data: [u64; 4], cap_transfer: Option<CapHandle>) -> Self {
        Self {
            label,
            length: 4 * core::mem::size_of::<u64>(),
            data,
            cap_transfer,
        }
    }
}

/// Legacy single-slot summary (kept for `object::EndpointObject` compatibility)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointState {
    Idle,
    SenderWaiting {
        sender_pid: ProcessId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
    },
    ReceiverWaiting {
        receiver_pid: ProcessId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingSender {
    pub sender_pid: ProcessId,
    pub msg: IpcMessage,
    pub transferred_cap: Option<Capability>,
    pub ipc_seq: u64,
    pub is_call: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingReceiver {
    pub receiver_pid: ProcessId,
    pub ipc_seq: u64,
}

/// Synchronous IPC Endpoint with FIFO multi-waiter queues (`M4`)
pub struct IpcEndpoint {
    pub id: EndpointId,
    pub is_allocated: bool,
    pub sender_queue: Vec<WaitingSender>,
    pub receiver_queue: Vec<WaitingReceiver>,
}

impl IpcEndpoint {
    pub const fn empty(id: EndpointId) -> Self {
        Self {
            id,
            is_allocated: false,
            sender_queue: Vec::new(),
            receiver_queue: Vec::new(),
        }
    }
}

/// Result of an IPC Send operation
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcSendResult {
    RendezvousDelivered { receiver_pid: ProcessId },
    SenderQueued,
}

/// Result of an IPC Recv operation (simple)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcRecvResult {
    RendezvousReceived {
        sender_pid: ProcessId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
    },
    ReceiverQueued,
}

/// Extended IPC Recv result carrying optional CALL reply sequence for `ReplyAuthority`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcRecvExResult {
    RendezvousReceived {
        sender_pid: ProcessId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
        call_seq: Option<u64>,
    },
    ReceiverQueued,
}

/// Drained endpoint waiter metadata returned when an endpoint closes
pub struct ClosedEndpointWaiters {
    pub senders: Vec<WaitingSender>,
    pub receivers: Vec<WaitingReceiver>,
}

/// Global registry of IPC Endpoints
pub struct EndpointRegistry {
    endpoints: [IpcEndpoint; MAX_ENDPOINTS],
    total_messages_transferred: u64,
    total_rendezvous_events: u64,
}

impl EndpointRegistry {
    pub const fn new() -> Self {
        const INIT_EP: IpcEndpoint = IpcEndpoint::empty(0);
        let mut endpoints = [INIT_EP; MAX_ENDPOINTS];
        let mut i = 0;
        while i < MAX_ENDPOINTS {
            endpoints[i].id = i as EndpointId;
            i += 1;
        }

        Self {
            endpoints,
            total_messages_transferred: 0,
            total_rendezvous_events: 0,
        }
    }

    /// Allocates a new synchronous IPC endpoint
    pub fn create_endpoint(&mut self) -> Result<EndpointId, i64> {
        for i in 0..MAX_ENDPOINTS {
            if !self.endpoints[i].is_allocated {
                self.endpoints[i].is_allocated = true;
                self.endpoints[i].sender_queue.clear();
                self.endpoints[i].receiver_queue.clear();
                return Ok(i as EndpointId);
            }
        }
        Err(ENOMEM)
    }

    /// Destroys an endpoint, draining any waiting senders and receivers so callers can wake them with `ECONNREFUSED`.
    pub fn destroy_endpoint_drain(&mut self, ep_id: EndpointId) -> Result<ClosedEndpointWaiters, i64> {
        let idx = ep_id as usize;
        if idx >= MAX_ENDPOINTS || !self.endpoints[idx].is_allocated {
            return Err(EBADF);
        }
        self.endpoints[idx].is_allocated = false;
        let senders = core::mem::take(&mut self.endpoints[idx].sender_queue);
        let receivers = core::mem::take(&mut self.endpoints[idx].receiver_queue);
        Ok(ClosedEndpointWaiters { senders, receivers })
    }

    /// Releases an allocated endpoint
    pub fn destroy_endpoint(&mut self, ep_id: EndpointId) -> Result<(), i64> {
        let _ = self.destroy_endpoint_drain(ep_id)?;
        Ok(())
    }

    /// Removes a specific PID from all endpoint wait queues (on timeout or process exit).
    /// Returns any unsent transferred capabilities owned by removed waiting senders.
    pub fn cancel_pid(&mut self, pid: ProcessId) -> Vec<Option<Capability>> {
        let mut orphaned_caps = Vec::new();
        for ep in &mut self.endpoints {
            if !ep.is_allocated {
                continue;
            }
            let mut si = 0;
            while si < ep.sender_queue.len() {
                if ep.sender_queue[si].sender_pid == pid {
                    let removed = ep.sender_queue.remove(si);
                    orphaned_caps.push(removed.transferred_cap);
                } else {
                    si += 1;
                }
            }
            ep.receiver_queue.retain(|r| r.receiver_pid != pid);
        }
        orphaned_caps
    }

    pub fn send_ex(
        &mut self,
        sender_pid: ProcessId,
        ep_id: EndpointId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
        ipc_seq: u64,
        is_call: bool,
        nonblocking: bool,
    ) -> Result<IpcSendResult, i64> {
        let idx = ep_id as usize;
        if idx >= MAX_ENDPOINTS || !self.endpoints[idx].is_allocated {
            return Err(EBADF);
        }

        if !self.endpoints[idx].receiver_queue.is_empty() {
            let receiver = self.endpoints[idx].receiver_queue.remove(0);
            self.total_messages_transferred += 1;
            self.total_rendezvous_events += 1;
            Ok(IpcSendResult::RendezvousDelivered {
                receiver_pid: receiver.receiver_pid,
            })
        } else if nonblocking {
            Err(ETIMEDOUT)
        } else {
            self.endpoints[idx].sender_queue.push(WaitingSender {
                sender_pid,
                msg,
                transferred_cap,
                ipc_seq,
                is_call,
            });
            Ok(IpcSendResult::SenderQueued)
        }
    }

    pub fn recv_ex(
        &mut self,
        receiver_pid: ProcessId,
        ep_id: EndpointId,
        ipc_seq: u64,
        nonblocking: bool,
    ) -> Result<IpcRecvExResult, i64> {
        let idx = ep_id as usize;
        if idx >= MAX_ENDPOINTS || !self.endpoints[idx].is_allocated {
            return Err(EBADF);
        }

        if !self.endpoints[idx].sender_queue.is_empty() {
            let sender = self.endpoints[idx].sender_queue.remove(0);
            self.total_messages_transferred += 1;
            self.total_rendezvous_events += 1;
            Ok(IpcRecvExResult::RendezvousReceived {
                sender_pid: sender.sender_pid,
                msg: sender.msg,
                transferred_cap: sender.transferred_cap,
                call_seq: if sender.is_call { Some(sender.ipc_seq) } else { None },
            })
        } else if nonblocking {
            Err(ETIMEDOUT)
        } else {
            self.endpoints[idx].receiver_queue.push(WaitingReceiver {
                receiver_pid,
                ipc_seq,
            });
            Ok(IpcRecvExResult::ReceiverQueued)
        }
    }

    /// Performs synchronous send on the specified endpoint (multi-waiter FIFO)
    pub fn send(
        &mut self,
        sender_pid: ProcessId,
        ep_id: EndpointId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
    ) -> Result<IpcSendResult, i64> {
        self.send_ex(sender_pid, ep_id, msg, transferred_cap, 0, false, false)
    }

    /// Performs synchronous receive on the specified endpoint (multi-waiter FIFO)
    pub fn recv(
        &mut self,
        receiver_pid: ProcessId,
        ep_id: EndpointId,
    ) -> Result<IpcRecvResult, i64> {
        match self.recv_ex(receiver_pid, ep_id, 0, false)? {
            IpcRecvExResult::RendezvousReceived {
                sender_pid,
                msg,
                transferred_cap,
                ..
            } => Ok(IpcRecvResult::RendezvousReceived {
                sender_pid,
                msg,
                transferred_cap,
            }),
            IpcRecvExResult::ReceiverQueued => Ok(IpcRecvResult::ReceiverQueued),
        }
    }

    /// Performs timed synchronous send on the specified endpoint (INV-IPC-004)
    pub fn send_timed(
        &mut self,
        sender_pid: ProcessId,
        ep_id: EndpointId,
        msg: IpcMessage,
        transferred_cap: Option<Capability>,
        timeout_ticks: u64,
    ) -> Result<IpcSendResult, i64> {
        self.send_ex(
            sender_pid,
            ep_id,
            msg,
            transferred_cap,
            0,
            false,
            timeout_ticks == IPC_TIMEOUT_NONBLOCK,
        )
    }

    /// Performs timed synchronous receive on the specified endpoint (INV-IPC-004)
    pub fn recv_timed(
        &mut self,
        receiver_pid: ProcessId,
        ep_id: EndpointId,
        timeout_ticks: u64,
    ) -> Result<IpcRecvResult, i64> {
        match self.recv_ex(receiver_pid, ep_id, 0, timeout_ticks == IPC_TIMEOUT_NONBLOCK)? {
            IpcRecvExResult::RendezvousReceived {
                sender_pid,
                msg,
                transferred_cap,
                ..
            } => Ok(IpcRecvResult::RendezvousReceived {
                sender_pid,
                msg,
                transferred_cap,
            }),
            IpcRecvExResult::ReceiverQueued => Ok(IpcRecvResult::ReceiverQueued),
        }
    }

    pub fn waiter_counts(&self, ep_id: EndpointId) -> Option<(usize, usize)> {
        let ep = self.endpoints.get(ep_id as usize)?;
        if !ep.is_allocated {
            return None;
        }
        Some((ep.sender_queue.len(), ep.receiver_queue.len()))
    }

    /// Direct cross-process synchronous transfer helper with monotonic rights attenuation (INV-CAP-001)
    pub fn rendezvous_transfer_attenuated(
        &mut self,
        sender_pid: ProcessId,
        sender_table: &CapTable,
        _receiver_pid: ProcessId,
        receiver_table: &mut CapTable,
        ep_id: EndpointId,
        msg: IpcMessage,
        target_rights: Option<CapRights>,
    ) -> Result<(IpcMessage, Option<CapHandle>), i64> {
        let idx = ep_id as usize;
        if idx >= MAX_ENDPOINTS || !self.endpoints[idx].is_allocated {
            return Err(EBADF);
        }

        let mut received_cap_handle = None;
        let transferred_cap = if let Some(cap_slot) = msg.cap_transfer {
            let cap = sender_table.get(cap_slot)?;
            if !cap.rights.contains(CapRights::GRANT) {
                return Err(EPERM);
            }
            let rights = if let Some(att_rights) = target_rights {
                if !cap.rights.can_attenuate_to(att_rights) {
                    return Err(EPERM);
                }
                att_rights
            } else {
                cap.rights
            };
            let mut attenuated_cap = *cap;
            attenuated_cap.rights = rights;
            attenuated_cap.parent_pid = Some(sender_pid);
            attenuated_cap.parent_handle = Some(cap_slot);
            Some(attenuated_cap)
        } else {
            None
        };

        if let Some(cap) = transferred_cap {
            let new_handle = receiver_table.insert(cap)?;
            received_cap_handle = Some(new_handle);
        }

        self.total_messages_transferred += 1;
        self.total_rendezvous_events += 1;

        Ok((msg, received_cap_handle))
    }

    pub fn rendezvous_transfer(
        &mut self,
        sender_pid: ProcessId,
        sender_table: &CapTable,
        receiver_pid: ProcessId,
        receiver_table: &mut CapTable,
        ep_id: EndpointId,
        msg: IpcMessage,
    ) -> Result<(IpcMessage, Option<CapHandle>), i64> {
        self.rendezvous_transfer_attenuated(
            sender_pid,
            sender_table,
            receiver_pid,
            receiver_table,
            ep_id,
            msg,
            None,
        )
    }

    pub fn metrics(&self) -> (u64, u64) {
        (self.total_messages_transferred, self.total_rendezvous_events)
    }
}
