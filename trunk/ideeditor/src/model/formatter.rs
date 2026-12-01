#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StringMode {
    Quoted,
    Raw { hashes: usize },
}

#[derive(Debug, Clone, Copy, Default)]
struct LexState {
    block_comment_depth: usize,
    string_mode: Option<StringMode>,
}

impl LexState {
    fn is_multiline_context(self) -> bool {
        self.block_comment_depth > 0 || self.string_mode.is_some()
    }
}

/// Форматирует исходный код Rust без зависимости от GUI.
///
/// Алгоритм выставляет отступ в 4 пробела на уровень `{ ... }`, удаляет
/// хвостовые пробелы и игнорирует скобки внутри строк, символьных литералов,
/// сырых строк и вложенных блочных комментариев.
pub fn format_rust_code(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }

    let line_ending = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let mut state = LexState::default();
    let mut depth = 0usize;
    let mut formatted = Vec::new();

    for raw_line in input.split('\n') {
        let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line = raw_line.trim_end_matches(char::is_whitespace);

        if line.is_empty() {
            formatted.push(String::new());
            continue;
        }

        let starts_inside_multiline = state.is_multiline_context();
        let leading_closes = if starts_inside_multiline {
            0
        } else {
            count_leading_closing_braces(line)
        };
        let line_depth = depth.saturating_sub(leading_closes);

        if starts_inside_multiline {
            // Внутреннее оформление многострочной строки/комментария является частью данных:
            // сохраняем его, убирая только пробелы справа.
            formatted.push(line.to_string());
        } else {
            let content = line.trim_start_matches(char::is_whitespace);
            formatted.push(format!("{}{}", "    ".repeat(line_depth), content));
        }

        scan_line_for_braces(line, &mut state, &mut depth);
    }

    formatted.join(line_ending)
}

fn count_leading_closing_braces(line: &str) -> usize {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut count = 0usize;

    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() && bytes[i] == b'}' {
        count += 1;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
    }
    count
}

fn scan_line_for_braces(line: &str, state: &mut LexState, depth: &mut usize) {
    let bytes = line.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if state.block_comment_depth > 0 {
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                state.block_comment_depth += 1;
                i += 2;
            } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                state.block_comment_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if let Some(mode) = state.string_mode {
            match mode {
                StringMode::Quoted => {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b'"' {
                        state.string_mode = None;
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
                StringMode::Raw { hashes } => {
                    if bytes[i] == b'"' && raw_string_closes(bytes, i, hashes) {
                        state.string_mode = None;
                        i += 1 + hashes;
                    } else {
                        i += 1;
                    }
                }
            }
            continue;
        }

        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            state.block_comment_depth = 1;
            i += 2;
            continue;
        }
        if let Some((hashes, content_start)) = raw_string_opens(bytes, i) {
            state.string_mode = Some(StringMode::Raw { hashes });
            i = content_start;
            continue;
        }
        if bytes[i] == b'"' {
            state.string_mode = Some(StringMode::Quoted);
            i += 1;
            continue;
        }
        if bytes[i] == b'\''
            && let Some(end) = scan_char_literal(line, i)
        {
            i = end;
            continue;
        }

        match bytes[i] {
            b'{' => *depth = depth.saturating_add(1),
            b'}' => *depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
}

fn raw_string_opens(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    if bytes.get(start) != Some(&b'r') {
        return None;
    }

    let mut i = start + 1;
    let mut hashes = 0usize;
    while bytes.get(i) == Some(&b'#') {
        hashes += 1;
        i += 1;
    }
    if bytes.get(i) == Some(&b'"') {
        Some((hashes, i + 1))
    } else {
        None
    }
}

fn raw_string_closes(bytes: &[u8], quote_pos: usize, hashes: usize) -> bool {
    (0..hashes).all(|offset| bytes.get(quote_pos + 1 + offset) == Some(&b'#'))
}

fn scan_char_literal(text: &str, byte_idx: usize) -> Option<usize> {
    let rest = text.get(byte_idx + 1..)?;
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;

    if first == '\n' || first == '\r' || first == '\'' {
        return None;
    }

    if first == '\\' {
        for (offset, ch) in chars {
            if ch == '\n' || ch == '\r' || offset > 16 {
                return None;
            }
            if ch == '\'' {
                return Some(byte_idx + 1 + offset + 1);
            }
        }
        None
    } else {
        let (offset, next) = chars.next()?;
        (next == '\'').then_some(byte_idx + 1 + offset + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_nested_rust_blocks_and_trailing_spaces() {
        let source = "fn main() {   \nlet x = 1;    \nif x > 0 {\nprintln!(\"ok\");\n}\n}\n";
        let expected =
            "fn main() {\n    let x = 1;\n    if x > 0 {\n        println!(\"ok\");\n    }\n}\n";
        assert_eq!(format_rust_code(source), expected);
    }

    #[test]
    fn braces_inside_strings_and_comments_do_not_change_indent() {
        let source = "fn main() {\nlet a = \"}\"; // {\nlet b = r#\"{ raw }\"#;\n/* { nested /* } */ } */\nprintln!(\"done\");\n}\n";
        let expected = "fn main() {\n    let a = \"}\"; // {\n    let b = r#\"{ raw }\"#;\n    /* { nested /* } */ } */\n    println!(\"done\");\n}\n";
        assert_eq!(format_rust_code(source), expected);
    }

    #[test]
    fn preserves_internal_multiline_comment_indentation() {
        let source = "fn f() {\n/* comment\n  * aligned text {\n  */\nlet n = 1;\n}\n";
        let expected = "fn f() {\n    /* comment\n  * aligned text {\n  */\n    let n = 1;\n}\n";
        assert_eq!(format_rust_code(source), expected);
    }

    #[test]
    fn closing_brace_with_else_uses_parent_indent() {
        let source = "fn f() {\nif true {\nwork();\n} else {\nother();\n}\n}\n";
        let expected =
            "fn f() {\n    if true {\n        work();\n    } else {\n        other();\n    }\n}\n";
        assert_eq!(format_rust_code(source), expected);
    }

    #[test]
    fn keeps_crlf_line_endings() {
        let source = "fn f() {\r\nlet x = '{';  \r\n}\r\n";
        let formatted = format_rust_code(source);
        assert_eq!(formatted, "fn f() {\r\n    let x = '{';\r\n}\r\n");
        assert!(!formatted.replace("\r\n", "").contains('\n'));
    }
}
