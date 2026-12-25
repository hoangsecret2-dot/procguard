#!/system/bin/sh
MODDIR="${0%/*}"
if [ -x "$MODDIR/bin/procguard" ]; then
  "$MODDIR/bin/procguard" toggle gpubusy 0 >/dev/null 2>&1
  "$MODDIR/bin/procguard" toggle cpufreq 0 >/dev/null 2>&1
  "$MODDIR/bin/procguard" toggle extra 0 >/dev/null 2>&1
fi
for bin in iptables ip6tables; do
  $bin -D OUTPUT -j PROCGUARD_OUT 2>/dev/null
  $bin -F PROCGUARD_OUT 2>/dev/null
  $bin -X PROCGUARD_OUT 2>/dev/null
done
rm -rf /data/adb/procguard
