//! Semantic theme tokens and round 412x412 safe-area constants.

use crate::drivers::display;
use crate::graphics::color::Rgb565;

pub const SCREEN_W: i32 = display::WIDTH as i32;
pub const SCREEN_H: i32 = display::HEIGHT as i32;
pub const CENTER_X: i32 = SCREEN_W / 2;
pub const CENTER_Y: i32 = SCREEN_H / 2;
pub const BEZEL_RADIUS: i32 = 200;
pub const SAFE_RADIUS: i32 = 178;

pub const BG: Rgb565 = Rgb565::BLACK;
pub const SURFACE: Rgb565 = Rgb565::SURFACE;
pub const SURFACE_ALT: Rgb565 = Rgb565::SURFACE_ALT;
pub const BORDER: Rgb565 = Rgb565::DARK_GREY;
pub const ACCENT: Rgb565 = Rgb565::CYAN;
pub const HIGHLIGHT: Rgb565 = Rgb565::AMBER;
pub const OK: Rgb565 = Rgb565::GREEN;
pub const WARN: Rgb565 = Rgb565::RED;
pub const TEXT: Rgb565 = Rgb565::WHITE;
pub const MUTED: Rgb565 = Rgb565::MUTED;

pub const PAGE_DOTS_Y: i32 = 378;
