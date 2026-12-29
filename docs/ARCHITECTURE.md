# Architecture

## Start-up

1. `boot/src/main.rs`, `efi_main`: chooses the screen mode, finds ACPI, reads the memory map, leaves the
   firmware (`ExitBootServices`) and fills in a `BootInfo`.
2. `kernel_entry`, on the kernel's own 8 MiB stack, calls `aether_kernel::init(boot_info)`.
3. `init` (`kernel/src/lib.rs`): serial port, GDT, IDT, heap, paging, ACPI, timers, PCI, disks, network
   card, keyboard, file system, the other CPUs, and then slow devices on threads (`boot_tasks`).
4. `aether_shell::run(boot_info)`, which never returns.

## Building a system on top

Write a crate with `pub fn run(boot_info: &'static BootInfo) -> !` and call it from `kernel_entry`
instead of `aether_shell::run`. That function is thread 0 and owns the main loop. Its duties:

- call `usb::poll`, `i2c_hid::poll` and `hda::poll_jacks` often;
- call `net::poll_background`, except while the `boot_tasks::NETWORK` task runs: DHCP reads the card
  directly, and a second reader would take its answer;
- call `splash::finish` before drawing;
- take keys with `ps2::pop_key` and the mouse with `ps2::pop_mouse`, whatever device they come from;
- wait with `thread::idle_wait` when there is nothing to do;
- call `guard::passed` once the system works. A start that never gets there makes the next one
  leave drivers out.

The kernel and the system are one program and call each other directly. For isolated programs there are
`usermode` (ring 3, system calls, a loader for static ELF files) and `space` (address spaces).

## Rules inside the kernel

- `memory::SpinLock` turns interrupts off while held: keep it short, never wait inside. `YieldMutex` is
  for longer work.
- The UEFI target has no SSE: the kernel's own code is soft-float, and SSE is used only in assembly.
- Below 4 GiB comes first for the heap, because some devices cannot reach further.

## On-disk format

`persist` keeps two copies of the saved state in the data partition and alternates between them, so a
power cut leaves the earlier one. Names such as `ORBYTOS DATA` and `ORBYTDB1` are the format OrbytOS
uses; they stay so that both can read the same disks. The kernel writes only to a disk that has that
partition.

## WebAssembly

`kernel/src/wasm/` and `web.rs` replace the hardware when the target is `wasm32`, so that the kernel runs
inside a web page. The page that provides screen, input, disk and network is not in this repository.

## Test builds

Variables read at compile time (`option_env!`), among them `AETHER_TEST_POWER=off|reboot`,
`AETHER_TEST_NET=1` and `AETHER_SAFE_LEVEL`.
