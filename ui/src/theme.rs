//! Asana 디자인 토큰.
//! 값은 맥 Asana.app(2.11.1) 번들 CSS 의 `--color-*` 변수(라이트 = :root, 다크 = theme--darkMode)에서 옮겨 적었다.
//! 원본 CSS 파일은 저장소에 넣지 않는다(라이선스). 토큰 이름은 주석으로 남겨 추적 가능하게 한다.

use iced::font::{Family, Weight};
use iced::{Color, Font};

/// 화면 글꼴: IBM Plex Sans KR(라틴·한글 한 벌, 바이너리 내장), 고정폭: JetBrains Mono.
/// 둘 다 SIL OFL 1.1 오픈소스 글꼴을 바이너리에 내장해 시스템 글꼴 설치 여부와 무관하게 동일하게 그린다.
pub const FONT_FAMILY: &str = "IBM Plex Sans KR";
pub const MONO_FAMILY: &str = "JetBrains Mono";

/// 앱 기동 시 iced 에 등록할 내장 글꼴 바이트(Regular·Medium·SemiBold·Bold + 고정폭).
pub const EMBEDDED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/IBMPlexSansKR-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSansKR-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSansKR-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSansKR-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Italic.ttf"),
];

pub fn mono() -> Font {
    Font { family: Family::Name(MONO_FAMILY), ..Font::DEFAULT }
}

pub fn font(weight: Weight) -> Font {
    Font {
        family: Family::Name(FONT_FAMILY),
        weight,
        ..Font::DEFAULT
    }
}
pub fn regular() -> Font {
    font(Weight::Normal)
}
pub fn medium() -> Font {
    font(Weight::Medium)
}
pub fn bold_font() -> Font {
    font(Weight::Bold)
}
pub fn semibold() -> Font {
    font(Weight::Semibold)
}

/// Asana 타이포 스케일(TypographyPresentation): (size, line-height)
pub mod ty {
    pub const SMALL: (f32, f32) = (12.0, 18.0);
    pub const BODY: (f32, f32) = (14.0, 20.0);
    pub const BODY_LOOSE: (f32, f32) = (14.0, 22.0);
    pub const LARGE: (f32, f32) = (16.0, 24.0);
    pub const H5: (f32, f32) = (20.0, 28.0);
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8(((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8)
}
const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    // navigation (사이드바·탑바·탭바)
    pub nav_tabs_bg: Color,       // --color-navigation-desktop-tabs-background
    pub nav_topbar_bg: Color,     // --color-navigation-topbar-background
    pub nav_bg: Color,            // --color-navigation-background-weak
    pub nav_body_bg: Color,       // --color-navigation-body-background
    pub nav_hover: Color,         // --color-navigation-background-hover
    pub nav_active: Color,        // --color-navigation-background-active
    pub nav_border: Color,        // --color-navigation-border
    pub nav_border_strong: Color, // --color-navigation-border-strong
    pub nav_border_hover: Color,  // --color-navigation-border-hover
    pub nav_bg_strong: Color,     // --color-navigation-background-strong
    pub nav_text: Color,          // --color-navigation-text
    pub nav_text_weak: Color,     // --color-navigation-text-weak
    pub nav_icon: Color,          // --color-navigation-icon
    pub nav_icon_hover: Color,    // --color-navigation-icon-hover
    pub nav_search_bg: Color,     // --color-navigation-search-background
    pub omni_bg: Color,           // --color-navigation-omnibutton-background
    pub omni_hover: Color,        // --color-navigation-omnibutton-background-hover
    pub creation: Color,          // --color-button-creation-background
    pub creation_icon: Color,     // --color-button-creation-icon
    pub invite_border: Color,     // --color-navigation-invite-button-border
    // 본문
    pub bg: Color,             // --color-background-weak
    pub bg_medium: Color,      // --color-background-medium
    pub bg_strong: Color,      // --color-background-strong
    pub bg_hover: Color,       // --color-background-hover
    pub bg_active: Color,      // --color-background-active
    pub card_bg: Color,        // --color-card-background
    pub border: Color,         // --color-border
    pub border_strong: Color,  // --color-border-strong
    pub border_hover: Color,   // --color-border-hover
    pub text: Color,           // --color-text
    pub text_weak: Color,      // --color-text-weak
    pub text_disabled: Color,  // --color-text-disabled
    pub icon: Color,           // --color-icon
    pub icon_hover: Color,     // --color-icon-hover
    pub selected_bg: Color,    // --color-selected-background
    pub selected_text: Color,  // --color-selected-text
    pub primary_bg: Color,     // --color-primary-background-strong
    pub primary_bg_hover: Color, // --color-primary-background-strong-hover
    pub primary_text: Color,   // --color-primary-text
    pub success_text: Color,   // --color-success-text
    pub success_icon: Color,   // --color-success-icon
    pub success_bg: Color,     // --color-success-background
    pub danger_text: Color,    // --color-danger-text
    pub warning_text: Color,   // --color-warning-text
    /// 고정한 댓글: 맨 위 사본 배경과 왼쪽 막대(웹 실측 근사 — 프로젝트 색 표 yellow 의 연한 배경·기본색)
    pub pinned_bg: Color,
    pub pinned_bar: Color,
    pub btn2_bg: Color,        // --color-button-background-secondary
    pub btn2_hover: Color,     // --color-button-background-secondary-hover
    pub btn2_border: Color,    // --color-button-border-secondary
    pub shadow: Color,         // --color-shadow-large
    pub completion: Color,     // --color-task-completion-background-standard-green
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        dark: false,
        nav_tabs_bg: rgb(0xe1e1e1),
        nav_topbar_bg: rgb(0xf3f3f3),
        nav_bg: rgb(0xf3f3f3),
        nav_body_bg: rgb(0xffffff),
        nav_hover: rgba(38, 38, 38, 0.06),
        nav_active: rgba(38, 38, 38, 0.08),
        nav_border: rgb(0xe1e1e1),
        nav_border_strong: rgb(0xc6c6c6),
        nav_border_hover: rgb(0xaaaaaa),
        nav_bg_strong: rgb(0xeaeaea),
        nav_text: rgb(0x1e1e1e),
        nav_text_weak: rgb(0x767676),
        nav_icon: rgb(0x767676),
        nav_icon_hover: rgb(0x1e1e1e),
        nav_search_bg: rgb(0xffffff),
        omni_bg: rgb(0xffffff),
        omni_hover: rgb(0xffe4e0),
        creation: rgb(0xff584a),
        creation_icon: rgb(0xffffff),
        invite_border: rgb(0xc6c6c6),
        bg: rgb(0xffffff),
        bg_medium: rgb(0xf3f3f3),
        bg_strong: rgb(0xeaeaea),
        bg_hover: rgba(38, 38, 38, 0.03),
        bg_active: rgba(38, 38, 38, 0.06),
        card_bg: rgb(0xffffff),
        border: rgb(0xeaeaea),
        border_strong: rgb(0xe1e1e1),
        border_hover: rgb(0xc6c6c6),
        text: rgb(0x050505),
        text_weak: rgb(0x636363),
        text_disabled: rgb(0xaaaaaa),
        icon: rgb(0x767676),
        icon_hover: rgb(0x050505),
        selected_bg: rgb(0xeff4fd),
        selected_text: rgb(0x2c60b8),
        primary_bg: rgb(0x4075cf),
        primary_bg_hover: rgb(0x2c60b8),
        primary_text: rgb(0x2c60b8),
        success_text: rgb(0x398548),
        success_icon: rgb(0x46a75a),
        success_bg: rgb(0xe6ffe6),
        danger_text: rgb(0xbe241e),
        warning_text: rgb(0x756100),
        pinned_bg: rgb(0xfff4cc),
        pinned_bar: rgb(0xffd721),
        btn2_bg: rgb(0xffffff),
        btn2_hover: rgb(0xf3f3f3),
        btn2_border: rgb(0xe1e1e1),
        shadow: rgba(118, 118, 118, 0.12),
        completion: rgb(0x6fca7f),
    };

    pub const DARK: Palette = Palette {
        dark: true,
        nav_tabs_bg: rgb(0x161616),
        nav_topbar_bg: rgb(0x262626),
        nav_bg: rgb(0x262626),
        nav_body_bg: rgb(0x161616),
        nav_hover: rgba(255, 255, 255, 0.06),
        nav_active: rgba(255, 255, 255, 0.11),
        nav_border: rgb(0x333333),
        nav_border_strong: rgb(0x505050),
        nav_border_hover: rgb(0x505050),
        nav_bg_strong: rgb(0x333333),
        nav_text: rgb(0xf3f3f3),
        nav_text_weak: rgb(0xa0a0a0),
        nav_icon: rgb(0xa0a0a0),
        nav_icon_hover: rgb(0xf3f3f3),
        nav_search_bg: rgb(0x333333),
        omni_bg: rgb(0x333333),
        omni_hover: rgb(0x6d0505),
        // 웹 다크 실측(2026-12-10): 만들기 버튼은 다크에서도 산호색 바탕(#ff584a)에 밝은 +(#f3f3f3)
        creation: rgb(0xff584a),
        creation_icon: rgb(0xf3f3f3),
        invite_border: rgb(0x424242),
        bg: rgb(0x1e1e1e),
        bg_medium: rgb(0x262626),
        bg_strong: rgb(0x2b2b2b),
        bg_hover: rgba(255, 255, 255, 0.06),
        bg_active: rgba(255, 255, 255, 0.11),
        card_bg: rgb(0x2b2b2b),
        border: rgb(0x333333),
        border_strong: rgb(0x424242),
        border_hover: rgb(0x505050),
        text: rgb(0xf3f3f3),
        text_weak: rgb(0xa0a0a0),
        text_disabled: rgb(0x636363),
        icon: rgb(0xa0a0a0),
        icon_hover: rgb(0xf3f3f3),
        selected_bg: rgb(0x001b4e),
        // 다크 모드 선택 배경(#001b4e)·기본 배경(#1e1e1e) 모두에서 WCAG AAA 대비를 확보하는 밝은 파란 톤
        selected_text: rgb(0x8ab4f8),
        primary_bg: rgb(0x4075cf),
        primary_bg_hover: rgb(0x2c60b8),
        primary_text: rgb(0x6ca0f8),
        success_text: rgb(0x48b560),
        success_icon: rgb(0x46a75a),
        success_bg: rgb(0x0b3315),
        danger_text: rgb(0xff7263),
        warning_text: rgb(0xe9c300),
        pinned_bg: rgb(0x2f2600),
        pinned_bar: rgb(0xaf9300),
        btn2_bg: rgb(0x1e1e1e),
        // 웹 다크 실측(2026-12-10): 보조 버튼은 올려도 바탕이 그대로고 테두리만 밝아진다(border_hover #505050)
        btn2_hover: rgb(0x1e1e1e),
        btn2_border: rgb(0x424242),
        shadow: rgba(0, 0, 0, 0.26), // 웹 다크 #00000042
        completion: rgb(0x46a75a),
    };

    pub fn iced_theme(&self) -> iced::Theme {
        iced::Theme::custom(
            if self.dark { "Asana Dark" } else { "Asana Light" },
            iced::theme::Palette {
                background: self.bg,
                text: self.text,
                primary: self.primary_bg,
                success: self.success_icon,
                warning: self.warning_text,
                danger: self.danger_text,
            },
        )
    }
}

/// 프로젝트·태그 색 (customization 토큰).
/// (이름, 사각 아이콘 배경, 칩 배경 L, 칩 글자 L, 칩 배경 D, 칩 글자 D)
const CUSTOM_COLORS: &[(&str, u32, u32, u32, u32, u32)] = &[
    ("none", 0xd9d9d9, 0xf8f8f8, 0x878787, 0x1e1e1e, 0x878787),
    ("red", 0xff8576, 0xfff0f0, 0xb82d3c, 0x491418, 0xfb5f69),
    ("orange", 0xff9f4b, 0xfff1ea, 0xa04900, 0x431a00, 0xe8721c),
    ("yellow-orange", 0xf7bd51, 0xfff2de, 0x825b00, 0x352300, 0xc28b00),
    ("yellow", 0xffd721, 0xfff4cc, 0x756100, 0x2f2600, 0xaf9300),
    ("yellow-green", 0xc3e684, 0xeef7e1, 0x526a1b, 0x1f2a06, 0x7ea02e),
    ("green", 0x82d990, 0xe7f8ec, 0x1b7043, 0x062d18, 0x3ba86b),
    ("blue-green", 0x6ad8bc, 0xe5f7fc, 0x006c7f, 0x002b34, 0x1fa1ba),
    ("aqua", 0x93f0d9, 0xe1f9f5, 0x006e65, 0x002c28, 0x24a699),
    ("blue", 0x8db8ff, 0xedf4ff, 0x3862a7, 0x112649, 0x6194ea),
    ("indigo", 0xb8acff, 0xf4f2ff, 0x6755ad, 0x291f4c, 0x9885f1),
    ("purple", 0xe39ef2, 0xfcf0ff, 0x8c459c, 0x3a1941, 0xc773da),
    ("magenta", 0xffbeff, 0xffeffb, 0x9d3c8c, 0x401738, 0xdd6ac7),
    ("hot-pink", 0xfc96bf, 0xfff0f7, 0xaa3576, 0x44152e, 0xea65aa),
    ("pink", 0xffc6bd, 0xfff0f3, 0xb6285b, 0x471423, 0xf65d8c),
    ("cool-gray", 0xaaaaaa, 0xf3f3f3, 0x636363, 0x262626, 0x949494),
];

/// API 의 구(legacy) 색 이름을 현재 팔레트로 매핑한다. 근사치이므로 검수 때 실제 화면과 대조한다.
fn canonical_color(name: &str) -> &str {
    match name {
        "dark-pink" => "hot-pink",
        "dark-green" => "green",
        "dark-blue" => "blue",
        "dark-red" => "red",
        "dark-teal" => "blue-green",
        "dark-brown" => "orange",
        "dark-orange" => "orange",
        "dark-purple" => "purple",
        "dark-warm-gray" => "cool-gray",
        "light-pink" => "pink",
        "light-green" => "yellow-green",
        "light-blue" => "aqua",
        "light-red" => "pink",
        "light-teal" => "aqua",
        "light-brown" => "yellow-orange",
        "light-orange" => "yellow-orange",
        "light-purple" => "indigo",
        "light-warm-gray" => "cool-gray",
        other => other,
    }
}

fn lookup(name: Option<&str>) -> &'static (&'static str, u32, u32, u32, u32, u32) {
    let key = canonical_color(name.unwrap_or("none"));
    CUSTOM_COLORS
        .iter()
        .find(|c| c.0 == key)
        .unwrap_or(&CUSTOM_COLORS[0])
}

/// 사이드바·헤더의 프로젝트 색 사각형.
pub fn project_swatch(name: Option<&str>) -> Color {
    rgb(lookup(name).1)
}

/// 태스크 행의 프로젝트 칩 (배경, 글자).
pub fn project_chip(name: Option<&str>, dark: bool) -> (Color, Color) {
    let c = lookup(name);
    if dark { (rgb(c.4), rgb(c.5)) } else { (rgb(c.2), rgb(c.3)) }
}

/// 커스텀 상태 배지의 (배경, 글자) 색.
/// `"none"` 또는 빈 색일 때는 라이트/다크 배경(`pal.bg_strong`)에 맞춰 `pal.text` 를 돌려줘 다크 모드에서도 글자가 묻히지 않는다.
#[allow(dead_code)]
pub fn custom_status_colors(color: Option<&str>, pal: &Palette) -> (Color, Color) {
    let is_none = color.is_none_or(|c| c.is_empty() || canonical_color(c) == "none");
    if is_none {
        (pal.bg_strong, pal.text)
    } else {
        (project_swatch(color), Palette::LIGHT.text)
    }
}

/// 커스텀 상태 배지 글자색(`custom_status_colors` 의 글자색 단축).
#[allow(dead_code)]
pub fn custom_status_fg(color: Option<&str>, pal: &Palette) -> Color {
    custom_status_colors(color, pal).1
}

/// 아바타 이니셜 배경색: Asana 는 사용자 gid 로 고정 색을 고른다. 같은 팔레트를 순환한다.
pub fn avatar_color(seed: &str) -> Color {
    let h = seed.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let palette = &CUSTOM_COLORS[1..];
    rgb(palette[(h as usize) % palette.len()].1)
}

#[cfg(test)]
mod tests {
    /// 웹 다크 실측(2026-12-10, docs/PARITY.md §10): 보조 버튼은 올려도 바탕이 그대로고 테두리만 밝아진다.
    /// 라이트는 바탕도 바뀐다. 호버 표시가 양쪽 테마에서 사라지지 않는지 본다.
    #[test]
    fn secondary_button_hover_is_visible_in_both_themes() {
        use iced::widget::button::Status;
        for pal in [super::Palette::LIGHT, super::Palette::DARK] {
            let style = crate::widgets::secondary_style(pal);
            let theme = pal.iced_theme();
            let (rest, hover) = (style(&theme, Status::Active), style(&theme, Status::Hovered));
            assert_ne!(rest.border.color, hover.border.color, "dark={}: the border must change on hover", pal.dark);
            assert_eq!(hover.border.color, pal.border_hover);
            assert_eq!(rest.background == hover.background, pal.dark, "dark={}: only the dark theme keeps the background", pal.dark);
        }
    }

    use super::*;
    #[test]
    fn legacy_colors_resolve() {
        assert_eq!(project_swatch(Some("dark-red")), project_swatch(Some("red")));
        assert_ne!(project_swatch(Some("red")), project_swatch(None));
        assert_eq!(project_swatch(Some("unknown-color")), project_swatch(None));
    }

    #[test]
    fn dark_selected_and_custom_status_contrast() {
        assert_ne!(Palette::DARK.selected_text, Palette::DARK.text_weak);
        assert_eq!(custom_status_colors(Some("none"), &Palette::DARK), (Palette::DARK.bg_strong, Palette::DARK.text));
        assert_eq!(custom_status_fg(Some(""), &Palette::DARK), Palette::DARK.text);
        assert_eq!(custom_status_fg(Some("yellow"), &Palette::DARK), Palette::LIGHT.text);
    }
}
