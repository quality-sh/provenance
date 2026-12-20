use super::super::git::RevisionFile;
use camino::Utf8PathBuf;
use provenance_scanner::Language;
use std::collections::BTreeMap;

pub(super) fn site_spans(
    files: &[RevisionFile],
    scans: &[provenance_scanner::FileScan],
) -> BTreeMap<(Utf8PathBuf, usize), usize> {
    let contents = files
        .iter()
        .map(|file| {
            (
                file.path.as_path(),
                file.content.lines().collect::<Vec<_>>(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut extents = BTreeMap::new();
    for scan in scans {
        let lines = &contents[scan.file_path.as_path()];
        for site in &scan.annotations {
            let end = symbol_end(
                lines,
                site.line,
                site.function_name.as_deref(),
                scan.language,
            );
            extents.insert((site.file_path.clone(), site.line), end);
        }
        for site in &scan.bindings {
            let end = symbol_end(lines, site.line, site.item_name.as_deref(), scan.language);
            extents.insert((site.file_path.clone(), site.line), end);
        }
    }
    extents
}

fn symbol_end(lines: &[&str], marker_line: usize, symbol: Option<&str>, language: Language) -> usize {
    let Some(symbol) = symbol else {
        return marker_line;
    };
    let marker_index = marker_line.saturating_sub(1);
    let declaration = lines
        .iter()
        .enumerate()
        .skip(marker_index)
        .take(8)
        .find(|(_, line)| line.contains(symbol))
        .map(|(index, _)| index);
    let Some(declaration) = declaration else {
        return marker_line;
    };
    if language == Language::Python {
        return python_symbol_end(lines, marker_line, declaration);
    }
    brace_symbol_end(lines, marker_line, declaration, language)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LexState {
    Code,
    BlockComment { depth: usize },
    DoubleQuote,
    SingleQuote,
    Backtick,
    RustRawString { hashes: usize },
}

fn step_non_code_state(
    chars: &[char],
    i: &mut usize,
    state: &mut LexState,
    language: Language,
    opened: &mut bool,
    depth: &mut usize,
    template_brace_depths: &mut Vec<usize>,
) {
    match *state {
        LexState::BlockComment {
            depth: comment_depth,
        } => {
            let c = chars[*i];
            let next = chars.get(*i + 1).copied();
            if language == Language::Rust && c == '/' && next == Some('*') {
                *state = LexState::BlockComment {
                    depth: comment_depth + 1,
                };
                *i += 2;
            } else if c == '*' && next == Some('/') {
                *state = if comment_depth <= 1 {
                    LexState::Code
                } else {
                    LexState::BlockComment {
                        depth: comment_depth - 1,
                    }
                };
                *i += 2;
            } else {
                *i += 1;
            }
        }
        LexState::DoubleQuote => {
            if chars[*i] == '\\' {
                *i += 2;
            } else if chars[*i] == '"' {
                *state = LexState::Code;
                *i += 1;
            } else {
                *i += 1;
            }
        }
        LexState::SingleQuote => {
            if chars[*i] == '\\' {
                *i += 2;
            } else if chars[*i] == '\'' {
                *state = LexState::Code;
                *i += 1;
            } else {
                *i += 1;
            }
        }
        LexState::Backtick => {
            let js_or_ts = matches!(language, Language::JavaScript | Language::TypeScript);
            if js_or_ts && chars[*i] == '\\' {
                *i += 2;
            } else if js_or_ts && chars[*i] == '$' && chars.get(*i + 1) == Some(&'{') {
                template_brace_depths.push(*depth);
                *opened = true;
                *depth += 1;
                *state = LexState::Code;
                *i += 2;
            } else if chars[*i] == '`' {
                *state = LexState::Code;
                *i += 1;
            } else {
                *i += 1;
            }
        }
        LexState::RustRawString { hashes } => {
            if chars[*i] == '"'
                && chars
                    .get(*i + 1..*i + 1 + hashes)
                    .is_some_and(|tail| tail.iter().all(|ch| *ch == '#'))
            {
                *state = LexState::Code;
                *i += 1 + hashes;
            } else {
                *i += 1;
            }
        }
        LexState::Code => {}
    }
}

struct BraceTracker {
    depth: usize,
    opened: bool,
    state: LexState,
    template_brace_depths: Vec<usize>,
}

fn step_code_state(
    chars: &[char],
    i: &mut usize,
    prev_was_ident: &mut bool,
    last_code_non_ws: &mut Option<char>,
    language: Language,
    tracker: &mut BraceTracker,
) -> bool {
    let c = chars[*i];
    let next = chars.get(*i + 1).copied();
    if c == '/' && next == Some('/') {
        return true;
    }
    if c == '/' && next == Some('*') {
        tracker.state = LexState::BlockComment { depth: 1 };
        *prev_was_ident = false;
        *i += 2;
        return false;
    }
    if language == Language::Rust && !*prev_was_ident {
        if let Some((consumed, hashes)) = rust_raw_string_prefix(&chars[*i..]) {
            tracker.state = LexState::RustRawString { hashes };
            *prev_was_ident = false;
            *i += consumed;
            return false;
        }
    }
    if c == '"' {
        tracker.state = LexState::DoubleQuote;
        *prev_was_ident = false;
        *i += 1;
        return false;
    }
    if c == '\'' {
        if matches!(language, Language::JavaScript | Language::TypeScript) {
            tracker.state = LexState::SingleQuote;
            *prev_was_ident = false;
            *i += 1;
            return false;
        }
        *prev_was_ident = false;
        *i += char_literal_len(&chars[*i..]).unwrap_or(1);
        return false;
    }
    if c == '`' && matches!(language, Language::JavaScript | Language::TypeScript | Language::Go) {
        tracker.state = LexState::Backtick;
        *prev_was_ident = false;
        *i += 1;
        return false;
    }
    match c {
        '{' => {
            tracker.opened = true;
            tracker.depth += 1;
            *last_code_non_ws = Some('{');
        }
        '}' => {
            if tracker.opened {
                tracker.depth = tracker.depth.saturating_sub(1);
                if tracker.template_brace_depths.last() == Some(&tracker.depth) {
                    tracker.template_brace_depths.pop();
                    tracker.state = LexState::Backtick;
                }
            }
            *last_code_non_ws = Some('}');
        }
        other if !other.is_whitespace() => *last_code_non_ws = Some(other),
        _ => {}
    }
    *prev_was_ident = c.is_ascii_alphanumeric() || c == '_';
    *i += 1;
    false
}

fn brace_symbol_end(
    lines: &[&str],
    marker_line: usize,
    declaration: usize,
    language: Language,
) -> usize {
    let mut tracker = BraceTracker {
        depth: 0,
        opened: false,
        state: LexState::Code,
        template_brace_depths: Vec::new(),
    };

    for (index, line) in lines.iter().enumerate().skip(declaration) {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        let mut prev_was_ident = false;
        let mut last_code_non_ws = None;

        while i < chars.len() {
            if matches!(tracker.state, LexState::Code) {
                if step_code_state(
                    &chars,
                    &mut i,
                    &mut prev_was_ident,
                    &mut last_code_non_ws,
                    language,
                    &mut tracker,
                ) {
                    break;
                }
            } else {
                step_non_code_state(
                    &chars,
                    &mut i,
                    &mut tracker.state,
                    language,
                    &mut tracker.opened,
                    &mut tracker.depth,
                    &mut tracker.template_brace_depths,
                );
            }
        }

        if (tracker.opened && tracker.depth == 0)
            || (!tracker.opened && last_code_non_ws == Some(';'))
        {
            return index + 1;
        }
    }
    marker_line.max(declaration + 1)
}

fn rust_raw_string_prefix(slice: &[char]) -> Option<(usize, usize)> {
    let r_index = match slice {
        ['r', ..] => 0,
        ['b' | 'c', 'r', ..] => 1,
        _ => return None,
    };
    let mut index = r_index + 1;
    let mut hashes = 0usize;
    while slice.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }
    if slice.get(index) == Some(&'"') {
        Some((index + 1, hashes))
    } else {
        None
    }
}

fn char_literal_len(slice: &[char]) -> Option<usize> {
    if slice.first() != Some(&'\'') {
        return None;
    }
    match slice.get(1) {
        Some('\\') => {
            let mut index = 3;
            let limit = slice.len().min(14);
            while index < limit {
                if slice[index] == '\'' {
                    return Some(index + 1);
                }
                index += 1;
            }
            None
        }
        Some(ch) if *ch != '\'' && slice.get(2) == Some(&'\'') => Some(3),
        _ => None,
    }
}

fn python_symbol_end(lines: &[&str], marker_line: usize, declaration: usize) -> usize {
    let indentation = lines[declaration]
        .chars()
        .take_while(|character| character.is_whitespace())
        .count();
    let mut end = declaration + 1;
    for (index, line) in lines.iter().enumerate().skip(declaration + 1) {
        if line.trim().is_empty() {
            continue;
        }
        let current = line
            .chars()
            .take_while(|character| character.is_whitespace())
            .count();
        if current <= indentation {
            break;
        }
        end = index + 1;
    }
    marker_line.max(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brace_span_ignores_braces_in_strings_chars_raw_strings_and_comments() {
        let lines = [
            "#[rule(\"rule_brace\")]",
            "pub fn parse<'a>(input: &'a str) -> u32 {",
            "    let a = \"}\";",
            "    let b = '}';",
            "    let c = r#\"}\"#;",
            "    // }",
            "    /* } /* } */ */",
            "    let _ = (input, a, b, c);",
            "    42",
            "}",
        ];
        assert_eq!(brace_symbol_end(&lines, 1, 1, Language::Rust), 10);
    }

    #[test]
    fn brace_span_handles_js_single_quotes_and_templates() {
        let lines = [
            "// provenance: rule_js",
            "function parse() {",
            "  const a = '}';",
            "  const b = `}` + `${\"}\"}`;",
            "  return 1;",
            "}",
        ];
        assert_eq!(brace_symbol_end(&lines, 1, 1, Language::JavaScript), 6);
    }
}
