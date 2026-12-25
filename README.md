# ProcGuard (Rust + SukiSU/KernelSU WebUI)

Module SukiSU / KernelSU nhẹ, sạch, không cần KPM, viết bằng **Rust (`aarch64-unknown-linux-musl`)** kèm giao diện **WebUI**.

## Tính năng
- **Khóa sysfs CPU/GPU khỏi `untrusted_app` (áp dụng ngay, không cần reboot):**
  - `gpubusy` (`/sys/class/kgsl/kgsl-3d0/gpubusy`) → `0440 root:system`
  - `scaling_cur_freq` (`/sys/devices/system/cpu/cpu*/cpufreq/scaling_cur_freq`) → `0440 root:system`
  - Node phụ (`time_in_state`, `cpuinfo_cur_freq`, `devfreq/*/cur_freq`, `thermal_zone*/temp`)
- **Quản lý tiến trình thời gian thực bằng lõi Rust:** Quét `% CPU`, `PSS RAM`, `GPU Mem (KGSL)` cực nhanh kèm Auto-refresh và biểu đồ sparkline.
- **Siết app vùng xám 1 chạm:** Buộc dừng, Đóng băng (`pm disable-user`), Chặn chạy nền (`appops`), Khóa Clipboard (`READ_CLIPBOARD ignore`), Chặn mạng LAN & Cắt hẳn mạng theo UID (`iptables`/`ip6tables`), kèm tab **Đã đóng băng / Đã siết** để mở lại 1 chạm.

## Build tự động bằng GitHub Actions
1. Push toàn bộ thư mục này lên nhánh `main` của repository.
2. Mở tab **Actions** → chạy workflow **Build ProcGuard SukiSU Module** (tự chạy khi push).
3. Tải file `ProcGuard_SukiSU_Rust_v1.1.0.zip` trong mục **Artifacts** và flash trực tiếp trong SukiSU / KernelSU Manager.
