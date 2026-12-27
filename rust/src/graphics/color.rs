//! RGB565 color representation and standard palette constants.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb565(pub u16);

impl Rgb565 {
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        let r5 = (r as u16 >> 3) & 0x1F;
        let g6 = (g as u16 >> 2) & 0x3F;
        let b5 = (b as u16 >> 3) & 0x1F;
        Self((r5 << 11) | (g6 << 5) | b5)
    }

    #[inline]
    pub const fn to_be_bytes(self) -> [u8; 2] {
        self.0.to_be_bytes()
    }

    pub const BLACK: Self = Self(0x0000);
    pub const WHITE: Self = Self(0xFFFF);
    pub const RED: Self = Self(0xF800);
    pub const GREEN: Self = Self(0x07E0);
    pub const BLUE: Self = Self(0x001F);
    pub const CYAN: Self = Self(0x07FF);
    pub const YELLOW: Self = Self(0xFFE0);
    pub const MAGENTA: Self = Self(0xF81F);
    pub const DARK_GREY: Self = Self::from_rgb(48, 48, 56);
    pub const SURFACE: Self = Self::from_rgb(24, 28, 36);
    pub const SURFACE_ALT: Self = Self::from_rgb(34, 40, 52);
    pub const MUTED: Self = Self::from_rgb(130, 140, 158);
    pub const AMBER: Self = Self::from_rgb(255, 168, 0);
}
