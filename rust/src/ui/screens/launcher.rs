//! App Launcher screen (Index 2): 6-tile grid (WATCH, TIMER, MOTION, RADAR, SET, DIAG).

use crate::graphics::dirty::DirtyTracker;
use crate::graphics::Framebuffer;
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_page_dots, IconTile};

pub struct LauncherScreen {
    tiles: [IconTile; 6],
    full_dirty: bool,
    dirty_tile: Option<usize>,
}

impl LauncherScreen {
    pub const fn new() -> Self {
        Self {
            tiles: [
                IconTile::new(68, 86, 128, 76, "WATCH", theme::ACCENT, ScreenId::WatchFace),
                IconTile::new(
                    216,
                    86,
                    128,
                    76,
                    "TIMER",
                    theme::HIGHLIGHT,
                    ScreenId::Stopwatch,
                ),
                IconTile::new(68, 174, 128, 76, "MOTION", theme::OK, ScreenId::Motion),
                IconTile::new(216, 174, 128, 76, "RADAR", theme::ACCENT, ScreenId::Radar),
                IconTile::new(68, 262, 128, 76, "SET", theme::MUTED, ScreenId::Settings),
                IconTile::new(216, 262, 128, 76, "DIAG", theme::OK, ScreenId::Diagnostics),
            ],
            full_dirty: true,
            dirty_tile: None,
        }
    }

    fn hit_tile(&self, x: u16, y: u16) -> Option<usize> {
        self.tiles
            .iter()
            .position(|t| t.rect.contains(x as i32, y as i32))
    }
}

impl ScreenApp for LauncherScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Launcher
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        for t in self.tiles.iter_mut() {
            t.pressed = false;
        }
        self.full_dirty = true;
        self.dirty_tile = None;
    }

    fn on_event(&mut self, ev: &SystemEvent, _ctx: &UiContext) -> AppAction {
        if let SystemEvent::Gesture(g) = ev {
            match *g {
                GestureEvent::Down { x, y } => {
                    if let Some(idx) = self.hit_tile(x, y) {
                        self.tiles[idx].pressed = true;
                        self.dirty_tile = Some(idx);
                    }
                }
                GestureEvent::Tap { x, y, .. } => {
                    for t in self.tiles.iter_mut() {
                        t.pressed = false;
                    }
                    if let Some(idx) = self.hit_tile(x, y) {
                        return AppAction::Navigate(self.tiles[idx].target);
                    }
                }
                GestureEvent::Drag { .. }
                | GestureEvent::DragEnd { .. }
                | GestureEvent::LongPress { .. } => {
                    for (i, t) in self.tiles.iter_mut().enumerate() {
                        if t.pressed {
                            t.pressed = false;
                            self.dirty_tile = Some(i);
                        }
                    }
                }
                _ => {}
            }
        }
        AppAction::None
    }

    fn on_tick(&mut self, _ctx: &UiContext) -> bool {
        self.dirty_tile.is_some()
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, _ctx: &UiContext) {
        if self.full_dirty {
            fb.clear(theme::BG);
            draw_bezel_frame(fb, theme::BORDER);
            draw_header(fb, "APPS");
            for tile in self.tiles.iter() {
                tile.draw(fb);
            }
            draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
            dirty.mark_full();
            self.full_dirty = false;
            self.dirty_tile = None;
            return;
        }

        if let Some(idx) = self.dirty_tile.take() {
            let tile = &self.tiles[idx];
            tile.draw(fb);
            dirty.mark(tile.rect);
        }
    }

    fn on_pause(&mut self) {}
}
