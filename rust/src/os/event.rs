//! Central bounded ring-buffer event dispatcher for WIST OS P0.5.
//! Zero heap allocation during push/pop.

use crate::input::gesture::GestureEvent;

pub const EVENT_QUEUE_CAP: usize = 32;

/// Reserved lightweight event envelope for future MANDEVILLA / HEIMDALL services.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceEvent {
    Notification { id: u16, code: u16 },
    SyncState { connected: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerEvent {
    Wake,
    Dim,
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    Gesture(GestureEvent),
    Heartbeat { seq: u64, uptime_s: u64 },
    Power(PowerEvent),
    Service(ServiceEvent),
}

pub struct EventQueue {
    buf: [Option<SystemEvent>; EVENT_QUEUE_CAP],
    head: usize,
    tail: usize,
    len: usize,
    pub dropped: u32,
}

impl EventQueue {
    pub const fn new() -> Self {
        Self {
            buf: [None; EVENT_QUEUE_CAP],
            head: 0,
            tail: 0,
            len: 0,
            dropped: 0,
        }
    }

    pub fn push(&mut self, ev: SystemEvent) -> bool {
        if self.len >= EVENT_QUEUE_CAP {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.buf[self.tail] = Some(ev);
        self.tail = (self.tail + 1) % EVENT_QUEUE_CAP;
        self.len += 1;
        true
    }

    pub fn pop(&mut self) -> Option<SystemEvent> {
        if self.len == 0 {
            return None;
        }
        let ev = self.buf[self.head].take();
        self.head = (self.head + 1) % EVENT_QUEUE_CAP;
        self.len -= 1;
        ev
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_and_overflow_accounting() {
        let mut q = EventQueue::new();
        for i in 0..EVENT_QUEUE_CAP {
            assert!(q.push(SystemEvent::Heartbeat { seq: i as u64, uptime_s: i as u64 }));
        }
        assert!(!q.push(SystemEvent::Heartbeat { seq: 99, uptime_s: 99 }));
        assert_eq!(q.dropped, 1);
        assert_eq!(q.pop(), Some(SystemEvent::Heartbeat { seq: 0, uptime_s: 0 }));
        assert_eq!(q.len(), EVENT_QUEUE_CAP - 1);
    }
}
