//! Read-only Diagnostics screen (Fox Mode, Index 0) — v1.0.0.

use crate::graphics::dirty::DirtyTracker;
use crate::graphics::typography::SMALL;
use crate::graphics::Framebuffer;
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_list_row, draw_page_dots};

pub struct DiagnosticsScreen {
    full_dirty: bool,
    last_refresh_s: u64,
}

impl DiagnosticsScreen {
    pub const fn new() -> Self {
        Self {
            full_dirty: true,
            last_refresh_s: u64::MAX,
        }
    }
}

impl ScreenApp for DiagnosticsScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Diagnostics
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        self.full_dirty = true;
        self.last_refresh_s = u64::MAX;
    }

    fn on_event(&mut self, ev: &SystemEvent, _ctx: &UiContext) -> AppAction {
        if let SystemEvent::Gesture(GestureEvent::Tap { .. }) = ev {
            self.full_dirty = true;
            return AppAction::RequestFullRedraw;
        }
        AppAction::None
    }

    fn on_tick(&mut self, ctx: &UiContext) -> bool {
        ctx.uptime_s / 2 != self.last_refresh_s / 2
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext) {
        if self.full_dirty || (ctx.uptime_s / 2 != self.last_refresh_s / 2) {
            fb.clear(theme::BG);
            draw_bezel_frame(fb, theme::OK);
            draw_header(fb, "DIAGNOSTICS");

            let heap_kb = format!("{} KB", ctx.heap_free / 1024);
            let psram_mb = format!(
                "{}.{} MB",
                ctx.psram_free / 1_048_576,
                ((ctx.psram_free % 1_048_576) * 10) / 1_048_576
            );
            let bat_str = if ctx.battery_mv > 0 {
                format!("{}% {}mV", ctx.battery_pct, ctx.battery_mv)
            } else {
                "N/A".to_string()
            };
            let touch_str = format!(
                "{}/{} B:{}",
                ctx.touch_irqs, ctx.touch_events, ctx.touch_bad_pkt
            );
            let imu_str = if ctx.imu_ready {
                format!(
                    "{:.1} {:.1} {:.1}",
                    ctx.accel_g[0], ctx.accel_g[1], ctx.accel_g[2]
                )
            } else {
                "OFF".to_string()
            };
            let drop_str = format!("E:{} U:{}", ctx.dropped_events, ctx.usb_drop_lines);

            draw_list_row(fb, 84, "HEAP", &heap_kb, theme::TEXT);
            draw_list_row(fb, 120, "PSRAM", &psram_mb, theme::ACCENT);
            draw_list_row(
                fb,
                156,
                "BATT",
                &bat_str,
                if ctx.battery_pct >= 20 {
                    theme::OK
                } else {
                    theme::HIGHLIGHT
                },
            );
            draw_list_row(
                fb,
                192,
                "TOUCH",
                &touch_str,
                if ctx.touch_bad_pkt == 0 {
                    theme::OK
                } else {
                    theme::WARN
                },
            );
            draw_list_row(
                fb,
                228,
                "IMU G",
                &imu_str,
                if ctx.imu_ready {
                    theme::OK
                } else {
                    theme::WARN
                },
            );
            draw_list_row(
                fb,
                264,
                "DROPS",
                &drop_str,
                if ctx.dropped_events == 0 && ctx.usb_drop_lines == 0 {
                    theme::OK
                } else {
                    theme::WARN
                },
            );

            SMALL.centered(
                fb,
                320,
                if ctx.nvs_ok {
                    "V1.0.0  NVS:OK"
                } else {
                    "V1.0.0  TAP REFRESH"
                },
                if ctx.nvs_ok { theme::OK } else { theme::MUTED },
            );
            draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
            dirty.mark_full();
            self.full_dirty = false;
            self.last_refresh_s = ctx.uptime_s;
        }
    }

    fn on_pause(&mut self) {}
}
