//! Version of this kernel.

use alloc::format;
use alloc::string::String;

pub const VERSION: &str = "1.0.0";
/// Goes up by one with every published update. Updates only install a higher number.
const RELEASE_BUILD: u32 = 1;
pub const CODENAME: &str = "Genesis";

/// Build number (test builds can pass another one in AETHER_TEST_BUILD).
pub const BUILD: u32 = match option_env!("AETHER_TEST_BUILD") {
    Some(s) => parse_u32(s),
    None => RELEASE_BUILD,
};

const fn parse_u32(s: &str) -> u32 {
    let b = s.as_bytes();
    let mut n = 0u32;
    let mut i = 0;
    while i < b.len() {
        n = n * 10 + (b[i] - b'0') as u32;
        i += 1;
    }
    n
}

/// "Aether 1.0.0 (Genesis)"
pub fn full_name() -> String {
    format!("Aether {} ({})", VERSION, CODENAME)
}
