use crate::model::lexer::TokenCategory;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Имя файла конфигурации стилей по умолчанию (создаётся рядом с проектом/исполняемым файлом).
pub const DEFAULT_CONFIG_FILENAME: &str = "editor_styles.json";

const fn default_true() -> bool {
    true
}

/// Визуальный стиль оформления элементов интерфейса (SDF-кнопок, выпадающих списков, шапки).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiSkin {
    /// Скруглённые стеклянные капсулы с преломлением и бликом Френеля
    #[default]
    LiquidGlass,
    /// Базовый строгий плоский стиль современных IDE (Zed / VS Code)
    BasicFlat,
    /// Тактильные матовые клавиши с мягким объёмом кейкапа (Tactile Matte)
    TactileMatte,
    /// Ультра-минимализм с острыми углами 2px и акцентной линией (Zed / TUI Sharp)
    ZedSharp,
    /// Контурный кибер-стиль с неоновым свечением рамки (Neon Outlined)
    NeonOutlined,
}

impl Serialize for UiSkin {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let name = match self {
            UiSkin::LiquidGlass => "LiquidGlass",
            UiSkin::BasicFlat => "BasicFlat",
            UiSkin::TactileMatte => "TactileMatte",
            UiSkin::ZedSharp => "ZedSharp",
            UiSkin::NeonOutlined => "NeonOutlined",
        };
        serializer.serialize_str(name)
    }
}

impl<'de> Deserialize<'de> for UiSkin {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "BasicFlat" | "FlatMinimal" => UiSkin::BasicFlat,
            "TactileMatte" => UiSkin::TactileMatte,
            "ZedSharp" => UiSkin::ZedSharp,
            "NeonOutlined" => UiSkin::NeonOutlined,
            _ => UiSkin::LiquidGlass,
        })
    }
}

impl UiSkin {
    pub const ALL: [UiSkin; 5] = [
        UiSkin::LiquidGlass,
        UiSkin::BasicFlat,
        UiSkin::TactileMatte,
        UiSkin::ZedSharp,
        UiSkin::NeonOutlined,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            UiSkin::LiquidGlass => "Liquid Glass (Стеклянные капсулы)",
            UiSkin::BasicFlat => "Базовый минималистичный (IDE)",
            UiSkin::TactileMatte => "Tactile Matte (Матовые клавиши)",
            UiSkin::ZedSharp => "Zed Sharp (Острые углы 2px)",
            UiSkin::NeonOutlined => "Neon Outlined (Неоновый контур)",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            UiSkin::LiquidGlass => 0,
            UiSkin::BasicFlat => 1,
            UiSkin::TactileMatte => 2,
            UiSkin::ZedSharp => 3,
            UiSkin::NeonOutlined => 4,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => UiSkin::BasicFlat,
            2 => UiSkin::TactileMatte,
            3 => UiSkin::ZedSharp,
            4 => UiSkin::NeonOutlined,
            _ => UiSkin::LiquidGlass,
        }
    }
}

/// Стиль кнопок управления безрамочным окном в кастомной шапке (`CustomTitleBar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WindowControlsStyle {
    /// Классические цветные точки macOS (● ● ●)
    #[default]
    MacTrafficLights,
    /// Монохромные приглушённые точки в тон темы (загораются цветом при наведении)
    MonochromeDots,
    /// Строгие векторные глифы IDE (×  —  □) с рубиновой подсветкой закрытия
    MinimalGlyphs,
}

impl WindowControlsStyle {
    pub const ALL: [WindowControlsStyle; 3] = [
        WindowControlsStyle::MacTrafficLights,
        WindowControlsStyle::MonochromeDots,
        WindowControlsStyle::MinimalGlyphs,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            WindowControlsStyle::MacTrafficLights => "Цветные точки macOS",
            WindowControlsStyle::MonochromeDots => "Монохромные точки (дзен)",
            WindowControlsStyle::MinimalGlyphs => "Строгие глифы IDE (× — □)",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            WindowControlsStyle::MacTrafficLights => 0,
            WindowControlsStyle::MonochromeDots => 1,
            WindowControlsStyle::MinimalGlyphs => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => WindowControlsStyle::MonochromeDots,
            2 => WindowControlsStyle::MinimalGlyphs,
            _ => WindowControlsStyle::MacTrafficLights,
        }
    }
}

/// Форма текстовой каретки в области кода (`EditorTab`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CursorShape {
    /// Классическая тонкая вертикальная линия современного редактора
    #[default]
    Line,
    /// Плотный прямоугольный блок в стиле терминалов и Vim / Neovim
    Block,
    /// Утолщённая яркая каретка для больших мониторов
    Heavy,
    /// Классический указатель вставки снизу строки
    Caret,
}

impl CursorShape {
    pub const ALL: [CursorShape; 4] = [
        CursorShape::Line,
        CursorShape::Block,
        CursorShape::Heavy,
        CursorShape::Caret,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            CursorShape::Line => "Тонкая линия ( │ )",
            CursorShape::Block => "Плотный блок ( █ )",
            CursorShape::Heavy => "Утолщённая каретка",
            CursorShape::Caret => "Классический ( ‸ )",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            CursorShape::Line => 0,
            CursorShape::Block => 1,
            CursorShape::Heavy => 2,
            CursorShape::Caret => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => CursorShape::Block,
            2 => CursorShape::Heavy,
            3 => CursorShape::Caret,
            _ => CursorShape::Line,
        }
    }
}

/// Вертикальная направляющая длины строки кода (`80 / 100 / 120` символов).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColumnRuler {
    Off,
    Col80,
    #[default]
    Col100,
    Col120,
}

impl ColumnRuler {
    pub const ALL: [ColumnRuler; 4] = [
        ColumnRuler::Off,
        ColumnRuler::Col80,
        ColumnRuler::Col100,
        ColumnRuler::Col120,
    ];

    pub fn columns(self) -> Option<usize> {
        match self {
            ColumnRuler::Off => None,
            ColumnRuler::Col80 => Some(80),
            ColumnRuler::Col100 => Some(100),
            ColumnRuler::Col120 => Some(120),
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ColumnRuler::Off => "Выключена",
            ColumnRuler::Col80 => "80 столбцов",
            ColumnRuler::Col100 => "100 стб. (Rust)",
            ColumnRuler::Col120 => "120 столбцов",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            ColumnRuler::Off => 0,
            ColumnRuler::Col80 => 1,
            ColumnRuler::Col100 => 2,
            ColumnRuler::Col120 => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => ColumnRuler::Off,
            1 => ColumnRuler::Col80,
            3 => ColumnRuler::Col120,
            _ => ColumnRuler::Col100,
        }
    }
}

/// Полная коллекция встроенных цветовых тем редактора (11 тёмных и 4 светлых палитры).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    // Тёмные темы (по умолчанию — чисто чёрная)
    PureBlack,
    HatsuneMiku,
    AutumnRose,
    MidnightAiress,
    NvidiaGreenProDark,
    RosePine,
    GruvboxMaterialDark,
    KanagawaWave,
    EverforestDark,
    VesperOled,
    SynthWave84,
    // Светлые темы
    PureWhite,
    RosePineDawn,
    GruvboxMaterialLight,
    EverforestLight,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 15] = [
        ThemePreset::PureBlack,
        ThemePreset::HatsuneMiku,
        ThemePreset::AutumnRose,
        ThemePreset::MidnightAiress,
        ThemePreset::NvidiaGreenProDark,
        ThemePreset::RosePine,
        ThemePreset::GruvboxMaterialDark,
        ThemePreset::KanagawaWave,
        ThemePreset::EverforestDark,
        ThemePreset::VesperOled,
        ThemePreset::SynthWave84,
        ThemePreset::PureWhite,
        ThemePreset::RosePineDawn,
        ThemePreset::GruvboxMaterialLight,
        ThemePreset::EverforestLight,
    ];

    pub const DARK: [ThemePreset; 11] = [
        ThemePreset::PureBlack,
        ThemePreset::HatsuneMiku,
        ThemePreset::AutumnRose,
        ThemePreset::MidnightAiress,
        ThemePreset::NvidiaGreenProDark,
        ThemePreset::RosePine,
        ThemePreset::GruvboxMaterialDark,
        ThemePreset::KanagawaWave,
        ThemePreset::EverforestDark,
        ThemePreset::VesperOled,
        ThemePreset::SynthWave84,
    ];

    pub const LIGHT: [ThemePreset; 4] = [
        ThemePreset::PureWhite,
        ThemePreset::RosePineDawn,
        ThemePreset::GruvboxMaterialLight,
        ThemePreset::EverforestLight,
    ];

    pub fn is_dark_preset(self) -> bool {
        !matches!(
            self,
            ThemePreset::PureWhite
                | ThemePreset::RosePineDawn
                | ThemePreset::GruvboxMaterialLight
                | ThemePreset::EverforestLight
        )
    }

    /// Рекомендуемый скин UI, раскрывающий характер конкретной палитры.
    pub fn recommended_skin(self) -> UiSkin {
        match self {
            ThemePreset::PureBlack | ThemePreset::PureWhite => UiSkin::BasicFlat,
            ThemePreset::HatsuneMiku
            | ThemePreset::MidnightAiress
            | ThemePreset::RosePine
            | ThemePreset::RosePineDawn => UiSkin::LiquidGlass,
            ThemePreset::AutumnRose
            | ThemePreset::GruvboxMaterialDark
            | ThemePreset::GruvboxMaterialLight
            | ThemePreset::EverforestDark
            | ThemePreset::EverforestLight => UiSkin::TactileMatte,
            ThemePreset::NvidiaGreenProDark
            | ThemePreset::KanagawaWave
            | ThemePreset::VesperOled => UiSkin::ZedSharp,
            ThemePreset::SynthWave84 => UiSkin::NeonOutlined,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ThemePreset::PureBlack => "Тёмная (По умолчанию)",
            ThemePreset::HatsuneMiku => "Hatsune Miku (Бирюза и маджента)",
            ThemePreset::AutumnRose => "Dark Autumn Rose (Осенняя роза)",
            ThemePreset::MidnightAiress => "Midnight Airess (Маджента нуар)",
            ThemePreset::NvidiaGreenProDark => "NVIDIA Green Pro Dark (#76B900)",
            ThemePreset::RosePine => "Rosé Pine (Бархатный минимализм)",
            ThemePreset::GruvboxMaterialDark => "Gruvbox Material Dark (Тёплое ретро)",
            ThemePreset::KanagawaWave => "Kanagawa Wave (Японская тушь)",
            ThemePreset::EverforestDark => "Everforest Dark (Спокойный лес)",
            ThemePreset::VesperOled => "Vesper OLED (Уголь, медь и мята)",
            ThemePreset::SynthWave84 => "SynthWave '84 (Неоновый ретровейв)",
            ThemePreset::PureWhite => "Светлая (#FFFFFF)",
            ThemePreset::RosePineDawn => "Rosé Pine Dawn (Матовая бумага)",
            ThemePreset::GruvboxMaterialLight => "Gruvbox Material Light (Тёплый пергамент)",
            ThemePreset::EverforestLight => "Everforest Light (Утренний шалфей)",
        }
    }

    pub fn from_index(idx: i32) -> Option<Self> {
        Self::ALL.get(idx as usize).copied()
    }
}

/// Базовое семейство моноширинных шрифтов кода (чистый Rust-тип без привязки к FLTK).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    /// Современный шрифт в стиле Zed (Zed Mono -> JetBrains Mono -> Cascadia Mono -> Consolas)
    #[default]
    ZedCascadia,
    /// Разработчицкий моноширинный шрифт (JetBrains Mono -> Fira Code -> Cascadia Code)
    JetBrainsFira,
    /// Классический чёткий шрифт Windows IDE (Consolas)
    Consolas,
    /// Строгий печатный моноширинный шрифт (Courier New)
    CourierClassic,
}

impl Serialize for FontFamily {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let tag = match self {
            FontFamily::ZedCascadia => "ZedCascadia",
            FontFamily::JetBrainsFira => "JetBrainsFira",
            FontFamily::Consolas => "Consolas",
            FontFamily::CourierClassic => "CourierClassic",
        };
        serializer.serialize_str(tag)
    }
}

impl<'de> Deserialize<'de> for FontFamily {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "ZedCascadia" | "Courier" => FontFamily::ZedCascadia,
            "JetBrainsFira" | "Screen" => FontFamily::JetBrainsFira,
            "Consolas" | "Helvetica" => FontFamily::Consolas,
            "CourierClassic" | "Times" => FontFamily::CourierClassic,
            _ => FontFamily::ZedCascadia,
        })
    }
}

impl FontFamily {
    pub const ALL: [FontFamily; 4] = [
        FontFamily::ZedCascadia,
        FontFamily::JetBrainsFira,
        FontFamily::Consolas,
        FontFamily::CourierClassic,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            FontFamily::ZedCascadia => "Zed - Cascadia Mono",
            FontFamily::JetBrainsFira => "JetBrains - Fira Mono",
            FontFamily::Consolas => "Consolas",
            FontFamily::CourierClassic => "Courier New",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            FontFamily::ZedCascadia => 0,
            FontFamily::JetBrainsFira => 1,
            FontFamily::Consolas => 2,
            FontFamily::CourierClassic => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => FontFamily::JetBrainsFira,
            2 => FontFamily::Consolas,
            3 => FontFamily::CourierClassic,
            _ => FontFamily::ZedCascadia,
        }
    }
}

/// Начертание шрифта для конкретной категории токенов (п. 3 ЛР №5: regular, bold, italic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontSlantWeight {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontSlantWeight {
    pub const ALL: [FontSlantWeight; 4] = [
        FontSlantWeight::Regular,
        FontSlantWeight::Bold,
        FontSlantWeight::Italic,
        FontSlantWeight::BoldItalic,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            FontSlantWeight::Regular => "Regular (Обычный)",
            FontSlantWeight::Bold => "Bold (Полужирный)",
            FontSlantWeight::Italic => "Italic (Курсив)",
            FontSlantWeight::BoldItalic => "Bold Italic (Жирный курсив)",
        }
    }

    pub fn to_index(self) -> i32 {
        match self {
            FontSlantWeight::Regular => 0,
            FontSlantWeight::Bold => 1,
            FontSlantWeight::Italic => 2,
            FontSlantWeight::BoldItalic => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => FontSlantWeight::Bold,
            2 => FontSlantWeight::Italic,
            3 => FontSlantWeight::BoldItalic,
            _ => FontSlantWeight::Regular,
        }
    }
}

/// Настройка цвета (RGB) и начертания для одной категории синтаксических токенов.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenStyleRule {
    pub rgb: (u8, u8, u8),
    pub weight: FontSlantWeight,
}

/// Авторская или адаптивно вычисленная палитра всех оболочечных элементов IDE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiChromePalette {
    pub is_dark: bool,
    /// Фон боковой/нижней панели, шапки и статусной строки
    pub panel_bg: (u8, u8, u8),
    /// Фон кнопок, списков HoldBrowser и полей ввода
    pub surface_bg: (u8, u8, u8),
    /// Фон полосы вкладок позади ярлычков
    pub tab_strip_bg: (u8, u8, u8),
    /// Фон неактивных ярлычков вкладок
    pub inactive_tab_bg: (u8, u8, u8),
    /// Цвет разделителей, тонких рамок и направляющей длины строки
    pub border_rgb: (u8, u8, u8),
    /// Основной контрастный цвет текста интерфейса
    pub text_fg: (u8, u8, u8),
    /// Приглушённый цвет текста (подписи, неактивные вкладки)
    pub muted_fg: (u8, u8, u8),
    /// Цвет фона выделения в меню, списках и тексте (контрастен к `text_fg`)
    pub accent_rgb: (u8, u8, u8),
    /// Яркий сигнатурный акцент темы (для `NeonOutlined`, `ZedSharp`, ползунков и парных скобок)
    pub neon_rgb: (u8, u8, u8),
    /// Цвет текстового курсора редактора
    pub cursor_rgb: (u8, u8, u8),
    /// Фон совпадений поиска (слот `'G'`)
    pub search_bg_rgb: (u8, u8, u8),
    /// Фон строки точки останова (слот `'H'`)
    pub breakpoint_bg_rgb: (u8, u8, u8),
    /// Мягкая подложка текущей активной строки курсора (слоты `'I'..'N'`)
    pub active_line_bg_rgb: (u8, u8, u8),
}

/// Полная конфигурация внешнего вида, стиля интерфейса и подсветки синтаксиса редактора.
/// Обратно совместима со старыми `editor_styles.json` благодаря `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorStyleConfig {
    /// Стиль отрисовки SDF-виджетов интерфейса
    #[serde(default)]
    pub ui_skin: UiSkin,
    /// Оформление кнопок управления окном в шапке
    #[serde(default)]
    pub window_controls: WindowControlsStyle,
    /// Форма текстового курсора
    #[serde(default)]
    pub cursor_shape: CursorShape,
    /// Мягкая подсветка текущей строки курсора с сохранением цветов синтаксиса
    #[serde(default = "default_true")]
    pub highlight_active_line: bool,
    /// Подсветка парных скобок `{}`, `()`, `[]` рядом с курсором
    #[serde(default = "default_true")]
    pub highlight_matching_brackets: bool,
    /// Вертикальная линейка рекомендуемой ширины строки (`Выкл / 80 / 100 / 120`)
    #[serde(default)]
    pub column_ruler: ColumnRuler,
    /// Семейство шрифта текста кода
    pub font_family: FontFamily,
    /// Размер шрифта в пунктах (10..=28)
    pub font_size: i32,
    /// Цвет фона текстового поля (RGB)
    pub background_rgb: (u8, u8, u8),
    /// Цвет фона панели нумерации строк (RGB)
    pub gutter_bg_rgb: (u8, u8, u8),
    /// Цвет цифр на панели нумерации строк (RGB)
    pub gutter_fg_rgb: (u8, u8, u8),
    /// Стили для 6 категорий токенов (Plain, Keyword, TypeOrMacro, StringLiteral, NumberLiteral, Comment)
    pub token_rules: [TokenStyleRule; 6],
}

impl Default for EditorStyleConfig {
    fn default() -> Self {
        Self::from_preset(ThemePreset::PureBlack)
    }
}

#[inline]
const fn rule(rgb: (u8, u8, u8), weight: FontSlantWeight) -> TokenStyleRule {
    TokenStyleRule { rgb, weight }
}

impl EditorStyleConfig {
    /// Создаёт конфигурацию по выбранному пресету цветовой темы.
    pub fn from_preset(preset: ThemePreset) -> Self {
        let base = |ui_skin, background_rgb, gutter_bg_rgb, gutter_fg_rgb, token_rules| Self {
            ui_skin,
            window_controls: WindowControlsStyle::MacTrafficLights,
            cursor_shape: CursorShape::Line,
            highlight_active_line: true,
            highlight_matching_brackets: true,
            column_ruler: ColumnRuler::Col100,
            font_family: FontFamily::ZedCascadia,
            font_size: 15,
            background_rgb,
            gutter_bg_rgb,
            gutter_fg_rgb,
            token_rules,
        };

        use FontSlantWeight::{Bold, Italic, Regular};

        match preset {
            ThemePreset::PureBlack => base(
                UiSkin::BasicFlat,
                (0, 0, 0),
                (8, 8, 10),
                (112, 112, 122),
                [
                    rule((242, 242, 245), Regular), // Чистый светло-серебристый текст
                    rule((255, 107, 139), Bold),    // Кораллово-розовые ключевые слова
                    rule((125, 207, 255), Bold),    // Кристально-голубые типы и макросы
                    rule((158, 206, 106), Regular), // Чистый зелёный для строк
                    rule((255, 158, 100), Regular), // Тёплый янтарный для чисел
                    rule((115, 115, 128), Italic),  // Нейтральный графит для комментариев
                ],
            ),
            ThemePreset::HatsuneMiku => base(
                UiSkin::LiquidGlass,
                (26, 31, 36),    // #1A1F24
                (23, 28, 33),    // #171C21
                (137, 160, 161), // #89A0A1
                [
                    rule((222, 232, 242), Regular), // #DEE8F2 editor.foreground
                    rule((102, 243, 211), Bold),    // #66F3D3 Miku Singing Teal
                    rule((245, 193, 255), Bold),    // #F5C1FF Rust Macro / Attribute Pink-Lilac
                    rule((188, 228, 152), Regular), // #BCE498 Glow-Stick Lime
                    rule((168, 222, 255), Regular), // #A8DEFF Ice Cyan
                    rule((141, 198, 182), Italic),  // #8DC6B6 Muted Sage-Teal
                ],
            ),
            ThemePreset::AutumnRose => base(
                UiSkin::TactileMatte,
                (15, 7, 0),      // #0F0700 Espresso Leather
                (24, 11, 2),     // #180B02
                (217, 185, 138), // #D9B98A Lace Beige
                [
                    rule((217, 176, 96), Regular),  // #D9B060 Warm Latte Variables/Code
                    rule((193, 96, 46), Bold),      // #C1602E Pumpkin Spice Storage/Keywords
                    rule((224, 178, 58), Bold),     // #E0B23A Golden Amber Types/Functions
                    rule((226, 166, 182), Regular), // #E2A6B6 Signature Autumn Rose Strings
                    rule((220, 146, 55), Regular),  // #DC9237 Spiced Honey Numbers
                    rule((148, 148, 148), Italic),  // #949494 Soft Pewter Comments
                ],
            ),
            ThemePreset::MidnightAiress => base(
                UiSkin::LiquidGlass,
                (42, 24, 40),   // #2A1828 Magenta Noir
                (34, 20, 32),   // #221420
                (106, 90, 112), // #6A5A70
                [
                    rule((245, 232, 240), Regular), // #F5E8F0 Soft Pearl Pink
                    rule((255, 176, 216), Bold),    // #FFB0D8 Blossom Pink Keywords
                    rule((232, 208, 255), Bold),    // #E8D0FF Lilac Glow Types
                    rule((255, 152, 200), Regular), // #FF98C8 Rose Magenta Strings
                    rule((232, 168, 240), Regular), // #E8A8F0 Orchid Numbers
                    rule((184, 176, 232), Italic),  // #B8B0E8 Periwinkle Comments
                ],
            ),
            ThemePreset::NvidiaGreenProDark => base(
                UiSkin::ZedSharp,
                (11, 15, 12),  // #0B0F0C Deep Carbon-Green
                (8, 12, 8),    // #080C08
                (92, 114, 84), // Tuned readable green-slate line numbers
                [
                    rule((231, 242, 226), Regular), // #E7F2E2 Crisp Pale Sage
                    rule((118, 185, 0), Bold),      // #76B900 Official NVIDIA Green
                    rule((118, 214, 255), Bold),    // #76D6FF CUDA Ice Cyan
                    rule((166, 226, 46), Regular),  // #A6E22E Electric Lime
                    rule((255, 209, 102), Regular), // #FFD166 Warm Gold
                    rule((111, 128, 106), Italic),  // #6F806A Muted Moss Comments
                ],
            ),
            ThemePreset::RosePine => base(
                UiSkin::LiquidGlass,
                (25, 23, 36),
                (31, 29, 46),
                (110, 106, 134),
                [
                    rule((224, 222, 244), Regular), // Text
                    rule((196, 167, 231), Bold),    // Iris
                    rule((156, 207, 216), Bold),    // Foam
                    rule((246, 193, 119), Regular), // Gold
                    rule((235, 188, 186), Regular), // Rose
                    rule((144, 140, 170), Italic),  // Subtle
                ],
            ),
            ThemePreset::GruvboxMaterialDark => {
                let mut cfg = base(
                    UiSkin::TactileMatte,
                    (40, 40, 40),
                    (50, 48, 47),
                    (124, 111, 100),
                    [
                        rule((212, 190, 152), Regular), // fg0
                        rule((234, 105, 98), Bold),     // red
                        rule((216, 166, 87), Bold),     // yellow
                        rule((169, 182, 101), Regular), // green
                        rule((211, 134, 155), Regular), // purple
                        rule((146, 131, 116), Italic),  // grey1
                    ],
                );
                cfg.font_family = FontFamily::JetBrainsFira;
                cfg
            }
            ThemePreset::KanagawaWave => base(
                UiSkin::ZedSharp,
                (31, 31, 40),
                (42, 42, 55),
                (84, 84, 109),
                [
                    rule((220, 215, 186), Regular), // fujiWhite
                    rule((149, 127, 184), Bold),    // oniViolet
                    rule((126, 156, 216), Bold),    // crystalBlue
                    rule((152, 187, 108), Regular), // springGreen
                    rule((255, 160, 102), Regular), // surimiOrange
                    rule((114, 113, 105), Italic),  // fujiGray
                ],
            ),
            ThemePreset::EverforestDark => base(
                UiSkin::TactileMatte,
                (45, 53, 59),
                (52, 63, 68),
                (122, 132, 120),
                [
                    rule((211, 198, 170), Regular), // fg
                    rule((230, 126, 128), Bold),    // red
                    rule((127, 187, 179), Bold),    // aqua
                    rule((167, 192, 128), Regular), // green
                    rule((214, 153, 182), Regular), // purple
                    rule((133, 146, 137), Italic),  // grey1
                ],
            ),
            ThemePreset::VesperOled => base(
                UiSkin::ZedSharp,
                (16, 16, 16),
                (22, 22, 22),
                (82, 82, 91),
                [
                    rule((234, 234, 234), Regular), // Foreground
                    rule((161, 161, 170), Bold),    // Muted Silver
                    rule((255, 199, 153), Bold),    // Warm Copper
                    rule((153, 255, 228), Regular), // Peppermint Mint
                    rule((251, 146, 60), Regular),  // Amber Accent
                    rule((107, 114, 128), Italic),  // Dim Slate
                ],
            ),
            ThemePreset::SynthWave84 => base(
                UiSkin::NeonOutlined,
                (38, 35, 53),
                (30, 27, 43),
                (109, 103, 142),
                [
                    rule((244, 238, 228), Regular), // Laser White
                    rule((255, 126, 219), Bold),    // Hot Magenta
                    rule((54, 249, 246), Bold),     // Electric Cyan
                    rule((255, 139, 57), Regular),  // Sunset Coral
                    rule((254, 222, 93), Regular),  // Laser Yellow
                    rule((132, 139, 189), Italic),  // Twilight Purple
                ],
            ),
            ThemePreset::PureWhite => base(
                UiSkin::BasicFlat,
                (255, 255, 255),
                (247, 247, 248),
                (132, 132, 142),
                [
                    rule((24, 24, 27), Regular),   // Чистый чёрно-графитовый текст
                    rule((180, 35, 122), Bold),    // Контрастный сливово-малиновый
                    rule((3, 105, 161), Bold),     // Океанический синий для типов
                    rule((21, 128, 61), Regular),  // Изумрудный зелёный для строк
                    rule((194, 65, 12), Regular),  // Насыщенный янтарный для чисел
                    rule((113, 113, 122), Italic), // Спокойный цинковый для комментариев
                ],
            ),
            ThemePreset::RosePineDawn => base(
                UiSkin::LiquidGlass,
                (250, 244, 237),
                (242, 233, 225),
                (152, 147, 165),
                [
                    rule((87, 82, 121), Regular),  // Text
                    rule((40, 105, 131), Bold),    // Pine
                    rule((144, 122, 169), Bold),   // Iris
                    rule((234, 157, 52), Regular), // Gold
                    rule((180, 99, 122), Regular), // Love
                    rule((121, 117, 147), Italic), // Subtle
                ],
            ),
            ThemePreset::GruvboxMaterialLight => {
                let mut cfg = base(
                    UiSkin::TactileMatte,
                    (242, 229, 188),
                    (235, 219, 178),
                    (146, 131, 116),
                    [
                        rule((101, 71, 53), Regular),  // fg0
                        rule((193, 74, 74), Bold),     // red
                        rule((180, 113, 9), Bold),     // yellow
                        rule((108, 120, 46), Regular), // green
                        rule((148, 94, 128), Regular), // purple
                        rule((146, 131, 116), Italic), // grey1
                    ],
                );
                cfg.font_family = FontFamily::JetBrainsFira;
                cfg
            }
            ThemePreset::EverforestLight => base(
                UiSkin::TactileMatte,
                (253, 246, 227),
                (244, 240, 217),
                (147, 159, 145),
                [
                    rule((92, 106, 114), Regular),  // fg
                    rule((248, 85, 82), Bold),      // red
                    rule((53, 167, 124), Bold),     // aqua
                    rule((141, 161, 1), Regular),   // green
                    rule((223, 105, 186), Regular), // purple
                    rule((147, 159, 145), Italic),  // grey1
                ],
            ),
        }
    }

    /// Короткие алиасы светлой и тёмной палитр для совместимости и тестов.
    pub fn light_preset() -> Self {
        Self::from_preset(ThemePreset::PureWhite)
    }

    pub fn dark_preset() -> Self {
        Self::from_preset(ThemePreset::PureBlack)
    }

    /// Определяет, является ли текущий фон редактора тёмным.
    pub fn is_dark(&self) -> bool {
        let (r, g, b) = self.background_rgb;
        (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000 < 135
    }

    /// Если текущие цвета совпадают с одним из готовых пресетов — возвращает его.
    pub fn matching_preset(&self) -> Option<ThemePreset> {
        for &preset in &ThemePreset::ALL {
            let sample = Self::from_preset(preset);
            if sample.background_rgb == self.background_rgb
                && sample.token_rules == self.token_rules
            {
                return Some(preset);
            }
        }
        None
    }

    /// Если текущие цвета совпадают с одним из готовых пресетов — возвращает его индекс.
    pub fn matching_preset_index(&self) -> Option<i32> {
        self.matching_preset().and_then(|found| {
            ThemePreset::ALL
                .iter()
                .position(|&p| p == found)
                .map(|i| i as i32)
        })
    }

    /// Вычисляет авторскую (для встроенных пресетов) или гармоничную адаптивную палитру оболочки IDE.
    pub fn chrome_palette(&self) -> UiChromePalette {
        if let Some(preset) = self.matching_preset() {
            return curated_chrome_for_preset(preset);
        }

        let (r, g, b) = self.background_rgb;
        let is_dark = self.is_dark();
        let plain_fg = self.rule(TokenCategory::Plain).rgb;
        let kw_rgb = self.rule(TokenCategory::Keyword).rgb;
        let ty_rgb = self.rule(TokenCategory::TypeOrMacro).rgb;
        let is_warm = r >= b;

        if is_dark {
            let (dr, dg, db) = if is_warm { (11, 10, 9) } else { (10, 12, 18) };
            let panel_bg = (
                r.saturating_add(dr),
                g.saturating_add(dg),
                b.saturating_add(db),
            );
            let surface_bg = (
                r.saturating_add(dr * 2 + 2),
                g.saturating_add(dg * 2 + 2),
                b.saturating_add(db * 2 + 2),
            );
            let tab_strip_bg = (
                r.saturating_sub(5).max(8),
                g.saturating_sub(5).max(8),
                b.saturating_sub(5).max(8),
            );
            let inactive_tab_bg = (
                r.saturating_add(dr + 4),
                g.saturating_add(dg + 4),
                b.saturating_add(db + 5),
            );
            let border_rgb = (
                panel_bg.0.saturating_add(34),
                panel_bg.1.saturating_add(36),
                panel_bg.2.saturating_add(if is_warm { 34 } else { 48 }),
            );
            let text_fg = plain_fg;
            let muted_fg = (
                ((plain_fg.0 as u16 * 2 + r as u16) / 3) as u8,
                ((plain_fg.1 as u16 * 2 + g as u16) / 3) as u8,
                ((plain_fg.2 as u16 * 2 + b as u16) / 3) as u8,
            );
            let accent_rgb = (
                ((ty_rgb.0 as u16 + r as u16 * 2) / 3).min(255) as u8,
                ((ty_rgb.1 as u16 + g as u16 * 2) / 3).min(255) as u8,
                ((ty_rgb.2 as u16 + b as u16 * 2) / 3).min(255) as u8,
            );
            let active_line_bg_rgb = (
                r.saturating_add(if is_warm { 10 } else { 8 }),
                g.saturating_add(if is_warm { 9 } else { 10 }),
                b.saturating_add(if is_warm { 8 } else { 14 }),
            );
            UiChromePalette {
                is_dark: true,
                panel_bg,
                surface_bg,
                tab_strip_bg,
                inactive_tab_bg,
                border_rgb,
                text_fg,
                muted_fg,
                accent_rgb,
                neon_rgb: kw_rgb,
                cursor_rgb: ty_rgb,
                search_bg_rgb: (103, 82, 22),
                breakpoint_bg_rgb: (92, 35, 48),
                active_line_bg_rgb,
            }
        } else {
            let (sr, sg, sb) = if is_warm { (12, 11, 10) } else { (14, 10, 5) };
            let panel_bg = (
                r.saturating_sub(sr),
                g.saturating_sub(sg),
                b.saturating_sub(sb),
            );
            let surface_bg = (
                r.saturating_sub(sr / 2),
                g.saturating_sub(sg / 2),
                b.saturating_sub(sb / 2),
            );
            let tab_strip_bg = (
                r.saturating_sub(sr * 2),
                g.saturating_sub(sg * 2),
                b.saturating_sub(sb * 2),
            );
            let inactive_tab_bg = (
                r.saturating_sub(sr + 5),
                g.saturating_sub(sg + 4),
                b.saturating_sub(sb + 3),
            );
            let border_rgb = (
                panel_bg.0.saturating_sub(26),
                panel_bg.1.saturating_sub(24),
                panel_bg.2.saturating_sub(20),
            );
            let accent_rgb = (
                ((ty_rgb.0 as u16 + r as u16 * 3) / 4) as u8,
                ((ty_rgb.1 as u16 + g as u16 * 3) / 4) as u8,
                ((ty_rgb.2 as u16 + b as u16 * 3) / 4) as u8,
            );
            let active_line_bg_rgb = (
                r.saturating_sub(9),
                g.saturating_sub(8),
                b.saturating_sub(6),
            );
            UiChromePalette {
                is_dark: false,
                panel_bg,
                surface_bg,
                tab_strip_bg,
                inactive_tab_bg,
                border_rgb,
                text_fg: plain_fg,
                muted_fg: self.gutter_fg_rgb,
                accent_rgb,
                neon_rgb: kw_rgb,
                cursor_rgb: ty_rgb,
                search_bg_rgb: (255, 224, 112),
                breakpoint_bg_rgb: (255, 220, 224),
                active_line_bg_rgb,
            }
        }
    }

    /// Возвращает правило стиля для конкретной категории токена.
    pub fn rule(&self, category: TokenCategory) -> TokenStyleRule {
        self.token_rules[category as usize]
    }

    /// Изменяет правило стиля для конкретной категории токена.
    pub fn set_rule(&mut self, category: TokenCategory, rule: TokenStyleRule) {
        self.token_rules[category as usize] = rule;
    }

    /// Универсальный импорт цветовой темы из JSON-строки.
    /// Поддерживает:
    /// 1) собственный формат `editor_styles.json`;
    /// 2) схемы Windows Terminal / iTerm (`windowsterminalthemes.dev`);
    /// 3) темы VS Code / Zed (`colors` + `tokenColors` или `style` + `syntax`).
    pub fn from_imported_json(&self, raw: &str) -> Result<(Self, Option<String>), String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("JSON-данные пусты".to_string());
        }

        if let Ok(native) = serde_json::from_str::<EditorStyleConfig>(trimmed) {
            return Ok((native, None));
        }

        let val: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("Некорректный формат JSON темы: {}", e))?;
        let obj = val
            .as_object()
            .ok_or_else(|| "Ожидался JSON-объект цветовой схемы".to_string())?;

        let theme_name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        // 1. Схема Windows Terminal (`windowsterminalthemes.dev`)
        if let (Some(bg_hex), Some(fg_hex)) = (
            obj.get("background").and_then(Value::as_str),
            obj.get("foreground").and_then(Value::as_str),
        ) {
            let bg = parse_hex_rgb(bg_hex)
                .ok_or_else(|| format!("Некорректный HEX-цвет background: {}", bg_hex))?;
            let fg = parse_hex_rgb(fg_hex)
                .ok_or_else(|| format!("Некорректный HEX-цвет foreground: {}", fg_hex))?;

            let pick = |keys: &[&str], fallback: (u8, u8, u8)| -> (u8, u8, u8) {
                for &k in keys {
                    if let Some(rgb) = obj.get(k).and_then(Value::as_str).and_then(parse_hex_rgb) {
                        return rgb;
                    }
                }
                fallback
            };

            let mut imported = self.clone();
            imported.background_rgb = bg;
            let (gutter_bg, gutter_fg) = derive_gutter_from_bg_fg(bg, fg);
            imported.gutter_bg_rgb = gutter_bg;
            imported.gutter_fg_rgb = gutter_fg;

            let kw = pick(
                &["purple", "magenta", "brightPurple", "blue"],
                (198, 120, 221),
            );
            let ty = pick(
                &["cyan", "brightCyan", "brightBlue", "blue"],
                (86, 182, 194),
            );
            let st = pick(&["green", "brightGreen"], (152, 195, 121));
            let nu = pick(
                &["yellow", "brightYellow", "red", "brightRed"],
                (229, 192, 123),
            );
            let cm = pick(&["brightBlack", "selectionBackground"], gutter_fg);

            imported.token_rules = [
                rule(fg, FontSlantWeight::Regular),
                rule(kw, FontSlantWeight::Bold),
                rule(ty, FontSlantWeight::Bold),
                rule(st, FontSlantWeight::Regular),
                rule(nu, FontSlantWeight::Regular),
                rule(cm, FontSlantWeight::Italic),
            ];
            return Ok((imported, theme_name));
        }

        // 2. Схема VS Code (`colors` + `tokenColors`) или Zed (`style` / `themes[0].style`)
        let style_obj = obj
            .get("colors")
            .and_then(Value::as_object)
            .or_else(|| obj.get("style").and_then(Value::as_object))
            .or_else(|| {
                obj.get("themes")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|t| t.get("style"))
                    .and_then(Value::as_object)
            });

        if let Some(colors) = style_obj {
            let bg = colors
                .get("editor.background")
                .or_else(|| colors.get("background"))
                .and_then(Value::as_str)
                .and_then(parse_hex_rgb)
                .ok_or_else(|| "В теме не найдено поле editor.background".to_string())?;
            let fg = colors
                .get("editor.foreground")
                .or_else(|| colors.get("foreground"))
                .or_else(|| colors.get("text"))
                .and_then(Value::as_str)
                .and_then(parse_hex_rgb)
                .unwrap_or_else(|| {
                    if is_rgb_dark(bg) {
                        (226, 232, 240)
                    } else {
                        (30, 41, 59)
                    }
                });

            let (def_gbg, def_gfg) = derive_gutter_from_bg_fg(bg, fg);
            let gutter_bg = colors
                .get("editorGutter.background")
                .or_else(|| colors.get("editor.gutter.background"))
                .and_then(Value::as_str)
                .and_then(parse_hex_rgb)
                .unwrap_or(def_gbg);
            let gutter_fg = colors
                .get("editorLineNumber.foreground")
                .or_else(|| colors.get("editor.line_number"))
                .and_then(Value::as_str)
                .and_then(parse_hex_rgb)
                .unwrap_or(def_gfg);

            let mut kw = self.rule(TokenCategory::Keyword).rgb;
            let mut ty = self.rule(TokenCategory::TypeOrMacro).rgb;
            let mut st = self.rule(TokenCategory::StringLiteral).rgb;
            let mut nu = self.rule(TokenCategory::NumberLiteral).rgb;
            let mut cm = gutter_fg;

            // Zed syntax map (`style.syntax`)
            if let Some(syntax) = colors.get("syntax").and_then(Value::as_object) {
                let zed_col = |key: &str| -> Option<(u8, u8, u8)> {
                    syntax
                        .get(key)?
                        .get("color")?
                        .as_str()
                        .and_then(parse_hex_rgb)
                };
                if let Some(c) = zed_col("keyword") {
                    kw = c;
                }
                if let Some(c) = zed_col("type").or_else(|| zed_col("function")) {
                    ty = c;
                }
                if let Some(c) = zed_col("string") {
                    st = c;
                }
                if let Some(c) = zed_col("number").or_else(|| zed_col("constant")) {
                    nu = c;
                }
                if let Some(c) = zed_col("comment") {
                    cm = c;
                }
            }

            // VS Code `tokenColors`
            if let Some(tokens) = obj.get("tokenColors").and_then(Value::as_array) {
                for entry in tokens {
                    let Some(hex) = entry
                        .get("settings")
                        .and_then(|s| s.get("foreground"))
                        .and_then(Value::as_str)
                        .and_then(parse_hex_rgb)
                    else {
                        continue;
                    };
                    let scopes = match entry.get("scope") {
                        Some(Value::String(s)) => s.to_ascii_lowercase(),
                        Some(Value::Array(arr)) => arr
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(",")
                            .to_ascii_lowercase(),
                        _ => continue,
                    };
                    if scopes.contains("keyword") || scopes.contains("storage") {
                        kw = hex;
                    } else if scopes.contains("entity.name.type")
                        || scopes.contains("support.type")
                        || scopes.contains("entity.name.function")
                    {
                        ty = hex;
                    } else if scopes.contains("string") {
                        st = hex;
                    } else if scopes.contains("constant.numeric") {
                        nu = hex;
                    } else if scopes.contains("comment") {
                        cm = hex;
                    }
                }
            }

            let mut imported = self.clone();
            imported.background_rgb = bg;
            imported.gutter_bg_rgb = gutter_bg;
            imported.gutter_fg_rgb = gutter_fg;
            imported.token_rules = [
                rule(fg, FontSlantWeight::Regular),
                rule(kw, FontSlantWeight::Bold),
                rule(ty, FontSlantWeight::Bold),
                rule(st, FontSlantWeight::Regular),
                rule(nu, FontSlantWeight::Regular),
                rule(cm, FontSlantWeight::Italic),
            ];
            return Ok((imported, theme_name));
        }

        Err(
            "Не удалось распознать схему JSON (поддерживаются editor_styles.json, Windows Terminal и VS Code / Zed)"
                .to_string(),
        )
    }

    /// Сохраняет конфигурацию стилей в JSON-файл на диске.
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Ошибка сериализации настроек стилей: {}", e))?;
        fs::write(path.as_ref(), json).map_err(|e| {
            format!(
                "Не удалось записать файл конфигурации «{}»:\n{}",
                path.as_ref().display(),
                e
            )
        })
    }

    /// Считывает конфигурацию стилей из JSON-файла (при отсутствии файла возвращает стандартную).
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        let path_ref = path.as_ref();
        if !path_ref.exists() {
            return Self::default();
        }
        match fs::read_to_string(path_ref) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }
}

fn is_rgb_dark(rgb: (u8, u8, u8)) -> bool {
    (rgb.0 as u32 * 299 + rgb.1 as u32 * 587 + rgb.2 as u32 * 114) / 1000 < 135
}

fn derive_gutter_from_bg_fg(bg: (u8, u8, u8), fg: (u8, u8, u8)) -> ((u8, u8, u8), (u8, u8, u8)) {
    let gutter_bg = if is_rgb_dark(bg) {
        (
            bg.0.saturating_add(9),
            bg.1.saturating_add(10),
            bg.2.saturating_add(12),
        )
    } else {
        (
            bg.0.saturating_sub(12),
            bg.1.saturating_sub(10),
            bg.2.saturating_sub(8),
        )
    };
    let gutter_fg = (
        ((bg.0 as u16 * 3 + fg.0 as u16 * 2) / 5) as u8,
        ((bg.1 as u16 * 3 + fg.1 as u16 * 2) / 5) as u8,
        ((bg.2 as u16 * 3 + fg.2 as u16 * 2) / 5) as u8,
    );
    (gutter_bg, gutter_fg)
}

fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let hex = raw.trim().trim_start_matches('#');
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 | 8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b))
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b))
        }
        _ => None,
    }
}

/// Ручная авторская калибровка оболочки IDE под каждую из 15 встроенных палитр.
fn curated_chrome_for_preset(preset: ThemePreset) -> UiChromePalette {
    match preset {
        ThemePreset::PureBlack => UiChromePalette {
            is_dark: true,
            panel_bg: (10, 10, 12),   // #0A0A0C
            surface_bg: (20, 20, 24), // #141418
            tab_strip_bg: (4, 4, 5),  // #040405
            inactive_tab_bg: (12, 12, 14),
            border_rgb: (38, 38, 44), // #26262C
            text_fg: (244, 244, 246),
            muted_fg: (148, 148, 158),
            accent_rgb: (46, 46, 56),
            neon_rgb: (228, 228, 236),
            cursor_rgb: (255, 255, 255),
            search_bg_rgb: (92, 72, 18),
            breakpoint_bg_rgb: (88, 24, 34),
            active_line_bg_rgb: (15, 15, 18),
        },
        ThemePreset::HatsuneMiku => UiChromePalette {
            is_dark: true,
            panel_bg: (35, 40, 45),     // #23282D sideBar / titleBar
            surface_bg: (44, 52, 58),   // Elevated teal-slate pill
            tab_strip_bg: (21, 25, 30), // Deep concert-hall dark
            inactive_tab_bg: (35, 40, 45),
            border_rgb: (45, 92, 90),    // Miku #39C5BB subtle border
            text_fg: (222, 232, 242),    // #DEE8F2
            muted_fg: (137, 160, 161),   // #89A0A1
            accent_rgb: (0, 110, 115),   // #006E73 button.background
            neon_rgb: (57, 197, 187),    // #39C5BB Canonical Miku Teal
            cursor_rgb: (255, 140, 217), // #FF8CD9 Headphone Magenta
            search_bg_rgb: (78, 70, 38),
            breakpoint_bg_rgb: (90, 34, 60),
            active_line_bg_rgb: (33, 42, 50),
        },
        ThemePreset::AutumnRose => UiChromePalette {
            is_dark: true,
            panel_bg: (24, 11, 2),      // #180B02 titleBar.activeBackground
            surface_bg: (43, 22, 8),    // #2B1608 warm leather
            tab_strip_bg: (51, 27, 11), // #331B0B
            inactive_tab_bg: (38, 20, 8),
            border_rgb: (110, 79, 8),    // #6E4F08 sideBar.border
            text_fg: (255, 242, 207),    // #FFF2CF White Lace
            muted_fg: (217, 185, 138),   // #D9B98A Beige
            accent_rgb: (92, 50, 59),    // Warm dusty rose highlight
            neon_rgb: (226, 166, 182),   // #E2A6B6 Autumn Rose
            cursor_rgb: (226, 166, 182), // #E2A6B6 editorCursor.foreground
            search_bg_rgb: (96, 60, 44),
            breakpoint_bg_rgb: (92, 30, 36),
            active_line_bg_rgb: (34, 18, 8),
        },
        ThemePreset::MidnightAiress => UiChromePalette {
            is_dark: true,
            panel_bg: (34, 20, 32),     // #221420 sideBar.background
            surface_bg: (52, 24, 40),   // #341828 titleBar / statusBar
            tab_strip_bg: (30, 20, 28), // #1E141C tabsBackground
            inactive_tab_bg: (30, 20, 28),
            border_rgb: (74, 46, 72), // #4A2E48
            text_fg: (255, 200, 232), // #FFC8E8
            muted_fg: (184, 152, 180),
            accent_rgb: (122, 46, 90),   // Magenta noir selection
            neon_rgb: (255, 112, 184),   // #FF70B8 tab.activeBorderTop
            cursor_rgb: (255, 120, 208), // #FF78D0 editorCursor.foreground
            search_bg_rgb: (98, 42, 92),
            breakpoint_bg_rgb: (96, 28, 52),
            active_line_bg_rgb: (54, 30, 50),
        },
        ThemePreset::NvidiaGreenProDark => UiChromePalette {
            is_dark: true,
            panel_bg: (14, 20, 14),   // #0E140E sideBar / panel
            surface_bg: (22, 34, 20), // Elevated dark green-carbon
            tab_strip_bg: (8, 12, 8), // #080C08 titleBar
            inactive_tab_bg: (16, 24, 16),
            border_rgb: (38, 59, 29), // #263B1D
            text_fg: (231, 242, 226), // #E7F2E2
            muted_fg: (142, 163, 136),
            accent_rgb: (47, 79, 0),    // Deep GeForce green selection
            neon_rgb: (118, 185, 0),    // #76B900 Official NVIDIA Green
            cursor_rgb: (184, 255, 92), // #B8FF5C Electric Lime
            search_bg_rgb: (56, 82, 12),
            breakpoint_bg_rgb: (84, 28, 34),
            active_line_bg_rgb: (17, 26, 15),
        },
        ThemePreset::RosePine => UiChromePalette {
            is_dark: true,
            panel_bg: (31, 29, 46),     // Surface #1f1d2e
            surface_bg: (38, 35, 58),   // Overlay #26233a
            tab_strip_bg: (20, 18, 30), // Deep pine
            inactive_tab_bg: (31, 29, 46),
            border_rgb: (64, 61, 82),    // Highlight Med #403d52
            text_fg: (224, 222, 244),    // Text #e0def4
            muted_fg: (144, 140, 170),   // Subtle #908caa
            accent_rgb: (68, 62, 96),    // Highlight High
            neon_rgb: (235, 188, 186),   // Rose #ebbcba
            cursor_rgb: (246, 193, 119), // Gold #f6c177
            search_bg_rgb: (92, 68, 42),
            breakpoint_bg_rgb: (96, 38, 56),
            active_line_bg_rgb: (34, 31, 50),
        },
        ThemePreset::GruvboxMaterialDark => UiChromePalette {
            is_dark: true,
            panel_bg: (50, 48, 47),     // bg1 #32302f
            surface_bg: (69, 64, 61),   // bg3 #45403d
            tab_strip_bg: (29, 32, 33), // bg_dim #1d2021
            inactive_tab_bg: (44, 42, 41),
            border_rgb: (90, 82, 76),   // bg5 #5a524c
            text_fg: (212, 190, 152),   // fg0 #d4be98
            muted_fg: (168, 153, 132),  // grey2 #a89984
            accent_rgb: (92, 74, 56),   // Warm walnut selection
            neon_rgb: (216, 166, 87),   // Warm gold #d8a657
            cursor_rgb: (231, 138, 78), // Orange #e78a4e
            search_bg_rgb: (104, 78, 28),
            breakpoint_bg_rgb: (94, 42, 38),
            active_line_bg_rgb: (50, 48, 47),
        },
        ThemePreset::KanagawaWave => UiChromePalette {
            is_dark: true,
            panel_bg: (22, 22, 29),   // sumiInk0 #16161d
            surface_bg: (42, 42, 55), // sumiInk2 #2a2a37
            tab_strip_bg: (18, 18, 24),
            inactive_tab_bg: (26, 26, 34),
            border_rgb: (54, 54, 70), // sumiInk3 #363646
            text_fg: (220, 215, 186), // fujiWhite #dcd7ba
            muted_fg: (146, 143, 126),
            accent_rgb: (45, 79, 103),   // waveBlue2 #2d4f67
            neon_rgb: (126, 156, 216),   // crystalBlue #7e9cd8
            cursor_rgb: (230, 195, 132), // carpYellow #e6c384
            search_bg_rgb: (73, 68, 60),
            breakpoint_bg_rgb: (88, 38, 46),
            active_line_bg_rgb: (42, 42, 55),
        },
        ThemePreset::EverforestDark => UiChromePalette {
            is_dark: true,
            panel_bg: (35, 42, 46),   // bg_dim #232a2e
            surface_bg: (58, 69, 74), // bg2 #3a454a
            tab_strip_bg: (30, 36, 40),
            inactive_tab_bg: (39, 47, 52),
            border_rgb: (71, 82, 88),    // bg4 #475258
            text_fg: (211, 198, 170),    // fg #d3c6aa
            muted_fg: (157, 169, 160),   // grey2 #9da9a0
            accent_rgb: (66, 84, 75),    //bg_green/visual
            neon_rgb: (167, 192, 128),   // green #a7c080
            cursor_rgb: (219, 188, 127), // yellow #dbbc7f
            search_bg_rgb: (84, 74, 42),
            breakpoint_bg_rgb: (84, 48, 52),
            active_line_bg_rgb: (52, 63, 68),
        },
        ThemePreset::VesperOled => UiChromePalette {
            is_dark: true,
            panel_bg: (18, 18, 18),     // Pure neutral carbon #121212
            surface_bg: (28, 28, 30),   // #1c1c1e
            tab_strip_bg: (10, 10, 10), // True OLED #0a0a0a
            inactive_tab_bg: (20, 20, 22),
            border_rgb: (46, 46, 50), // #2e2e32
            text_fg: (234, 234, 234), // #eaeaea
            muted_fg: (142, 142, 150),
            accent_rgb: (62, 50, 40),    // Subtle copper-tinted charcoal
            neon_rgb: (255, 199, 153),   // Warm Copper #ffc799
            cursor_rgb: (255, 199, 153), // Warm Copper #ffc799
            search_bg_rgb: (88, 62, 32),
            breakpoint_bg_rgb: (84, 30, 36),
            active_line_bg_rgb: (25, 25, 27),
        },
        ThemePreset::SynthWave84 => UiChromePalette {
            is_dark: true,
            panel_bg: (30, 27, 43),     // Night Horizon #1e1b2b
            surface_bg: (52, 43, 79),   // Deep neon violet
            tab_strip_bg: (23, 21, 34), // #171522
            inactive_tab_bg: (34, 30, 50),
            border_rgb: (114, 76, 157),
            text_fg: (244, 238, 228), // Laser White
            muted_fg: (166, 158, 208),
            accent_rgb: (92, 45, 128),  // Ultraviolet selection
            neon_rgb: (255, 126, 219),  // Hot Magenta #ff7edb
            cursor_rgb: (54, 249, 246), // Electric Cyan #36f9f6
            search_bg_rgb: (106, 44, 112),
            breakpoint_bg_rgb: (112, 32, 74),
            active_line_bg_rgb: (49, 43, 71),
        },
        ThemePreset::PureWhite => UiChromePalette {
            is_dark: false,
            panel_bg: (246, 246, 247),   // #F6F6F7
            surface_bg: (255, 255, 255), // #FFFFFF
            tab_strip_bg: (236, 236, 239),
            inactive_tab_bg: (242, 242, 245),
            border_rgb: (212, 212, 218), // #D4D4DA
            text_fg: (24, 24, 27),
            muted_fg: (100, 100, 110),
            accent_rgb: (224, 224, 232),
            neon_rgb: (39, 39, 42),
            cursor_rgb: (24, 24, 27),
            search_bg_rgb: (254, 240, 138),
            breakpoint_bg_rgb: (254, 205, 211),
            active_line_bg_rgb: (246, 246, 249),
        },
        ThemePreset::RosePineDawn => UiChromePalette {
            is_dark: false,
            panel_bg: (242, 233, 225),   // Overlay #f2e9e1
            surface_bg: (255, 250, 243), // Surface #fffaf3
            tab_strip_bg: (234, 223, 214),
            inactive_tab_bg: (240, 230, 222),
            border_rgb: (214, 202, 196),
            text_fg: (87, 82, 121),      // Text #575279
            muted_fg: (121, 117, 147),   // Subtle #797593
            accent_rgb: (223, 212, 224), // Highlight High
            neon_rgb: (144, 122, 169),   // Iris #907aa9
            cursor_rgb: (180, 99, 122),  // Love #b4637a
            search_bg_rgb: (249, 219, 162),
            breakpoint_bg_rgb: (246, 210, 216),
            active_line_bg_rgb: (244, 236, 228),
        },
        ThemePreset::GruvboxMaterialLight => UiChromePalette {
            is_dark: false,
            panel_bg: (235, 219, 178), // bg1 #ebdbb2
            surface_bg: (249, 240, 208),
            tab_strip_bg: (222, 204, 160),
            inactive_tab_bg: (230, 213, 170),
            border_rgb: (198, 180, 138),
            text_fg: (101, 71, 53), // fg0 #654735
            muted_fg: (124, 111, 100),
            accent_rgb: (218, 196, 146),
            neon_rgb: (180, 113, 9),
            cursor_rgb: (193, 74, 74),
            search_bg_rgb: (244, 208, 116),
            breakpoint_bg_rgb: (242, 194, 184),
            active_line_bg_rgb: (235, 219, 178),
        },
        ThemePreset::EverforestLight => UiChromePalette {
            is_dark: false,
            panel_bg: (244, 240, 217), // bg1 #f4f0d9
            surface_bg: (250, 247, 232),
            tab_strip_bg: (233, 228, 202),
            inactive_tab_bg: (239, 235, 210),
            border_rgb: (208, 205, 182),
            text_fg: (92, 106, 114), // fg #5c6a72
            muted_fg: (130, 145, 129),
            accent_rgb: (216, 228, 198),
            neon_rgb: (53, 167, 124),
            cursor_rgb: (248, 85, 82),
            search_bg_rgb: (246, 224, 144),
            breakpoint_bg_rgb: (248, 212, 210),
            active_line_bg_rgb: (244, 240, 217),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_config_serializes_and_deserializes_cleanly() {
        assert_eq!(
            EditorStyleConfig::default().matching_preset(),
            Some(ThemePreset::PureBlack)
        );
        let temp_path = std::env::temp_dir().join("ideeditor_style_test.json");
        let mut cfg = EditorStyleConfig::from_preset(ThemePreset::HatsuneMiku);
        cfg.ui_skin = UiSkin::LiquidGlass;
        cfg.window_controls = WindowControlsStyle::MonochromeDots;
        cfg.cursor_shape = CursorShape::Block;
        cfg.column_ruler = ColumnRuler::Col80;
        cfg.font_size = 18;
        cfg.set_rule(
            TokenCategory::Keyword,
            TokenStyleRule {
                rgb: (255, 80, 120),
                weight: FontSlantWeight::BoldItalic,
            },
        );

        cfg.save_to_file(&temp_path)
            .expect("Конфиг должен сохраниться");
        let loaded = EditorStyleConfig::load_or_default(&temp_path);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn all_presets_produce_consistent_dark_or_light_chrome_and_match_index() {
        for (idx, preset) in ThemePreset::ALL.iter().copied().enumerate() {
            let cfg = EditorStyleConfig::from_preset(preset);
            let chrome = cfg.chrome_palette();
            assert_eq!(chrome.is_dark, cfg.is_dark());
            assert_eq!(chrome.is_dark, preset.is_dark_preset());
            assert_eq!(cfg.matching_preset_index(), Some(idx as i32));
        }
    }

    #[test]
    fn legacy_ui_skin_and_legacy_json_deserialize_gracefully() {
        let flat: UiSkin = serde_json::from_str("\"FlatMinimal\"").unwrap();
        let legacy: UiSkin = serde_json::from_str("\"GleamGlossy\"").unwrap();
        let neon: UiSkin = serde_json::from_str("\"NeonOutlined\"").unwrap();
        assert_eq!(flat, UiSkin::BasicFlat);
        assert_eq!(legacy, UiSkin::LiquidGlass);
        assert_eq!(neon, UiSkin::NeonOutlined);

        let old_json = r##"{
            "ui_skin": "LiquidGlass",
            "font_family": "ZedCascadia",
            "font_size": 15,
            "background_rgb": [25, 23, 36],
            "gutter_bg_rgb": [31, 29, 46],
            "gutter_fg_rgb": [110, 106, 134],
            "token_rules": [
                {"rgb": [224, 222, 244], "weight": "Regular"},
                {"rgb": [196, 167, 231], "weight": "Bold"},
                {"rgb": [156, 207, 216], "weight": "Bold"},
                {"rgb": [246, 193, 119], "weight": "Regular"},
                {"rgb": [235, 188, 186], "weight": "Regular"},
                {"rgb": [144, 140, 170], "weight": "Italic"}
            ]
        }"##;
        let parsed: EditorStyleConfig = serde_json::from_str(old_json).unwrap();
        assert_eq!(parsed.matching_preset(), Some(ThemePreset::RosePine));
        assert!(parsed.highlight_active_line);
        assert!(parsed.highlight_matching_brackets);
    }

    #[test]
    fn rejects_malformed_hex_colors_without_panicking() {
        for raw in ["#aéabc", "#€", "#+12345", "#aabbccxx"] {
            assert_eq!(parse_hex_rgb(raw), None, "{raw}");
        }
        assert_eq!(parse_hex_rgb("#AbC"), Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(parse_hex_rgb("#AbCdEf12"), Some((0xab, 0xcd, 0xef)));
    }

    #[test]
    fn imports_windows_terminal_and_vscode_theme_json() {
        let base = EditorStyleConfig::default();
        let wt_json = r##"{
            "name": "Cyberdyne",
            "background": "#151144",
            "foreground": "#00ff92",
            "purple": "#ffb1fe",
            "cyan": "#86e3fe",
            "green": "#00ff9c",
            "yellow": "#d2a700",
            "brightBlack": "#686868"
        }"##;
        let (imported, name) = base.from_imported_json(wt_json).unwrap();
        assert_eq!(name.as_deref(), Some("Cyberdyne"));
        assert_eq!(imported.background_rgb, (0x15, 0x11, 0x44));
        assert_eq!(imported.rule(TokenCategory::Plain).rgb, (0x00, 0xff, 0x92));
        assert_eq!(
            imported.rule(TokenCategory::Keyword).rgb,
            (0xff, 0xb1, 0xfe)
        );

        let vscode_json = r##"{
            "name": "Custom VSCode",
            "colors": {
                "editor.background": "#1e1e2e",
                "editor.foreground": "#cdd6f4"
            },
            "tokenColors": [
                { "scope": "keyword.control", "settings": { "foreground": "#cba6f7" } },
                { "scope": ["string.quoted"], "settings": { "foreground": "#a6e3a1" } }
            ]
        }"##;
        let (vs_cfg, vs_name) = base.from_imported_json(vscode_json).unwrap();
        assert_eq!(vs_name.as_deref(), Some("Custom VSCode"));
        assert_eq!(vs_cfg.background_rgb, (0x1e, 0x1e, 0x2e));
        assert_eq!(vs_cfg.rule(TokenCategory::Keyword).rgb, (0xcb, 0xa6, 0xf7));
        assert_eq!(
            vs_cfg.rule(TokenCategory::StringLiteral).rgb,
            (0xa6, 0xe3, 0xa1)
        );
    }
}
