use fltk::{app, group::Tabs, prelude::*, text::TextAttr, window::Window};
use ideeditor::{
    model::{
        analyzer::SearchMatch,
        style_config::{
            ColumnRuler, CursorShape, EditorStyleConfig, ThemePreset, UiSkin, WindowControlsStyle,
        },
    },
    ui::{
        bottom_panel::BottomPanel,
        editor_tab::{AppMsg, EditorTab, build_fltk_style_table},
        sidebar::CodeSidebar,
        style_dialog::StyleDialog,
        theme::{apply_global_fltk_theme, register_custom_frames},
    },
};
use std::collections::HashSet;

#[test]
fn extended_style_table_contains_search_breakpoint_active_line_and_bracket_layers() {
    let config = EditorStyleConfig::default();
    let table = build_fltk_style_table(&config);
    assert_eq!(table.len(), 15);
    // 'A'..'F' (0..6): базовые категории синтаксиса
    for entry in &table[0..6] {
        assert_eq!(entry.attr, TextAttr::None);
    }
    // 'G' (6): совпадения поиска
    assert_eq!(table[6].attr, TextAttr::BgColor);
    // 'H' (7): точки останова
    assert_eq!(table[7].attr, TextAttr::BgColorExt);
    // 'I'..'N' (8..14): активная строка курсора с сохранением цветов токенов
    for idx in 0..6 {
        assert_eq!(table[8 + idx].attr, TextAttr::BgColorExt);
        assert_eq!(table[8 + idx].color, table[idx].color);
    }
    // 'O' (14): парные скобки
    assert_eq!(table[14].attr, TextAttr::BgColor);
}

#[test]
fn all_15_presets_and_5_skins_build_valid_style_tables() {
    assert_eq!(
        EditorStyleConfig::default().matching_preset(),
        Some(ThemePreset::PureBlack)
    );
    for preset in ThemePreset::ALL {
        let mut cfg = EditorStyleConfig::from_preset(preset);
        for skin in UiSkin::ALL {
            cfg.ui_skin = skin;
            let chrome = cfg.chrome_palette();
            assert_eq!(chrome.is_dark, preset.is_dark_preset());
            let table = build_fltk_style_table(&cfg);
            assert_eq!(table.len(), 15);
        }
    }
}

#[test]
fn editor_tab_reacts_to_edits_themes_guides_and_keeps_style_buffer_in_sync() {
    if !gui_environment_available() {
        // На headless Linux виджеты FLTK нельзя создать без X-сервера.
        // На Windows и под xvfb тест выполняется полностью.
        return;
    }

    let _application = app::App::default();
    register_custom_frames();
    let (sender, receiver) = app::channel::<AppMsg>();
    let config = EditorStyleConfig {
        highlight_active_line: true,
        highlight_matching_brackets: true,
        column_ruler: ColumnRuler::Col100,
        ..Default::default()
    };
    apply_global_fltk_theme(&config);

    let window = Window::new(0, 0, 640, 420, None);
    let tabs = Tabs::new(0, 0, 640, 420, None);
    tabs.begin();
    let mut editor_tab = EditorTab::new(
        7,
        "test.rs",
        "fn main() {\n    println!(\"ok\");\n}\n",
        &config,
        (0, 28, 640, 392),
        sender,
    );
    tabs.end();
    window.end();

    // На позиции '{' парные фигурные скобки получают слот 'O', а активная строка — слоты 'I'..'N'
    let brace_pos = editor_tab.buffer.text().find('{').unwrap() as i32;
    editor_tab.editor.set_insert_position(brace_pos);
    editor_tab.refresh_cursor_decorations();
    let initial_styles = editor_tab.style_buffer.text();
    assert_eq!(initial_styles.matches('O').count(), 2);
    assert!(
        initial_styles.chars().any(|c| ('I'..='N').contains(&c)),
        "Активная строка должна использовать слоты I..N"
    );

    editor_tab.buffer.insert(0, "// тест UTF-8\n");
    let message = receiver.recv().expect("Изменение должно отправить AppMsg");
    assert!(matches!(message, AppMsg::BufferEdited(7, _)));
    assert_eq!(
        editor_tab.buffer.length(),
        editor_tab.style_buffer.length(),
        "TextBuffer и HighlightBuf должны оставаться байт-в-байт синхронными"
    );

    let mut breakpoints = HashSet::new();
    breakpoints.insert(2);
    editor_tab.set_breakpoints(&breakpoints);
    assert!(editor_tab.style_buffer.text().contains('H'));

    let match_start = editor_tab.buffer.text().find("println").unwrap();
    editor_tab.set_search_matches(&[SearchMatch {
        byte_start: match_start,
        byte_end: match_start + "println".len(),
        line: 3,
        col: 5,
        line_text: "    println!(\"ok\");".to_string(),
    }]);
    assert!(editor_tab.style_buffer.text().contains('G'));

    editor_tab.replace_text_without_history("fn changed() {}\n", 3);
    assert_eq!(editor_tab.buffer.text(), "fn changed() {}\n");
    assert_eq!(editor_tab.buffer.length(), editor_tab.style_buffer.length());

    let panel_win = Window::new(0, 0, 800, 220, None);
    let mut bottom_panel = BottomPanel::new(&config, sender);
    let mut sidebar = CodeSidebar::new(&config, sender);
    panel_win.end();

    let mut style_dialog = StyleDialog::new(&config, sender);

    // Проверяем живое переключение новых палитр, скинов, курсоров и кнопок окна
    for (preset, skin, controls, cursor) in [
        (
            ThemePreset::PureBlack,
            UiSkin::BasicFlat,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Line,
        ),
        (
            ThemePreset::HatsuneMiku,
            UiSkin::LiquidGlass,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Line,
        ),
        (
            ThemePreset::AutumnRose,
            UiSkin::TactileMatte,
            WindowControlsStyle::MonochromeDots,
            CursorShape::Line,
        ),
        (
            ThemePreset::MidnightAiress,
            UiSkin::LiquidGlass,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Heavy,
        ),
        (
            ThemePreset::NvidiaGreenProDark,
            UiSkin::ZedSharp,
            WindowControlsStyle::MinimalGlyphs,
            CursorShape::Block,
        ),
        (
            ThemePreset::PureWhite,
            UiSkin::BasicFlat,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Line,
        ),
        (
            ThemePreset::RosePine,
            UiSkin::LiquidGlass,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Line,
        ),
        (
            ThemePreset::GruvboxMaterialDark,
            UiSkin::TactileMatte,
            WindowControlsStyle::MonochromeDots,
            CursorShape::Block,
        ),
        (
            ThemePreset::KanagawaWave,
            UiSkin::ZedSharp,
            WindowControlsStyle::MinimalGlyphs,
            CursorShape::Heavy,
        ),
        (
            ThemePreset::VesperOled,
            UiSkin::ZedSharp,
            WindowControlsStyle::MonochromeDots,
            CursorShape::Line,
        ),
        (
            ThemePreset::SynthWave84,
            UiSkin::NeonOutlined,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Caret,
        ),
        (
            ThemePreset::RosePineDawn,
            UiSkin::LiquidGlass,
            WindowControlsStyle::MacTrafficLights,
            CursorShape::Line,
        ),
        (
            ThemePreset::EverforestLight,
            UiSkin::TactileMatte,
            WindowControlsStyle::MinimalGlyphs,
            CursorShape::Line,
        ),
    ] {
        let mut next_cfg = EditorStyleConfig::from_preset(preset);
        next_cfg.ui_skin = skin;
        next_cfg.window_controls = controls;
        next_cfg.cursor_shape = cursor;
        apply_global_fltk_theme(&next_cfg);
        editor_tab.apply_style_config(&next_cfg);
        bottom_panel.apply_theme(&next_cfg);
        sidebar.apply_theme(&next_cfg);
        style_dialog.sync_from_config(&next_cfg);
        assert_eq!(style_dialog.selected_preset(), Some(preset));
        assert_eq!(style_dialog.selected_ui_skin(), skin);
        assert_eq!(style_dialog.selected_window_controls(), controls);
        assert_eq!(style_dialog.selected_cursor_shape(), cursor);
    }

    bottom_panel.set_search_results(vec![SearchMatch {
        byte_start: 0,
        byte_end: 2,
        line: 1,
        col: 1,
        line_text: "fn changed() {}".to_string(),
    }]);
    assert_eq!(bottom_panel.search_match_count(), 1);
    bottom_panel.clear_stale_search_results();
    assert_eq!(bottom_panel.search_match_count(), 0);

    bottom_panel.update_info(3, 5, &[2, 7]);
    bottom_panel.show_info_mode();
    for idx in 1..=45 {
        bottom_panel.append_log(&format!("error[E0308]: compiler line #{idx}"), None);
    }
    bottom_panel.set_console_top_line(1);

    // Регрессионная проверка изоляции колеса мыши:
    // В едином окне (верх — редактор кода, низ — консоль компилятора с 45 строками)
    // прокрутка `Event::MouseWheel` над областью кода НЕ должна сдвигать `console_browser`.
    let mut combined_win = Window::new(40, 40, 800, 600, None);
    let combined_tabs = Tabs::new(0, 0, 800, 360, None);
    combined_tabs.begin();
    let _combined_editor = EditorTab::new(
        99,
        "wheel_isolation.rs",
        "fn short_file() {}\n",
        &config,
        (0, 28, 800, 332),
        sender,
    );
    combined_tabs.end();
    let mut combined_bottom = BottomPanel::new(&config, sender);
    combined_bottom.root.resize(0, 360, 800, 240);
    combined_bottom.root.layout();
    combined_win.end();
    combined_win.show();
    let _ = app::wait_for(0.05);

    combined_bottom.show_info_mode();
    for idx in 1..=50 {
        combined_bottom.append_log(&format!("warning: diagnostic output line #{idx}"), None);
    }
    combined_bottom.set_console_top_line(1);
    let _ = app::wait_for(0.02);
    let initial_console_pos = combined_bottom.console_scroll_position();
    assert_eq!(initial_console_pos, 0);

    // Если на X11 установлен `xdotool`, наводим реальный курсор в центр редактора кода
    // и прокручиваем колесо вниз 12 раз — консоль сборки обязана остаться на позиции 0.
    let win_x = combined_win.x();
    let win_y = combined_win.y();
    if let Ok(status) = std::process::Command::new("xdotool")
        .args([
            "mousemove",
            "--sync",
            &(win_x + 300).to_string(),
            &(win_y + 180).to_string(),
            "click",
            "--repeat",
            "12",
            "--delay",
            "5",
            "5",
        ])
        .status()
        && status.success()
    {
        let _ = app::wait_for(0.08);
        assert_eq!(
            combined_bottom.console_scroll_position(),
            initial_console_pos,
            "Прокрутка колеса мыши в зоне кода не должна прокручивать строки компилятора!"
        );

        // А при наведении курсора непосредственно на консоль сборки
        // прокрутка колеса мыши штатно листает строки компилятора.
        let ok = std::process::Command::new("xdotool")
            .args([
                "mousemove",
                "--sync",
                &(win_x + 550).to_string(),
                &(win_y + 490).to_string(),
                "click",
                "--repeat",
                "6",
                "--delay",
                "5",
                "5",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            let _ = app::wait_for(0.08);
            assert!(
                combined_bottom.console_scroll_position() > initial_console_pos,
                "При наведении курсора на саму консоль компилятора колесо мыши должно её листать!"
            );
        }
    }
    combined_win.hide();
}

fn gui_environment_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}
