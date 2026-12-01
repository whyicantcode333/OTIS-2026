use fltk::{
    app,
    dialog::{FileDialog, FileDialogAction, FileDialogOptions, FileDialogType},
    draw,
    enums::{Align, Color, Event, FrameType, Key, Shortcut},
    frame::Frame,
    group::{Flex, FlexType, Tabs, TabsOverflow},
    menu::{MenuBar, MenuFlag},
    prelude::*,
    window::Window,
};
use ideeditor::{
    model::{
        analyzer::{SearchMatch, extract_symbols, find_all_matches, replace_all, replace_single},
        async_highlighter::{BackgroundHighlighter, HighlightRequest},
        document::Workspace,
        formatter::format_rust_code,
        history::TextEditCommand,
        runner::{BackgroundRunner, RunOutput, RunRequest, find_cargo_manifest},
        style_config::{
            DEFAULT_CONFIG_FILENAME, EditorStyleConfig, ThemePreset, TokenStyleRule, UiSkin,
        },
    },
    ui::{
        bottom_panel::{
            BOTTOM_PANEL_HEIGHT, BottomPanel, NavigationTarget, ReplaceDecision,
            confirm_replace_dialog,
        },
        color_picker::{confirm_unsaved_dialog, pick_color_dialog},
        editor_tab::{AppMsg, EditorTab},
        sidebar::{CodeSidebar, SIDEBAR_WIDTH},
        style_dialog::StyleDialog,
        theme::{
            apply_global_fltk_theme, configure_frameless_os_window, draw_frameless_window_border,
            draw_glass_bar_background, fltk_rgb, register_custom_frames,
        },
        titlebar::{CustomTitleBar, TITLEBAR_HEIGHT, create_resize_grip},
    },
};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

const TAB_HEADER_HEIGHT: i32 = 28;
const FILE_DIALOG_FILTER: &str =
    "Исходные файлы и текст\t*.{rs,txt,md,toml,json,c,cpp,h,py}\nВсе файлы\t*";
const JSON_THEME_DIALOG_FILTER: &str = "Цветовые схемы JSON\t*.json\nВсе файлы\t*";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseDecision {
    Proceed,
    Cancel,
}

#[derive(Debug, Clone)]
enum BuildState {
    Running(PathBuf),
    Finished(RunOutput),
    Failed(String),
}

struct MainChromeWidgets<'a> {
    wind: &'a mut Window,
    titlebar: &'a mut CustomTitleBar,
    menubar: &'a mut MenuBar,
    tabs: &'a mut Tabs,
    sidebar: &'a mut CodeSidebar,
    bottom_panel: &'a mut BottomPanel,
    status_row: &'a mut Flex,
    status_bar: &'a mut Frame,
    grip_color: &'a Rc<RefCell<(u8, u8, u8)>>,
    live_cfg: &'a Rc<RefCell<EditorStyleConfig>>,
}

fn main() {
    let app = app::App::default();
    register_custom_frames();
    let (sender, receiver) = app::channel::<AppMsg>();

    let highlighter_sender = sender;
    let highlighter = BackgroundHighlighter::new(move || {
        highlighter_sender.send(AppMsg::HighlightReady);
    });
    let runner_sender = sender;
    let runner = BackgroundRunner::new(move || {
        runner_sender.send(AppMsg::RunnerReady);
    });

    let mut style_config = EditorStyleConfig::load_or_default(DEFAULT_CONFIG_FILENAME);
    apply_global_fltk_theme(&style_config);
    let live_cfg = Rc::new(RefCell::new(style_config.clone()));

    let mut workspace = Workspace::new();
    let mut tabs_ui: Vec<EditorTab> = Vec::new();
    let mut build_states: HashMap<usize, BuildState> = HashMap::new();
    let mut sidebar_visible = true;
    let mut bottom_visible = true;

    let mut wind = Window::default()
        .with_size(1180, 780)
        .with_label("Rust Text Editor")
        .center_screen();
    wind.set_border(false);
    wind.make_resizable(true);

    let mut outer = Flex::default_fill().with_type(FlexType::Column);
    outer.set_margins(1, 1, 1, 1);
    outer.set_pad(0);

    let mut menubar_holder: Option<MenuBar> = None;
    let mut titlebar = CustomTitleBar::new(
        &wind,
        "Rust Text Editor",
        &style_config,
        true,
        move || sender.send(AppMsg::AppExit),
        |bar| {
            let mut menu = MenuBar::default();
            menu.set_frame(FrameType::NoBox);
            menu.set_text_size(14);

            menu.add_emit(
                "Файл/Новый\t",
                Shortcut::Ctrl | 'n',
                MenuFlag::Normal,
                sender,
                AppMsg::FileNew,
            );
            menu.add_emit(
                "Файл/Открыть...\t",
                Shortcut::Ctrl | 'o',
                MenuFlag::Normal,
                sender,
                AppMsg::FileOpen,
            );
            menu.add_emit(
                "Файл/Сохранить\t",
                Shortcut::Ctrl | 's',
                MenuFlag::Normal,
                sender,
                AppMsg::FileSave,
            );
            menu.add_emit(
                "Файл/Сохранить как...\t",
                Shortcut::Ctrl | Shortcut::Shift | 's',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::FileSaveAs,
            );
            menu.add_emit(
                "Файл/Закрыть вкладку\t",
                Shortcut::Ctrl | 'w',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::CloseActiveTab,
            );
            menu.add_emit(
                "Файл/Выход\t",
                Shortcut::Ctrl | 'q',
                MenuFlag::Normal,
                sender,
                AppMsg::AppExit,
            );

            menu.add_emit(
                "Правка/Отменить\t",
                Shortcut::Ctrl | 'z',
                MenuFlag::Normal,
                sender,
                AppMsg::EditUndo,
            );
            menu.add_emit(
                "Правка/Повторить\t",
                Shortcut::Ctrl | 'y',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::EditRedo,
            );
            menu.add_emit(
                "Правка/Вырезать\t",
                Shortcut::Ctrl | 'x',
                MenuFlag::Normal,
                sender,
                AppMsg::EditCut,
            );
            menu.add_emit(
                "Правка/Копировать\t",
                Shortcut::Ctrl | 'c',
                MenuFlag::Normal,
                sender,
                AppMsg::EditCopy,
            );
            menu.add_emit(
                "Правка/Вставить\t",
                Shortcut::Ctrl | 'v',
                MenuFlag::Normal,
                sender,
                AppMsg::EditPaste,
            );
            menu.add_emit(
                "Правка/Выделить всё\t",
                Shortcut::Ctrl | 'a',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::EditSelectAll,
            );
            menu.add_emit(
                "Правка/Найти и заменить...\t",
                Shortcut::Ctrl | 'f',
                MenuFlag::Normal,
                sender,
                AppMsg::ShowSearchPanel,
            );
            menu.add_emit(
                "Правка/Автовыравнивание кода\t",
                Shortcut::Ctrl | Shortcut::Alt | 'l',
                MenuFlag::Normal,
                sender,
                AppMsg::FormatCode,
            );
            menu.add_emit(
                "Правка/Поставить или снять breakpoint\t",
                Shortcut::from_key(Key::F5),
                MenuFlag::Normal,
                sender,
                AppMsg::ToggleBreakpointCurrent,
            );

            menu.add_emit(
                "Вид/Структура кода\t",
                Shortcut::Ctrl | 'b',
                MenuFlag::Normal,
                sender,
                AppMsg::ToggleSidebar,
            );
            menu.add_emit(
                "Вид/Нижняя панель\t",
                Shortcut::Ctrl | 'j',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::ToggleBottomPanel,
            );
            menu.add_emit(
                "Вид/Увеличить шрифт\t",
                Shortcut::Ctrl | '=',
                MenuFlag::Normal,
                sender,
                AppMsg::ZoomFontDelta(1),
            );
            menu.add_emit(
                "Вид/Уменьшить шрифт\t",
                Shortcut::Ctrl | '-',
                MenuFlag::Normal,
                sender,
                AppMsg::ZoomFontDelta(-1),
            );
            menu.add_emit(
                "Вид/Сбросить масштаб шрифта\t",
                Shortcut::Ctrl | '0',
                MenuFlag::MenuDivider,
                sender,
                AppMsg::ZoomFontReset,
            );
            menu.add_emit(
                "Вид/Настройки стилей и шрифтов...\t",
                Shortcut::Ctrl | Shortcut::Shift | 't',
                MenuFlag::Normal,
                sender,
                AppMsg::OpenStyleDialog,
            );
            menu.add_emit(
                "Вид/Импорт JSON-схемы из файла...\t",
                Shortcut::None,
                MenuFlag::MenuDivider,
                sender,
                AppMsg::StyleImportFileJson,
            );
            for preset in ThemePreset::DARK {
                menu.add_emit(
                    &format!("Вид/Тёмные темы/{}\t", preset.display_name()),
                    Shortcut::None,
                    MenuFlag::Normal,
                    sender,
                    AppMsg::StyleApplyPreset(preset),
                );
            }
            for preset in ThemePreset::LIGHT {
                menu.add_emit(
                    &format!("Вид/Светлые темы/{}\t", preset.display_name()),
                    Shortcut::None,
                    MenuFlag::Normal,
                    sender,
                    AppMsg::StyleApplyPreset(preset),
                );
            }
            for skin in UiSkin::ALL {
                menu.add_emit(
                    &format!("Вид/Стиль граней UI/{}\t", skin.display_name()),
                    Shortcut::None,
                    MenuFlag::Normal,
                    sender,
                    AppMsg::StyleApplySkin(skin),
                );
            }

            menu.add_emit(
                "Сборка/Скомпилировать и запустить\t",
                Shortcut::from_key(Key::F9),
                MenuFlag::Normal,
                sender,
                AppMsg::RunCurrent,
            );

            bar.fixed(&menu, 322);
            menubar_holder = Some(menu);
        },
    );
    let mut menubar = menubar_holder.expect("MenuBar создан внутри шапки");
    outer.fixed(&titlebar.bar, TITLEBAR_HEIGHT);

    let mut center_row = Flex::default().with_type(FlexType::Row);
    center_row.set_pad(0);

    let mut sidebar = CodeSidebar::new(&style_config, sender);
    center_row.fixed(&sidebar.root, SIDEBAR_WIDTH);

    let mut work_area = Flex::default().with_type(FlexType::Column);
    work_area.set_pad(0);

    let mut tabs = Tabs::default();
    tabs.set_frame(FrameType::FlatBox);
    tabs.handle_overflow(TabsOverflow::Pulldown);
    tabs.end();
    tabs.emit(sender, AppMsg::TabSwitched);
    tabs.resize_callback(|tab_group, x, y, w, h| {
        for child in tab_group.clone().into_iter() {
            if let Some(mut group) = child.as_group() {
                group.resize(x, y + TAB_HEADER_HEIGHT, w, (h - TAB_HEADER_HEIGHT).max(10));
            }
        }
    });

    let mut bottom_panel = BottomPanel::new(&style_config, sender);
    work_area.fixed(&bottom_panel.root, BOTTOM_PANEL_HEIGHT);
    work_area.end();
    center_row.end();

    let mut status_row = Flex::default().with_type(FlexType::Row);
    status_row.set_frame(FrameType::NoBox);
    status_row.set_margins(8, 0, 2, 0);
    status_row.set_pad(4);

    let mut status_bar = Frame::default();
    status_bar.set_frame(FrameType::NoBox);
    status_bar.set_align(Align::Left | Align::Inside);
    status_bar.set_label_size(13);

    let (resize_grip, grip_color) = create_resize_grip(&wind, &style_config);
    status_row.fixed(&resize_grip, 20);
    status_row.end();
    outer.fixed(&status_row, 26);

    outer.end();
    wind.end();

    {
        let config = Rc::clone(&live_cfg);
        status_row.draw(move |row| {
            let cfg = config.borrow();
            let chrome = cfg.chrome_palette();
            draw_glass_bar_background(
                row.x(),
                row.y(),
                row.w(),
                row.h(),
                chrome.panel_bg,
                chrome.is_dark,
                cfg.ui_skin,
                false,
            );
            for index in 0..row.children() {
                if let Some(mut child) = row.child(index) {
                    row.draw_child(&mut child);
                }
            }
        });
    }
    {
        let config = Rc::clone(&live_cfg);
        let draw_sidebar_root = sidebar.root.clone();
        let draw_bottom_root = bottom_panel.root.clone();
        let draw_tabs = tabs.clone();
        wind.draw(move |window| {
            window.draw_children();
            let cfg = config.borrow();
            let chrome = cfg.chrome_palette();

            // Чёткие тематические разделители панелей (без синего оттенка на тёплых / OLED палитрах)
            draw::set_draw_rgb_color(
                chrome.border_rgb.0,
                chrome.border_rgb.1,
                chrome.border_rgb.2,
            );
            if draw_sidebar_root.visible() && draw_sidebar_root.w() > 4 {
                let sx = draw_sidebar_root.x() + draw_sidebar_root.w() - 1;
                draw::draw_yxline(
                    sx,
                    draw_sidebar_root.y(),
                    draw_sidebar_root.y() + draw_sidebar_root.h() - 1,
                );
            }
            if draw_bottom_root.visible() && draw_bottom_root.h() > 4 {
                let by = draw_bottom_root.y();
                draw::draw_xyline(
                    draw_bottom_root.x(),
                    by,
                    draw_bottom_root.x() + draw_bottom_root.w() - 1,
                );
            }

            // Фирменная 2px акцентная полоса активной вкладки для Zed Sharp и Neon Outlined
            if matches!(cfg.ui_skin, UiSkin::ZedSharp | UiSkin::NeonOutlined) && draw_tabs.w() > 8 {
                let strip_y = draw_tabs.y() + TAB_HEADER_HEIGHT;
                let (ar, ag, ab) = if cfg.ui_skin == UiSkin::NeonOutlined {
                    chrome.neon_rgb
                } else {
                    (
                        ((chrome.neon_rgb.0 as u16 * 3 + cfg.background_rgb.0 as u16) / 4) as u8,
                        ((chrome.neon_rgb.1 as u16 * 3 + cfg.background_rgb.1 as u16) / 4) as u8,
                        ((chrome.neon_rgb.2 as u16 * 3 + cfg.background_rgb.2 as u16) / 4) as u8,
                    )
                };
                draw::set_draw_rgb_color(ar, ag, ab);
                draw::draw_rectf(draw_tabs.x(), strip_y, draw_tabs.w(), 2);
            }

            draw_frameless_window_border(window.w(), window.h(), &cfg);
        });
    }

    let mut style_dialog = StyleDialog::new(&style_config, sender);
    {
        let mut chrome = MainChromeWidgets {
            wind: &mut wind,
            titlebar: &mut titlebar,
            menubar: &mut menubar,
            tabs: &mut tabs,
            sidebar: &mut sidebar,
            bottom_panel: &mut bottom_panel,
            status_row: &mut status_row,
            status_bar: &mut status_bar,
            grip_color: &grip_color,
            live_cfg: &live_cfg,
        };
        apply_main_chrome_theme(&style_config, &mut chrome);
    }

    wind.set_callback(move |_| {
        if app::event() == Event::Close {
            sender.send(AppMsg::AppExit);
        }
    });
    wind.show();
    configure_frameless_os_window(&wind, true);

    spawn_empty_tab(
        &mut workspace,
        &mut tabs,
        &mut tabs_ui,
        &style_config,
        sender,
    );
    let mut console_doc_id = workspace.active_doc().map(|doc| doc.id);
    let mut last_symbol_state: Option<(usize, u64)> = None;
    refresh_workspace_ui(
        &workspace,
        &tabs_ui,
        &mut wind,
        &mut titlebar,
        &mut status_row,
        &mut status_bar,
        &mut sidebar,
        &mut bottom_panel,
        &mut last_symbol_state,
    );

    while app.wait() {
        let mut handled_any = false;
        let mut should_quit = false;

        while let Some(message) = receiver.recv() {
            handled_any = true;
            match message {
                AppMsg::FileNew => {
                    spawn_empty_tab(
                        &mut workspace,
                        &mut tabs,
                        &mut tabs_ui,
                        &style_config,
                        sender,
                    );
                }
                AppMsg::FileOpen => {
                    if let Err(error) = handle_file_open(
                        &mut workspace,
                        &mut tabs,
                        &mut tabs_ui,
                        &style_config,
                        &highlighter,
                        sender,
                    ) {
                        show_bottom_panel(&mut work_area, &mut bottom_panel, &mut bottom_visible);
                        report_error(&mut bottom_panel, &error);
                    }
                }
                AppMsg::FileSave | AppMsg::FileSaveAs => {
                    if let Some(doc_id) = workspace.active_doc().map(|doc| doc.id) {
                        let force_save_as = matches!(message, AppMsg::FileSaveAs);
                        if let Err(error) = save_doc_with_ui(
                            &mut workspace,
                            &mut tabs,
                            &mut tabs_ui,
                            doc_id,
                            force_save_as,
                        ) {
                            report_error(&mut bottom_panel, &error);
                        }
                    }
                }
                AppMsg::TabSwitched => {
                    if let Some(selected) = tabs.value()
                        && let Some(tab) = tabs_ui
                            .iter_mut()
                            .find(|tab| tab.container.as_widget_ptr() == selected.as_widget_ptr())
                    {
                        workspace.set_active(tab.doc_id);
                        if let Some(cursor) = workspace.get(tab.doc_id).map(|doc| doc.cursor_pos) {
                            tab.editor.set_insert_position(cursor);
                        }
                        let _ = tab.editor.take_focus();
                        tab.refresh_cursor_decorations();
                    }
                }
                AppMsg::CursorMoved(doc_id) => {
                    if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
                        let cursor = tab.editor.insert_position();
                        if let Some(doc) = workspace.get_mut(doc_id) {
                            doc.cursor_pos = cursor;
                        }
                        tab.refresh_cursor_decorations();
                    }
                }
                AppMsg::BufferChanged(doc_id) => {
                    process_buffer_change(
                        doc_id,
                        None,
                        &mut workspace,
                        &mut tabs_ui,
                        &highlighter,
                        &mut bottom_panel,
                    );
                    tabs.redraw();
                }
                AppMsg::BufferEdited(doc_id, command) => {
                    process_buffer_change(
                        doc_id,
                        Some(command),
                        &mut workspace,
                        &mut tabs_ui,
                        &highlighter,
                        &mut bottom_panel,
                    );
                    tabs.redraw();
                }
                AppMsg::HighlightReady => {
                    while let Some(response) = highlighter.try_recv() {
                        let current = workspace
                            .get(response.doc_id)
                            .is_some_and(|doc| doc.revision == response.revision);
                        if current
                            && let Some(tab) =
                                tabs_ui.iter_mut().find(|tab| tab.doc_id == response.doc_id)
                            && tab.buffer.length() as usize == response.style_string.len()
                        {
                            tab.apply_highlight_string(&response.style_string);
                        }
                    }
                }
                AppMsg::EditUndo | AppMsg::EditRedo => {
                    if let Some(doc_id) = workspace.active_doc().map(|doc| doc.id) {
                        let redo = matches!(message, AppMsg::EditRedo);
                        if let Err(error) =
                            replay_history(doc_id, redo, &mut workspace, &mut tabs_ui, &highlighter)
                        {
                            report_error(&mut bottom_panel, &error);
                        }
                        tabs.redraw();
                    }
                }
                AppMsg::EditCut | AppMsg::EditCopy | AppMsg::EditPaste => {
                    if let Some(tab) = active_tab_mut(&workspace, &mut tabs_ui) {
                        match message {
                            AppMsg::EditCut => tab.editor.cut(),
                            AppMsg::EditCopy => tab.editor.copy(),
                            AppMsg::EditPaste => tab.editor.paste(),
                            _ => {}
                        }
                    }
                }
                AppMsg::EditSelectAll => {
                    if let Some(tab) = active_tab_mut(&workspace, &mut tabs_ui) {
                        tab.buffer.select(0, tab.buffer.length());
                        let _ = tab.editor.take_focus();
                    }
                }
                AppMsg::FormatCode => {
                    if let Some(doc_id) = workspace.active_doc().map(|doc| doc.id) {
                        let source = workspace
                            .get(doc_id)
                            .map(|doc| doc.current_content.clone())
                            .unwrap_or_default();
                        let formatted = format_rust_code(&source);
                        let cursor = workspace.get(doc_id).map(|doc| doc.cursor_pos).unwrap_or(0);
                        if let Err(error) = apply_atomic_text_change(
                            doc_id,
                            formatted,
                            cursor,
                            &mut workspace,
                            &mut tabs_ui,
                            &highlighter,
                        ) {
                            report_error(&mut bottom_panel, &error);
                        } else {
                            bottom_panel.append_log("Код автоматически выровнен.", None);
                        }
                        tabs.redraw();
                    }
                }
                AppMsg::ToggleBreakpointCurrent => {
                    if let Some(doc_id) = workspace.active_doc().map(|doc| doc.id)
                        && let Some(line) = tabs_ui
                            .iter()
                            .find(|tab| tab.doc_id == doc_id)
                            .map(EditorTab::current_line)
                    {
                        toggle_breakpoint(doc_id, line, &mut workspace, &mut tabs_ui);
                    }
                }
                AppMsg::ToggleBreakpoint(doc_id, line) => {
                    toggle_breakpoint(doc_id, line, &mut workspace, &mut tabs_ui);
                }
                AppMsg::ToggleSidebar => {
                    sidebar_visible = !sidebar_visible;
                    set_sidebar_visible(&mut center_row, &mut sidebar, sidebar_visible);
                }
                AppMsg::ToggleBottomPanel => {
                    bottom_visible = !bottom_visible;
                    set_bottom_visible(&mut work_area, &mut bottom_panel, bottom_visible);
                }
                AppMsg::HideBottomPanel => {
                    bottom_visible = false;
                    set_bottom_visible(&mut work_area, &mut bottom_panel, false);
                }
                AppMsg::ShowSearchPanel => {
                    show_bottom_panel(&mut work_area, &mut bottom_panel, &mut bottom_visible);
                    bottom_panel.show_search_mode();
                }
                AppMsg::ShowInfoPanel => {
                    show_bottom_panel(&mut work_area, &mut bottom_panel, &mut bottom_visible);
                    bottom_panel.show_info_mode();
                }
                AppMsg::SidebarSymbolChosen => {
                    if let Some(symbol) = sidebar.selected_symbol()
                        && let Some(tab) = active_tab_mut(&workspace, &mut tabs_ui)
                    {
                        tab.goto_line(symbol.line, 1);
                    }
                }
                AppMsg::SearchFind => {
                    execute_search(&workspace, &mut tabs_ui, &mut bottom_panel);
                }
                AppMsg::SearchNext => {
                    if bottom_panel.search_match_count() == 0 {
                        execute_search(&workspace, &mut tabs_ui, &mut bottom_panel);
                    }
                    if let Some(found) = bottom_panel.next_search_match() {
                        goto_search_match(&workspace, &mut tabs_ui, &found);
                    }
                }
                AppMsg::SearchResultChosen => {
                    if let Some(found) = bottom_panel.selected_search_match() {
                        goto_search_match(&workspace, &mut tabs_ui, &found);
                    }
                }
                AppMsg::SearchReplace | AppMsg::SearchReplaceAll => {
                    let prefer_replace_all = matches!(message, AppMsg::SearchReplaceAll);
                    if bottom_panel.search_match_count() == 0 {
                        execute_search(&workspace, &mut tabs_ui, &mut bottom_panel);
                    }
                    handle_replace_request(
                        prefer_replace_all,
                        &style_config,
                        &mut workspace,
                        &mut tabs_ui,
                        &highlighter,
                        &mut bottom_panel,
                    );
                    tabs.redraw();
                }
                AppMsg::BreakpointItemChosen => {
                    if let Some(line) = bottom_panel.selected_breakpoint_line()
                        && let Some(tab) = active_tab_mut(&workspace, &mut tabs_ui)
                    {
                        tab.goto_line(line, 1);
                    }
                }
                AppMsg::ConsoleItemChosen => {
                    if let Some(target) = bottom_panel.selected_console_target()
                        && let Err(error) = navigate_to_target(
                            target,
                            &mut workspace,
                            &mut tabs,
                            &mut tabs_ui,
                            &style_config,
                            &highlighter,
                            sender,
                        )
                    {
                        report_error(&mut bottom_panel, &error);
                    }
                }
                AppMsg::RunCurrent => {
                    let Some(doc_id) = workspace.active_doc().map(|doc| doc.id) else {
                        continue;
                    };
                    let must_save = workspace
                        .get(doc_id)
                        .is_some_and(|doc| doc.file_path.is_none() || doc.is_dirty);
                    let can_run = if must_save {
                        match save_doc_with_ui(
                            &mut workspace,
                            &mut tabs,
                            &mut tabs_ui,
                            doc_id,
                            false,
                        ) {
                            Ok(saved) => saved,
                            Err(error) => {
                                show_bottom_panel(
                                    &mut work_area,
                                    &mut bottom_panel,
                                    &mut bottom_visible,
                                );
                                report_error(&mut bottom_panel, &error);
                                false
                            }
                        }
                    } else {
                        true
                    };

                    if can_run
                        && let Some(path) =
                            workspace.get(doc_id).and_then(|doc| doc.file_path.clone())
                    {
                        show_bottom_panel(&mut work_area, &mut bottom_panel, &mut bottom_visible);
                        bottom_panel.show_info_mode();
                        build_states.insert(doc_id, BuildState::Running(path.clone()));
                        console_doc_id = Some(doc_id);
                        display_build_state(doc_id, &build_states, &mut bottom_panel);
                        if let Err(error) = runner.submit(RunRequest {
                            doc_id,
                            file_path: path,
                        }) {
                            build_states.insert(doc_id, BuildState::Failed(error));
                            display_build_state(doc_id, &build_states, &mut bottom_panel);
                        }
                    }
                }
                AppMsg::RunnerReady => {
                    while let Some(response) = runner.try_recv() {
                        let doc_id = response.doc_id;
                        let state = match response.result {
                            Ok(output) => BuildState::Finished(output),
                            Err(error) => BuildState::Failed(error),
                        };
                        build_states.insert(doc_id, state);

                        if workspace.active_doc().is_some_and(|doc| doc.id == doc_id) {
                            show_bottom_panel(
                                &mut work_area,
                                &mut bottom_panel,
                                &mut bottom_visible,
                            );
                            bottom_panel.show_info_mode();
                            console_doc_id = Some(doc_id);
                            display_build_state(doc_id, &build_states, &mut bottom_panel);
                        }
                    }
                }
                AppMsg::ZoomFontDelta(delta) => {
                    let target = (style_config.font_size + delta).clamp(10, 28);
                    if target != style_config.font_size {
                        style_config.font_size = target;
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::ZoomFontReset => {
                    if style_config.font_size != 15 {
                        style_config.font_size = 15;
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::OpenStyleDialog => style_dialog.show(&style_config),
                AppMsg::CloseStyleDialog => style_dialog.hide(),
                AppMsg::StyleApplyPreset(preset) => {
                    apply_preset_preserving_ux(&mut style_config, preset);
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleApplySkin(skin) => {
                    style_config.ui_skin = skin;
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StylePresetChoiceChanged => {
                    if let Some(preset) = style_dialog.selected_preset() {
                        apply_preset_preserving_ux(&mut style_config, preset);
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::StyleSkinChanged => {
                    style_config.ui_skin = style_dialog.selected_ui_skin();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleWindowControlsChanged => {
                    style_config.window_controls = style_dialog.selected_window_controls();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleCursorShapeChanged => {
                    style_config.cursor_shape = style_dialog.selected_cursor_shape();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleGuidesChanged => {
                    style_config.column_ruler = style_dialog.selected_column_ruler();
                    style_config.highlight_active_line =
                        style_dialog.selected_highlight_active_line();
                    style_config.highlight_matching_brackets =
                        style_dialog.selected_highlight_brackets();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleImportClipboardJson => {
                    style_dialog.request_clipboard_paste();
                }
                AppMsg::StyleImportedJsonText(json_text) => {
                    match style_config.from_imported_json(&json_text) {
                        Ok((imported, theme_name)) => {
                            style_config = imported;
                            apply_styles_from_main(
                                &style_config,
                                &mut wind,
                                &mut titlebar,
                                &mut menubar,
                                &mut tabs,
                                &mut sidebar,
                                &mut bottom_panel,
                                &mut status_row,
                                &mut status_bar,
                                &grip_color,
                                &live_cfg,
                                &mut tabs_ui,
                                &mut style_dialog,
                            );
                            let label = theme_name.as_deref().unwrap_or("пользовательская");
                            bottom_panel.append_log(
                                &format!("Импортирована JSON-палитра «{}».", label),
                                None,
                            );
                        }
                        Err(error) => {
                            show_bottom_panel(
                                &mut work_area,
                                &mut bottom_panel,
                                &mut bottom_visible,
                            );
                            report_error(&mut bottom_panel, &error);
                        }
                    }
                }
                AppMsg::StyleImportFileJson => match read_json_theme_file_dialog() {
                    Ok(Some((json_text, source_path))) => {
                        match style_config.from_imported_json(&json_text) {
                            Ok((imported, theme_name)) => {
                                style_config = imported;
                                apply_styles_from_main(
                                    &style_config,
                                    &mut wind,
                                    &mut titlebar,
                                    &mut menubar,
                                    &mut tabs,
                                    &mut sidebar,
                                    &mut bottom_panel,
                                    &mut status_row,
                                    &mut status_bar,
                                    &grip_color,
                                    &live_cfg,
                                    &mut tabs_ui,
                                    &mut style_dialog,
                                );
                                let label = theme_name.as_deref().unwrap_or("пользовательская");
                                bottom_panel.append_log(
                                    &format!(
                                        "Импортирована JSON-палитра «{}» из «{}».",
                                        label,
                                        source_path.display()
                                    ),
                                    None,
                                );
                            }
                            Err(error) => {
                                show_bottom_panel(
                                    &mut work_area,
                                    &mut bottom_panel,
                                    &mut bottom_visible,
                                );
                                report_error(&mut bottom_panel, &error);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        show_bottom_panel(&mut work_area, &mut bottom_panel, &mut bottom_visible);
                        report_error(&mut bottom_panel, &error);
                    }
                },
                AppMsg::StyleFontChanged => {
                    style_config.font_family = style_dialog.selected_font_family();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StyleFontSizeChanged => {
                    style_config.font_size = style_dialog.selected_font_size();
                    apply_styles_from_main(
                        &style_config,
                        &mut wind,
                        &mut titlebar,
                        &mut menubar,
                        &mut tabs,
                        &mut sidebar,
                        &mut bottom_panel,
                        &mut status_row,
                        &mut status_bar,
                        &grip_color,
                        &live_cfg,
                        &mut tabs_ui,
                        &mut style_dialog,
                    );
                }
                AppMsg::StylePickBackground => {
                    if let Some(color) = pick_color_dialog(
                        "Выбор цвета фона редактора",
                        style_config.background_rgb,
                        &style_config,
                    ) {
                        style_config.background_rgb = color;
                        if style_config.is_dark() {
                            style_config.gutter_bg_rgb = (
                                color.0.saturating_add(10),
                                color.1.saturating_add(12),
                                color.2.saturating_add(16),
                            );
                            style_config.gutter_fg_rgb = (140, 156, 184);
                        } else {
                            style_config.gutter_bg_rgb = (
                                color.0.saturating_sub(14),
                                color.1.saturating_sub(10),
                                color.2.saturating_sub(6),
                            );
                            style_config.gutter_fg_rgb = (71, 85, 105);
                        }
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::StylePickTokenColor(category) => {
                    let old = style_config.rule(category);
                    if let Some(color) = pick_color_dialog(
                        &format!("Палитра цвета — {}", category.display_name()),
                        old.rgb,
                        &style_config,
                    ) {
                        style_config.set_rule(
                            category,
                            TokenStyleRule {
                                rgb: color,
                                weight: old.weight,
                            },
                        );
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::StyleWeightChanged(category) => {
                    if let Some(weight) = style_dialog.selected_weight(category) {
                        let old = style_config.rule(category);
                        style_config.set_rule(
                            category,
                            TokenStyleRule {
                                rgb: old.rgb,
                                weight,
                            },
                        );
                        apply_styles_from_main(
                            &style_config,
                            &mut wind,
                            &mut titlebar,
                            &mut menubar,
                            &mut tabs,
                            &mut sidebar,
                            &mut bottom_panel,
                            &mut status_row,
                            &mut status_bar,
                            &grip_color,
                            &live_cfg,
                            &mut tabs_ui,
                            &mut style_dialog,
                        );
                    }
                }
                AppMsg::CloseActiveTab => {
                    if let Some(doc_id) = workspace.active_doc().map(|doc| doc.id)
                        && confirm_close_doc(
                            &mut workspace,
                            &mut tabs,
                            &mut tabs_ui,
                            &style_config,
                            &mut bottom_panel,
                            doc_id,
                        ) == CloseDecision::Proceed
                    {
                        build_states.remove(&doc_id);
                        remove_tab_by_id(&mut workspace, &mut tabs, &mut tabs_ui, doc_id);
                        if tabs_ui.is_empty() {
                            spawn_empty_tab(
                                &mut workspace,
                                &mut tabs,
                                &mut tabs_ui,
                                &style_config,
                                sender,
                            );
                        } else if let Some(active_id) = workspace.active_doc().map(|doc| doc.id) {
                            activate_tab_ui(&mut tabs, &mut tabs_ui, active_id);
                        }
                        tabs.redraw();
                    }
                }
                AppMsg::AppExit => {
                    let doc_ids: Vec<_> = workspace.documents().iter().map(|doc| doc.id).collect();
                    let mut can_exit = true;
                    for doc_id in doc_ids {
                        if workspace.get(doc_id).is_some_and(|doc| doc.is_dirty) {
                            workspace.set_active(doc_id);
                            activate_tab_ui(&mut tabs, &mut tabs_ui, doc_id);
                            if confirm_close_doc(
                                &mut workspace,
                                &mut tabs,
                                &mut tabs_ui,
                                &style_config,
                                &mut bottom_panel,
                                doc_id,
                            ) == CloseDecision::Cancel
                            {
                                can_exit = false;
                                break;
                            }
                        }
                    }
                    if can_exit {
                        should_quit = true;
                        style_dialog.hide();
                        app.quit();
                        break;
                    }
                }
            }
        }

        if should_quit || !handled_any {
            continue;
        }

        let active_console_doc = workspace.active_doc().map(|doc| doc.id);
        if active_console_doc != console_doc_id {
            if let Some(doc_id) = active_console_doc {
                display_build_state(doc_id, &build_states, &mut bottom_panel);
            } else {
                bottom_panel.clear_console();
            }
            console_doc_id = active_console_doc;
        }

        refresh_workspace_ui(
            &workspace,
            &tabs_ui,
            &mut wind,
            &mut titlebar,
            &mut status_row,
            &mut status_bar,
            &mut sidebar,
            &mut bottom_panel,
            &mut last_symbol_state,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_styles_from_main(
    cfg: &EditorStyleConfig,
    wind: &mut Window,
    titlebar: &mut CustomTitleBar,
    menubar: &mut MenuBar,
    tabs: &mut Tabs,
    sidebar: &mut CodeSidebar,
    bottom_panel: &mut BottomPanel,
    status_row: &mut Flex,
    status_bar: &mut Frame,
    grip_color: &Rc<RefCell<(u8, u8, u8)>>,
    live_cfg: &Rc<RefCell<EditorStyleConfig>>,
    tabs_ui: &mut [EditorTab],
    style_dialog: &mut StyleDialog,
) {
    let mut chrome = MainChromeWidgets {
        wind,
        titlebar,
        menubar,
        tabs,
        sidebar,
        bottom_panel,
        status_row,
        status_bar,
        grip_color,
        live_cfg,
    };
    apply_and_persist_styles(cfg, &mut chrome, tabs_ui, style_dialog);
}

fn apply_main_chrome_theme(cfg: &EditorStyleConfig, chrome_ui: &mut MainChromeWidgets<'_>) {
    *chrome_ui.live_cfg.borrow_mut() = cfg.clone();
    let chrome = cfg.chrome_palette();
    let panel = Color::from_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
    let text = Color::from_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);
    let accent = Color::from_rgb(
        chrome.accent_rgb.0,
        chrome.accent_rgb.1,
        chrome.accent_rgb.2,
    );
    let strip = Color::from_rgb(
        chrome.tab_strip_bg.0,
        chrome.tab_strip_bg.1,
        chrome.tab_strip_bg.2,
    );
    let editor_bg = fltk_rgb(
        cfg.background_rgb.0,
        cfg.background_rgb.1,
        cfg.background_rgb.2,
    );

    chrome_ui.wind.set_color(strip);
    chrome_ui.titlebar.apply_theme(cfg);
    chrome_ui.menubar.set_color(panel);
    chrome_ui.menubar.set_text_color(text);
    chrome_ui.menubar.set_selection_color(accent);
    chrome_ui.tabs.set_color(strip);
    chrome_ui.tabs.set_selection_color(editor_bg);
    chrome_ui.tabs.set_label_color(text);
    chrome_ui.sidebar.apply_theme(cfg);
    chrome_ui.bottom_panel.apply_theme(cfg);
    chrome_ui.status_bar.set_label_color(text);
    *chrome_ui.grip_color.borrow_mut() = chrome.muted_fg;
    chrome_ui.status_row.redraw();
}

fn apply_and_persist_styles(
    cfg: &EditorStyleConfig,
    chrome_ui: &mut MainChromeWidgets<'_>,
    tabs_ui: &mut [EditorTab],
    style_dialog: &mut StyleDialog,
) {
    apply_global_fltk_theme(cfg);
    apply_main_chrome_theme(cfg, chrome_ui);
    for tab in tabs_ui {
        tab.apply_style_config(cfg);
    }
    style_dialog.sync_from_config(cfg);
    if let Err(error) = cfg.save_to_file(DEFAULT_CONFIG_FILENAME) {
        report_error(chrome_ui.bottom_panel, &error);
    }
    app::redraw();
}

fn process_buffer_change(
    doc_id: usize,
    command: Option<TextEditCommand>,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
    highlighter: &BackgroundHighlighter,
    bottom_panel: &mut BottomPanel,
) {
    let Some(tab_index) = tabs_ui.iter().position(|tab| tab.doc_id == doc_id) else {
        return;
    };
    let current_text = tabs_ui[tab_index].buffer.text();
    let cursor = tabs_ui[tab_index].editor.insert_position();
    tabs_ui[tab_index].adjust_gutter_width();
    tabs_ui[tab_index].clear_search_highlights();
    bottom_panel.clear_stale_search_results();

    let Some(doc) = workspace.get_mut(doc_id) else {
        return;
    };
    if let Some(command) = command {
        doc.history.record(command);
    }
    doc.update_text(current_text.clone());
    doc.cursor_pos = cursor;
    doc.clamp_breakpoints(doc.line_count());
    let title = doc.tab_title();
    let revision = doc.revision;
    let breakpoints = doc.breakpoints.clone();

    tabs_ui[tab_index].update_tab_label(&title);
    tabs_ui[tab_index].set_breakpoints(&breakpoints);
    highlighter.submit(HighlightRequest {
        doc_id,
        revision,
        text: current_text,
    });
}

fn replay_history(
    doc_id: usize,
    redo: bool,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
    highlighter: &BackgroundHighlighter,
) -> Result<bool, String> {
    let Some(doc) = workspace.get_mut(doc_id) else {
        return Ok(false);
    };
    let mut text = doc.current_content.clone();
    let cursor = if redo {
        doc.history.redo(&mut text)?
    } else {
        doc.history.undo(&mut text)?
    };
    let Some(cursor) = cursor else {
        return Ok(false);
    };

    doc.update_text(text.clone());
    doc.cursor_pos = cursor;
    doc.clamp_breakpoints(doc.line_count());
    let revision = doc.revision;
    let title = doc.tab_title();
    let breakpoints = doc.breakpoints.clone();

    if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
        tab.replace_text_without_history(&text, cursor);
        tab.update_tab_label(&title);
        tab.set_breakpoints(&breakpoints);
    }
    highlighter.submit(HighlightRequest {
        doc_id,
        revision,
        text,
    });
    Ok(true)
}

fn apply_atomic_text_change(
    doc_id: usize,
    new_text: String,
    cursor_after: i32,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
    highlighter: &BackgroundHighlighter,
) -> Result<bool, String> {
    let Some(doc) = workspace.get_mut(doc_id) else {
        return Err("Активный документ не найден".to_string());
    };
    if doc.current_content == new_text {
        return Ok(false);
    }

    let old_text = doc.current_content.clone();
    let cursor_before = doc.cursor_pos;
    let cursor_after = cursor_after.clamp(0, new_text.len() as i32);
    doc.history.record(TextEditCommand::new(
        0,
        old_text,
        new_text.clone(),
        cursor_before,
        cursor_after,
    ));
    doc.update_text(new_text.clone());
    doc.cursor_pos = cursor_after;
    doc.clamp_breakpoints(doc.line_count());
    let revision = doc.revision;
    let title = doc.tab_title();
    let breakpoints = doc.breakpoints.clone();

    if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
        tab.replace_text_without_history(&new_text, cursor_after);
        tab.update_tab_label(&title);
        tab.set_breakpoints(&breakpoints);
    }
    highlighter.submit(HighlightRequest {
        doc_id,
        revision,
        text: new_text,
    });
    Ok(true)
}

fn toggle_breakpoint(
    doc_id: usize,
    line: usize,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
) {
    let Some(doc) = workspace.get_mut(doc_id) else {
        return;
    };
    if line == 0 || line > doc.line_count() {
        return;
    }
    doc.toggle_breakpoint(line);
    let breakpoints = doc.breakpoints.clone();
    if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
        tab.set_breakpoints(&breakpoints);
    }
}

fn execute_search(
    workspace: &Workspace,
    tabs_ui: &mut [EditorTab],
    bottom_panel: &mut BottomPanel,
) {
    let Some(doc) = workspace.active_doc() else {
        return;
    };
    let query = bottom_panel.search_query();
    match find_all_matches(&doc.current_content, &query) {
        Ok(matches) => {
            if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc.id) {
                tab.set_search_matches(&matches);
            }
            bottom_panel.set_search_results(matches);
        }
        Err(error) => {
            if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc.id) {
                tab.clear_search_highlights();
            }
            bottom_panel.set_search_error(&error);
        }
    }
}

fn goto_search_match(workspace: &Workspace, tabs_ui: &mut [EditorTab], found: &SearchMatch) {
    if let Some(tab) = active_tab_mut(workspace, tabs_ui) {
        tab.editor.set_insert_position(found.byte_start as i32);
        tab.editor.show_insert_position();
        tab.buffer
            .select(found.byte_start as i32, found.byte_end as i32);
        let _ = tab.editor.take_focus();
    }
}

fn handle_replace_request(
    prefer_replace_all: bool,
    cfg: &EditorStyleConfig,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
    highlighter: &BackgroundHighlighter,
    bottom_panel: &mut BottomPanel,
) {
    let count = bottom_panel.search_match_count();
    if count == 0 {
        return;
    }
    let decision = confirm_replace_dialog(count, prefer_replace_all, cfg);
    let query = bottom_panel.search_query();
    let replacement = bottom_panel.replacement_text();
    let Some(doc_id) = workspace.active_doc().map(|doc| doc.id) else {
        return;
    };
    let source = workspace
        .get(doc_id)
        .map(|doc| doc.current_content.clone())
        .unwrap_or_default();

    match decision {
        ReplaceDecision::Replace => {
            let selected = bottom_panel
                .selected_search_match()
                .or_else(|| bottom_panel.next_search_match());
            if let Some(selected) = selected {
                match replace_single(&source, &selected, &replacement, &query) {
                    Ok((new_text, cursor)) => {
                        if let Err(error) = apply_atomic_text_change(
                            doc_id,
                            new_text,
                            cursor as i32,
                            workspace,
                            tabs_ui,
                            highlighter,
                        ) {
                            bottom_panel.set_search_error(&error);
                        }
                        execute_search(workspace, tabs_ui, bottom_panel);
                    }
                    Err(error) => bottom_panel.set_search_error(&error),
                }
            }
        }
        ReplaceDecision::Skip => {
            if let Some(found) = bottom_panel.next_search_match() {
                goto_search_match(workspace, tabs_ui, &found);
            }
        }
        ReplaceDecision::ReplaceAll => match replace_all(&source, &query, &replacement) {
            Ok((new_text, replaced)) => {
                if replaced > 0
                    && let Err(error) = apply_atomic_text_change(
                        doc_id,
                        new_text,
                        0,
                        workspace,
                        tabs_ui,
                        highlighter,
                    )
                {
                    bottom_panel.set_search_error(&error);
                }
                execute_search(workspace, tabs_ui, bottom_panel);
            }
            Err(error) => bottom_panel.set_search_error(&error),
        },
        ReplaceDecision::Cancel => {}
    }
}

fn navigate_to_target(
    target: NavigationTarget,
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    highlighter: &BackgroundHighlighter,
    sender: app::Sender<AppMsg>,
) -> Result<(), String> {
    if let Some(raw_path) = target.file {
        let resolved = resolve_diagnostic_path(workspace, raw_path);
        if let Some(path) = resolved {
            let doc_id = open_document_path(
                workspace,
                tabs,
                tabs_ui,
                style_cfg,
                highlighter,
                sender,
                path,
            )?;
            workspace.set_active(doc_id);
            activate_tab_ui(tabs, tabs_ui, doc_id);
        }
    }

    if let Some(tab) = active_tab_mut(workspace, tabs_ui) {
        tab.goto_line(target.line, target.column);
    }
    Ok(())
}

fn resolve_diagnostic_path(workspace: &Workspace, path: PathBuf) -> Option<PathBuf> {
    if path.is_absolute() && path.exists() {
        return Some(path);
    }
    let active_path = workspace.active_doc()?.file_path.as_ref()?;
    if let Some(parent) = active_path.parent() {
        let local = parent.join(&path);
        if local.exists() {
            return Some(local);
        }
    }
    if let Some(manifest) = find_cargo_manifest(active_path)
        && let Some(root) = manifest.parent()
    {
        let project_path = root.join(&path);
        if project_path.exists() {
            return Some(project_path);
        }
    }
    None
}

fn handle_file_open(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    highlighter: &BackgroundHighlighter,
    sender: app::Sender<AppMsg>,
) -> Result<(), String> {
    let mut dialog = FileDialog::new(FileDialogType::BrowseFile);
    dialog.set_title("Открыть текстовый файл");
    dialog.set_filter(FILE_DIALOG_FILTER);
    let path = match dialog.try_show() {
        Ok(FileDialogAction::Success) => dialog.filename(),
        Ok(FileDialogAction::Cancelled) => return Ok(()),
        Err(error) => return Err(format!("Ошибка системного диалога открытия: {}", error)),
    };
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    open_document_path(
        workspace,
        tabs,
        tabs_ui,
        style_cfg,
        highlighter,
        sender,
        path,
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn open_document_path(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    highlighter: &BackgroundHighlighter,
    sender: app::Sender<AppMsg>,
    path: PathBuf,
) -> Result<usize, String> {
    let replaceable_empty = if workspace.documents().len() == 1 {
        workspace
            .documents()
            .first()
            .filter(|doc| doc.is_pristine_empty())
            .map(|doc| doc.id)
    } else {
        None
    };

    let (doc_id, is_new) = workspace.open_doc(&path)?;
    if is_new {
        if let Some(empty_id) = replaceable_empty {
            remove_tab_by_id(workspace, tabs, tabs_ui, empty_id);
            workspace.set_active(doc_id);
        }
        let (title, text, revision) = workspace
            .get(doc_id)
            .map(|doc| (doc.tab_title(), doc.current_content.clone(), doc.revision))
            .ok_or_else(|| "Открытый документ не найден в Workspace".to_string())?;
        let is_large = text.len() > 64 * 1024;
        let area = tab_client_area(tabs);
        tabs.begin();
        let tab = EditorTab::new(doc_id, &title, &text, style_cfg, area, sender);
        tabs.end();
        if is_large {
            highlighter.submit(HighlightRequest {
                doc_id,
                revision,
                text,
            });
        }
        let _ = tabs.set_value(&tab.container);
        let _ = tab.editor.clone().take_focus();
        tabs_ui.push(tab);
        tabs.redraw();
    } else {
        activate_tab_ui(tabs, tabs_ui, doc_id);
    }
    Ok(doc_id)
}

fn save_doc_with_ui(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut [EditorTab],
    doc_id: usize,
    force_save_as: bool,
) -> Result<bool, String> {
    let existing_path = workspace.get(doc_id).and_then(|doc| doc.file_path.clone());
    let target_path = match existing_path {
        Some(path) if !force_save_as => path,
        _ => {
            let mut dialog = FileDialog::new(FileDialogType::BrowseSaveFile);
            dialog.set_title("Сохранить файл как...");
            dialog.set_filter(FILE_DIALOG_FILTER);
            dialog.set_option(FileDialogOptions::SaveAsConfirm | FileDialogOptions::NewFolder);
            if let Some(doc) = workspace.get(doc_id) {
                let suggested = doc
                    .file_path
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("untitled_{}.rs", doc.untitled_num.max(1)));
                dialog.set_preset_file(&suggested);
            }
            match dialog.try_show() {
                Ok(FileDialogAction::Success) => dialog.filename(),
                Ok(FileDialogAction::Cancelled) => return Ok(false),
                Err(error) => {
                    return Err(format!("Ошибка системного диалога сохранения: {}", error));
                }
            }
        }
    };
    if target_path.as_os_str().is_empty() {
        return Ok(false);
    }

    workspace
        .get_mut(doc_id)
        .ok_or_else(|| "Документ для сохранения не найден".to_string())?
        .save_as(&target_path)?;
    if let Some(title) = workspace.get(doc_id).map(|doc| doc.tab_title())
        && let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id)
    {
        tab.update_tab_label(&title);
    }
    tabs.redraw();
    Ok(true)
}

fn confirm_close_doc(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut [EditorTab],
    style_cfg: &EditorStyleConfig,
    bottom_panel: &mut BottomPanel,
    doc_id: usize,
) -> CloseDecision {
    let Some(doc) = workspace.get(doc_id) else {
        return CloseDecision::Proceed;
    };
    if !doc.is_dirty {
        return CloseDecision::Proceed;
    }
    let name = doc.display_name();
    match confirm_unsaved_dialog(&name, style_cfg) {
        Some(0) => match save_doc_with_ui(workspace, tabs, tabs_ui, doc_id, false) {
            Ok(true) => CloseDecision::Proceed,
            Ok(false) => CloseDecision::Cancel,
            Err(error) => {
                report_error(bottom_panel, &error);
                CloseDecision::Cancel
            }
        },
        Some(1) => CloseDecision::Proceed,
        _ => CloseDecision::Cancel,
    }
}

fn remove_tab_by_id(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut Vec<EditorTab>,
    doc_id: usize,
) {
    if let Some(index) = tabs_ui.iter().position(|tab| tab.doc_id == doc_id) {
        let removed = tabs_ui.remove(index);
        tabs.remove(&removed.container);
    }
    workspace.close_doc(doc_id);
}

fn activate_tab_ui(tabs: &mut Tabs, tabs_ui: &mut [EditorTab], doc_id: usize) {
    if let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
        let _ = tabs.set_value(&tab.container);
        let _ = tab.editor.take_focus();
    }
}

fn active_tab_mut<'a>(
    workspace: &Workspace,
    tabs_ui: &'a mut [EditorTab],
) -> Option<&'a mut EditorTab> {
    let doc_id = workspace.active_doc()?.id;
    tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id)
}

fn tab_client_area(tabs: &Tabs) -> (i32, i32, i32, i32) {
    (
        tabs.x(),
        tabs.y() + TAB_HEADER_HEIGHT,
        tabs.w(),
        (tabs.h() - TAB_HEADER_HEIGHT).max(10),
    )
}

fn spawn_empty_tab(
    workspace: &mut Workspace,
    tabs: &mut Tabs,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    sender: app::Sender<AppMsg>,
) {
    let doc_id = workspace.create_empty_doc();
    let title = workspace
        .get(doc_id)
        .map(|doc| doc.tab_title())
        .unwrap_or_else(|| "Без имени 1".to_string());
    let area = tab_client_area(tabs);
    tabs.begin();
    let tab = EditorTab::new(doc_id, &title, "", style_cfg, area, sender);
    tabs.end();
    let _ = tabs.set_value(&tab.container);
    let _ = tab.editor.clone().take_focus();
    tabs_ui.push(tab);
    tabs.redraw();
}

#[allow(clippy::too_many_arguments)]
fn refresh_workspace_ui(
    workspace: &Workspace,
    tabs_ui: &[EditorTab],
    wind: &mut Window,
    titlebar: &mut CustomTitleBar,
    status_row: &mut Flex,
    status_bar: &mut Frame,
    sidebar: &mut CodeSidebar,
    bottom_panel: &mut BottomPanel,
    last_symbol_state: &mut Option<(usize, u64)>,
) {
    let Some(doc) = workspace.active_doc() else {
        return;
    };
    let title = doc.window_title();
    wind.set_label(&title);
    titlebar.set_title(&title);

    let (line, column) = tabs_ui
        .iter()
        .find(|tab| tab.doc_id == doc.id)
        .map(EditorTab::cursor_line_col)
        .unwrap_or((1, 1));
    status_bar.set_label(&format!(
        "{}   |   Стр: {}, Стб: {}",
        doc.status_bar_text(),
        line,
        column
    ));
    status_row.redraw();

    let symbol_state = (doc.id, doc.revision);
    if *last_symbol_state != Some(symbol_state) {
        sidebar.update_symbols(extract_symbols(&doc.current_content));
        *last_symbol_state = Some(symbol_state);
    }
    bottom_panel.update_info(line, column, &doc.sorted_breakpoints());
}

fn set_sidebar_visible(center: &mut Flex, sidebar: &mut CodeSidebar, visible: bool) {
    if visible {
        sidebar.root.show();
        center.fixed(&sidebar.root, SIDEBAR_WIDTH);
    } else {
        center.fixed(&sidebar.root, 0);
        sidebar.root.hide();
    }
    center.layout();
    center.redraw();
}

fn set_bottom_visible(work_area: &mut Flex, panel: &mut BottomPanel, visible: bool) {
    if visible {
        panel.root.show();
        work_area.fixed(&panel.root, BOTTOM_PANEL_HEIGHT);
    } else {
        work_area.fixed(&panel.root, 0);
        panel.root.hide();
    }
    work_area.layout();
    work_area.redraw();
}

fn show_bottom_panel(work_area: &mut Flex, panel: &mut BottomPanel, visible: &mut bool) {
    *visible = true;
    set_bottom_visible(work_area, panel, true);
}

fn display_build_state(
    doc_id: usize,
    build_states: &HashMap<usize, BuildState>,
    bottom_panel: &mut BottomPanel,
) {
    match build_states.get(&doc_id) {
        Some(BuildState::Running(path)) => {
            bottom_panel.clear_console();
            bottom_panel.append_log(
                &format!("Запуск сборки файла «{}»...", path.display()),
                None,
            );
        }
        Some(BuildState::Finished(output)) => bottom_panel.set_run_output(output),
        Some(BuildState::Failed(error)) => {
            bottom_panel.clear_console();
            bottom_panel.append_log(&format!("ОШИБКА: {}", error), None);
        }
        None => {
            bottom_panel.clear_console();
            bottom_panel.append_log("Для этой вкладки сборка ещё не запускалась.", None);
        }
    }
}

fn report_error(bottom_panel: &mut BottomPanel, error: &str) {
    bottom_panel.show_info_mode();
    bottom_panel.append_log(&format!("ОШИБКА: {}", error), None);
}

fn apply_preset_preserving_ux(cfg: &mut EditorStyleConfig, preset: ThemePreset) {
    let window_controls = cfg.window_controls;
    let font_family = cfg.font_family;
    let font_size = cfg.font_size;
    let cursor_shape = cfg.cursor_shape;
    let highlight_active_line = cfg.highlight_active_line;
    let highlight_matching_brackets = cfg.highlight_matching_brackets;
    let column_ruler = cfg.column_ruler;

    *cfg = EditorStyleConfig::from_preset(preset);
    cfg.window_controls = window_controls;
    cfg.font_family = font_family;
    cfg.font_size = font_size;
    cfg.cursor_shape = cursor_shape;
    cfg.highlight_active_line = highlight_active_line;
    cfg.highlight_matching_brackets = highlight_matching_brackets;
    cfg.column_ruler = column_ruler;
}

fn read_json_theme_file_dialog() -> Result<Option<(String, PathBuf)>, String> {
    let mut dialog = FileDialog::new(FileDialogType::BrowseFile);
    dialog.set_option(FileDialogOptions::UseFilterExt);
    dialog.set_title("Импорт цветовой схемы JSON");
    dialog.set_filter(JSON_THEME_DIALOG_FILTER);
    let path = match dialog.try_show() {
        Ok(FileDialogAction::Success) => dialog.filename(),
        Ok(FileDialogAction::Cancelled) => return Ok(None),
        Err(error) => return Err(format!("Ошибка диалога выбора JSON-схемы: {}", error)),
    };
    if path.as_os_str().is_empty() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Не удалось прочитать «{}»: {}", path.display(), e))?;
    Ok(Some((content, path)))
}
