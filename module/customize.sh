#!/system/bin/sh
SKIPUNZIP=0

ui_print "==========================================="
ui_print "  ProcGuard Rust v1.1.0 (SukiSU/KernelSU)"
ui_print "==========================================="

set_perm_recursive "$MODPATH" 0 0 0755 0644
set_perm "$MODPATH/service.sh" 0 0 0755
set_perm "$MODPATH/action.sh" 0 0 0755
set_perm "$MODPATH/uninstall.sh" 0 0 0755
set_perm "$MODPATH/bin/procguard" 0 0 0755

ui_print "- Áp dụng khóa GPU/CPU ngay lập tức..."
"$MODPATH/bin/procguard" apply >/dev/null 2>&1

if [ -e /sys/class/kgsl/kgsl-3d0/gpubusy ]; then
  ui_print "  gpubusy: $(ls -l /sys/class/kgsl/kgsl-3d0/gpubusy | awk '{print $1, $3":"$4}')"
fi
if [ -e /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq ]; then
  ui_print "  cpufreq: $(ls -l /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq | awk '{print $1, $3":"$4}')"
fi

ui_print "- Khóa đã có hiệu lực ngay! Mở WebUI trong SukiSU Manager để quản lý."
