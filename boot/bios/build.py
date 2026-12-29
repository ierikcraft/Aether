#!/usr/bin/env python3
"""Builds boot/bios/bios.bin (first sector + loader for PCs without UEFI) and bootia32.efi (for
32-bit UEFI) with Zig's C compiler.
Optional: tools/make_image.py puts them in the image if they exist."""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ZIG = os.environ.get("ZIG") or shutil.which("zig") or sys.exit("zig not found: install it or set ZIG")

with tempfile.TemporaryDirectory() as tmp:
    elf, raw = Path(tmp) / "bios.elf", Path(tmp) / "bios.raw"
    flags = "-target x86-freestanding-none -march=i686 -Os -ffreestanding -fno-stack-protector -fno-sanitize=all -fno-pic -fno-pie -nostdlib -static -mno-sse -mno-mmx -mno-80387 -msoft-float -fno-builtin -Wall"
    r = subprocess.run([str(ZIG), "cc", *flags.split(), "-T", str(HERE / "link.ld"), str(HERE / "boot.S"), str(HERE / "loader.c"), "-o", str(elf)])
    if r.returncode or subprocess.run([str(ZIG), "objcopy", "-O", "binary", str(elf), str(raw)]).returncode:
        sys.exit(1)
    pe = Path(tmp) / "bootia32.efi"
    flags = "-target x86-uefi-msvc -Os -ffreestanding -fno-stack-protector -fno-sanitize=all -nostdlib -mno-sse -mno-mmx -msoft-float -fno-builtin -Wall -Wl,--subsystem,efi_application"
    if subprocess.run([str(ZIG), "cc", *flags.split(), str(HERE / "efi32.c"), "-o", str(pe)]).returncode:
        sys.exit(1)
    (HERE / "bootia32.efi").write_bytes(pe.read_bytes())
    b = raw.read_bytes()
# 0x7C00: first sector; 0x8000: loader.
assert b[:1] == b"\xfa" and len(b) > 0x400
mbr, loader = b[:440].ljust(440, b"\0"), b[0x400:]
assert len(loader) <= 64 * 512, len(loader)
(HERE / "bios.bin").write_bytes(mbr + loader)
print(f"bios.bin: cargador de {len(loader)} bytes")
