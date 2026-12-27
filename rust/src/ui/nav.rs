//! Screen & Navigation Manager (7-screen carousel for WIST OS v1.0.0).

use crate::drivers::display::{self, Spd2010Display};
use crate::graphics::dirty::DirtyTracker;
use crate::graphics::Framebuffer;
use crate::hal::wifi_radar::RadarState;
use crate::input::gesture::{GestureEvent, SwipeDir};
use crate::os::app::{AppAction, FaceStyle, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::ui::screens::diagnostics_screen::DiagnosticsScreen;
use crate::ui::screens::launcher::LauncherScreen;
use crate::ui::screens::motion_screen::MotionScreen;
use crate::ui::screens::radar_screen::RadarScreen;
use crate::ui::screens::settings_screen::SettingsScreen;
use crate::ui::screens::stopwatch::StopwatchScreen;
use crate::ui::screens::watch_face::WatchFaceScreen;

pub struct NavigationManager {
    active: ScreenId,
    diagnostics: DiagnosticsScreen,
    watch_face: WatchFaceScreen,
    launcher: LauncherScreen,
    stopwatch: StopwatchScreen,
    motion: MotionScreen,
    radar: RadarScreen,
    settings: SettingsScreen,
    dirty: DirtyTracker,
    needs_render: bool,
}

impl NavigationManager {
    pub fn new(initial: ScreenId) -> Self {
        Self {
            active: initial,
            diagnostics: DiagnosticsScreen::new(),
            watch_face: WatchFaceScreen::new(),
            launcher: LauncherScreen::new(),
            stopwatch: StopwatchScreen::new(),
            motion: MotionScreen::new(),
            radar: RadarScreen::new(),
            settings: SettingsScreen::new(),
            dirty: DirtyTracker::new(display::WIDTH as u16, display::HEIGHT as u16),
            needs_render: true,
        }
    }

    pub fn update_radar(&mut self, state: RadarState) {
        self.radar.update_snapshot(state);
    }

    pub fn start_countdown(&mut self, now_ms: u64) -> bool {
        self.stopwatch.start_countdown(now_ms)
    }

    pub fn take_countdown_alert(&mut self, now_ms: u64) -> bool {
        self.stopwatch.take_countdown_alert(now_ms)
    }

    pub fn finish_clock_save(&mut self, saved: bool) {
        self.settings.finish_clock_save(saved);
    }

    pub fn active_app_mut(&mut self) -> &mut dyn ScreenApp {
        match self.active {
            ScreenId::Diagnostics => &mut self.diagnostics,
            ScreenId::WatchFace => &mut self.watch_face,
            ScreenId::Launcher => &mut self.launcher,
            ScreenId::Stopwatch => &mut self.stopwatch,
            ScreenId::Motion => &mut self.motion,
            ScreenId::Radar => &mut self.radar,
            ScreenId::Settings => &mut self.settings,
        }
    }

    pub fn navigate(&mut self, target: ScreenId, ctx: &mut UiContext) {
        if target == self.active {
            return;
        }
        self.active_app_mut().on_pause();
        self.active = target;
        ctx.active_screen = target;
        self.active_app_mut().on_resume(ctx);
        self.dirty.mark_full();
        self.needs_render = true;
    }

    pub fn dispatch(&mut self, ev: &SystemEvent, ctx: &mut UiContext) -> AppAction {
        let slider_capturing =
            self.active == ScreenId::Settings && self.settings.is_capturing_drag();
        if let SystemEvent::Gesture(GestureEvent::Swipe { dir, .. }) = ev {
            if !slider_capturing {
                match dir {
                    SwipeDir::Left => {
                        if let Some(next) = self.active.next() {
                            self.navigate(next, ctx);
                            return AppAction::Navigate(next);
                        }
                    }
                    SwipeDir::Right => {
                        if let Some(prev) = self.active.prev() {
                            self.navigate(prev, ctx);
                            return AppAction::Navigate(prev);
                        }
                    }
                    _ => {}
                }
            }
        }

        let action = self.active_app_mut().on_event(ev, ctx);
        match action {
            AppAction::Navigate(target) => self.navigate(target, ctx),
            AppAction::RequestFullRedraw => {
                self.dirty.mark_full();
                self.needs_render = true;
            }
            AppAction::SetBacklight(bl) => {
                ctx.backlight_pct = bl;
                self.needs_render = true;
            }
            AppAction::CycleAutoDim => {
                ctx.auto_dim_s = match ctx.auto_dim_s {
                    15 => 30,
                    30 => 60,
                    60 => 0,
                    _ => 15,
                };
                self.needs_render = true;
            }
            AppAction::ToggleFaceStyle => {
                ctx.face_style = match ctx.face_style {
                    FaceStyle::Digital => FaceStyle::Analog,
                    FaceStyle::Analog => FaceStyle::Digital,
                };
                self.needs_render = true;
            }
            AppAction::ToggleRaiseToWake => {
                ctx.raise_to_wake = !ctx.raise_to_wake;
                self.needs_render = true;
            }
            AppAction::ToggleSound => {
                ctx.sound_on = !ctx.sound_on;
                self.needs_render = true;
            }
            AppAction::ToggleUiTelemetry => {
                ctx.ui_telemetry_on = !ctx.ui_telemetry_on;
                self.needs_render = true;
            }
            AppAction::SetClock(_)
            | AppAction::PlayChime
            | AppAction::PlayTick
            | AppAction::ListenForTimer
            | AppAction::MediaControl
            | AppAction::StartRadarScan
            | AppAction::ResetSteps
            | AppAction::SleepNow
            | AppAction::None => {
                self.needs_render = true;
            }
        }
        action
    }

    pub fn tick(&mut self, ctx: &UiContext) {
        if self.active_app_mut().on_tick(ctx) {
            self.needs_render = true;
        }
    }

    pub fn render_and_flush(
        &mut self,
        disp: &mut Spd2010Display,
        fb: &mut Framebuffer,
        ctx: &UiContext,
    ) -> Option<u64> {
        if !self.needs_render {
            return None;
        }
        self.needs_render = false;
        let dirty = &mut self.dirty;
        match self.active {
            ScreenId::Diagnostics => self.diagnostics.on_render(fb, dirty, ctx),
            ScreenId::WatchFace => self.watch_face.on_render(fb, dirty, ctx),
            ScreenId::Launcher => self.launcher.on_render(fb, dirty, ctx),
            ScreenId::Stopwatch => self.stopwatch.on_render(fb, dirty, ctx),
            ScreenId::Motion => self.motion.on_render(fb, dirty, ctx),
            ScreenId::Radar => self.radar.on_render(fb, dirty, ctx),
            ScreenId::Settings => self.settings.on_render(fb, dirty, ctx),
        }
        if self.dirty.is_empty() {
            return None;
        }

        let mut total_ms = 0u64;
        if self.dirty.is_full() {
            if let Ok(ms) = disp.flush_framebuffer(fb) {
                total_ms = ms;
            }
        } else {
            for r in self.dirty.rects() {
                if let Ok(ms) = disp.blit_region(r.x as u16, r.y as u16, r.w, r.h, fb) {
                    total_ms += ms;
                }
            }
        }
        self.dirty.clear();
        Some(total_ms)
    }
}
