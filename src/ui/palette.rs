use crate::storage::Theme;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: u32,
    pub rail: u32,
    pub card: u32,
    pub raised: u32,
    pub line: u32,
    pub ink: u32,
    pub muted: u32,
    pub quiet: u32,
    pub button: u32,
    pub on_button: u32,
    pub button_hover: u32,
    pub wash: u32,
    pub accent: u32,
    pub warning: u32,
    pub canvas: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Theme::Dark.palette()
    }
}

impl Theme {
    pub(super) fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette {
                bg: 0x191a20,
                rail: 0x121318,
                card: 0x22232b,
                raised: 0x30313b,
                line: 0x3c3e48,
                ink: 0xf6f6f9,
                muted: 0xb9bbc7,
                quiet: 0x9b9eae,
                button: super::GOLD,
                on_button: 0x282218,
                button_hover: 0xffde90,
                wash: 0x393126,
                accent: super::GOLD,
                warning: 0xff998f,
                canvas: 0x0f1015,
            },
            Self::Light => Palette {
                bg: 0xf8f8fb,
                rail: 0xeeeef4,
                card: 0xffffff,
                raised: 0xf1f1f6,
                line: 0xd8d9e3,
                ink: 0x1b1b25,
                muted: 0x505369,
                quiet: 0x64667a,
                button: 0xffc553,
                on_button: 0x282218,
                button_hover: 0xffd57b,
                wash: 0xffedc4,
                accent: 0x875000,
                warning: 0xb1372c,
                canvas: 0xd7d8e1,
            },
        }
    }

    pub(crate) fn caption(self) -> i32 {
        // The DWM caption color attribute takes a COLORREF (BGR).
        (self.palette().bg.swap_bytes() >> 8) as i32
    }
}
