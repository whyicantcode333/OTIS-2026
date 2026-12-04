use crate::model::history::CommandHistory;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Состояние одного открытого документа (одной вкладки редактора).
/// Не зависит от библиотеки FLTK — чистая бизнес-логика (Domain Model).
#[derive(Debug, Clone)]
pub struct Document {
    /// Уникальный внутренний идентификатор вкладки в рамках сессии (никогда не повторяется)
    pub id: usize,
    /// Номер для отображения «Без имени N» (освобождается при закрытии вкладки)
    pub untitled_num: usize,
    /// Путь к файлу на диске (None, если файл только создан и ещё ни разу не сохранялся)
    pub file_path: Option<PathBuf>,
    /// Последний сохранённый на диске текст (нужен для честного расчёта флага изменений)
    saved_content: String,
    /// Текущий текст в редакторе
    pub current_content: String,
    /// Позиция курсора (индекс байта в UTF-8 буфере)
    pub cursor_pos: i32,
    /// Есть ли несохранённые изменения (для отображения символа `*`)
    pub is_dirty: bool,
    /// Монотонно растущий номер ревизии текста (для фильтрации устаревших ответов фонового лексера)
    pub revision: u64,
    /// Кодировка документа
    pub encoding: &'static str,
    /// Активные точки останова (1-базовые номера строк)
    pub breakpoints: HashSet<usize>,
    /// Двухстековая история редактирования по паттерну «Команда»
    pub history: CommandHistory,
}

impl Document {
    /// Создаёт новый пустой несохранённый документ с указанным номером `untitled_num`.
    pub fn new_empty(id: usize, untitled_num: usize) -> Self {
        Self {
            id,
            untitled_num,
            file_path: None,
            saved_content: String::new(),
            current_content: String::new(),
            cursor_pos: 0,
            is_dirty: false,
            revision: 0,
            encoding: "UTF-8",
            breakpoints: HashSet::new(),
            history: CommandHistory::default(),
        }
    }

    /// Безопасно открывает текстовый файл с диска в кодировке UTF-8.
    /// Вместо аварийного завершения (`panic!`) возвращает `Result`:
    /// `Ok(Document)` при успехе или `Err(описание ошибки)` при сбое.
    pub fn open_from_path(id: usize, path: impl AsRef<Path>) -> Result<Self, String> {
        let path_buf = path.as_ref().to_path_buf();
        let content = fs::read_to_string(&path_buf).map_err(|err| {
            format!(
                "Не удалось прочитать файл «{}»:\n{}",
                path_buf.display(),
                err
            )
        })?;
        if content.contains('\0') {
            return Err(format!(
                "Файл «{}» содержит нулевые байты и не может быть открыт как текст.",
                path_buf.display()
            ));
        }

        Ok(Self {
            id,
            untitled_num: 0,
            file_path: Some(path_buf),
            saved_content: content.clone(),
            current_content: content,
            cursor_pos: 0,
            is_dirty: false,
            revision: 0,
            encoding: "UTF-8",
            breakpoints: HashSet::new(),
            history: CommandHistory::default(),
        })
    }

    /// Проверяет, является ли вкладка совершенно чистой стартовой заглушкой
    /// (не привязана к файлу, пуста и не редактировалась).
    pub fn is_pristine_empty(&self) -> bool {
        self.file_path.is_none() && !self.is_dirty && self.current_content.is_empty()
    }

    /// Обновляет текст документа, увеличивает номер ревизии и пересчитывает флаг `is_dirty`.
    pub fn update_text(&mut self, new_text: String) {
        if !self.breakpoints.is_empty() && self.current_content != new_text {
            move_breakpoints(&mut self.breakpoints, &self.current_content, &new_text);
        }
        self.revision = self.revision.wrapping_add(1);
        self.is_dirty = new_text != self.saved_content;
        self.current_content = new_text;
    }

    /// Сохраняет документ по его текущему пути.
    /// Если путь ещё не задан (`None`), сообщает, что нужно вызвать «Сохранить как...».
    pub fn save(&mut self) -> Result<(), String> {
        match &self.file_path {
            Some(path) => {
                let target = path.clone();
                self.save_as(target)
            }
            None => Err("Файл ещё не имеет имени на диске. Используйте «Сохранить как...».".into()),
        }
    }

    /// Сохраняет документ по указанному пути и сбрасывает флаг несохранённых изменений `*`.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path_buf = path.as_ref().to_path_buf();
        fs::write(&path_buf, &self.current_content).map_err(|err| {
            format!(
                "Не удалось сохранить файл «{}»:\n{}",
                path_buf.display(),
                err
            )
        })?;

        self.file_path = Some(path_buf);
        self.saved_content = self.current_content.clone();
        self.is_dirty = false;
        Ok(())
    }

    /// Человекочитаемое имя документа без звёздочки (например: `main.rs` или `Без имени 1`).
    pub fn display_name(&self) -> String {
        self.file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("Без имени {}", self.untitled_num.max(1)))
    }

    /// Короткое имя документа для заголовка вкладки (например: `main.rs *` или `Без имени 1`).
    pub fn tab_title(&self) -> String {
        let base_name = self.display_name();
        if self.is_dirty {
            format!("{} *", base_name)
        } else {
            base_name
        }
    }

    /// Полный заголовок главного окна приложения (с символом `*` при наличии изменений).
    pub fn window_title(&self) -> String {
        let path_part = self
            .file_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| self.display_name());

        let dirty_mark = if self.is_dirty { "*" } else { "" };
        format!("{}{} — Rust Text Editor", dirty_mark, path_part)
    }

    /// Текст для нижней статусной строки: путь к файлу, кодировка и число строк.
    pub fn status_bar_text(&self) -> String {
        let path_str = self
            .file_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "[Новый несохранённый файл]".to_string());

        let line_count = self.line_count();
        format!(
            " Файл: {}   |   Строк: {}   |   Кодировка: {}",
            path_str, line_count, self.encoding
        )
    }

    /// Полная строка состояния по ТЗ: путь к открытому файлу, количество строк,
    /// кодировка (`UTF-8`) и текущие координаты курсора (`Стр`, `Стб`).
    /// Если путь слишком длинный для текущей ширины окна (`max_path_chars`),
    /// аккуратно сокращает его среднюю часть (`...`), сохраняя видимыми кодировку и координаты.
    pub fn status_bar_line(&self, line: usize, column: usize, max_path_chars: usize) -> String {
        let raw_path = self
            .file_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "[Новый несохранённый файл]".to_string());
        let shown_path = compact_path_middle(&raw_path, max_path_chars);
        format!(
            " Файл: {}   |   Строк: {}   |   Кодировка: {}   |   Стр: {}, Стб: {}",
            shown_path,
            self.line_count(),
            self.encoding,
            line,
            column
        )
    }

    /// Подсчитывает количество строк в текущем тексте (минимум 1 строка даже для пустого файла).
    pub fn line_count(&self) -> usize {
        if self.current_content.is_empty() {
            1
        } else {
            self.current_content.split('\n').count()
        }
    }

    /// Переключает точку останова и возвращает `true`, если она стала активной.
    pub fn toggle_breakpoint(&mut self, line: usize) -> bool {
        if line == 0 {
            return false;
        }
        if !self.breakpoints.insert(line) {
            self.breakpoints.remove(&line);
            false
        } else {
            true
        }
    }

    /// Возвращает точки останова по возрастанию для панели информации.
    pub fn sorted_breakpoints(&self) -> Vec<usize> {
        let mut lines: Vec<_> = self.breakpoints.iter().copied().collect();
        lines.sort_unstable();
        lines
    }

    /// Удаляет точки останова, оказавшиеся за концом документа после правок.
    pub fn clamp_breakpoints(&mut self, total_lines: usize) {
        let last_line = total_lines.max(1);
        self.breakpoints
            .retain(|line| *line >= 1 && *line <= last_line);
    }
}

/// Аккуратно сокращает середину сверхдлинного пути (`C:\Users\...\ideeditor\src\main.rs`),
/// сохраняя начало пути и имя файла в конце.
fn compact_path_middle(path: &str, max_chars: usize) -> String {
    let total = path.chars().count();
    if total <= max_chars {
        return path.to_string();
    }
    let budget = max_chars.max(12);
    let ellipsis = "...";
    let keep = budget.saturating_sub(ellipsis.len());
    let head_len = (keep * 2 / 5).max(3);
    let tail_len = keep.saturating_sub(head_len).max(5);
    let head: String = path.chars().take(head_len).collect();
    let tail: String = path.chars().skip(total.saturating_sub(tail_len)).collect();
    format!("{head}{ellipsis}{tail}")
}

/// Переносит маркеры в сохранившемся тексте до и после изменённого диапазона.
fn move_breakpoints(breakpoints: &mut HashSet<usize>, old: &str, new: &str) {
    let prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(old, new)| old == new)
        .count();
    let suffix = old.as_bytes()[prefix..]
        .iter()
        .rev()
        .zip(new.as_bytes()[prefix..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    // Считаем только ASCII-переводы строк, поэтому границы срезов могут быть внутри UTF-8.
    let line_breaks = |bytes: &[u8]| bytes.iter().filter(|&&byte| byte == b'\n').count();
    let old_breaks = line_breaks(&old.as_bytes()[prefix..old.len() - suffix]);
    let new_breaks = line_breaks(&new.as_bytes()[prefix..new.len() - suffix]);
    if old_breaks == new_breaks {
        return;
    }
    let start_line = line_breaks(&old.as_bytes()[..prefix]) + 1;
    let end_line = start_line + old_breaks;
    let starts_in_line = old.as_bytes()[..prefix]
        .iter()
        .rev()
        .take_while(|&&byte| byte != b'\n')
        .any(|byte| !byte.is_ascii_whitespace());
    *breakpoints = breakpoints
        .iter()
        .copied()
        .filter_map(|line| {
            if line < start_line || (line == start_line && starts_in_line) {
                Some(line)
            } else if line >= end_line {
                Some(line - old_breaks + new_breaks)
            } else {
                None
            }
        })
        .collect();
}

/// Менеджер всех открытых документов (модель многовкладочного редактора).
#[derive(Debug, Default)]
pub struct Workspace {
    documents: Vec<Document>,
    active_doc_id: Option<usize>,
    next_id: usize,
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            documents: Vec::new(),
            active_doc_id: None,
            next_id: 1,
        }
    }

    /// Находит наименьший свободный номер 1, 2, 3... среди открытых вкладок «Без имени».
    fn next_free_untitled_num(&self) -> usize {
        (1..)
            .find(|candidate| {
                !self
                    .documents
                    .iter()
                    .any(|d| d.file_path.is_none() && d.untitled_num == *candidate)
            })
            .unwrap_or(1)
    }

    /// Создаёт новую пустую вкладку и делает её активной.
    pub fn create_empty_doc(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let untitled_num = self.next_free_untitled_num();
        self.documents.push(Document::new_empty(id, untitled_num));
        self.active_doc_id = Some(id);
        id
    }

    /// Открывает файл с диска (или переключается на уже открытую вкладку с тем же путём).
    /// Возвращает `(id_документа, была_ли_создана_новая_вкладка)`.
    pub fn open_doc(&mut self, path: impl AsRef<Path>) -> Result<(usize, bool), String> {
        let target_path = path.as_ref();

        // Один файл может быть открыт через разные пути (например, через `..` или ссылку).
        if let Some(existing) = self.find_by_path(target_path, None) {
            let id = existing.id;
            self.active_doc_id = Some(id);
            return Ok((id, false));
        }

        let id = self.next_id;
        let doc = Document::open_from_path(id, target_path)?;
        self.next_id += 1;
        self.documents.push(doc);
        self.active_doc_id = Some(id);
        Ok((id, true))
    }

    /// Не позволяет одному документу перезаписать файл, открытый в другой вкладке.
    pub fn save_doc_as(&mut self, id: usize, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        if let Some(existing) = self.find_by_path(path, Some(id)) {
            return Err(format!(
                "Файл «{}» уже открыт во вкладке «{}». Закройте её или выберите другое имя.",
                path.display(),
                existing.display_name(),
            ));
        }
        self.get_mut(id)
            .ok_or_else(|| "Документ для сохранения не найден".to_string())?
            .save_as(path)
    }

    fn find_by_path(&self, path: &Path, except_id: Option<usize>) -> Option<&Document> {
        let mut candidates = self
            .documents
            .iter()
            .filter(|doc| Some(doc.id) != except_id)
            .filter_map(|doc| doc.file_path.as_deref().map(|candidate| (doc, candidate)));
        let canonical = fs::canonicalize(path).ok();
        candidates.find_map(|(doc, candidate)| {
            (candidate == path
                || canonical.as_ref().is_some_and(|target| {
                    fs::canonicalize(candidate).is_ok_and(|resolved| resolved == *target)
                }))
            .then_some(doc)
        })
    }

    /// Возвращает ссылку для чтения на документ по `id`.
    pub fn get(&self, id: usize) -> Option<&Document> {
        self.documents.iter().find(|d| d.id == id)
    }

    /// Возвращает изменяемую ссылку на документ по `id`.
    pub fn get_mut(&mut self, id: usize) -> Option<&mut Document> {
        self.documents.iter_mut().find(|d| d.id == id)
    }

    /// Возвращает ссылку на текущий активный документ.
    pub fn active_doc(&self) -> Option<&Document> {
        let id = self.active_doc_id?;
        self.get(id)
    }

    /// Возвращает изменяемую ссылку на текущий активный документ.
    pub fn active_doc_mut(&mut self) -> Option<&mut Document> {
        let id = self.active_doc_id?;
        self.get_mut(id)
    }

    /// Устанавливает активный документ по `id`.
    pub fn set_active(&mut self, id: usize) {
        if self.documents.iter().any(|d| d.id == id) {
            self.active_doc_id = Some(id);
        }
    }

    /// Закрывает документ по `id` и выбирает соседнюю вкладку активной.
    pub fn close_doc(&mut self, id: usize) {
        if let Some(pos) = self.documents.iter().position(|d| d.id == id) {
            self.documents.remove(pos);
            if self.active_doc_id == Some(id) {
                let fallback_idx = pos.saturating_sub(1);
                self.active_doc_id = self.documents.get(fallback_idx).map(|d| d.id);
            }
        }
    }

    /// Список всех открытых документов.
    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// Проверяет, есть ли хотя бы одна вкладка с несохранёнными изменениями.
    pub fn has_unsaved_changes(&self) -> bool {
        self.documents.iter().any(|d| d.is_dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_flag_tracks_modifications_accurately() {
        let mut doc = Document::new_empty(1, 1);
        assert!(!doc.is_dirty);
        assert_eq!(doc.tab_title(), "Без имени 1");

        doc.update_text("fn main() {}".to_string());
        assert!(doc.is_dirty);
        assert_eq!(doc.tab_title(), "Без имени 1 *");
        assert!(doc.window_title().starts_with('*'));

        // Если вернули исходный текст — звёздочка пропадает
        doc.update_text(String::new());
        assert!(!doc.is_dirty);
    }

    #[test]
    fn untitled_numbers_are_reused_when_tabs_close() {
        let mut ws = Workspace::new();
        let id1 = ws.create_empty_doc();
        let id2 = ws.create_empty_doc();
        assert_eq!(
            ws.get(id1).map(|d| d.tab_title()).as_deref(),
            Some("Без имени 1")
        );
        assert_eq!(
            ws.get(id2).map(|d| d.tab_title()).as_deref(),
            Some("Без имени 2")
        );

        ws.close_doc(id1);
        let id3 = ws.create_empty_doc();
        assert_ne!(id1, id3); // внутренний ID уникален
        assert_eq!(
            ws.get(id3).map(|d| d.tab_title()).as_deref(),
            Some("Без имени 1")
        );
    }

    #[test]
    fn save_and_open_roundtrip_works_without_panic() {
        let temp_path = std::env::temp_dir().join("ideeditor_step1_test.txt");
        let mut doc = Document::new_empty(1, 1);
        doc.update_text("Привет, Rust!\nВторая строка".to_string());
        assert_eq!(doc.line_count(), 2);

        doc.save_as(&temp_path).expect("Файл должен сохраниться");
        assert!(!doc.is_dirty);

        let loaded = Document::open_from_path(2, &temp_path).expect("Файл должен открыться");
        assert_eq!(loaded.current_content, "Привет, Rust!\nВторая строка");
        assert!(!loaded.is_dirty);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn opening_nonexistent_file_returns_err_instead_of_panic() {
        let result = Document::open_from_path(1, "nonexistent_dir_12345/missing.rs");
        assert!(result.is_err());
    }

    #[test]
    fn rejects_nul_bytes_in_otherwise_valid_utf8_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("nul.txt");
        let content = b"before\0after";
        fs::write(&path, content).unwrap();
        let mut workspace = Workspace::new();
        assert!(workspace.open_doc(&path).is_err());
        assert!(workspace.documents().is_empty());
        assert_eq!(fs::read(path).unwrap(), content);
    }

    #[test]
    fn breakpoints_follow_lines_after_insertion_deletion_and_undo() {
        let mut doc = Document::new_empty(1, 1);
        let original = "fn main() {\n    print();\n    finish();\n}\n";
        let inserted = "fn main() {\n    // ввод\n    print();\n    finish();\n}\n";
        doc.update_text(original.into());
        doc.toggle_breakpoint(2);
        doc.toggle_breakpoint(3);
        doc.update_text(inserted.into());
        assert_eq!(doc.sorted_breakpoints(), vec![3, 4]);
        doc.update_text(original.into());
        assert_eq!(doc.sorted_breakpoints(), vec![2, 3]);
        doc.update_text("fn main() {\n    finish();\n}\n".into());
        assert_eq!(doc.sorted_breakpoints(), vec![2]);
    }

    #[test]
    fn breakpoints_toggle_sort_and_clamp() {
        let mut doc = Document::new_empty(1, 1);
        assert!(doc.toggle_breakpoint(8));
        assert!(doc.toggle_breakpoint(2));
        assert!(!doc.toggle_breakpoint(8));
        assert!(!doc.toggle_breakpoint(0));
        assert_eq!(doc.sorted_breakpoints(), vec![2]);

        doc.toggle_breakpoint(12);
        doc.clamp_breakpoints(5);
        assert_eq!(doc.sorted_breakpoints(), vec![2]);
    }

    #[test]
    fn status_bar_line_displays_path_lines_utf8_and_cursor_coordinates() {
        let mut doc = Document::new_empty(1, 1);
        let empty_status = doc.status_bar_line(1, 1, 68);
        assert!(empty_status.contains("[Новый несохранённый файл]"));
        assert!(empty_status.contains("Строк: 1"));
        assert!(empty_status.contains("Кодировка: UTF-8"));
        assert!(empty_status.contains("Стр: 1, Стб: 1"));

        doc.file_path = Some(PathBuf::from("src/main.rs"));
        doc.update_text("fn main() {\n    println!(\"hi\");\n}".to_string());
        let file_status = doc.status_bar_line(2, 5, 68);
        assert!(file_status.contains("src/main.rs"));
        assert!(file_status.contains("Строк: 3"));
        assert!(file_status.contains("Кодировка: UTF-8"));
        assert!(file_status.contains("Стр: 2, Стб: 5"));

        // При очень длинном пути и узком окне середина пути сокращается через `...`,
        // но имя файла, кодировка UTF-8 и координаты курсора остаются на месте.
        doc.file_path = Some(PathBuf::from(
            "/very/deeply/nested/university/workspace/project/ideeditor/src/ui/bottom_panel.rs",
        ));
        let compact = doc.status_bar_line(14, 9, 28);
        assert!(compact.contains("..."));
        assert!(compact.contains("bottom_panel.rs"));
        assert!(compact.contains("Кодировка: UTF-8"));
        assert!(compact.contains("Стр: 14, Стб: 9"));
    }
}
