use crate::{
    model::style_config::{EditorStyleConfig, UiSkin, WindowControlsStyle},
    ui::{
        editor_tab::AppMsg,
        theme::{
            ControlPixel, draw_glass_bar_background, fltk_rgb, style_button,
            with_transparent_controls,
        },
    },
};
use fltk::{
    app::{self, MouseButton},
    button::Button,
    draw,
    enums::{Align, Color, ColorDepth, Cursor, Event, Font, FrameType},
    group::{Flex, FlexType},
    image::RgbImage,
    prelude::*,
    widget::Widget,
    window::Window,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

pub const TITLEBAR_HEIGHT: i32 = 38;
pub type GripColor = Rc<RefCell<(u8, u8, u8)>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct DotsCacheKey {
    phys_w: i32,
    phys_h: i32,
    panel_rgb: (u8, u8, u8),
    text_rgb: (u8, u8, u8),
    muted_rgb: (u8, u8, u8),
    is_dark: bool,
    controls_style: WindowControlsStyle,
    hovered_dot: Option<usize>,
    pressed_dot: Option<usize>,
}

#[derive(Clone)]
struct HeaderThemeState {
    panel_rgb: (u8, u8, u8),
    border_rgb: (u8, u8, u8),
    neon_rgb: (u8, u8, u8),
    text_rgb: (u8, u8, u8),
    muted_rgb: (u8, u8, u8),
    is_dark: bool,
    ui_skin: UiSkin,
    controls_style: WindowControlsStyle,
    title: String,
    document_dirty: bool,
    hovered_dot: Option<usize>,
    pressed_dot: Option<usize>,
    watch_active: bool,
    dots_cache: HashMap<DotsCacheKey, RgbImage>,
    sidebar_open: bool,
    bottom_open: bool,
    hovered_right_icon: Option<usize>,
    pressed_right_icon: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct DragSession {
    active: bool,
    start_root: (i32, i32),
    offset: (i32, i32),
}

/// Кастомная безрамочная шапка окна в стиле macOS / Linux с 3 чёткими цветными точками в углу.
#[derive(Clone)]
pub struct CustomTitleBar {
    pub bar: Flex,
    dots_widget: Widget,
    drag_widget: Widget,
    run_button: Option<Button>,
    right_icons: Option<Widget>,
    state: Rc<RefCell<HeaderThemeState>>,
}

impl CustomTitleBar {
    /// Создаёт безрамочную шапку с тремя кнопками-точками (Закрыть / Свернуть / Развернуть)
    /// и областью перетаскивания окна мышью.
    pub fn new<F, C>(
        win: &Window,
        initial_title: &str,
        cfg: &EditorStyleConfig,
        allow_maximize: bool,
        on_close: C,
        build_extra_left: F,
    ) -> Self
    where
        F: FnOnce(&mut Flex),
        C: FnMut() + 'static,
    {
        Self::build_internal(
            win,
            initial_title,
            cfg,
            allow_maximize,
            None,
            on_close,
            build_extra_left,
        )
    }

    /// Создаёт главную шапку IDE с адаптивной областью перетаскивания (без обрезающегося имени файла)
    /// и кнопками управления раскладкой панелей в правом верхнем углу в стиле VS Code (`◧`, `⬓`, `⚙`).
    pub fn new_ide_header<F, C>(
        win: &Window,
        cfg: &EditorStyleConfig,
        sender: app::Sender<AppMsg>,
        on_close: C,
        build_extra_left: F,
    ) -> Self
    where
        F: FnOnce(&mut Flex),
        C: FnMut() + 'static,
    {
        Self::build_internal(
            win,
            "IDE Editor",
            cfg,
            true,
            Some(sender),
            on_close,
            build_extra_left,
        )
    }

    fn build_internal<F, C>(
        win: &Window,
        initial_title: &str,
        cfg: &EditorStyleConfig,
        allow_maximize: bool,
        ide_sender: Option<app::Sender<AppMsg>>,
        mut on_close: C,
        build_extra_left: F,
    ) -> Self
    where
        F: FnOnce(&mut Flex),
        C: FnMut() + 'static,
    {
        let chrome = cfg.chrome_palette();
        let state = Rc::new(RefCell::new(HeaderThemeState {
            panel_rgb: chrome.panel_bg,
            border_rgb: chrome.border_rgb,
            neon_rgb: chrome.neon_rgb,
            text_rgb: chrome.text_fg,
            muted_rgb: chrome.muted_fg,
            is_dark: chrome.is_dark,
            ui_skin: cfg.ui_skin,
            controls_style: cfg.window_controls,
            title: initial_title.to_string(),
            document_dirty: false,
            hovered_dot: None,
            pressed_dot: None,
            watch_active: false,
            dots_cache: HashMap::new(),
            sidebar_open: true,
            bottom_open: true,
            hovered_right_icon: None,
            pressed_right_icon: None,
        }));

        let mut bar = Flex::default().with_type(FlexType::Row);
        bar.set_frame(FrameType::NoBox);
        bar.set_margins(4, 0, 8, 0);
        bar.set_pad(4);

        // 1. Три круглые цветные точки управления окном (HiDPI 16x MSAA + мягкое затемнение/вдавливание при наведении)
        let mut dots_widget = Widget::default();
        bar.fixed(&dots_widget, 74);

        // 2. Опциональные элементы слева (компактное меню Файл / Вид в главном окне)
        build_extra_left(&mut bar);

        // 3. Растягиваемая центральная зона заголовка (перетаскивание окна + двойной клик)
        let mut drag_widget = Widget::default();

        let run_button = ide_sender.map(|sender| {
            let mut slot = Flex::default().with_type(FlexType::Column);
            slot.set_margins(0, 5, 0, 5);
            let mut button = Button::default().with_label("▶ Запуск  F9");
            button.set_label_font(Font::HelveticaBold);
            button.set_label_size(13);
            button.set_tooltip("Сохранить и запустить текущий файл (F9)");
            button.emit(sender, AppMsg::RunCurrent);
            slot.end();
            bar.fixed(&slot, 122);
            button
        });

        // 4. Правые кнопки быстрой раскладки панелей (как в правом верхнем углу VS Code)
        let right_icons = if ide_sender.is_some() {
            let w = Widget::default();
            bar.fixed(&w, 94);
            Some(w)
        } else {
            None
        };

        bar.end();

        // ВАЖНО: при перерисовке фона шапки принудительно отрисовываем КАЖДЫЙ дочерний виджет (`draw_child`),
        // чтобы при частичном обновлении (`Damage::Child`) соседние элементы никогда не затирались фоном!
        {
            let st = Rc::clone(&state);
            bar.draw(move |b| {
                let (panel_rgb, is_dark, ui_skin) = {
                    let s = st.borrow();
                    (s.panel_rgb, s.is_dark, s.ui_skin)
                };
                draw_glass_bar_background(
                    b.x(),
                    b.y(),
                    b.w(),
                    b.h(),
                    panel_rgb,
                    is_dark,
                    ui_skin,
                    true,
                );
                if b.w() > 0 && b.h() > 1 {
                    // The bottom separator belongs to the bar, not its children.
                    draw::push_clip(b.x(), b.y(), b.w(), b.h() - 1);
                    with_transparent_controls(|| {
                        for idx in 0..b.children() {
                            if let Some(mut child) = b.child(idx) {
                                b.draw_child(&mut child);
                            }
                        }
                    });
                    draw::pop_clip();
                }
            });
        }

        // Отрисовка 3 цветных точек в физическом HiDPI-разрешении монитора с кэшированием состояний наведения
        {
            let st = Rc::clone(&state);
            let win_dpi = win.clone();
            dots_widget.draw(move |w| {
                let dpi = win_dpi.pixels_per_unit().clamp(1.0, 4.0);
                let phys_w = ((w.w() as f32) * dpi).round().max(4.0) as i32;
                let phys_h = ((w.h() as f32) * dpi).round().max(4.0) as i32;

                let mut s = st.borrow_mut();
                if s.dots_cache.len() > 24 {
                    s.dots_cache.clear();
                }

                let key = DotsCacheKey {
                    phys_w,
                    phys_h,
                    panel_rgb: s.panel_rgb,
                    text_rgb: s.text_rgb,
                    muted_rgb: s.muted_rgb,
                    is_dark: s.is_dark,
                    controls_style: s.controls_style,
                    hovered_dot: s.hovered_dot,
                    pressed_dot: s.pressed_dot,
                };

                if !s.dots_cache.contains_key(&key)
                    && let Some(mut img) = build_hidpi_traffic_lights(key, dpi, allow_maximize)
                {
                    img.scale(w.w(), w.h(), false, true);
                    s.dots_cache.insert(key, img);
                }

                if let Some(img) = s.dots_cache.get_mut(&key) {
                    img.draw(w.x(), w.y(), w.w(), w.h());
                }
            });
        }

        // Интерактивное наведение (затемнение + лёгкое вдавливание) и клик по 3 точкам
        {
            let st = Rc::clone(&state);
            let mut win_ctrl = win.clone();
            dots_widget.handle(move |w, ev| {
                let active_hit = |mx: i32, my: i32| {
                    hit_test_dot(w.x(), w.y(), w.h(), mx, my)
                        .filter(|&idx| idx < 2 || allow_maximize)
                };

                // Запускает лёгкий таймер проверки реальной позиции курсора ОС (`app::get_mouse`),
                // чтобы эффект наведения гарантированно снимался при уходе мыши за край безрамочного окна,
                // при сворачивании, разворачивании или открытии диалогов.
                let ensure_hover_watchdog =
                    |st_ref: &Rc<RefCell<HeaderThemeState>>, wid: &Widget, win_ref: &Window| {
                        let should_start = {
                            let mut s = st_ref.borrow_mut();
                            if s.hovered_dot.is_some() && !s.watch_active {
                                s.watch_active = true;
                                true
                            } else {
                                false
                            }
                        };
                        if should_start {
                            let st_w = Rc::clone(st_ref);
                            let mut wid_w = wid.clone();
                            let win_w = win_ref.clone();
                            app::add_timeout3(0.05, move |handle| {
                                let mut s = st_w.borrow_mut();
                                let widget_alive = !wid_w.was_deleted();
                                if !widget_alive || win_w.was_deleted() || !win_w.shown() {
                                    s.hovered_dot = None;
                                    s.pressed_dot = None;
                                    s.watch_active = false;
                                    drop(s);
                                    if widget_alive {
                                        wid_w.redraw();
                                    }
                                    return;
                                }
                                if s.pressed_dot.is_some() {
                                    app::repeat_timeout3(0.05, handle);
                                    return;
                                }
                                let (mx_root, my_root) = app::get_mouse();
                                let mx_local = mx_root - win_w.x();
                                let my_local = my_root - win_w.y();
                                let now_hit = hit_test_dot(
                                    wid_w.x(),
                                    wid_w.y(),
                                    wid_w.h(),
                                    mx_local,
                                    my_local,
                                )
                                .filter(|&idx| idx < 2 || allow_maximize);

                                if now_hit != s.hovered_dot {
                                    s.hovered_dot = now_hit;
                                    let keep = now_hit.is_some();
                                    s.watch_active = keep;
                                    drop(s);
                                    wid_w.redraw();
                                    if keep {
                                        app::repeat_timeout3(0.05, handle);
                                    }
                                } else if s.hovered_dot.is_some() {
                                    app::repeat_timeout3(0.05, handle);
                                } else {
                                    s.watch_active = false;
                                }
                            });
                        }
                    };

                match ev {
                    Event::Push | Event::Released
                        if app::event_mouse_button() != MouseButton::Left =>
                    {
                        false
                    }
                    Event::Enter | Event::Move => {
                        let hit = active_hit(app::event_x(), app::event_y());
                        let changed = {
                            let mut s = st.borrow_mut();
                            if s.hovered_dot != hit {
                                s.hovered_dot = hit;
                                true
                            } else {
                                false
                            }
                        };
                        if changed {
                            w.redraw();
                        }
                        if hit.is_some() {
                            ensure_hover_watchdog(&st, w, &win_ctrl);
                        }
                        true
                    }
                    Event::Leave | Event::Unfocus | Event::Deactivate | Event::Hide => {
                        let mut s = st.borrow_mut();
                        if s.hovered_dot.is_some() || s.pressed_dot.is_some() {
                            s.hovered_dot = None;
                            s.pressed_dot = None;
                            drop(s);
                            w.redraw();
                        }
                        true
                    }
                    Event::Push => {
                        let hit = active_hit(app::event_x(), app::event_y());
                        {
                            let mut s = st.borrow_mut();
                            s.hovered_dot = hit;
                            s.pressed_dot = hit;
                        }
                        w.redraw();
                        if hit.is_some() {
                            ensure_hover_watchdog(&st, w, &win_ctrl);
                        }
                        true
                    }
                    Event::Drag => {
                        let hit = active_hit(app::event_x(), app::event_y());
                        let mut s = st.borrow_mut();
                        if s.hovered_dot != hit {
                            s.hovered_dot = hit;
                            drop(s);
                            w.redraw();
                        }
                        true
                    }
                    Event::Released => {
                        let hit = active_hit(app::event_x(), app::event_y());
                        let prev_pressed = {
                            let mut s = st.borrow_mut();
                            let prev = s.pressed_dot.take();
                            // Сразу «отжимаем» кнопку после клика, чтобы при сворачивании/разворачивании/закрытии
                            // эффект нажатия никогда не застревал!
                            s.hovered_dot = None;
                            prev
                        };
                        w.redraw();

                        if prev_pressed.is_some() && prev_pressed == hit {
                            match hit {
                                Some(0) => on_close(),
                                Some(1) => win_ctrl.iconize(),
                                Some(2) if allow_maximize => {
                                    if win_ctrl.maximize_active() {
                                        win_ctrl.un_maximize();
                                    } else {
                                        win_ctrl.maximize();
                                    }
                                }
                                _ => {}
                            }
                        }
                        true
                    }
                    _ => false,
                }
            });
        }

        // Отрисовка центральной области шапки:
        // - в главном окне IDE вместо длинного обрезающегося имени файла рисуется лаконичная
        //   капсула рабочего пространства (и автоматически скрывается на узком окне);
        // - во вспомогательных диалогах выводится заголовок диалога строго внутри свободной зоны.
        let is_ide_main = ide_sender.is_some();
        {
            let st = Rc::clone(&state);
            drag_widget.draw(move |w| {
                let s = st.borrow();
                if is_ide_main {
                    // Показываем компактный бейдж только когда в зоне перетаскивания достаточно места
                    let badge_text = "ideeditor";
                    draw::set_font(Font::HelveticaBold, 11);
                    let (tw, _) = draw::measure(badge_text, false);
                    let pill_w = (tw + 28).max(96);
                    let pill_h = 22;
                    if w.w() >= pill_w + 36 {
                        let parent_cx = w
                            .parent()
                            .map(|p| p.x() + p.w() / 2)
                            .unwrap_or_else(|| w.x() + w.w() / 2);
                        let px = (parent_cx - pill_w / 2)
                            .max(w.x() + 8)
                            .min(w.x() + w.w() - pill_w - 8);
                        let py = w.y() + (w.h() - pill_h) / 2;

                        let pill_bg = (
                            ((s.panel_rgb.0 as u16 * 3 + s.border_rgb.0 as u16) / 4) as u8,
                            ((s.panel_rgb.1 as u16 * 3 + s.border_rgb.1 as u16) / 4) as u8,
                            ((s.panel_rgb.2 as u16 * 3 + s.border_rgb.2 as u16) / 4) as u8,
                        );
                        draw::set_draw_color(fltk_rgb(pill_bg.0, pill_bg.1, pill_bg.2));
                        draw::draw_rounded_rectf(px, py, pill_w, pill_h, 6);
                        draw::set_draw_color(fltk_rgb(
                            s.border_rgb.0,
                            s.border_rgb.1,
                            s.border_rgb.2,
                        ));
                        draw::draw_rounded_rect(px, py, pill_w, pill_h, 6);

                        let dot_size = 6;
                        let dot_gap = 6;
                        let text_w = if s.document_dirty {
                            let w = pill_w - dot_gap - dot_size;
                            let tx = px + (w - tw) / 2;
                            let (r, g, b) = s.neon_rgb;
                            draw::set_draw_color(fltk_rgb(r, g, b));
                            draw::draw_pie(
                                tx + tw + dot_gap,
                                py + (pill_h - dot_size) / 2,
                                dot_size,
                                dot_size,
                                0.0,
                                360.0,
                            );
                            w
                        } else {
                            pill_w
                        };
                        draw::set_draw_color(fltk_rgb(s.muted_rgb.0, s.muted_rgb.1, s.muted_rgb.2));
                        draw::draw_text2(badge_text, px, py, text_w, pill_h, Align::Center);
                    }
                } else if w.w() >= 48 {
                    draw::set_font(Font::Helvetica, 13);
                    draw::set_draw_color(fltk_rgb(s.text_rgb.0, s.text_rgb.1, s.text_rgb.2));
                    draw::push_clip(w.x() + 6, w.y(), (w.w() - 12).max(1), w.h());
                    draw::draw_text2(&s.title, w.x() + 6, w.y(), w.w() - 12, w.h(), Align::Center);
                    draw::pop_clip();
                }
            });
        }

        // Перетаскивание окна с пропорциональной привязкой к курсору при «отрыве» из полноэкранного режима
        {
            let mut win_drag = win.clone();
            let drag_session = Rc::new(RefCell::new(DragSession::default()));
            drag_widget.handle(move |_w, ev| match ev {
                Event::Push | Event::Released if app::event_mouse_button() != MouseButton::Left => {
                    false
                }
                Event::Push => {
                    if allow_maximize && app::event_clicks() {
                        drag_session.borrow_mut().active = false;
                        if win_drag.maximize_active() {
                            win_drag.un_maximize();
                        } else {
                            win_drag.maximize();
                        }
                        return true;
                    }

                    let mx = app::event_x_root();
                    let my = app::event_y_root();
                    *drag_session.borrow_mut() = DragSession {
                        active: true,
                        start_root: (mx, my),
                        offset: (mx - win_drag.x(), my - win_drag.y()),
                    };
                    true
                }
                Event::Drag => {
                    let mut ds = drag_session.borrow_mut();
                    if !ds.active {
                        return true;
                    }

                    let mx = app::event_x_root();
                    let my = app::event_y_root();

                    if win_drag.maximize_active() {
                        // Не срываем развёрнутое окно от случайного микродвижения < 4px при обычном клике
                        if (mx - ds.start_root.0).abs() + (my - ds.start_root.1).abs() < 4 {
                            return true;
                        }

                        // Запоминаем относительную долю по ширине экрана, где курсор держит шапку
                        let max_w = win_drag.w().max(1) as f32;
                        let ratio = ((mx - win_drag.x()) as f32 / max_w).clamp(0.18, 0.86);
                        let grab_y = (my - win_drag.y()).clamp(6, TITLEBAR_HEIGHT - 6);

                        win_drag.un_maximize();

                        // Ставим восстановленное окно прямо под курсор мыши в ту же пропорциональную точку шапки
                        let restored_w = win_drag.w();
                        let min_dx = 200.min((restored_w / 2).max(80));
                        let max_dx = (restored_w - 36).max(min_dx);
                        let new_dx =
                            ((restored_w as f32 * ratio).round() as i32).clamp(min_dx, max_dx);

                        ds.offset = (new_dx, grab_y);
                        win_drag.set_pos(mx - new_dx, my - grab_y);
                        return true;
                    }

                    let (dx, dy) = ds.offset;
                    win_drag.set_pos(mx - dx, my - dy);
                    true
                }
                Event::Released | Event::Hide | Event::Deactivate => {
                    drag_session.borrow_mut().active = false;
                    true
                }
                _ => false,
            });
        }

        let mut right_icons = right_icons;
        if let (Some(icons_w), Some(sender)) = (&mut right_icons, ide_sender) {
            let st_draw = Rc::clone(&state);
            icons_w.draw(move |w| {
                let s = st_draw.borrow();
                draw_ide_layout_icons(w.x(), w.y(), w.w(), w.h(), &s);
            });

            let st_ev = Rc::clone(&state);
            let mut win_cursor = win.clone();
            icons_w.handle(move |w, ev| match ev {
                Event::Push | Event::Released if app::event_mouse_button() != MouseButton::Left => {
                    false
                }
                Event::Enter | Event::Move => {
                    let hit = hit_test_layout_icon(
                        w.x(),
                        w.y(),
                        w.w(),
                        w.h(),
                        app::event_x(),
                        app::event_y(),
                    );
                    let changed = {
                        let mut s = st_ev.borrow_mut();
                        if s.hovered_right_icon != hit {
                            s.hovered_right_icon = hit;
                            true
                        } else {
                            false
                        }
                    };
                    win_cursor.set_cursor(if hit.is_some() {
                        Cursor::Hand
                    } else {
                        Cursor::Default
                    });
                    if changed {
                        w.redraw();
                    }
                    true
                }
                Event::Leave | Event::Hide | Event::Deactivate => {
                    let mut s = st_ev.borrow_mut();
                    let changed = s.hovered_right_icon.is_some() || s.pressed_right_icon.is_some();
                    s.hovered_right_icon = None;
                    s.pressed_right_icon = None;
                    drop(s);
                    win_cursor.set_cursor(Cursor::Default);
                    if changed {
                        w.redraw();
                    }
                    true
                }
                Event::Push => {
                    let hit = hit_test_layout_icon(
                        w.x(),
                        w.y(),
                        w.w(),
                        w.h(),
                        app::event_x(),
                        app::event_y(),
                    );
                    {
                        let mut s = st_ev.borrow_mut();
                        s.hovered_right_icon = hit;
                        s.pressed_right_icon = hit;
                    }
                    w.redraw();
                    true
                }
                Event::Released => {
                    let hit = hit_test_layout_icon(
                        w.x(),
                        w.y(),
                        w.w(),
                        w.h(),
                        app::event_x(),
                        app::event_y(),
                    );
                    let prev = {
                        let mut s = st_ev.borrow_mut();
                        let p = s.pressed_right_icon.take();
                        s.hovered_right_icon = hit;
                        p
                    };
                    w.redraw();
                    if prev.is_some() && prev == hit {
                        match hit {
                            Some(0) => sender.send(AppMsg::ToggleSidebar),
                            Some(1) => sender.send(AppMsg::ToggleTerminalCorner),
                            Some(2) => sender.send(AppMsg::OpenStyleDialog),
                            _ => {}
                        }
                    }
                    true
                }
                _ => false,
            });
        }

        Self {
            bar,
            dots_widget,
            drag_widget,
            run_button,
            right_icons,
            state,
        }
    }

    /// Обновляет текст заголовка в шапке окна.
    pub fn set_title(&mut self, title: &str) {
        let mut s = self.state.borrow_mut();
        if s.title != title {
            s.title = title.to_string();
            drop(s);
            self.bar.redraw();
        }
    }

    pub fn set_document_dirty(&mut self, dirty: bool) {
        let mut s = self.state.borrow_mut();
        if s.document_dirty != dirty {
            s.document_dirty = dirty;
            drop(s);
            self.drag_widget.redraw();
        }
    }

    /// Синхронизирует подсветку кнопок раскладки в правом верхнем углу (`◧` боковая / `⬓` нижняя консоль).
    pub fn set_layout_state(&mut self, sidebar_open: bool, bottom_open: bool) {
        let mut s = self.state.borrow_mut();
        if s.sidebar_open != sidebar_open || s.bottom_open != bottom_open {
            s.sidebar_open = sidebar_open;
            s.bottom_open = bottom_open;
            drop(s);
            if let Some(w) = &mut self.right_icons {
                w.redraw();
            }
            self.bar.redraw();
        }
    }

    pub fn set_run_busy(&mut self, busy: bool) {
        if let Some(button) = &mut self.run_button
            && button.active() == busy
        {
            if busy {
                button.set_label("Выполняется…");
                button.set_tooltip("Сборка или запуск уже выполняется");
                button.deactivate();
            } else {
                button.set_label("▶ Запуск  F9");
                button.set_tooltip("Сохранить и запустить текущий файл (F9)");
                button.activate();
            }
            self.bar.redraw();
        }
    }

    /// Обновляет цвета и скин шапки при переключении темы.
    pub fn apply_theme(&mut self, cfg: &EditorStyleConfig) {
        let chrome = cfg.chrome_palette();
        {
            let mut st = self.state.borrow_mut();
            st.panel_rgb = chrome.panel_bg;
            st.border_rgb = chrome.border_rgb;
            st.neon_rgb = chrome.neon_rgb;
            st.text_rgb = chrome.text_fg;
            st.muted_rgb = chrome.muted_fg;
            st.is_dark = chrome.is_dark;
            st.ui_skin = cfg.ui_skin;
            st.controls_style = cfg.window_controls;
            st.dots_cache.clear();
        }
        if let Some(button) = &mut self.run_button {
            style_button(button, cfg);
            let (r, g, b) = chrome.surface_bg;
            let (ar, ag, ab) = chrome.accent_rgb;
            button.set_color(Color::color_average(
                fltk_rgb(r, g, b),
                fltk_rgb(ar, ag, ab),
                0.78,
            ));
        }
        self.dots_widget.redraw();
        self.drag_widget.redraw();
        if let Some(w) = &mut self.right_icons {
            w.redraw();
        }
        self.bar.redraw();
    }
}

/// Создаёт компактный уголок изменения размера в правом нижнем углу безрамочного окна.
pub fn create_resize_grip(
    win: &Window,
    cfg: &EditorStyleConfig,
    min_width: i32,
    min_height: i32,
) -> (Widget, GripColor) {
    let chrome = cfg.chrome_palette();
    let grip_color = Rc::new(RefCell::new(chrome.muted_fg));

    let mut grip = Widget::default();
    {
        let gc = Rc::clone(&grip_color);
        grip.draw(move |w| {
            let (r, g, b) = *gc.borrow();
            draw::set_draw_rgb_color(r, g, b);
            let bx = w.x() + w.w() - 5;
            let by = w.y() + w.h() - 5;
            for step in [0, 4, 8] {
                draw::draw_line(bx - step, by, bx, by - step);
            }
        });
    }

    {
        let mut win_rsz = win.clone();
        let mut start_geom = None;
        grip.handle(move |_w, ev| match ev {
            Event::Enter => {
                win_rsz.set_cursor(Cursor::NWSE);
                true
            }
            Event::Leave => {
                win_rsz.set_cursor(Cursor::Default);
                true
            }
            Event::Push if app::event_mouse_button() == MouseButton::Left => {
                start_geom = (!win_rsz.maximize_active()).then(|| {
                    (
                        app::event_x_root(),
                        app::event_y_root(),
                        win_rsz.w(),
                        win_rsz.h(),
                    )
                });
                start_geom.is_some()
            }
            Event::Drag => {
                if !win_rsz.maximize_active()
                    && let Some((sx, sy, sw, sh)) = start_geom
                {
                    let nw = (sw + (app::event_x_root() - sx)).max(min_width);
                    let nh = (sh + (app::event_y_root() - sy)).max(min_height);
                    win_rsz.set_size(nw, nh);
                    return true;
                }
                false
            }
            Event::Released if app::event_mouse_button() == MouseButton::Left => {
                start_geom.take().is_some()
            }
            Event::Hide | Event::Deactivate => {
                start_geom = None;
                win_rsz.set_cursor(Cursor::Default);
                false
            }
            _ => false,
        });
    }

    (grip, grip_color)
}

fn hit_test_dot(wx: i32, wy: i32, wh: i32, mx: i32, my: i32) -> Option<usize> {
    let cy = wy + wh / 2;
    let centers_x = [wx + 16, wx + 37, wx + 58];
    for (idx, &cx) in centers_x.iter().enumerate() {
        let dx = mx - cx;
        let dy = my - cy;
        if dx * dx + dy * dy <= 9 * 9 {
            return Some(idx);
        }
    }
    None
}

/// Рендерит 3 круглые точки macOS / Linux в физическом разрешении экрана (HiDPI 1:1, 16x MSAA)
/// с эффектом затемнения и лёгкого вдавливания конкретной кнопки при наведении/клике.
fn build_hidpi_traffic_lights(
    key: DotsCacheKey,
    dpi: f32,
    allow_maximize: bool,
) -> Option<RgbImage> {
    let phys_w = key.phys_w;
    let phys_h = key.phys_h;
    if phys_w <= 4 || phys_h <= 4 {
        return None;
    }

    let panel_rgb = key.panel_rgb;
    let is_dark = key.is_dark;
    let centers = [16.0 * dpi, 37.0 * dpi, 58.0 * dpi];
    let base_cy = (phys_h as f32 - 1.0) * 0.5;
    let cluster_active = key.hovered_dot.is_some() || key.pressed_dot.is_some();

    let mono_col = (
        mix(panel_rgb.0, key.muted_rgb.0, 0.55),
        mix(panel_rgb.1, key.muted_rgb.1, 0.55),
        mix(panel_rgb.2, key.muted_rgb.2, 0.55),
    );
    let disabled_col = (
        mix(panel_rgb.0, key.muted_rgb.0, 0.30),
        mix(panel_rgb.1, key.muted_rgb.1, 0.30),
        mix(panel_rgb.2, key.muted_rgb.2, 0.30),
    );

    let active_colors: [(u8, u8, u8); 3] = [
        (255, 95, 86),  // Красный — закрыть
        (255, 189, 46), // Жёлтый — свернуть
        if allow_maximize {
            (40, 200, 64) // Зелёный — развернуть
        } else {
            disabled_col
        },
    ];
    let colors: [(u8, u8, u8); 3] = match key.controls_style {
        WindowControlsStyle::MacTrafficLights => active_colors,
        WindowControlsStyle::MonochromeDots => {
            if cluster_active {
                active_colors
            } else {
                [
                    mono_col,
                    mono_col,
                    if allow_maximize {
                        mono_col
                    } else {
                        disabled_col
                    },
                ]
            }
        }
        WindowControlsStyle::MinimalGlyphs => active_colors,
    };

    let mut rgba = Vec::with_capacity((phys_w * phys_h * 4) as usize);
    for py in 0..phys_h {
        for px in 0..phys_w {
            let mut out = ControlPixel::new(panel_rgb, true);
            let xf = px as f32;
            let yf = py as f32;

            if key.controls_style == WindowControlsStyle::MinimalGlyphs {
                for (idx, &cx) in centers.iter().enumerate() {
                    let is_pressed = key.pressed_dot == Some(idx);
                    let is_hovered = key.hovered_dot == Some(idx);
                    let dx = xf - cx;
                    let dy = yf - base_cy;

                    // Плавная плашка подсветки при наведении/нажатии
                    let pill_r = 8.4 * dpi;
                    let pill_dist = (dx * dx + dy * dy).sqrt() - pill_r;
                    if (is_hovered || is_pressed) && pill_dist < 1.0 {
                        let cov = (0.5 - pill_dist * 0.5).clamp(0.0, 1.0);
                        let pill_col = if idx == 0 {
                            if is_pressed {
                                (196, 24, 36)
                            } else {
                                (232, 17, 35)
                            }
                        } else if is_dark {
                            (
                                panel_rgb.0.saturating_add(34),
                                panel_rgb.1.saturating_add(36),
                                panel_rgb.2.saturating_add(42),
                            )
                        } else {
                            (
                                panel_rgb.0.saturating_sub(24),
                                panel_rgb.1.saturating_sub(22),
                                panel_rgb.2.saturating_sub(18),
                            )
                        };
                        let alpha = cov * if idx == 0 { 0.94 } else { 0.85 };
                        out.over(pill_col, alpha);
                    }

                    // Геометрический векторный глиф: × (0), — (1), □ (2)
                    let half = 3.8 * dpi;
                    let stroke = (0.72 * dpi).max(0.65);
                    let g_dist = match idx {
                        0 => {
                            if dx.abs() <= half + stroke && dy.abs() <= half + stroke {
                                let d1 = (dx - dy).abs() * std::f32::consts::FRAC_1_SQRT_2;
                                let d2 = (dx + dy).abs() * std::f32::consts::FRAC_1_SQRT_2;
                                d1.min(d2) - stroke
                            } else {
                                10.0
                            }
                        }
                        1 => {
                            let qx = (dx.abs() - half).max(0.0);
                            let qy = dy.abs();
                            (qx * qx + qy * qy).sqrt() - stroke
                        }
                        _ => {
                            let half_sq = 3.5 * dpi;
                            let box_d = dx.abs().max(dy.abs()) - half_sq;
                            box_d.abs() - stroke * 0.92
                        }
                    };

                    if g_dist < 0.85 {
                        let cov = (0.55 - g_dist * 0.65).clamp(0.0, 1.0);
                        let glyph_col = if idx == 0 && (is_hovered || is_pressed) {
                            (255, 255, 255)
                        } else if idx == 2 && !allow_maximize {
                            disabled_col
                        } else if is_hovered || is_pressed {
                            key.text_rgb
                        } else {
                            key.muted_rgb
                        };
                        out.over(glyph_col, cov);
                    }
                }
            } else {
                for (idx, &cx) in centers.iter().enumerate() {
                    let is_pressed = key.pressed_dot == Some(idx);
                    let is_hovered = key.hovered_dot == Some(idx);

                    let (cy, radius) = if is_pressed {
                        (base_cy + 1.10 * dpi, 5.80 * dpi)
                    } else if is_hovered {
                        (base_cy + 0.65 * dpi, 5.98 * dpi)
                    } else {
                        (base_cy, 6.20 * dpi)
                    };
                    let r_sq = radius * radius;

                    let dx = xf - cx;
                    let dy = yf - cy;
                    let dist = (dx * dx + dy * dy).sqrt() - radius;

                    if dist < 1.1 {
                        let cov = if dist < -1.1 {
                            1.0
                        } else {
                            let mut inside = 0;
                            for sy in 0..4 {
                                let oy = dy - 0.375 + (sy as f32) * 0.25;
                                for sx in 0..4 {
                                    let ox = dx - 0.375 + (sx as f32) * 0.25;
                                    if ox * ox + oy * oy <= r_sq {
                                        inside += 1;
                                    }
                                }
                            }
                            inside as f32 / 16.0
                        };

                        if cov > 0.0 {
                            let (mut cr, mut cg, mut cb) = colors[idx];

                            if is_pressed {
                                cr = mix(cr, 12, 0.38);
                                cg = mix(cg, 12, 0.38);
                                cb = mix(cb, 16, 0.38);
                                if dy < 0.0 && dist > -2.0 * dpi {
                                    let inner_sh = ((-dy / radius)
                                        * ((dist + 2.0 * dpi) / (2.0 * dpi)))
                                        .clamp(0.0, 1.0)
                                        * 0.35;
                                    cr = mix(cr, 0, inner_sh);
                                    cg = mix(cg, 0, inner_sh);
                                    cb = mix(cb, 0, inner_sh);
                                }
                            } else if is_hovered {
                                cr = mix(cr, 16, 0.24);
                                cg = mix(cg, 16, 0.24);
                                cb = mix(cb, 22, 0.24);
                                if dy < 0.0 && dist > -1.7 * dpi {
                                    let inner_sh = ((-dy / radius)
                                        * ((dist + 1.7 * dpi) / (1.7 * dpi)))
                                        .clamp(0.0, 1.0)
                                        * 0.25;
                                    cr = mix(cr, 8, inner_sh);
                                    cg = mix(cg, 8, inner_sh);
                                    cb = mix(cb, 12, inner_sh);
                                }
                            } else {
                                let spec =
                                    ((-dy / radius) * 0.65 + 0.25).clamp(0.0, 1.0).powi(2) * 0.16;
                                cr = mix(cr, 255, spec);
                                cg = mix(cg, 255, spec);
                                cb = mix(cb, 255, spec);
                            }

                            if dist > -0.95 * dpi {
                                let rim_alpha = if is_pressed || is_hovered { 0.30 } else { 0.18 };
                                let rim = ((dist + 0.95 * dpi) / (0.95 * dpi)).clamp(0.0, 1.0)
                                    * rim_alpha;
                                cr = mix(cr, 12, rim);
                                cg = mix(cg, 12, rim);
                                cb = mix(cb, 18, rim);
                            }

                            out.over((cr, cg, cb), cov);
                        }
                    }
                }
            }

            out.append(&mut rgba);
        }
    }

    RgbImage::new(&rgba, phys_w, phys_h, ColorDepth::Rgba8).ok()
}

#[inline]
fn mix(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 * (1.0 - t) + b as f32 * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn layout_icon_rect(x: i32, y: i32, _w: i32, h: i32, index: usize) -> (i32, i32, i32, i32) {
    let btn_w = 28;
    let btn_h = 24;
    let bx = x + 2 + (index as i32) * (btn_w + 3);
    let by = y + (h - btn_h) / 2;
    (bx, by, btn_w, btn_h)
}

fn hit_test_layout_icon(x: i32, y: i32, w: i32, h: i32, mx: i32, my: i32) -> Option<usize> {
    for idx in 0..3 {
        let (bx, by, bw, bh) = layout_icon_rect(x, y, w, h, idx);
        if mx >= bx && mx < bx + bw && my >= by && my < by + bh {
            return Some(idx);
        }
    }
    None
}

fn draw_ide_layout_icons(x: i32, y: i32, w: i32, h: i32, s: &HeaderThemeState) {
    for idx in 0..3 {
        let (bx, by, bw, bh) = layout_icon_rect(x, y, w, h, idx);
        let is_hov = s.hovered_right_icon == Some(idx);
        let is_active = match idx {
            0 => s.sidebar_open,
            1 => s.bottom_open,
            _ => false,
        };

        if is_hov {
            let pill = (
                ((s.panel_rgb.0 as u16 * 2 + s.border_rgb.0 as u16 * 3) / 5) as u8,
                ((s.panel_rgb.1 as u16 * 2 + s.border_rgb.1 as u16 * 3) / 5) as u8,
                ((s.panel_rgb.2 as u16 * 2 + s.border_rgb.2 as u16 * 3) / 5) as u8,
            );
            draw::set_draw_color(fltk_rgb(pill.0, pill.1, pill.2));
            draw::draw_rounded_rectf(bx, by, bw, bh, 5);
        }

        let stroke = if is_active || is_hov {
            s.text_rgb
        } else {
            s.muted_rgb
        };
        let fill_accent = s.neon_rgb;

        let ix = bx + (bw - 14) / 2;
        let iy = by + (bh - 12) / 2;
        let iw = 14;
        let ih = 12;

        match idx {
            // 0: Боковая панель структуры кода `◧` (Ctrl+B)
            0 => {
                draw::set_draw_color(fltk_rgb(stroke.0, stroke.1, stroke.2));
                draw::draw_rect(ix, iy, iw, ih);
                draw::draw_yxline(ix + 5, iy, iy + ih - 1);
                if is_active {
                    draw::set_draw_color(fltk_rgb(fill_accent.0, fill_accent.1, fill_accent.2));
                    draw::draw_rectf(ix + 1, iy + 1, 4, ih - 2);
                }
            }
            // 1: Нижняя панель / консоль сборки `⬓` (Ctrl+J)
            1 => {
                draw::set_draw_color(fltk_rgb(stroke.0, stroke.1, stroke.2));
                draw::draw_rect(ix, iy, iw, ih);
                draw::draw_xyline(ix, iy + ih - 5, ix + iw - 1);
                if is_active {
                    draw::set_draw_color(fltk_rgb(fill_accent.0, fill_accent.1, fill_accent.2));
                    draw::draw_rectf(ix + 1, iy + ih - 4, iw - 2, 3);
                }
            }
            // 2: Настройка тем и стилей `⚙` (3 ползунка эквалайзера)
            _ => {
                draw::set_draw_color(fltk_rgb(stroke.0, stroke.1, stroke.2));
                for (row_dy, knob_dx) in [(2, 4), (6, 9), (10, 5)] {
                    draw::draw_xyline(ix, iy + row_dy, ix + iw - 1);
                    draw::set_draw_color(fltk_rgb(fill_accent.0, fill_accent.1, fill_accent.2));
                    draw::draw_rectf(ix + knob_dx - 1, iy + row_dy - 1, 3, 3);
                    draw::set_draw_color(fltk_rgb(stroke.0, stroke.1, stroke.2));
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SplitterAxis {
    /// Вертикальная грань `↔` (изменяет ширину боковой панели слева).
    Vertical,
    /// Горизонтальная грань `↕` (изменяет высоту консоли/поиска снизу).
    Horizontal,
}

/// Создаёт интерактивный разделитель панелей (Sash) в стиле VS Code / Zed с подсветкой
/// при наведении, перетаскиванием мышью и сбросом размера по двойному клику.
pub fn create_panel_splitter<G, D, R>(
    win: &Window,
    axis: SplitterAxis,
    live_cfg: Rc<RefCell<EditorStyleConfig>>,
    get_current_size: G,
    mut on_drag_size: D,
    mut on_reset_size: R,
) -> Widget
where
    G: Fn() -> i32 + 'static,
    D: FnMut(i32) + 'static,
    R: FnMut() + 'static,
{
    let mut sash = Widget::default();
    let hovered = Rc::new(Cell::new(false));
    let dragging = Rc::new(Cell::new(false));
    let start_coord = Rc::new(Cell::new(0i32));
    let start_size = Rc::new(Cell::new(0i32));

    {
        let hov = Rc::clone(&hovered);
        let drg = Rc::clone(&dragging);
        sash.draw(move |w| {
            if w.w() <= 0 || w.h() <= 0 {
                return;
            }
            let cfg = live_cfg.borrow();
            let chrome = cfg.chrome_palette();
            draw::set_draw_color(fltk_rgb(
                chrome.panel_bg.0,
                chrome.panel_bg.1,
                chrome.panel_bg.2,
            ));
            draw::draw_rectf(w.x(), w.y(), w.w(), w.h());

            let active = hov.get() || drg.get();
            let line_col = if active {
                chrome.neon_rgb
            } else {
                chrome.border_rgb
            };
            draw::set_draw_color(fltk_rgb(line_col.0, line_col.1, line_col.2));

            match axis {
                SplitterAxis::Vertical => {
                    let cx = w.x() + w.w() / 2;
                    draw::draw_yxline(cx, w.y(), w.y() + w.h() - 1);
                    if active {
                        draw::draw_yxline(cx + 1, w.y(), w.y() + w.h() - 1);
                    }
                }
                SplitterAxis::Horizontal => {
                    let cy = w.y() + w.h() / 2;
                    draw::draw_xyline(w.x(), cy, w.x() + w.w() - 1);
                    if active {
                        draw::draw_xyline(w.x(), cy + 1, w.x() + w.w() - 1);
                    } else {
                        // Тонкая центральная ручка-индикатор (28px), показывающая возможность растягивания
                        let grip_w = 28.min(w.w() / 3);
                        if grip_w >= 10 {
                            let gx = w.x() + (w.w() - grip_w) / 2;
                            draw::set_draw_color(fltk_rgb(
                                chrome.muted_fg.0,
                                chrome.muted_fg.1,
                                chrome.muted_fg.2,
                            ));
                            draw::draw_xyline(gx, cy, gx + grip_w);
                        }
                    }
                }
            }
        });
    }

    {
        let mut win_cur = win.clone();
        let hov = Rc::clone(&hovered);
        let drg = Rc::clone(&dragging);
        let s_coord = Rc::clone(&start_coord);
        let s_size = Rc::clone(&start_size);
        let resize_cursor = match axis {
            SplitterAxis::Vertical => Cursor::WE,
            SplitterAxis::Horizontal => Cursor::NS,
        };

        sash.handle(move |w, ev| match ev {
            Event::Push | Event::Released if app::event_mouse_button() != MouseButton::Left => {
                false
            }
            Event::Enter | Event::Move => {
                win_cur.set_cursor(resize_cursor);
                if !hov.get() {
                    hov.set(true);
                    w.redraw();
                }
                true
            }
            Event::Leave => {
                if !drg.get() {
                    win_cur.set_cursor(Cursor::Default);
                }
                if hov.get() {
                    hov.set(false);
                    w.redraw();
                }
                true
            }
            Event::Push => {
                if app::event_clicks() {
                    drg.set(false);
                    on_reset_size();
                    return true;
                }
                drg.set(true);
                s_coord.set(match axis {
                    SplitterAxis::Vertical => app::event_x_root(),
                    SplitterAxis::Horizontal => app::event_y_root(),
                });
                s_size.set(get_current_size());
                win_cur.set_cursor(resize_cursor);
                w.redraw();
                true
            }
            Event::Drag => {
                if !drg.get() {
                    return true;
                }
                let next_size = match axis {
                    SplitterAxis::Vertical => {
                        let dx = app::event_x_root() - s_coord.get();
                        s_size.get() + dx
                    }
                    SplitterAxis::Horizontal => {
                        let dy = s_coord.get() - app::event_y_root();
                        s_size.get() + dy
                    }
                };
                on_drag_size(next_size);
                true
            }
            Event::Released => {
                drg.set(false);
                if !hov.get() {
                    win_cur.set_cursor(Cursor::Default);
                }
                w.redraw();
                true
            }
            Event::Hide | Event::Deactivate => {
                let was_hovered = hov.replace(false);
                let was_dragging = drg.replace(false);
                if was_hovered || was_dragging {
                    win_cur.set_cursor(Cursor::Default);
                    w.redraw();
                }
                false
            }
            _ => false,
        });
    }

    sash
}
