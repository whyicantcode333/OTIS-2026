use crate::model::lexer::highlight_rust_to_style_string;
use regex::{NoExpand, Regex, RegexBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Struct,
    Enum,
    Impl,
    Trait,
    Module,
    TypeAlias,
    Constant,
    Static,
}

impl SymbolKind {
    pub fn display_name(self) -> &'static str {
        match self {
            SymbolKind::Function => "fn",
            SymbolKind::Struct => "struct",
            SymbolKind::Enum => "enum",
            SymbolKind::Impl => "impl",
            SymbolKind::Trait => "trait",
            SymbolKind::Module => "mod",
            SymbolKind::TypeAlias => "type",
            SymbolKind::Constant => "const",
            SymbolKind::Static => "static",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub line: usize,
    pub byte_pos: usize,
}

/// Извлекает основные структурные элементы Rust-кода для боковой панели навигации.
/// Строковые литералы и комментарии предварительно маскируются байт-в-байт,
/// поэтому ложные `fn`/`struct` внутри них не попадают в результат.
pub fn extract_symbols(text: &str) -> Vec<CodeSymbol> {
    let sanitized = sanitize_strings_and_comments(text);
    let declaration = Regex::new(
        r#"(?m)^[ \t]*(?:pub(?:\s*\([^\n)]*\))?\s+)?(?:(?:async|unsafe|default|const|extern)\s+)*(?P<kind>fn|struct|enum|impl|trait|mod|type|const|static)\b(?P<tail>[^\n{;]*)"#,
    )
    .expect("Статическое регулярное выражение объявлений Rust корректно");

    declaration
        .captures_iter(&sanitized)
        .filter_map(|caps| {
            let kind_match = caps.name("kind")?;
            let kind = match kind_match.as_str() {
                "fn" => SymbolKind::Function,
                "struct" => SymbolKind::Struct,
                "enum" => SymbolKind::Enum,
                "impl" => SymbolKind::Impl,
                "trait" => SymbolKind::Trait,
                "mod" => SymbolKind::Module,
                "type" => SymbolKind::TypeAlias,
                "const" => SymbolKind::Constant,
                "static" => SymbolKind::Static,
                _ => return None,
            };
            let tail = caps.name("tail").map(|m| m.as_str()).unwrap_or_default();
            let name = symbol_name(kind, tail);
            let byte_pos = kind_match.start();
            let line = sanitized.as_bytes()[..byte_pos]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1;

            Some(CodeSymbol {
                name,
                kind,
                line,
                byte_pos,
            })
        })
        .collect()
}

fn sanitize_strings_and_comments(text: &str) -> String {
    let styles = highlight_rust_to_style_string(text);
    let mut bytes = text.as_bytes().to_vec();

    for ((byte, style), original) in bytes.iter_mut().zip(styles.as_bytes()).zip(text.as_bytes()) {
        if matches!(*style, b'D' | b'F') && !matches!(*original, b'\n' | b'\r') {
            *byte = b' ';
        }
    }

    String::from_utf8(bytes).unwrap_or_else(|_| text.to_string())
}

fn symbol_name(kind: SymbolKind, tail: &str) -> String {
    let compact = tail.split_whitespace().collect::<Vec<_>>().join(" ");
    if kind == SymbolKind::Impl {
        let without_where = compact.split(" where ").next().unwrap_or(&compact).trim();
        return if without_where.is_empty() {
            "impl".to_string()
        } else {
            without_where.to_string()
        };
    }

    take_rust_identifier(tail)
        .map(str::to_string)
        .unwrap_or_else(|| kind.display_name().to_string())
}

fn take_rust_identifier(input: &str) -> Option<&str> {
    let trimmed = input.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;

    if trimmed.starts_with("r#") {
        end = 2;
    }
    let first = *bytes.get(end)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    end += 1;
    while bytes
        .get(end)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        end += 1;
    }
    trimmed.get(..end)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    pub pattern: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
}

impl SearchQuery {
    pub fn plain(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            use_regex: false,
            case_sensitive: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: usize,
    pub col: usize,
    pub line_text: String,
}

pub fn find_all_matches(text: &str, query: &SearchQuery) -> Result<Vec<SearchMatch>, String> {
    let regex = compile_search_regex(query)?;
    Ok(regex
        .find_iter(text)
        .map(|found| build_search_match(text, found.start(), found.end()))
        .collect())
}

/// Заменяет одно выбранное совпадение. Возвращает новый текст и байтовую
/// позицию курсора сразу после вставленного фрагмента.
pub fn replace_single(
    text: &str,
    selected: &SearchMatch,
    replacement: &str,
    query: &SearchQuery,
) -> Result<(String, usize), String> {
    let source = text
        .get(selected.byte_start..selected.byte_end)
        .ok_or_else(|| "Выбранное совпадение выходит за границы текста".to_string())?;
    let regex = compile_search_regex(query)?;
    let captures = regex
        .captures(source)
        .ok_or_else(|| "Выбранный фрагмент больше не соответствует запросу".to_string())?;
    let whole = captures
        .get(0)
        .ok_or_else(|| "Регулярное выражение не вернуло полное совпадение".to_string())?;
    if whole.start() != 0 || whole.end() != source.len() {
        return Err("Выбранный фрагмент больше не соответствует запросу".to_string());
    }

    let replacement_text = if query.use_regex {
        let mut expanded = String::new();
        captures.expand(replacement, &mut expanded);
        expanded
    } else {
        replacement.to_string()
    };

    let mut result = text.to_string();
    result.replace_range(selected.byte_start..selected.byte_end, &replacement_text);
    let cursor = selected.byte_start + replacement_text.len();
    Ok((result, cursor))
}

/// Заменяет все совпадения и возвращает `(новый_текст, число_замен)`.
pub fn replace_all(
    text: &str,
    query: &SearchQuery,
    replacement: &str,
) -> Result<(String, usize), String> {
    let regex = compile_search_regex(query)?;
    let count = regex.find_iter(text).count();
    if count == 0 {
        return Ok((text.to_string(), 0));
    }

    let replaced = if query.use_regex {
        regex.replace_all(text, replacement).into_owned()
    } else {
        regex.replace_all(text, NoExpand(replacement)).into_owned()
    };
    Ok((replaced, count))
}

fn compile_search_regex(query: &SearchQuery) -> Result<Regex, String> {
    if query.pattern.is_empty() {
        return Err("Строка поиска не должна быть пустой".to_string());
    }

    let pattern = if query.use_regex {
        query.pattern.clone()
    } else {
        regex::escape(&query.pattern)
    };

    RegexBuilder::new(&pattern)
        .case_insensitive(!query.case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|err| format!("Некорректное регулярное выражение: {}", err))
}

fn build_search_match(text: &str, byte_start: usize, byte_end: usize) -> SearchMatch {
    let prefix = &text[..byte_start];
    let line = prefix.as_bytes().iter().filter(|&&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
    let col = text[line_start..byte_start].chars().count() + 1;
    let line_end = text[byte_start..]
        .find('\n')
        .map_or(text.len(), |offset| byte_start + offset);
    let line_text = text[line_start..line_end]
        .trim_end_matches('\r')
        .to_string();

    SearchMatch {
        byte_start,
        byte_end,
        line,
        col,
        line_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rust_symbols_but_ignores_comments_and_strings() {
        let code = r#"
// fn fake() {}
pub struct Editor;
impl Editor {
    pub fn open(&self) {}
}
const NAME: &str = "fn not_a_symbol()";
mod ui;
"#;
        let symbols = extract_symbols(code);
        let summary: Vec<_> = symbols
            .iter()
            .map(|s| (s.kind, s.name.as_str(), s.line))
            .collect();

        assert!(summary.contains(&(SymbolKind::Struct, "Editor", 3)));
        assert!(summary.contains(&(SymbolKind::Impl, "Editor", 4)));
        assert!(summary.contains(&(SymbolKind::Function, "open", 5)));
        assert!(summary.contains(&(SymbolKind::Constant, "NAME", 7)));
        assert!(summary.contains(&(SymbolKind::Module, "ui", 8)));
        assert_eq!(
            summary
                .iter()
                .filter(|(_, name, _)| *name == "fake")
                .count(),
            0
        );
    }

    #[test]
    fn plain_search_reports_utf8_byte_positions_and_character_columns() {
        let text = "Привет мир\nещё мир";
        let matches = find_all_matches(text, &SearchQuery::plain("мир")).unwrap();
        assert_eq!(matches.len(), 2);
        assert_eq!((matches[0].line, matches[0].col), (1, 8));
        assert_eq!((matches[1].line, matches[1].col), (2, 5));
        assert_eq!(&text[matches[0].byte_start..matches[0].byte_end], "мир");
    }

    #[test]
    fn regex_replace_supports_capture_groups() {
        let query = SearchQuery {
            pattern: r"(\w+)=(\d+)".to_string(),
            use_regex: true,
            case_sensitive: true,
        };
        let (result, count) = replace_all("x=10 y=20", &query, "$1: $2").unwrap();
        assert_eq!(result, "x: 10 y: 20");
        assert_eq!(count, 2);
    }

    #[test]
    fn literal_replacement_treats_dollar_as_normal_text() {
        let query = SearchQuery::plain("price");
        let (result, count) = replace_all("price + price", &query, "$5").unwrap();
        assert_eq!(result, "$5 + $5");
        assert_eq!(count, 2);
    }

    #[test]
    fn single_replacement_uses_selected_match_only() {
        let text = "one two one";
        let query = SearchQuery::plain("one");
        let matches = find_all_matches(text, &query).unwrap();
        let (result, cursor) = replace_single(text, &matches[1], "1", &query).unwrap();
        assert_eq!(result, "one two 1");
        assert_eq!(cursor, result.len());
    }

    #[test]
    fn invalid_regex_is_reported_without_panic() {
        let query = SearchQuery {
            pattern: "([".to_string(),
            use_regex: true,
            case_sensitive: true,
        };
        assert!(find_all_matches("text", &query).is_err());
    }

    #[test]
    fn case_insensitive_plain_search_works() {
        let query = SearchQuery {
            pattern: "rust".to_string(),
            use_regex: false,
            case_sensitive: false,
        };
        assert_eq!(find_all_matches("Rust RUST rust", &query).unwrap().len(), 3);
    }
}
