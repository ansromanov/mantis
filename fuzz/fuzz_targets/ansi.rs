//! Fuzz target for the ANSI parsing and terminal-sanitizing functions.
#![no_main]

use libfuzzer_sys::fuzz_target;
use mantis::ansi::{
    contains_terminal_controls, parse_ansi_line, sanitize_terminal_text,
    sanitize_terminal_text_cow,
};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = parse_ansi_line(&text);
    let _ = contains_terminal_controls(&text);
    let _ = sanitize_terminal_text_cow(&text);
    let clean = sanitize_terminal_text(&text);
    // Sanitized output must never contain an escape character again.
    assert!(!clean.contains('\x1b'));
});
