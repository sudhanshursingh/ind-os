//! Executable Binary Loaders for IndK
//! Supports native INDBIN (ADR-001) format and clean-room executable parsing.

pub mod indbin;

pub use indbin::{
    build_indbin_image, get_alpha_user_code, get_beta_user_code, get_m3_cow_worker_code,
    get_m5_el0_coexist_worker_code, get_m6_smp_el0_worker_code, get_m7_storage_el0_worker_code,
    get_native_init_code,
    get_native_service_code, get_sp42_cpu_worker_code, get_sp42_fault_worker_code,
    get_sp42_init_code, get_sp42_lifecycle_worker_code, get_sp42_service_code, load_indbin,
    validate_indbin, parse_header, IndbinHeader, LoaderError, DEFAULT_USER_STACK_SIZE,
    HELLO_USER_CODE, INDBIN_MAGIC, INDBIN_VERSION, USER_STACK_TOP,
};
