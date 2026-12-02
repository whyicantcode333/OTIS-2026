use crate::{
    model::{
        analyzer::{CodeSymbol, SourceLanguage, SymbolKind},
        style_config::EditorStyleConfig,
    },
    ui::{
        editor_tab::AppMsg,
        theme::{contain_wheel_scroll, guard_wheel_outside, style_button},
    },
};
use fltk::{
    app,
    browser::HoldBrowser,
    button::Button,
    enums::{Align, Color, Font, FrameType},
    frame::Frame,
    group::{Flex, FlexType},
    prelude::*,
};

pub const SIDEBAR_WIDTH: i32 = 235;

/// Боковая панель структуры Rust-кода.
pub struct CodeSidebar {
    pub root: Flex,
    title: Frame,
    close_button: Button,
    browser: HoldBrowser,
    symbols: Vec<CodeSymbol>,
}

impl CodeSidebar {
    pub fn new(cfg: &EditorStyleConfig, sender: app::Sender<AppMsg>) -> Self {
        let mut root = Flex::default().with_type(FlexType::Column);
        root.set_frame(FrameType::FlatBox);
        root.set_margins(8, 8, 8, 8);
        root.set_pad(6);

        let mut header = Flex::default().with_type(FlexType::Row);
        header.set_pad(6);

        let mut title = Frame::default().with_label("СТРУКТУРА КОДА");
        title.set_align(Align::Left | Align::Inside);
        title.set_label_font(Font::HelveticaBold);
        title.set_label_size(12);

        let mut close_button = Button::default().with_label("×");
        close_button.set_tooltip("Скрыть панель структуры (Ctrl+B)");
        close_button.emit(sender, AppMsg::ToggleSidebar);
        header.fixed(&close_button, 32);
        header.end();
        root.fixed(&header, 30);

        let mut browser = HoldBrowser::default();
        browser.set_frame(FrameType::FlatBox);
        browser.set_text_size(13);
        guard_wheel_outside(&mut browser);
        browser.set_callback(move |_| sender.send(AppMsg::SidebarSymbolChosen));

        root.end();
        contain_wheel_scroll(&mut root);

        let mut sidebar = Self {
            root,
            title,
            close_button,
            browser,
            symbols: Vec::new(),
        };
        sidebar.apply_theme(cfg);
        sidebar
    }

    pub fn update_symbols(&mut self, symbols: Vec<CodeSymbol>) {
        self.update_symbols_for_language(SourceLanguage::Rust, symbols);
    }

    pub fn update_symbols_for_language(
        &mut self,
        language: SourceLanguage,
        symbols: Vec<CodeSymbol>,
    ) {
        self.title
            .set_label(&format!("СТРУКТУРА · {}", language.sidebar_badge()));
        self.symbols = symbols;
        self.browser.clear();
        self.browser.set_position(0);

        if self.symbols.is_empty() {
            self.browser.add("  Структурные элементы не найдены");
            self.browser.deactivate();
        } else {
            self.browser.activate();
            for symbol in &self.symbols {
                let icon = match symbol.kind {
                    SymbolKind::Function => "ƒ",
                    SymbolKind::Method => "m",
                    SymbolKind::Class => "C",
                    SymbolKind::Struct => "S",
                    SymbolKind::Union => "U",
                    SymbolKind::Enum => "E",
                    SymbolKind::Namespace => "N",
                    SymbolKind::Impl => "I",
                    SymbolKind::Trait => "T",
                    SymbolKind::Module => "M",
                    SymbolKind::TypeAlias => "τ",
                    SymbolKind::Constant => "K",
                    SymbolKind::Static => "●",
                    SymbolKind::Macro => "#",
                };
                // Методы классов компактно отображаем с отступом без дублирования префикса класса,
                // чтобы длинные имена не вызывали горизонтальную полосу прокрутки.
                let (indent, short_name) = if symbol.kind == SymbolKind::Method {
                    let member = symbol
                        .name
                        .rsplit_once("::")
                        .or_else(|| symbol.name.rsplit_once('.'))
                        .map(|(_, m)| m)
                        .unwrap_or(&symbol.name);
                    ("    ", member)
                } else {
                    ("  ", symbol.name.as_str())
                };
                self.browser.add(&escape_browser_text(&format!(
                    "{}{}  {}  :{}",
                    indent, icon, short_name, symbol.line
                )));
            }
        }
        self.root.redraw();
    }

    pub fn selected_symbol(&self) -> Option<CodeSymbol> {
        let index = self.browser.value();
        if index <= 0 {
            return None;
        }
        self.symbols.get((index - 1) as usize).cloned()
    }

    pub fn apply_theme(&mut self, cfg: &EditorStyleConfig) {
        let chrome = cfg.chrome_palette();
        let panel = Color::from_rgb(chrome.panel_bg.0, chrome.panel_bg.1, chrome.panel_bg.2);
        let surface = Color::from_rgb(
            chrome.surface_bg.0,
            chrome.surface_bg.1,
            chrome.surface_bg.2,
        );
        let text = Color::from_rgb(chrome.text_fg.0, chrome.text_fg.1, chrome.text_fg.2);
        let muted = Color::from_rgb(chrome.muted_fg.0, chrome.muted_fg.1, chrome.muted_fg.2);
        let accent = Color::from_rgb(
            chrome.accent_rgb.0,
            chrome.accent_rgb.1,
            chrome.accent_rgb.2,
        );

        self.root.set_color(panel);
        self.title.set_label_color(muted);
        style_button(&mut self.close_button, cfg);
        self.browser.set_color(surface);
        self.browser.set_label_color(text);
        self.browser.set_selection_color(accent);
        self.root.redraw();
    }
}

fn escape_browser_text(text: &str) -> String {
    text.replace('@', "@@")
}
