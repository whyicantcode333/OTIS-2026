use crate::{
    model::{
        analyzer::SourceLanguage,
        document::Workspace,
        style_config::{EditorStyleConfig, UiSkin},
    },
    ui::{editor_tab::AppMsg, theme::fltk_rgb},
};
use fltk::{
    app::{self, MouseButton},
    draw,
    enums::{Align, Cursor, Event, Font},
    prelude::*,
    widget::Widget,
};
use std::{cell::RefCell, rc::Rc};

pub const IDE_TAB_BAR_HEIGHT: i32 = 34;
const PLUS_RESERVED_WIDTH: i32 = 34;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabBarItem {
    pub doc_id: usize,
    pub title: String,
    pub is_dirty: bool,
    pub language: SourceLanguage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoverTarget {
    None,
    Tab(usize),
    TabClose(usize),
    NewTab,
}

#[derive(Clone, Copy, Debug)]
struct TabGeometry {
    doc_id: usize,
    x: i32,
    w: i32,
    close_x: i32,
    close_y: i32,
    close_size: i32,
}

struct TabBarState {
    items: Vec<TabBarItem>,
    active_id: Option<usize>,
    scroll_x: i32,
    hover: HoverTarget,
    pressed: HoverTarget,
    cfg: EditorStyleConfig,
    tab_widths: Vec<i32>,
    total_w: i32,
}

/// Современная полоса вкладок уровня VS Code / Zed с бейджем языка, индикатором
/// несохранённых правок `●`, кнопкой закрытия `×` на каждой вкладке и кнопкой `+`.
#[derive(Clone)]
pub struct IdeTabBar {
    pub widget: Widget,
    state: Rc<RefCell<TabBarState>>,
}

impl IdeTabBar {
    pub fn new(cfg: &EditorStyleConfig, sender: app::Sender<AppMsg>) -> Self {
        let state = Rc::new(RefCell::new(TabBarState {
            items: Vec::new(),
            active_id: None,
            scroll_x: 0,
            hover: HoverTarget::None,
            pressed: HoverTarget::None,
            cfg: cfg.clone(),
            tab_widths: Vec::new(),
            total_w: 0,
        }));

        let mut widget = Widget::default();
        widget.clear_visible_focus();
        {
            let st = Rc::clone(&state);
            widget.resize_callback(move |_, _, _, width, _| {
                st.borrow_mut().clamp_scroll(width);
            });
        }

        {
            let st = Rc::clone(&state);
            widget.draw(move |w| {
                let mut s = st.borrow_mut();
                draw_tab_bar(w.x(), w.y(), w.w(), w.h(), &mut s);
            });
        }

        {
            let st = Rc::clone(&state);
            widget.handle(move |w, ev| match ev {
                Event::Enter | Event::Move => {
                    let hit = {
                        let s = st.borrow();
                        hit_test_tab_bar(
                            w.x(),
                            w.y(),
                            w.w(),
                            w.h(),
                            &s,
                            app::event_x(),
                            app::event_y(),
                        )
                    };
                    let changed = {
                        let mut s = st.borrow_mut();
                        if s.hover != hit {
                            s.hover = hit;
                            true
                        } else {
                            false
                        }
                    };
                    if let Some(mut win) = w.window() {
                        win.set_cursor(if hit == HoverTarget::None {
                            Cursor::Default
                        } else {
                            Cursor::Hand
                        });
                    }
                    if changed {
                        w.redraw();
                    }
                    true
                }
                Event::Leave | Event::Hide | Event::Deactivate => {
                    let changed = {
                        let mut s = st.borrow_mut();
                        let had = s.hover != HoverTarget::None || s.pressed != HoverTarget::None;
                        s.hover = HoverTarget::None;
                        s.pressed = HoverTarget::None;
                        had
                    };
                    if let Some(mut win) = w.window() {
                        win.set_cursor(Cursor::Default);
                    }
                    if changed {
                        w.redraw();
                    }
                    true
                }
                Event::Push => {
                    let mx = app::event_x();
                    let my = app::event_y();
                    let hit = {
                        let s = st.borrow();
                        hit_test_tab_bar(w.x(), w.y(), w.w(), w.h(), &s, mx, my)
                    };
                    // Средняя кнопка мыши (колёсико) закрывает любую вкладку как в VS Code и браузерах
                    if app::event_mouse_button() == MouseButton::Middle {
                        if let HoverTarget::Tab(doc_id) | HoverTarget::TabClose(doc_id) = hit {
                            sender.send(AppMsg::CloseTab(doc_id));
                        }
                        return true;
                    }
                    if app::event_mouse_button() != MouseButton::Left {
                        return false;
                    }
                    {
                        let mut s = st.borrow_mut();
                        s.hover = hit;
                        s.pressed = hit;
                    }
                    // Переключение вкладки сразу по нажатию ЛКМ (если нажали не на крестик `×`)
                    if let HoverTarget::Tab(doc_id) = hit {
                        sender.send(AppMsg::ActivateTab(doc_id));
                    }
                    w.redraw();
                    true
                }
                Event::Drag => {
                    let hit = {
                        let s = st.borrow();
                        hit_test_tab_bar(
                            w.x(),
                            w.y(),
                            w.w(),
                            w.h(),
                            &s,
                            app::event_x(),
                            app::event_y(),
                        )
                    };
                    let mut s = st.borrow_mut();
                    if s.hover != hit {
                        s.hover = hit;
                        drop(s);
                        w.redraw();
                    }
                    true
                }
                Event::Released if app::event_mouse_button() != MouseButton::Left => false,
                Event::Released => {
                    let hit = {
                        let s = st.borrow();
                        hit_test_tab_bar(
                            w.x(),
                            w.y(),
                            w.w(),
                            w.h(),
                            &s,
                            app::event_x(),
                            app::event_y(),
                        )
                    };
                    let pressed = {
                        let mut s = st.borrow_mut();
                        let p = s.pressed;
                        s.pressed = HoverTarget::None;
                        s.hover = hit;
                        p
                    };
                    w.redraw();
                    if pressed == hit {
                        match hit {
                            HoverTarget::TabClose(doc_id) => sender.send(AppMsg::CloseTab(doc_id)),
                            HoverTarget::NewTab => sender.send(AppMsg::FileNew),
                            _ => {}
                        }
                    }
                    true
                }
                Event::MouseWheel => {
                    let mx = app::event_x();
                    let my = app::event_y();
                    if mx < w.x() || mx >= w.x() + w.w() || my < w.y() || my >= w.y() + w.h() {
                        return false;
                    }
                    let mut s = st.borrow_mut();
                    let max_scroll = s.max_scroll(w.w());
                    let delta = match app::event_dy() {
                        app::MouseWheel::Up => -48,
                        app::MouseWheel::Down => 48,
                        _ => match app::event_dx() {
                            app::MouseWheel::Left => -48,
                            app::MouseWheel::Right => 48,
                            _ => 0,
                        },
                    };
                    let next = (s.scroll_x + delta).clamp(0, max_scroll);
                    if next != s.scroll_x {
                        s.scroll_x = next;
                        s.hover = hit_test_tab_bar(w.x(), w.y(), w.w(), w.h(), &s, mx, my);
                        drop(s);
                        w.redraw();
                    }
                    true
                }
                _ => false,
            });
        }

        Self { widget, state }
    }

    pub fn sync_from_workspace(&mut self, workspace: &Workspace) {
        let new_active = workspace.active_doc().map(|d| d.id);
        let new_items: Vec<TabBarItem> = workspace
            .documents()
            .iter()
            .map(|doc| TabBarItem {
                doc_id: doc.id,
                title: doc.display_name(),
                is_dirty: doc.is_dirty,
                language: SourceLanguage::from_path_and_text(
                    doc.file_path.as_deref(),
                    &doc.current_content,
                ),
            })
            .collect();

        let mut s = self.state.borrow_mut();
        let active_changed = s.active_id != new_active;
        if s.items == new_items && !active_changed {
            return;
        }
        if s.items != new_items {
            s.tab_widths = measure_tab_widths(&new_items);
            s.total_w = s.tab_widths.iter().map(|width| width + 2).sum();
            s.items = new_items;
            s.hover = HoverTarget::None;
        }
        s.active_id = new_active;
        let width = self.widget.w();
        s.clamp_scroll(width);

        // Сохраняем ручную прокрутку, если новая активная вкладка уже видна.
        if active_changed && width > PLUS_RESERVED_WIDTH + 8 {
            s.reveal_active(width);
        }
        drop(s);
        self.widget.redraw();
    }

    pub fn apply_theme(&mut self, cfg: &EditorStyleConfig) {
        self.state.borrow_mut().cfg = cfg.clone();
        self.widget.redraw();
    }
}

impl TabBarState {
    fn max_scroll(&self, width: i32) -> i32 {
        (self.total_w - tab_viewport_width(width)).max(0)
    }

    fn clamp_scroll(&mut self, width: i32) {
        self.scroll_x = self.scroll_x.clamp(0, self.max_scroll(width));
    }

    fn reveal_active(&mut self, width: i32) {
        let avail = tab_viewport_width(width);
        let mut left = 0;
        for (item, &tab_w) in self.items.iter().zip(&self.tab_widths) {
            if Some(item.doc_id) == self.active_id {
                let right = left + tab_w;
                if left < self.scroll_x || tab_w > avail {
                    self.scroll_x = left;
                } else if right > self.scroll_x + avail {
                    self.scroll_x = (right - avail + 12).min(left);
                }
                break;
            }
            left += tab_w + 2;
        }
        self.clamp_scroll(width);
    }
}

fn tab_viewport_width(width: i32) -> i32 {
    (width - PLUS_RESERVED_WIDTH - 8).max(0)
}

fn measure_tab_widths(items: &[TabBarItem]) -> Vec<i32> {
    draw::set_font(Font::Helvetica, 12);
    items
        .iter()
        .map(|item| {
            let (tw, _) = draw::measure(&item.title, false);
            let badge_w = match item.language {
                SourceLanguage::Cpp => 28,
                SourceLanguage::Rust | SourceLanguage::Python => 24,
                SourceLanguage::C => 18,
                SourceLanguage::PlainText => 12,
            };
            let dirty_extra = if item.is_dirty { 10 } else { 0 };
            (12 + badge_w + 6 + tw + dirty_extra + 28).clamp(108, 224)
        })
        .collect()
}

fn tab_geometries(
    bar_x: i32,
    bar_y: i32,
    bar_h: i32,
    state: &TabBarState,
) -> impl Iterator<Item = TabGeometry> + '_ {
    let first_x = bar_x + 4 - state.scroll_x;
    state
        .items
        .iter()
        .zip(&state.tab_widths)
        .scan(first_x, move |cursor_x, (item, &w)| {
            let x = *cursor_x;
            *cursor_x += w + 2;
            let close_size = 18;
            Some(TabGeometry {
                doc_id: item.doc_id,
                x,
                w,
                close_x: x + w - close_size - 6,
                close_y: bar_y + (bar_h - close_size) / 2,
                close_size,
            })
        })
}

fn plus_button_rect(
    bar_x: i32,
    bar_y: i32,
    bar_w: i32,
    bar_h: i32,
    total_tabs_w: i32,
    scroll_x: i32,
) -> (i32, i32, i32, i32) {
    let size = 24;
    let max_x = bar_x + bar_w - size - 6;
    let natural_x = bar_x + 6 + total_tabs_w - scroll_x;
    let px = natural_x.min(max_x).max(bar_x + 4);
    let py = bar_y + (bar_h - size) / 2;
    (px, py, size, size)
}

fn hit_test_tab_bar(
    bar_x: i32,
    bar_y: i32,
    bar_w: i32,
    bar_h: i32,
    state: &TabBarState,
    mx: i32,
    my: i32,
) -> HoverTarget {
    if mx < bar_x || mx >= bar_x + bar_w || my < bar_y || my >= bar_y + bar_h {
        return HoverTarget::None;
    }
    let (px, py, pw, ph) =
        plus_button_rect(bar_x, bar_y, bar_w, bar_h, state.total_w, state.scroll_x);
    if mx >= px && mx < px + pw && my >= py && my < py + ph {
        return HoverTarget::NewTab;
    }

    let tabs_clip_right = bar_x + (bar_w - PLUS_RESERVED_WIDTH).max(1);
    if mx >= tabs_clip_right {
        return HoverTarget::None;
    }

    for g in tab_geometries(bar_x, bar_y, bar_h, state) {
        if mx >= g.x && mx < g.x + g.w && my >= bar_y + 2 && my < bar_y + bar_h {
            // Расширяем зону попадания по крестику на 2px вокруг иконки для комфортного клика мышью
            if mx >= g.close_x - 2
                && mx < g.close_x + g.close_size + 2
                && my >= g.close_y - 2
                && my < g.close_y + g.close_size + 2
            {
                return HoverTarget::TabClose(g.doc_id);
            }
            return HoverTarget::Tab(g.doc_id);
        }
    }

    HoverTarget::None
}

fn blend_rgb(a: (u8, u8, u8), b: (u8, u8, u8), num: u16, den: u16) -> (u8, u8, u8) {
    let inv = den.saturating_sub(num);
    (
        ((a.0 as u16 * inv + b.0 as u16 * num) / den) as u8,
        ((a.1 as u16 * inv + b.1 as u16 * num) / den) as u8,
        ((a.2 as u16 * inv + b.2 as u16 * num) / den) as u8,
    )
}

fn language_badge_spec(lang: SourceLanguage, muted: (u8, u8, u8)) -> (&'static str, (u8, u8, u8)) {
    match lang {
        SourceLanguage::Rust => ("RS", (230, 126, 72)),
        SourceLanguage::Cpp => ("C++", (88, 170, 246)),
        SourceLanguage::C => ("C", (102, 188, 224)),
        SourceLanguage::Python => ("PY", (232, 192, 74)),
        SourceLanguage::PlainText => ("•", muted),
    }
}

fn draw_tab_bar(bar_x: i32, bar_y: i32, bar_w: i32, bar_h: i32, state: &mut TabBarState) {
    if bar_w <= 4 || bar_h <= 4 {
        return;
    }
    let chrome = state.cfg.chrome_palette();
    let strip_bg = chrome.tab_strip_bg;
    let editor_bg = state.cfg.background_rgb;
    let border = chrome.border_rgb;

    // 1. Фон полосы вкладок + нижняя разделительная линия 1px
    draw::set_draw_color(fltk_rgb(strip_bg.0, strip_bg.1, strip_bg.2));
    draw::draw_rectf(bar_x, bar_y, bar_w, bar_h);
    draw::set_draw_color(fltk_rgb(border.0, border.1, border.2));
    draw::draw_xyline(bar_x, bar_y + bar_h - 1, bar_x + bar_w - 1);

    state.clamp_scroll(bar_w);
    let tabs_clip_w = (bar_w - PLUS_RESERVED_WIDTH).max(1);

    // 2. Вкладки в области прокрутки
    draw::push_clip(bar_x, bar_y, tabs_clip_w, bar_h);
    let geoms = tab_geometries(bar_x, bar_y, bar_h, state);
    for (item, g) in state.items.iter().zip(geoms) {
        if g.x + g.w < bar_x || g.x > bar_x + tabs_clip_w {
            continue;
        }
        let is_active = state.active_id == Some(item.doc_id);
        let is_tab_hovered = matches!(
            state.hover,
            HoverTarget::Tab(id) | HoverTarget::TabClose(id) if id == item.doc_id
        );
        let is_close_hovered = state.hover == HoverTarget::TabClose(item.doc_id);

        let top_y = bar_y + 3;
        let tab_h = if is_active { bar_h - 3 } else { bar_h - 4 };
        let tab_bg = if is_active {
            editor_bg
        } else if is_tab_hovered {
            blend_rgb(strip_bg, chrome.surface_bg, 3, 5)
        } else {
            blend_rgb(strip_bg, chrome.panel_bg, 1, 3)
        };

        // Тело вкладки
        draw::set_draw_color(fltk_rgb(tab_bg.0, tab_bg.1, tab_bg.2));
        draw::draw_rectf(g.x, top_y, g.w, tab_h);

        // Боковые и верхняя грани вкладки
        draw::set_draw_color(fltk_rgb(border.0, border.1, border.2));
        draw::draw_yxline(g.x, top_y + 1, bar_y + bar_h - 2);
        draw::draw_yxline(g.x + g.w - 1, top_y + 1, bar_y + bar_h - 2);
        draw::draw_xyline(g.x + 1, top_y, g.x + g.w - 2);

        // Верхняя акцентная полоса активной вкладки (2px)
        if is_active {
            let accent = match state.cfg.ui_skin {
                UiSkin::NeonOutlined | UiSkin::LiquidGlass => chrome.neon_rgb,
                _ => blend_rgb(chrome.accent_rgb, chrome.neon_rgb, 3, 5),
            };
            draw::set_draw_color(fltk_rgb(accent.0, accent.1, accent.2));
            draw::draw_rectf(g.x, top_y, g.w, 2);
        }

        // Языковой бейдж слева
        let (badge_txt, badge_rgb) = language_badge_spec(item.language, chrome.muted_fg);
        draw::set_font(Font::HelveticaBold, 9);
        let (bw, _) = draw::measure(badge_txt, false);
        let badge_x = g.x + 9;
        draw::set_draw_color(fltk_rgb(badge_rgb.0, badge_rgb.1, badge_rgb.2));
        draw::draw_text2(
            badge_txt,
            badge_x,
            bar_y + 1,
            bw + 4,
            bar_h,
            Align::Left | Align::Inside,
        );

        // Имя файла с аккуратным обрезанием до зоны индикатора `●` и крестика `×`
        let text_x = badge_x + bw + 6;
        let dirty_space = if item.is_dirty { 11 } else { 0 };
        let text_max_w = (g.close_x - dirty_space - 4 - text_x).max(16);
        let label_rgb = if is_active || is_tab_hovered {
            chrome.text_fg
        } else {
            chrome.muted_fg
        };
        draw::set_font(
            if is_active {
                Font::HelveticaBold
            } else {
                Font::Helvetica
            },
            12,
        );
        draw::set_draw_color(fltk_rgb(label_rgb.0, label_rgb.1, label_rgb.2));
        draw::push_clip(text_x, bar_y, text_max_w, bar_h);
        draw::draw_text2(
            &item.title,
            text_x,
            bar_y + 1,
            text_max_w + 40,
            bar_h,
            Align::Left | Align::Inside,
        );
        draw::pop_clip();

        // Точка несохранённых изменений `●` перед кнопкой закрытия `×`
        if item.is_dirty {
            let dot_rgb = chrome.neon_rgb;
            draw::set_draw_color(fltk_rgb(dot_rgb.0, dot_rgb.1, dot_rgb.2));
            let dot_d = 6;
            draw::draw_pie(
                g.close_x - 10,
                bar_y + (bar_h - dot_d) / 2,
                dot_d,
                dot_d,
                0.0,
                360.0,
            );
        }

        // Кнопка закрытия `×` на КАЖДОЙ вкладке
        if is_close_hovered {
            let pill = blend_rgb(tab_bg, (224, 68, 84), 2, 5);
            draw::set_draw_color(fltk_rgb(pill.0, pill.1, pill.2));
            draw::draw_rounded_rectf(g.close_x, g.close_y, g.close_size, g.close_size, 4);
        }
        let cross_rgb = if is_close_hovered {
            if chrome.is_dark {
                (255, 224, 228)
            } else {
                (176, 28, 44)
            }
        } else if is_active || is_tab_hovered {
            blend_rgb(tab_bg, chrome.text_fg, 4, 5)
        } else {
            blend_rgb(tab_bg, chrome.muted_fg, 3, 5)
        };
        draw::set_draw_color(fltk_rgb(cross_rgb.0, cross_rgb.1, cross_rgb.2));
        let cx = g.close_x + g.close_size / 2;
        let cy = g.close_y + g.close_size / 2;
        let r = 4;
        draw::set_line_style(draw::LineStyle::Solid, 2);
        draw::draw_line(cx - r, cy - r, cx + r, cy + r);
        draw::draw_line(cx - r, cy + r, cx + r, cy - r);
        draw::set_line_style(draw::LineStyle::Solid, 0);
    }
    draw::pop_clip();

    // 3. Кнопка `+` (новая вкладка) справа от открытых вкладок
    let (px, py, pw, ph) =
        plus_button_rect(bar_x, bar_y, bar_w, bar_h, state.total_w, state.scroll_x);
    if state.hover == HoverTarget::NewTab {
        let hover_bg = blend_rgb(strip_bg, chrome.surface_bg, 4, 5);
        draw::set_draw_color(fltk_rgb(hover_bg.0, hover_bg.1, hover_bg.2));
        draw::draw_rounded_rectf(px, py, pw, ph, 5);
    }
    let plus_rgb = if state.hover == HoverTarget::NewTab {
        chrome.text_fg
    } else {
        chrome.muted_fg
    };
    draw::set_draw_color(fltk_rgb(plus_rgb.0, plus_rgb.1, plus_rgb.2));
    let pcx = px + pw / 2;
    let pcy = py + ph / 2;
    draw::set_line_style(draw::LineStyle::Solid, 2);
    draw::draw_line(pcx - 5, pcy, pcx + 5, pcy);
    draw::draw_line(pcx, pcy - 5, pcx, pcy + 5);
    draw::set_line_style(draw::LineStyle::Solid, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamped_offset_keeps_hit_testing_in_sync_after_resize_and_removal() {
        let mut state = TabBarState {
            items: (0..3)
                .map(|doc_id| TabBarItem {
                    doc_id,
                    title: String::new(),
                    is_dirty: false,
                    language: SourceLanguage::PlainText,
                })
                .collect(),
            active_id: Some(2),
            scroll_x: 0,
            hover: HoverTarget::None,
            pressed: HoverTarget::None,
            cfg: EditorStyleConfig::default(),
            tab_widths: vec![108; 3],
            total_w: 330,
        };

        state.reveal_active(200);
        assert_eq!(state.scroll_x, 172);
        assert_eq!(
            hit_test_tab_bar(0, 0, 300, 34, &state, 58, 17),
            HoverTarget::Tab(2)
        );

        state.clamp_scroll(300);
        assert_eq!(state.scroll_x, 72);
        assert_eq!(
            hit_test_tab_bar(0, 0, 300, 34, &state, 58, 17),
            HoverTarget::Tab(1)
        );

        state.items.pop();
        state.tab_widths.pop();
        state.total_w -= 110;
        state.clamp_scroll(300);
        assert_eq!(state.scroll_x, 0);
        assert_eq!(
            hit_test_tab_bar(0, 0, 300, 34, &state, 58, 17),
            HoverTarget::Tab(0)
        );
    }
}
