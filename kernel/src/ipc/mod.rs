//! Inter-Process Communication (IPC) Subsystem for IndK
//! Implements synchronous rendezvous endpoints, rights transfer, notifications,
//! and deadlines/timeouts per Bible §8.9 / §10 and INDOS-SPEC-IPC-02.

pub mod endpoint;
pub mod notification;
pub mod tests;

pub use endpoint::{
    CapFastCache, ClosedEndpointWaiters, EndpointId, EndpointRegistry, EndpointState,
    IpcEndpoint, IpcMessage, IpcRecvExResult, IpcRecvResult, IpcSendResult, WaitingReceiver,
    WaitingSender, IPC_TIMEOUT_INFINITE, IPC_TIMEOUT_NONBLOCK, MAX_ENDPOINTS,
};
pub use notification::{
    NotificationId, NotificationObject, NotificationRegistry, NotificationState, NotificationWaiter,
    NotifyWaitResult, MAX_NOTIFICATIONS,
};
pub use tests::run_ipc_core_tests;

use crate::sync::{LockRank, Spinlock};

/// Global Endpoint Registry protected by ranked IRQ-safe spinlock
pub static ENDPOINT_REGISTRY: Spinlock<EndpointRegistry> =
    Spinlock::new_ranked(EndpointRegistry::new(), LockRank::EndpointRegistry, true);

/// Global Asynchronous Notification Registry protected by ranked IRQ-safe spinlock
pub static NOTIFICATION_REGISTRY: Spinlock<NotificationRegistry> =
    Spinlock::new_ranked(NotificationRegistry::new(), LockRank::NotificationRegistry, true);
