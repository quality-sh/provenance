#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CallTarget {
    Standalone,
    AllowQualified,
}

/// Finds a call outside strings and comments in one source line.
pub fn call_arguments<'a>(
    line: &'a str,
    starts_in_block_comment: bool,
    function: &str,
    target: CallTarget,
) -> Option<&'a str> {
    let marker = format!("{function}(");
    scan_line(line, starts_in_block_comment, Some((&marker, target)))
        .0
        .map(|start| &line[start + marker.len()..])
}

/// Carries C-style block-comment state between source lines.
pub fn block_comment_state(line: &str, starts_in_block_comment: bool) -> bool {
    scan_line(line, starts_in_block_comment, None).1
}

#[derive(Clone, Copy)]
pub enum MultilineStyle {
    Backtick,
    TripleBoth,
    TripleDouble,
}

pub fn unclosed_multiline_delimiter(line: &str, style: MultilineStyle) -> Option<(String, usize)> {
    let delimiters = match style {
        MultilineStyle::Backtick => &["`"][..],
        MultilineStyle::TripleBoth => &["'''", "\"\"\""][..],
        MultilineStyle::TripleDouble => &["\"\"\""][..],
    };
    delimiters
        .iter()
        .filter_map(|delimiter| {
            unpaired_delimiter_start(line, delimiter, matches!(style, MultilineStyle::TripleBoth))
                .map(|start| ((*delimiter).to_string(), start))
        })
        .min_by_key(|(_, start)| *start)
}

pub fn code_outside_multiline_string<'a>(
    line: &'a str,
    style: MultilineStyle,
    active_delimiter: &mut Option<String>,
    starts_in_block_comment: bool,
) -> Option<&'a str> {
    let mut code = line;
    if let Some(delimiter) = active_delimiter.as_deref() {
        let closing = code.find(delimiter)? + delimiter.len();
        code = &code[closing..];
        *active_delimiter = None;
    }
    if starts_in_block_comment {
        return Some(code);
    }
    if let Some((delimiter, opening)) = unclosed_multiline_delimiter(code, style) {
        *active_delimiter = Some(delimiter);
        code = &code[..opening];
    }
    Some(code)
}

/// Everything between a delimiter pair is string content: quotes, comment
/// openers, and hash marks inside it must not derail the scan for the
/// closing delimiter (a Go `` `"` `` literal is closed, not an open quote).
fn unpaired_delimiter_start(
    line: &str,
    delimiter: &str,
    hash_starts_comment: bool,
) -> Option<usize> {
    let bytes = line.as_bytes();
    let marker = delimiter.as_bytes();
    let mut positions = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    let mut idx = 0;
    while idx < bytes.len() {
        if positions.len() % 2 == 1 {
            if bytes[idx..].starts_with(marker) {
                positions.push(idx);
                idx += marker.len();
            } else {
                idx += 1;
            }
            continue;
        }
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if bytes[idx] == b'\\' {
                escaped = true;
            } else if bytes[idx] == active_quote {
                quote = None;
            }
            idx += 1;
            continue;
        }
        if bytes[idx..].starts_with(b"//") {
            break;
        }
        if bytes[idx..].starts_with(b"/*") {
            let Some(end) = line[idx + 2..].find("*/") else {
                break;
            };
            idx = idx + 2 + end + 2;
            continue;
        }
        if hash_starts_comment && bytes[idx] == b'#' {
            break;
        }
        if bytes[idx..].starts_with(marker) {
            positions.push(idx);
            idx += marker.len();
            continue;
        }
        if matches!(bytes[idx], b'\'' | b'"') {
            quote = Some(bytes[idx]);
        }
        idx += 1;
    }
    (positions.len() % 2 == 1).then(|| positions[positions.len() - 1])
}

fn scan_line(
    line: &str,
    mut in_block_comment: bool,
    marker: Option<(&str, CallTarget)>,
) -> (Option<usize>, bool) {
    let bytes = line.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let mut idx = 0;
    while idx < bytes.len() {
        if in_block_comment {
            if bytes[idx..].starts_with(b"*/") {
                in_block_comment = false;
                idx += 2;
            } else {
                idx += 1;
            }
            continue;
        }
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if bytes[idx] == b'\\' {
                escaped = true;
            } else if bytes[idx] == active_quote {
                quote = None;
            }
            idx += 1;
            continue;
        }
        if bytes[idx..].starts_with(b"//") {
            break;
        }
        if bytes[idx..].starts_with(b"/*") {
            in_block_comment = true;
            idx += 2;
            continue;
        }
        if matches!(bytes[idx], b'\'' | b'"' | b'`') {
            quote = Some(bytes[idx]);
            idx += 1;
            continue;
        }
        if let Some((marker, target)) =
            marker.filter(|(marker, _)| bytes[idx..].starts_with(marker.as_bytes()))
        {
            let prev_char = line[..idx].chars().next_back();
            let at_ident_boundary =
                !prev_char.is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$');
            let is_member_access =
                target == CallTarget::Standalone && line[..idx].trim_end().ends_with('.');
            if at_ident_boundary && !is_member_access {
                return (Some(idx), in_block_comment);
            }
            idx += marker.len();
            continue;
        }
        idx += 1;
    }
    (None, in_block_comment)
}
