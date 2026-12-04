use crate::{
    model::{
        analyzer::{SearchMatch, SearchQuery},
        runner::{CompilerDiagnostic, DiagnosticSeverity, RunOutput},
        style_config::EditorStyleConfig,
    },
    ui::{
        editor_tab::AppMsg,
        theme::{
            configure_frameless_os_window, contain_wheel_scroll, draw_frameless_window_border,
            fltk_rgb, guard_wheel_outside, style_button,
        },
        titlebar::{CustomTitleBar, TITLEBAR_HEIGHT},
    },
};
use fltk::{
    app,
    browser::HoldBrowser,
    button::{Button, CheckButton},
    enums::{Align, CallbackTrigger, Font, FrameType, Key},
    frame::Frame,
    group::{Flex, FlexType, Group},
    input::Input,
    prelude::*,
    window::Window,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub const BOTTOM_PANEL_HEIGHT: i32 = 210;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationTarget {
    pub file: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceDecision {
    Replace,
    Skip,
    ReplaceAll,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelMode {
    Search,
    Info,
}

/// Нижняя панель: поиск/замена, брейкпоинты, логи и консоль компилятора.
pub struct BottomPanel {
    pub root: Flex,
    mode: PanelMode,
    search_pane: Flex,
    info_pane: Flex,
    search_mode_button: Button,
    info_mode_button: Button,
    reveal_error: bool,
    close_button: Button,
    find_input: Input,
    replace_input: Input,
    regex_check: CheckButton,
    case_check: CheckButton,
    find_button: Button,
    next_button: Button,
    replace_button: Button,
    replace_all_button: Button,
    search_status: Frame,
    search_browser: HoldBrowser,
    search_matches: Vec<SearchMatch>,
    search_context: Option<(usize, u64, SearchQuery)>,
    current_match: Option<usize>,
    info_summary: Frame,
    breakpoint_browser: HoldBrowser,
    breakpoint_lines: Vec<usize>,
    breakpoint_browser_initialized: bool,
    console_browser: HoldBrowser,
    console_targets: Vec<Option<NavigationTarget>>,
    labels: Vec<Frame>,
}

impl BottomPanel {
    pub fn new(cfg: &EditorStyleConfig, sender: app::Sender<AppMsg>) -> Self {
        let mut labels = Vec::new();
        let mut root = Flex::default().with_type(FlexType::Column);
        root.set_frame(FrameType::FlatBox);
        root.set_pad(4);

        let mut header = Flex::default().with_type(FlexType::Row);
        header.set_margins(8, 4, 8, 2);
        header.set_pad(6);

        let mut search_mode_button = Button::default().with_label("Поиск / замена");
        search_mode_button.set_tooltip("Открыть поиск и замену (Ctrl+F)");
        search_mode_button.emit(sender, AppMsg::ShowSearchPanel);
        header.fixed(&search_mode_button, 132);

        let mut info_mode_button = Button::default().with_label("Инфо / Вывод");
        info_mode_button.set_tooltip(
            "Режим информации: координаты курсора, точки останова, логи и вывод сборки",
        );
        info_mode_button.emit(sender, AppMsg::ShowInfoPanel);
        header.fixed(&info_mode_button, 118);

        let _header_spacer = Frame::default();

        let mut close_button = Button::default().with_label("×");
        close_button.set_tooltip("Скрыть нижнюю панель (Ctrl+J)");
        close_button.emit(sender, AppMsg::HideBottomPanel);
        header.fixed(&close_button, 34);

        header.end();
        root.fixed(&header, 34);

        let mut content = Group::default();

        let mut search_pane = Flex::new(content.x(), content.y(), content.w(), content.h(), None)
            .with_type(FlexType::Column);
        search_pane.set_margins(8, 2, 8, 6);
        search_pane.set_pad(5);

        // Поля и кнопки разделены на две строки, чтобы все действия оставались
        // видимыми даже при открытой боковой панели и небольшой ширине окна.
        let mut search_fields = Flex::default().with_type(FlexType::Row);
        search_fields.set_pad(6);

        let mut find_label = Frame::default().with_label("Найти:");
        find_label.set_align(Align::Right | Align::Inside);
        search_fields.fixed(&find_label, 52);
        labels.push(find_label);

        let mut find_input = Input::default();
        find_input.set_trigger(CallbackTrigger::Changed | CallbackTrigger::EnterKeyAlways);
        find_input.set_callback(move |_| {
            sender.send(match app::event_key() {
                Key::Enter | Key::KPEnter => AppMsg::SearchFind,
                _ => AppMsg::SearchQueryChanged,
            });
        });

        let mut replace_label = Frame::default().with_label("Заменить на:");
        replace_label.set_align(Align::Right | Align::Inside);
        search_fields.fixed(&replace_label, 94);
        labels.push(replace_label);

        let replace_input = Input::default();

        let mut regex_check = CheckButton::default().with_label("Regex");
        regex_check.clear_visible_focus();
        regex_check.set_tooltip("Использовать регулярное выражение");
        regex_check.emit(sender, AppMsg::SearchQueryChanged);
        search_fields.fixed(&regex_check, 72);

        let mut case_check = CheckButton::default().with_label("Aa");
        case_check.clear_visible_focus();
        case_check.set_tooltip("Учитывать регистр");
        case_check.set_value(true);
        case_check.emit(sender, AppMsg::SearchQueryChanged);
        search_fields.fixed(&case_check, 48);

        search_fields.end();
        search_pane.fixed(&search_fields, 30);

        let mut search_actions = Flex::default().with_type(FlexType::Row);
        search_actions.set_pad(7);
        let _action_spacer = Frame::default();

        let mut find_button = Button::default().with_label("Найти");
        find_button.emit(sender, AppMsg::SearchFind);
        search_actions.fixed(&find_button, 88);

        let mut next_button = Button::default().with_label("След.");
        next_button.emit(sender, AppMsg::SearchNext);
        search_actions.fixed(&next_button, 82);

        let mut replace_button = Button::default().with_label("Заменить");
        replace_button.emit(sender, AppMsg::SearchReplace);
        search_actions.fixed(&replace_button, 104);

        let mut replace_all_button = Button::default().with_label("Заменить все");
        replace_all_button.emit(sender, AppMsg::SearchReplaceAll);
        search_actions.fixed(&replace_all_button, 126);

        search_actions.end();
        search_pane.fixed(&search_actions, 32);

        let mut search_status =
            Frame::default().with_label("Введите строку или регулярное выражение");
        search_status.set_align(Align::Left | Align::Inside | Align::Wrap);
        search_status.set_label_size(11);
        search_pane.fixed(&search_status, 30);

        let mut search_browser = HoldBrowser::default();
        search_browser.set_frame(FrameType::FlatBox);
        search_browser.set_text_size(13);
        guard_wheel_outside(&mut search_browser);
        search_browser.set_callback(move |_| sender.send(AppMsg::SearchResultChosen));

        search_pane.end();

        let mut info_pane = Flex::new(content.x(), content.y(), content.w(), content.h(), None)
            .with_type(FlexType::Column);
        info_pane.set_margins(8, 2, 8, 6);
        info_pane.set_pad(5);

        let mut info_summary =
            Frame::default().with_label("Строка: 1, Колонка: 1 | Активных точек останова: 0");
        info_summary.set_align(Align::Left | Align::Inside);
        info_summary.set_label_font(Font::HelveticaBold);
        info_summary.set_label_size(12);
        info_pane.fixed(&info_summary, 20);

        let mut info_row = Flex::default().with_type(FlexType::Row);
        info_row.set_pad(8);

        let mut breakpoint_col = Flex::default().with_type(FlexType::Column);
        breakpoint_col.set_pad(3);
        let mut breakpoint_label = Frame::default().with_label("BREAKPOINTS");
        breakpoint_label.set_align(Align::Left | Align::Inside);
        breakpoint_label.set_label_font(Font::HelveticaBold);
        breakpoint_label.set_label_size(11);
        labels.push(breakpoint_label.clone());
        breakpoint_col.fixed(&breakpoint_label, 18);

        let mut breakpoint_browser = HoldBrowser::default();
        breakpoint_browser.set_frame(FrameType::FlatBox);
        breakpoint_browser.set_text_size(13);
        guard_wheel_outside(&mut breakpoint_browser);
        breakpoint_browser.set_callback(move |_| sender.send(AppMsg::BreakpointItemChosen));
        breakpoint_col.end();
        contain_wheel_scroll(&mut breakpoint_col);
        info_row.fixed(&breakpoint_col, 210);

        let mut console_col = Flex::default().with_type(FlexType::Column);
        console_col.set_pad(3);
        let mut console_label = Frame::default().with_label("ЛОГИ И КОНСОЛЬ СБОРКИ");
        console_label.set_align(Align::Left | Align::Inside);
        console_label.set_label_font(Font::HelveticaBold);
        console_label.set_label_size(11);
        labels.push(console_label.clone());
        console_col.fixed(&console_label, 18);

        let mut console_browser = HoldBrowser::default();
        console_browser.set_frame(FrameType::FlatBox);
        console_browser.set_text_size(12);
        guard_wheel_outside(&mut console_browser);
        console_browser.set_callback(move |_| sender.send(AppMsg::ConsoleItemChosen));
        console_col.end();
        contain_wheel_scroll(&mut console_col);

        info_row.end();
        info_pane.end();
        info_pane.hide();

        content.end();
        {
            let mut search_resize = search_pane.clone();
            let mut info_resize = info_pane.clone();
            content.resize_callback(move |_group, x, y, w, h| {
                search_resize.resize(x, y, w, h);
                search_resize.layout();
                info_resize.resize(x, y, w, h);
                info_resize.layout();
            });
        }

        root.end();
        contain_wheel_scroll(&mut root);

        let mut panel = Self {
            root,
            mode: PanelMode::Search,
            search_pane,
            info_pane,
            search_mode_button,
            info_mode_button,
            reveal_error: false,
            close_button,
            find_input,
            replace_input,
            regex_check,
            case_check,
            find_button,
            next_button,
            replace_button,
            replace_all_button,
            search_status,
            search_browser,
            search_matches: Vec::new(),
            search_context: None,
            current_match: None,
            info_summary,
            breakpoint_browser,
            breakpoint_lines: Vec::new(),
            breakpoint_browser_initialized: false,
            console_browser,
            console_targets: Vec::new(),
            labels,
        };
        panel.apply_theme(cfg);
        panel.append_log("Микро-IDE готова к работе.", None);
        panel
    }

    pub fn report_error(&mut self, error: &str) {
        self.reveal_error = true;
        self.append_log(&format!("ОШИБКА: {error}"), None);
    }

    pub fn take_error_reveal_request(&mut self) -> bool {
        std::mem::take(&mut self.reveal_error)
    }

    pub fn show_search_mode(&mut self) {
        self.mode = PanelMode::Search;
        self.info_pane.hide();
        self.search_pane.show();
        self.search_pane.layout();
        let _ = self.find_input.take_focus();
        self.root.redraw();
    }

    pub fn show_info_mode(&mut self) {
        self.mode = PanelMode::Info;
        self.search_pane.hide();
        self.info_pane.show();
        self.info_pane.layout();
        if self.console_browser.size() <= 6 {
            self.console_browser.set_position(0);
        }
        self.root.redraw();
    }

    pub fn search_query(&self) -> SearchQuery {
        SearchQuery {
            pattern: self.find_input.value(),
            use_regex: self.regex_check.value(),
            case_sensitive: self.case_check.value(),
        }
    }

    pub fn replacement_text(&self) -> String {
        self.replace_input.value()
    }

    pub fn search_match_count(&self) -> usize {
        self.search_matches.len()
    }

    pub fn set_search_results(&mut self, matches: Vec<SearchMatch>) {
        self.search_matches = matches;
        self.current_match = None;
        self.search_browser.clear();

        for found in &self.search_matches {
            self.search_browser.add(&escape_browser_text(&format!(
                "стр. {:>4}, стб. {:>3}  │ {}",
                found.line,
                found.col,
                found.line_text.trim()
            )));
        }

        if self.search_matches.is_empty() {
            self.search_status.set_label("Совпадений не найдено");
        } else {
            self.search_status.set_label(&format!(
                "Найдено совпадений: {}. Нажмите «След.» для перехода.",
                self.search_matches.len()
            ));
        }
        self.search_browser.redraw();
    }

    pub fn set_search_error(&mut self, message: &str) {
        self.search_matches.clear();
        self.current_match = None;
        self.search_browser.clear();

        let regex_detail = message
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| line.starts_with("error:"))
            .map(|line| line.trim_start_matches("error:").trim());
        let compact = regex_detail
            .map(|detail| format!("Ошибка Regex: {}", detail))
            .unwrap_or_else(|| message.lines().map(str::trim).collect::<Vec<_>>().join(" "));
        self.search_status.set_label(&compact);
        self.search_status.redraw();
    }

    pub fn selected_search_match(&mut self) -> Option<SearchMatch> {
        let selected = self.search_browser.value();
        if selected <= 0 {
            return self
                .current_match
                .and_then(|index| self.search_matches.get(index).cloned());
        }
        let index = (selected - 1) as usize;
        self.current_match = Some(index);
        self.search_matches.get(index).cloned()
    }

    pub fn set_search_context(&mut self, doc_id: usize, revision: u64, query: SearchQuery) {
        self.search_context = Some((doc_id, revision, query));
    }

    /// Сбрасывает устаревшие результаты и возвращает ID вкладки для снятия подсветки.
    pub fn invalidate_search_context(&mut self, active: Option<(usize, u64)>) -> Option<usize> {
        let (doc_id, revision, query) = self.search_context.as_ref()?;
        if active == Some((*doc_id, *revision)) && *query == self.search_query() {
            return None;
        }
        let doc_id = *doc_id;
        self.search_context = None;
        self.search_matches.clear();
        self.current_match = None;
        self.search_browser.clear();
        self.search_browser.set_position(0);
        self.search_status
            .set_label("Нажмите «Найти» для обновления результатов");
        self.search_browser.redraw();
        self.search_status.redraw();
        Some(doc_id)
    }

    pub fn next_search_match(&mut self) -> Option<SearchMatch> {
        if self.search_matches.is_empty() {
            return None;
        }
        let next = self
            .current_match
            .map(|index| (index + 1) % self.search_matches.len())
            .unwrap_or(0);
        self.current_match = Some(next);
        self.search_browser.select((next + 1) as i32);
        if self.search_browser.h() <= 24 || self.search_matches.len() <= 3 {
            self.search_browser.set_position(0);
        } else {
            self.search_browser.middle_line((next + 1) as i32);
        }
        self.search_status.set_label(&format!(
            "Совпадение {} из {}",
            next + 1,
            self.search_matches.len()
        ));
        self.search_matches.get(next).cloned()
    }

    pub fn is_info_mode(&self) -> bool {
        self.mode == PanelMode::Info
    }

    pub fn update_info(&mut self, line: usize, column: usize, breakpoints: &[usize]) {
        self.info_summary.set_label(&format!(
            "Строка: {}, Колонка: {} | Активных точек останова: {}",
            line,
            column,
            breakpoints.len()
        ));
        self.info_summary.redraw();

        if !self.breakpoint_browser_initialized || self.breakpoint_lines != breakpoints {
            self.breakpoint_browser_initialized = true;
            self.breakpoint_lines = breakpoints.to_vec();
            self.breakpoint_browser.clear();
            self.breakpoint_browser.set_position(0);
            if breakpoints.is_empty() {
                self.breakpoint_browser.add("  Точек останова нет");
                self.breakpoint_browser.deactivate();
            } else {
                self.breakpoint_browser.activate();
                for line in breakpoints {
                    self.breakpoint_browser
                        .add(&format!("  ●  Строка {}", line));
                }
            }
            self.breakpoint_browser.redraw();
        }
    }

    pub fn selected_breakpoint_line(&self) -> Option<usize> {
        let selected = self.breakpoint_browser.value();
        if selected <= 0 {
            return None;
        }
        self.breakpoint_lines.get((selected - 1) as usize).copied()
    }

    pub fn clear_console(&mut self) {
        self.console_browser.clear();
        self.console_browser.set_position(0);
        self.console_targets.clear();
    }

    pub fn append_log(&mut self, text: &str, target: Option<NavigationTarget>) {
        for (index, line) in text.lines().enumerate() {
            self.console_browser.add(&escape_browser_text(line));
            self.console_targets
                .push(if index == 0 { target.clone() } else { None });
        }
        if text.is_empty() {
            self.console_browser.add("");
            self.console_targets.push(target);
        }
        let total = self.console_browser.size();
        if self.console_browser.h() <= 24 || total <= 6 {
            self.console_browser.set_position(0);
        } else {
            self.console_browser.bottom_line(total);
        }
        self.console_browser.redraw();
    }

    pub fn set_run_output(&mut self, output: &RunOutput) {
        self.clear_console();
        let state = if output.timed_out {
            "⏱ Процесс остановлен по тайм-ауту"
        } else if output.success {
            "✓ Сборка и запуск завершены успешно"
        } else {
            "✗ Сборка или запуск завершились с ошибкой"
        };
        self.append_log(state, None);
        let exit_code_str = match output.status_code {
            Some(code) => code.to_string(),
            None => "прерван".to_string(),
        };
        self.append_log(
            &format!(
                "Код возврата: {} | Время: {} мс",
                exit_code_str, output.duration_ms
            ),
            None,
        );
        if !output.diagnostics.is_empty() {
            self.append_log("── кликабельные диагностики ──", None);
            for diagnostic in &output.diagnostics {
                self.append_diagnostic(diagnostic);
            }
        }

        let stdout_clean = output.stdout.trim_end_matches(['\r', '\n']);
        if !stdout_clean.is_empty() {
            self.append_log("\n── stdout ──", None);
            self.append_log(stdout_clean, None);
        }
        let stderr_clean = output.stderr.trim_end_matches(['\r', '\n']);
        if !stderr_clean.is_empty() {
            self.append_log("\n── stderr ──", None);
            self.append_log(stderr_clean, None);
        }
        self.append_log(&format!("\n── команда ──\n{}", output.command), None);
        self.console_browser.top_line(1);
    }

    pub fn selected_console_target(&self) -> Option<NavigationTarget> {
        let selected = self.console_browser.value();
        if selected <= 0 {
            return None;
        }
        self.console_targets
            .get((selected - 1) as usize)
            .and_then(Clone::clone)
    }

    pub fn console_scroll_position(&self) -> i32 {
        self.console_browser.position()
    }

    pub fn set_console_top_line(&mut self, line: i32) {
        self.console_browser.top_line(line);
    }

    pub fn apply_theme(&mut self, cfg: &EditorStyleConfig) {
        let chrome = cfg.chrome_palette();
        let panel = fltk_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
        let surface = fltk_rgb(
            chrome.surface_bg.0,
            chrome.surface_bg.1,
            chrome.surface_bg.2,
        );
        let text = fltk_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);
        let muted = fltk_rgb(chrome.muted_fg.0, chrome.muted_fg.1, chrome.muted_fg.2);
        let accent = fltk_rgb(
            chrome.accent_rgb.0,
            chrome.accent_rgb.1,
            chrome.accent_rgb.2,
        );

        self.root.set_color(panel);
        self.search_pane.set_color(panel);
        self.info_pane.set_color(panel);
        for label in &mut self.labels {
            label.set_label_color(muted);
        }
        self.search_status.set_label_color(muted);
        self.info_summary.set_label_color(text);

        for button in [
            &mut self.search_mode_button,
            &mut self.info_mode_button,
            &mut self.close_button,
            &mut self.find_button,
            &mut self.next_button,
            &mut self.replace_button,
            &mut self.replace_all_button,
        ] {
            style_button(button, cfg);
        }

        for input in [&mut self.find_input, &mut self.replace_input] {
            input.set_frame(FrameType::FlatBox);
            input.set_color(surface);
            input.set_text_color(text);
            input.set_cursor_color(text);
            input.set_selection_color(accent);
        }

        let neon = fltk_rgb(chrome.neon_rgb.0, chrome.neon_rgb.1, chrome.neon_rgb.2);
        for check in [&mut self.regex_check, &mut self.case_check] {
            check.set_color(surface);
            check.set_selection_color(neon);
            check.set_label_color(text);
        }

        for browser in [
            &mut self.search_browser,
            &mut self.breakpoint_browser,
            &mut self.console_browser,
        ] {
            browser.set_color(surface);
            browser.set_label_color(text);
            browser.set_selection_color(accent);
        }
        self.root.redraw();
    }

    fn append_diagnostic(&mut self, diagnostic: &CompilerDiagnostic) {
        let severity = match diagnostic.severity {
            DiagnosticSeverity::Error => "ОШИБКА",
            DiagnosticSeverity::Warning => "ПРЕДУПРЕЖДЕНИЕ",
            DiagnosticSeverity::Note => "ПРИМЕЧАНИЕ",
        };
        let file = diagnostic
            .file
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "текущий файл".to_string());
        let message = format!(
            "{}: {}:{}:{} — {}",
            severity, file, diagnostic.line, diagnostic.column, diagnostic.message
        );
        self.append_log(
            &message,
            Some(NavigationTarget {
                file: diagnostic.file.clone(),
                line: diagnostic.line,
                column: diagnostic.column,
            }),
        );
    }
}

/// Кастомное безрамочное подтверждение замены, обязательное по заданию ЛР №6.
pub fn confirm_replace_dialog(
    match_count: usize,
    prefer_replace_all: bool,
    cfg: &EditorStyleConfig,
) -> ReplaceDecision {
    Group::set_current(None::<&Group>);
    let chrome = cfg.chrome_palette();
    let panel = fltk_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
    let text = fltk_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);

    let mut window = Window::default()
        .with_size(650, 205)
        .with_label("Подтверждение замены")
        .center_screen();
    window.set_border(false);
    window.set_color(panel);
    window.make_modal(true);

    let result = Rc::new(RefCell::new(ReplaceDecision::Cancel));
    let mut outer = Flex::default_fill().with_type(FlexType::Column);
    outer.set_margins(1, 1, 1, 1);

    let mut close_window = window.clone();
    let titlebar = CustomTitleBar::new(
        &window,
        "Подтверждение замены",
        cfg,
        false,
        move || close_window.hide(),
        |_bar| {},
    );
    outer.fixed(&titlebar.bar, TITLEBAR_HEIGHT);

    let mut body = Flex::default().with_type(FlexType::Column);
    body.set_margins(18, 14, 18, 14);
    body.set_pad(14);

    let prompt = if prefer_replace_all {
        format!(
            "Найдено совпадений: {}. Подтвердите массовую замену («Заменить все») или выберите другое действие.",
            match_count
        )
    } else {
        format!(
            "Найдено совпадений: {}. Выберите действие для текущего совпадения.",
            match_count
        )
    };
    let mut message = Frame::default().with_label(&prompt);
    message.set_align(Align::Left | Align::Inside | Align::Wrap);
    message.set_label_color(text);

    let mut buttons = Flex::default().with_type(FlexType::Row);
    buttons.set_pad(8);
    let mut replace = Button::default().with_label("Заменить");
    let mut skip = Button::default().with_label("Пропустить");
    let mut replace_all = Button::default().with_label("Заменить все");
    let mut cancel = Button::default().with_label("Отмена");
    for button in [&mut replace, &mut skip, &mut replace_all, &mut cancel] {
        style_button(button, cfg);
    }
    buttons.fixed(&replace, 130);
    buttons.fixed(&skip, 130);
    buttons.fixed(&replace_all, 145);
    buttons.fixed(&cancel, 115);
    buttons.end();
    body.fixed(&buttons, 36);

    body.end();
    outer.end();
    window.end();

    let cfg_border = cfg.clone();
    window.draw(move |win| {
        win.draw_children();
        draw_frameless_window_border(win.w(), win.h(), &cfg_border);
    });

    let mut focus_btn = if prefer_replace_all {
        replace_all.clone()
    } else {
        replace.clone()
    };

    for (mut button, decision) in [
        (replace, ReplaceDecision::Replace),
        (skip, ReplaceDecision::Skip),
        (replace_all, ReplaceDecision::ReplaceAll),
        (cancel, ReplaceDecision::Cancel),
    ] {
        let result = Rc::clone(&result);
        let mut win = window.clone();
        button.set_callback(move |_| {
            *result.borrow_mut() = decision;
            win.hide();
        });
    }

    window.show();
    configure_frameless_os_window(&window, false);
    let _ = focus_btn.take_focus();
    while window.shown() {
        app::wait();
    }

    *result.borrow()
}

fn escape_browser_text(text: &str) -> String {
    text.replace('@', "@@")
}
