# Aether

Aether is an operating system kernel for x86_64 PCs, written from scratch in Rust (`no_std`, no
external crates). It is the kernel of OrbytOS, published here on its own so that anyone can study
it, change it or build an operating system on top of it.

[Léeme en español](README.es.md)

It starts from UEFI, brings up the machine and hands control to a small console. Replace that
console with your own system.

## What it has

| Area | Contents |
|---|---|
| CPU | GDT/TSS, IDT, paging with NX and guard pages, SMP, preemptive threads, ring 3 with `syscall`/`sysret`, separate address spaces |
| Platform | ACPI with an AML interpreter, HPET, TSC, PIT, RTC, power off and reset, laptop batteries and backlight |
| Storage | AHCI, NVMe, IDE, SD/eMMC, USB mass storage; FAT32 reading; crash-safe store with optional AES-256-GCM encryption |
| Network | Intel, Realtek, Broadcom, Atheros, Marvell, nForce, VirtIO, VMXNET3, PCnet and USB Ethernet; Wi-Fi drivers for Intel, Realtek, MediaTek and Qualcomm; ARP, IPv4, UDP, TCP, DHCP, DNS, NTP, TLS, HTTP |
| Input | PS/2, USB HID, I2C HID touchpads |
| USB | xHCI and older controllers, hubs, HID, storage, audio, cameras, Ethernet, Bluetooth |
| Sound | HD Audio, AC'97, USB audio |
| Bluetooth | Intel, MediaTek and Realtek adapters |

**How much of this is tested.** This standalone tree has been started in VirtualBox (UEFI, SATA,
Intel e1000, 2 CPUs): console, threads, disk, DHCP, DNS, ping, HTTPS, saving across a restart,
reset and power off. Many of the other drivers need hardware the project does not have, and some
have never run on the real device. Reports from real machines are very welcome.

## What it is not

- It is not Linux and does not run Linux programs. It has no POSIX system calls: the kernel
  offers ring 3, a loader for static ELF programs, address spaces and threads, and the system on top
  decides the rest.
- It is not audited. Do not trust its cryptography, TLS or disk encryption with real secrets.
- The file system lives in memory. Only `/Users` and `/Applications` are written to disk, when asked.

## Build and run

You need Rust 1.99 or later and Python 3.

```sh
rustup target add x86_64-unknown-uefi
cargo build --release
python tools/make_image.py
```

That leaves `build/aether.img`, a bootable disk image.

VirtualBox: convert it, attach it to a SATA controller and enable EFI in the machine's settings.

```sh
VBoxManage convertfromraw build/aether.img build/aether.vdi
```

QEMU (not tested yet), with the OVMF firmware of your distribution:

```sh
qemu-system-x86_64 -machine q35 -m 2G -smp 2 -bios OVMF.fd -serial stdio \
  -drive file=build/aether.img,format=raw,if=none,id=d -device ich9-ahci,id=a -device ide-hd,drive=d,bus=a.0 \
  -nic user,model=e1000
```

On a real PC, write the image to a USB stick (this erases the stick) and turn Secure Boot off.

The console takes the keyboard and the first serial port (115200 8N1). Type `help`.

## Layout

| Folder | Contents |
|---|---|
| `boot/` | UEFI entry point; `boot/bios/` has an optional loader for PCs without 64-bit UEFI |
| `kernel/` | the kernel |
| `gfx/` | small software renderer for the boot and panic screens, and image decoding |
| `shell/` | the console: the part to replace |
| `tools/` | disk image, fonts, root certificates, Wi-Fi tables |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how it starts and how to build on it. Kernel
messages are mostly in Spanish, the language it was written in; translations are welcome.

## Wi-Fi and Bluetooth firmware

Those chips need firmware that belongs to their makers, so it is not here. Put the files from
[linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git) in a
`firmware/` folder and `make_image.py` packs them. Realtek cards also need tables made with
`tools/make_rtw_tables.py` and `tools/make_rtw89_tables.py`.

## License

GPL-2.0-only, the same as Linux: see [LICENSE](LICENSE). Whoever distributes a modified version
must publish its source under the same terms. Third-party parts are in [CREDITS.md](CREDITS.md).
