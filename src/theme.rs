//! Nuvio Android TV design tokens (palette, radii, spacing, type scale).
//! Mirrors nuvio-src/ui/theme (PrimitiveTokens, ThemeColors, Color, Size/Shape/Spacing tokens).

pub const C_BLACK: u32 = 0xFF00_0000;
pub const C_WHITE: u32 = 0xFFFF_FFFF;
pub const C_NEUTRAL_950: u32 = 0xFF0D_0D0D;
pub const C_NEUTRAL_925: u32 = 0xFF11_1111;
pub const C_NEUTRAL_900: u32 = 0xFF1A_1A1A;
pub const C_NEUTRAL_875: u32 = 0xFF1E_1E1E;
pub const C_NEUTRAL_850: u32 = 0xFF22_2222;
pub const C_NEUTRAL_825: u32 = 0xFF24_2424;
pub const C_NEUTRAL_800: u32 = 0xFF2D_2D2D;
pub const C_NEUTRAL_750: u32 = 0xFF33_3333;
pub const C_NEUTRAL_700: u32 = 0xFF4D_4D4D;
pub const C_NEUTRAL_650: u32 = 0xFF6F_6F6F;
pub const C_NEUTRAL_600: u32 = 0xFF80_8080;
pub const C_NEUTRAL_500: u32 = 0xFF9E_9E9E;
pub const C_NEUTRAL_400: u32 = 0xFFB3_B3B3;
pub const C_NEUTRAL_200: u32 = 0xFFE0_E0E0;
pub const C_NEUTRAL_100: u32 = 0xFFF5_F5F5;

pub const C_RED_500: u32 = 0xFFE5_3935;
pub const C_RED_600: u32 = 0xFFC6_2828;
pub const C_RED_300: u32 = 0xFFFF_5252;
pub const C_BLUE_500: u32 = 0xFF1E_88E5;
pub const C_BLUE_700: u32 = 0xFF15_65C0;
pub const C_BLUE_300: u32 = 0xFF42_A5F5;
pub const C_VIOLET_500: u32 = 0xFF8E_24AA;
pub const C_VIOLET_700: u32 = 0xFF6A_1B9A;
pub const C_VIOLET_300: u32 = 0xFFAB_47BC;
pub const C_GREEN_500: u32 = 0xFF43_A047;
pub const C_GREEN_700: u32 = 0xFF2E_7D32;
pub const C_GREEN_300: u32 = 0xFF66_BB6A;
pub const C_AMBER_500: u32 = 0xFFFB_8C00;
pub const C_AMBER_700: u32 = 0xFFEF_6C00;
pub const C_AMBER_300: u32 = 0xFFFF_A726;
pub const C_ROSE_500: u32 = 0xFFD8_1B60;
pub const C_ROSE_700: u32 = 0xFFC2_185B;
pub const C_ROSE_300: u32 = 0xFFEC_407A;
pub const C_RATING: u32 = 0xFFFF_D700;
pub const C_ERROR: u32 = 0xFFCF_6679;
pub const C_WARNING: u32 = 0xFFFF_B74D;
pub const C_SUCCESS: u32 = 0xFF4C_AF50;
pub const C_INFO: u32 = 0xFF29_B6F6;
pub const C_TORRENT: u32 = 0xFF7E_57C2;
pub const C_PREMIUM: u32 = 0xFFFF_D54F;
pub const C_TRAKT: u32 = 0xFFED_1C24;
pub const C_TMDB: u32 = 0xFF01_B4E4;
pub const C_IMDB: u32 = 0xFFF5_C518;
pub const C_MDBLIST: u32 = 0xFF7D_D3FC;

pub const SPACE_XS: usize = 4;
pub const SPACE_SM: usize = 8;
pub const SPACE_MD: usize = 12;
pub const SPACE_LG: usize = 16;
pub const SPACE_XL: usize = 24;
pub const SPACE_XXL: usize = 32;
pub const SPACE_XXXL: usize = 48;

pub const RADIUS_XS: usize = 4;
pub const RADIUS_SM: usize = 8;
pub const RADIUS_MD: usize = 12;
pub const RADIUS_LG: usize = 14;
pub const RADIUS_XL: usize = 16;
pub const RADIUS_XXL: usize = 20;
pub const RADIUS_PANEL: usize = 28;

// NuvioSizes.sidebar.expandedWidth = 262; NuvioComponents.sidebar.expandedWidth = 230.
// The modern floating panel uses a 230 px rail; compact mode uses 184 px.
pub const RAIL_EXPANDED: usize = 230;
pub const RAIL_COLLAPSED: usize = 72;
pub const RAIL_MARGIN: usize = 24;
pub const RAIL_RADIUS: usize = 30;
pub const CONTENT_GAP: usize = 28;
pub const SCREEN_H: usize = 24;
pub const SCREEN_V: usize = 24;
pub const CONTENT_X: usize = RAIL_MARGIN + RAIL_EXPANDED + CONTENT_GAP;
pub const CONTENT_W: usize = 1920 - CONTENT_X - 48;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ThemeId {
    White,
    Ocean,
    Violet,
    Crimson,
    Emerald,
    Amber,
    Rose,
}

impl ThemeId {
    pub const ALL: [ThemeId; 7] = [
        ThemeId::White,
        ThemeId::Ocean,
        ThemeId::Violet,
        ThemeId::Crimson,
        ThemeId::Emerald,
        ThemeId::Amber,
        ThemeId::Rose,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            ThemeId::White => "WHITE",
            ThemeId::Ocean => "OCEAN",
            ThemeId::Violet => "VIOLET",
            ThemeId::Crimson => "CRIMSON",
            ThemeId::Emerald => "EMERALD",
            ThemeId::Amber => "AMBER",
            ThemeId::Rose => "ROSE",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            ThemeId::White => ThemeId::Ocean,
            ThemeId::Ocean => ThemeId::Violet,
            ThemeId::Violet => ThemeId::Crimson,
            ThemeId::Crimson => ThemeId::Emerald,
            ThemeId::Emerald => ThemeId::Amber,
            ThemeId::Amber => ThemeId::Rose,
            ThemeId::Rose => ThemeId::White,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            ThemeId::White => ThemeId::Rose,
            ThemeId::Ocean => ThemeId::White,
            ThemeId::Violet => ThemeId::Ocean,
            ThemeId::Crimson => ThemeId::Violet,
            ThemeId::Emerald => ThemeId::Crimson,
            ThemeId::Amber => ThemeId::Emerald,
            ThemeId::Rose => ThemeId::Amber,
        }
    }
}

#[derive(Copy, Clone)]
pub struct Palette {
    pub background: u32,
    pub background_elevated: u32,
    pub background_card: u32,
    pub surface: u32,
    pub surface_variant: u32,
    pub panel: u32,
    pub overlay: u32,
    pub field: u32,
    pub menu: u32,
    pub modal: u32,
    pub player_overlay: u32,
    pub divider: u32,
    pub secondary: u32,
    pub secondary_variant: u32,
    pub on_secondary: u32,
    pub focus_ring: u32,
    pub focus_background: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_tertiary: u32,
    pub text_disabled: u32,
    pub rating: u32,
    pub error: u32,
    pub warning: u32,
    pub success: u32,
    pub info: u32,
    pub torrent: u32,
    pub premium: u32,
    pub glass_top: u32,
    pub glass_mid: u32,
    pub glass_bottom: u32,
}

impl Palette {
    pub const fn white() -> Self {
        Self {
            background: C_NEUTRAL_950,
            background_elevated: C_NEUTRAL_900,
            background_card: C_NEUTRAL_850,
            surface: C_NEUTRAL_875,
            surface_variant: C_NEUTRAL_800,
            panel: C_NEUTRAL_900,
            overlay: 0xD900_0000,
            field: C_NEUTRAL_850,
            menu: C_NEUTRAL_875,
            modal: C_NEUTRAL_900,
            player_overlay: 0xCC00_0000,
            divider: C_NEUTRAL_750,
            secondary: C_NEUTRAL_100,
            secondary_variant: C_NEUTRAL_200,
            on_secondary: C_NEUTRAL_925,
            focus_ring: C_WHITE,
            focus_background: 0xFF30_3030,
            text_primary: C_WHITE,
            text_secondary: C_NEUTRAL_400,
            text_tertiary: C_NEUTRAL_600,
            text_disabled: C_NEUTRAL_700,
            rating: C_RATING,
            error: C_ERROR,
            warning: C_WARNING,
            success: C_SUCCESS,
            info: C_INFO,
            torrent: C_TORRENT,
            premium: C_PREMIUM,
            glass_top: 0xD64A_4F59,
            glass_mid: 0xCC3F_454F,
            glass_bottom: 0xC640_474F,
        }
    }

    pub const fn ocean() -> Self {
        let mut p = Self::white();
        p.background = 0xFF0D_0D0F;
        p.background_elevated = 0xFF1A_1A1E;
        p.background_card = 0xFF1A_1F24;
        p.surface = 0xFF1E_1E1E;
        p.surface_variant = C_NEUTRAL_800;
        p.panel = 0xFF16_1718;
        p.field = 0xFF22_2222;
        p.secondary = C_BLUE_500;
        p.secondary_variant = C_BLUE_700;
        p.on_secondary = C_WHITE;
        p.focus_ring = C_BLUE_300;
        p.focus_background = 0xFF1A_2D3D;
        p
    }

    pub const fn violet() -> Self {
        let mut p = Self::ocean();
        p.background_card = 0xFF1F_1A24;
        p.secondary = C_VIOLET_500;
        p.secondary_variant = C_VIOLET_700;
        p.focus_ring = C_VIOLET_300;
        p.focus_background = 0xFF2D_1A3D;
        p
    }

    pub const fn crimson() -> Self {
        let mut p = Self::white();
        p.background_card = 0xFF24_1A1A;
        p.secondary = C_RED_500;
        p.secondary_variant = C_RED_600;
        p.on_secondary = C_WHITE;
        p.focus_ring = C_RED_300;
        p.focus_background = 0xFF3D_1A1A;
        p
    }

    pub const fn emerald() -> Self {
        let mut p = Self::white();
        p.background_card = 0xFF1A_241A;
        p.secondary = C_GREEN_500;
        p.secondary_variant = C_GREEN_700;
        p.on_secondary = C_WHITE;
        p.focus_ring = C_GREEN_300;
        p.focus_background = 0xFF1A_3D1E;
        p
    }

    pub const fn amber() -> Self {
        let mut p = Self::white();
        p.background = 0xFF0F_0D0D;
        p.background_elevated = 0xFF1E_1A1A;
        p.background_card = 0xFF24_201A;
        p.secondary = C_AMBER_500;
        p.secondary_variant = C_AMBER_700;
        p.on_secondary = C_NEUTRAL_925;
        p.focus_ring = C_AMBER_300;
        p.focus_background = 0xFF3D_2D1A;
        p
    }

    pub const fn rose() -> Self {
        let mut p = Self::white();
        p.background_card = 0xFF24_1A1F;
        p.secondary = C_ROSE_500;
        p.secondary_variant = C_ROSE_700;
        p.on_secondary = C_WHITE;
        p.focus_ring = C_ROSE_300;
        p.focus_background = 0xFF3D_1A2D;
        p
    }

    pub const fn for_theme(theme: ThemeId, amoled: bool) -> Self {
        let mut p = match theme {
            ThemeId::White => Self::white(),
            ThemeId::Ocean => Self::ocean(),
            ThemeId::Violet => Self::violet(),
            ThemeId::Crimson => Self::crimson(),
            ThemeId::Emerald => Self::emerald(),
            ThemeId::Amber => Self::amber(),
            ThemeId::Rose => Self::rose(),
        };
        if amoled {
            p.background = C_BLACK;
            p.background_elevated = 0xFF0A_0A0A;
            p.background_card = 0xFF10_1010;
            p.panel = 0xFF0A_0A0A;
            p.surface = 0xFF0C_0C0C;
            p.surface_variant = 0xFF16_1616;
            p.field = 0xFF12_1212;
            p.menu = 0xFF10_1010;
            p.modal = 0xFF0A_0A0A;
        }
        p
    }
}

pub const fn alpha(color: u32, a: u8) -> u32 {
    ((color & 0x00FF_FFFF) | ((a as u32) << 24))
}

pub const fn blend(bg: u32, fg: u32, sa: u8) -> u32 {
    let a = sa as u32;
    let inv = 255u32 - a;
    let r = (((bg >> 16) & 0xFF) * inv + ((fg >> 16) & 0xFF) * a) / 255;
    let g = (((bg >> 8) & 0xFF) * inv + ((fg >> 8) & 0xFF) * a) / 255;
    let b = ((bg & 0xFF) * inv + (fg & 0xFF) * a) / 255;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}
