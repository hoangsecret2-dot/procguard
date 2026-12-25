use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

const GPUBUSY: &str = "/sys/class/kgsl/kgsl-3d0/gpubusy";
const GPUCLK: &str = "/sys/class/kgsl/kgsl-3d0/gpuclk";
const CPU0_FREQ: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq";
const CFG_DIR_DEFAULT: &str = "/data/adb/procguard";
const CHAIN_NAME: &str = "PROCGUARD_OUT";

#[derive(Default)]
struct Config {
    lock_gpubusy: bool,
    lock_cpufreq: bool,
    lock_extra: bool,
    lan_blocked: Vec<(u32, String)>,
    net_blocked: Vec<(u32, String)>,
    clip_blocked: Vec<String>,
    bg_blocked: Vec<String>,
}

fn cfg_dir() -> PathBuf {
    PathBuf::from(env::var("PROCGUARD_CFG_DIR").unwrap_or_else(|_| CFG_DIR_DEFAULT.to_string()))
}

fn cfg_file() -> PathBuf {
    cfg_dir().join("config.env")
}

fn load_config() -> Config {
    let mut cfg = Config {
        lock_gpubusy: true,
        lock_cpufreq: true,
        lock_extra: false,
        ..Default::default()
    };
    let path = cfg_file();
    if let Ok(content) = fs::read_to_string(&path) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "LOCK_GPUBUSY" => cfg.lock_gpubusy = v.trim() == "1",
                    "LOCK_CPUFREQ" => cfg.lock_cpufreq = v.trim() == "1",
                    "LOCK_EXTRA" => cfg.lock_extra = v.trim() == "1",
                    "LAN_BLOCKED" => cfg.lan_blocked = parse_uid_pkg_list(v.trim()),
                    "NET_BLOCKED" => cfg.net_blocked = parse_uid_pkg_list(v.trim()),
                    "CLIP_BLOCKED" => cfg.clip_blocked = parse_pkg_list(v.trim()),
                    "BG_BLOCKED" => cfg.bg_blocked = parse_pkg_list(v.trim()),
                    _ => {}
                }
            }
        }
    } else {
        let _ = save_config(&cfg);
    }
    cfg
}

fn parse_uid_pkg_list(s: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for item in s.split(',') {
        let item = item.trim();
        if let Some((u, p)) = item.split_once(':') {
            if let Ok(uid) = u.parse::<u32>() {
                if valid_pkg(p) {
                    out.push((uid, p.to_string()));
                }
            }
        }
    }
    out
}

fn parse_pkg_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim())
        .filter(|x| valid_pkg(x))
        .map(|x| x.to_string())
        .collect()
}

fn fmt_uid_pkg_list(list: &[(u32, String)]) -> String {
    list.iter()
        .map(|(u, p)| format!("{}:{}", u, p))
        .collect::<Vec<_>>()
        .join(",")
}

fn save_config(cfg: &Config) -> std::io::Result<()> {
    let dir = cfg_dir();
    fs::create_dir_all(&dir)?;
    let body = format!(
        "LOCK_GPUBUSY={}\nLOCK_CPUFREQ={}\nLOCK_EXTRA={}\nLAN_BLOCKED={}\nNET_BLOCKED={}\nCLIP_BLOCKED={}\nBG_BLOCKED={}\n",
        if cfg.lock_gpubusy { 1 } else { 0 },
        if cfg.lock_cpufreq { 1 } else { 0 },
        if cfg.lock_extra { 1 } else { 0 },
        fmt_uid_pkg_list(&cfg.lan_blocked),
        fmt_uid_pkg_list(&cfg.net_blocked),
        cfg.clip_blocked.join(","),
        cfg.bg_blocked.join(","),
    );
    fs::write(cfg_file(), body)
}

fn valid_pkg(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\t' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn set_sysfs_lock(path: &Path, lock: bool) -> bool {
    if !path.exists() {
        return false;
    }
    let owner = if lock { "root:system" } else { "root:root" };
    let mode = if lock { 0o440 } else { 0o444 };
    let _ = Command::new("chown").arg(owner).arg(path).status();
    fs::set_permissions(path, Permissions::from_mode(mode)).is_ok()
}

fn collect_cpufreq_paths() -> Vec<PathBuf> {
    let mut res = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("cpu") && name[3..].bytes().all(|b| b.is_ascii_digit()) && name.len() > 3 {
                let p = e.path().join("cpufreq/scaling_cur_freq");
                if p.exists() {
                    res.push(p);
                }
            }
        }
    }
    res
}

fn collect_extra_paths() -> Vec<PathBuf> {
    let mut res = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("cpu") && name[3..].bytes().all(|b| b.is_ascii_digit()) && name.len() > 3 {
                for sub in ["cpufreq/cpuinfo_cur_freq", "cpufreq/stats/time_in_state"] {
                    let p = e.path().join(sub);
                    if p.exists() {
                        res.push(p);
                    }
                }
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/sys/class/devfreq") {
        for e in entries.flatten() {
            let p = e.path().join("cur_freq");
            if p.exists() {
                res.push(p);
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("thermal_zone") {
                let p = e.path().join("temp");
                if p.exists() {
                    res.push(p);
                }
            }
        }
    }
    res
}

fn is_locked_other(path: &Path) -> bool {
    if let Ok(meta) = fs::metadata(path) {
        (meta.permissions().mode() & 0o007) == 0
    } else {
        false
    }
}

fn perm_string(path: &Path) -> String {
    if let Ok(meta) = fs::metadata(path) {
        let mode = meta.permissions().mode() & 0o777;
        format!("{:04o} {}:{}", mode, meta.uid(), meta.gid())
    } else {
        "missing".to_string()
    }
}

fn run_ipt(bin: &str, args: &[&str]) {
    let _ = Command::new(bin).args(args).status();
}

fn rebuild_firewall(cfg: &Config) {
    for bin in ["iptables", "ip6tables"] {
        run_ipt(bin, &["-N", CHAIN_NAME]);
        run_ipt(bin, &["-F", CHAIN_NAME]);
        let check = Command::new(bin)
            .args(["-C", "OUTPUT", "-j", CHAIN_NAME])
            .status();
        if !matches!(check, Ok(s) if s.success()) {
            run_ipt(bin, &["-I", "OUTPUT", "1", "-j", CHAIN_NAME]);
        }
    }

    for (uid, _) in &cfg.net_blocked {
        let u = uid.to_string();
        run_ipt("iptables", &["-A", CHAIN_NAME, "-m", "owner", "--uid-owner", &u, "-j", "REJECT"]);
        run_ipt("ip6tables", &["-A", CHAIN_NAME, "-m", "owner", "--uid-owner", &u, "-j", "REJECT"]);
    }

    for (uid, _) in &cfg.lan_blocked {
        let u = uid.to_string();
        for cidr in ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16"] {
            run_ipt(
                "iptables",
                &["-A", CHAIN_NAME, "-m", "owner", "--uid-owner", &u, "-d", cidr, "-j", "REJECT"],
            );
        }
        for cidr6 in ["fe80::/10", "fc00::/7"] {
            run_ipt(
                "ip6tables",
                &["-A", CHAIN_NAME, "-m", "owner", "--uid-owner", &u, "-d", cidr6, "-j", "REJECT"],
            );
        }
    }
}

fn cmd_apply() {
    let cfg = load_config();
    set_sysfs_lock(Path::new(GPUBUSY), cfg.lock_gpubusy);
    for p in collect_cpufreq_paths() {
        set_sysfs_lock(&p, cfg.lock_cpufreq);
    }
    for p in collect_extra_paths() {
        set_sysfs_lock(&p, cfg.lock_extra);
    }
    rebuild_firewall(&cfg);
}

fn cmd_status() {
    let cfg = load_config();
    let gpu_locked = is_locked_other(Path::new(GPUBUSY));
    let cpu_locked = is_locked_other(Path::new(CPU0_FREQ));
    let extras = collect_extra_paths();
    let extra_locked_count = extras.iter().filter(|p| is_locked_other(p)).count();
    let extra_total = extras.len();
    let extra_locked = extra_total > 0 && extra_locked_count * 2 >= extra_total;

    let gpu_perm = perm_string(Path::new(GPUBUSY));
    let cpu_perm = perm_string(Path::new(CPU0_FREQ));

    let gpu_pct: f64 = fs::read_to_string(GPUBUSY)
        .ok()
        .and_then(|s| {
            let mut it = s.split_whitespace();
            let busy: f64 = it.next()?.parse().ok()?;
            let total: f64 = it.next()?.parse().ok()?;
            if total > 0.0 {
                Some((busy * 100.0) / total)
            } else {
                Some(0.0)
            }
        })
        .unwrap_or(0.0);

    let gpu_mhz: u64 = fs::read_to_string(GPUCLK)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|v| v / 1_000_000)
        .unwrap_or(0);

    let mut mem_total_kb: u64 = 0;
    let mut mem_avail_kb: u64 = 0;
    let mut swap_total_kb: u64 = 0;
    let mut swap_free_kb: u64 = 0;
    if let Ok(mi) = fs::read_to_string("/proc/meminfo") {
        for line in mi.lines() {
            let mut it = line.split_whitespace();
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                let val: u64 = v.parse().unwrap_or(0);
                match k {
                    "MemTotal:" => mem_total_kb = val,
                    "MemAvailable:" => mem_avail_kb = val,
                    "SwapTotal:" => swap_total_kb = val,
                    "SwapFree:" => swap_free_kb = val,
                    _ => {}
                }
            }
        }
    }

    let mut cpu_max_mhz: u64 = 0;
    let mut clusters = Vec::new();
    for c in [0, 4, 7] {
        let p = format!("/sys/devices/system/cpu/cpu{}/cpufreq/scaling_cur_freq", c);
        if let Ok(s) = fs::read_to_string(&p) {
            if let Ok(khz) = s.trim().parse::<u64>() {
                let mhz = khz / 1000;
                if mhz > cpu_max_mhz {
                    cpu_max_mhz = mhz;
                }
                clusters.push(mhz.to_string());
            }
        }
    }

    let temp_c: f64 = fs::read_to_string("/sys/class/power_supply/battery/temp")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|v| v / 10.0)
        .unwrap_or(0.0);

    println!(
        "{{\"lock_gpubusy\":{},\"lock_cpufreq\":{},\"lock_extra\":{},\"gpu_locked\":{},\"cpu_locked\":{},\"extra_locked\":{},\"extra_locked_count\":{},\"extra_total\":{},\"gpu_perm\":\"{}\",\"cpu_perm\":\"{}\",\"gpu_pct\":{:.1},\"gpu_mhz\":{},\"mem_total_kb\":{},\"mem_avail_kb\":{},\"swap_total_kb\":{},\"swap_free_kb\":{},\"cpu_max_mhz\":{},\"cpu_clusters\":[{}],\"temp_c\":{:.1}}}",
        if cfg.lock_gpubusy { 1 } else { 0 },
        if cfg.lock_cpufreq { 1 } else { 0 },
        if cfg.lock_extra { 1 } else { 0 },
        if gpu_locked { 1 } else { 0 },
        if cpu_locked { 1 } else { 0 },
        if extra_locked { 1 } else { 0 },
        extra_locked_count,
        extra_total,
        json_escape(&gpu_perm),
        json_escape(&cpu_perm),
        gpu_pct,
        gpu_mhz,
        mem_total_kb,
        mem_avail_kb,
        swap_total_kb,
        swap_free_kb,
        cpu_max_mhz,
        clusters.join(","),
        temp_c
    );
}

fn read_total_cpu_ticks() -> u64 {
    if let Ok(s) = fs::read_to_string("/proc/stat") {
        if let Some(first) = s.lines().next() {
            return first
                .split_whitespace()
                .skip(1)
                .filter_map(|v| v.parse::<u64>().ok())
                .sum();
        }
    }
    0
}

fn parse_proc_ticks(stat_line: &str) -> u64 {
    if let Some(idx) = stat_line.rfind(')') {
        let rest = &stat_line[idx + 1..];
        let mut it = rest.split_whitespace();
        let utime: u64 = it.nth(11).and_then(|v| v.parse().ok()).unwrap_or(0);
        let stime: u64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        return utime + stime;
    }
    0
}

fn sample_pids_ticks() -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            if let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() {
                let p = e.path().join("stat");
                if let Ok(s) = fs::read_to_string(p) {
                    map.insert(pid, parse_proc_ticks(&s));
                }
            }
        }
    }
    map
}

fn count_cpus() -> f64 {
    if let Ok(s) = fs::read_to_string("/proc/stat") {
        let c = s
            .lines()
            .skip(1)
            .take_while(|l| l.starts_with("cpu"))
            .count();
        if c > 0 {
            return c as f64;
        }
    }
    8.0
}

fn cmd_procs() {
    let t1 = read_total_cpu_ticks();
    let s1 = sample_pids_ticks();
    thread::sleep(Duration::from_millis(250));
    let t2 = read_total_cpu_ticks();
    let dt = t2.saturating_sub(t1).max(1) as f64;
    let ncpu = count_cpus();

    let mut out = String::from("[");
    let mut first = true;

    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            let pid = match e.file_name().to_string_lossy().parse::<u32>() {
                Ok(v) => v,
                Err(_) => continue,
            };
            let dir = e.path();
            let stat_str = match fs::read_to_string(dir.join("stat")) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let t_now = parse_proc_ticks(&stat_str);
            let cpu_pct = if let Some(&t_prev) = s1.get(&pid) {
                let dp = t_now.saturating_sub(t_prev) as f64;
                ((dp * 100.0 * ncpu) / dt).min(100.0 * ncpu)
            } else {
                0.0
            };

            let uid: u32 = fs::read_to_string(dir.join("status"))
                .ok()
                .and_then(|st| {
                    st.lines()
                        .find(|l| l.starts_with("Uid:"))
                        .and_then(|l| l.split_whitespace().nth(1))
                        .and_then(|v| v.parse().ok())
                })
                .unwrap_or(0);

            let cmdline = fs::read(dir.join("cmdline"))
                .ok()
                .map(|bytes| {
                    let first_arg = bytes.split(|&b| b == 0).next().unwrap_or(&[]);
                    String::from_utf8_lossy(first_arg).trim().to_string()
                })
                .unwrap_or_default();

            let name = if !cmdline.is_empty() {
                cmdline
            } else {
                fs::read_to_string(dir.join("comm"))
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            };

            let pss_kb: u64 = fs::read_to_string(dir.join("smaps_rollup"))
                .ok()
                .and_then(|sr| {
                    sr.lines()
                        .find(|l| l.starts_with("Pss:"))
                        .and_then(|l| l.split_whitespace().nth(1))
                        .and_then(|v| v.parse().ok())
                })
                .unwrap_or(0);

            let gpu_kb: u64 = fs::read_to_string(format!(
                "/sys/class/kgsl/kgsl-3d0/proc/{}/gpumem_mapped",
                pid
            ))
            .ok()
            .and_then(|g| g.trim().parse::<u64>().ok())
            .map(|b| b / 1024)
            .unwrap_or(0);

            if pss_kb == 0 && gpu_kb == 0 && uid < 10000 {
                continue;
            }
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!(
                "{{\"pid\":{},\"uid\":{},\"name\":\"{}\",\"cpu\":{:.1},\"pss_kb\":{},\"gpu_kb\":{},\"is_app\":{}}}",
                pid,
                uid,
                json_escape(&name),
                cpu_pct,
                pss_kb,
                gpu_kb,
                if uid >= 10000 { 1 } else { 0 }
            ));
        }
    }
    out.push(']');
    println!("{}", out);
}

fn cmd_managed() {
    let cfg = load_config();
    let mut frozen = Vec::new();
    if let Ok(out) = Command::new("pm")
        .args(["list", "packages", "-d", "--user", "0"])
        .output()
    {
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            if let Some(pkg) = line.strip_prefix("package:") {
                let p = pkg.trim();
                if valid_pkg(p) {
                    frozen.push(format!("\"{}\"", json_escape(p)));
                }
            }
        }
    }
    let lan_json: Vec<String> = cfg
        .lan_blocked
        .iter()
        .map(|(u, p)| format!("{{\"uid\":{},\"pkg\":\"{}\"}}", u, json_escape(p)))
        .collect();
    let net_json: Vec<String> = cfg
        .net_blocked
        .iter()
        .map(|(u, p)| format!("{{\"uid\":{},\"pkg\":\"{}\"}}", u, json_escape(p)))
        .collect();
    let clip_json: Vec<String> = cfg
        .clip_blocked
        .iter()
        .map(|p| format!("\"{}\"", json_escape(p)))
        .collect();
    let bg_json: Vec<String> = cfg
        .bg_blocked
        .iter()
        .map(|p| format!("\"{}\"", json_escape(p)))
        .collect();

    println!(
        "{{\"frozen\":[{}],\"lan_blocked\":[{}],\"net_blocked\":[{}],\"clip_blocked\":[{}],\"bg_blocked\":[{}]}}",
        frozen.join(","),
        lan_json.join(","),
        net_json.join(","),
        clip_json.join(","),
        bg_json.join(",")
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        println!("{{\"ok\":false,\"error\":\"missing_command\"}}");
        return;
    }

    match args[1].as_str() {
        "apply" => cmd_apply(),
        "status" => cmd_status(),
        "procs" => cmd_procs(),
        "managed" => cmd_managed(),
        "toggle" => {
            if args.len() < 4 {
                println!("{{\"ok\":false,\"error\":\"usage\"}}");
                return;
            }
            let val = args[3] == "1";
            let mut cfg = load_config();
            match args[2].as_str() {
                "gpubusy" => {
                    cfg.lock_gpubusy = val;
                    let _ = save_config(&cfg);
                    set_sysfs_lock(Path::new(GPUBUSY), val);
                }
                "cpufreq" => {
                    cfg.lock_cpufreq = val;
                    let _ = save_config(&cfg);
                    for p in collect_cpufreq_paths() {
                        set_sysfs_lock(&p, val);
                    }
                }
                "extra" => {
                    cfg.lock_extra = val;
                    let _ = save_config(&cfg);
                    for p in collect_extra_paths() {
                        set_sysfs_lock(&p, val);
                    }
                }
                _ => {
                    println!("{{\"ok\":false,\"error\":\"invalid_target\"}}");
                    return;
                }
            }
            cmd_status();
        }
        "kill" => {
            let pid: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            if pid <= 10 {
                println!("{{\"ok\":false,\"error\":\"invalid_pid\"}}");
                return;
            }
            let ok = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            println!("{{\"ok\":{}}}", ok);
        }
        "freeze" => {
            let pkg = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let on = args.get(3).map(|s| s.as_str()) == Some("1");
            if !valid_pkg(pkg) {
                println!("{{\"ok\":false,\"error\":\"invalid_pkg\"}}");
                return;
            }
            let ok = if on {
                let _ = Command::new("am").args(["force-stop", pkg]).status();
                Command::new("pm")
                    .args(["disable-user", "--user", "0", pkg])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            } else {
                Command::new("pm")
                    .args(["enable", pkg])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            };
            println!("{{\"ok\":{},\"frozen\":{}}}", ok, if on { 1 } else { 0 });
        }
        "clipboard" => {
            let pkg = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let on = args.get(3).map(|s| s.as_str()) == Some("1");
            if !valid_pkg(pkg) {
                println!("{{\"ok\":false,\"error\":\"invalid_pkg\"}}");
                return;
            }
            let mode = if on { "ignore" } else { "allow" };
            let ok = Command::new("cmd")
                .args(["appops", "set", pkg, "READ_CLIPBOARD", mode])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            let mut cfg = load_config();
            cfg.clip_blocked.retain(|p| p != pkg);
            if on {
                cfg.clip_blocked.push(pkg.to_string());
            }
            let _ = save_config(&cfg);
            println!("{{\"ok\":{},\"mode\":\"{}\"}}", ok, mode);
        }
        "bg" => {
            let pkg = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let on = args.get(3).map(|s| s.as_str()) == Some("1");
            if !valid_pkg(pkg) {
                println!("{{\"ok\":false,\"error\":\"invalid_pkg\"}}");
                return;
            }
            let mode = if on { "ignore" } else { "allow" };
            let _ = Command::new("cmd")
                .args(["appops", "set", pkg, "RUN_ANY_IN_BACKGROUND", mode])
                .status();
            let _ = Command::new("cmd")
                .args(["appops", "set", pkg, "RUN_IN_BACKGROUND", mode])
                .status();
            let mut cfg = load_config();
            cfg.bg_blocked.retain(|p| p != pkg);
            if on {
                cfg.bg_blocked.push(pkg.to_string());
            }
            let _ = save_config(&cfg);
            println!("{{\"ok\":true,\"mode\":\"{}\"}}", mode);
        }
        "lan" | "net" => {
            let is_lan = args[1] == "lan";
            let uid: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let pkg = args.get(3).map(|s| s.as_str()).unwrap_or("");
            let on = args.get(4).map(|s| s.as_str()) == Some("1");
            if uid < 10000 || !valid_pkg(pkg) {
                println!("{{\"ok\":false,\"error\":\"invalid_uid_or_pkg\"}}");
                return;
            }
            let mut cfg = load_config();
            let list = if is_lan {
                &mut cfg.lan_blocked
            } else {
                &mut cfg.net_blocked
            };
            list.retain(|(u, _)| *u != uid);
            if on {
                list.push((uid, pkg.to_string()));
            }
            // Deduplicate
            let mut seen = HashSet::new();
            list.retain(|(u, _)| seen.insert(*u));
            let _ = save_config(&cfg);
            rebuild_firewall(&cfg);
            println!("{{\"ok\":true,\"blocked\":{}}}", if on { 1 } else { 0 });
        }
        _ => {
            println!("{{\"ok\":false,\"error\":\"unknown_command\"}}");
        }
    }
}
