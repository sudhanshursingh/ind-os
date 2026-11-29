//! Ind OS Core Foundation Library (libindus / indus-core)
//!
//! Constitutional References:
//! - REQ-USE-202: Core libraries: alloc, collections, IPC bindings with capability-first ergonomics (no_std-friendly)
//! - INV-LIB-001: Safe Bounded no_std Allocation & Collections
//! - INV-LIB-002: Capability-First IPC Ergonomics with Zero Ambient Authority
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

#![no_std]

pub mod alloc;
pub mod collections;
pub mod el0_abi;
pub mod ipc;

pub use alloc::{AllocError, UserHeapAllocator, USER_HEAP_SIZE};
pub use collections::{CollectionError, RingBuffer, StaticMap, StaticString, StaticVec};
pub use ipc::{
    CapabilityToken, IpcChannel, IpcClient, IpcError, IpcMessage,
    CAP_RIGHTS_DELEGATE, CAP_RIGHTS_READ, CAP_RIGHTS_REVOKE, CAP_RIGHTS_WRITE,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_lib_001_heap_and_collections() {
        let mut heap = UserHeapAllocator::new();
        let off1 = heap.allocate(100, 16).unwrap();
        assert_eq!(off1 % 16, 0);
        let off2 = heap.allocate(32, 32).unwrap();
        assert_eq!(off2 % 32, 0);
        assert!(heap.allocate(USER_HEAP_SIZE, 8).is_err());
        assert_eq!(heap.allocate(8, 3), Err(AllocError::InvalidAlignment));
        heap.reset();
        assert_eq!(heap.allocated_bytes(), 0);

        let mut vec = StaticVec::<u32, 4>::new();
        for i in 0..4 {
            vec.push(i * 10).unwrap();
        }
        assert_eq!(vec.push(99), Err(CollectionError::CapacityExceeded));
        assert_eq!(vec.pop(), Some(30));

        let mut ring = RingBuffer::<u32, 2>::new();
        ring.push(1).unwrap();
        ring.push(2).unwrap();
        assert_eq!(ring.push(3), Err(CollectionError::CapacityExceeded));
        assert_eq!(ring.pop(), Some(1));
        ring.push(3).unwrap();
        assert_eq!(ring.pop(), Some(2));
        assert_eq!(ring.pop(), Some(3));
        assert_eq!(ring.pop(), None);
    }

    #[test]
    fn test_inv_lib_002_ipc_capability_attenuation() {
        let rw = CapabilityToken::new(7, CAP_RIGHTS_READ | CAP_RIGHTS_WRITE);
        let ro = rw.attenuate(CAP_RIGHTS_READ | CAP_RIGHTS_DELEGATE).unwrap();
        assert!(ro.can_read());
        assert!(!ro.can_write());
        assert!(!ro.can_delegate());

        let ro_client = IpcClient::new(10, ro);
        let req = IpcMessage::new(1, 5).with_payload(b"ping").unwrap();
        let mut resp = IpcMessage::new(0, 0);
        assert_eq!(ro_client.call(&req, &mut resp), Err(IpcError::PermissionDenied));

        let rw_client = IpcClient::new(10, rw);
        let mut ch = IpcChannel::new(rw_client);
        let mut reply = [0u8; 8];
        let n = ch.request(b"hello", &mut reply).unwrap();
        assert_eq!(n, 1);
        assert_eq!(reply[0], 0xAA);
    }
}
