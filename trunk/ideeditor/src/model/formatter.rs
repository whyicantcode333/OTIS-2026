use super::lexer::try_scan_char_literal;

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
        let starts_inside_multiline = state.is_multiline_context();
        let leading_closes = if starts_inside_multiline {
            0
        } else {
            count_leading_closing_braces(raw_line)
        };
        let line_depth = depth.saturating_sub(leading_closes);
        scan_line_for_braces(raw_line, &mut state, &mut depth);

        // Если строковый литерал не закрыт к концу строки, хвостовые пробелы — его данные.
        let line = if state.string_mode.is_some() {
            raw_line
        } else {
            raw_line.trim_end_matches([' ', '\t'])
        };
        if starts_inside_multiline || line.is_empty() {
            formatted.push(line.to_string());
        } else {
            let content = line.trim_start_matches([' ', '\t']);
            formatted.push(format!("{}{}", "    ".repeat(line_depth), content));
        }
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
            i = step_block_comment(bytes, i, &mut state.block_comment_depth);
            continue;
        }

        if state.string_mode.is_some() {
            i = step_string_mode(bytes, i, &mut state.string_mode);
            continue;
        }

        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        if let Some(next_i) = try_enter_comment_or_literal(line, i, state) {
            i = next_i;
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

fn step_block_comment(bytes: &[u8], i: usize, depth: &mut usize) -> usize {
    if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
        *depth += 1;
        i + 2
    } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
        *depth -= 1;
        i + 2
    } else {
        i + 1
    }
}

fn step_string_mode(bytes: &[u8], i: usize, string_mode: &mut Option<StringMode>) -> usize {
    match *string_mode {
        Some(StringMode::Quoted) => {
            if bytes[i] == b'\\' {
                (i + 2).min(bytes.len())
            } else if bytes[i] == b'"' {
                *string_mode = None;
                i + 1
            } else {
                i + 1
            }
        }
        Some(StringMode::Raw { hashes }) => {
            if bytes[i] == b'"' && raw_string_closes(bytes, i, hashes) {
                *string_mode = None;
                i + 1 + hashes
            } else {
                i + 1
            }
        }
        None => i + 1,
    }
}

fn try_enter_comment_or_literal(line: &str, i: usize, state: &mut LexState) -> Option<usize> {
    let bytes = line.as_bytes();
    if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
        state.block_comment_depth = 1;
        return Some(i + 2);
    }
    if let Some((hashes, content_start)) = raw_string_opens(bytes, i) {
        state.string_mode = Some(StringMode::Raw { hashes });
        return Some(content_start);
    }
    if bytes[i] == b'"' {
        state.string_mode = Some(StringMode::Quoted);
        return Some(i + 1);
    }
    if bytes[i] == b'\'' {
        return try_scan_char_literal(line, i);
    }
    None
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

/// Бережно нормализует код Python (отступы несут синтаксический смысл):
/// разворачивает ведущие табуляции до следующей колонки, кратной восьми,
/// схлопывает лишние пустые строки по PEP 8,
/// очищает хвостовые пробелы вне многострочных литералов `"""..."""` / `'''...'''`
/// и полностью сохраняет содержимое многострочных строк нетронутым.
pub fn format_python_code(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let line_ending = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = input.ends_with('\n');
    let raw_lines: Vec<&str> = input.split('\n').collect();
    let slice_len = if trailing_newline && raw_lines.last().copied() == Some("") {
        raw_lines.len().saturating_sub(1)
    } else {
        raw_lines.len()
    };

    let mut lines: Vec<String> = Vec::with_capacity(slice_len);
    let mut quote = None;
    let mut consecutive_blank = 0usize;

    for &raw in &raw_lines[..slice_len] {
        let raw_line = raw.strip_suffix('\r').unwrap_or(raw);
        let starts_inside_string = quote.is_some();
        update_python_quote_state(raw_line, &mut quote);
        let trimmed_end = if quote.is_some() {
            raw_line
        } else {
            raw_line.trim_end_matches([' ', '\t'])
        };
        if starts_inside_string {
            lines.push(trimmed_end.to_string());
            consecutive_blank = 0;
            continue;
        }
        if trimmed_end.is_empty() {
            consecutive_blank += 1;
            if consecutive_blank <= 2 {
                lines.push(String::new());
            }
            continue;
        }
        consecutive_blank = 0;

        let mut normalized = String::new();
        let mut body_idx = 0usize;
        for (idx, ch) in trimmed_end.char_indices() {
            match ch {
                ' ' => {
                    normalized.push(' ');
                    body_idx = idx + 1;
                }
                '\t' => {
                    let width = 8 - normalized.len() % 8;
                    normalized.extend(std::iter::repeat_n(' ', width));
                    body_idx = idx + 1;
                }
                _ => break,
            }
        }
        normalized.push_str(&trimmed_end[body_idx..]);
        lines.push(normalized);
    }

    let mut out = lines.join(line_ending);
    if trailing_newline {
        out.push_str(line_ending);
    }
    out
}

#[derive(Clone, Copy)]
struct PythonQuote {
    delimiter: u8,
    triple: bool,
}

fn update_python_quote_state(line: &str, quote: &mut Option<PythonQuote>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if let Some(open) = *quote {
            if byte == b'\\' {
                if i + 1 == bytes.len() {
                    return; // Обратная косая черта продолжает литерал на следующей строке.
                }
                i += 2;
                continue;
            }
            if byte == open.delimiter && (!open.triple || bytes[i..].starts_with(&[byte; 3])) {
                *quote = None;
                i += if open.triple { 3 } else { 1 };
                continue;
            }
        } else if byte == b'#' {
            break;
        } else if matches!(byte, b'"' | b'\'') {
            let triple = bytes[i..].starts_with(&[byte; 3]);
            *quote = Some(PythonQuote {
                delimiter: byte,
                triple,
            });
            i += if triple { 3 } else { 1 };
            continue;
        }
        i += 1;
    }
    if quote.is_some_and(|open| !open.triple) {
        *quote = None;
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
    fn escaped_apostrophe_does_not_expose_brace_inside_next_char_literal() {
        let literals = r"let chars = ['\'','{'];";
        let input = format!("fn f() {{\n{literals}\nwork();\n}}\n");
        let expected = format!("fn f() {{\n    {literals}\n    work();\n}}\n");
        assert_eq!(format_rust_code(&input), expected);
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
    fn python_preserves_tabs_inside_a_backslash_continued_string() {
        let input = "if True:  \n\tvalue = \"left\\\n\tright\"  \n\tprint(value)  \n";
        let expected = "if True:\n        value = \"left\\\n\tright\"\n        print(value)\n";
        assert_eq!(format_python_code(input), expected);
    }

    #[test]
    fn preserves_trailing_spaces_inside_multiline_strings() {
        for (opening, closing) in [("r#\"", "\"#"), ("\"", "\"")] {
            let input = format!(
                "fn main() {{\nlet text = {opening}first  \n  \nsecond\t \nlast{closing};  \n}}\n"
            );
            let expected = format!(
                "fn main() {{\n    let text = {opening}first  \n  \nsecond\t \nlast{closing};\n}}\n"
            );
            assert_eq!(format_rust_code(&input), expected);
        }
    }

    #[test]
    fn keeps_crlf_line_endings() {
        let source = "fn f() {\r\nlet x = '{';  \r\n}\r\n";
        let formatted = format_rust_code(source);
        assert_eq!(formatted, "fn f() {\r\n    let x = '{';\r\n}\r\n");
        assert!(!formatted.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn python_tabs_reach_the_next_eight_column_stop() {
        let input = "if True:\n\t if True:\n\t \tpass\n\t pass\n";
        let expected = "if True:\n         if True:\n                pass\n         pass\n";
        assert_eq!(format_python_code(input), expected);
    }

    #[test]
    fn formats_python_tabs_trailing_spaces_and_preserves_docstrings() {
        let source = "class Solver:   \n\tdef run(self):  \n\t\t\"\"\"Doc\n\tkeep_raw_tab\n\t\t\"\"\"   \n\t\treturn 42   \n\n\n\ndef helper():\n\tpass  \n";
        let formatted = format_python_code(source);
        assert!(formatted.starts_with("class Solver:\n        def run(self):\n"));
        assert!(formatted.contains("\tkeep_raw_tab\n"));
        assert!(
            formatted.contains("\n                return 42\n\n\ndef helper():\n        pass\n")
        );
    }
}
