#!/usr/bin/env bash
# Ind OS Headless QEMU Runner Script (Sprint SP-01 / SP-03 / SP-09)
# Runs IndK bare-metal kernel ELF/BIN inside headless QEMU virt environment.
# Parameters:
#   --kernel <path_to_kernel_elf_or_bin>
#   --disk <path_to_raw_persistent_disk_img>
#   --log <path_to_serial_output_log>
#   --meta <path_to_runner_metadata_json>
#   --timeout <seconds> (default: 15)
#   --smp <cores> (default: 1)
#   --no-bin-fallback (do not auto-swap ELF -> ELF.bin)
#   --check (probe emulator availability without booting a kernel; exit 0/125/127)

set -euo pipefail

KERNEL_PATH=""
DISK_PATH=""
LOG_PATH=""
META_PATH=""
TIMEOUT_SECS=15
SMP_CORES=1
MEM_SIZE="512M"
MACHINE_SPEC="virt,gic-version=2"
ALLOW_BIN_FALLBACK=1
CHECK_ONLY=0
EXTRA_ARGS=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        -k|--kernel)
            KERNEL_PATH="$2"
            shift 2
            ;;
        -d|--disk)
            DISK_PATH="$2"
            shift 2
            ;;
        -l|--log)
            LOG_PATH="$2"
            shift 2
            ;;
        -m|--meta)
            META_PATH="$2"
            shift 2
            ;;
        -t|--timeout)
            TIMEOUT_SECS="$2"
            shift 2
            ;;
        -s|--smp)
            SMP_CORES="$2"
            shift 2
            ;;
        -M|--machine)
            MACHINE_SPEC="$2"
            shift 2
            ;;
        --mem)
            MEM_SIZE="$2"
            shift 2
            ;;
        --no-bin-fallback)
            ALLOW_BIN_FALLBACK=0
            shift
            ;;
        --check)
            CHECK_ONLY=1
            shift
            ;;
        *)
            EXTRA_ARGS+=("$1")
            shift
            ;;
    esac
done

# Always eliminate stale log/metadata artifacts prior to any check or launch.
if [[ -n "$LOG_PATH" ]]; then
    mkdir -p "$(dirname "$LOG_PATH")"
    rm -f "$LOG_PATH"
fi
if [[ -n "$META_PATH" ]]; then
    mkdir -p "$(dirname "$META_PATH")"
    rm -f "$META_PATH"
fi

write_early_meta() {
    local avail="$1"
    local mode="$2"
    local bin_path="$3"
    local rc="$4"
    local err_msg="$5"
    if [[ -z "$META_PATH" ]]; then
        return 0
    fi
    python3 - "$META_PATH" "$avail" "$mode" "$bin_path" "$rc" "$err_msg" "${INDOS_QEMU_NONCE:-}" <<'PY'
import json, sys, time
meta_path, avail, mode, bin_path, rc, err_msg, nonce = sys.argv[1:8]
payload = {
    "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "run_nonce": nonce,
    "emulator_available": avail == "1",
    "emulator_mode": mode,
    "emulator_binary": bin_path,
    "emulator_version": None,
    "qemu_invoked": False,
    "supplied_target": None,
    "supplied_target_sha256": None,
    "supplied_dtb": None,
    "supplied_dtb_sha256": None,
    "qemu_returncode": int(rc),
    "timed_out": False,
    "matched_stop_reason": None,
    "guest_boot_completed": False,
    "launch_error": err_msg,
    "elapsed_ms": 0,
}
with open(meta_path, "w", encoding="utf-8") as fh:
    json.dump(payload, fh, indent=2)
PY
}

if [[ "$CHECK_ONLY" -eq 0 ]]; then
    if [[ -z "$KERNEL_PATH" ]]; then
        DEFAULT_KERNEL="kernel/target/aarch64-unknown-none/debug/indk"
        if [[ -f "$DEFAULT_KERNEL" ]]; then
            KERNEL_PATH="$DEFAULT_KERNEL"
        else
            echo "❌ ERROR: --kernel <path> is required and default $DEFAULT_KERNEL not found." >&2
            write_early_meta "0" "none" "" "2" "kernel argument missing and default not found"
            exit 2
        fi
    fi

    if [[ ! -f "$KERNEL_PATH" ]]; then
        echo "❌ ERROR: Kernel image not found: $KERNEL_PATH" >&2
        write_early_meta "0" "none" "" "2" "kernel file not found: $KERNEL_PATH"
        exit 2
    fi
fi

WORKSPACE_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CONTAINER_NAME="indos-qemu-$$-$RANDOM"
export CONTAINER_NAME

EMULATOR_MODE="none"
EMULATOR_BIN=""
QEMU_PREFIX=()
if command -v qemu-system-aarch64 >/dev/null 2>&1; then
    EMULATOR_MODE="native-qemu"
    EMULATOR_BIN="$(command -v qemu-system-aarch64)"
    QEMU_PREFIX=("$EMULATOR_BIN")
elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    if ! docker image inspect indos-qemu >/dev/null 2>&1; then
        echo "❌ ERROR: Docker daemon is running, but required 'indos-qemu' image is not built." >&2
        write_early_meta "0" "docker-missing-image" "$(command -v docker)" "125" "docker image indos-qemu missing"
        exit 125
    fi
    EMULATOR_MODE="docker-qemu"
    EMULATOR_BIN="$(command -v docker)"
    STAGE_DIR="$(mktemp -d "${WORKSPACE_ROOT}/.qemu_stage.XXXXXX")"
    cleanup_qemu_docker() {
        docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
        if [[ -n "${STAGE_DIR:-}" && -d "$STAGE_DIR" ]]; then
            rm -rf "$STAGE_DIR"
        fi
    }
    trap cleanup_qemu_docker EXIT INT TERM
    QEMU_PREFIX=(docker run --rm -i --name "$CONTAINER_NAME" -v "${WORKSPACE_ROOT}:/workspace" -w /workspace indos-qemu qemu-system-aarch64)
else
    echo "❌ ERROR: Neither qemu-system-aarch64 nor docker daemon found." >&2
    echo "Please use tools/Containerfile or install QEMU system aarch64." >&2
    write_early_meta "0" "none" "" "127" "neither qemu-system-aarch64 nor running docker daemon found"
    exit 127
fi

if [[ "$CHECK_ONLY" -eq 1 ]]; then
    write_early_meta "1" "$EMULATOR_MODE" "$EMULATOR_BIN" "0" ""
    echo "✅ QEMU emulator available ($EMULATOR_MODE: $EMULATOR_BIN)"
    exit 0
fi

TARGET_IMAGE="$KERNEL_PATH"
if [[ "$ALLOW_BIN_FALLBACK" -eq 1 && "$KERNEL_PATH" != *.bin && -f "${KERNEL_PATH}.bin" ]]; then
    TARGET_IMAGE="${KERNEL_PATH}.bin"
fi

HOST_DTB_PATH=""
if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
    i=0
    while [[ $i -lt ${#EXTRA_ARGS[@]} ]]; do
        if [[ "${EXTRA_ARGS[$i]}" == "-dtb" && $((i + 1)) -lt ${#EXTRA_ARGS[@]} ]]; then
            HOST_DTB_PATH="${EXTRA_ARGS[$((i + 1))]}"
            break
        fi
        i=$((i + 1))
    done
fi

map_host_path_for_docker() {
    local host_path="$1"
    local label="$2"
    if [[ "$EMULATOR_MODE" != "docker-qemu" ]]; then
        echo "$host_path"
        return 0
    fi
    local abs_path
    abs_path="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$host_path")"
    local ws_real
    ws_real="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$WORKSPACE_ROOT")"
    if [[ "$abs_path" == "$ws_real"/* ]]; then
        echo "/workspace/${abs_path#"$ws_real"/}"
    else
        if [[ -z "${STAGE_DIR:-}" ]]; then
            STAGE_DIR="$(mktemp -d "${WORKSPACE_ROOT}/.qemu_stage.XXXXXX")"
        fi
        local base
        base="$(basename "$host_path")"
        cp -f "$host_path" "${STAGE_DIR}/${label}_${base}"
        echo "/workspace/$(basename "$STAGE_DIR")/${label}_${base}"
    fi
}

QEMU_KERNEL_ARG="$(map_host_path_for_docker "$TARGET_IMAGE" "kernel")"

MAPPED_EXTRA_ARGS=()
if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
    i=0
    while [[ $i -lt ${#EXTRA_ARGS[@]} ]]; do
        tok="${EXTRA_ARGS[$i]}"
        if [[ "$tok" == "-dtb" && $((i + 1)) -lt ${#EXTRA_ARGS[@]} ]]; then
            MAPPED_EXTRA_ARGS+=("-dtb")
            dtb_host="${EXTRA_ARGS[$((i + 1))]}"
            if [[ -f "$dtb_host" ]]; then
                MAPPED_EXTRA_ARGS+=("$(map_host_path_for_docker "$dtb_host" "dtb")")
            else
                MAPPED_EXTRA_ARGS+=("$dtb_host")
            fi
            i=$((i + 2))
        else
            MAPPED_EXTRA_ARGS+=("$tok")
            i=$((i + 1))
        fi
    done
fi

QEMU_DISK_ARGS=()
if [[ -n "$DISK_PATH" ]]; then
    if [[ ! -f "$DISK_PATH" ]]; then
        echo "❌ ERROR: Persistent disk image not found: $DISK_PATH" >&2
        write_early_meta "1" "$EMULATOR_MODE" "$EMULATOR_BIN" "2" "disk image not found: $DISK_PATH"
        exit 2
    fi
    if [[ "$EMULATOR_MODE" == "docker-qemu" ]]; then
        disk_real="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$DISK_PATH")"
        ws_real="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$WORKSPACE_ROOT")"
        if [[ "$disk_real" != "$ws_real"/* ]]; then
            echo "❌ ERROR: Under docker-qemu, --disk must reside inside workspace ($WORKSPACE_ROOT) so writes persist in place: $DISK_PATH" >&2
            write_early_meta "1" "$EMULATOR_MODE" "$EMULATOR_BIN" "2" "disk image outside workspace: $DISK_PATH"
            exit 2
        fi
        QEMU_DISK_ARG="/workspace/${disk_real#"$ws_real"/}"
    else
        QEMU_DISK_ARG="$DISK_PATH"
    fi
    QEMU_DISK_ARGS=(
        -drive "file=${QEMU_DISK_ARG},if=none,format=raw,cache=writeback,id=indhd0"
        -device "virtio-blk-device,drive=indhd0"
    )
fi

QEMU_CMD=(
    "${QEMU_PREFIX[@]}"
    -machine "$MACHINE_SPEC"
    -cpu cortex-a76
    -smp "$SMP_CORES"
    -m "$MEM_SIZE"
    -nographic
    -monitor none
    -serial stdio
    -no-reboot
    -kernel "$QEMU_KERNEL_ARG"
)

if [[ ${#QEMU_DISK_ARGS[@]} -gt 0 ]]; then
    QEMU_CMD+=("${QEMU_DISK_ARGS[@]}")
fi

if [[ ${#MAPPED_EXTRA_ARGS[@]} -gt 0 ]]; then
    QEMU_CMD+=("${MAPPED_EXTRA_ARGS[@]}")
fi

echo "=================================================="
echo " Starting Headless IndK QEMU Session             "
echo " Mode:    $EMULATOR_MODE"
echo " Target:  $TARGET_IMAGE"
if [[ -n "$DISK_PATH" ]]; then
    echo " Disk:    $DISK_PATH"
fi
echo " Timeout: ${TIMEOUT_SECS}s"
if [[ -n "$LOG_PATH" ]]; then
    echo " Log:     $LOG_PATH"
fi
echo "=================================================="

python3 - "$LOG_PATH" "$META_PATH" "$TIMEOUT_SECS" "$EMULATOR_MODE" "$EMULATOR_BIN" "$TARGET_IMAGE" "$HOST_DTB_PATH" "${QEMU_CMD[@]}" <<'PY'
import hashlib, json, os, select, subprocess, sys, time

log_path = sys.argv[1]
meta_path = sys.argv[2]
timeout_secs = float(sys.argv[3])
emulator_mode = sys.argv[4]
emulator_bin = sys.argv[5]
target_image = sys.argv[6]
dtb_path = sys.argv[7] or None
cmd = sys.argv[8:]

def file_sha256(path):
    if not path or not os.path.isfile(path):
        return None
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()

emulator_version = None
try:
    vcmd = [emulator_bin, "--version"] if emulator_mode == "native-qemu" else [emulator_bin, "run", "--rm", "indos-qemu", "qemu-system-aarch64", "--version"]
    vproc = subprocess.run(vcmd, capture_output=True, text=True, timeout=5)
    if vproc.returncode == 0 and vproc.stdout.strip():
        emulator_version = vproc.stdout.splitlines()[0].strip()
except Exception:
    emulator_version = None

target_sha = file_sha256(target_image)
dtb_sha = file_sha256(dtb_path)
stop_pat = os.environ.get("QEMU_STOP_PATTERN", "Kernel initialization complete. Entering runtime.")
nonce = os.environ.get("INDOS_QEMU_NONCE", "")

out_file = open(log_path, "w", encoding="utf-8") if log_path else None
start_time = time.time()
accum_text = ""
qemu_invoked = False
launch_error = None
matched_stop_reason = None
guest_boot_completed = False
timed_out = False
qemu_rc = None

try:
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    qemu_invoked = True
except OSError as exc:
    launch_error = str(exc)
    qemu_rc = 127

if qemu_invoked:
    try:
        while True:
            elapsed = time.time() - start_time
            rem_time = max(0.05, timeout_secs - elapsed)
            if elapsed >= timeout_secs:
                timed_out = True
                break

            rlist, _, _ = select.select([p.stdout], [], [], min(rem_time, 0.2))
            if rlist:
                try:
                    chunk = os.read(p.stdout.fileno(), 4096)
                except Exception:
                    chunk = b""
                if not chunk:
                    rc_poll = p.poll()
                    if rc_poll is not None:
                        qemu_rc = rc_poll
                        break
                    time.sleep(0.02)
                    continue
                text = chunk.decode("utf-8", errors="replace")
                sys.stdout.write(text)
                sys.stdout.flush()
                if out_file:
                    out_file.write(text)
                    out_file.flush()

                accum_text = (accum_text + text)[-2048:]
                if stop_pat in accum_text or "System halted" in accum_text:
                    matched_stop_reason = "boot_complete" if stop_pat in accum_text else "system_halted"
                    guest_boot_completed = stop_pat in accum_text
                elif "[PANIC]" in accum_text:
                    matched_stop_reason = "guest_panic"
                elif "FDT_ERR" in accum_text or "could not load kernel" in accum_text:
                    matched_stop_reason = "qemu_load_reject"

                if matched_stop_reason is not None:
                    time.sleep(0.1)
                    while True:
                        r, _, _ = select.select([p.stdout], [], [], 0.05)
                        if not r:
                            break
                        try:
                            rem = os.read(p.stdout.fileno(), 4096)
                        except Exception:
                            break
                        if not rem:
                            break
                        t_rem = rem.decode("utf-8", errors="replace")
                        sys.stdout.write(t_rem)
                        sys.stdout.flush()
                        if out_file:
                            out_file.write(t_rem)
                            out_file.flush()
                    break
            else:
                rc_poll = p.poll()
                if rc_poll is not None:
                    qemu_rc = rc_poll
                    break
    finally:
        if qemu_rc is None:
            if matched_stop_reason in ("qemu_load_reject", "guest_panic"):
                try:
                    qemu_rc = p.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait(timeout=1)
            else:
                p.kill()
                p.wait(timeout=1)

if out_file:
    out_file.close()

c_name = os.environ.get("CONTAINER_NAME")
if emulator_mode == "docker-qemu" and c_name:
    try:
        subprocess.run(["docker", "rm", "-f", c_name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except Exception:
        pass

elapsed_ms = int((time.time() - start_time) * 1000)

if matched_stop_reason in ("boot_complete", "system_halted"):
    final_rc = 0
elif timed_out:
    final_rc = 124
elif matched_stop_reason in ("qemu_load_reject", "guest_panic"):
    final_rc = qemu_rc if (qemu_rc is not None and qemu_rc != 0) else 1
elif qemu_rc is not None:
    final_rc = qemu_rc
else:
    final_rc = 1

if meta_path:
    meta = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "run_nonce": nonce,
        "emulator_available": True,
        "emulator_mode": emulator_mode,
        "emulator_binary": emulator_bin,
        "emulator_version": emulator_version,
        "qemu_invoked": qemu_invoked,
        "supplied_target": target_image,
        "supplied_target_sha256": target_sha,
        "supplied_dtb": dtb_path,
        "supplied_dtb_sha256": dtb_sha,
        "qemu_returncode": final_rc,
        "timed_out": timed_out,
        "matched_stop_reason": matched_stop_reason,
        "guest_boot_completed": guest_boot_completed,
        "launch_error": launch_error,
        "elapsed_ms": elapsed_ms,
    }
    with open(meta_path, "w", encoding="utf-8") as mf:
        json.dump(meta, mf, indent=2)

sys.exit(final_rc)
PY
