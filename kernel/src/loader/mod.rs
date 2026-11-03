//! Executable Binary Loaders for IndK
//! Supports native INDBIN (ADR-001) format and clean-room executable parsing.

pub mod indbin;

pub use indbin::{
    build_indbin_image, get_alpha_user_code, get_beta_user_code, get_native_init_code,
    get_native_service_code, get_sp42_cpu_worker_code, get_sp42_fault_worker_code,
    get_sp42_init_code, get_sp42_lifecycle_worker_code, get_sp42_service_code,
    get_sp43_policy_worker_code, get_sp44_consent_worker_code, get_sp45_memory_worker_code,
    get_sp46_explain_worker_code, get_sp47_feedback_worker_code,
    get_sp48_sentinel_worker_code, get_sp49_quality_worker_code, get_sp50_redteam_worker_code,
    get_sp51_net_worker_code, get_sp52_tls_worker_code, get_sp53_netservice_worker_code,
    get_sp54_update_worker_code, get_sp55_ceremony_worker_code, get_sp56_leak_worker_code,
    get_sp57_interop_worker_code, get_sp58_soak_worker_code,
    get_sp59_reliability_worker_code, get_sp60_compositor_worker_code,
    get_sp61_shell_worker_code, get_sp62_intent_worker_code,
    get_sp63_app_worker_code, load_indbin, validate_indbin,
    parse_header, IndbinHeader, LoaderError, DEFAULT_USER_STACK_SIZE, HELLO_USER_CODE,
    INDBIN_MAGIC, INDBIN_VERSION, USER_STACK_TOP,
};
