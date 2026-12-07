.PHONY: all bootstrap check clean test-harness perf-check el0-userspace kernel kernel-hanoip kernel-hanoip-mmudiag qemu-boot verify-dual-granule-qemu

KERNEL_ELF = kernel/target/aarch64-unknown-none/debug/indk
KERNEL_BIN = $(KERNEL_ELF).bin
LLVM_OBJCOPY = $(shell find $(shell rustc --print sysroot 2>/dev/null) -name "llvm-objcopy" 2>/dev/null | head -n 1)

all: check

bootstrap:
	@echo "Running Ind OS toolchain bootstrap..."
	@./tools/bootstrap.sh

el0-userspace:
	@echo "Building standalone ARM64 EL0 userspace INDBIN payloads..."
	@python3 tools/build_el0_userspace.py

kernel: el0-userspace
	@echo "Building IndK ARM64 microkernel (QEMU virt)..."
	@cd kernel && cargo build --target aarch64-unknown-none --target-dir target
	@if [ -n "$(LLVM_OBJCOPY)" ]; then \
		$(LLVM_OBJCOPY) -O binary $(KERNEL_ELF) $(KERNEL_BIN); \
	fi

kernel-hanoip:
	@echo "Building IndK ARM64 microkernel for Qualcomm SM7150 (Moto G60)..."
	@cd kernel && INDK_PLATFORM=hanoip RUSTFLAGS="-C link-arg=-L. -C link-arg=-Lkernel -C link-arg=-Tlinker_hanoip.ld -C link-arg=-nostdlib -C link-arg=-z -C link-arg=max-page-size=16384" cargo build --features hanoip_hw --target aarch64-unknown-none --target-dir target_hanoip
	@mkdir -p target
	@if [ -n "$(LLVM_OBJCOPY)" ]; then \
		$(LLVM_OBJCOPY) -O binary kernel/target_hanoip/aarch64-unknown-none/debug/indk target/indk-hanoip.bin; \
	fi
	@python3 tools/package_boot_image.py target/indk-hanoip.bin target/indos-hanoip-boot.img

kernel-hanoip-mmudiag:
	@echo "Building IndK MMU Diagnostic for Qualcomm SM7150 (Moto G60)..."
	@cd kernel && INDK_PLATFORM=hanoip RUSTFLAGS="-C link-arg=-L. -C link-arg=-Lkernel -C link-arg=-Tlinker_hanoip.ld -C link-arg=-nostdlib -C link-arg=-z -C link-arg=max-page-size=16384" cargo build --bin indk-mmudiag --target aarch64-unknown-none --target-dir target_hanoip_diag
	@mkdir -p target
	@if [ -n "$(LLVM_OBJCOPY)" ]; then \
		$(LLVM_OBJCOPY) -O binary kernel/target_hanoip_diag/aarch64-unknown-none/debug/indk-mmudiag target/indk-hanoip-mmudiag.bin; \
	fi
	@python3 tools/package_boot_image.py target/indk-hanoip-mmudiag.bin target/indos-hanoip-mmudiag.img

qemu-boot: kernel
	@echo "Booting IndK kernel in headless QEMU..."
	@./tools/run_qemu.sh --kernel $(KERNEL_ELF) --timeout 5

verify-dual-granule-qemu:
	@python3 ci/verify_dual_granule_qemu.py

check:
	@echo "Running Ind OS kernel & userspace compilation checks..."
	@cd kernel && cargo check --target aarch64-unknown-none
	@cd kernel && INDK_PLATFORM=hanoip cargo check --features hanoip_hw --target aarch64-unknown-none --target-dir target_hanoip_check
	@cd userspace/devmgr && cargo check --target aarch64-unknown-none
	@cd userspace/testsuite && cargo check --target aarch64-unknown-none
	@echo "All targets checked clean."

test-harness:
	@echo "Running Ind OS Test Harness Self-Test..."
	@python3 ci/run_qemu_test.py --self-test

perf-check:
	@python3 ci/check_perf_budget.py

clean:
	@rm -rf build/ target/
	@cd kernel 2>/dev/null && cargo clean || true
	@cd userspace/devmgr 2>/dev/null && cargo clean || true
	@cd userspace/testsuite 2>/dev/null && cargo clean || true
