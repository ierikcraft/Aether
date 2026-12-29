# Third-party parts and references

- **Fonts**: `gfx/fonts/` and `gfx/src/font_data.rs`, made from it, are JetBrains Mono, copyright 2020
  The JetBrains Mono Project Authors, under the SIL Open Font License 1.1 (`gfx/fonts/OFL.txt`), not
  under the GPL.
- **Root certificates**: `kernel/src/net/roots.bin` comes from Mozilla's CA bundle (MPL-2.0), made with
  `tools/make_roots.py`.
- **Drivers**: written for Aether, using as reference the public documentation and, for register values,
  start-up sequences and errata, the Linux drivers named at the top of each file (e1000e, igb, r8169,
  tg3, atl1c, alx, iwlwifi, rtw88, rtw89, mt76, ath10k) and OpenBSD's. The authors of those drivers made
  this possible.
- **Firmware** for Wi-Fi and Bluetooth is not included.
