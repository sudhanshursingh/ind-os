//! Process Abstraction & Control Block (PCB) for IndK
//! Implements per-process execution state, register contexts, IPC reply/wait state,
//! and memory space binding per Bible §8.8 (`M4` Complete).

use crate::capability::CapTable;
use crate::loader::indbin::{load_indbin, LoaderError};
use crate::mm::address_space::AddressSpace;

pub type ProcessId = u32;

/// Default permission bitmap allowing standard system calls (0..63)
pub const DEFAULT_SYSCALL_MASK: u64 = 0xFFFF_FFFF_FFFF_FFFF;

/// Process lifecycle state
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessState {
    Ready,
    Running,
    Blocked,
    Exited(i32),
}

/// Kernel one-shot reply capability bound to a servicing thread (`SYS_IPC_CALL` / `SYS_IPC_REPLY`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplyAuthority {
    pub client_pid: ProcessId,
    pub expected_seq: u64,
    pub ep_id: u32,
}

/// Explicit kernel-side blocking reason while a process sits in `blocked_queue`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcBlockState {
    None,
    EndpointSend { ep_id: u32, seq: u64 },
    EndpointRecv { ep_id: u32, seq: u64, out_buf: usize },
    EndpointCall { ep_id: u32, seq: u64, out_buf: usize },
    WaitingForReply { seq: u64, out_buf: usize },
    NotifyWait { notif_id: u32, seq: u64, out_buf: usize },
    WaitPid { target_child_pid: ProcessId, out_status_va: usize },
}

/// AArch64 User Execution Context (saved across EL0 <-> EL1 transitions)
/// Strictly 16-byte aligned, 288 bytes total size.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug)]
pub struct UserContext {
    pub x: [u64; 31],    // x0..x30 (248 bytes)
    pub sp_el0: u64,     // User stack pointer (offset 248)
    pub elr_el1: u64,    // User program counter (offset 256)
    pub spsr_el1: u64,   // User processor state (offset 264)
    pub esr_el1: u64,    // Exception syndrome (offset 272)
    pub _pad: u64,       // 16-byte alignment pad (offset 280)
}

impl UserContext {
    pub const fn empty() -> Self {
        Self {
            x: [0; 31],
            sp_el0: 0,
            elr_el1: 0,
            spsr_el1: 0, // EL0t with all interrupts unmasked
            esr_el1: 0,
            _pad: 0,
        }
    }
}

/// AArch64 Kernel Callee-Saved Context for user execution trampolines
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct KernelContext {
    pub x19: u64,
    pub x20: u64,
    pub x21: u64,
    pub x22: u64,
    pub x23: u64,
    pub x24: u64,
    pub x25: u64,
    pub x26: u64,
    pub x27: u64,
    pub x28: u64,
    pub x29: u64, // Frame pointer (fp)
    pub x30: u64, // Link register (lr)
    pub sp: u64,  // Kernel stack pointer
    pub _pad: [u64; 3], // Pad to multiple of 16 bytes
}

/// Process Control Block (PCB)
pub struct Process {
    pub pid: ProcessId,
    pub parent_pid: Option<ProcessId>,
    pub name: &'static str,
    pub state: ProcessState,
    pub priority: crate::task::scheduler::Priority,
    pub address_space: AddressSpace,
    pub context: UserContext,
    pub exit_code: Option<i32>,
    pub cap_table: CapTable,
    pub syscall_mask: u64, // Per-process syscall permission bitmap (Bible §8.8 / SP-13)
    pub is_sandboxed: bool, // True for manifest-gated untrusted app sandboxes, False for trusted system runtime
    pub ipc_seq: u64,
    pub ipc_block_state: IpcBlockState,
    pub ipc_deadline_tick: Option<u64>,
    pub reply_target: Option<ReplyAuthority>,
    pub cpu_affinity: u8,
    pub last_cpu: u8,
}

impl Process {
    /// Creates and initializes a new user process from an INDBIN executable image
    pub fn create_from_indbin(
        pid: ProcessId,
        name: &'static str,
        image: &[u8],
    ) -> Result<Self, LoaderError> {
        let mut address_space = AddressSpace::new_alloc_asid()?;
        let (entry_point, stack_top) = match load_indbin(&mut address_space, image) {
            Ok(res) => res,
            Err(e) => {
                address_space.destroy();
                return Err(e);
            }
        };

        let mut context = UserContext::empty();
        context.elr_el1 = entry_point as u64;
        context.sp_el0 = stack_top as u64;
        context.spsr_el1 = 0x0000_0000; // EL0t execution mode

        Ok(Self {
            pid,
            parent_pid: None,
            name,
            state: ProcessState::Ready,
            priority: crate::task::scheduler::Priority::Normal,
            address_space,
            context,
            exit_code: None,
            cap_table: CapTable::new(),
            syscall_mask: DEFAULT_SYSCALL_MASK,
            is_sandboxed: false,
            ipc_seq: 0,
            ipc_block_state: IpcBlockState::None,
            ipc_deadline_tick: None,
            reply_target: None,
            cpu_affinity: 0xFF,
            last_cpu: 0,
        })
    }

    /// Forks this process with Copy-on-Write (`PTE_COW`) address-space cloning.
    /// Child receives `x[0] = 0` return register and clean IPC/wait state.
    pub fn fork_cow(
        &mut self,
        child_pid: ProcessId,
        name: &'static str,
    ) -> Result<Self, crate::mm::MemoryError> {
        let address_space = self.address_space.clone_cow()?;
        let mut child_ctx = self.context;
        child_ctx.x[0] = 0;

        Ok(Self {
            pid: child_pid,
            parent_pid: Some(self.pid),
            name,
            state: ProcessState::Ready,
            priority: self.priority,
            address_space,
            context: child_ctx,
            exit_code: None,
            cap_table: CapTable::new(),
            syscall_mask: self.syscall_mask,
            is_sandboxed: self.is_sandboxed,
            ipc_seq: 0,
            ipc_block_state: IpcBlockState::None,
            ipc_deadline_tick: None,
            reply_target: None,
            cpu_affinity: self.cpu_affinity,
            last_cpu: self.last_cpu,
        })
    }

    pub fn set_priority(&mut self, priority: crate::task::scheduler::Priority) {
        self.priority = priority;
    }

    pub fn is_exited(&self) -> bool {
        matches!(self.state, ProcessState::Exited(_))
    }
}
