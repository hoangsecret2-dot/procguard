#!/system/bin/sh
MODDIR="${0%/*}"
echo "=== ProcGuard Rust v1.1.0 ==="
"$MODDIR/bin/procguard" apply
"$MODDIR/bin/procguard" status
echo ""
echo "Mở nút WebUI trong SukiSU/KernelSU Manager để dùng giao diện trực quan."
