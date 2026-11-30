//! Picker: in file.

use crate::list_picker::ListPicker;

/// A single match occurrence within a file for in-file search.
#[derive(Clone, Debug)]
pub struct InFileMatch {
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

/// State for in-file search (/ while content panel is focused).
pub struct InFileSearch {
    pub query: String,
    pub matches: Vec<InFileMatch>,
    pub current: usize,
    /// Interpret the query as a regular expression (Ctrl+R).
    pub regex: bool,
    /// Match case-sensitively instead of the default insensitive (Ctrl+A).
    pub case_sensitive: bool,
    /// Match whole words only (Ctrl+W).
    pub whole_word: bool,
}

impl Default for InFileSearch {
    fn default() -> Self {
        Self::new()
    }
}

impl InFileSearch {
    pub fn new() -> Self {
        InFileSearch {
            query: String::new(),
            matches: Vec::new(),
            current: 0,
            regex: false,
            case_sensitive: false,
            whole_word: false,
        }
    }

    pub fn push(&mut self, c: char) {
        self.query.push(c);
    }

    pub fn pop(&mut self) {
        self.query.pop();
    }

    /// Re-computes matches by calling `get_line(i)` for each 0-based line index
    /// up to `line_count`. The caller provides the line provider (which may read
    /// from a virtual file or from an in-memory vec); borrowed lines work, so a
    /// refresh never needs a copy of the file.
    pub fn refresh<S: AsRef<str>>(
        &mut self,
        line_count: usize,
        get_line: impl Fn(usize) -> Option<S>,
    ) {
        self.matches.clear();
        self.current = 0;
        if self.query.is_empty() {
            return;
        }

        if self.regex || self.whole_word {
            let Some(re) = crate::search::build_search_regex(
                &self.query,
                self.regex,
                self.whole_word,
                self.case_sensitive,
            ) else {
                return;
            };
            for i in 0..line_count {
                let Some(line) = get_line(i) else { continue };
                let line = line.as_ref();
                let mut cols = CharColumns::new(line);
                for mat in re.find_iter(line) {
                    // A pattern like `x*` matches the empty string at every
                    // position; zero-length matches are useless as highlights.
                    if mat.start() == mat.end() {
                        continue;
                    }
                    let col = cols.at(mat.start());
                    let len = line[mat.start()..mat.end()].chars().count();
                    self.matches.push(InFileMatch { line: i, col, len });
                }
            }
            return;
        }

        let query = if self.case_sensitive {
            self.query.clone()
        } else {
            self.query.to_lowercase()
        };
        let query_chars = query.chars().count();
        if query_chars == 0 {
            return;
        }
        for i in 0..line_count {
            let Some(line) = get_line(i) else { continue };
            let line = line.as_ref();
            if self.case_sensitive {
                push_exact_matches(&mut self.matches, i, line, &query, query_chars);
            } else if query.is_ascii() && line.is_ascii() {
                push_ascii_caseless_matches(&mut self.matches, i, line, &query);
            } else {
                push_lowercased_matches(&mut self.matches, i, line, &query);
            }
        }
    }
}

/// Converts increasing byte offsets of one line into character columns
/// without rescanning the line from the start for every match.
struct CharColumns<'a> {
    line: &'a str,
    byte: usize,
    col: usize,
}

impl<'a> CharColumns<'a> {
    fn new(line: &'a str) -> Self {
        Self {
            line,
            byte: 0,
            col: 0,
        }
    }

    /// Character column of byte offset `byte`; offsets must not decrease.
    fn at(&mut self, byte: usize) -> usize {
        if self.line.is_ascii() {
            return byte;
        }
        self.col += self.line[self.byte..byte].chars().count();
        self.byte = byte;
        self.col
    }
}

/// Every (overlapping) occurrence of `query` in `line`, case-sensitively.
fn push_exact_matches(
    out: &mut Vec<InFileMatch>,
    line_idx: usize,
    line: &str,
    query: &str,
    query_chars: usize,
) {
    let mut cols = CharColumns::new(line);
    let mut from = 0;
    while let Some(offset) = line[from..].find(query) {
        let at = from + offset;
        out.push(InFileMatch {
            line: line_idx,
            col: cols.at(at),
            len: query_chars,
        });
        // Step one character so overlapping matches are found too.
        from = at + line[at..].chars().next().map_or(1, char::len_utf8);
    }
}

/// ASCII-only line and query: compare bytes ignoring case, no allocation.
fn push_ascii_caseless_matches(
    out: &mut Vec<InFileMatch>,
    line_idx: usize,
    line: &str,
    query: &str,
) {
    let needle = query.as_bytes();
    for (col, window) in line.as_bytes().windows(needle.len()).enumerate() {
        if window.eq_ignore_ascii_case(needle) {
            out.push(InFileMatch {
                line: line_idx,
                col,
                len: needle.len(),
            });
        }
    }
}

/// Non-ASCII text, case-insensitive: compare lowercased characters.
fn push_lowercased_matches(out: &mut Vec<InFileMatch>, line_idx: usize, line: &str, query: &str) {
    let query: Vec<char> = query.chars().collect();
    let target: Vec<char> = line.to_lowercase().chars().collect();
    if target.len() < query.len() {
        return;
    }
    for start in 0..=target.len() - query.len() {
        if target[start..start + query.len()] == query[..] {
            out.push(InFileMatch {
                line: line_idx,
                col: start,
                len: query.len(),
            });
        }
    }
}

impl ListPicker for InFileSearch {
    fn query_push(&mut self, c: char) {
        self.push(c);
    }
    fn query_pop(&mut self) {
        self.pop();
    }
    fn query_is_empty(&self) -> bool {
        self.query.is_empty()
    }
    fn results_len(&self) -> usize {
        self.matches.len()
    }
    fn selected(&self) -> usize {
        self.current
    }
    fn set_selected(&mut self, i: usize) {
        self.current = i;
    }
}
