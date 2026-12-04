use crate::model::lexer::highlight_rust_to_style_string;
use regex::{NoExpand, Regex, RegexBuilder};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLanguage {
    Rust,
    C,
    Cpp,
    Python,
    PlainText,
}

impl SourceLanguage {
    pub fn from_path_and_text(path: Option<&Path>, text: &str) -> Self {
        if let Some(ext) = path
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
        {
            match ext.as_str() {
                "rs" => return Self::Rust,
                "c" | "h" => return Self::C,
                "cpp" | "cxx" | "cc" | "hpp" | "hxx" | "hh" => return Self::Cpp,
                "py" | "pyw" => return Self::Python,
                "txt" | "md" | "json" | "toml" | "ini" | "yaml" | "yml" => {
                    return Self::PlainText;
                }
                _ => {}
            }
        }

        // Эвристика для новых ещё не сохранённых вкладок («Без имени N»)
        let sample = &text[..text.floor_char_boundary(text.len().min(4096))];
        if sample.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("#include") || line.starts_with("using namespace ")
        }) || [
            "std::cout",
            "std::cin",
            "std::cerr",
            "std::endl",
            "std::vector<",
        ]
        .iter()
        .any(|marker| sample.contains(marker))
        {
            return Self::Cpp;
        }
        if sample.lines().any(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("def ")
                || trimmed.starts_with("async def ")
                || (trimmed.starts_with("class ") && trimmed.ends_with(':'))
                || trimmed.starts_with("from ")
                || trimmed.starts_with("if __name__")
        }) {
            return Self::Python;
        }
        Self::Rust
    }

    pub fn sidebar_badge(self) -> &'static str {
        match self {
            Self::Rust => "RUST",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Python => "PYTHON",
            Self::PlainText => "TEXT",
        }
    }

    pub fn status_label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Python => "Python",
            Self::PlainText => "Текст",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Union,
    Enum,
    Namespace,
    Impl,
    Trait,
    Module,
    TypeAlias,
    Constant,
    Static,
    Macro,
}

impl SymbolKind {
    pub fn display_name(self) -> &'static str {
        match self {
            SymbolKind::Function => "fn",
            SymbolKind::Method => "method",
            SymbolKind::Class => "class",
            SymbolKind::Struct => "struct",
            SymbolKind::Union => "union",
            SymbolKind::Enum => "enum",
            SymbolKind::Namespace => "namespace",
            SymbolKind::Impl => "impl",
            SymbolKind::Trait => "trait",
            SymbolKind::Module => "mod",
            SymbolKind::TypeAlias => "type",
            SymbolKind::Constant => "const",
            SymbolKind::Static => "static",
            SymbolKind::Macro => "macro",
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

/// Определяет язык документа и извлекает структурные объявления (Rust, C, C++, Python).
pub fn extract_symbols_for_document(
    path: Option<&Path>,
    text: &str,
) -> (SourceLanguage, Vec<CodeSymbol>) {
    let lang = SourceLanguage::from_path_and_text(path, text);
    let symbols = match lang {
        SourceLanguage::Rust => extract_symbols(text),
        SourceLanguage::C | SourceLanguage::Cpp => {
            let is_header = path
                .and_then(|p| p.extension())
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "h" | "hpp" | "hxx" | "hh"
                    )
                });
            extract_c_cpp_symbols(text, is_header)
        }
        SourceLanguage::Python => extract_python_symbols(text),
        SourceLanguage::PlainText => Vec::new(),
    };
    (lang, symbols)
}

/// Извлекает основные структурные элементы Rust-кода для боковой панели навигации.
/// Строковые литералы и комментарии предварительно маскируются байт-в-байт,
/// поэтому ложные `fn`/`struct` внутри них не попадают в результат.
pub fn extract_symbols(text: &str) -> Vec<CodeSymbol> {
    let sanitized = sanitize_strings_and_comments(text);
    let declaration = Regex::new(
        r#"(?m)^[ \t]*(?:pub(?:\s*\([^\n)]*\))?\s+)?(?:(?:async|unsafe|default|const|extern)\s+)*(?P<kind>fn|struct|enum|impl|trait|mod|type|const|static|macro_rules!)(?:\b|\s*)(?P<tail>[^\n{;]*)"#,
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
                "macro_rules!" => SymbolKind::Macro,
                _ => return None,
            };
            let tail = caps.name("tail").map(|m| m.as_str()).unwrap_or_default();
            let name = symbol_name(kind, tail);
            let byte_pos = kind_match.start();
            let line = byte_offset_to_line(&sanitized, byte_pos);

            Some(CodeSymbol {
                name,
                kind,
                line,
                byte_pos,
            })
        })
        .collect()
}

/// Извлекает классы, функции, методы и глобальные константы Python (`.py`),
/// маскируя комментарии `#` и одинарные/тройные строковые литералы.
pub fn extract_python_symbols(text: &str) -> Vec<CodeSymbol> {
    let sanitized = sanitize_python_strings_and_comments(text);
    let class_re = Regex::new(r#"^([ \t]*)class\s+([A-Za-z_][A-Za-z0-9_]*)\b"#)
        .expect("Корректное Regex классов Python");
    let def_re = Regex::new(r#"^([ \t]*)(?:async\s+)?def\s+([A-Za-z_][A-Za-z0-9_]*)\s*\("#)
        .expect("Корректное Regex функций Python");
    let const_re = Regex::new(r#"^([A-Z][A-Z0-9_]{1,})\s*(?::[^=\n]+)?="#)
        .expect("Корректное Regex констант Python");

    let mut symbols = Vec::new();
    let mut class_stack: Vec<(usize, String)> = Vec::new();
    let mut byte_cursor = 0usize;

    for raw_line in sanitized.split_inclusive('\n') {
        let line_no_nl = raw_line.trim_end_matches(['\r', '\n']);
        let trimmed = line_no_nl.trim();
        let line_num = byte_offset_to_line(&sanitized, byte_cursor);

        if !trimmed.is_empty() {
            let indent = visual_indent_columns(line_no_nl);
            while class_stack
                .last()
                .is_some_and(|(cls_indent, _)| indent <= *cls_indent)
            {
                class_stack.pop();
            }

            if let Some(caps) = class_re.captures(line_no_nl) {
                let cls_name = caps[2].to_string();
                let full_name = if let Some((_, parent)) = class_stack.last() {
                    format!("{}.{}", parent, cls_name)
                } else {
                    cls_name.clone()
                };
                let offset_in_line = caps.get(2).map(|m| m.start()).unwrap_or(0);
                symbols.push(CodeSymbol {
                    name: full_name.clone(),
                    kind: SymbolKind::Class,
                    line: line_num,
                    byte_pos: byte_cursor + offset_in_line,
                });
                class_stack.push((indent, full_name));
            } else if let Some(caps) = def_re.captures(line_no_nl) {
                let fn_name = &caps[2];
                let offset_in_line = caps.get(2).map(|m| m.start()).unwrap_or(0);
                let (kind, display) = if let Some((_, cls_name)) = class_stack.last() {
                    (SymbolKind::Method, format!("{}.{}", cls_name, fn_name))
                } else {
                    (SymbolKind::Function, fn_name.to_string())
                };
                symbols.push(CodeSymbol {
                    name: display,
                    kind,
                    line: line_num,
                    byte_pos: byte_cursor + offset_in_line,
                });
            } else if indent == 0
                && let Some(caps) = const_re.captures(line_no_nl)
            {
                let offset_in_line = caps.get(1).map(|m| m.start()).unwrap_or(0);
                symbols.push(CodeSymbol {
                    name: caps[1].to_string(),
                    kind: SymbolKind::Constant,
                    line: line_num,
                    byte_pos: byte_cursor + offset_in_line,
                });
            }
        }

        byte_cursor += raw_line.len();
    }

    symbols
}

/// Извлекает пространства имён, классы, структуры, объединения, перечисления,
/// макросы `#define`, псевдонимы типов и функции/методы C и C++.
pub fn extract_c_cpp_symbols(text: &str, include_prototypes: bool) -> Vec<CodeSymbol> {
    let sanitized = sanitize_c_cpp_strings_and_comments(text);
    let mut symbols = Vec::new();

    // 1. Директивы `#define NAME`
    let define_re = Regex::new(r#"(?m)^[ \t]*#[ \t]*define[ \t]+([A-Za-z_][A-Za-z0-9_]*)"#)
        .expect("Корректное Regex #define");
    for caps in define_re.captures_iter(&sanitized) {
        if let Some(m) = caps.get(1) {
            symbols.push(CodeSymbol {
                name: m.as_str().to_string(),
                kind: SymbolKind::Macro,
                line: byte_offset_to_line(&sanitized, m.start()),
                byte_pos: m.start(),
            });
        }
    }

    // 2. Псевдонимы `using Name = ...` и `typedef ... Name;`
    let using_re = Regex::new(r#"(?m)^[ \t]*using\s+([A-Za-z_][A-Za-z0-9_]*)\s*="#)
        .expect("Корректное Regex using");
    for caps in using_re.captures_iter(&sanitized) {
        if let Some(m) = caps.get(1) {
            symbols.push(CodeSymbol {
                name: m.as_str().to_string(),
                kind: SymbolKind::TypeAlias,
                line: byte_offset_to_line(&sanitized, m.start()),
                byte_pos: m.start(),
            });
        }
    }

    let typedef_re = Regex::new(r#"(?m)^[ \t]*typedef\b[^;{}]*?\b([A-Za-z_][A-Za-z0-9_]*)\s*;"#)
        .expect("Корректное Regex typedef");
    for caps in typedef_re.captures_iter(&sanitized) {
        if let Some(m) = caps.get(1) {
            symbols.push(CodeSymbol {
                name: m.as_str().to_string(),
                kind: SymbolKind::TypeAlias,
                line: byte_offset_to_line(&sanitized, m.start()),
                byte_pos: m.start(),
            });
        }
    }

    // 3. Обход областей видимости `{ ... }` верхнего уровня и внутри `namespace`/`class`/`struct`/`union`
    let container_type_re = Regex::new(
        r#"\b(?P<kw>namespace|class|struct|union|enum)\s+(?:(?:class|struct)\s+)?(?P<name>[A-Za-z_][A-Za-z0-9_:]*)"#,
    )
    .expect("Корректное Regex контейнеров C/C++");

    let mut scope_stack: Vec<(bool, Option<String>)> = Vec::new(); // (is_container_scope, container_name)
    let bytes = sanitized.as_bytes();
    let mut stmt_start = 0usize;
    let mut paren_depth = 0i32;
    let mut idx = 0usize;

    while idx < bytes.len() {
        let ch = bytes[idx];
        // Пропускаем строки препроцессора `#...` в сканере операторов
        if ch == b'#'
            && sanitized[..idx]
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            stmt_start = idx + 1;
            idx += 1;
            continue;
        }

        match ch {
            b'(' => paren_depth += 1,
            b')' => paren_depth = (paren_depth - 1).max(0),
            b';' if paren_depth == 0 => {
                let in_container = scope_stack.iter().all(|(is_cont, _)| *is_cont);
                if in_container && include_prototypes {
                    let header_slice = &sanitized[stmt_start..idx];
                    let enclosing = scope_stack
                        .iter()
                        .rev()
                        .find_map(|(_, name)| name.as_deref());
                    if let Some(sym) = parse_c_cpp_callable_header(
                        header_slice,
                        stmt_start,
                        &sanitized,
                        enclosing,
                        true,
                    ) {
                        symbols.push(sym);
                    }
                }
                stmt_start = idx + 1;
            }
            b'{' if paren_depth == 0 => {
                let in_container = scope_stack.iter().all(|(is_cont, _)| *is_cont);
                let header_slice = &sanitized[stmt_start..idx];
                let mut next_scope = (false, None);

                if in_container {
                    if header_slice.contains("extern ") && !header_slice.contains('(') {
                        next_scope = (true, None);
                    } else if !header_slice.contains('(')
                        && let Some(caps) = container_type_re.captures(header_slice)
                    {
                        let kw = &caps["kw"];
                        let raw_name = caps["name"].to_string();
                        let name_pos =
                            stmt_start + caps.name("name").map(|m| m.start()).unwrap_or(0);
                        let kind = match kw {
                            "namespace" => SymbolKind::Namespace,
                            "class" => SymbolKind::Class,
                            "struct" => SymbolKind::Struct,
                            "union" => SymbolKind::Union,
                            _ => SymbolKind::Enum,
                        };
                        symbols.push(CodeSymbol {
                            name: raw_name.clone(),
                            kind,
                            line: byte_offset_to_line(&sanitized, name_pos),
                            byte_pos: name_pos,
                        });
                        if matches!(kw, "namespace" | "class" | "struct" | "union") {
                            next_scope = (true, Some(raw_name));
                        }
                    } else {
                        let enclosing = scope_stack
                            .iter()
                            .rev()
                            .find_map(|(_, name)| name.as_deref());
                        if let Some(sym) = parse_c_cpp_callable_header(
                            header_slice,
                            stmt_start,
                            &sanitized,
                            enclosing,
                            false,
                        ) {
                            symbols.push(sym);
                        }
                    }
                }

                scope_stack.push(next_scope);
                stmt_start = idx + 1;
            }
            b'}' if paren_depth == 0 => {
                scope_stack.pop();
                stmt_start = idx + 1;
            }
            _ => {}
        }
        idx += 1;
    }

    symbols.sort_by_key(|s| s.byte_pos);
    symbols.dedup_by(|a, b| a.line == b.line && a.name == b.name);
    symbols
}

fn parse_c_cpp_callable_header(
    header: &str,
    header_byte_start: usize,
    full_sanitized: &str,
    enclosing_type: Option<&str>,
    require_return_type: bool,
) -> Option<CodeSymbol> {
    let open_paren = find_matching_param_open_paren(header)?;
    let before_paren = header[..open_paren].trim_end();
    if before_paren.is_empty() || before_paren.contains('=') {
        return None;
    }

    // Отсекаем метки доступа `public:` / `private:` / `protected:` в начале заголовка
    let mut clean_start_offset = 0usize;
    let mut work = before_paren;
    loop {
        let trimmed = work.trim_start();
        let skipped_ws = work.len() - trimmed.len();
        if let Some(rest) = trimmed
            .strip_prefix("public:")
            .or_else(|| trimmed.strip_prefix("private:"))
            .or_else(|| trimmed.strip_prefix("protected:"))
        {
            clean_start_offset += skipped_ws + (trimmed.len() - rest.len());
            work = rest;
        } else {
            break;
        }
    }

    let bytes = work.as_bytes();
    let mut name_end = bytes.len();
    while name_end > 0 && bytes[name_end - 1].is_ascii_whitespace() {
        name_end -= 1;
    }
    if name_end == 0 {
        return None;
    }

    // Поддержка `operator==`, деструкторов `~Foo` и квалифицированных имён `Foo::bar`
    let mut name_start = name_end;
    while name_start > 0 {
        let b = bytes[name_start - 1];
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'~') {
            name_start -= 1;
        } else {
            break;
        }
    }
    let candidate = &work[name_start..name_end];
    if candidate.is_empty() || candidate.starts_with(':') {
        return None;
    }
    let short_ident = candidate.rsplit("::").next().unwrap_or(candidate);
    let bare_ident = short_ident.strip_prefix('~').unwrap_or(short_ident);
    if bare_ident.is_empty()
        || bare_ident.as_bytes()[0].is_ascii_digit()
        || is_c_cpp_non_function_keyword(bare_ident)
    {
        return None;
    }

    let prefix = work[..name_start].trim();
    if require_return_type && prefix.is_empty() && enclosing_type.is_none_or(|t| bare_ident != t) {
        return None;
    }

    let is_method = candidate.contains("::") || enclosing_type.is_some();
    let display_name = if !candidate.contains("::")
        && let Some(owner) = enclosing_type
    {
        format!("{}::{}", owner, candidate)
    } else {
        candidate.to_string()
    };

    let abs_pos = header_byte_start + clean_start_offset + name_start;
    Some(CodeSymbol {
        name: display_name,
        kind: if is_method {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        },
        line: byte_offset_to_line(full_sanitized, abs_pos),
        byte_pos: abs_pos,
    })
}

fn find_matching_param_open_paren(header: &str) -> Option<usize> {
    // В заголовке функции могут идти списки инициализации `: a(1), b(2)` после списка параметров,
    // поэтому берём ПЕРВУЮ сбалансированную пару `(...)` в заголовке объявления.
    let bytes = header.as_bytes();
    let mut depth = 0i32;
    let mut first_open = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => {
                if depth == 0 && first_open.is_none() {
                    first_open = Some(i);
                }
                depth += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 && first_open.is_some() {
                    return first_open;
                }
            }
            _ => {}
        }
    }
    None
}

fn is_c_cpp_non_function_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "catch"
            | "return"
            | "sizeof"
            | "alignof"
            | "decltype"
            | "static_assert"
            | "throw"
            | "delete"
            | "new"
            | "namespace"
            | "class"
            | "struct"
            | "union"
            | "enum"
            | "typedef"
            | "using"
    )
}

fn byte_offset_to_line(text: &str, byte_pos: usize) -> usize {
    let clamped = byte_pos.min(text.len());
    text.as_bytes()[..clamped]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

fn visual_indent_columns(line: &str) -> usize {
    let mut cols = 0usize;
    for b in line.bytes() {
        match b {
            b' ' => cols += 1,
            b'\t' => cols += 4,
            _ => break,
        }
    }
    cols
}

fn sanitize_python_strings_and_comments(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let len = src.len();
    let mut i = 0usize;

    while i < len {
        let b = src[i];
        if b == b'#' {
            while i < len && src[i] != b'\n' {
                if src[i] != b'\r' {
                    out[i] = b' ';
                }
                i += 1;
            }
            continue;
        }
        if b == b'\'' || b == b'"' {
            let quote = b;
            let triple = i + 2 < len && src[i + 1] == quote && src[i + 2] == quote;
            if triple {
                out[i] = b' ';
                out[i + 1] = b' ';
                out[i + 2] = b' ';
                i += 3;
                while i < len {
                    if src[i] == b'\\' && i + 1 < len {
                        if !matches!(src[i], b'\n' | b'\r') {
                            out[i] = b' ';
                        }
                        if !matches!(src[i + 1], b'\n' | b'\r') {
                            out[i + 1] = b' ';
                        }
                        i += 2;
                        continue;
                    }
                    if i + 2 < len && src[i] == quote && src[i + 1] == quote && src[i + 2] == quote
                    {
                        out[i] = b' ';
                        out[i + 1] = b' ';
                        out[i + 2] = b' ';
                        i += 3;
                        break;
                    }
                    if !matches!(src[i], b'\n' | b'\r') {
                        out[i] = b' ';
                    }
                    i += 1;
                }
                continue;
            } else {
                out[i] = b' ';
                i += 1;
                while i < len && src[i] != b'\n' {
                    if src[i] == b'\\' && i + 1 < len {
                        out[i] = b' ';
                        if !matches!(src[i + 1], b'\n' | b'\r') {
                            out[i + 1] = b' ';
                        }
                        i += 2;
                        continue;
                    }
                    if src[i] == quote {
                        out[i] = b' ';
                        i += 1;
                        break;
                    }
                    if src[i] != b'\r' {
                        out[i] = b' ';
                    }
                    i += 1;
                }
                continue;
            }
        }
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

fn sanitize_c_cpp_strings_and_comments(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let len = src.len();
    let mut i = 0usize;

    while i < len {
        // Однострочный комментарий `// ...`
        if i + 1 < len && src[i] == b'/' && src[i + 1] == b'/' {
            while i < len && src[i] != b'\n' {
                if src[i] != b'\r' {
                    out[i] = b' ';
                }
                i += 1;
            }
            continue;
        }
        // Многострочный комментарий `/* ... */`
        if i + 1 < len && src[i] == b'/' && src[i + 1] == b'*' {
            out[i] = b' ';
            out[i + 1] = b' ';
            i += 2;
            while i < len {
                if i + 1 < len && src[i] == b'*' && src[i + 1] == b'/' {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                    break;
                }
                if !matches!(src[i], b'\n' | b'\r') {
                    out[i] = b' ';
                }
                i += 1;
            }
            continue;
        }
        // Строковый или символьный литерал C/C++
        if src[i] == b'"' || src[i] == b'\'' {
            let quote = src[i];
            out[i] = b' ';
            i += 1;
            while i < len {
                if src[i] == b'\\' && i + 1 < len {
                    if !matches!(src[i], b'\n' | b'\r') {
                        out[i] = b' ';
                    }
                    if !matches!(src[i + 1], b'\n' | b'\r') {
                        out[i + 1] = b' ';
                    }
                    i += 2;
                    continue;
                }
                if src[i] == quote {
                    out[i] = b' ';
                    i += 1;
                    break;
                }
                if !matches!(src[i], b'\n' | b'\r') {
                    out[i] = b' ';
                }
                i += 1;
            }
            continue;
        }
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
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
    let mut lines = text.split('\n');
    let mut line_text = lines.next().unwrap_or_default();
    let (mut line_start, mut line_number) = (0, 1);
    let (mut previous_start, mut column) = (0, 1);
    let mut preview = None;
    let mut matches = Vec::new();
    for found in regex.find_iter(text) {
        while found.start() > line_start + line_text.len() {
            line_start += line_text.len() + 1;
            line_text = lines.next().unwrap_or_default();
            line_number += 1;
            previous_start = line_start;
            column = 1;
            preview = None;
        }
        column += text[previous_start..found.start()].chars().count();
        previous_start = found.start();
        let line_text = preview.get_or_insert_with(|| search_line_preview(line_text));
        matches.push(SearchMatch {
            byte_start: found.start(),
            byte_end: found.end(),
            line: line_number,
            col: column,
            line_text: line_text.clone(),
        });
    }
    Ok(matches)
}

/// Заменяет одно выбранное совпадение. Возвращает новый текст и байтовую
/// позицию курсора сразу после вставленного фрагмента.
pub fn replace_single(
    text: &str,
    selected: &SearchMatch,
    replacement: &str,
    query: &SearchQuery,
) -> Result<(String, usize), String> {
    text.get(selected.byte_start..selected.byte_end)
        .ok_or_else(|| "Выбранное совпадение выходит за границы текста".to_string())?;
    let regex = compile_search_regex(query)?;
    let captures = regex
        .captures_at(text, selected.byte_start)
        .ok_or_else(|| "Выбранный фрагмент больше не соответствует запросу".to_string())?;
    let whole = captures.get_match();
    if whole.start() != selected.byte_start || whole.end() != selected.byte_end {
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
        .crlf(true)
        .build()
        .map_err(|err| format!("Некорректное регулярное выражение: {}", err))
}

fn search_line_preview(line: &str) -> String {
    const MAX_PREVIEW_CHARS: usize = 200;
    let line = line.trim_end_matches('\r');
    match line.char_indices().nth(MAX_PREVIEW_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_string(),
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
    fn regex_anchors_and_dot_leave_crlf_untouched() {
        let text = "first\r\né second\r\nthird\n";
        let query = SearchQuery {
            pattern: r"^(é.*)$".into(),
            use_regex: true,
            case_sensitive: true,
        };
        let matches = find_all_matches(text, &query).unwrap();
        let [found] = matches.as_slice() else {
            panic!("expected one match: {matches:?}");
        };
        assert_eq!((found.line, found.col), (2, 1));
        assert_eq!(&text[found.byte_start..found.byte_end], "é second");
        let (result, count) = replace_all(text, &query, "[$1]").unwrap();
        assert_eq!(
            (result.as_str(), count),
            ("first\r\n[é second]\r\nthird\n", 1)
        );
    }

    #[test]
    fn literal_replacement_treats_dollar_as_normal_text() {
        let query = SearchQuery::plain("price");
        let (result, count) = replace_all("price + price", &query, "$5").unwrap();
        assert_eq!(result, "$5 + $5");
        assert_eq!(count, 2);
    }

    #[test]
    fn search_tracks_utf8_columns_across_lines_and_bounds_previews() {
        let text = format!("{}x x\r\n\nюx\n", "я".repeat(400));
        let matches = find_all_matches(&text, &SearchQuery::plain("x")).unwrap();
        let positions: Vec<_> = matches
            .iter()
            .map(|found| (found.line, found.col))
            .collect();
        assert_eq!(positions, vec![(1, 401), (1, 403), (3, 2)]);
        assert_eq!(matches[0].line_text, format!("{}…", "я".repeat(200)));
        assert_eq!(matches[0].line_text, matches[1].line_text);
        assert_eq!(matches[2].line_text, "юx");

        let line_end = SearchQuery {
            pattern: "$".into(),
            use_regex: true,
            case_sensitive: true,
        };
        let matches = find_all_matches("text\n", &line_end).unwrap();
        assert_eq!((matches[0].line, matches[0].col), (1, 5));
        assert_eq!((matches[1].line, matches[1].col), (2, 1));
    }

    #[test]
    fn single_regex_replacement_preserves_match_context() {
        let query = SearchQuery {
            pattern: r"\B(foo)".into(),
            use_regex: true,
            case_sensitive: true,
        };
        let text = "xfoo";
        let matches = find_all_matches(text, &query).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(
            replace_single(text, &matches[0], "[$1]", &query).unwrap(),
            ("x[foo]".into(), 6)
        );
        assert!(replace_single(" foo", &matches[0], "bar", &query).is_err());
    }

    #[test]
    fn standard_library_import_does_not_make_an_untitled_rust_file_cpp() {
        let rust = "use std::io;\nfn main() {}\n";
        let cpp = "int main() { std::cout << 1; }\n";
        assert_eq!(
            SourceLanguage::from_path_and_text(None, rust),
            SourceLanguage::Rust
        );
        assert_eq!(
            SourceLanguage::from_path_and_text(None, cpp),
            SourceLanguage::Cpp
        );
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

    #[test]
    fn extracts_python_classes_methods_functions_and_constants_ignoring_docstrings() {
        let py = r#"# def fake_comment(): pass
MAX_ITEMS = 128

class Inventory:
    """
    def fake_in_docstring():
        pass
    """
    def __init__(self):
        self.items = []

    async def load_remote(self, url: str):
        return url

def main():
    inv = Inventory()
"#;
        let (lang, symbols) =
            extract_symbols_for_document(Some(std::path::Path::new("app.py")), py);
        assert_eq!(lang, SourceLanguage::Python);
        let summary: Vec<_> = symbols
            .iter()
            .map(|s| (s.kind, s.name.as_str(), s.line))
            .collect();
        assert!(summary.contains(&(SymbolKind::Constant, "MAX_ITEMS", 2)));
        assert!(summary.contains(&(SymbolKind::Class, "Inventory", 4)));
        assert!(summary.contains(&(SymbolKind::Method, "Inventory.__init__", 9)));
        assert!(summary.contains(&(SymbolKind::Method, "Inventory.load_remote", 12)));
        assert!(summary.contains(&(SymbolKind::Function, "main", 15)));
        assert!(!summary.iter().any(|(_, n, _)| n.contains("fake")));
    }

    #[test]
    fn extracts_c_and_cpp_namespaces_classes_structs_macros_and_functions() {
        let cpp = r#"#include <vector>
#define BUFFER_CAP 1024
// void fake_comment_fn() {}

namespace engine {
struct Vec2 {
    float x;
    float y;
};

class Renderer {
public:
    Renderer() {}
    void draw_frame(int width, int height) {
        if (width > 0) {
            const char* s = "void fake_in_string() {}";
        }
    }
};
}

int main(int argc, char** argv) {
    return 0;
}
"#;
        let (lang, symbols) =
            extract_symbols_for_document(Some(std::path::Path::new("scene.cpp")), cpp);
        assert_eq!(lang, SourceLanguage::Cpp);
        let summary: Vec<_> = symbols.iter().map(|s| (s.kind, s.name.as_str())).collect();
        assert!(summary.contains(&(SymbolKind::Macro, "BUFFER_CAP")));
        assert!(summary.contains(&(SymbolKind::Namespace, "engine")));
        assert!(summary.contains(&(SymbolKind::Struct, "Vec2")));
        assert!(summary.contains(&(SymbolKind::Class, "Renderer")));
        assert!(summary.contains(&(SymbolKind::Method, "Renderer::Renderer")));
        assert!(summary.contains(&(SymbolKind::Method, "Renderer::draw_frame")));
        assert!(summary.contains(&(SymbolKind::Function, "main")));
        assert!(!summary.iter().any(|(_, n)| n.contains("fake")));
    }
}
