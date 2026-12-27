//! Application lifecycle contract and shared read-only UI context for WIST OS v1.0.0.

use crate::graphics::dirty::DirtyTracker;
use crate::graphics::Framebuffer;
use crate::os::clock::{ClockDateTime, ClockState};
use crate::os::event::SystemEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceStyle {
    Digital,
    Analog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenId {
    Diagnostics = 0,
    WatchFace = 1,
    Launcher = 2,
    Stopwatch = 3,
    Motion = 4,
    Radar = 5,
    Settings = 6,
}

impl ScreenId {
    pub const ALL: [ScreenId; 7] = [
        ScreenId::Diagnostics,
        ScreenId::WatchFace,
        ScreenId::Launcher,
        ScreenId::Stopwatch,
        ScreenId::Motion,
        ScreenId::Radar,
        ScreenId::Settings,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn prev(self) -> Option<ScreenId> {
        match self {
            ScreenId::Diagnostics => None,
            ScreenId::WatchFace => Some(ScreenId::Diagnostics),
            ScreenId::Launcher => Some(ScreenId::WatchFace),
            ScreenId::Stopwatch => Some(ScreenId::Launcher),
            ScreenId::Motion => Some(ScreenId::Stopwatch),
            ScreenId::Radar => Some(ScreenId::Motion),
            ScreenId::Settings => Some(ScreenId::Radar),
        }
    }

    pub const fn next(self) -> Option<ScreenId> {
        match self {
            ScreenId::Diagnostics => Some(ScreenId::WatchFace),
            ScreenId::WatchFace => Some(ScreenId::Launcher),
            ScreenId::Launcher => Some(ScreenId::Stopwatch),
            ScreenId::Stopwatch => Some(ScreenId::Motion),
            ScreenId::Motion => Some(ScreenId::Radar),
            ScreenId::Radar => Some(ScreenId::Settings),
            ScreenId::Settings => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaState {
    #[default]
    Idle,
    Pairing,
    Connected,
    Failed,
}

/// Immutable telemetry/system snapshot passed to screens on render & events.
#[derive(Debug, Clone, Copy)]
pub struct UiContext {
    pub uptime_ms: u64,
    pub uptime_s: u64,
    pub heartbeat: u64,
    pub heap_free: u32,
    pub internal_free: u32,
    pub psram_free: u32,
    pub backlight_pct: u8,
    pub auto_dim_s: u16,
    pub face_style: FaceStyle,
    pub raise_to_wake: bool,
    pub sound_on: bool,
    pub ui_telemetry_on: bool,
    pub clock: ClockState,
    pub imu_ready: bool,
    pub accel_g: [f32; 3],
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub steps: u32,
    pub step_goal: u32,
    pub battery_mv: u16,
    pub battery_pct: u8,
    pub nvs_ok: bool,
    pub audio_ready: bool,
    pub voice_status: &'static str,
    pub media_state: MediaState,
    pub touch_irqs: u32,
    pub touch_events: u32,
    pub touch_bad_pkt: u32,
    pub touch_i2c_errs: u32,
    pub last_flush_ms: u64,
    pub dropped_events: u32,
    pub usb_drop_lines: u32,
    pub active_screen: ScreenId,
    pub toast_alpha: i32,
}

impl Default for UiContext {
    fn default() -> Self {
        Self {
            uptime_ms: 0,
            uptime_s: 0,
            heartbeat: 0,
            heap_free: 0,
            internal_free: 0,
            psram_free: 0,
            backlight_pct: 40,
            auto_dim_s: 30,
            face_style: FaceStyle::Digital,
            raise_to_wake: true,
            sound_on: true,
            ui_telemetry_on: true,
            clock: ClockState::Unavailable,
            imu_ready: false,
            accel_g: [0.0, 0.0, -1.0],
            tilt_x: 0.0,
            tilt_y: 0.0,
            steps: 0,
            step_goal: 6_000,
            battery_mv: 0,
            battery_pct: 0,
            nvs_ok: false,
            audio_ready: false,
            voice_status: "",
            media_state: MediaState::Idle,
            touch_irqs: 0,
            touch_events: 0,
            touch_bad_pkt: 0,
            touch_i2c_errs: 0,
            last_flush_ms: 0,
            dropped_events: 0,
            usb_drop_lines: 0,
            active_screen: ScreenId::WatchFace,
            toast_alpha: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppAction {
    None,
    Navigate(ScreenId),
    SetBacklight(u8),
    SetClock(ClockDateTime),
    CycleAutoDim,
    ToggleFaceStyle,
    ToggleRaiseToWake,
    ToggleSound,
    ToggleUiTelemetry,
    PlayChime,
    PlayTick,
    StartRadarScan,
    ListenForTimer,
    MediaControl,
    ResetSteps,
    SleepNow,
    RequestFullRedraw,
}

pub trait ScreenApp {
    fn id(&self) -> ScreenId;
    fn on_resume(&mut self, ctx: &UiContext);
    fn on_event(&mut self, ev: &SystemEvent, ctx: &UiContext) -> AppAction;
    fn on_tick(&mut self, ctx: &UiContext) -> bool;
    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext);
    fn on_pause(&mut self);
}
