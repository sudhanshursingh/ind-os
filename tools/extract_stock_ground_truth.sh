#!/usr/bin/env bash
set -e

ADB="/Users/dhan/Library/Android/sdk/platform-tools/adb"

echo "Waiting for device..."
$ADB wait-for-device

echo "✓ Device connected via ADB!"
$ADB devices -l

mkdir -p stock_dump
echo "1. Extracting kernel dmesg logs..."
$ADB shell "dmesg 2>/dev/null" > stock_dump/dmesg_full.txt || true
grep -iE "spi|geni|qup|ilitek|touch|tchip" stock_dump/dmesg_full.txt > stock_dump/dmesg_spi_touch.txt || true
echo "✓ Saved stock_dump/dmesg_spi_touch.txt ($(wc -l < stock_dump/dmesg_spi_touch.txt) lines)"

echo "2. Checking SPI sysfs hierarchy..."
$ADB shell "ls -la /sys/bus/spi/devices/ 2>/dev/null" > stock_dump/sysfs_spi_devices.txt || true
$ADB shell "for d in /sys/bus/spi/devices/*; do echo ===\$d===; cat \$d/modalias 2>/dev/null; cat \$d/uevent 2>/dev/null; ls -la \$d 2>/dev/null; done" > stock_dump/sysfs_spi_details.txt || true

echo "3. Checking clock tree & debugfs..."
$ADB shell "cat /sys/kernel/debug/clk/clk_summary 2>/dev/null" > stock_dump/clk_summary.txt || true
if [ -s stock_dump/clk_summary.txt ]; then
    grep -iE "qup|se6|se0|wrap1" stock_dump/clk_summary.txt > stock_dump/clk_qup.txt || true
    echo "✓ Extracted live clock frequencies for QUP / SE6"
fi

echo "4. Checking pinctrl states..."
$ADB shell "cat /sys/kernel/debug/pinctrl/*/pinconf-pins 2>/dev/null" > stock_dump/pinconf.txt || true
$ADB shell "cat /sys/kernel/debug/pinctrl/*/pinmux-pins 2>/dev/null" > stock_dump/pinmux.txt || true
if [ -s stock_dump/pinmux.txt ]; then
    grep -E "pin (59|60|61|62|8|9|58)" stock_dump/pinmux.txt > stock_dump/pins_touch.txt || true
    echo "✓ Extracted pinmux state for GPIO 8, 9, 58, 59..62"
fi

echo "5. Testing root access for MMIO register dump..."
if $ADB shell "su -c 'echo root_ok'" 2>/dev/null | grep -q "root_ok"; then
    echo "✓ Root access detected! Dumping physical hardware MMIO registers..."
    # 0x00A8_0000 = 11010048 (QUPv3 SE6, 16KB)
    $ADB shell su -c "dd if=/dev/mem bs=1 skip=11010048 count=16384 2>/dev/null | xxd" > stock_dump/stock_se6_mmio.txt || true
    # 0x00AC_0000 = 11272192 (QUPv3 Wrapper 1, 8KB)
    $ADB shell su -c "dd if=/dev/mem bs=1 skip=11272192 count=8192  2>/dev/null | xxd" > stock_dump/stock_wrap1_mmio.txt || true
    # 0x0010_0000 = 1048576 (GCC, 64KB)
    $ADB shell su -c "dd if=/dev/mem bs=1 skip=1048576 count=65536 2>/dev/null | xxd" > stock_dump/stock_gcc_mmio.txt || true
    # 0x0390_0000 = 59768832 (TLMM North, 64KB)
    $ADB shell su -c "dd if=/dev/mem bs=1 skip=59768832 count=65536 2>/dev/null | xxd" > stock_dump/stock_tlmm_mmio.txt || true
    echo "✓ Successfully dumped MMIO registers to stock_dump/!"
else
    echo "ℹ️ Device shell is non-root. Extracting device tree & driver properties from userspace..."
    $ADB shell "cat /proc/interrupts" > stock_dump/proc_interrupts.txt || true
    $ADB shell "getprop" > stock_dump/getprop.txt || true
fi

echo "=================================================="
echo " Ground truth extraction complete!                "
echo "=================================================="

