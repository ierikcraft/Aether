# Contributing

1. Build with `cargo build --release` and start the image in a virtual machine before sending a change.
2. One subject per pull request. Say what it changes and where you ran it: machine or VM, and card.
3. No external crates, and nothing that cannot be distributed under GPL-2.0: no fonts, firmware or code
   of unclear origin. If you took values from another driver, name it.
4. Contributions are accepted under GPL-2.0-only. Sign off your commits (`git commit -s`) to state that
   you have the right to send them ([Developer Certificate of Origin](https://developercertificate.org/)).

For a bug on a real PC, attach the output of `log`, and `lspci` and `lsusb` from the console. On a stick
made with `make_image.py`, the same is in `BOOTLOG.TXT` 20 seconds after starting. Check it for personal data first.

Report security problems in private through GitHub's "Report a vulnerability", not in a public issue.
