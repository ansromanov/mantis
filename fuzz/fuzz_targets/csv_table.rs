//! Fuzz target for CSV/TSV parsing and table formatting.
#![no_main]

use libfuzzer_sys::fuzz_target;
use mantis::csv_table::{format_table_lines, parse_delimited};

fuzz_target!(|data: &[u8]| {
    let Some((&sel, rest)) = data.split_first() else {
        return;
    };
    let delimiter = match sel % 4 {
        0 => ',',
        1 => '\t',
        2 => ';',
        _ => '"',
    };
    let text = String::from_utf8_lossy(rest);
    let rows = parse_delimited(&text, delimiter);
    let _ = format_table_lines(&rows);
});
