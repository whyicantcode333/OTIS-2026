use crate::{
    model::{
        lexer::TokenCategory,
        style_config::{
            ColumnRuler, CursorShape, EditorStyleConfig, FontFamily, FontSlantWeight, ThemePreset,
            UiSkin, WindowControlsStyle,
        },
    },
    ui::{
        editor_tab::{AppMsg, resolve_fltk_font},
        theme::{
            configure_frameless_os_window, draw_frameless_window_border, fltk_rgb, style_button,
            style_choice, style_slider,
        },
        titlebar::{CustomTitleBar, TITLEBAR_HEIGHT},
    },
};
use fltk::{
    app,
    button::{Button, CheckButton},
    enums::{Align, Color, Event, Font, FrameType},
    frame::Frame,
    group::{Flex, FlexType},
    menu::Choice,
    prelude::*,
    valuator::HorValueSlider,
    widget::Widget,
    window::Window,
};
use std::{cell::RefCell, rc::Rc};

struct TokenRow {
    category: TokenCategory,
    name_lbl: Frame,
    preview_box: Frame,
    color_btn: Button,
    weight_choice: Choice,
}

/// Неблокирующее кастомное окно настройки стилей, палитр, граней UI и UX-параметров редактора.
pub struct StyleDialog {
    window: Window,
    titlebar: CustomTitleBar,
    live_cfg: Rc<RefCell<EditorStyleConfig>>,
    paste_receiver: Widget,
    preset_choice: Choice,
    btn_import_clip: Button,
    btn_import_file: Button,
    skin_choice: Choice,
    controls_choice: Choice,
    font_choice: Choice,
    size_slider: HorValueSlider,
    cursor_choice: Choice,
    ruler_choice: Choice,
    chk_active_line: CheckButton,
    chk_brackets: CheckButton,
    bg_preview: Frame,
    bg_btn: Button,
    btn_done: Button,
    hint_lbl: Frame,
    static_labels: Vec<Frame>,
    rows: Vec<TokenRow>,
}

impl StyleDialog {
    pub fn new(initial_cfg: &EditorStyleConfig, sender: app::Sender<AppMsg>) -> Self {
        let mut window = Window::default()
            .with_size(950, 620)
            .with_label("Оформление, палитры и параметры редактора")
            .center_screen();
        window.set_border(false);
        window.make_modal(false);

        let live_cfg = Rc::new(RefCell::new(initial_cfg.clone()));

        let mut static_labels = Vec::new();

        // Скрытый приёмник буфера обмена для импорта JSON-схемы в один клик (Windows / Linux / macOS)
        let mut paste_receiver = Widget::new(0, 0, 1, 1, None);
        paste_receiver.set_frame(FrameType::NoBox);
        {
            let tx_paste = sender;
            paste_receiver.handle(move |_, ev| {
                if ev == Event::Paste {
                    let text = app::event_text();
                    if !text.trim().is_empty() {
                        tx_paste.send(AppMsg::StyleImportedJsonText(text));
                    }
                    true
                } else {
                    false
                }
            });
        }

        let mut outer = Flex::default_fill().with_type(FlexType::Column);
        outer.set_margins(1, 1, 1, 1);
        outer.set_pad(0);

        // Кастомная шапка диалога с поддержкой выбранного стиля кнопок окна
        let titlebar = CustomTitleBar::new(
            &window,
            "Оформление, цветовые схемы и UX редактора",
            initial_cfg,
            false,
            move || {
                sender.send(AppMsg::CloseStyleDialog);
            },
            |_bar| {},
        );
        outer.fixed(&titlebar.bar, TITLEBAR_HEIGHT);

        let mut root = Flex::default().with_type(FlexType::Column);
        root.set_margins(18, 10, 18, 12);
        root.set_pad(7);

        // 1. Строка выбора цветовой схемы (15 тем: Тёмные ● / Светлые ○) + импорт JSON
        let mut preset_row = Flex::default().with_type(FlexType::Row);
        preset_row.set_pad(8);
        let mut lbl_preset = Frame::default()
            .with_label("Цветовая схема:")
            .with_align(Align::Inside | Align::Left);
        lbl_preset.set_label_font(Font::HelveticaBold);
        preset_row.fixed(&lbl_preset, 154);
        static_labels.push(lbl_preset);

        let mut preset_choice = Choice::default();
        for preset in ThemePreset::ALL {
            let badge = if preset.is_dark_preset() {
                "●"
            } else {
                "○"
            };
            preset_choice.add_choice(&format!("{} {}", badge, preset.display_name()));
        }
        preset_choice.add_choice("◆ Пользовательская (импорт JSON)");
        preset_choice
            .set_tooltip("● — тёмные темы (11), ○ — светлые темы (4). Смена применяется мгновенно");
        preset_choice.emit(sender, AppMsg::StylePresetChoiceChanged);

        let mut btn_import_clip = Button::default().with_label("Вставить JSON");
        btn_import_clip.set_tooltip(
            "Импортировать схему из буфера обмена (windowsterminalthemes.dev, VS Code, Zed или editor_styles.json)",
        );
        btn_import_clip.emit(sender, AppMsg::StyleImportClipboardJson);
        preset_row.fixed(&btn_import_clip, 136);

        let mut btn_import_file = Button::default().with_label("JSON-файл...");
        btn_import_file.set_tooltip("Загрузить JSON-палитру из файла на диске");
        btn_import_file.emit(sender, AppMsg::StyleImportFileJson);
        preset_row.fixed(&btn_import_file, 122);

        preset_row.end();
        root.fixed(&preset_row, 34);

        // 2. Строка выбора SDF-стиля граней UI (5 скинов) и стиля кнопок окна (3 варианта)
        let mut chrome_row = Flex::default().with_type(FlexType::Row);
        chrome_row.set_pad(8);
        let mut lbl_skin = Frame::default()
            .with_label("Стиль граней UI:")
            .with_align(Align::Inside | Align::Left);
        lbl_skin.set_label_font(Font::HelveticaBold);
        chrome_row.fixed(&lbl_skin, 154);
        static_labels.push(lbl_skin);

        let mut skin_choice = Choice::default();
        for skin in UiSkin::ALL {
            skin_choice.add_choice(skin.display_name());
        }
        skin_choice.set_tooltip("SDF-оформление кнопок, выпадающих списков, вкладок и панелей");
        skin_choice.emit(sender, AppMsg::StyleSkinChanged);

        let chrome_spacer = Frame::default();
        chrome_row.fixed(&chrome_spacer, 8);

        let mut lbl_controls = Frame::default()
            .with_label("Кнопки окна:")
            .with_align(Align::Inside | Align::Left);
        lbl_controls.set_label_font(Font::HelveticaBold);
        chrome_row.fixed(&lbl_controls, 110);
        static_labels.push(lbl_controls);

        let mut controls_choice = Choice::default();
        for ctl in WindowControlsStyle::ALL {
            controls_choice.add_choice(ctl.display_name());
        }
        controls_choice.set_tooltip("Стиль кнопок закрытия/разворота/сворачивания в шапке окна");
        controls_choice.emit(sender, AppMsg::StyleWindowControlsChanged);
        chrome_row.fixed(&controls_choice, 256);

        chrome_row.end();
        root.fixed(&chrome_row, 34);

        // 3. Строка выбора шрифта и его кегля
        let mut font_row = Flex::default().with_type(FlexType::Row);
        font_row.set_pad(8);
        let mut lbl_font = Frame::default()
            .with_label("Шрифт редактора:")
            .with_align(Align::Inside | Align::Left);
        lbl_font.set_label_font(Font::HelveticaBold);
        font_row.fixed(&lbl_font, 154);
        static_labels.push(lbl_font);

        let mut font_choice = Choice::default();
        for fam in FontFamily::ALL {
            font_choice.add_choice(fam.display_name());
        }
        font_choice.emit(sender, AppMsg::StyleFontChanged);

        let font_spacer = Frame::default();
        font_row.fixed(&font_spacer, 8);

        let mut lbl_size = Frame::default()
            .with_label("Размер (px):")
            .with_align(Align::Inside | Align::Left);
        lbl_size.set_label_font(Font::HelveticaBold);
        font_row.fixed(&lbl_size, 110);
        static_labels.push(lbl_size);

        let mut size_slider = HorValueSlider::default();
        size_slider.set_bounds(10.0, 28.0);
        size_slider.set_step(1.0, 1);
        size_slider
            .set_tooltip("Также меняется по Ctrl + Колесо мыши или Ctrl + / Ctrl - / Ctrl 0");
        size_slider.emit(sender, AppMsg::StyleFontSizeChanged);
        font_row.fixed(&size_slider, 256);

        font_row.end();
        root.fixed(&font_row, 34);

        // 4. Строка UX-параметров редактора: курсор, линейка колонок, активная строка и скобки
        let mut ux_row = Flex::default().with_type(FlexType::Row);
        ux_row.set_pad(8);
        let mut lbl_cursor = Frame::default()
            .with_label("Курсор и гиды:")
            .with_align(Align::Inside | Align::Left);
        lbl_cursor.set_label_font(Font::HelveticaBold);
        ux_row.fixed(&lbl_cursor, 154);
        static_labels.push(lbl_cursor);

        let mut cursor_choice = Choice::default();
        for shape in CursorShape::ALL {
            cursor_choice.add_choice(shape.display_name());
        }
        cursor_choice.set_tooltip("Форма текстового курсора в области кода");
        cursor_choice.emit(sender, AppMsg::StyleCursorShapeChanged);
        ux_row.fixed(&cursor_choice, 214);

        let mut lbl_ruler = Frame::default()
            .with_label("Линейка:")
            .with_align(Align::Inside | Align::Left);
        lbl_ruler.set_label_size(12);
        ux_row.fixed(&lbl_ruler, 64);
        static_labels.push(lbl_ruler);

        let mut ruler_choice = Choice::default();
        for ruler in ColumnRuler::ALL {
            ruler_choice.add_choice(ruler.display_name());
        }
        ruler_choice.set_tooltip("Вертикальная линия ограничения длины строки кода");
        ruler_choice.emit(sender, AppMsg::StyleGuidesChanged);
        ux_row.fixed(&ruler_choice, 150);

        let mut chk_active_line = CheckButton::default().with_label("Активная строка");
        chk_active_line
            .set_tooltip("Мягкая подсветка текущей строки курсора с сохранением цветов токенов");
        chk_active_line.set_label_size(12);
        chk_active_line.emit(sender, AppMsg::StyleGuidesChanged);
        ux_row.fixed(&chk_active_line, 150);

        let mut chk_brackets = CheckButton::default().with_label("Парные скобки");
        chk_brackets.set_tooltip("Подсветка парных {}, (), [] рядом с курсором");
        chk_brackets.set_label_size(12);
        chk_brackets.emit(sender, AppMsg::StyleGuidesChanged);
        ux_row.fixed(&chk_brackets, 142);

        ux_row.end();
        root.fixed(&ux_row, 34);

        // 5. Строка выбора цвета фона рабочей области
        let mut bg_row = Flex::default().with_type(FlexType::Row);
        bg_row.set_pad(8);
        let mut lbl_bg = Frame::default()
            .with_label("Фон редактора:")
            .with_align(Align::Inside | Align::Left);
        lbl_bg.set_label_font(Font::HelveticaBold);
        bg_row.fixed(&lbl_bg, 154);
        static_labels.push(lbl_bg);

        let mut bg_preview = Frame::default().with_label("  fn main() { /* фон поля кода */ }");
        bg_preview.set_align(Align::Inside | Align::Left);
        bg_preview.set_frame(FrameType::FlatBox);

        let mut bg_btn = Button::default();
        bg_btn.emit(sender, AppMsg::StylePickBackground);
        bg_row.fixed(&bg_btn, 184);

        bg_row.end();
        root.fixed(&bg_row, 36);

        // 6. Заголовок таблицы правил токенов
        let mut hdr = Flex::default().with_type(FlexType::Row);
        hdr.set_pad(10);
        let mut h_cat = Frame::default()
            .with_label("Категория токена")
            .with_align(Align::Inside | Align::Left);
        h_cat.set_label_font(Font::HelveticaBold);
        h_cat.set_label_size(12);
        hdr.fixed(&h_cat, 240);
        static_labels.push(h_cat);

        let mut h_prev = Frame::default()
            .with_label("Предпросмотр на текущем фоне")
            .with_align(Align::Inside | Align::Left);
        h_prev.set_label_font(Font::HelveticaBold);
        h_prev.set_label_size(12);
        static_labels.push(h_prev);

        let mut h_col = Frame::default()
            .with_label("Цвет")
            .with_align(Align::Inside | Align::Center);
        h_col.set_label_font(Font::HelveticaBold);
        h_col.set_label_size(12);
        hdr.fixed(&h_col, 134);
        static_labels.push(h_col);

        let mut h_style = Frame::default()
            .with_label("Начертание")
            .with_align(Align::Inside | Align::Center);
        h_style.set_label_font(Font::HelveticaBold);
        h_style.set_label_size(12);
        hdr.fixed(&h_style, 184);
        static_labels.push(h_style);
        hdr.end();
        root.fixed(&hdr, 24);

        // 7. Строки настройки каждой из 6 категорий синтаксиса
        let mut rows = Vec::with_capacity(TokenCategory::ALL.len());
        for &category in &TokenCategory::ALL {
            let mut row = Flex::default().with_type(FlexType::Row);
            row.set_pad(10);

            let mut name_lbl = Frame::default()
                .with_label(category.display_name())
                .with_align(Align::Inside | Align::Left);
            name_lbl.set_label_size(13);
            row.fixed(&name_lbl, 240);

            let mut preview_box = Frame::default().with_label(sample_code_for_category(category));
            preview_box.set_frame(FrameType::FlatBox);
            preview_box.set_align(Align::Inside | Align::Center);

            let mut color_btn = Button::default();
            color_btn.emit(sender, AppMsg::StylePickTokenColor(category));
            row.fixed(&color_btn, 134);

            let mut weight_choice = Choice::default();
            for w in FontSlantWeight::ALL {
                weight_choice.add_choice(w.display_name());
            }
            weight_choice.emit(sender, AppMsg::StyleWeightChanged(category));
            row.fixed(&weight_choice, 184);

            row.end();
            root.fixed(&row, 36);

            rows.push(TokenRow {
                category,
                name_lbl,
                preview_box,
                color_btn,
                weight_choice,
            });
        }

        let _spacer = Frame::default();

        // 8. Нижняя панель
        let mut footer = Flex::default().with_type(FlexType::Row);
        let mut hint_lbl = Frame::default()
            .with_label("Сохраняется в editor_styles.json  •  Импорт JSON совместим с windowsterminalthemes.dev / VS Code / Zed")
            .with_align(Align::Inside | Align::Left);
        hint_lbl.set_label_size(11);

        let mut btn_done = Button::default().with_label("Готово");
        btn_done.emit(sender, AppMsg::CloseStyleDialog);
        footer.fixed(&btn_done, 134);
        footer.end();
        root.fixed(&footer, 38);

        root.end();
        outer.end();
        window.end();

        window.set_callback(move |_| {
            if app::event() == Event::Close {
                sender.send(AppMsg::CloseStyleDialog);
            }
        });

        let draw_cfg = Rc::clone(&live_cfg);
        window.draw(move |win| {
            win.draw_children();
            let cfg = draw_cfg.borrow();
            draw_frameless_window_border(win.w(), win.h(), &cfg);
        });

        let mut dlg = Self {
            window,
            titlebar,
            live_cfg,
            paste_receiver,
            preset_choice,
            btn_import_clip,
            btn_import_file,
            skin_choice,
            controls_choice,
            font_choice,
            size_slider,
            cursor_choice,
            ruler_choice,
            chk_active_line,
            chk_brackets,
            bg_preview,
            bg_btn,
            btn_done,
            hint_lbl,
            static_labels,
            rows,
        };
        dlg.sync_from_config(initial_cfg);
        dlg
    }

    /// Открывает и выводит на передний план безрамочное окно настройки стилей.
    pub fn show(&mut self, cfg: &EditorStyleConfig) {
        self.sync_from_config(cfg);
        self.window.show();
        configure_frameless_os_window(&self.window, false);
    }

    /// Скрывает окно настройки стилей.
    pub fn hide(&mut self) {
        self.window.hide();
    }

    /// Запрашивает текст из системного буфера обмена и отправляет `AppMsg::StyleImportedJsonText`.
    pub fn request_clipboard_paste(&self) {
        app::paste_text(&self.paste_receiver);
    }

    pub fn selected_preset(&self) -> Option<ThemePreset> {
        ThemePreset::from_index(self.preset_choice.value())
    }

    pub fn selected_ui_skin(&self) -> UiSkin {
        UiSkin::from_index(self.skin_choice.value())
    }

    pub fn selected_window_controls(&self) -> WindowControlsStyle {
        WindowControlsStyle::from_index(self.controls_choice.value())
    }

    pub fn selected_font_family(&self) -> FontFamily {
        FontFamily::from_index(self.font_choice.value())
    }

    pub fn selected_font_size(&self) -> i32 {
        (self.size_slider.value().round() as i32).clamp(10, 28)
    }

    pub fn selected_cursor_shape(&self) -> CursorShape {
        CursorShape::from_index(self.cursor_choice.value())
    }

    pub fn selected_column_ruler(&self) -> ColumnRuler {
        ColumnRuler::from_index(self.ruler_choice.value())
    }

    pub fn selected_highlight_active_line(&self) -> bool {
        self.chk_active_line.is_checked()
    }

    pub fn selected_highlight_brackets(&self) -> bool {
        self.chk_brackets.is_checked()
    }

    pub fn selected_weight(&self, category: TokenCategory) -> Option<FontSlantWeight> {
        self.rows
            .iter()
            .find(|r| r.category == category)
            .map(|r| FontSlantWeight::from_index(r.weight_choice.value()))
    }

    /// Полностью синхронизирует значения И визуальное оформление самого окна настроек под активную тему.
    pub fn sync_from_config(&mut self, cfg: &EditorStyleConfig) {
        *self.live_cfg.borrow_mut() = cfg.clone();
        self.titlebar.apply_theme(cfg);

        let chrome = cfg.chrome_palette();
        let panel_col = Color::from_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
        let surface_col = Color::from_rgb(
            chrome.surface_bg.0,
            chrome.surface_bg.1,
            chrome.surface_bg.2,
        );
        let text_col = Color::from_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);
        let muted_col = Color::from_rgb(chrome.muted_fg.0, chrome.muted_fg.1, chrome.muted_fg.2);
        let neon_col = Color::from_rgb(chrome.neon_rgb.0, chrome.neon_rgb.1, chrome.neon_rgb.2);

        self.window.set_color(panel_col);

        for lbl in &mut self.static_labels {
            lbl.set_label_color(text_col);
        }
        self.hint_lbl.set_label_color(muted_col);

        let preset_idx = cfg
            .matching_preset_index()
            .unwrap_or(ThemePreset::ALL.len() as i32);
        self.preset_choice.set_value(preset_idx);
        style_choice(&mut self.preset_choice, cfg);

        style_button(&mut self.btn_import_clip, cfg);
        style_button(&mut self.btn_import_file, cfg);

        self.skin_choice.set_value(cfg.ui_skin.to_index());
        style_choice(&mut self.skin_choice, cfg);

        self.controls_choice
            .set_value(cfg.window_controls.to_index());
        style_choice(&mut self.controls_choice, cfg);

        self.font_choice.set_value(cfg.font_family.to_index());
        style_choice(&mut self.font_choice, cfg);

        self.size_slider.set_value(cfg.font_size as f64);
        style_slider(&mut self.size_slider, cfg);

        self.cursor_choice.set_value(cfg.cursor_shape.to_index());
        style_choice(&mut self.cursor_choice, cfg);

        self.ruler_choice.set_value(cfg.column_ruler.to_index());
        style_choice(&mut self.ruler_choice, cfg);

        for chk in [&mut self.chk_active_line, &mut self.chk_brackets] {
            chk.clear_visible_focus();
            chk.set_color(surface_col);
            chk.set_selection_color(neon_col);
            chk.set_label_color(text_col);
        }
        self.chk_active_line.set_checked(cfg.highlight_active_line);
        self.chk_brackets
            .set_checked(cfg.highlight_matching_brackets);

        let (bg_r, bg_g, bg_b) = cfg.background_rgb;
        let bg_color = fltk_rgb(bg_r, bg_g, bg_b);
        let plain = cfg.rule(TokenCategory::Plain);
        self.bg_preview.set_color(bg_color);
        self.bg_preview
            .set_label_color(fltk_rgb(plain.rgb.0, plain.rgb.1, plain.rgb.2));
        self.bg_preview
            .set_label_font(resolve_fltk_font(cfg.font_family, plain.weight));
        self.bg_preview.set_label_size(cfg.font_size.clamp(11, 16));
        self.bg_preview.redraw();

        self.bg_btn
            .set_label(&format!("Палитра #{:02X}{:02X}{:02X}", bg_r, bg_g, bg_b));
        style_button(&mut self.bg_btn, cfg);

        style_button(&mut self.btn_done, cfg);

        for row in &mut self.rows {
            let rule = cfg.rule(row.category);
            let (r, g, b) = rule.rgb;

            row.name_lbl.set_label_color(text_col);

            row.preview_box.set_color(bg_color);
            row.preview_box.set_label_color(fltk_rgb(r, g, b));
            row.preview_box
                .set_label_font(resolve_fltk_font(cfg.font_family, rule.weight));
            row.preview_box.set_label_size(cfg.font_size.clamp(11, 20));
            row.preview_box.redraw();

            row.color_btn
                .set_label(&format!("#{:02X}{:02X}{:02X}", r, g, b));
            style_button(&mut row.color_btn, cfg);

            row.weight_choice.set_value(rule.weight.to_index());
            style_choice(&mut row.weight_choice, cfg);
        }

        self.window.redraw();
    }
}

fn sample_code_for_category(category: TokenCategory) -> &'static str {
    match category {
        TokenCategory::Plain => "counter += items.len();",
        TokenCategory::Keyword => "pub async fn match let mut",
        TokenCategory::TypeOrMacro => "#[derive(Clone)] Option<T>",
        TokenCategory::StringLiteral => "\"Привет, Rust IDE!\"  '\\n'",
        TokenCategory::NumberLiteral => "0xFF_84  3.14159  100_000",
        TokenCategory::Comment => "// Комментарий /* TODO */",
    }
}
