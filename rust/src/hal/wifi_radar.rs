//! User-initiated Wi-Fi Radar with one background scan at a time.

use std::io;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "espidf")]
mod radio;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApEntry {
    pub ssid: String,
    pub rssi: i8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RadarState {
    #[default]
    Idle,
    Scanning,
    Complete(Vec<ApEntry>),
    Failed(&'static str),
}

type SharedState = Arc<Mutex<RadarState>>;
type ScanResult = Result<Vec<ApEntry>, &'static str>;

pub struct WifiRadar {
    state: SharedState,
    #[cfg(target_os = "espidf")]
    radio: Arc<Mutex<radio::Radio>>,
}

impl WifiRadar {
    pub fn new() -> Self {
        Self {
            state: Arc::default(),
            #[cfg(target_os = "espidf")]
            radio: Arc::default(),
        }
    }

    pub fn snapshot(&self) -> RadarState {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    #[cfg(target_os = "espidf")]
    pub fn start_scan(&self) -> bool {
        let radio = Arc::clone(&self.radio);
        self.queue_scan(|state| {
            std::thread::Builder::new()
                .name("wist_radar".into())
                .stack_size(6144)
                .spawn(move || {
                    let result = radio.lock().unwrap_or_else(|err| err.into_inner()).scan();
                    Self::finish(&state, result);
                })
                .map(|_| ())
        })
    }

    fn queue_scan(&self, launch: impl FnOnce(SharedState) -> io::Result<()>) -> bool {
        {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            if *state == RadarState::Scanning {
                return false;
            }
            *state = RadarState::Scanning;
        }

        if launch(Arc::clone(&self.state)).is_err() {
            Self::finish(&self.state, Err("SCAN WORKER FAILED"));
            return false;
        }
        true
    }

    fn finish(state: &SharedState, result: ScanResult) {
        *state.lock().unwrap_or_else(|err| err.into_inner()) = match result {
            Ok(aps) => RadarState::Complete(aps),
            Err(error) => RadarState::Failed(error),
        };
    }
}

fn ssid_label(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    if end == 0 {
        return "HIDDEN".into();
    }
    let name = String::from_utf8_lossy(&bytes[..end]);
    if name.chars().count() <= 14 {
        return name.into_owned();
    }
    let mut label: String = name.chars().take(12).collect();
    label.push_str("..");
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_names_without_cutting_unicode_characters() {
        assert_eq!(ssid_label(b"work\0unused"), "work");
        assert_eq!(ssid_label(b"\0"), "HIDDEN");
        assert_eq!(
            ssid_label("Café du matin ☀ Wi-Fi".as_bytes()),
            "Café du mati.."
        );
        assert_eq!(ssid_label(b"wifi\xff"), "wifi\u{fffd}");
    }

    #[test]
    fn spawn_and_scan_failures_allow_retry() {
        let radar = WifiRadar::new();
        assert!(!radar.queue_scan(|_| Err(io::Error::other("worker unavailable"))));
        assert_eq!(radar.snapshot(), RadarState::Failed("SCAN WORKER FAILED"));
        assert!(radar.queue_scan(|state| {
            assert!(!radar.queue_scan(|_| panic!("second worker started")));
            WifiRadar::finish(&state, Err("SCAN FAILED"));
            Ok(())
        }));
        assert_eq!(radar.snapshot(), RadarState::Failed("SCAN FAILED"));
        assert!(radar.queue_scan(|state| {
            WifiRadar::finish(&state, Ok(Vec::new()));
            Ok(())
        }));
        assert_eq!(radar.snapshot(), RadarState::Complete(Vec::new()));
    }
}
