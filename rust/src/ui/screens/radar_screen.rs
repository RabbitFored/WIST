//! Fox Mode Wi-Fi Radar screen (Index 5): opt-in non-blocking AP scanner.

use crate::graphics::dirty::{DirtyTracker, Rect};
use crate::graphics::Framebuffer;
use crate::graphics::{
    antialias::rounded_rect,
    typography::{LABEL, SMALL},
};
use crate::hal::wifi_radar::RadarState;
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_page_dots};

const BTN_SCAN: Rect = Rect::new(136, 304, 140, 36);

pub struct RadarScreen {
    snapshot: RadarState,
    full_dirty: bool,
}

impl RadarScreen {
    pub fn new() -> Self {
        Self {
            snapshot: RadarState::Idle,
            full_dirty: true,
        }
    }

    pub fn update_snapshot(&mut self, state: RadarState) {
        if state != self.snapshot {
            self.full_dirty = true;
            self.snapshot = state;
        }
    }
}

impl ScreenApp for RadarScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Radar
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        self.full_dirty = true;
    }

    fn on_event(&mut self, ev: &SystemEvent, _ctx: &UiContext) -> AppAction {
        if let SystemEvent::Gesture(GestureEvent::Tap { x, y, .. }) = ev {
            if BTN_SCAN.contains(*x as i32, *y as i32) {
                self.full_dirty = true;
                return AppAction::StartRadarScan;
            }
        }
        AppAction::None
    }

    fn on_tick(&mut self, _ctx: &UiContext) -> bool {
        self.full_dirty
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, _ctx: &UiContext) {
        let scanning = self.snapshot == RadarState::Scanning;
        fb.clear(theme::BG);
        draw_bezel_frame(
            fb,
            if scanning {
                theme::HIGHLIGHT
            } else {
                theme::ACCENT
            },
        );
        draw_header(fb, "WIFI RADAR");

        match &self.snapshot {
            RadarState::Scanning => LABEL.centered(fb, 202, "SCANNING...", theme::HIGHLIGHT),
            RadarState::Failed(error) => {
                LABEL.centered(fb, 194, error, theme::WARN);
                LABEL.centered(fb, 222, "TAP SCAN TO RETRY", theme::MUTED);
            }
            RadarState::Idle => LABEL.centered(fb, 194, "TAP SCAN BELOW", theme::MUTED),
            RadarState::Complete(aps) if aps.is_empty() => {
                LABEL.centered(fb, 194, "NO NETWORKS FOUND", theme::MUTED);
            }
            RadarState::Complete(aps) => {
                let mut y = 84;
                for ap in aps {
                    let color = if ap.rssi > -70 {
                        theme::OK
                    } else if ap.rssi > -85 {
                        theme::HIGHLIGHT
                    } else {
                        theme::WARN
                    };
                    rounded_rect(fb, 58, y, 296, 30, 6, theme::SURFACE);
                    let name = LABEL.fitted(&ap.ssid, 185);
                    LABEL.draw(fb, 68, y + 22, &name, color);
                    let rssi_str = format!("{} dBm", ap.rssi);
                    SMALL.draw(
                        fb,
                        344 - SMALL.width(&rssi_str),
                        y + 20,
                        &rssi_str,
                        theme::TEXT,
                    );
                    y += 35;
                }
            }
        }

        rounded_rect(
            fb,
            BTN_SCAN.x as i32,
            BTN_SCAN.y as i32,
            BTN_SCAN.w as i32,
            BTN_SCAN.h as i32,
            16,
            if scanning {
                theme::SURFACE_ALT
            } else {
                theme::ACCENT
            },
        );
        LABEL.centered(
            fb,
            329,
            if scanning { "BUSY" } else { "SCAN" },
            if scanning { theme::MUTED } else { theme::BG },
        );

        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
        dirty.mark_full();
        self.full_dirty = false;
    }

    fn on_pause(&mut self) {}
}
