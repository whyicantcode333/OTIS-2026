use crate::{
    model::{
        analyzer::SearchMatch,
        history::TextEditCommand,
        lexer::{TokenCategory, highlight_rust_to_style_string},
        style_config::{
            CursorShape, EditorStyleConfig, FontFamily, FontSlantWeight, ThemePreset, UiSkin,
        },
    },
    ui::theme::fltk_rgb,
};
use fltk::{
    app, draw,
    enums::{Align, Color, Event, Font, FrameType, Key, LabelType, Shortcut},
    group::{Flex, FlexType, Group},
    prelude::*,
    text::{PositionType, StyleTableEntryExt, TextAttr, TextBuffer, TextEditor, WrapMode},
    widget::Widget,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

/// Сообщения графического интерфейса (передаются через канал `app::channel`).
#[derive(Debug, Clone)]
pub enum AppMsg {
    FileNew,
    FileOpen,
    FileSave,
    FileSaveAs,
    CloseActiveTab,
    CloseTab(usize),
    ActivateTab(usize),
    WindowResized,
    AppExit,
    TabSwitched,
    BufferChanged(usize),
    BufferEdited(usize, TextEditCommand),
    HighlightReady,
    CursorMoved(usize),
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
    EditSelectAll,
    FormatCode,
    ToggleBreakpointCurrent,
    ToggleBreakpoint(usize, usize),
    ToggleSidebar,
    ToggleBottomPanel,
    ToggleTerminalCorner,
    HideBottomPanel,
    ShowSearchPanel,
    ShowInfoPanel,
    SidebarSymbolChosen,
    SearchFind,
    SearchQueryChanged,
    SearchNext,
    SearchReplace,
    SearchReplaceAll,
    SearchResultChosen,
    BreakpointItemChosen,
    ConsoleItemChosen,
    RunCurrent,
    RunnerReady,
    ZoomFontDelta(i32),
    ZoomFontReset,
    OpenStyleDialog,
    CloseStyleDialog,
    StyleApplyPreset(ThemePreset),
    StyleApplySkin(UiSkin),
    StylePresetChoiceChanged,
    StyleSkinChanged,
    StyleWindowControlsChanged,
    StyleCursorShapeChanged,
    StyleGuidesChanged,
    StyleFontChanged,
    StyleFontSizeChanged,
    StylePickBackground,
    StylePickTokenColor(TokenCategory),
    StyleWeightChanged(TokenCategory),
    StyleImportClipboardJson,
    StyleImportedJsonText(String),
    StyleImportFileJson,
}

#[derive(Clone, Copy)]
struct OverlayRenderState {
    ruler_columns: Option<usize>,
    bg_rgb: (u8, u8, u8),
    border_rgb: (u8, u8, u8),
}

/// Преобразует начертание шрифта в слот FLTK `Courier..CourierBoldItalic`,
/// к которому `theme::bind_code_font_family` привязывает выбранный современный шрифт.
pub fn resolve_fltk_font(_family: FontFamily, weight: FontSlantWeight) -> Font {
    match weight {
        FontSlantWeight::Regular => Font::Courier,
        FontSlantWeight::Bold => Font::CourierBold,
        FontSlantWeight::Italic => Font::CourierItalic,
        FontSlantWeight::BoldItalic => Font::CourierBoldItalic,
    }
}

fn resolve_fltk_cursor(shape: CursorShape) -> fltk::text::Cursor {
    match shape {
        CursorShape::Line => fltk::text::Cursor::Simple,
        CursorShape::Block => fltk::text::Cursor::Block,
        CursorShape::Heavy => fltk::text::Cursor::Heavy,
        CursorShape::Caret => fltk::text::Cursor::Caret,
    }
}

/// Формирует расширенную таблицу стилей FLTK (15 слотов `'A'..'O'`):
/// * `'A'..'F'` — 6 категорий синтаксиса;
/// * `'G'` — совпадение поиска (`BgColor`);
/// * `'H'` — строка точки останова (`BgColorExt`);
/// * `'I'..'N'` — те же 6 категорий синтаксиса на активной строке курсора (`BgColorExt`);
/// * `'O'` — парные скобки `{}`, `()`, `[]` рядом с курсором (`BgColor`).
pub fn build_fltk_style_table(cfg: &EditorStyleConfig) -> Vec<StyleTableEntryExt> {
    let chrome = cfg.chrome_palette();
    let background = fltk_rgb(
        cfg.background_rgb.0,
        cfg.background_rgb.1,
        cfg.background_rgb.2,
    );
    let mut entries = Vec::with_capacity(15);

    // 'A'..'F' (0..6): базовые категории синтаксиса
    for &category in &TokenCategory::ALL {
        let rule = cfg.rule(category);
        entries.push(StyleTableEntryExt {
            color: fltk_rgb(rule.rgb.0, rule.rgb.1, rule.rgb.2),
            font: resolve_fltk_font(cfg.font_family, rule.weight),
            size: cfg.font_size,
            attr: TextAttr::None,
            bgcolor: background,
        });
    }

    // 'G' (6): найденное совпадение поиска
    let plain = cfg.rule(TokenCategory::Plain);
    let search_bg = fltk_rgb(
        chrome.search_bg_rgb.0,
        chrome.search_bg_rgb.1,
        chrome.search_bg_rgb.2,
    );
    entries.push(StyleTableEntryExt {
        color: fltk_rgb(plain.rgb.0, plain.rgb.1, plain.rgb.2),
        font: resolve_fltk_font(cfg.font_family, FontSlantWeight::Bold),
        size: cfg.font_size,
        attr: TextAttr::BgColor,
        bgcolor: search_bg,
    });

    // 'H' (7): строка с точкой останова (Breakpoint)
    let breakpoint_bg = fltk_rgb(
        chrome.breakpoint_bg_rgb.0,
        chrome.breakpoint_bg_rgb.1,
        chrome.breakpoint_bg_rgb.2,
    );
    let bp_fg = if chrome.is_dark {
        fltk_rgb(255, 168, 178)
    } else {
        fltk_rgb(185, 28, 48)
    };
    entries.push(StyleTableEntryExt {
        color: bp_fg,
        font: resolve_fltk_font(cfg.font_family, plain.weight),
        size: cfg.font_size,
        attr: TextAttr::BgColorExt,
        bgcolor: breakpoint_bg,
    });

    // 'I'..'N' (8..14): категории синтаксиса на активной строке курсора (с сохранением цветов токенов)
    let active_line_bg = fltk_rgb(
        chrome.active_line_bg_rgb.0,
        chrome.active_line_bg_rgb.1,
        chrome.active_line_bg_rgb.2,
    );
    for &category in &TokenCategory::ALL {
        let rule = cfg.rule(category);
        entries.push(StyleTableEntryExt {
            color: fltk_rgb(rule.rgb.0, rule.rgb.1, rule.rgb.2),
            font: resolve_fltk_font(cfg.font_family, rule.weight),
            size: cfg.font_size,
            attr: TextAttr::BgColorExt,
            bgcolor: active_line_bg,
        });
    }

    // 'O' (14): парные скобки (), [], {} у позиции курсора
    let bracket_fg = if chrome.is_dark {
        fltk_rgb(chrome.neon_rgb.0, chrome.neon_rgb.1, chrome.neon_rgb.2)
    } else {
        fltk_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2)
    };
    let bracket_bg = fltk_rgb(
        chrome.accent_rgb.0,
        chrome.accent_rgb.1,
        chrome.accent_rgb.2,
    );
    entries.push(StyleTableEntryExt {
        color: bracket_fg,
        font: resolve_fltk_font(cfg.font_family, FontSlantWeight::Bold),
        size: cfg.font_size,
        attr: TextAttr::BgColor,
        bgcolor: bracket_bg,
    });

    entries
}

struct ModifyContext {
    buffer: TextBuffer,
    styles: TextBuffer,
    syntax: Rc<RefCell<String>>,
    replaying: Rc<Cell<bool>>,
}

/// Визуальный компонент одной вкладки редактора внутри контейнера `Tabs`.
#[derive(Clone)]
pub struct EditorTab {
    pub doc_id: usize,
    pub container: Flex,
    pub editor: TextEditor,
    pub buffer: TextBuffer,
    pub style_buffer: TextBuffer,
    syntax_styles: Rc<RefCell<String>>,
    search_ranges: Vec<(usize, usize)>,
    breakpoints: Rc<RefCell<HashSet<usize>>>,
    breakpoint_layer: Widget,
    overlay_state: Rc<Cell<OverlayRenderState>>,
    highlight_active_line: bool,
    highlight_matching_brackets: bool,
    last_decorated_cursor: Cell<i32>,
    is_replaying_history: Rc<Cell<bool>>,
    modify_context: Rc<RefCell<Option<ModifyContext>>>,
}

impl EditorTab {
    pub fn new(
        doc_id: usize,
        tab_title: &str,
        initial_text: &str,
        style_cfg: &EditorStyleConfig,
        area: (i32, i32, i32, i32),
        sender: app::Sender<AppMsg>,
    ) -> Self {
        let (x, y, w, h) = area;
        let mut container = Flex::new(x, y, w, h, None).with_type(FlexType::Row);
        container.set_label(&format!("  {}  ", tab_title));
        container.set_label_type(LabelType::None);
        container.set_margins(0, 0, 0, 0);
        container.set_pad(0);

        let mut buffer = TextBuffer::default();
        buffer.set_tab_distance(4);
        buffer.can_undo(false);

        let initial_styles = if initial_text.is_empty() {
            String::new()
        } else if initial_text.len() <= 64 * 1024 {
            highlight_rust_to_style_string(initial_text)
        } else {
            "A".repeat(initial_text.len())
        };
        let syntax_styles = Rc::new(RefCell::new(initial_styles.clone()));

        let mut style_buffer = TextBuffer::default();
        style_buffer.set_text(&initial_styles);
        if !initial_text.is_empty() {
            buffer.set_text(initial_text);
        }

        let mut editor_host = Group::default();
        let mut editor = TextEditor::new(
            editor_host.x(),
            editor_host.y(),
            editor_host.w(),
            editor_host.h(),
            None,
        );
        editor.set_frame(FrameType::FlatBox);
        editor.set_cursor_style(resolve_fltk_cursor(style_cfg.cursor_shape));
        editor.wrap_mode(WrapMode::None, 0);
        editor.set_linenumber_width(68);
        editor.set_linenumber_font(Font::Courier);
        editor.set_linenumber_align(Align::Right);
        editor.set_buffer(buffer.clone());

        let chrome = style_cfg.chrome_palette();
        let overlay_state = Rc::new(Cell::new(OverlayRenderState {
            ruler_columns: style_cfg.column_ruler.columns(),
            bg_rgb: style_cfg.background_rgb,
            border_rgb: chrome.border_rgb,
        }));

        let breakpoints = Rc::new(RefCell::new(HashSet::<usize>::new()));
        let mut breakpoint_layer = Widget::new(
            editor_host.x(),
            editor_host.y(),
            editor_host.w(),
            editor_host.h(),
            None,
        );
        breakpoint_layer.set_frame(FrameType::NoBox);

        {
            let marker_editor = editor.clone();
            let marker_buffer = buffer.clone();
            let marker_breakpoints = Rc::clone(&breakpoints);
            let render_state = Rc::clone(&overlay_state);
            breakpoint_layer.draw(move |layer| {
                let st = render_state.get();

                // 1. Направляющая максимальной ширины строки (80 / 100 / 120 символов)
                if let Some(cols) = st.ruler_columns {
                    let gutter_w = marker_editor.linenumber_width();
                    let text_left = marker_editor.x() + gutter_w;
                    let text_w = (marker_editor.w() - gutter_w - 16).max(0);
                    let text_h = (marker_editor.h() - 16).max(0);
                    if text_w > 24 && text_h > 10 {
                        let top_pos = marker_editor.xy_to_position(
                            text_left + 2,
                            marker_editor.y() + 4,
                            PositionType::Character,
                        );
                        let top_line_start = marker_editor.line_start(top_pos.max(0));
                        let (col0_x, _) = marker_editor.position_to_xy(top_line_start);
                        let base_x = if col0_x > 0 { col0_x } else { text_left + 3 };

                        draw::set_font(Font::Courier, marker_editor.text_size());
                        let char_w = draw::width("0").max(4.0);
                        let ruler_x = (base_x as f64 + char_w * (cols as f64)).round() as i32;

                        if ruler_x >= text_left && ruler_x < text_left + text_w {
                            let rr =
                                ((st.bg_rgb.0 as u16 * 3 + st.border_rgb.0 as u16 * 2) / 5) as u8;
                            let rg =
                                ((st.bg_rgb.1 as u16 * 3 + st.border_rgb.1 as u16 * 2) / 5) as u8;
                            let rb =
                                ((st.bg_rgb.2 as u16 * 3 + st.border_rgb.2 as u16 * 2) / 5) as u8;
                            draw::push_clip(text_left, marker_editor.y(), text_w, text_h);
                            draw::set_draw_rgb_color(rr, rg, rb);
                            draw::draw_yxline(
                                ruler_x,
                                marker_editor.y(),
                                marker_editor.y() + text_h - 1,
                            );
                            draw::pop_clip();
                        }
                    }
                }

                // 2. Красные маркеры активных точек останова в левой зоне поля номеров строк
                if !marker_breakpoints.borrow().is_empty() {
                    let text = marker_buffer.text();
                    draw::push_clip(layer.x(), layer.y(), 18, layer.h());
                    for &line in marker_breakpoints.borrow().iter() {
                        let position = byte_position_for_line_column(&text, line, 1) as i32;
                        let (_, row_y) = marker_editor.position_to_xy(position);
                        let marker_y = row_y + ((marker_editor.text_size() - 8) / 2).max(1);
                        if row_y > 0
                            && marker_y + 8 >= layer.y()
                            && marker_y < layer.y() + layer.h()
                        {
                            draw::draw_circle_fill(
                                layer.x() + 4,
                                marker_y,
                                8,
                                Color::from_rgb(232, 52, 72),
                            );
                        }
                    }
                    draw::pop_clip();
                }
            });
        }
        {
            let marker_editor = editor.clone();
            let marker_buffer = buffer.clone();
            breakpoint_layer.handle(move |layer, event| {
                let mx = app::event_x();
                let my = app::event_y();
                let inside = mx >= layer.x()
                    && mx < layer.x() + layer.w()
                    && my >= layer.y()
                    && my < layer.y() + layer.h();

                if event == Event::MouseWheel
                    && inside
                    && app::event_state().contains(Shortcut::Ctrl)
                {
                    match app::event_dy() {
                        app::MouseWheel::Up => sender.send(AppMsg::ZoomFontDelta(1)),
                        app::MouseWheel::Down => sender.send(AppMsg::ZoomFontDelta(-1)),
                        _ => {}
                    }
                    return true;
                }

                if event != Event::Push {
                    return false;
                }
                if mx < layer.x() || mx >= layer.x() + 16 {
                    return false;
                }
                let position = marker_editor.xy_to_position(
                    marker_editor.x() + marker_editor.linenumber_width() + 3,
                    my,
                    PositionType::Character,
                );
                let line = (marker_buffer.count_lines(0, position.max(0)) + 1) as usize;
                sender.send(AppMsg::ToggleBreakpoint(doc_id, line));
                true
            });
        }

        editor_host.end();
        container.end();
        container.layout();
        editor.resize(
            editor_host.x(),
            editor_host.y(),
            editor_host.w(),
            editor_host.h(),
        );
        breakpoint_layer.resize(
            editor_host.x(),
            editor_host.y(),
            editor_host.w(),
            editor_host.h(),
        );
        {
            let mut resize_editor = editor.clone();
            let mut resize_markers = breakpoint_layer.clone();
            editor_host.resize_callback(move |_host, x, y, w, h| {
                resize_editor.resize(x, y, w, h);
                resize_markers.resize(x, y, w, h);
            });
        }

        let is_replaying_history = Rc::new(Cell::new(false));
        let modify_context = Rc::new(RefCell::new(Some(ModifyContext {
            buffer: buffer.clone(),
            styles: style_buffer.clone(),
            syntax: Rc::clone(&syntax_styles),
            replaying: Rc::clone(&is_replaying_history),
        })));
        // FLTK 1.5.24 does not expose a callback registration token. A weak reference
        // keeps this callback from retaining its own native text buffer.
        let weak_context = Rc::downgrade(&modify_context);
        let sender_modify = sender;
        buffer.add_modify_callback(move |pos, inserted, deleted, _restyled, deleted_text| {
            if inserted <= 0 && deleted <= 0 {
                return;
            }
            let Some(context) = weak_context.upgrade() else {
                return;
            };
            let mut context = context.borrow_mut();
            let Some(context) = context.as_mut() else {
                return;
            };

            if deleted > 0 {
                context.styles.remove(pos, pos + deleted);
            }
            if inserted > 0 {
                context.styles.insert(pos, &"A".repeat(inserted as usize));
            }

            {
                let mut syntax = context.syntax.borrow_mut();
                let start = pos.max(0) as usize;
                let end = start.saturating_add(deleted.max(0) as usize);
                if end <= syntax.len() {
                    syntax.replace_range(start..end, &"A".repeat(inserted.max(0) as usize));
                } else {
                    *syntax = "A".repeat(context.buffer.length().max(0) as usize);
                }
            }

            if context.replaying.get() {
                return;
            }

            let inserted_text = if inserted > 0 {
                context
                    .buffer
                    .text_range(pos, pos + inserted)
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let cursor_before = pos.saturating_add(deleted);
            let cursor_after = pos.saturating_add(inserted);
            let command = TextEditCommand::new(
                pos.max(0) as usize,
                deleted_text,
                inserted_text,
                cursor_before,
                cursor_after,
            );
            sender_modify.send(AppMsg::BufferEdited(doc_id, command));
        });

        let buffer_for_events = buffer.clone();
        let mut marker_events = breakpoint_layer.clone();
        editor.handle(move |ed, event| match event {
            Event::Push => {
                let mouse_x = app::event_x();
                if mouse_x >= ed.x() && mouse_x < ed.x() + ed.linenumber_width() {
                    let position = ed.xy_to_position(
                        ed.x() + ed.linenumber_width() + 3,
                        app::event_y(),
                        PositionType::Character,
                    );
                    let line = (buffer_for_events.count_lines(0, position.max(0)) + 1) as usize;
                    sender.send(AppMsg::ToggleBreakpoint(doc_id, line));
                    true
                } else {
                    false
                }
            }
            Event::MouseWheel => {
                let mx = app::event_x();
                let my = app::event_y();
                let inside =
                    mx >= ed.x() && mx < ed.x() + ed.w() && my >= ed.y() && my < ed.y() + ed.h();
                if !inside {
                    return false;
                }
                if app::event_state().contains(Shortcut::Ctrl) {
                    match app::event_dy() {
                        app::MouseWheel::Up => sender.send(AppMsg::ZoomFontDelta(1)),
                        app::MouseWheel::Down => sender.send(AppMsg::ZoomFontDelta(-1)),
                        _ => {}
                    }
                    return true;
                }
                marker_events.redraw();
                sender.send(AppMsg::CursorMoved(doc_id));
                // Всегда поглощаем колесо мыши внутри редактора, чтобы C++ FLTK `Fl_Group`
                // не пересылал остаток скролла в консоль компилятора или боковую панель.
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && app::event_state().contains(Shortcut::Shift)
                    && app::event_key() == Key::from_char('z') =>
            {
                sender.send(AppMsg::EditRedo);
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && !app::event_state().contains(Shortcut::Shift)
                    && app::event_key() == Key::from_char('z') =>
            {
                sender.send(AppMsg::EditUndo);
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && app::event_key() == Key::from_char('y') =>
            {
                sender.send(AppMsg::EditRedo);
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && matches!(app::event_key(), k if k == Key::from_char('=') || k == Key::from_char('+')) =>
            {
                sender.send(AppMsg::ZoomFontDelta(1));
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && app::event_key() == Key::from_char('-') =>
            {
                sender.send(AppMsg::ZoomFontDelta(-1));
                true
            }
            Event::KeyDown
                if app::event_state().contains(Shortcut::Ctrl)
                    && app::event_key() == Key::from_char('0') =>
            {
                sender.send(AppMsg::ZoomFontReset);
                true
            }
            Event::KeyDown if app::event_key() == Key::F5 => {
                let position = ed.insert_position().max(0);
                let line = (buffer_for_events.count_lines(0, position) + 1) as usize;
                sender.send(AppMsg::ToggleBreakpoint(doc_id, line));
                true
            }
            Event::KeyUp | Event::Released | Event::Drag => {
                marker_events.redraw();
                sender.send(AppMsg::CursorMoved(doc_id));
                false
            }
            _ => false,
        });

        let mut tab = Self {
            doc_id,
            container,
            editor,
            buffer,
            style_buffer,
            syntax_styles,
            search_ranges: Vec::new(),
            breakpoints,
            breakpoint_layer,
            overlay_state,
            highlight_active_line: style_cfg.highlight_active_line,
            highlight_matching_brackets: style_cfg.highlight_matching_brackets,
            last_decorated_cursor: Cell::new(-1),
            is_replaying_history,
            modify_context,
        };
        tab.apply_style_config(style_cfg);
        tab.adjust_gutter_width();
        tab
    }

    /// Delete the detached widget tree with its buffers still alive.
    pub fn dispose(self) {
        self.modify_context.borrow_mut().take();
        if !self.container.was_deleted() {
            Flex::delete(self.container);
        }
    }

    pub fn apply_style_config(&mut self, cfg: &EditorStyleConfig) {
        let (bg_r, bg_g, bg_b) = cfg.background_rgb;
        let (gbg_r, gbg_g, gbg_b) = cfg.gutter_bg_rgb;
        let (gfg_r, gfg_g, gfg_b) = cfg.gutter_fg_rgb;
        let chrome = cfg.chrome_palette();
        let plain = cfg.rule(TokenCategory::Plain);

        self.highlight_active_line = cfg.highlight_active_line;
        self.highlight_matching_brackets = cfg.highlight_matching_brackets;
        self.overlay_state.set(OverlayRenderState {
            ruler_columns: cfg.column_ruler.columns(),
            bg_rgb: cfg.background_rgb,
            border_rgb: chrome.border_rgb,
        });

        self.container.set_color(fltk_rgb(bg_r, bg_g, bg_b));
        self.container.set_selection_color(fltk_rgb(
            chrome.inactive_tab_bg.0,
            chrome.inactive_tab_bg.1,
            chrome.inactive_tab_bg.2,
        ));
        self.container.set_label_color(fltk_rgb(
            chrome.muted_fg.0,
            chrome.muted_fg.1,
            chrome.muted_fg.2,
        ));

        self.editor.set_color(fltk_rgb(bg_r, bg_g, bg_b));
        self.editor
            .set_text_font(resolve_fltk_font(cfg.font_family, plain.weight));
        self.editor.set_text_size(cfg.font_size);
        self.editor
            .set_text_color(fltk_rgb(plain.rgb.0, plain.rgb.1, plain.rgb.2));
        self.editor
            .set_cursor_style(resolve_fltk_cursor(cfg.cursor_shape));
        self.editor.set_cursor_color(fltk_rgb(
            chrome.cursor_rgb.0,
            chrome.cursor_rgb.1,
            chrome.cursor_rgb.2,
        ));
        self.editor.set_selection_color(fltk_rgb(
            chrome.accent_rgb.0,
            chrome.accent_rgb.1,
            chrome.accent_rgb.2,
        ));

        self.editor
            .set_linenumber_bgcolor(fltk_rgb(gbg_r, gbg_g, gbg_b));
        self.editor
            .set_linenumber_fgcolor(fltk_rgb(gfg_r, gfg_g, gfg_b));
        self.editor.set_linenumber_font(Font::Courier);
        self.editor.set_linenumber_size((cfg.font_size - 2).max(10));

        self.adjust_gutter_width();
        self.editor
            .set_highlight_data_ext(self.style_buffer.clone(), build_fltk_style_table(cfg));
        self.rebuild_display_styles();
        self.editor.redisplay_range(0, self.buffer.length());
        self.editor.redraw();
        self.breakpoint_layer.redraw();
    }

    pub fn apply_highlight_string(&mut self, style_str: &str) {
        if style_str.len() != self.buffer.length().max(0) as usize {
            return;
        }
        *self.syntax_styles.borrow_mut() = style_str.to_string();
        self.rebuild_display_styles();
    }

    pub fn refresh_cursor_decorations(&mut self) {
        let cursor = self.editor.insert_position().max(0);
        if self.last_decorated_cursor.get() != cursor
            && (self.highlight_active_line || self.highlight_matching_brackets)
        {
            self.rebuild_display_styles();
        } else {
            self.breakpoint_layer.redraw();
        }
    }

    pub fn set_search_matches(&mut self, matches: &[SearchMatch]) {
        self.search_ranges = matches
            .iter()
            .map(|found| (found.byte_start, found.byte_end))
            .collect();
        self.rebuild_display_styles();
    }

    pub fn clear_search_highlights(&mut self) {
        if !self.search_ranges.is_empty() {
            self.search_ranges.clear();
            self.rebuild_display_styles();
        }
    }

    pub fn set_breakpoints(&mut self, breakpoints: &HashSet<usize>) {
        *self.breakpoints.borrow_mut() = breakpoints.clone();
        self.rebuild_display_styles();
        self.editor.redraw();
        self.breakpoint_layer.redraw();
    }

    pub fn replace_text_without_history(&mut self, text: &str, cursor_pos: i32) {
        self.is_replaying_history.set(true);
        self.buffer.set_text(text);
        self.is_replaying_history.set(false);
        *self.syntax_styles.borrow_mut() = "A".repeat(text.len());
        self.search_ranges.clear();
        self.editor
            .set_insert_position(cursor_pos.clamp(0, self.buffer.length()));
        self.editor.show_insert_position();
        self.adjust_gutter_width();
        self.rebuild_display_styles();
    }

    pub fn update_tab_label(&mut self, tab_title: &str) {
        self.container.set_label(&format!("  {}  ", tab_title));
    }

    pub fn adjust_gutter_width(&mut self) {
        let total_lines = (self.buffer.count_lines(0, self.buffer.length()) + 1).max(1);
        let digits = total_lines.to_string().len().max(3) as i32;
        let digit_w = ((self.editor.linenumber_size() * 3) / 4).max(9);
        let target_width = 38 + digits * digit_w;
        if self.editor.linenumber_width() != target_width {
            self.editor.set_linenumber_width(target_width);
            self.editor.redraw();
        }
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        let pos = self.editor.insert_position().max(0);
        let line = (self.buffer.count_lines(0, pos) + 1) as usize;
        let line_start = self.editor.line_start(pos);
        let col = self
            .buffer
            .text_range(line_start, pos)
            .map(|text| text.chars().count() + 1)
            .unwrap_or(1);
        (line, col)
    }

    pub fn current_line(&self) -> usize {
        self.cursor_line_col().0
    }

    pub fn goto_line(&mut self, line: usize, column: usize) {
        let text = self.buffer.text();
        let position = byte_position_for_line_column(&text, line, column) as i32;
        self.editor.set_insert_position(position);
        self.editor.show_insert_position();
        let _ = self.editor.take_focus();
        self.refresh_cursor_decorations();
    }

    fn rebuild_display_styles(&mut self) {
        let text = self.buffer.text();
        let cursor = self.editor.insert_position().clamp(0, text.len() as i32);
        self.last_decorated_cursor.set(cursor);

        let syntax_raw = self.syntax_styles.borrow();
        let mut styles = syntax_raw.as_bytes().to_vec();
        styles.resize(text.len(), b'A');
        styles.truncate(text.len());

        // 1. Подсветка активной строки курсора ('I'..'N') с сохранением цветов токенов 'A'..'F'
        if self.highlight_active_line && !styles.is_empty() {
            let active_line = (self.buffer.count_lines(0, cursor) + 1) as usize;
            if let Some((start, end)) = byte_range_for_line(&text, active_line) {
                for slot in &mut styles[start..end] {
                    if (b'A'..=b'F').contains(slot) {
                        *slot = *slot - b'A' + b'I';
                    }
                }
            }
        }

        // 2. Подсветка парных скобок (), [], {} ('O'), игнорируя строки ('D') и комментарии ('F')
        if self.highlight_matching_brackets
            && let Some((b1, b2)) =
                find_matching_brackets(text.as_bytes(), syntax_raw.as_bytes(), cursor as usize)
            && b1 < styles.len()
            && b2 < styles.len()
        {
            styles[b1] = b'O';
            styles[b2] = b'O';
        }

        // 3. Строки активных точек останова ('H')
        let breakpoint_lines: Vec<_> = self.breakpoints.borrow().iter().copied().collect();
        for line in breakpoint_lines {
            if let Some((start, end)) = byte_range_for_line(&text, line) {
                styles[start..end].fill(b'H');
            }
        }

        // 4. Совпадения поиска ('G')
        for &(start, end) in &self.search_ranges {
            if start <= end && end <= styles.len() {
                styles[start..end].fill(b'G');
            }
        }

        let style_text = String::from_utf8(styles).unwrap_or_else(|_| "A".repeat(text.len()));
        self.style_buffer.set_text(&style_text);
        self.editor.redisplay_range(0, self.buffer.length());
        self.editor.redraw();
        self.breakpoint_layer.redraw();
    }
}

fn find_matching_brackets(
    bytes: &[u8],
    syntax_styles: &[u8],
    cursor: usize,
) -> Option<(usize, usize)> {
    if bytes.is_empty() {
        return None;
    }
    let is_code_byte =
        |idx: usize| -> bool { !matches!(syntax_styles.get(idx).copied(), Some(b'D' | b'F')) };
    let is_bracket = |b: u8| matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}');

    let anchor = if cursor < bytes.len() && is_bracket(bytes[cursor]) && is_code_byte(cursor) {
        cursor
    } else if cursor > 0 && is_bracket(bytes[cursor - 1]) && is_code_byte(cursor - 1) {
        cursor - 1
    } else {
        return None;
    };

    let ch = bytes[anchor];
    let max_scan = 32 * 1024;

    match ch {
        b'(' | b'[' | b'{' => {
            let close = match ch {
                b'(' => b')',
                b'[' => b']',
                _ => b'}',
            };
            let limit = bytes.len().min(anchor.saturating_add(max_scan));
            let mut depth = 0i32;
            for (idx, &b) in bytes.iter().enumerate().take(limit).skip(anchor) {
                if !is_code_byte(idx) {
                    continue;
                }
                if b == ch {
                    depth += 1;
                } else if b == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((anchor, idx));
                    }
                }
            }
            None
        }
        b')' | b']' | b'}' => {
            let open = match ch {
                b')' => b'(',
                b']' => b'[',
                _ => b'{',
            };
            let min_idx = anchor.saturating_sub(max_scan);
            let mut depth = 0i32;
            for idx in (min_idx..=anchor).rev() {
                if !is_code_byte(idx) {
                    continue;
                }
                let b = bytes[idx];
                if b == ch {
                    depth += 1;
                } else if b == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((idx, anchor));
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn byte_range_for_line(text: &str, line: usize) -> Option<(usize, usize)> {
    if line == 0 {
        return None;
    }
    let start = if line == 1 {
        0
    } else {
        text.match_indices('\n').nth(line - 2)?.0 + 1
    };
    let end = text[start..]
        .find('\n')
        .map(|offset| start + offset + 1)
        .unwrap_or(text.len());
    (start < end).then_some((start, end))
}

fn byte_position_for_line_column(text: &str, line: usize, column: usize) -> usize {
    let line = line.max(1);
    let start = if line == 1 {
        0
    } else {
        match text.match_indices('\n').nth(line - 2) {
            Some((position, _)) => position + 1,
            None => return text.len(),
        }
    };
    let end = text[start..]
        .find('\n')
        .map(|offset| start + offset)
        .unwrap_or(text.len());
    let target_chars = column.saturating_sub(1);
    text[start..end]
        .char_indices()
        .nth(target_chars)
        .map(|(offset, _)| start + offset)
        .unwrap_or(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_and_column_navigation_is_utf8_safe() {
        let text = "первая\nабвг\nlast";
        assert_eq!(
            byte_position_for_line_column(text, 2, 3),
            "первая\nаб".len()
        );
        assert_eq!(byte_position_for_line_column(text, 99, 1), text.len());
    }

    #[test]
    fn line_ranges_include_newline_for_full_background() {
        let text = "one\ntwo\nthree";
        assert_eq!(byte_range_for_line(text, 2), Some((4, 8)));
        assert_eq!(&text[4..8], "two\n");
        assert_eq!(byte_range_for_line(text, 3), Some((8, 13)));
    }

    #[test]
    fn bracket_matcher_ignores_brackets_inside_strings_and_comments() {
        let code = "fn f() { let s = \"}\"; /* } */ }";
        let styles = highlight_rust_to_style_string(code);
        let open_brace = code.find('{').unwrap();
        let close_brace = code.rfind('}').unwrap();
        assert_eq!(
            find_matching_brackets(code.as_bytes(), styles.as_bytes(), open_brace),
            Some((open_brace, close_brace))
        );
        assert_eq!(
            find_matching_brackets(code.as_bytes(), styles.as_bytes(), close_brace + 1),
            Some((open_brace, close_brace))
        );
    }
}
