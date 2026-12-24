//! Fluent palette taken from the studio window.
//!
//! Cool neutrals. Accent is the only user-owned colour. Ink on a swatch
//! and coloured text on a surface need opposite contrast adjustments.

use crate::anim::AnimationManager;
use crate::anim::{
    Motion, TrackId, CH_ACCENT_B, CH_ACCENT_G, CH_ACCENT_R, CH_LIGHT, THEME, THEME_ID,
};
use crate::geom::{ink_on, luma, mix};

/// Settings-page swatches, plus three more so a custom accent is obvious in the gallery.
pub const ACCENTS: [([u8; 3], &str); 6] = [
    ([0x2f, 0x9e, 0x5b], "Green"),
    ([0x3b, 0x82, 0xf6], "Blue"),
    ([0xe6, 0xa1, 0x5c], "Amber"),
    ([0x8b, 0x5c, 0xf6], "Purple"),
    ([0x14, 0xb8, 0xa6], "Teal"),
    ([0xe1, 0x1d, 0x48], "Red"),
];

pub const CONTROL_RADIUS: f32 = 9.0;
pub const CARD_RADIUS: f32 = 10.0;
pub const PILL_RADIUS: f32 = 999.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub bg: [u8; 3],
    pub rail: [u8; 3],
    pub card: [u8; 3],
    pub card_hover: [u8; 3],
    pub control: [u8; 3],
    pub control_hover: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub line: [u8; 3],
    pub accent: [u8; 3],
    pub accent_ink: [u8; 3],
    pub warn: [u8; 3],
    pub bad: [u8; 3],
    pub charge: [u8; 3],
    /// Shadow ink. Cool blue in light, black in dark. Same split as the studio.
    pub shadow: [u8; 3],
}

impl Palette {
    /// Keep a custom tint readable against the surface, including pale yellows
    /// on white and dark blues on slate. Follow the palette during a crossfade.
    pub(crate) fn tinted_text(self, color: [u8; 3]) -> [u8; 3] {
        let contrast = (luma(self.card) - luma(color)).abs();
        mix(color, self.text, ((0.57 - contrast) * 1.45).min(0.79))
    }
}

/// Customizable typography and surface palette overrides for an application.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeTokens {
    pub font_family: String,
    pub title_size: f32,
    pub body_size: f32,
    pub caption_size: f32,
    pub mono_size: f32,
    pub dark_palette: Option<Palette>,
    pub light_palette: Option<Palette>,
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self {
            font_family: "Microsoft YaHei UI".to_owned(),
            title_size: 22.0,
            body_size: 14.0,
            caption_size: 12.0,
            mono_size: 16.0,
            dark_palette: None,
            light_palette: None,
        }
    }
}

impl ThemeTokens {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = family.into();
        self
    }
    pub fn title_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.title_size = size;
        }
        self
    }
    pub fn body_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.body_size = size;
        }
        self
    }
    pub fn caption_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.caption_size = size;
        }
        self
    }
    pub fn mono_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.mono_size = size;
        }
        self
    }
    pub fn dark_palette(mut self, palette: Palette) -> Self {
        self.dark_palette = Some(palette);
        self
    }
    pub fn light_palette(mut self, palette: Palette) -> Self {
        self.light_palette = Some(palette);
        self
    }
}

/// Theme goal. The painted palette is read back from AnimationManager.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub system_light: bool,
    pub accent: [u8; 3],
    /// When Windows High Contrast is active, this system-colour palette takes
    /// precedence over the mode/accent animation. `None` is ordinary theming.
    pub high_contrast: Option<Palette>,
}

impl Theme {
    pub fn new(system_light: bool) -> Self {
        Self {
            mode: ThemeMode::System,
            system_light,
            accent: ACCENTS[0].0,
            high_contrast: system_contrast(),
        }
    }

    /// Update the cached system palette from a host refresh. Returns whether
    /// the appearance changed. The host refreshes on WM_SETTINGCHANGE.
    pub fn set_system_contrast(&mut self, contrast: Option<Palette>) -> bool {
        if self.high_contrast == contrast {
            return false;
        }
        self.high_contrast = contrast;
        true
    }

    pub fn wants_light(self) -> bool {
        if let Some(contrast) = self.high_contrast {
            return !contrast.dark;
        }
        match self.mode {
            ThemeMode::Light => true,
            ThemeMode::Dark => false,
            ThemeMode::System => self.system_light,
        }
    }

    /// Snap light and accent so the first frame does not fade in from black.
    pub fn snap(&self, anim: &mut AnimationManager) {
        anim.snap(
            TrackId::new(THEME_ID, CH_LIGHT),
            if self.wants_light() { 1.0 } else { 0.0 },
        );
        anim.snap(
            TrackId::new(THEME_ID, CH_ACCENT_R),
            f32::from(self.accent[0]),
        );
        anim.snap(
            TrackId::new(THEME_ID, CH_ACCENT_G),
            f32::from(self.accent[1]),
        );
        anim.snap(
            TrackId::new(THEME_ID, CH_ACCENT_B),
            f32::from(self.accent[2]),
        );
    }

    /// Push goals. Call once per frame before tick, or right after a user change.
    pub fn sync(&self, anim: &mut AnimationManager) {
        anim.set_goal(
            TrackId::new(THEME_ID, CH_LIGHT),
            if self.wants_light() { 1.0 } else { 0.0 },
            THEME,
        );
        let motion = Motion::Run {
            speed: 2125.0,
            snap: 2.0,
        };
        anim.set_goal(
            TrackId::new(THEME_ID, CH_ACCENT_R),
            f32::from(self.accent[0]),
            motion,
        );
        anim.set_goal(
            TrackId::new(THEME_ID, CH_ACCENT_G),
            f32::from(self.accent[1]),
            motion,
        );
        anim.set_goal(
            TrackId::new(THEME_ID, CH_ACCENT_B),
            f32::from(self.accent[2]),
            motion,
        );
    }

    pub fn palette(&self, anim: &AnimationManager) -> Palette {
        self.palette_with(anim, None, None)
    }

    /// Resolve the animated palette with optional custom dark/light overrides.
    /// Windows High Contrast always takes precedence.
    pub fn palette_with(
        &self,
        anim: &AnimationManager,
        dark_custom: Option<Palette>,
        light_custom: Option<Palette>,
    ) -> Palette {
        if let Some(contrast) = self.high_contrast {
            return contrast;
        }
        let t = anim.get(TrackId::new(THEME_ID, CH_LIGHT)).clamp(0.0, 1.0);
        let accent = [
            anim.get(TrackId::new(THEME_ID, CH_ACCENT_R))
                .round()
                .clamp(0.0, 255.0) as u8,
            anim.get(TrackId::new(THEME_ID, CH_ACCENT_G))
                .round()
                .clamp(0.0, 255.0) as u8,
            anim.get(TrackId::new(THEME_ID, CH_ACCENT_B))
                .round()
                .clamp(0.0, 255.0) as u8,
        ];
        let dark = dark_custom.unwrap_or_else(|| dark_palette(accent));
        let light = light_custom.unwrap_or_else(|| light_palette(accent));
        blend_palettes(dark, light, t)
    }
}

fn contrast_palette(
    window: [u8; 3],
    text: [u8; 3],
    highlight: [u8; 3],
    highlight_text: [u8; 3],
) -> Palette {
    // Use only system-guaranteed foreground/background pairs. Surfaces share
    // Window/WindowText instead of blending a normal-theme hover tint, and
    // selection uses Highlight/HighlightText. Decorative hues become text ink
    // so warning/battery state remains readable without relying on colour.
    Palette {
        dark: luma(window) < 0.5,
        bg: window,
        rail: window,
        card: window,
        control: window,
        card_hover: window,
        control_hover: window,
        text,
        muted: text,
        line: text,
        accent: highlight,
        accent_ink: highlight_text,
        warn: text,
        bad: text,
        charge: text,
        shadow: window,
    }
}

fn registry_color(name: &str, fallback: [u8; 3]) -> [u8; 3] {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

    let sub: Vec<u16> = "Control Panel\\Colors"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = [0u16; 64];
    let mut size = (buffer.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: both names are NUL-terminated locals; buffer and size are valid outputs.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return fallback;
    }
    let length = (size as usize / std::mem::size_of::<u16>()).min(buffer.len());
    let raw = String::from_utf16_lossy(&buffer[..length]);
    let mut parts = raw.trim_matches('\0').split_whitespace();
    let red = parts.next().and_then(|part| part.parse::<u8>().ok());
    let green = parts.next().and_then(|part| part.parse::<u8>().ok());
    let blue = parts.next().and_then(|part| part.parse::<u8>().ok());
    match (red, green, blue) {
        (Some(red), Some(green), Some(blue)) => [red, green, blue],
        _ => fallback,
    }
}

/// Windows High Contrast mode and its user-selected colours, cached by Theme.
/// Ordinary mode returns None, including when the API cannot be queried.
pub fn system_contrast() -> Option<Palette> {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        dwFlags: Default::default(),
        lpszDefaultScheme: windows::core::PWSTR(std::ptr::null_mut()),
    };
    // SAFETY: HIGHCONTRASTW has cbSize initialised; the API writes only that struct.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            std::mem::size_of::<HIGHCONTRASTW>() as u32,
            Some(&mut contrast as *mut HIGHCONTRASTW as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if !ok || contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 == 0 {
        return None;
    }
    let black = [0, 0, 0];
    let white = [255, 255, 255];
    let window = registry_color("Window", black);
    let text = registry_color("WindowText", white);
    let highlight = registry_color("Highlight", [255, 255, 0]);
    let highlight_text = registry_color("HighlightText", black);
    Some(contrast_palette(window, text, highlight, highlight_text))
}

pub fn dark_palette(accent: [u8; 3]) -> Palette {
    Palette {
        dark: true,
        bg: [15, 20, 29],
        rail: [20, 26, 36],
        card: [27, 35, 48],
        card_hover: [32, 42, 57],
        control: [37, 47, 62],
        control_hover: [49, 62, 80],
        text: [242, 246, 255],
        muted: [166, 183, 204],
        line: [60, 74, 94],
        accent,
        accent_ink: ink_on(accent),
        warn: [0xfc, 0xd0, 0x4d],
        bad: [0xff, 0x99, 0x9c],
        charge: [0x6f, 0xd3, 0x8b],
        shadow: [0x00, 0x00, 0x00],
    }
}

pub fn light_palette(accent: [u8; 3]) -> Palette {
    Palette {
        dark: false,
        bg: [243, 246, 250],
        rail: [251, 253, 255],
        card: [255, 255, 255],
        card_hover: [0xef, 0xf5, 0xfd],
        control: [250, 252, 255],
        control_hover: [0xe9, 0xf0, 0xfb],
        text: [0x17, 0x22, 0x31],
        muted: [0x51, 0x60, 0x74],
        line: [184, 198, 217],
        accent,
        accent_ink: ink_on(accent),
        warn: [0x9d, 0x5d, 0x00],
        bad: [0xc4, 0x2b, 0x1c],
        charge: [0x0f, 0x7b, 0x0f],
        shadow: [0x24, 0x38, 0x55],
    }
}

pub fn blend(t: f32, accent: [u8; 3]) -> Palette {
    blend_palettes(dark_palette(accent), light_palette(accent), t)
}

fn blend_palettes(dark: Palette, light: Palette, t: f32) -> Palette {
    if t <= 0.0 {
        return dark;
    }
    if t >= 1.0 {
        return light;
    }
    Palette {
        dark: t < 0.5,
        bg: mix(dark.bg, light.bg, t),
        rail: mix(dark.rail, light.rail, t),
        card: mix(dark.card, light.card, t),
        card_hover: mix(dark.card_hover, light.card_hover, t),
        control: mix(dark.control, light.control, t),
        control_hover: mix(dark.control_hover, light.control_hover, t),
        text: mix(dark.text, light.text, t),
        muted: mix(dark.muted, light.muted, t),
        line: mix(dark.line, light.line, t),
        accent: mix(dark.accent, light.accent, t),
        accent_ink: mix(dark.accent_ink, light.accent_ink, t),
        warn: mix(dark.warn, light.warn, t),
        bad: mix(dark.bad, light.bad, t),
        charge: mix(dark.charge, light.charge, t),
        shadow: mix(dark.shadow, light.shadow, t),
    }
}

/// Same bands as the tray: charging, under 20, under 60, otherwise accent.
pub fn level_color(palette: &Palette, percent: Option<u8>, charging: bool) -> [u8; 3] {
    if charging {
        return palette.charge;
    }
    match percent {
        Some(value) if value < 20 => palette.bad,
        Some(value) if value < 60 => palette.warn,
        Some(_) => palette.accent,
        None => palette.line,
    }
}

/// AppsUseLightTheme. Missing key means dark, matching the studio.
pub fn system_light() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let sub: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let name: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both strings are NUL-terminated locals. data and size are valid outputs.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    status.is_ok() && data != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_match_surface_colors() {
        let accent = [0x2f, 0x9e, 0x5b];
        let dark = blend(0.0, accent);
        let light = blend(1.0, accent);
        assert_eq!(dark.bg, [15, 20, 29]);
        assert_eq!(dark.card, [27, 35, 48]);
        assert_eq!(light.bg, [243, 246, 250]);
        assert_eq!(light.card, [255, 255, 255]);
        assert_eq!(light.text, [0x17, 0x22, 0x31]);
        assert!(dark.dark);
        assert!(!light.dark);
    }

    #[test]
    fn mid_blend_is_between() {
        let mid = blend(0.5, [0x3b, 0x82, 0xf6]);
        assert_eq!(
            mid.bg,
            mix(
                dark_palette(mid.accent).bg,
                light_palette(mid.accent).bg,
                0.5
            )
        );
        assert_eq!(mid.accent, [0x3b, 0x82, 0xf6]);
    }

    #[test]
    fn colored_labels_survive_light_and_dark_accents() {
        for accent in
            ACCENTS
                .iter()
                .map(|&(c, _)| c)
                .chain([[255; 3], [0; 3], [255, 255, 0], [0, 0, 96]])
        {
            for p in [light_palette(accent), dark_palette(accent)] {
                let ink = p.tinted_text(accent);
                assert!((luma(ink) - luma(p.card)).abs() > 0.47, "{p:?}: {ink:?}");
            }
        }
    }

    #[test]
    fn high_contrast_uses_a_steady_system_palette_instead_of_accent_animation() {
        let contrast = contrast_palette([0, 0, 0], [255, 255, 255], [255, 255, 0], [0, 0, 0]);
        assert!(contrast.dark);
        assert_eq!(contrast.bg, contrast.card);
        assert_eq!(contrast.card_hover, contrast.card);
        assert_eq!(contrast.control_hover, contrast.control);
        assert_eq!(contrast.line, [255, 255, 255]);
        assert_eq!(contrast.accent, [255, 255, 0]);
        assert_eq!(contrast.accent_ink, [0, 0, 0]);
        assert_eq!(contrast.bad, contrast.text);
        let mut theme = Theme::new(false);
        theme.set_system_contrast(Some(contrast));
        let mut anim = AnimationManager::new();
        theme.snap(&mut anim);
        theme.accent = [215, 20, 80];
        assert_eq!(theme.palette(&anim), contrast);
        assert!(!theme.wants_light());
        let light = contrast_palette([255, 255, 255], [0, 0, 0], [0, 0, 255], [255, 255, 255]);
        theme.set_system_contrast(Some(light));
        assert_eq!(theme.palette(&anim), light);
        assert!(theme.wants_light());
    }

    #[test]
    fn ordinary_theme_still_snaps_to_dark_and_light_endpoints() {
        let mut theme = Theme::new(false);
        theme.set_system_contrast(None);
        let mut anim = AnimationManager::new();
        theme.snap(&mut anim);
        assert!(!theme.wants_light());
        assert_eq!(theme.palette(&anim).bg, dark_palette(theme.accent).bg);
        theme.system_light = true;
        theme.mode = ThemeMode::System;
        theme.snap(&mut anim);
        assert!(theme.wants_light());
        assert_eq!(theme.palette(&anim).bg, light_palette(theme.accent).bg);
    }

    #[test]
    fn level_bands() {
        let palette = dark_palette([0x2f, 0x9e, 0x5b]);
        assert_eq!(level_color(&palette, Some(10), false), palette.bad);
        assert_eq!(level_color(&palette, Some(40), false), palette.warn);
        assert_eq!(level_color(&palette, Some(80), false), palette.accent);
        assert_eq!(level_color(&palette, Some(10), true), palette.charge);
        assert_eq!(level_color(&palette, None, false), palette.line);
    }

    #[test]
    fn theme_tokens_override_palettes_while_high_contrast_wins() {
        let mut custom_dark = dark_palette([10, 20, 30]);
        custom_dark.bg = [5, 5, 5];
        let mut custom_light = light_palette([200, 100, 50]);
        custom_light.bg = [250, 250, 250];
        let tokens = ThemeTokens::new()
            .font_family("Segoe UI")
            .body_size(15.0)
            .dark_palette(custom_dark)
            .light_palette(custom_light);
        assert_eq!(tokens.font_family, "Segoe UI");
        assert_eq!(tokens.body_size, 15.0);
        let mut theme = Theme::new(false);
        theme.set_system_contrast(None);
        let mut anim = AnimationManager::new();
        theme.snap(&mut anim);
        assert_eq!(
            theme
                .palette_with(&anim, tokens.dark_palette, tokens.light_palette)
                .bg,
            [5, 5, 5]
        );
        theme.system_light = true;
        theme.snap(&mut anim);
        assert_eq!(
            theme
                .palette_with(&anim, tokens.dark_palette, tokens.light_palette)
                .bg,
            [250, 250, 250]
        );
        let contrast = contrast_palette([0, 0, 0], [255, 255, 255], [0, 255, 0], [0, 0, 0]);
        theme.set_system_contrast(Some(contrast));
        assert_eq!(
            theme.palette_with(&anim, tokens.dark_palette, tokens.light_palette),
            contrast
        );
    }
}
