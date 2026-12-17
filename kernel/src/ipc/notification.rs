//! Asynchronous Notifications with Blocking Waiter Wakeup (`M4`)
//! Implements 64-bit atomic bitmask signaling, coalescing, and multi-waiter FIFO wakeups.

use alloc::vec::Vec;
use crate::syscall::{EBADF, ENOMEM, ETIMEDOUT};
use crate::task::ProcessId;

pub type NotificationId = u32;
pub const MAX_NOTIFICATIONS: usize = 64;

/// Notification Object State (legacy summary preserved)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationState {
    Idle,
    Waiting { receiver_pid: ProcessId },
    Signaled { bitmask: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotificationWaiter {
    pub receiver_pid: ProcessId,
    pub clear_mask: u64,
    pub ipc_seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyWaitResult {
    Delivered(u64),
    Queued,
}

/// Asynchronous Notification Object
pub struct NotificationObject {
    pub id: NotificationId,
    pub pending_bits: u64,
    pub waiters: Vec<NotificationWaiter>,
    pub is_allocated: bool,
    pub signal_count: u64,
}

impl NotificationObject {
    pub const fn empty(id: NotificationId) -> Self {
        Self {
            id,
            pending_bits: 0,
            waiters: Vec::new(),
            is_allocated: false,
            signal_count: 0,
        }
    }
}

/// Global registry for Asynchronous Notifications
pub struct NotificationRegistry {
    notifications: [NotificationObject; MAX_NOTIFICATIONS],
    total_signals: u64,
}

impl NotificationRegistry {
    pub const fn new() -> Self {
        const INIT_NOTIF: NotificationObject = NotificationObject::empty(0);
        let mut notifications = [INIT_NOTIF; MAX_NOTIFICATIONS];
        let mut i = 0;
        while i < MAX_NOTIFICATIONS {
            notifications[i].id = i as NotificationId;
            i += 1;
        }

        Self {
            notifications,
            total_signals: 0,
        }
    }

    pub fn create_notification(&mut self) -> Result<NotificationId, i64> {
        for i in 0..MAX_NOTIFICATIONS {
            if !self.notifications[i].is_allocated {
                self.notifications[i].is_allocated = true;
                self.notifications[i].pending_bits = 0;
                self.notifications[i].waiters.clear();
                self.notifications[i].signal_count = 0;
                return Ok(i as NotificationId);
            }
        }
        Err(ENOMEM)
    }

    /// Destroys an existing notification object and returns any waiting PIDs to wake with `EBADF`.
    pub fn destroy_notification_drain(&mut self, notif_id: NotificationId) -> Result<Vec<NotificationWaiter>, i64> {
        let idx = notif_id as usize;
        if idx >= MAX_NOTIFICATIONS || !self.notifications[idx].is_allocated {
            return Err(EBADF);
        }
        self.notifications[idx].is_allocated = false;
        self.notifications[idx].pending_bits = 0;
        Ok(core::mem::take(&mut self.notifications[idx].waiters))
    }

    pub fn destroy_notification(&mut self, notif_id: NotificationId) -> Result<(), i64> {
        let _ = self.destroy_notification_drain(notif_id)?;
        Ok(())
    }

    /// Signals `bits` into the notification object, waking any matching waiting processes in FIFO order
    /// and coalescing remaining bits atomically into `pending_bits` (INV-IPC-003).
    pub fn signal_and_collect_wakes(
        &mut self,
        notif_id: NotificationId,
        bits: u64,
    ) -> Result<Vec<(ProcessId, u64, u64)>, i64> {
        let idx = notif_id as usize;
        if idx >= MAX_NOTIFICATIONS || !self.notifications[idx].is_allocated {
            return Err(EBADF);
        }

        self.total_signals += 1;
        let obj = &mut self.notifications[idx];
        obj.signal_count += 1;
        obj.pending_bits |= bits;

        let mut woken = Vec::new();
        let mut wi = 0;
        while wi < obj.waiters.len() {
            let w = obj.waiters[wi];
            let effective_mask = if w.clear_mask == 0 { u64::MAX } else { w.clear_mask };
            let matched = obj.pending_bits & effective_mask;
            if matched != 0 {
                obj.pending_bits &= !effective_mask;
                obj.waiters.remove(wi);
                woken.push((w.receiver_pid, w.ipc_seq, matched));
            } else {
                wi += 1;
            }
        }
        Ok(woken)
    }

    /// Signals a notification object (unit-test compatible wrapper)
    pub fn signal(&mut self, notif_id: NotificationId, bits: u64) -> Result<(), i64> {
        let _ = self.signal_and_collect_wakes(notif_id, bits)?;
        Ok(())
    }

    /// Polls a notification non-blockingly, returning and clearing any pending bitmask
    pub fn poll(&mut self, notif_id: NotificationId) -> Result<u64, i64> {
        let idx = notif_id as usize;
        if idx >= MAX_NOTIFICATIONS || !self.notifications[idx].is_allocated {
            return Err(EBADF);
        }
        let bits = self.notifications[idx].pending_bits;
        self.notifications[idx].pending_bits = 0;
        Ok(bits)
    }

    /// Waits on or queues onto a notification (`SYS_NOTIFY_WAIT` syscall backend)
    pub fn wait_or_queue(
        &mut self,
        receiver_pid: ProcessId,
        notif_id: NotificationId,
        clear_mask: u64,
        ipc_seq: u64,
        nonblocking: bool,
    ) -> Result<NotifyWaitResult, i64> {
        let idx = notif_id as usize;
        if idx >= MAX_NOTIFICATIONS || !self.notifications[idx].is_allocated {
            return Err(EBADF);
        }

        let obj = &mut self.notifications[idx];
        let effective_mask = if clear_mask == 0 { u64::MAX } else { clear_mask };
        let delivered = obj.pending_bits & effective_mask;
        if delivered != 0 {
            obj.pending_bits &= !effective_mask;
            return Ok(NotifyWaitResult::Delivered(delivered));
        }

        if nonblocking {
            return Ok(NotifyWaitResult::Delivered(0));
        }

        obj.waiters.push(NotificationWaiter {
            receiver_pid,
            clear_mask,
            ipc_seq,
        });
        Ok(NotifyWaitResult::Queued)
    }

    /// Synchronous unit-test `wait` helper preserving immediate `ETIMEDOUT` return when unsignaled.
    pub fn wait(
        &mut self,
        receiver_pid: ProcessId,
        notif_id: NotificationId,
        clear_mask: u64,
        timeout_ticks: u64,
    ) -> Result<u64, i64> {
        let idx = notif_id as usize;
        if idx >= MAX_NOTIFICATIONS || !self.notifications[idx].is_allocated {
            return Err(EBADF);
        }

        let obj = &mut self.notifications[idx];
        let effective_mask = if clear_mask == 0 { u64::MAX } else { clear_mask };
        let delivered = obj.pending_bits & effective_mask;
        if delivered != 0 {
            obj.pending_bits &= !effective_mask;
            return Ok(delivered);
        }

        let _ = receiver_pid;
        if timeout_ticks == 0 {
            Ok(0)
        } else {
            Err(ETIMEDOUT)
        }
    }

    pub fn cancel_pid(&mut self, pid: ProcessId) {
        for n in &mut self.notifications {
            if n.is_allocated {
                n.waiters.retain(|w| w.receiver_pid != pid);
            }
        }
    }

    pub fn waiter_count(&self, notif_id: NotificationId) -> Option<usize> {
        let obj = self.notifications.get(notif_id as usize)?;
        if !obj.is_allocated {
            return None;
        }
        Some(obj.waiters.len())
    }

    pub fn total_signals(&self) -> u64 {
        self.total_signals
    }
}
