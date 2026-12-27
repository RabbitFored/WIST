//! Pure, host-testable gesture recognizer for WIST OS P0.5.
//!
//! Recognizes: Tap, LongPress, Drag, DragEnd, and Swipe (Left/Right/Up/Down).

use crate::input::touch_input::RawTouchEvent;

pub const DRAG_THRESHOLD_PX: i32 = 12;
pub const LONG_PRESS_MS: u64 = 550;
pub const SWIPE_MIN_DIST_PX: i32 = 64;
pub const SWIPE_MIN_VEL_PX_S: i32 = 420;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureEvent {
    Down {
        x: u16,
        y: u16,
    },
    Tap {
        x: u16,
        y: u16,
        duration_ms: u64,
    },
    LongPress {
        x: u16,
        y: u16,
    },
    Drag {
        start_x: u16,
        start_y: u16,
        x: u16,
        y: u16,
        dx: i16,
        dy: i16,
    },
    DragEnd {
        x: u16,
        y: u16,
    },
    Swipe {
        dir: SwipeDir,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        velocity_px_s: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Pressed {
        start_x: u16,
        start_y: u16,
        start_ms: u64,
        last_x: u16,
        last_y: u16,
    },
    LongPressFired {
        start_x: u16,
        start_y: u16,
        last_x: u16,
        last_y: u16,
    },
    Dragging {
        start_x: u16,
        start_y: u16,
        start_ms: u64,
        last_x: u16,
        last_y: u16,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct GestureRecognizer {
    state: State,
    wake_contact: bool,
}

impl GestureRecognizer {
    pub const fn new() -> Self {
        Self { state: State::Idle, wake_contact: false }
    }

    pub fn consume_wake_contact(&mut self) {
        self.state = State::Idle;
        self.wake_contact = true;
    }

    pub fn on_touch(&mut self, ev: RawTouchEvent) -> Option<GestureEvent> {
        if self.wake_contact {
            if matches!(ev, RawTouchEvent::Up { .. } | RawTouchEvent::Cancel { .. }) {
                self.wake_contact = false;
            }
            return None;
        }
        match ev {
            RawTouchEvent::Down { x, y, t_ms, .. } => {
                self.state = State::Pressed {
                    start_x: x,
                    start_y: y,
                    start_ms: t_ms,
                    last_x: x,
                    last_y: y,
                };
                Some(GestureEvent::Down { x, y })
            }
            RawTouchEvent::Move { x, y, .. } => match self.state {
                State::Idle => None,
                State::Pressed {
                    start_x,
                    start_y,
                    start_ms,
                    last_x,
                    last_y,
                } => {
                    let dist_x = (x as i32 - start_x as i32).abs();
                    let dist_y = (y as i32 - start_y as i32).abs();
                    if dist_x >= DRAG_THRESHOLD_PX || dist_y >= DRAG_THRESHOLD_PX {
                        let dx = (x as i32 - last_x as i32) as i16;
                        let dy = (y as i32 - last_y as i32) as i16;
                        self.state = State::Dragging {
                            start_x,
                            start_y,
                            start_ms,
                            last_x: x,
                            last_y: y,
                        };
                        Some(GestureEvent::Drag {
                            start_x,
                            start_y,
                            x,
                            y,
                            dx,
                            dy,
                        })
                    } else {
                        self.state = State::Pressed {
                            start_x,
                            start_y,
                            start_ms,
                            last_x: x,
                            last_y: y,
                        };
                        None
                    }
                }
                State::LongPressFired {
                    start_x,
                    start_y,
                    last_x,
                    last_y,
                } => {
                    let dist_x = (x as i32 - start_x as i32).abs();
                    let dist_y = (y as i32 - start_y as i32).abs();
                    if dist_x >= DRAG_THRESHOLD_PX + 4 || dist_y >= DRAG_THRESHOLD_PX + 4 {
                        let dx = (x as i32 - last_x as i32) as i16;
                        let dy = (y as i32 - last_y as i32) as i16;
                        self.state = State::Dragging {
                            start_x,
                            start_y,
                            start_ms: 0,
                            last_x: x,
                            last_y: y,
                        };
                        Some(GestureEvent::Drag {
                            start_x,
                            start_y,
                            x,
                            y,
                            dx,
                            dy,
                        })
                    } else {
                        None
                    }
                }
                State::Dragging {
                    start_x,
                    start_y,
                    start_ms,
                    last_x,
                    last_y,
                } => {
                    let dx = (x as i32 - last_x as i32) as i16;
                    let dy = (y as i32 - last_y as i32) as i16;
                    self.state = State::Dragging {
                        start_x,
                        start_y,
                        start_ms,
                        last_x: x,
                        last_y: y,
                    };
                    Some(GestureEvent::Drag {
                        start_x,
                        start_y,
                        x,
                        y,
                        dx,
                        dy,
                    })
                }
            },
            RawTouchEvent::Up { x, y, t_ms, .. } => {
                let prev = self.state;
                self.state = State::Idle;
                match prev {
                    State::Pressed {
                        start_x,
                        start_y,
                        start_ms,
                        ..
                    } => Some(GestureEvent::Tap {
                        x: start_x,
                        y: start_y,
                        duration_ms: t_ms.saturating_sub(start_ms),
                    }),
                    State::LongPressFired { .. } => None,
                    State::Dragging {
                        start_x,
                        start_y,
                        start_ms,
                        ..
                    } => {
                        let dx = x as i32 - start_x as i32;
                        let dy = y as i32 - start_y as i32;
                        let adx = dx.abs();
                        let ady = dy.abs();
                        let dt_ms = if start_ms > 0 {
                            t_ms.saturating_sub(start_ms).max(1)
                        } else {
                            500
                        };
                        let dom = adx.max(ady);
                        let orth = adx.min(ady);
                        let vel_px_s = (dom * 1000) / (dt_ms as i32);

                        let is_dominant = orth == 0 || dom * 10 >= orth * 14;
                        if is_dominant && (dom >= SWIPE_MIN_DIST_PX || vel_px_s >= SWIPE_MIN_VEL_PX_S) {
                            let dir = if adx >= ady {
                                if dx < 0 {
                                    SwipeDir::Left
                                } else {
                                    SwipeDir::Right
                                }
                            } else if dy < 0 {
                                SwipeDir::Up
                            } else {
                                SwipeDir::Down
                            };
                            Some(GestureEvent::Swipe {
                                dir,
                                start_x,
                                start_y,
                                end_x: x,
                                end_y: y,
                                velocity_px_s: vel_px_s,
                            })
                        } else {
                            Some(GestureEvent::DragEnd { x, y })
                        }
                    }
                    State::Idle => None,
                }
            }
            RawTouchEvent::Cancel { .. } => {
                self.state = State::Idle;
                None
            }
        }
    }

    /// Periodic timer hook to fire `LongPress` once after `LONG_PRESS_MS`.
    pub fn on_tick(&mut self, now_ms: u64) -> Option<GestureEvent> {
        if let State::Pressed {
            start_x,
            start_y,
            start_ms,
            last_x,
            last_y,
        } = self.state
        {
            if now_ms.saturating_sub(start_ms) >= LONG_PRESS_MS {
                self.state = State::LongPressFired {
                    start_x,
                    start_y,
                    last_x,
                    last_y,
                };
                return Some(GestureEvent::LongPress {
                    x: start_x,
                    y: start_y,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_contact_ignores_motion_hold_and_release_or_cancel() {
        let down = RawTouchEvent::Down { id: 0, x: 100, y: 100, t_ms: 100 };
        let up = RawTouchEvent::Up { id: 0, x: 200, y: 100, t_ms: 900 };
        for terminal in [up, RawTouchEvent::Cancel { id: 0, t_ms: 900 }] {
            let mut gr = GestureRecognizer::new();
            gr.consume_wake_contact();
            assert_eq!(gr.on_touch(down), None);
            assert_eq!(gr.on_tick(800), None);
            assert_eq!(gr.on_touch(RawTouchEvent::Move { id: 0, x: 200, y: 100, t_ms: 850 }), None);
            assert_eq!(gr.on_touch(terminal), None);
            assert!(matches!(gr.on_touch(down), Some(GestureEvent::Down { .. })));
            assert!(matches!(gr.on_touch(up), Some(GestureEvent::Tap { .. })));
        }
    }

    #[test]
    fn recognizes_tap() {
        let mut gr = GestureRecognizer::new();
        assert_eq!(
            gr.on_touch(RawTouchEvent::Down { id: 0, x: 100, y: 100, t_ms: 0 }),
            Some(GestureEvent::Down { x: 100, y: 100 })
        );
        assert_eq!(
            gr.on_touch(RawTouchEvent::Up { id: 0, x: 104, y: 102, t_ms: 120 }),
            Some(GestureEvent::Tap { x: 100, y: 100, duration_ms: 120 })
        );
    }

    #[test]
    fn recognizes_long_press_and_suppresses_tap() {
        let mut gr = GestureRecognizer::new();
        gr.on_touch(RawTouchEvent::Down { id: 0, x: 200, y: 200, t_ms: 100 });
        assert_eq!(gr.on_tick(500), None);
        assert_eq!(gr.on_tick(660), Some(GestureEvent::LongPress { x: 200, y: 200 }));
        assert_eq!(
            gr.on_touch(RawTouchEvent::Up { id: 0, x: 200, y: 200, t_ms: 800 }),
            None
        );
    }

    #[test]
    fn recognizes_swipe_left() {
        let mut gr = GestureRecognizer::new();
        gr.on_touch(RawTouchEvent::Down { id: 0, x: 300, y: 200, t_ms: 0 });
        assert!(matches!(
            gr.on_touch(RawTouchEvent::Move { id: 0, x: 250, y: 202, t_ms: 50 }),
            Some(GestureEvent::Drag { .. })
        ));
        match gr.on_touch(RawTouchEvent::Up { id: 0, x: 180, y: 205, t_ms: 140 }) {
            Some(GestureEvent::Swipe { dir: SwipeDir::Left, .. }) => {}
            other => panic!("expected Swipe Left, got {other:?}"),
        }
    }

    #[test]
    fn short_drag_emits_drag_end() {
        let mut gr = GestureRecognizer::new();
        gr.on_touch(RawTouchEvent::Down { id: 0, x: 100, y: 100, t_ms: 0 });
        gr.on_touch(RawTouchEvent::Move { id: 0, x: 120, y: 100, t_ms: 200 });
        assert_eq!(
            gr.on_touch(RawTouchEvent::Up { id: 0, x: 125, y: 100, t_ms: 600 }),
            Some(GestureEvent::DragEnd { x: 125, y: 100 })
        );
    }
}
