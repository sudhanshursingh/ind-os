#!/usr/bin/env bash
# Ind OS Moto G60 (hanoip) Flashing & Safe Boot Harness
# Standards: Ind OS Development Bible v1.0.0.0 Table 19.2 (Gate G9), Rule N-06, Rule N-11

set -euo pipefail

WORKSPACE_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$WORKSPACE_ROOT"

# 1. Locate fastboot binary
FASTBOOT_BIN=""
if command -v fastboot &>/dev/null; then
    FASTBOOT_BIN="fastboot"
elif [ -f "$HOME/Library/Android/sdk/platform-tools/fastboot" ]; then
    FASTBOOT_BIN="$HOME/Library/Android/sdk/platform-tools/fastboot"
elif [ -f "/opt/homebrew/bin/fastboot" ]; then
    FASTBOOT_BIN="/opt/homebrew/bin/fastboot"
elif [ -f "/usr/local/bin/fastboot" ]; then
    FASTBOOT_BIN="/usr/local/bin/fastboot"
else
    echo "❌ Error: fastboot binary not found. Please install Android Platform Tools."
    exit 1
fi

echo "=================================================="
echo " Ind OS Moto G60 Hardware Deployment Tool         "
echo " Standards: Gate G9, Rule N-06 (Recovery First)   "
echo " Fastboot Binary: $FASTBOOT_BIN"
echo "=================================================="

# 2. Check device connectivity
DEVICES=$("$FASTBOOT_BIN" devices)
if [ -z "$DEVICES" ]; then
    echo "❌ Error: No fastboot devices detected."
    echo "Please ensure the Moto G60 is connected via USB and in Fastboot mode."
    exit 1
fi
echo "✓ Device Detected:"
echo "$DEVICES"

# 3. Query Device Properties
PRODUCT=$("$FASTBOOT_BIN" getvar product 2>&1 | grep "product:" | awk '{print $2}' || true)
SECURE_STATE=$("$FASTBOOT_BIN" getvar securestate 2>&1 | grep "securestate:" | awk '{print $2}' || true)
CURRENT_SLOT=$("$FASTBOOT_BIN" getvar current-slot 2>&1 | grep "current-slot:" | awk '{print $2}' || true)

echo "  - Product:        $PRODUCT"
echo "  - Security State: $SECURE_STATE"
echo "  - Current Slot:   $CURRENT_SLOT"

if [ "$PRODUCT" != "hanoip" ]; then
    echo "⚠️ Warning: Detected product is '$PRODUCT' (expected 'hanoip'). Proceed with caution."
fi

if [[ "$SECURE_STATE" != *"unlocked"* ]]; then
    echo "❌ Error: Bootloader is not unlocked ($SECURE_STATE). Cannot flash non-stock images."
    exit 1
fi

# 4. Ensure boot image is generated
BOOT_IMG="target/indos-hanoip-boot.img"
if [ ! -f "$BOOT_IMG" ]; then
    echo "Building Moto G60 hardware boot image..."
    make kernel-hanoip
fi

ACTION="${1:-help}"

case "$ACTION" in
    "boot"|"test-boot")
        echo "=================================================="
        echo " [SAFE TEST] Booting Ind OS in RAM via fastboot   "
        echo " Image: $BOOT_IMG ($(ls -lh "$BOOT_IMG" | awk '{print $5}'))"
        echo " Components: Pure Rust IndK + SM7150 DTB + Ramdisk"
        echo " Rule N-06 Compliance: Zero flash partitions modified!"
        echo " If the system halts, hold Power to reboot stock."
        echo "=================================================="
        "$FASTBOOT_BIN" boot "$BOOT_IMG"
        ;;

    "boot-v3")
        BOOT_IMG_V3="target/indos-hanoip-boot-v3.img"
        echo "=================================================="
        echo " [SAFE TEST] Booting Ind OS (Header v3) in RAM    "
        echo " Image: $BOOT_IMG_V3 ($(ls -lh "$BOOT_IMG_V3" | awk '{print $5}'))"
        echo " Components: Pure Rust IndK + GKI Ramdisk"
        echo " Rule N-06 Compliance: Zero flash partitions modified!"
        echo "=================================================="
        "$FASTBOOT_BIN" boot "$BOOT_IMG_V3"
        ;;

    "flash-inactive")
        INACTIVE_SLOT="a"
        if [ "$CURRENT_SLOT" = "a" ]; then
            INACTIVE_SLOT="b"
        fi
        if [ "$INACTIVE_SLOT" = "b" ]; then
            echo "❌ Error: Current active slot is already A! Refusing to overwrite Slot B stock ROM."
            exit 1
        fi
        BOOT_V3="target/indos-hanoip-boot-v3.img"
        VNDR_V3="target/indos-hanoip-vendor_boot.img"
        IMG_TO_FLASH="$BOOT_V3"
        FLASH_VNDR=1
        if [ "${2:-v3}" = "v2" ]; then
            IMG_TO_FLASH="$BOOT_IMG"
            FLASH_VNDR=0
        fi
        echo "=================================================="
        echo " Flashing Inactive Slot _${INACTIVE_SLOT} (Stock Slot B untouched)"
        echo " boot_${INACTIVE_SLOT}:        $IMG_TO_FLASH ($(ls -lh "$IMG_TO_FLASH" | awk '{print $5}'))"
        if [ "$FLASH_VNDR" -eq 1 ]; then
            echo " vendor_boot_${INACTIVE_SLOT}: $VNDR_V3 ($(ls -lh "$VNDR_V3" | awk '{print $5}'))"
        fi
        echo "=================================================="
        read -p "Explicit Founder approval confirmed to write Slot _${INACTIVE_SLOT}? [yes/NO]: " CONFIRM
        if [ "$CONFIRM" != "yes" ]; then
            echo "Aborted: zero flash writes performed."
            exit 1
        fi
        "$FASTBOOT_BIN" flash "boot_${INACTIVE_SLOT}" "$IMG_TO_FLASH"
        if [ "$FLASH_VNDR" -eq 1 ]; then
            "$FASTBOOT_BIN" flash "vendor_boot_${INACTIVE_SLOT}" "$VNDR_V3"
        fi
        echo "✓ Flashed Slot _${INACTIVE_SLOT} successfully (Slot _${CURRENT_SLOT} stock intact)."
        echo "To test booting into slot ${INACTIVE_SLOT}:"
        echo "  $FASTBOOT_BIN --set-active=${INACTIVE_SLOT}"
        echo "  $FASTBOOT_BIN reboot"
        echo "To revert immediately back to stock Slot B:"
        echo "  $FASTBOOT_BIN --set-active=b && $FASTBOOT_BIN reboot"
        ;;

    "flash-active")
        echo "=================================================="
        echo " ⚠️ WARNING: Flashing Active Slot boot_$CURRENT_SLOT "
        echo " This overwrites the currently selected boot partition."
        echo "=================================================="
        read -p "Are you sure you want to proceed? [y/N]: " CONFIRM
        if [[ "$CONFIRM" =~ ^[Yy]$ ]]; then
            "$FASTBOOT_BIN" flash "boot_$CURRENT_SLOT" "$BOOT_IMG"
            echo "✓ Flashed to boot_$CURRENT_SLOT successfully."
        else
            echo "Operation cancelled."
        fi
        ;;

    "boot-slot-a"|"test-slot-a")
        echo "=================================================="
        echo " Switching to Slot A and rebooting into Ind OS... "
        echo "=================================================="
        "$FASTBOOT_BIN" --set-active=a
        "$FASTBOOT_BIN" reboot
        ;;

    "set-slot-a")
        echo "Setting active slot to A..."
        "$FASTBOOT_BIN" --set-active=a
        ;;

    "set-slot-b"|"revert-stock")
        echo "=================================================="
        echo " Reverting back to Stock ROM (Slot B)...         "
        echo "=================================================="
        "$FASTBOOT_BIN" --set-active=b
        echo "Active slot is now B (Stock). Run './tools/flash_moto_g60.sh reboot' when ready."
        ;;

    "build")
        echo "Building Moto G60 hardware image..."
        make kernel-hanoip
        ;;

    "status")
        "$FASTBOOT_BIN" getvar all
        ;;

    "reboot")
        "$FASTBOOT_BIN" reboot
        ;;

    *)
        echo "Usage: ./tools/flash_moto_g60.sh [action]"
        echo ""
        echo "Actions:"
        echo "  build              - Rebuild kernel and package boot.img for Moto G60"
        echo "  boot               - [RECOMMENDED] Boot Complete Image (v2 with DTB & Ramdisk) directly in RAM"
        echo "  boot-v3            - Boot GKI Image (v3 with Ramdisk) directly in RAM"
        echo "  flash-inactive     - Flash complete v2 image to inactive slot (boot_a)"
        echo "  flash-inactive v3  - Flash v3 image to inactive slot (boot_a)"
        echo "  boot-slot-a        - Set active slot to A and reboot to test Ind OS"
        echo "  set-slot-a         - Set active slot to A"
        echo "  revert-stock       - Set active slot back to B (Stock ROM)"
        echo "  reboot             - Reboot device"
        echo "  status             - Query all fastboot device variables"
        echo ""
        ;;
esac
