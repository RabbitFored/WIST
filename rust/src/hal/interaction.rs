use std::sync::mpsc::{self, Receiver};
use std::thread;

use crate::os::app::MediaState;

extern "C" {
    fn wist_voice_listen() -> i32;
    fn wist_voice_ready() -> bool;
    fn wist_media_state() -> i32;
    fn wist_media_pair() -> bool;
    fn wist_media_pause() -> bool;
    fn wist_media_pause_result() -> i32;
}

pub fn listen() -> std::io::Result<Receiver<i32>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("wist-voice".into())
        .stack_size(8192)
        .spawn(move || {
            let _ = tx.send(unsafe { wist_voice_listen() });
        })?;
    Ok(rx)
}

pub fn voice_ready() -> bool {
    unsafe { wist_voice_ready() }
}

pub fn media_state() -> MediaState {
    match unsafe { wist_media_state() } {
        1 => MediaState::Pairing,
        2 => MediaState::Connected,
        3 => MediaState::Failed,
        _ => MediaState::Idle,
    }
}

pub fn pair_media() -> bool {
    unsafe { wist_media_pair() }
}

pub fn pause_media() -> bool {
    unsafe { wist_media_pause() }
}

pub fn take_media_pause_result() -> Option<bool> {
    match unsafe { wist_media_pause_result() } {
        1 => Some(true),
        -1 => Some(false),
        _ => None,
    }
}
