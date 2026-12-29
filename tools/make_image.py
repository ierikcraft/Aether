#!/usr/bin/env python3
"""Makes a disk image that starts Aether: a GPT disk with a FAT32 boot partition and a data one.

    cargo build --release
    python tools/make_image.py [--efi FILE] [--out build/aether.img] [--size-mb 1024]

The image works on a USB stick, in QEMU (raw, with OVMF) and in VirtualBox (VBoxManage
convertfromraw). Files in `firmware/`, if any, go into FIRMWARE.PAK for Wi-Fi and Bluetooth cards.
If boot/bios/build.py has been run, PCs without 64-bit UEFI can start from it too.

Names and marks that begin with ORBYT are the on-disk format of OrbytOS, which the kernel reads."""

import argparse
import hashlib
import os
import struct
import subprocess
import uuid
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIOS_LOADER = ROOT / "boot" / "bios" / "bios.bin"
IA32_LOADER = ROOT / "boot" / "bios" / "bootia32.efi"
FIRMWARE = ROOT / "firmware"

SECTOR_SIZE = 512
PART_FIRST_LBA = 2048
PART_SECTORS = 1_048_576  # 512 MiB: room for two systems and the firmware
ESP_LAST_LBA = PART_FIRST_LBA + PART_SECTORS - 1


class SparseDisk:
    """A disk image held as the few regions that are not zero."""

    def __init__(self, size: int) -> None:
        self.size = size
        self.chunks: list[tuple[int, bytes]] = []

    def __len__(self) -> int:
        return self.size

    def put(self, off: int, data: bytes) -> None:
        if off < 0 or off + len(data) > self.size:
            raise ValueError("write outside the disk")
        self.chunks.append((off, bytes(data)))

    def write(self, path: Path) -> None:
        if path.exists():
            path.unlink()
        path.write_bytes(b"")
        if os.name == "nt":
            # Unwritten ranges take no space on NTFS.
            subprocess.run(["fsutil", "sparse", "setflag", str(path)], capture_output=True, text=True)
        with open(path, "r+b") as fh:
            # Not truncate(): on Windows it writes every zero.
            fh.seek(self.size - 1)
            fh.write(b"\0")
            for off, data in self.chunks:
                fh.seek(off)
                fh.write(data)



CLUSTER_SECTORS = 8
CLUSTER = CLUSTER_SECTORS * SECTOR_SIZE
RESERVED_SECTORS = 32
NUM_FATS = 2
FAT_SIZE_SECTORS = 1024
DATA_START_REL = RESERVED_SECTORS + NUM_FATS * FAT_SIZE_SECTORS
DATA_CLUSTERS = (PART_SECTORS - DATA_START_REL) // CLUSTER_SECTORS  # >= 65525 -> valid FAT32
BOOTLOG_BYTES = 128 << 10
BOOTLOG_MAGIC = "ORBYTOS-BOOTLOG v1"
# Starts that did not finish (kernel/src/guard.rs): none yet.
STARTS = (b"ORBYTARR" + bytes([0, 0xFF])).ljust(512, b"\0")


def make_dir_entry(name83: bytes, attr: int, cluster: int, size: int) -> bytes:
    assert len(name83) == 11
    hi = (cluster >> 16) & 0xFFFF
    lo = cluster & 0xFFFF
    return struct.pack(
        "<11sBBBHHHHHHHI",
        name83,
        attr,
        0,          # NTRes
        0,          # CrtTimeTenth
        0x5280,     # CrtTime
        0x5B85,     # CrtDate
        0x5B85,     # LstAccDate
        hi,         # FstClusHI
        0x5280,     # WrtTime
        0x5B85,     # WrtDate
        lo,         # FstClusLO
        size,
    )


def firmware_pack() -> bytes:
    files = sorted(p for p in FIRMWARE.rglob("*") if p.is_file())
    at, index, body = 12 + 84 * len(files), b"", b""
    for p in files:
        data = p.read_bytes()
        c = zlib.compressobj(9, zlib.DEFLATED, -15)
        packed = c.compress(data) + c.flush()
        assert len(p.name) < 40
        index += struct.pack("<40sIII", p.name.encode(), at + len(body), len(packed), len(data)) + hashlib.sha256(data).digest()
        body += packed
    return b"ORBYTFW1" + struct.pack("<I", len(files)) + index + body


def build_fat32_partition(efi_bytes: bytes) -> bytes:
    """The boot partition, up to its last cluster in use (the rest is zeros)."""
    # Clusters: 2 = /, 3 = /EFI, 4 = /EFI/BOOT, and then each file in one piece.
    # BOOTLOG.TXT: Aether writes its boot log and hardware diagnostics into these sectors (never
    # anywhere else), so the log of a real PC can be read from Windows by plugging the stick back in.
    log = (BOOTLOG_MAGIC + "\r\nAether aun no ha escrito aqui su registro de arranque.\r\n").encode("ascii")
    files = {
        b"BOOTX64 EFI": efi_bytes,
        b"BOOTLOG TXT": log.ljust(BOOTLOG_BYTES, b" "),
        b"ARRANQUESTA": STARTS,
        # What Wi-Fi and Bluetooth chips need to start (kernel/src/firmware.rs).
        b"FIRMWAREPAK": firmware_pack(),
    }
    if IA32_LOADER.exists():
        files[b"BOOTIA32EFI"] = IA32_LOADER.read_bytes()  # for PCs whose UEFI is a 32-bit one
    fat = bytearray(FAT_SIZE_SECTORS * SECTOR_SIZE)
    struct.pack_into("<IIIII", fat, 0, 0x0FFFFFF8, 0x0FFFFFFF, 0x0FFFFFFF, 0x0FFFFFFF, 0x0FFFFFFF)
    first, next_free_cluster = {}, 5
    for name, data in files.items():
        first[name] = next_free_cluster
        n = -(-len(data) // CLUSTER)
        for c in range(next_free_cluster, next_free_cluster + n):
            struct.pack_into("<I", fat, c * 4, c + 1 if c + 1 < next_free_cluster + n else 0x0FFFFFFF)
        next_free_cluster += n
    free_clusters = DATA_CLUSTERS - (next_free_cluster - 2)
    # An update needs room for one more system.
    if free_clusters * CLUSTER < 2 * len(efi_bytes):
        raise SystemExit("The boot partition is too small for the system, its firmware and an update")
    part = bytearray((DATA_START_REL + (next_free_cluster - 2) * CLUSTER_SECTORS) * SECTOR_SIZE)

    # 1. Boot sector (rel LBA 0) & backup (rel LBA 6)
    boot = bytearray(512)
    boot[0:3] = b"\xEB\x58\x90"
    boot[3:11] = b"ORBYTOS "
    struct.pack_into(
        "<HBHBHHBHHHII",
        boot,
        11,
        SECTOR_SIZE,       # BytsPerSec
        CLUSTER_SECTORS,   # SecPerClus
        RESERVED_SECTORS,  # RsvdSecCnt
        NUM_FATS,          # NumFATs
        0,                 # RootEntCnt
        0,                 # TotSec16
        0xF8,              # Media
        0,                 # FATSz16
        63,                # SecPerTrk
        255,               # NumHeads
        PART_FIRST_LBA,    # HiddSec
        PART_SECTORS,      # TotSec32
    )
    struct.pack_into(
        "<IHHIHH12sBBBI11s8s",
        boot,
        36,
        FAT_SIZE_SECTORS,  # FATSz32
        0,                 # ExtFlags
        0,                 # FSVer
        2,                 # RootClus
        1,                 # FSInfo
        6,                 # BkBootSec
        b"\x00" * 12,
        0x80,              # DrvNum
        0,                 # Reserved1
        0x29,              # BootSig
        0x4F524259,        # VolID ("ORBY")
        b"ORBYTOS    ",
        b"FAT32   ",
    )
    boot[510:512] = b"\x55\xAA"
    part[0:512] = boot
    part[6 * 512 : 7 * 512] = boot

    # 2. FSInfo (rel LBA 1) & backup (rel LBA 7)
    fsinfo = bytearray(512)
    struct.pack_into("<I", fsinfo, 0, 0x41615252)
    struct.pack_into("<III", fsinfo, 484, 0x61417272, free_clusters, next_free_cluster)
    struct.pack_into("<I", fsinfo, 508, 0xAA550000)
    part[512:1024] = fsinfo
    part[7 * 512 : 8 * 512] = fsinfo

    # 3. FAT tables
    fat1_off = RESERVED_SECTORS * SECTOR_SIZE
    fat2_off = (RESERVED_SECTORS + FAT_SIZE_SECTORS) * SECTOR_SIZE
    part[fat1_off : fat1_off + len(fat)] = fat
    part[fat2_off : fat2_off + len(fat)] = fat

    def write_cluster(cluster: int, data: bytes) -> None:
        rel_lba = DATA_START_REL + (cluster - 2) * CLUSTER_SECTORS
        off = rel_lba * SECTOR_SIZE
        part[off : off + len(data)] = data

    def entry(name: bytes) -> bytes:
        return make_dir_entry(name, 0x20, first[name], len(files[name]))

    def dots(own: int, parent: int) -> bytes:
        return make_dir_entry(b".          ", 0x10, own, 0) + make_dir_entry(b"..         ", 0x10, parent, 0)

    write_cluster(2, make_dir_entry(b"EFI        ", 0x10, 3, 0) + entry(b"BOOTLOG TXT") + entry(b"FIRMWAREPAK") + entry(b"ARRANQUESTA"))
    write_cluster(3, dots(3, 0) + make_dir_entry(b"BOOT       ", 0x10, 4, 0))
    write_cluster(4, dots(4, 3) + b"".join(entry(n) for n in files if n.startswith(b"BOOT") and n.endswith(b"EFI")))
    for name, data in files.items():
        write_cluster(first[name], data)
    return bytes(part)


def build_gpt_disk(efi_bytes: bytes, total_sectors: int) -> SparseDisk:
    last_usable = total_sectors - 34
    disk = SparseDisk(total_sectors * SECTOR_SIZE)

    # LBA 0: Protective MBR
    mbr = bytearray(512)
    # Start-up code for PCs without UEFI (boot/bios), with its loader after the partition
    # table. Some BIOSes only start disks with an "active" partition, and some UEFI ones turn
    # down the whole disk if the mark is on the GPT entry: an empty entry carries it.
    bios = BIOS_LOADER.read_bytes() if BIOS_LOADER.exists() else bytes(440)
    mbr[:440] = bios[:440]
    assert len(bios) - 440 <= (PART_FIRST_LBA - 34) * SECTOR_SIZE
    disk.put(34 * SECTOR_SIZE, bios[440:])
    mbr[446 : 446 + 16] = struct.pack(
        "<B3sB3sII",
        0,
        b"\x00\x02\x00",
        0xEE,
        b"\xFF\xFF\xFF",
        1,
        total_sectors - 1,
    )
    mbr[462 : 462 + 16] = struct.pack("<B3sB3sII", 0x80, b"\x00\x01\x00", 0, b"\x00\x01\x00", 0, 1)
    mbr[510:512] = b"\x55\xAA"
    disk.put(0, mbr)

    # GPT Partition Entries (128 * 128 = 16384 bytes)
    entries = bytearray(128 * 128)
    esp_type_guid = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
    part_guid = uuid.uuid4().bytes_le
    data_type_guid = uuid.UUID("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7").bytes_le
    data_part_guid = uuid.UUID("7A91E4D2-3C10-4D62-9A55-20260A1B0C0E").bytes_le
    disk_guid = uuid.uuid4().bytes_le
    name_utf16 = "ORBYTOS ESP".encode("utf-16le").ljust(72, b"\x00")
    data_name_utf16 = "ORBYTOS DATA".encode("utf-16le").ljust(72, b"\x00")

    struct.pack_into(
        "<16s16sQQQ72s",
        entries,
        0,
        esp_type_guid,
        part_guid,
        PART_FIRST_LBA,
        ESP_LAST_LBA,
        0,
        name_utf16,
    )
    struct.pack_into(
        "<16s16sQQQ72s",
        entries,
        128,
        data_type_guid,
        data_part_guid,
        ESP_LAST_LBA + 1,
        last_usable,
        0,
        data_name_utf16,
    )
    entries_crc = zlib.crc32(entries) & 0xFFFFFFFF

    def make_gpt_header(my_lba: int, alt_lba: int, entry_lba: int) -> bytes:
        hdr = bytearray(512)
        struct.pack_into(
            "<8sIIIIQQQQ16sQIII",
            hdr,
            0,
            b"EFI PART",
            0x00010000,
            92,
            0,
            0,
            my_lba,
            alt_lba,
            34,
            last_usable,
            disk_guid,
            entry_lba,
            128,
            128,
            entries_crc,
        )
        hdr_crc = zlib.crc32(hdr[:92]) & 0xFFFFFFFF
        struct.pack_into("<I", hdr, 16, hdr_crc)
        return bytes(hdr)

    # Primary GPT Header (LBA 1) & Entries (LBA 2..33)
    disk.put(512, make_gpt_header(1, total_sectors - 1, 2))
    disk.put(1024, entries)

    # Partition data (LBA 2048..)
    fat32_part = build_fat32_partition(efi_bytes)
    part_off = PART_FIRST_LBA * SECTOR_SIZE
    disk.put(part_off, fat32_part)

    # Backup GPT Entries & Header
    backup_entries_lba = total_sectors - 33
    backup_off = backup_entries_lba * SECTOR_SIZE
    disk.put(backup_off, entries)
    disk.put((total_sectors - 1) * SECTOR_SIZE, make_gpt_header(total_sectors - 1, 1, backup_entries_lba))

    return disk


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    ap.add_argument("--efi", type=Path, default=target / "x86_64-unknown-uefi" / "release" / "aether-boot.efi")
    ap.add_argument("--out", type=Path, default=ROOT / "build" / "aether.img")
    ap.add_argument("--size-mb", type=int, default=1024)
    a = ap.parse_args()
    if a.size_mb < 768:
        ap.error("--size-mb: 768 at least")
    if not a.efi.exists():
        ap.error(f"{a.efi} is missing: run 'cargo build --release' first")
    a.out.parent.mkdir(parents=True, exist_ok=True)
    build_gpt_disk(a.efi.read_bytes(), a.size_mb * 2048).write(a.out)
    print(a.out)


if __name__ == "__main__":
    main()
