use fltk::{
    app,
    button::Button,
    dialog::{FileDialog, FileDialogAction, FileDialogOptions, FileDialogType},
    enums::{Align, Event, Font, FrameType, Key, Shortcut},
    frame::Frame,
    group::{Flex, FlexType, Group},
    menu::{MenuBar, MenuFlag},
    prelude::*,
    widget::Widget,
    window::Window,
};
use ideeditor::{
    model::{
        analyzer::{
            SearchMatch, SourceLanguage, extract_symbols_for_document, find_all_matches,
            replace_all, replace_single,
        },
        async_highlighter::{BackgroundHighlighter, HighlightRequest},
        document::{Document, Workspace},
        formatter::{format_python_code, format_rust_code},
        history::TextEditCommand,
        lexer::TokenCategory,
        runner::{BackgroundRunner, RunOutput, RunRequest},
        style_config::{
            DEFAULT_CONFIG_FILENAME, EditorStyleConfig, ThemePreset, TokenStyleRule, UiSkin,
        },
    },
    ui::{
        bottom_panel::{
            BOTTOM_PANEL_HEIGHT, BOTTOM_PANEL_INFO_MIN_HEIGHT, BottomPanel, NavigationTarget,
            ReplaceDecision, confirm_replace_dialog,
        },
        color_picker::{confirm_unsaved_dialog, pick_color_dialog},
        editor_tab::{AppMsg, EditorTab},
        sidebar::{CodeSidebar, SIDEBAR_WIDTH},
        style_dialog::StyleDialog,
        tab_bar::{IDE_TAB_BAR_HEIGHT, IdeTabBar},
        theme::{
            apply_global_fltk_theme, configure_frameless_os_window, draw_frameless_window_border,
            draw_glass_bar_background, fltk_rgb, register_custom_frames, style_button,
        },
        titlebar::{
            CustomTitleBar, SplitterAxis, TITLEBAR_HEIGHT, create_panel_splitter,
            create_resize_grip,
        },
    },
};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

const PANEL_SPLITTER_THICKNESS: i32 = 6;
const LAYOUT_CONFIG_FILENAME: &str = "editor_layout.json";
const INITIAL_WINDOW_WIDTH: i32 = 1180;
const INITIAL_WINDOW_HEIGHT: i32 = 780;
const MIN_WINDOW_WIDTH: i32 = 720;
const MIN_WINDOW_HEIGHT: i32 = 410;
const MIN_SIDEBAR_WIDTH: i32 = 155;
const MAX_SIDEBAR_WIDTH: i32 = 400;
const MAX_BOTTOM_HEIGHT: i32 = 520;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
struct EditorLayout {
    sidebar_visible: bool,
    sidebar_width: i32,
    bottom_height: i32,
}

impl Default for EditorLayout {
    fn default() -> Self {
        Self {
            sidebar_visible: false,
            sidebar_width: SIDEBAR_WIDTH,
            bottom_height: BOTTOM_PANEL_HEIGHT,
        }
    }
}

impl EditorLayout {
    fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(self, path: &Path) -> io::Result<()> {
        fs::write(path, serde_json::to_vec_pretty(&self)?)
    }
}

fn clamp_sidebar_width(width: i32, available: i32) -> i32 {
    width.clamp(
        MIN_SIDEBAR_WIDTH,
        (available - 320).clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH),
    )
}

fn clamp_bottom_height(height: i32, available: i32, minimum: i32) -> i32 {
    let max_h = (available - IDE_TAB_BAR_HEIGHT - 110)
        .clamp(BOTTOM_PANEL_INFO_MIN_HEIGHT, MAX_BOTTOM_HEIGHT);
    height.clamp(minimum.min(max_h), max_h)
}
const FILE_DIALOG_FILTER: &str =
    "Исходные файлы и текст\t*.{rs,c,cpp,cc,cxx,h,hpp,hh,py,pyw,txt,md,toml,json}\nВсе файлы\t*";
const JSON_THEME_DIALOG_FILTER: &str = "Цветовые схемы JSON\t*.json\nВсе файлы\t*";

#[derive(Clone)]
struct EditorTabsHost {
    bar: IdeTabBar,
    stack: Group,
}

impl EditorTabsHost {
    fn redraw(&mut self) {
        self.bar.widget.redraw();
        self.stack.redraw();
    }
}

#[derive(Clone)]
struct BottomDock {
    splitter: Widget,
    height: Rc<Cell<i32>>,
}

#[derive(Clone)]
struct StatusCornerWidgets {
    language_label: Frame,
    console_btn: Button,
}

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
    tabs: &'a mut EditorTabsHost,
    sidebar: &'a mut CodeSidebar,
    bottom_panel: &'a mut BottomPanel,
    status_row: &'a mut Flex,
    status_bar: &'a mut Frame,
    status_corner: &'a mut StatusCornerWidgets,
    grip_color: &'a Rc<RefCell<(u8, u8, u8)>>,
    live_cfg: &'a Rc<RefCell<EditorStyleConfig>>,
}

struct IdeApp {
    sender: app::Sender<AppMsg>,
    highlighter: BackgroundHighlighter,
    runner: BackgroundRunner,
    style_config: EditorStyleConfig,
    live_cfg: Rc<RefCell<EditorStyleConfig>>,
    workspace: Workspace,
    tabs_ui: Vec<EditorTab>,
    build_states: HashMap<usize, BuildState>,
    running_doc_id: Option<usize>,
    defer_run_error_reveal: bool,
    initial_layout: EditorLayout,
    sidebar_visible: bool,
    bottom_visible: bool,
    console_doc_id: Option<usize>,
    last_symbol_state: Option<(usize, u64)>,
    sidebar_width: Rc<Cell<i32>>,
    bottom_minimum: Rc<Cell<i32>>,
    wind: Window,
    titlebar: CustomTitleBar,
    menubar: MenuBar,
    center_row: Flex,
    sidebar: CodeSidebar,
    sidebar_splitter: Widget,
    work_area: Flex,
    tabs: EditorTabsHost,
    bottom_dock: BottomDock,
    bottom_panel: BottomPanel,
    status_row: Flex,
    status_bar: Frame,
    status_corner: StatusCornerWidgets,
    grip_color: Rc<RefCell<(u8, u8, u8)>>,
    style_dialog: StyleDialog,
}

fn main() {
    let app = app::App::default();
    register_custom_frames();
    let (sender, receiver) = app::channel::<AppMsg>();
    let mut ide = IdeApp::new(sender);
    ide.open_initial_tabs();
    ide.run_event_loop(&app, &receiver);
}

fn build_ide_menubar(bar: &mut Flex, sender: app::Sender<AppMsg>) -> MenuBar {
    let mut menu = MenuBar::default();
    menu.set_frame(FrameType::NoBox);
    menu.set_text_size(14);

    let items: &[(&str, Shortcut, MenuFlag, AppMsg)] = &[
        (
            "Файл/Новый\t",
            Shortcut::Ctrl | 'n',
            MenuFlag::Normal,
            AppMsg::FileNew,
        ),
        (
            "Файл/Открыть...\t",
            Shortcut::Ctrl | 'o',
            MenuFlag::Normal,
            AppMsg::FileOpen,
        ),
        (
            "Файл/Сохранить\t",
            Shortcut::Ctrl | 's',
            MenuFlag::Normal,
            AppMsg::FileSave,
        ),
        (
            "Файл/Сохранить как...\t",
            Shortcut::Ctrl | Shortcut::Shift | 's',
            MenuFlag::MenuDivider,
            AppMsg::FileSaveAs,
        ),
        (
            "Файл/Закрыть вкладку\t",
            Shortcut::Ctrl | 'w',
            MenuFlag::MenuDivider,
            AppMsg::CloseActiveTab,
        ),
        (
            "Файл/Выход\t",
            Shortcut::Ctrl | 'q',
            MenuFlag::Normal,
            AppMsg::AppExit,
        ),
        (
            "Правка/Отменить\t",
            Shortcut::Ctrl | 'z',
            MenuFlag::Normal,
            AppMsg::EditUndo,
        ),
        (
            "Правка/Повторить\t",
            Shortcut::Ctrl | 'y',
            MenuFlag::MenuDivider,
            AppMsg::EditRedo,
        ),
        (
            "Правка/Вырезать\t",
            Shortcut::Ctrl | 'x',
            MenuFlag::Normal,
            AppMsg::EditCut,
        ),
        (
            "Правка/Копировать\t",
            Shortcut::Ctrl | 'c',
            MenuFlag::Normal,
            AppMsg::EditCopy,
        ),
        (
            "Правка/Вставить\t",
            Shortcut::Ctrl | 'v',
            MenuFlag::Normal,
            AppMsg::EditPaste,
        ),
        (
            "Правка/Выделить всё\t",
            Shortcut::Ctrl | 'a',
            MenuFlag::MenuDivider,
            AppMsg::EditSelectAll,
        ),
        (
            "Правка/Найти и заменить...\t",
            Shortcut::Ctrl | 'f',
            MenuFlag::Normal,
            AppMsg::ShowSearchPanel,
        ),
        (
            "Правка/Автовыравнивание кода\t",
            Shortcut::Ctrl | Shortcut::Alt | 'l',
            MenuFlag::Normal,
            AppMsg::FormatCode,
        ),
        (
            "Правка/Поставить или снять breakpoint\t",
            Shortcut::from_key(Key::F5),
            MenuFlag::Normal,
            AppMsg::ToggleBreakpointCurrent,
        ),
        (
            "Вид/Структура кода\t",
            Shortcut::Ctrl | 'b',
            MenuFlag::Normal,
            AppMsg::ToggleSidebar,
        ),
        (
            "Вид/Нижняя панель\t",
            Shortcut::Ctrl | 'j',
            MenuFlag::MenuDivider,
            AppMsg::ToggleBottomPanel,
        ),
        (
            "Вид/Увеличить шрифт\t",
            Shortcut::Ctrl | '=',
            MenuFlag::Normal,
            AppMsg::ZoomFontDelta(1),
        ),
        (
            "Вид/Уменьшить шрифт\t",
            Shortcut::Ctrl | '-',
            MenuFlag::Normal,
            AppMsg::ZoomFontDelta(-1),
        ),
        (
            "Вид/Сбросить масштаб шрифта\t",
            Shortcut::Ctrl | '0',
            MenuFlag::MenuDivider,
            AppMsg::ZoomFontReset,
        ),
        (
            "Вид/Настройки стилей и шрифтов...\t",
            Shortcut::Ctrl | Shortcut::Shift | 't',
            MenuFlag::Normal,
            AppMsg::OpenStyleDialog,
        ),
        (
            "Вид/Импорт JSON-схемы из файла...\t",
            Shortcut::None,
            MenuFlag::MenuDivider,
            AppMsg::StyleImportFileJson,
        ),
    ];

    for &(label, shortcut, flag, ref msg) in items {
        menu.add_emit(label, shortcut, flag, sender, msg.clone());
    }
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
        "Сборка/Запустить текущий файл\t",
        Shortcut::from_key(Key::F9),
        MenuFlag::Normal,
        sender,
        AppMsg::RunCurrent,
    );

    bar.fixed(&menu, 322);
    menu
}

fn build_sidebar_splitter(
    wind: &Window,
    center_row: &Flex,
    sidebar_root: &Flex,
    sidebar_width: &Rc<Cell<i32>>,
    live_cfg: &Rc<RefCell<EditorStyleConfig>>,
    sender: app::Sender<AppMsg>,
) -> Widget {
    let sidebar_size = sidebar_root.clone();
    let drag_w = Rc::clone(sidebar_width);
    let reset_w = Rc::clone(sidebar_width);
    let mut center_drag = center_row.clone();
    let sidebar_drag = sidebar_root.clone();
    let mut win_drag = wind.clone();
    let mut center_reset = center_row.clone();
    let sidebar_reset = sidebar_root.clone();
    let mut win_reset = wind.clone();
    create_panel_splitter(
        wind,
        SplitterAxis::Vertical,
        Rc::clone(live_cfg),
        move || sidebar_size.w(),
        move |raw_w| {
            apply_sidebar_drag_resize(
                raw_w,
                &drag_w,
                &mut center_drag,
                &sidebar_drag,
                &mut win_drag,
                sender,
            );
        },
        move || {
            reset_w.set(SIDEBAR_WIDTH);
            let width = clamp_sidebar_width(SIDEBAR_WIDTH, center_reset.w());
            center_reset.fixed(&sidebar_reset, width);
            center_reset.layout();
            win_reset.redraw();
        },
    )
}

fn apply_sidebar_drag_resize(
    raw_w: i32,
    drag_w: &Cell<i32>,
    center_drag: &mut Flex,
    sidebar_drag: &Flex,
    win_drag: &mut Window,
    sender: app::Sender<AppMsg>,
) {
    if raw_w < 75 {
        sender.send(AppMsg::ToggleSidebar);
        return;
    }
    let clamped = clamp_sidebar_width(raw_w, center_drag.w());
    if clamped != sidebar_drag.w() {
        drag_w.set(clamped);
        center_drag.fixed(sidebar_drag, clamped);
        center_drag.layout();
        win_drag.redraw();
    }
}

fn build_editor_tabs_host(
    work_area: &mut Flex,
    style_config: &EditorStyleConfig,
    sender: app::Sender<AppMsg>,
) -> EditorTabsHost {
    let tab_bar = IdeTabBar::new(style_config, sender);
    work_area.fixed(&tab_bar.widget, IDE_TAB_BAR_HEIGHT);

    let mut editor_stack = Group::default();
    editor_stack.set_frame(FrameType::FlatBox);
    editor_stack.end();
    editor_stack.resize_callback(resize_editor_stack_children);

    EditorTabsHost {
        bar: tab_bar,
        stack: editor_stack,
    }
}

fn resize_editor_stack_children(grp: &mut Group, x: i32, y: i32, w: i32, h: i32) {
    let clamped_h = h.max(10);
    for child in grp.clone().into_iter() {
        if let Some(mut group) = child.as_group() {
            group.resize(x, y, w, clamped_h);
        }
    }
}

fn build_bottom_splitter(
    wind: &Window,
    work_area: &Flex,
    bottom_root_slot: &Rc<RefCell<Option<Flex>>>,
    heights: (&Rc<Cell<i32>>, &Rc<Cell<i32>>),
    live_cfg: &Rc<RefCell<EditorStyleConfig>>,
    sender: app::Sender<AppMsg>,
) -> Widget {
    let (bottom_height, bottom_minimum) = heights;
    let slot_size = Rc::clone(bottom_root_slot);
    let drag_h = Rc::clone(bottom_height);
    let reset_h = Rc::clone(bottom_height);
    let min_drag = Rc::clone(bottom_minimum);
    let min_reset = Rc::clone(bottom_minimum);
    let slot_drag = Rc::clone(bottom_root_slot);
    let slot_reset = Rc::clone(bottom_root_slot);
    let mut work_drag = work_area.clone();
    let mut win_drag = wind.clone();
    let mut work_reset = work_area.clone();
    let mut win_reset = wind.clone();
    create_panel_splitter(
        wind,
        SplitterAxis::Horizontal,
        Rc::clone(live_cfg),
        move || slot_size.borrow().as_ref().map_or(0, WidgetExt::h),
        move |raw_h| {
            apply_bottom_drag_resize(
                raw_h,
                (&drag_h, &min_drag),
                &slot_drag,
                &mut work_drag,
                &mut win_drag,
                sender,
            );
        },
        move || {
            reset_bottom_splitter_size(
                &reset_h,
                &min_reset,
                &slot_reset,
                &mut work_reset,
                &mut win_reset,
            );
        },
    )
}

fn apply_bottom_drag_resize(
    raw_h: i32,
    heights: (&Cell<i32>, &Cell<i32>),
    slot_drag: &RefCell<Option<Flex>>,
    work_drag: &mut Flex,
    win_drag: &mut Window,
    sender: app::Sender<AppMsg>,
) {
    if raw_h < 65 {
        sender.send(AppMsg::HideBottomPanel);
        return;
    }
    let (drag_h, min_drag) = heights;
    let clamped = clamp_bottom_height(raw_h, work_drag.h(), min_drag.get());
    if let Some(bottom_root) = slot_drag.borrow().as_ref()
        && clamped != bottom_root.h()
    {
        drag_h.set(clamped);
        work_drag.fixed(bottom_root, clamped);
        work_drag.layout();
        win_drag.redraw();
    }
}

fn reset_bottom_splitter_size(
    reset_h: &Cell<i32>,
    min_reset: &Cell<i32>,
    slot_reset: &RefCell<Option<Flex>>,
    work_reset: &mut Flex,
    win_reset: &mut Window,
) {
    if let Some(bottom_root) = slot_reset.borrow().as_ref() {
        reset_h.set(BOTTOM_PANEL_HEIGHT);
        let height = clamp_bottom_height(BOTTOM_PANEL_HEIGHT, work_reset.h(), min_reset.get());
        work_reset.fixed(bottom_root, height);
        work_reset.layout();
        win_reset.redraw();
    }
}

struct StatusBarBundle {
    row: Flex,
    label: Frame,
    corner: StatusCornerWidgets,
    grip_color: Rc<RefCell<(u8, u8, u8)>>,
}

fn build_status_bar_row(
    wind: &Window,
    style_config: &EditorStyleConfig,
    sender: app::Sender<AppMsg>,
) -> StatusBarBundle {
    let mut status_row = Flex::default().with_type(FlexType::Row);
    status_row.set_frame(FrameType::NoBox);
    status_row.set_margins(8, 2, 2, 2);
    status_row.set_pad(6);

    let mut status_bar = Frame::default();
    status_bar.set_frame(FrameType::NoBox);
    status_bar.set_align(Align::Left | Align::Inside | Align::Clip);
    status_bar.set_label_size(12);

    let mut language_label = Frame::default();
    language_label.set_frame(FrameType::NoBox);
    language_label.set_align(Align::Right | Align::Inside);
    language_label.set_label_font(Font::HelveticaBold);
    language_label.set_label_size(11);
    status_row.fixed(&language_label, 108);

    let mut console_btn = Button::default().with_label("Вывод");
    console_btn.set_label_size(11);
    console_btn.set_tooltip("Открыть или скрыть вывод программы");
    console_btn.emit(sender, AppMsg::ToggleTerminalCorner);
    status_row.fixed(&console_btn, 126);

    let (resize_grip, grip_color) =
        create_resize_grip(wind, style_config, MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT);
    status_row.fixed(&resize_grip, 18);
    status_row.end();

    StatusBarBundle {
        row: status_row,
        label: status_bar,
        corner: StatusCornerWidgets {
            language_label,
            console_btn,
        },
        grip_color,
    }
}

fn draw_status_row_bar(row: &mut Flex, cfg: &EditorStyleConfig) {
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
}

fn wire_window_callbacks(
    wind: &mut Window,
    status_row: &mut Flex,
    live_cfg: &Rc<RefCell<EditorStyleConfig>>,
    sender: app::Sender<AppMsg>,
) {
    {
        let config = Rc::clone(live_cfg);
        status_row.draw(move |row| draw_status_row_bar(row, &config.borrow()));
    }
    {
        let config = Rc::clone(live_cfg);
        wind.draw(move |window| {
            window.draw_children();
            draw_frameless_window_border(window.w(), window.h(), &config.borrow());
        });
    }
    {
        let last_win_size = Cell::new((INITIAL_WINDOW_WIDTH, INITIAL_WINDOW_HEIGHT));
        wind.resize_callback(move |_win, _x, _y, w, h| {
            if last_win_size.replace((w, h)) != (w, h) {
                sender.send(AppMsg::WindowResized);
            }
        });
    }
    wind.set_callback(move |_| {
        if app::event() == Event::Close {
            sender.send(AppMsg::AppExit);
        }
    });
}

impl IdeApp {
    fn new(sender: app::Sender<AppMsg>) -> Self {
        let highlighter_sender = sender;
        let highlighter = BackgroundHighlighter::new(move || {
            highlighter_sender.send(AppMsg::HighlightReady);
        });
        let runner_sender = sender;
        let runner = BackgroundRunner::new(move || {
            runner_sender.send(AppMsg::RunnerReady);
        });

        let style_config = EditorStyleConfig::load_or_default(DEFAULT_CONFIG_FILENAME);
        apply_global_fltk_theme(&style_config);
        let live_cfg = Rc::new(RefCell::new(style_config.clone()));
        let initial_layout = EditorLayout::load(Path::new(LAYOUT_CONFIG_FILENAME));

        let mut wind = Window::default()
            .with_size(INITIAL_WINDOW_WIDTH, INITIAL_WINDOW_HEIGHT)
            .with_label("Rust Text Editor")
            .center_screen();
        wind.set_border(false);
        wind.make_resizable(true);
        wind.size_range(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, 0, 0);

        let mut outer = Flex::default_fill().with_type(FlexType::Column);
        outer.set_margins(1, 1, 1, 1);
        outer.set_pad(0);

        let mut menubar_holder: Option<MenuBar> = None;
        let titlebar = CustomTitleBar::new_ide_header(
            &wind,
            &style_config,
            sender,
            move || sender.send(AppMsg::AppExit),
            |bar| menubar_holder = Some(build_ide_menubar(bar, sender)),
        );
        let menubar = menubar_holder.expect("MenuBar создан внутри шапки");
        outer.fixed(&titlebar.bar, TITLEBAR_HEIGHT);

        let sidebar_width = Rc::new(Cell::new(clamp_sidebar_width(
            initial_layout.sidebar_width,
            INITIAL_WINDOW_WIDTH,
        )));
        let initial_work_height = INITIAL_WINDOW_HEIGHT - TITLEBAR_HEIGHT - 30;
        let bottom_height = Rc::new(Cell::new(clamp_bottom_height(
            initial_layout.bottom_height,
            initial_work_height,
            BOTTOM_PANEL_INFO_MIN_HEIGHT,
        )));
        let bottom_minimum = Rc::new(Cell::new(BOTTOM_PANEL_INFO_MIN_HEIGHT));

        let mut center_row = Flex::default().with_type(FlexType::Row);
        center_row.set_pad(0);

        let mut sidebar = CodeSidebar::new(&style_config, sender);
        center_row.fixed(&sidebar.root, sidebar_width.get());

        let mut sidebar_splitter = build_sidebar_splitter(
            &wind,
            &center_row,
            &sidebar.root,
            &sidebar_width,
            &live_cfg,
            sender,
        );
        center_row.fixed(&sidebar_splitter, PANEL_SPLITTER_THICKNESS);

        let mut work_area = Flex::default().with_type(FlexType::Column);
        work_area.set_pad(0);
        let tabs = build_editor_tabs_host(&mut work_area, &style_config, sender);

        let bottom_root_slot: Rc<RefCell<Option<Flex>>> = Rc::new(RefCell::new(None));
        let bottom_splitter = build_bottom_splitter(
            &wind,
            &work_area,
            &bottom_root_slot,
            (&bottom_height, &bottom_minimum),
            &live_cfg,
            sender,
        );
        work_area.fixed(&bottom_splitter, PANEL_SPLITTER_THICKNESS);

        let mut bottom_panel = BottomPanel::new(&style_config, sender);
        *bottom_root_slot.borrow_mut() = Some(bottom_panel.root.clone());
        work_area.fixed(&bottom_panel.root, bottom_height.get());
        work_area.end();
        center_row.end();

        let mut bottom_dock = BottomDock {
            splitter: bottom_splitter,
            height: Rc::clone(&bottom_height),
        };

        let StatusBarBundle {
            row: mut status_row,
            label: status_bar,
            corner: status_corner,
            grip_color,
        } = build_status_bar_row(&wind, &style_config, sender);
        outer.fixed(&status_row, 28);
        outer.end();
        wind.end();
        outer.layout();

        let sidebar_visible = initial_layout.sidebar_visible;
        set_sidebar_visible(
            &mut center_row,
            &mut sidebar,
            &mut sidebar_splitter,
            sidebar_width.get(),
            sidebar_visible,
        );
        bottom_panel.show_info_mode();
        set_bottom_visible(&mut work_area, &mut bottom_panel, &mut bottom_dock, false);
        wire_window_callbacks(&mut wind, &mut status_row, &live_cfg, sender);

        let style_dialog = StyleDialog::new(&style_config, sender);
        let mut ide = Self {
            sender,
            highlighter,
            runner,
            style_config,
            live_cfg,
            workspace: Workspace::new(),
            tabs_ui: Vec::new(),
            build_states: HashMap::new(),
            running_doc_id: None,
            defer_run_error_reveal: false,
            initial_layout,
            sidebar_visible,
            bottom_visible: false,
            console_doc_id: None,
            last_symbol_state: None,
            sidebar_width,
            bottom_minimum,
            wind,
            titlebar,
            menubar,
            center_row,
            sidebar,
            sidebar_splitter,
            work_area,
            tabs,
            bottom_dock,
            bottom_panel,
            status_row,
            status_bar,
            status_corner,
            grip_color,
            style_dialog,
        };
        ide.apply_chrome_theme_only();
        ide.wind.show();
        configure_frameless_os_window(&ide.wind, true);
        ide
    }

    fn apply_chrome_theme_only(&mut self) {
        let mut chrome = MainChromeWidgets {
            wind: &mut self.wind,
            titlebar: &mut self.titlebar,
            menubar: &mut self.menubar,
            tabs: &mut self.tabs,
            sidebar: &mut self.sidebar,
            bottom_panel: &mut self.bottom_panel,
            status_row: &mut self.status_row,
            status_bar: &mut self.status_bar,
            status_corner: &mut self.status_corner,
            grip_color: &self.grip_color,
            live_cfg: &self.live_cfg,
        };
        apply_main_chrome_theme(&self.style_config, &mut chrome);
    }

    fn apply_styles(&mut self) {
        let mut chrome = MainChromeWidgets {
            wind: &mut self.wind,
            titlebar: &mut self.titlebar,
            menubar: &mut self.menubar,
            tabs: &mut self.tabs,
            sidebar: &mut self.sidebar,
            bottom_panel: &mut self.bottom_panel,
            status_row: &mut self.status_row,
            status_bar: &mut self.status_bar,
            status_corner: &mut self.status_corner,
            grip_color: &self.grip_color,
            live_cfg: &self.live_cfg,
        };
        apply_and_persist_styles(
            &self.style_config,
            &mut chrome,
            &mut self.tabs_ui,
            &mut self.style_dialog,
        );
    }

    fn reveal_bottom_error(&mut self, error: &str) {
        show_bottom_panel(
            &mut self.work_area,
            &mut self.bottom_panel,
            &mut self.bottom_dock,
            &mut self.bottom_visible,
        );
        self.bottom_panel.report_error(error);
    }

    fn open_initial_tabs(&mut self) {
        spawn_empty_tab(
            &mut self.workspace,
            &mut self.tabs,
            &mut self.tabs_ui,
            &self.style_config,
            self.sender,
        );
        for arg in std::env::args_os().skip(1) {
            let candidate = PathBuf::from(arg);
            if let Err(error) = open_document_path(
                &mut self.workspace,
                &mut self.tabs,
                &mut self.tabs_ui,
                &self.style_config,
                &self.highlighter,
                self.sender,
                candidate,
            ) {
                self.bottom_panel.report_error(&error);
            }
        }
        if self.bottom_panel.take_error_reveal_request() {
            show_bottom_panel(
                &mut self.work_area,
                &mut self.bottom_panel,
                &mut self.bottom_dock,
                &mut self.bottom_visible,
            );
            self.bottom_panel.show_info_mode();
        }
        self.console_doc_id = self.workspace.active_doc().map(|doc| doc.id);
        self.refresh_workspace_ui();
    }

    fn run_event_loop(&mut self, app: &app::App, receiver: &app::Receiver<AppMsg>) {
        while app.wait() {
            let mut handled_any = false;
            let mut should_quit = false;

            while let Some(message) = receiver.recv() {
                handled_any = true;
                invalidate_stale_search(&self.workspace, &mut self.tabs_ui, &mut self.bottom_panel);
                if self.dispatch_message(message, app) {
                    should_quit = true;
                    break;
                }
            }

            if !should_quit && handled_any {
                self.post_dispatch_sync();
            }
        }
    }

    fn dispatch_message(&mut self, message: AppMsg, app: &app::App) -> bool {
        if let Some(quit) = self.try_dispatch_file_or_tab(&message, app) {
            return quit;
        }
        if self.try_dispatch_edit_or_buffer(message.clone()) {
            return false;
        }
        if self.try_dispatch_panel_or_search(&message) {
            return false;
        }
        if self.try_dispatch_build(&message) {
            return false;
        }
        self.dispatch_style_message(message);
        false
    }

    fn try_dispatch_file_or_tab(&mut self, message: &AppMsg, app: &app::App) -> Option<bool> {
        match *message {
            AppMsg::FileNew => {
                spawn_empty_tab(
                    &mut self.workspace,
                    &mut self.tabs,
                    &mut self.tabs_ui,
                    &self.style_config,
                    self.sender,
                );
            }
            AppMsg::FileOpen => {
                if let Err(error) = handle_file_open(
                    &mut self.workspace,
                    &mut self.tabs,
                    &mut self.tabs_ui,
                    &self.style_config,
                    &self.highlighter,
                    self.sender,
                ) {
                    self.reveal_bottom_error(&error);
                }
            }
            AppMsg::FileSave => self.handle_save_active(false),
            AppMsg::FileSaveAs => self.handle_save_active(true),
            AppMsg::ActivateTab(doc_id) => self.handle_activate_tab(doc_id),
            AppMsg::TabSwitched => {
                if let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id) {
                    activate_tab_ui(&mut self.tabs, &mut self.tabs_ui, doc_id);
                }
            }
            AppMsg::CloseActiveTab => self.handle_close_tab(None),
            AppMsg::CloseTab(doc_id) => self.handle_close_tab(Some(doc_id)),
            AppMsg::AppExit => return Some(self.handle_app_exit(app)),
            _ => return None,
        }
        Some(false)
    }

    fn handle_save_active(&mut self, force_save_as: bool) {
        let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id) else {
            return;
        };
        if let Err(error) = save_doc_with_ui(
            &mut self.workspace,
            &mut self.tabs,
            &mut self.tabs_ui,
            doc_id,
            force_save_as,
        ) {
            self.reveal_bottom_error(&error);
        } else {
            self.last_symbol_state = None;
        }
    }

    fn handle_activate_tab(&mut self, doc_id: usize) {
        if self.workspace.get(doc_id).is_none() {
            return;
        }
        if let Some(prev_id) = self.workspace.active_doc().map(|doc| doc.id)
            && let Some(prev_pos) = self
                .tabs_ui
                .iter()
                .find(|t| t.doc_id == prev_id)
                .map(|t| t.editor.insert_position())
            && let Some(prev_doc) = self.workspace.get_mut(prev_id)
        {
            prev_doc.cursor_pos = prev_pos;
        }
        self.workspace.set_active(doc_id);
        activate_tab_ui(&mut self.tabs, &mut self.tabs_ui, doc_id);
        if let Some(tab) = self.tabs_ui.iter_mut().find(|t| t.doc_id == doc_id) {
            if let Some(cursor) = self.workspace.get(doc_id).map(|doc| doc.cursor_pos) {
                tab.editor.set_insert_position(cursor);
            }
            tab.refresh_cursor_decorations();
        }
    }

    fn handle_close_tab(&mut self, target: Option<usize>) {
        let target_doc_id = target.or_else(|| self.workspace.active_doc().map(|doc| doc.id));
        let Some(doc_id) = target_doc_id else {
            return;
        };
        if self.workspace.get(doc_id).is_none() {
            return;
        }
        if confirm_close_doc(
            &mut self.workspace,
            &mut self.tabs,
            &mut self.tabs_ui,
            &self.style_config,
            &mut self.bottom_panel,
            doc_id,
        ) != CloseDecision::Proceed
        {
            return;
        }
        self.build_states.remove(&doc_id);
        remove_tab_by_id(
            &mut self.workspace,
            &mut self.tabs,
            &mut self.tabs_ui,
            doc_id,
        );
        if self.tabs_ui.is_empty() {
            spawn_empty_tab(
                &mut self.workspace,
                &mut self.tabs,
                &mut self.tabs_ui,
                &self.style_config,
                self.sender,
            );
        } else if let Some(active_id) = self.workspace.active_doc().map(|doc| doc.id) {
            activate_tab_ui(&mut self.tabs, &mut self.tabs_ui, active_id);
        }
        self.tabs.redraw();
    }

    fn handle_app_exit(&mut self, app: &app::App) -> bool {
        let doc_ids: Vec<_> = self
            .workspace
            .documents()
            .iter()
            .map(|doc| doc.id)
            .collect();
        for doc_id in doc_ids {
            if self.workspace.get(doc_id).is_some_and(|doc| doc.is_dirty) {
                self.workspace.set_active(doc_id);
                activate_tab_ui(&mut self.tabs, &mut self.tabs_ui, doc_id);
                if confirm_close_doc(
                    &mut self.workspace,
                    &mut self.tabs,
                    &mut self.tabs_ui,
                    &self.style_config,
                    &mut self.bottom_panel,
                    doc_id,
                ) == CloseDecision::Cancel
                {
                    return false;
                }
            }
        }
        let layout = EditorLayout {
            sidebar_visible: self.sidebar_visible,
            sidebar_width: self.sidebar_width.get(),
            bottom_height: self.bottom_dock.height.get(),
        };
        if layout != self.initial_layout
            && let Err(error) = layout.save(Path::new(LAYOUT_CONFIG_FILENAME))
        {
            eprintln!("Не удалось сохранить раскладку окна: {error}");
        }
        self.style_dialog.hide();
        app.quit();
        true
    }

    fn try_dispatch_edit_or_buffer(&mut self, message: AppMsg) -> bool {
        match message {
            AppMsg::CursorMoved(doc_id) => {
                if let Some(tab) = self.tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id) {
                    let cursor = tab.editor.insert_position();
                    if let Some(doc) = self.workspace.get_mut(doc_id) {
                        doc.cursor_pos = cursor;
                    }
                    tab.refresh_cursor_decorations();
                }
            }
            AppMsg::BufferChanged(doc_id) => {
                process_buffer_change(
                    doc_id,
                    None,
                    &mut self.workspace,
                    &mut self.tabs_ui,
                    &self.highlighter,
                );
                self.tabs.redraw();
            }
            AppMsg::BufferEdited(doc_id, command) => {
                process_buffer_change(
                    doc_id,
                    Some(command),
                    &mut self.workspace,
                    &mut self.tabs_ui,
                    &self.highlighter,
                );
                self.tabs.redraw();
            }
            AppMsg::HighlightReady => self.drain_highlight_responses(),
            AppMsg::EditUndo => self.handle_undo_redo(false),
            AppMsg::EditRedo => self.handle_undo_redo(true),
            AppMsg::EditCut | AppMsg::EditCopy | AppMsg::EditPaste => {
                self.handle_clipboard_action(&message);
            }
            AppMsg::EditSelectAll => {
                if let Some(tab) = active_tab_mut(&self.workspace, &mut self.tabs_ui) {
                    tab.buffer.select(0, tab.buffer.length());
                    let _ = tab.editor.take_focus();
                }
            }
            AppMsg::FormatCode => self.handle_format_code(),
            AppMsg::ToggleBreakpointCurrent => self.handle_toggle_current_breakpoint(),
            AppMsg::ToggleBreakpoint(doc_id, line) => {
                toggle_breakpoint(doc_id, line, &mut self.workspace, &mut self.tabs_ui);
            }
            _ => return false,
        }
        true
    }

    fn drain_highlight_responses(&mut self) {
        while let Some(response) = self.highlighter.try_recv() {
            let current = self
                .workspace
                .get(response.doc_id)
                .is_some_and(|doc| doc.revision == response.revision);
            if current
                && let Some(tab) = self
                    .tabs_ui
                    .iter_mut()
                    .find(|tab| tab.doc_id == response.doc_id)
                && tab.buffer.length() as usize == response.style_string.len()
            {
                tab.apply_highlight_string(&response.style_string);
            }
        }
    }

    fn handle_undo_redo(&mut self, redo: bool) {
        let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id) else {
            return;
        };
        if let Err(error) = replay_history(
            doc_id,
            redo,
            &mut self.workspace,
            &mut self.tabs_ui,
            &self.highlighter,
        ) {
            self.bottom_panel.report_error(&error);
        }
        self.tabs.redraw();
    }

    fn handle_clipboard_action(&mut self, message: &AppMsg) {
        let Some(tab) = active_tab_mut(&self.workspace, &mut self.tabs_ui) else {
            return;
        };
        match message {
            AppMsg::EditCut => tab.editor.cut(),
            AppMsg::EditCopy => tab.editor.copy(),
            AppMsg::EditPaste => tab.editor.paste(),
            _ => {}
        }
    }

    fn handle_format_code(&mut self) {
        let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id) else {
            return;
        };
        let (source, lang, cursor) = self
            .workspace
            .get(doc_id)
            .map(|doc| {
                let lang = SourceLanguage::from_path_and_text(
                    doc.file_path.as_deref(),
                    &doc.current_content,
                );
                (doc.current_content.clone(), lang, doc.cursor_pos)
            })
            .unwrap_or_else(|| (String::new(), SourceLanguage::Rust, 0));

        let formatted = match lang {
            SourceLanguage::Rust => format_rust_code(&source),
            SourceLanguage::Python => format_python_code(&source),
            SourceLanguage::C | SourceLanguage::Cpp | SourceLanguage::PlainText => {
                fltk::dialog::message_default(
                    "Автоформатирование доступно только для Rust и Python.",
                );
                return;
            }
        };

        if let Err(error) = apply_atomic_text_change(
            doc_id,
            formatted,
            cursor,
            &mut self.workspace,
            &mut self.tabs_ui,
            &self.highlighter,
        ) {
            self.bottom_panel.report_error(&error);
        } else {
            self.bottom_panel
                .append_log("Код автоматически выровнен.", None);
        }
        self.tabs.redraw();
    }

    fn handle_toggle_current_breakpoint(&mut self) {
        if let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id)
            && let Some(line) = self
                .tabs_ui
                .iter()
                .find(|tab| tab.doc_id == doc_id)
                .map(EditorTab::current_line)
        {
            toggle_breakpoint(doc_id, line, &mut self.workspace, &mut self.tabs_ui);
        }
    }

    fn try_dispatch_panel_or_search(&mut self, message: &AppMsg) -> bool {
        match *message {
            AppMsg::WindowResized => self.handle_window_resized(),
            AppMsg::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                set_sidebar_visible(
                    &mut self.center_row,
                    &mut self.sidebar,
                    &mut self.sidebar_splitter,
                    self.sidebar_width.get(),
                    self.sidebar_visible,
                );
            }
            AppMsg::ToggleBottomPanel => {
                self.bottom_visible = !self.bottom_visible;
                if !self.bottom_visible {
                    self.defer_run_error_reveal = true;
                }
                set_bottom_visible(
                    &mut self.work_area,
                    &mut self.bottom_panel,
                    &mut self.bottom_dock,
                    self.bottom_visible,
                );
            }
            AppMsg::ToggleTerminalCorner => self.handle_toggle_terminal_corner(),
            AppMsg::HideBottomPanel => {
                self.bottom_visible = false;
                self.defer_run_error_reveal = true;
                set_bottom_visible(
                    &mut self.work_area,
                    &mut self.bottom_panel,
                    &mut self.bottom_dock,
                    false,
                );
            }
            AppMsg::ShowSearchPanel => {
                show_bottom_panel(
                    &mut self.work_area,
                    &mut self.bottom_panel,
                    &mut self.bottom_dock,
                    &mut self.bottom_visible,
                );
                self.bottom_panel.show_search_mode();
            }
            AppMsg::ShowInfoPanel => {
                show_bottom_panel(
                    &mut self.work_area,
                    &mut self.bottom_panel,
                    &mut self.bottom_dock,
                    &mut self.bottom_visible,
                );
                self.bottom_panel.show_info_mode();
            }
            AppMsg::SidebarSymbolChosen => {
                if let Some(symbol) = self.sidebar.selected_symbol()
                    && let Some(tab) = active_tab_mut(&self.workspace, &mut self.tabs_ui)
                {
                    tab.goto_line(symbol.line, 1);
                }
            }
            AppMsg::SearchFind => {
                execute_search(&self.workspace, &mut self.tabs_ui, &mut self.bottom_panel);
            }
            AppMsg::SearchQueryChanged => {}
            AppMsg::SearchNext => self.handle_search_next(),
            AppMsg::SearchResultChosen => {
                if let Some(found) = self.bottom_panel.selected_search_match() {
                    goto_search_match(&self.workspace, &mut self.tabs_ui, &found);
                }
            }
            AppMsg::SearchReplace => self.handle_search_replace(false),
            AppMsg::SearchReplaceAll => self.handle_search_replace(true),
            AppMsg::BreakpointItemChosen => {
                if let Some(line) = self.bottom_panel.selected_breakpoint_line()
                    && let Some(tab) = active_tab_mut(&self.workspace, &mut self.tabs_ui)
                {
                    tab.goto_line(line, 1);
                }
            }
            AppMsg::ConsoleItemChosen => self.handle_console_item_chosen(),
            _ => return false,
        }
        true
    }

    fn handle_window_resized(&mut self) {
        if !self.sidebar_visible {
            return;
        }
        let clamped_w = clamp_sidebar_width(self.sidebar_width.get(), self.center_row.w());
        if clamped_w != self.sidebar.root.w() {
            self.center_row.fixed(&self.sidebar.root, clamped_w);
            self.center_row.layout();
        }
    }

    fn handle_toggle_terminal_corner(&mut self) {
        if !self.bottom_visible {
            show_bottom_panel(
                &mut self.work_area,
                &mut self.bottom_panel,
                &mut self.bottom_dock,
                &mut self.bottom_visible,
            );
            self.bottom_panel.show_info_mode();
        } else if !self.bottom_panel.is_info_mode() {
            self.bottom_panel.show_info_mode();
        } else {
            self.bottom_visible = false;
            self.defer_run_error_reveal = true;
            set_bottom_visible(
                &mut self.work_area,
                &mut self.bottom_panel,
                &mut self.bottom_dock,
                false,
            );
        }
    }

    fn handle_search_next(&mut self) {
        if self.bottom_panel.search_match_count() == 0 {
            execute_search(&self.workspace, &mut self.tabs_ui, &mut self.bottom_panel);
        }
        if let Some(found) = self.bottom_panel.next_search_match() {
            goto_search_match(&self.workspace, &mut self.tabs_ui, &found);
        }
    }

    fn handle_search_replace(&mut self, prefer_replace_all: bool) {
        if self.bottom_panel.search_match_count() == 0 {
            execute_search(&self.workspace, &mut self.tabs_ui, &mut self.bottom_panel);
        }
        handle_replace_request(
            prefer_replace_all,
            &self.style_config,
            &mut self.workspace,
            &mut self.tabs_ui,
            &self.highlighter,
            &mut self.bottom_panel,
        );
        self.tabs.redraw();
    }

    fn handle_console_item_chosen(&mut self) {
        if let Some(target) = self.bottom_panel.selected_console_target()
            && let Err(error) = navigate_to_target(
                target,
                &mut self.workspace,
                &mut self.tabs,
                &mut self.tabs_ui,
                &self.style_config,
                &self.highlighter,
                self.sender,
            )
        {
            self.bottom_panel.report_error(&error);
        }
    }

    fn try_dispatch_build(&mut self, message: &AppMsg) -> bool {
        match *message {
            AppMsg::RunCurrent => self.handle_run_current(),
            AppMsg::RunnerReady => self.drain_runner_responses(),
            _ => return false,
        }
        true
    }

    fn ensure_saved_for_run(&mut self, doc_id: usize) -> bool {
        let must_save = self
            .workspace
            .get(doc_id)
            .is_some_and(|doc| doc.file_path.is_none() || doc.is_dirty);
        if !must_save {
            return true;
        }
        match save_doc_with_ui(
            &mut self.workspace,
            &mut self.tabs,
            &mut self.tabs_ui,
            doc_id,
            false,
        ) {
            Ok(saved) => saved,
            Err(error) => {
                self.reveal_bottom_error(&error);
                false
            }
        }
    }

    fn handle_run_current(&mut self) {
        if self.running_doc_id.is_some() {
            return;
        }
        let Some(doc_id) = self.workspace.active_doc().map(|doc| doc.id) else {
            return;
        };
        if !self.ensure_saved_for_run(doc_id) {
            return;
        }
        let Some(path) = self
            .workspace
            .get(doc_id)
            .and_then(|doc| doc.file_path.clone())
        else {
            return;
        };

        self.defer_run_error_reveal = false;
        self.build_states
            .insert(doc_id, BuildState::Running(path.clone()));
        match self.runner.submit(RunRequest {
            doc_id,
            file_path: path,
        }) {
            Ok(()) => self.running_doc_id = Some(doc_id),
            Err(error) => {
                self.build_states.insert(doc_id, BuildState::Failed(error));
                if !self.bottom_visible {
                    show_bottom_panel(
                        &mut self.work_area,
                        &mut self.bottom_panel,
                        &mut self.bottom_dock,
                        &mut self.bottom_visible,
                    );
                    self.bottom_panel.show_info_mode();
                }
            }
        }
        self.console_doc_id = Some(doc_id);
        display_build_state(doc_id, &self.build_states, &mut self.bottom_panel);
    }

    fn drain_runner_responses(&mut self) {
        while let Some(response) = self.runner.try_recv() {
            let doc_id = response.doc_id;
            if self.running_doc_id == Some(doc_id) {
                self.running_doc_id = None;
            }
            if self.workspace.get(doc_id).is_none() {
                continue;
            }
            let state = match response.result {
                Ok(output) => BuildState::Finished(output),
                Err(error) => BuildState::Failed(error),
            };
            let failed = !matches!(&state, BuildState::Finished(output) if output.success);
            self.build_states.insert(doc_id, state);

            if self
                .workspace
                .active_doc()
                .is_some_and(|doc| doc.id == doc_id)
            {
                if failed && !self.bottom_visible && !self.defer_run_error_reveal {
                    show_bottom_panel(
                        &mut self.work_area,
                        &mut self.bottom_panel,
                        &mut self.bottom_dock,
                        &mut self.bottom_visible,
                    );
                    self.bottom_panel.show_info_mode();
                }
                self.console_doc_id = Some(doc_id);
                display_build_state(doc_id, &self.build_states, &mut self.bottom_panel);
            }
        }
    }

    fn dispatch_style_message(&mut self, message: AppMsg) {
        match message {
            AppMsg::ZoomFontDelta(delta) => {
                self.set_clamped_font_size(self.style_config.font_size + delta);
            }
            AppMsg::ZoomFontReset => self.set_clamped_font_size(15),
            AppMsg::OpenStyleDialog => self.style_dialog.show(&self.style_config),
            AppMsg::CloseStyleDialog => self.style_dialog.hide(),
            AppMsg::StyleApplyPreset(preset) => {
                apply_preset_preserving_ux(&mut self.style_config, preset);
                self.apply_styles();
            }
            AppMsg::StyleApplySkin(skin) => {
                self.style_config.ui_skin = skin;
                self.apply_styles();
            }
            AppMsg::StylePresetChoiceChanged => {
                if let Some(preset) = self.style_dialog.selected_preset() {
                    apply_preset_preserving_ux(&mut self.style_config, preset);
                    self.apply_styles();
                }
            }
            AppMsg::StyleSkinChanged => {
                self.style_config.ui_skin = self.style_dialog.selected_ui_skin();
                self.apply_styles();
            }
            AppMsg::StyleWindowControlsChanged => {
                self.style_config.window_controls = self.style_dialog.selected_window_controls();
                self.apply_styles();
            }
            AppMsg::StyleCursorShapeChanged => {
                self.style_config.cursor_shape = self.style_dialog.selected_cursor_shape();
                self.apply_styles();
            }
            AppMsg::StyleGuidesChanged => {
                self.style_config.column_ruler = self.style_dialog.selected_column_ruler();
                self.style_config.highlight_active_line =
                    self.style_dialog.selected_highlight_active_line();
                self.style_config.highlight_matching_brackets =
                    self.style_dialog.selected_highlight_brackets();
                self.apply_styles();
            }
            AppMsg::StyleImportClipboardJson => self.style_dialog.request_clipboard_paste(),
            AppMsg::StyleImportedJsonText(json_text) => {
                self.apply_imported_json_theme(&json_text, None);
            }
            AppMsg::StyleImportFileJson => self.handle_import_json_file(),
            AppMsg::StyleFontChanged => {
                self.style_config.font_family = self.style_dialog.selected_font_family();
                self.apply_styles();
            }
            AppMsg::StyleFontSizeChanged => {
                self.style_config.font_size = self.style_dialog.selected_font_size();
                self.apply_styles();
            }
            AppMsg::StylePickBackground => self.handle_pick_background_color(),
            AppMsg::StylePickTokenColor(category) => self.handle_pick_token_color(category),
            AppMsg::StyleWeightChanged(category) => self.handle_weight_changed(category),
            _ => {}
        }
    }

    fn set_clamped_font_size(&mut self, raw_size: i32) {
        let target = raw_size.clamp(10, 28);
        if target != self.style_config.font_size {
            self.style_config.font_size = target;
            self.apply_styles();
        }
    }

    fn apply_imported_json_theme(&mut self, json_text: &str, source_path: Option<&Path>) {
        match self.style_config.from_imported_json(json_text) {
            Ok((imported, theme_name)) => {
                self.style_config = imported;
                self.apply_styles();
                let label = theme_name.as_deref().unwrap_or("пользовательская");
                let msg = match source_path {
                    Some(path) => format!(
                        "Импортирована JSON-палитра «{}» из «{}».",
                        label,
                        path.display()
                    ),
                    None => format!("Импортирована JSON-палитра «{}».", label),
                };
                self.bottom_panel.append_log(&msg, None);
            }
            Err(error) => self.reveal_bottom_error(&error),
        }
    }

    fn handle_import_json_file(&mut self) {
        match read_json_theme_file_dialog() {
            Ok(Some((json_text, source_path))) => {
                self.apply_imported_json_theme(&json_text, Some(&source_path));
            }
            Ok(None) => {}
            Err(error) => self.reveal_bottom_error(&error),
        }
    }

    fn handle_pick_background_color(&mut self) {
        let Some(color) = pick_color_dialog(
            "Выбор цвета фона редактора",
            self.style_config.background_rgb,
            &self.style_config,
        ) else {
            return;
        };
        self.style_config.background_rgb = color;
        if self.style_config.is_dark() {
            self.style_config.gutter_bg_rgb = (
                color.0.saturating_add(10),
                color.1.saturating_add(12),
                color.2.saturating_add(16),
            );
            self.style_config.gutter_fg_rgb = (140, 156, 184);
        } else {
            self.style_config.gutter_bg_rgb = (
                color.0.saturating_sub(14),
                color.1.saturating_sub(10),
                color.2.saturating_sub(6),
            );
            self.style_config.gutter_fg_rgb = (71, 85, 105);
        }
        self.apply_styles();
    }

    fn handle_pick_token_color(&mut self, category: TokenCategory) {
        let old = self.style_config.rule(category);
        if let Some(color) = pick_color_dialog(
            &format!("Палитра цвета — {}", category.display_name()),
            old.rgb,
            &self.style_config,
        ) {
            self.style_config.set_rule(
                category,
                TokenStyleRule {
                    rgb: color,
                    weight: old.weight,
                },
            );
            self.apply_styles();
        }
    }

    fn handle_weight_changed(&mut self, category: TokenCategory) {
        if let Some(weight) = self.style_dialog.selected_weight(category) {
            let old = self.style_config.rule(category);
            self.style_config.set_rule(
                category,
                TokenStyleRule {
                    rgb: old.rgb,
                    weight,
                },
            );
            self.apply_styles();
        }
    }

    fn post_dispatch_sync(&mut self) {
        invalidate_stale_search(&self.workspace, &mut self.tabs_ui, &mut self.bottom_panel);

        let reveal_error = self.bottom_panel.take_error_reveal_request();
        let active_console_doc = self.workspace.active_doc().map(|doc| doc.id);
        if reveal_error {
            show_bottom_panel(
                &mut self.work_area,
                &mut self.bottom_panel,
                &mut self.bottom_dock,
                &mut self.bottom_visible,
            );
            self.bottom_panel.show_info_mode();
        } else if active_console_doc != self.console_doc_id {
            if let Some(doc_id) = active_console_doc {
                display_build_state(doc_id, &self.build_states, &mut self.bottom_panel);
            } else {
                self.bottom_panel.clear_console();
            }
        }
        self.console_doc_id = active_console_doc;

        let minimum = self.bottom_panel.min_height();
        self.bottom_minimum.set(minimum);
        if self.bottom_visible {
            let height =
                clamp_bottom_height(self.bottom_dock.height.get(), self.work_area.h(), minimum);
            if height != self.bottom_panel.root.h() {
                self.work_area.fixed(&self.bottom_panel.root, height);
                self.work_area.layout();
                self.work_area.redraw();
            }
        }

        self.titlebar.set_run_busy(self.running_doc_id.is_some());
        let output_label = match active_console_doc.and_then(|id| self.build_states.get(&id)) {
            Some(BuildState::Running(_)) => "Вывод · запуск",
            Some(BuildState::Finished(output)) if output.success => "Вывод · готово",
            Some(_) => "Вывод · ошибка",
            None => "Вывод",
        };
        if self.status_corner.console_btn.label() != output_label {
            self.status_corner.console_btn.set_label(output_label);
        }

        self.refresh_workspace_ui();
    }

    fn refresh_workspace_ui(&mut self) {
        self.tabs.bar.sync_from_workspace(&self.workspace);
        let output_visible = self.bottom_visible && self.bottom_panel.is_info_mode();
        self.titlebar
            .set_layout_state(self.sidebar_visible, output_visible);

        let chrome = self.style_config.chrome_palette();
        let (r, g, b) = if output_visible {
            chrome.neon_rgb
        } else {
            chrome.text_fg
        };
        self.status_corner
            .console_btn
            .set_label_color(fltk_rgb(r, g, b));
        let (mr, mg, mb) = chrome.muted_fg;
        self.status_corner
            .language_label
            .set_label_color(fltk_rgb(mr, mg, mb));

        let Some(doc) = self.workspace.active_doc() else {
            self.titlebar.set_document_dirty(false);
            self.status_row.redraw();
            return;
        };
        self.titlebar.set_document_dirty(doc.is_dirty);
        self.wind.set_label(&doc.window_title());

        let (line, column) = self
            .tabs_ui
            .iter()
            .find(|tab| tab.doc_id == doc.id)
            .map_or((1, 1), EditorTab::cursor_line_col);
        let avail_status_w = if self.status_bar.w() > 120 {
            self.status_bar.w()
        } else {
            (self.wind.w() - 280).max(240)
        };
        let max_path_chars = ((avail_status_w - 430).max(168) / 7) as usize;
        self.status_bar
            .set_label(&doc.status_bar_line(line, column, max_path_chars));
        self.status_bar
            .set_tooltip(&doc.status_bar_line(line, column, usize::MAX));

        let lang =
            SourceLanguage::from_path_and_text(doc.file_path.as_deref(), &doc.current_content);
        self.status_corner
            .language_label
            .set_label(lang.status_label());
        self.status_corner.language_label.set_tooltip(&format!(
            "Размер шрифта: {} пт",
            self.style_config.font_size
        ));
        self.status_row.redraw();

        let symbol_state = (doc.id, doc.revision);
        if self.sidebar_visible && self.last_symbol_state != Some(symbol_state) {
            let (detected_lang, symbols) =
                extract_symbols_for_document(doc.file_path.as_deref(), &doc.current_content);
            self.sidebar
                .update_symbols_for_language(detected_lang, symbols);
            self.last_symbol_state = Some(symbol_state);
        }
        self.bottom_panel
            .update_info(line, column, &doc.sorted_breakpoints());
    }
}

fn apply_main_chrome_theme(cfg: &EditorStyleConfig, chrome_ui: &mut MainChromeWidgets<'_>) {
    *chrome_ui.live_cfg.borrow_mut() = cfg.clone();
    let chrome = cfg.chrome_palette();
    let panel = fltk_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
    let text = fltk_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);
    let muted = fltk_rgb(chrome.muted_fg.0, chrome.muted_fg.1, chrome.muted_fg.2);
    let accent = fltk_rgb(
        chrome.accent_rgb.0,
        chrome.accent_rgb.1,
        chrome.accent_rgb.2,
    );
    let strip = fltk_rgb(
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
    chrome_ui.tabs.bar.apply_theme(cfg);
    chrome_ui.tabs.stack.set_color(editor_bg);
    chrome_ui.sidebar.apply_theme(cfg);
    chrome_ui.bottom_panel.apply_theme(cfg);
    chrome_ui.status_bar.set_label_color(text);
    chrome_ui
        .status_corner
        .language_label
        .set_label_color(muted);
    style_button(&mut chrome_ui.status_corner.console_btn, cfg);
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
        chrome_ui.bottom_panel.report_error(&error);
    }
    app::redraw();
}

fn process_buffer_change(
    doc_id: usize,
    command: Option<TextEditCommand>,
    workspace: &mut Workspace,
    tabs_ui: &mut [EditorTab],
    highlighter: &BackgroundHighlighter,
) {
    let Some(tab_index) = tabs_ui.iter().position(|tab| tab.doc_id == doc_id) else {
        return;
    };
    let current_text = tabs_ui[tab_index].buffer.text();
    let cursor = tabs_ui[tab_index].editor.insert_position();
    tabs_ui[tab_index].adjust_gutter_width();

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
    let cursor_after = new_text.floor_char_boundary(cursor_after.max(0) as usize) as i32;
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

fn invalidate_stale_search(
    workspace: &Workspace,
    tabs_ui: &mut [EditorTab],
    bottom_panel: &mut BottomPanel,
) {
    let active = workspace.active_doc().map(|doc| (doc.id, doc.revision));
    if let Some(doc_id) = bottom_panel.invalidate_search_context(active)
        && let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id)
    {
        tab.clear_search_highlights();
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
    bottom_panel.set_search_context(doc.id, doc.revision, query.clone());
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
        tab.refresh_cursor_decorations();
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
    tabs: &mut EditorTabsHost,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    highlighter: &BackgroundHighlighter,
    sender: app::Sender<AppMsg>,
) -> Result<(), String> {
    if let Some(path) = target.file {
        // The runner resolves paths relative to the stage that emitted them.
        if !path.is_absolute() || !path.is_file() {
            return Err(format!("Не найден файл диагностики «{}»", path.display()));
        }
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

    if let Some(tab) = active_tab_mut(workspace, tabs_ui) {
        tab.goto_line(target.line, target.column);
    }
    Ok(())
}

fn handle_file_open(
    workspace: &mut Workspace,
    tabs: &mut EditorTabsHost,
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
    tabs: &mut EditorTabsHost,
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
        for existing in tabs_ui.iter_mut() {
            existing.container.hide();
        }
        let area = tab_client_area(tabs);
        tabs.stack.begin();
        let mut tab = EditorTab::new(doc_id, &title, &text, style_cfg, area, sender);
        tab.container.show();
        tabs.stack.end();
        if is_large {
            highlighter.submit(HighlightRequest {
                doc_id,
                revision,
                text,
            });
        }
        let _ = tab.editor.clone().take_focus();
        tabs_ui.push(tab);
        tabs.bar.sync_from_workspace(workspace);
        tabs.redraw();
    } else {
        workspace.set_active(doc_id);
        activate_tab_ui(tabs, tabs_ui, doc_id);
        tabs.bar.sync_from_workspace(workspace);
    }
    Ok(doc_id)
}

fn save_doc_with_ui(
    workspace: &mut Workspace,
    tabs: &mut EditorTabsHost,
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
                    .as_deref()
                    .and_then(Path::file_name)
                    .map(OsStr::to_string_lossy)
                    .map(std::borrow::Cow::into_owned)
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

    workspace.save_doc_as(doc_id, &target_path)?;
    if let Some(title) = workspace.get(doc_id).map(Document::tab_title)
        && let Some(tab) = tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id)
    {
        tab.update_tab_label(&title);
    }
    tabs.bar.sync_from_workspace(workspace);
    tabs.redraw();
    Ok(true)
}

fn confirm_close_doc(
    workspace: &mut Workspace,
    tabs: &mut EditorTabsHost,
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
                fltk::dialog::alert_default(&error);
                bottom_panel.report_error(&error);
                CloseDecision::Cancel
            }
        },
        Some(1) => CloseDecision::Proceed,
        _ => CloseDecision::Cancel,
    }
}

fn remove_tab_by_id(
    workspace: &mut Workspace,
    tabs: &mut EditorTabsHost,
    tabs_ui: &mut Vec<EditorTab>,
    doc_id: usize,
) {
    if let Some(index) = tabs_ui.iter().position(|tab| tab.doc_id == doc_id) {
        let removed = tabs_ui.remove(index);
        tabs.stack.remove(&removed.container);
        removed.dispose();
    }
    workspace.close_doc(doc_id);
    tabs.bar.sync_from_workspace(workspace);
}

fn activate_tab_ui(tabs: &mut EditorTabsHost, tabs_ui: &mut [EditorTab], doc_id: usize) {
    for tab in tabs_ui.iter_mut() {
        if tab.doc_id == doc_id {
            tab.container.show();
            let _ = tab.editor.take_focus();
        } else {
            tab.container.hide();
        }
    }
    tabs.redraw();
}

fn active_tab_mut<'a>(
    workspace: &Workspace,
    tabs_ui: &'a mut [EditorTab],
) -> Option<&'a mut EditorTab> {
    let doc_id = workspace.active_doc()?.id;
    tabs_ui.iter_mut().find(|tab| tab.doc_id == doc_id)
}

fn tab_client_area(tabs: &EditorTabsHost) -> (i32, i32, i32, i32) {
    (
        tabs.stack.x(),
        tabs.stack.y(),
        tabs.stack.w(),
        tabs.stack.h().max(10),
    )
}

fn spawn_empty_tab(
    workspace: &mut Workspace,
    tabs: &mut EditorTabsHost,
    tabs_ui: &mut Vec<EditorTab>,
    style_cfg: &EditorStyleConfig,
    sender: app::Sender<AppMsg>,
) {
    let doc_id = workspace.create_empty_doc();
    let title = workspace
        .get(doc_id)
        .map_or_else(|| "Без имени 1".to_string(), Document::tab_title);
    for existing in tabs_ui.iter_mut() {
        existing.container.hide();
    }
    let area = tab_client_area(tabs);
    tabs.stack.begin();
    let mut tab = EditorTab::new(doc_id, &title, "", style_cfg, area, sender);
    tab.container.show();
    tabs.stack.end();
    let _ = tab.editor.clone().take_focus();
    tabs_ui.push(tab);
    tabs.bar.sync_from_workspace(workspace);
    tabs.redraw();
}

fn set_sidebar_visible(
    center: &mut Flex,
    sidebar: &mut CodeSidebar,
    splitter: &mut Widget,
    width: i32,
    visible: bool,
) {
    if visible {
        sidebar.root.show();
        splitter.show();
        center.fixed(&sidebar.root, clamp_sidebar_width(width, center.w()));
        center.fixed(splitter, PANEL_SPLITTER_THICKNESS);
    } else {
        center.fixed(&sidebar.root, 0);
        center.fixed(splitter, 0);
        sidebar.root.hide();
        splitter.hide();
    }
    center.layout();
    center.redraw();
}

fn set_bottom_visible(
    work_area: &mut Flex,
    panel: &mut BottomPanel,
    dock: &mut BottomDock,
    visible: bool,
) {
    if visible {
        dock.splitter.show();
        panel.root.show();
        work_area.fixed(&dock.splitter, PANEL_SPLITTER_THICKNESS);
        work_area.fixed(
            &panel.root,
            clamp_bottom_height(dock.height.get(), work_area.h(), panel.min_height()),
        );
    } else {
        work_area.fixed(&dock.splitter, 0);
        work_area.fixed(&panel.root, 0);
        dock.splitter.hide();
        panel.root.hide();
    }
    work_area.layout();
    work_area.redraw();
}

fn show_bottom_panel(
    work_area: &mut Flex,
    panel: &mut BottomPanel,
    dock: &mut BottomDock,
    visible: &mut bool,
) {
    *visible = true;
    set_bottom_visible(work_area, panel, dock, true);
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

#[cfg(test)]
mod tests {
    use super::*;
    use ideeditor::ui::bottom_panel::BOTTOM_PANEL_SEARCH_MIN_HEIGHT;

    #[test]
    fn fresh_or_invalid_layout_starts_with_editor_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LAYOUT_CONFIG_FILENAME);
        assert!(!EditorLayout::load(&path).sidebar_visible);
        fs::write(&path, "invalid JSON").unwrap();
        assert_eq!(EditorLayout::load(&path), EditorLayout::default());
    }

    #[test]
    fn layout_remembers_sidebar_and_bottom_panel_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LAYOUT_CONFIG_FILENAME);
        let original = EditorLayout {
            sidebar_visible: true,
            sidebar_width: 285,
            bottom_height: 310,
        };
        original.save(&path).unwrap();
        assert_eq!(EditorLayout::load(&path), original);
        assert_eq!(clamp_sidebar_width(900, 720), 400);
        assert_eq!(clamp_sidebar_width(-10, 720), MIN_SIDEBAR_WIDTH);
        assert_eq!(
            clamp_bottom_height(900, 700, BOTTOM_PANEL_INFO_MIN_HEIGHT),
            MAX_BOTTOM_HEIGHT
        );
        assert_eq!(
            clamp_bottom_height(-20, 700, BOTTOM_PANEL_INFO_MIN_HEIGHT),
            BOTTOM_PANEL_INFO_MIN_HEIGHT
        );
        assert_eq!(
            clamp_bottom_height(
                BOTTOM_PANEL_INFO_MIN_HEIGHT,
                700,
                BOTTOM_PANEL_SEARCH_MIN_HEIGHT
            ),
            BOTTOM_PANEL_SEARCH_MIN_HEIGHT,
        );
        assert!(clamp_bottom_height(400, 330, BOTTOM_PANEL_INFO_MIN_HEIGHT) < 220);
    }
}
