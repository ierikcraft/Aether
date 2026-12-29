//! A small console on top of the kernel, so that Aether starts and can be used by itself.
//!
//! It reads the keyboard (PS/2, USB) and the first serial port, and writes to the screen and to
//! that same port. An operating system built on Aether replaces this crate: all the kernel needs
//! is a function that never returns, called by `boot` once everything is initialised.

#![no_std]

extern crate alloc;

mod commands;
mod console;

use alloc::string::String;
use alloc::vec::Vec;

use aether_kernel::boot_info::BootInfo;
use aether_kernel::ps2::{self, KeyCode, KeyboardLayout};
use aether_kernel::{boot_tasks, fs, guard, hda, i2c_hid, io, net, persist, serial_print, splash, task, thread, timer, usb, version};

use console::Console;

const COM1: u16 = 0x3F8;

enum Input {
    Char(char),
    Enter,
    Backspace,
    Up,
    Down,
    Clear,
    Cancel,
}

/// The next key, from the keyboard or from the serial port.
fn next_input(escape: &mut u8) -> Option<Input> {
    while let Some(k) = ps2::pop_key() {
        if !k.pressed {
            continue;
        }
        return Some(match k.code {
            KeyCode::Char('c' | 'C') if k.ctrl => Input::Cancel,
            KeyCode::Char('l' | 'L') if k.ctrl => Input::Clear,
            KeyCode::Char(c) if !k.ctrl => Input::Char(c),
            KeyCode::Enter => Input::Enter,
            KeyCode::Backspace => Input::Backspace,
            KeyCode::Up => Input::Up,
            KeyCode::Down => Input::Down,
            _ => continue,
        });
    }
    loop {
        // A port that is not there reads as 0xFF.
        let status = unsafe { io::inb(COM1 + 5) };
        if status == 0xFF || status & 1 == 0 {
            return None;
        }
        let b = unsafe { io::inb(COM1) };
        // Arrows arrive as ESC [ A.
        match (*escape, b) {
            (0, 0x1B) => *escape = 1,
            (1, b'[') => *escape = 2,
            (2, _) => {
                *escape = 0;
                match b {
                    b'A' => return Some(Input::Up),
                    b'B' => return Some(Input::Down),
                    _ => {}
                }
            }
            _ => {
                *escape = 0;
                match b {
                    b'\r' | b'\n' => return Some(Input::Enter),
                    8 | 127 => return Some(Input::Backspace),
                    3 => return Some(Input::Cancel),
                    12 => return Some(Input::Clear),
                    0x20..=0x7E => return Some(Input::Char(b as char)),
                    _ => {}
                }
            }
        }
    }
}

/// What devices need from whoever owns the main loop.
fn poll_devices() {
    usb::poll();
    i2c_hid::poll();
    hda::poll_jacks();
    // While DHCP waits for its answer, nobody else may take frames from the card.
    if !boot_tasks::running(boot_tasks::NETWORK) {
        net::poll_background();
    }
}

pub fn run(boot_info: &'static BootInfo) -> ! {
    // The network may take seconds; the console does not wait for it.
    while boot_tasks::running(boot_tasks::NVME | boot_tasks::USB) && boot_tasks::elapsed_ms() < 10_000 {
        poll_devices();
        thread::idle_wait();
    }
    ps2::set_layout(KeyboardLayout::Us);
    // Files kept by the `save` command.
    let kept = match persist::probe_state() {
        persist::LoadOutcome::Plaintext(s) => {
            fs::restore_user_tree(&s.entries, &s.trash_origins);
            "Saved files restored.\n"
        }
        persist::LoadOutcome::Locked(_) => "The files on this disk are encrypted (CoreVault): not loaded.\n",
        persist::LoadOutcome::None => "",
    };
    splash::finish();

    let mut con = Console::new(&boot_info.framebuffer);
    con.print(&version::full_name());
    con.print("\n");
    con.print(kept);
    con.print("Type 'help' for the list of commands.\n\n");

    let mut cwd = String::from("/");
    let mut line = String::new();
    let mut history: Vec<String> = Vec::new();
    let mut at = 0;
    let mut escape = 0;
    let mut beat = 0;
    let mut settled = false;
    prompt(&mut con, &cwd);

    loop {
        poll_devices();
        while let Some(i) = next_input(&mut escape) {
            match i {
                Input::Char(c) => {
                    line.push(c);
                    con.put(c);
                    serial_print!("{}", c);
                }
                Input::Backspace => {
                    if line.pop().is_some() {
                        con.backspace();
                        serial_print!("\u{8} \u{8}");
                    }
                }
                Input::Enter => {
                    con.print("\n");
                    let cmd = core::mem::take(&mut line);
                    if !cmd.trim().is_empty() {
                        commands::run(cmd.trim(), &mut cwd, &mut con);
                        if history.last() != Some(&cmd) {
                            history.push(cmd);
                        }
                    }
                    at = history.len();
                    prompt(&mut con, &cwd);
                }
                Input::Cancel => {
                    line.clear();
                    con.print("^C\n");
                    prompt(&mut con, &cwd);
                }
                Input::Clear => {
                    con.clear();
                    prompt(&mut con, &cwd);
                    con.print(&line);
                }
                Input::Up | Input::Down => {
                    at = if matches!(i, Input::Up) { at.saturating_sub(1) } else { (at + 1).min(history.len()) };
                    while line.pop().is_some() {
                        con.backspace();
                        serial_print!("\u{8} \u{8}");
                    }
                    line = history.get(at).cloned().unwrap_or_default();
                    con.print(&line);
                }
            }
        }
        let now = timer::uptime_ms();
        con.cursor((now / 500) % 2 == 0);
        if now >= beat + 1000 {
            beat = now;
            task::heartbeat(None);
        }
        // This start went well: the next one is not a rescue. It writes on the disk.
        if !settled && now > 20_000 {
            settled = true;
            if thread::spawn("sys:boot-ok", guard::passed).is_err() {
                guard::passed();
            }
            // The log and the hardware found, in BOOTLOG.TXT of the boot partition.
            aether_kernel::save_diagnostics_apart();
        }
        thread::idle_wait();
    }
}

fn prompt(con: &mut Console, cwd: &str) {
    con.print("aether:");
    con.print(cwd);
    con.print("$ ");
}
