/// Категории синтаксических токенов (каждой соответствует символ в буфере стилей FLTK).
/// Модуль не зависит от GUI-библиотеки FLTK (чистая Domain-логика).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenCategory {
    /// 'A' — Базовый текст, идентификаторы и операторы
    Plain = 0,
    /// 'B' — Ключевые слова языка (управляющие конструкции, декларации)
    Keyword = 1,
    /// 'C' — Типы данных, макросы, времена жизни и атрибуты #[...]
    TypeOrMacro = 2,
    /// 'D' — Строковые и символьные константы
    StringLiteral = 3,
    /// 'E' — Числовые константы (целые, дробные, hex/bin)
    NumberLiteral = 4,
    /// 'F' — Однострочные (//) и многострочные (/* ... */) комментарии
    Comment = 5,
}

impl TokenCategory {
    /// Все категории в порядке следования в таблице стилей FLTK ('A'..'F').
    pub const ALL: [TokenCategory; 6] = [
        TokenCategory::Plain,
        TokenCategory::Keyword,
        TokenCategory::TypeOrMacro,
        TokenCategory::StringLiteral,
        TokenCategory::NumberLiteral,
        TokenCategory::Comment,
    ];

    /// Символ стиля для буфера `HighlightBuf` ('A' + индекс в таблице).
    #[inline]
    pub fn style_byte(self) -> u8 {
        b'A' + (self as u8)
    }

    /// Название категории на русском языке для окна настройки стилей.
    pub fn display_name(self) -> &'static str {
        match self {
            TokenCategory::Plain => "Базовый текст и операторы",
            TokenCategory::Keyword => "Ключевые слова (fn, let, if...)",
            TokenCategory::TypeOrMacro => "Типы, макросы и атрибуты",
            TokenCategory::StringLiteral => "Строковые и символьные литералы",
            TokenCategory::NumberLiteral => "Числовые константы",
            TokenCategory::Comment => "Комментарии (// и /* ... */)",
        }
    }
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while",
];

const RUST_BUILTIN_TYPES: &[&str] = &[
    "Self", "String", "Vec", "Option", "Result", "Some", "None", "Ok", "Err", "Box", "Rc", "Arc",
    "RefCell", "HashMap", "HashSet", "Path", "PathBuf", "bool", "char", "f32", "f64", "i8", "i16",
    "i32", "i64", "i128", "isize", "str", "u8", "u16", "u32", "u64", "u128", "usize",
];

/// Выполняет лексический анализ исходного текста Rust и формирует строку стилей `HighlightBuf`.
/// Длина возвращаемой строки в байтах строго равна `text.len()` (включая многобайтовую кириллицу UTF-8).
pub fn highlight_rust_to_style_string(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = vec![TokenCategory::Plain.style_byte(); len];

    let mut i = 0;
    while i < len {
        if let Some((end, category)) = scan_next_rust_token(text, i) {
            out[i..end].fill(category.style_byte());
            i = end;
        } else {
            i += 1;
        }
    }

    // Все байты `out` гарантированно лежат в ASCII-диапазоне b'A'..=b'F'
    String::from_utf8(out).unwrap_or_default()
}

fn scan_next_rust_token(text: &str, i: usize) -> Option<(usize, TokenCategory)> {
    let bytes = text.as_bytes();
    let b = bytes[i];

    if b == b'/' {
        return scan_comment_token(bytes, i).map(|end| (end, TokenCategory::Comment));
    }
    if b == b'#' {
        return scan_attribute_token(bytes, i).map(|end| (end, TokenCategory::TypeOrMacro));
    }
    if b == b'r'
        && let Some(end) = scan_raw_string_token(bytes, i)
    {
        return Some((end, TokenCategory::StringLiteral));
    }
    if b == b'"' {
        return Some((
            scan_quoted_string_token(bytes, i),
            TokenCategory::StringLiteral,
        ));
    }
    if b == b'\'' {
        return scan_char_or_lifetime_token(text, i);
    }
    if b.is_ascii_digit() {
        return Some((scan_number_token(bytes, i), TokenCategory::NumberLiteral));
    }
    if is_ident_start(b) {
        return Some(scan_ident_or_macro_token(text, i));
    }
    None
}

fn scan_comment_token(bytes: &[u8], start: usize) -> Option<usize> {
    let next = *bytes.get(start + 1)?;
    if next == b'/' {
        let mut i = start + 2;
        while i < bytes.len() && bytes[i] != b'\n' {
            i += 1;
        }
        return Some(i);
    }
    if next == b'*' {
        return Some(scan_nested_block_comment(bytes, start + 2));
    }
    None
}

fn scan_nested_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    let mut depth = 1usize;
    while i < len && depth > 0 {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn scan_attribute_token(bytes: &[u8], start: usize) -> Option<usize> {
    let is_attr = bytes.get(start + 1) == Some(&b'[')
        || (bytes.get(start + 1) == Some(&b'!') && bytes.get(start + 2) == Some(&b'['));
    if !is_attr {
        return None;
    }

    let mut i = start;
    let mut bracket_depth = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            bracket_depth += 1;
        } else if bytes[i] == b']' {
            bracket_depth = bracket_depth.saturating_sub(1);
            if bracket_depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    Some(i)
}

fn scan_raw_string_token(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    let next = *bytes.get(start + 1)?;
    if next != b'"' && next != b'#' {
        return None;
    }

    let mut hashes = 0usize;
    let mut cursor = start + 1;
    while cursor < len && bytes[cursor] == b'#' {
        hashes += 1;
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'"') {
        return None;
    }

    let mut i = cursor + 1;
    while i < len {
        if bytes[i] == b'"'
            && let Some(end) = match_closing_hashes(bytes, i + 1, hashes)
        {
            return Some(end);
        }
        i += 1;
    }
    Some(len)
}

fn match_closing_hashes(bytes: &[u8], mut k: usize, hashes: usize) -> Option<usize> {
    let mut close_hashes = 0usize;
    while k < bytes.len() && bytes[k] == b'#' && close_hashes < hashes {
        close_hashes += 1;
        k += 1;
    }
    (close_hashes == hashes).then_some(k)
}

fn scan_quoted_string_token(bytes: &[u8], start: usize) -> usize {
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' {
            i = (i + 2).min(len);
        } else if bytes[i] == b'"' {
            return i + 1;
        } else {
            i += 1;
        }
    }
    len
}

fn scan_char_or_lifetime_token(text: &str, start: usize) -> Option<(usize, TokenCategory)> {
    if let Some(end_char_lit) = try_scan_char_literal(text, start) {
        return Some((end_char_lit, TokenCategory::StringLiteral));
    }
    let bytes = text.as_bytes();
    if bytes.get(start + 1).copied().is_some_and(is_ident_start) {
        let mut i = start + 2;
        while i < bytes.len() && is_ident_continue(bytes[i]) {
            i += 1;
        }
        return Some((i, TokenCategory::TypeOrMacro));
    }
    None
}

fn scan_number_token(bytes: &[u8], start: usize) -> usize {
    let len = bytes.len();
    let mut i = start + 1;
    if bytes[start] == b'0' && matches!(bytes.get(i), Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O'))
    {
        i += 1;
        while i < len && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
            i += 1;
        }
    } else {
        i = scan_decimal_and_exponent(bytes, i);
    }

    while i < len && is_ident_continue(bytes[i]) {
        i += 1;
    }
    i
}

fn scan_decimal_and_exponent(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
        i += 1;
    }
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
            i += 1;
        }
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i = scan_float_exponent(bytes, i);
    }
    i
}

fn scan_float_exponent(bytes: &[u8], exp_pos: usize) -> usize {
    let mut cursor = exp_pos + 1;
    if matches!(bytes.get(cursor), Some(b'+' | b'-')) {
        cursor += 1;
    }
    while bytes.get(cursor) == Some(&b'_') {
        cursor += 1;
    }
    if !bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
        return exp_pos;
    }
    cursor += 1;
    while bytes
        .get(cursor)
        .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'_')
    {
        cursor += 1;
    }
    cursor
}

fn scan_ident_or_macro_token(text: &str, start: usize) -> (usize, TokenCategory) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    while i < len && is_ident_continue(bytes[i]) {
        i += 1;
    }
    let word = &text[start..i];

    if bytes.get(i) == Some(&b'!') && bytes.get(i + 1) != Some(&b'=') {
        return (i + 1, TokenCategory::TypeOrMacro);
    }

    let category = if RUST_KEYWORDS.binary_search(&word).is_ok() {
        TokenCategory::Keyword
    } else if RUST_BUILTIN_TYPES.contains(&word)
        || word.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
    {
        TokenCategory::TypeOrMacro
    } else {
        TokenCategory::Plain
    };
    (i, category)
}

#[inline]
fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[inline]
fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Проверяет, начинается ли в позиции `byte_idx` корректный символьный литерал Rust (`'x'`, `'\n'`, `'я'`).
/// Если да — возвращает индекс байта сразу после закрывающей кавычки `'`.
pub(super) fn try_scan_char_literal(text: &str, byte_idx: usize) -> Option<usize> {
    let rest = text.get(byte_idx..)?.strip_prefix('\'')?;
    let value_len = match rest.chars().next()? {
        '\n' | '\r' | '\t' | '\'' => return None,
        '\\' => scan_char_escape_len(rest.as_bytes().get(1..)?)?,
        value => value.len_utf8(),
    };
    (rest.as_bytes().get(value_len) == Some(&b'\'')).then_some(byte_idx + value_len + 2)
}

fn scan_char_escape_len(escaped: &[u8]) -> Option<usize> {
    match escaped {
        [b'\'' | b'"' | b'\\' | b'n' | b'r' | b't' | b'0', ..] => Some(2),
        [b'x', hi, lo, ..] if hi.is_ascii_hexdigit() && lo.is_ascii_hexdigit() => Some(4),
        [b'u', b'{', digits @ ..] => scan_unicode_escape_digits(digits).map(|end| 4 + end),
        _ => None,
    }
}

fn scan_unicode_escape_digits(digits: &[u8]) -> Option<usize> {
    let mut count = 0usize;
    let mut end = 0usize;
    for &digit in digits {
        match digit {
            b'}' if count > 0 => break,
            b'_' if count > 0 => {}
            d if d.is_ascii_hexdigit() && count < 6 => count += 1,
            _ => return None,
        }
        end += 1;
    }
    (digits.get(end) == Some(&b'}')).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_string_matches_utf8_byte_length_with_cyrillic() {
        let code = "// Привет, Rust!\nfn main() {\n    let s: &'static str = \"Текст\";\n    let n = 42;\n}\n";
        let styles = highlight_rust_to_style_string(code);
        assert_eq!(styles.len(), code.len());
    }

    #[test]
    fn distinguishes_keywords_strings_numbers_and_comments() {
        let code = "fn add() { let x = 123; \"hi\" /* блок */ }";
        let styles = highlight_rust_to_style_string(code);
        assert_eq!(styles.len(), code.len());

        // "fn" -> Keyword ('B')
        assert_eq!(&styles[0..2], "BB");
        // "123" -> NumberLiteral ('E')
        let num_pos = code.find("123").expect("number position");
        assert_eq!(&styles[num_pos..num_pos + 3], "EEE");
        // "\"hi\"" -> StringLiteral ('D')
        let str_pos = code.find("\"hi\"").expect("string position");
        assert_eq!(&styles[str_pos..str_pos + 4], "DDDD");
        // "/* блок */" -> Comment ('F')
        let cmt_pos = code.find("/*").expect("comment position");
        assert!(
            styles[cmt_pos..cmt_pos + "/* блок */".len()]
                .chars()
                .all(|c| c == 'F')
        );
    }

    #[test]
    fn highlights_signed_decimal_exponents_without_swallowing_operators() {
        let code = "3.14e-2 1E+5f64 2-1 3..4";
        assert_eq!(
            highlight_rust_to_style_string(code),
            "EEEEEEEAEEEEEEEAEAEAEAAE"
        );
    }

    #[test]
    fn highlights_escaped_apostrophe_and_adjacent_char_literals() {
        let code = r"'\'','{','\u{1F600}', 'я'";
        assert_eq!(
            highlight_rust_to_style_string(code),
            "DDDDADDDADDDDDDDDDDDAADDDD"
        );
    }

    #[test]
    fn lifetime_does_not_swallow_rest_of_file_as_string() {
        let code = "pub struct Doc { pub enc: &'static str }\nlet ok = 10;";
        let styles = highlight_rust_to_style_string(code);
        let let_pos = code.find("let").expect("let position");
        assert_eq!(&styles[let_pos..let_pos + 3], "BBB");
    }
}
