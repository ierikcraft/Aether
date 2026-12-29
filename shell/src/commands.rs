use alloc::string::{String, ToString};
use core::fmt::Write;

use aether_kernel::{fs, io, memory, net, pci, persist, power, ps2, rtc, serial, smp, thread, timer, usb, version};

use crate::console::Console;

const HELP: &str = "  help                 this list
  version              kernel version
  uptime, date         time since boot, clock
  cpu, mem             processor and memory
  ps                   threads
  lspci, lsusb         devices
  ls, cd, pwd, cat     look around the file system
  write FILE TEXT      create or replace a file
  mkdir DIR, rm PATH   create a folder, remove
  save                 keep /Users and /Applications on the disk
  layout [NAME]        keyboard: us, es, ca, latam, fr, de
  net                  network settings
  dhcp                 ask for an address again
  resolve NAME         DNS lookup
  ping HOST            four echo requests
  get URL              HTTP or HTTPS request (first 2 KiB)
  log                  kernel log
  clear, reboot, off
";

macro_rules! out {
    ($c:expr, $($a:tt)*) => { let _ = writeln!($c, $($a)*); };
}

pub fn run(line: &str, cwd: &mut String, con: &mut Console) {
    let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
    if let Err(e) = execute(cmd, rest.trim(), cwd, con) {
        out!(con, "{}: {}", cmd, e);
    }
}

fn execute(cmd: &str, rest: &str, cwd: &mut String, con: &mut Console) -> Result<(), String> {
    let path = |p: &str| fs::normalize_path(cwd, p);
    match cmd {
        "help" => con.print(HELP),
        "version" => {
            out!(con, "{} build {}", version::full_name(), version::BUILD);
        }
        "uptime" => {
            let s = timer::uptime_ms() / 1000;
            out!(con, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
        }
        "date" => {
            let d = rtc::read_datetime();
            out!(con, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}", d.year, d.month, d.day, d.hour, d.minute, d.second);
        }
        "cpu" => {
            let c = io::cpu_info();
            out!(con, "{} ({}), {} of {} logical CPUs online", c.brand_str().trim(), c.vendor_str(), smp::cpus_online(), c.logical_cores);
        }
        "mem" => {
            let m = memory::stats();
            out!(con, "RAM   {} MiB", m.total_ram_bytes >> 20);
            out!(con, "heap  {} MiB, {} KiB used, {} allocations", m.heap_total_bytes >> 20, m.heap_used_bytes >> 10, m.alloc_count);
        }
        "ps" => {
            out!(con, "{:>4}  {:>8}  {:<12} NAME", "ID", "TICKS", "STATE");
            for t in thread::list() {
                let state = alloc::format!("{:?}", t.state);
                out!(con, "{:>4}  {:>8}  {:<12} {}", t.id, t.ticks, state, t.name);
            }
        }
        "lspci" => {
            for d in pci::devices() {
                out!(con, "{:02x}:{:02x}.{} [{:04x}:{:04x}] {} - {}", d.bus, d.slot, d.func, d.vendor_id, d.device_id, d.vendor_name(), d.class_name());
            }
        }
        "lsusb" => {
            for d in usb::describe_devices() {
                out!(con, "{}", d);
            }
        }
        "pwd" => {
            out!(con, "{}", cwd);
        }
        "cd" => {
            let p = path(if rest.is_empty() { "/" } else { rest });
            if !fs::is_dir(&p) {
                return Err("no such folder".to_string());
            }
            *cwd = p;
        }
        "ls" => {
            for e in fs::list_dir(&path(if rest.is_empty() { "." } else { rest }))? {
                if e.is_dir {
                    out!(con, "{:>10}  {}/", "", e.name);
                } else {
                    out!(con, "{:>10}  {}", e.size, e.name);
                }
            }
        }
        "cat" => {
            let data = fs::read_file(&path(rest))?;
            con.print(&String::from_utf8_lossy(&data));
            con.print("\n");
        }
        "write" => {
            let (file, text) = rest.split_once(' ').ok_or("usage: write FILE TEXT")?;
            fs::write_file(&path(file), text.as_bytes())?;
        }
        "mkdir" if !rest.is_empty() => fs::mkdir(&path(rest))?,
        "rm" if !rest.is_empty() => fs::remove(&path(rest))?,
        "save" => {
            // An encrypted store belongs to the system that made it.
            if matches!(persist::probe_state(), persist::LoadOutcome::Locked(_)) {
                return Err("the files on this disk are encrypted: not replaced".to_string());
            }
            persist::save_state(true, &[])?;
            out!(con, "saved");
        }
        "layout" => {
            if !rest.is_empty() {
                let l = ps2::KeyboardLayout::ALL.into_iter().find(|l| l.label().eq_ignore_ascii_case(rest));
                ps2::set_layout(l.ok_or("unknown layout")?);
            }
            out!(con, "{}", ps2::layout().full_name());
        }
        "net" => {
            let c = net::net_config();
            out!(con, "card     {}", if net::is_ready() { net::e1000::driver_name() } else { "none" });
            if net::is_ready() {
                out!(con, "mac      {}", net::format_mac(net::e1000::mac_addr()));
            }
            out!(con, "address  {} / {}{}", net::format_ip(c.ip), net::format_ip(c.mask), if net::dhcp_acquired() { " (DHCP)" } else { " (default)" });
            out!(con, "gateway  {}", net::format_ip(c.gateway));
            out!(con, "dns      {}", net::format_ip(c.dns));
        }
        "dhcp" => match net::dhcp_acquire(4000) {
            Some(c) => {
                out!(con, "{}", net::format_ip(c.ip));
            }
            None => return Err("no answer".to_string()),
        },
        "resolve" if !rest.is_empty() => {
            out!(con, "{}", net::format_ip(net::dns_resolve(rest)?));
        }
        "ping" if !rest.is_empty() => {
            let ip = match net::parse_ipv4(rest) {
                Some(ip) => ip,
                None => net::dns_resolve(rest)?,
            };
            for seq in 1..=4 {
                match net::ping(ip, seq, 1000) {
                    Some(ms) => {
                        out!(con, "{}: seq {} {} ms", net::format_ip(ip), seq, ms);
                    }
                    None => {
                        out!(con, "{}: seq {} no answer", net::format_ip(ip), seq);
                    }
                }
            }
        }
        "get" if !rest.is_empty() => {
            let r = net::http_get(rest, 15_000, 1 << 20)?;
            out!(con, "{} ({} bytes)", r.status_code, r.body.len());
            con.print(&String::from_utf8_lossy(&r.body[..r.body.len().min(2048)]));
            con.print("\n");
        }
        "log" => {
            // Not `print`: that would write the log into itself.
            for c in serial::boot_log().chars() {
                con.put(c);
            }
        }
        "clear" => con.clear(),
        "reboot" => power::reboot(),
        "off" => power::shutdown(),
        "mkdir" | "rm" | "resolve" | "ping" | "get" => return Err("missing argument (see 'help')".to_string()),
        _ => return Err("unknown command (see 'help')".to_string()),
    }
    Ok(())
}
