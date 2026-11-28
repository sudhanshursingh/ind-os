//! Device drivers for IndK Microkernel

pub mod gicv2;
pub mod gicv3;
pub mod pl011;
pub mod timer;

pub use gicv2::{GicV2, GIC, SPURIOUS_IRQ};
pub use gicv3::{
    activate_gicv3_ns_group1, acknowledge_irq_ns, active_timer_irq, arm_verified_timer_and_unmask,
    disable_irq_lockfree, end_of_interrupt_ns, is_irq_dispatch_ready,
    probe_timer_ppi_via_ispendr0, GicIdentVerdict, GICV3_REPORT,
};
pub use pl011::Pl011Uart;
pub use timer::{TIMER_IRQ, DEFAULT_TICK_HZ};
