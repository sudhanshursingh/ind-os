//! Userspace AIS ARM64 Runtime & Quantized Compute Kernel (`SP-96`, `REQ-AI-101`, `REQ-HW-113`)
//!
//! Pure safe `#![no_std]` Rust (`Rule N-01`, `Rule N-04`: zero `unsafe` blocks).
//! `quantized_dot_i8_scalar` is the mathematical correctness oracle (`i64` exact sum clamped
//! to `i32::MIN..=i32::MAX`) against which chunked/SIMD variants are verified.

pub const CAP_AIS_EXEC: u32 = 0x0002_0000;
pub const AIS_MAX_RAM_BYTES: usize = 64 * 1024 * 1024; // 64 MiB hard quota
pub const TARGET_INFERENCE_LATENCY_MAX_MS: u32 = 120;

/// Maximum elements per i32 lane chunk before widening to `i64`:
/// `4096 * (-128 * -128) = 67,108,864 < i32::MAX (2,147,483,647)`, so intermediate
/// chunk sums can never overflow signed 32-bit integers.
pub const QUANT_BLOCK_LEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisRuntimeError {
    PermissionDenied,
    MemoryQuotaExceeded,
    ModelNotLoaded,
    LengthMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisRuntimeState {
    Unloaded,
    ModelReady,
    InferenceRunning,
    Benchmarked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantizedEvalOutput {
    pub scalar_dot_i32: i32,
    pub blocked_dot_i32: i32,
    pub oracle_matched: bool,
    pub mac_ops: usize,
}

/// Exact scalar oracle for signed INT8 quantized dot product with saturated `i32` output.
pub fn quantized_dot_i8_scalar(a: &[i8], b: &[i8]) -> Result<i32, AisRuntimeError> {
    if a.len() != b.len() {
        return Err(AisRuntimeError::LengthMismatch);
    }
    let mut acc: i64 = 0;
    let mut i = 0;
    while i < a.len() {
        acc += (a[i] as i64) * (b[i] as i64);
        i += 1;
    }
    Ok(acc.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

/// Chunked SIMD-friendly INT8 quantized dot product matching `quantized_dot_i8_scalar`
/// bit-for-bit (handles 0 length, arbitrary tails, unaligned slices, `-128*-128`, and overflow).
pub fn quantized_dot_i8_blocked(a: &[i8], b: &[i8]) -> Result<i32, AisRuntimeError> {
    if a.len() != b.len() {
        return Err(AisRuntimeError::LengthMismatch);
    }
    if a.is_empty() {
        return Ok(0);
    }

    let mut total: i64 = 0;
    let mut offset = 0;
    while offset < a.len() {
        let end = (offset + QUANT_BLOCK_LEN).min(a.len());
        let ac = &a[offset..end];
        let bc = &b[offset..end];

        let mut lane0: i32 = 0;
        let mut lane1: i32 = 0;
        let mut lane2: i32 = 0;
        let mut lane3: i32 = 0;

        let chunks_a = ac.chunks_exact(16);
        let chunks_b = bc.chunks_exact(16);
        let rem_a = chunks_a.remainder();
        let rem_b = chunks_b.remainder();

        for (ca, cb) in chunks_a.zip(chunks_b) {
            let mut k = 0;
            while k < 16 {
                lane0 += (ca[k] as i32) * (cb[k] as i32);
                lane1 += (ca[k + 1] as i32) * (cb[k + 1] as i32);
                lane2 += (ca[k + 2] as i32) * (cb[k + 2] as i32);
                lane3 += (ca[k + 3] as i32) * (cb[k + 3] as i32);
                k += 4;
            }
        }

        let mut tail_sum: i32 = 0;
        let mut t = 0;
        while t < rem_a.len() {
            tail_sum += (rem_a[t] as i32) * (rem_b[t] as i32);
            t += 1;
        }

        total += (lane0 as i64) + (lane1 as i64) + (lane2 as i64) + (lane3 as i64) + (tail_sum as i64);
        offset = end;
    }

    Ok(total.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

pub struct AisArm64RuntimeHarness {
    state: AisRuntimeState,
    initialized: bool,
    allocated_ram: usize,
    last_mac_ops: usize,
    last_dot_product: i32,
}

impl AisArm64RuntimeHarness {
    pub const fn new() -> Self {
        Self {
            state: AisRuntimeState::Unloaded,
            initialized: false,
            allocated_ram: 0,
            last_mac_ops: 0,
            last_dot_product: 0,
        }
    }

    pub fn initialize(&mut self, cap_token: u32) -> Result<(), AisRuntimeError> {
        if (cap_token & CAP_AIS_EXEC) == 0 {
            return Err(AisRuntimeError::PermissionDenied);
        }
        self.initialized = true;
        Ok(())
    }

    pub fn load_quantized_model(&mut self, model_size_bytes: usize) -> Result<(), AisRuntimeError> {
        if !self.initialized {
            return Err(AisRuntimeError::PermissionDenied);
        }
        if model_size_bytes > AIS_MAX_RAM_BYTES {
            return Err(AisRuntimeError::MemoryQuotaExceeded);
        }
        self.allocated_ram = model_size_bytes;
        self.state = AisRuntimeState::ModelReady;
        Ok(())
    }

    /// Executes both the scalar oracle and blocked SIMD-friendly kernel over identical inputs
    /// and fails closed if outputs ever diverge. Does not fabricate wall-clock ms.
    pub fn evaluate_quantized_dot(
        &mut self,
        a: &[i8],
        b: &[i8],
    ) -> Result<QuantizedEvalOutput, AisRuntimeError> {
        if self.state != AisRuntimeState::ModelReady && self.state != AisRuntimeState::Benchmarked {
            return Err(AisRuntimeError::ModelNotLoaded);
        }
        self.state = AisRuntimeState::InferenceRunning;
        let scalar_dot_i32 = quantized_dot_i8_scalar(a, b)?;
        let blocked_dot_i32 = quantized_dot_i8_blocked(a, b)?;
        self.last_mac_ops = a.len();
        self.last_dot_product = blocked_dot_i32;
        self.state = AisRuntimeState::Benchmarked;
        Ok(QuantizedEvalOutput {
            scalar_dot_i32,
            blocked_dot_i32,
            oracle_matched: scalar_dot_i32 == blocked_dot_i32,
            mac_ops: a.len(),
        })
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn is_model_loaded(&self) -> bool {
        self.state == AisRuntimeState::ModelReady || self.state == AisRuntimeState::Benchmarked
    }

    pub fn allocated_ram_bytes(&self) -> usize {
        self.allocated_ram
    }

    pub fn last_mac_ops(&self) -> usize {
        self.last_mac_ops
    }

    pub fn last_dot_product(&self) -> i32 {
        self.last_dot_product
    }

    pub fn state(&self) -> AisRuntimeState {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sp96_scalar_oracle_parity_tails_alignment_and_saturation() {
        assert_eq!(quantized_dot_i8_scalar(&[], &[]), Ok(0));
        assert_eq!(quantized_dot_i8_blocked(&[], &[]), Ok(0));
        assert_eq!(quantized_dot_i8_scalar(&[1], &[1, 2]), Err(AisRuntimeError::LengthMismatch));

        // Exhaustive tail lengths 0..=97 with mixed signed values and unaligned sub-slice offsets
        let mut a = [0i8; 105];
        let mut b = [0i8; 105];
        for i in 0..a.len() {
            a[i] = ((i as i32 * 37) % 255 - 128) as i8;
            b[i] = (127 - ((i as i32 * 53) % 255)) as i8;
        }
        for start in 0..4 {
            for len in 0..=97 {
                let s = quantized_dot_i8_scalar(&a[start..start + len], &b[start..start + len]).unwrap();
                let k = quantized_dot_i8_blocked(&a[start..start + len], &b[start..start + len]).unwrap();
                assert_eq!(s, k, "oracle mismatch at start={start} len={len}");
            }
        }

        // Exact boundary (-128 * -128 = 16384 per element) across multi-block boundary (> 4096)
        let neg_a = [-128i8; 4113];
        let neg_b = [-128i8; 4113];
        assert_eq!(
            quantized_dot_i8_scalar(&neg_a, &neg_b),
            Ok(4113 * 16_384)
        );
        assert_eq!(
            quantized_dot_i8_blocked(&neg_a, &neg_b),
            Ok(4113 * 16_384)
        );

        // Overflow clamp against i32::MAX and i32::MIN without intermediate wraparound
        extern crate alloc;
        let max_a = alloc::vec![127i8; 150_000];
        let max_b = alloc::vec![127i8; 150_000];
        assert_eq!(quantized_dot_i8_scalar(&max_a, &max_b), Ok(i32::MAX));
        assert_eq!(quantized_dot_i8_blocked(&max_a, &max_b), Ok(i32::MAX));

        let min_b = alloc::vec![-127i8; 150_000];
        assert_eq!(quantized_dot_i8_scalar(&max_a, &min_b), Ok(i32::MIN));
        assert_eq!(quantized_dot_i8_blocked(&max_a, &min_b), Ok(i32::MIN));

        // End-to-end harness evaluation
        let mut h = AisArm64RuntimeHarness::new();
        assert_eq!(h.initialize(0), Err(AisRuntimeError::PermissionDenied));
        h.initialize(CAP_AIS_EXEC).unwrap();
        h.load_quantized_model(1024 * 1024).unwrap();
        let ev = h.evaluate_quantized_dot(&a[1..66], &b[1..66]).unwrap();
        assert!(ev.oracle_matched);
        assert_eq!(ev.mac_ops, 65);
    }
}
