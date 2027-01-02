// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/app/user_audio_end_signaller.{h,cc}`.

/// Runs `send_audio_stream_end` once when the microphone is muted after user
/// audio was sent, and not again until more audio is sent.
pub struct UserAudioEndSignaller {
    send_audio_stream_end: Box<dyn FnMut()>,
    audio_sent_since_stream_end: bool,
}

impl UserAudioEndSignaller {
    /// Creates a signaller that runs `send_audio_stream_end` when it signals.
    /// The callback is required, so the C++ `CHECK` has no counterpart here.
    pub fn new(send_audio_stream_end: Box<dyn FnMut()>) -> Self {
        Self {
            send_audio_stream_end,
            audio_sent_since_stream_end: false,
        }
    }

    /// Notes that user audio has been forwarded to the backend.
    pub fn on_audio_sent(&mut self) {
        self.audio_sent_since_stream_end = true;
    }

    /// Notifies the signaller that the microphone mute state changed. When
    /// muted and audio has been sent since the last signal or interruption,
    /// clears the state and runs the callback.
    pub fn did_change_mute(&mut self, muted: bool) {
        if !muted || !self.audio_sent_since_stream_end {
            return;
        }
        self.audio_sent_since_stream_end = false;
        (self.send_audio_stream_end)();
    }

    /// Clears pending audio state without running the callback, for example
    /// when audio forwarding to the backend is interrupted or stopped.
    pub fn on_audio_interrupted(&mut self) {
        self.audio_sent_since_stream_end = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn counting_signaller() -> (UserAudioEndSignaller, Rc<Cell<i32>>) {
        let send_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&send_count);
        let signaller = UserAudioEndSignaller::new(Box::new(move || {
            counter.set(counter.get() + 1);
        }));
        (signaller, send_count)
    }

    #[test]
    fn mute_after_audio_sent_invokes_callback_once() {
        let (mut signaller, send_count) = counting_signaller();
        signaller.on_audio_sent();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 1);
        // Duplicate mute without intervening audio does not re-invoke.
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 1);
    }

    #[test]
    fn mute_without_audio_sent_does_not_invoke_callback() {
        let (mut signaller, send_count) = counting_signaller();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 0);
    }

    #[test]
    fn unmute_does_not_invoke_callback_and_allows_subsequent_signal() {
        let (mut signaller, send_count) = counting_signaller();
        signaller.on_audio_sent();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 1);
        signaller.did_change_mute(false);
        assert_eq!(send_count.get(), 1);
        signaller.on_audio_sent();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 2);
    }

    #[test]
    fn on_audio_interrupted_clears_state_until_next_audio_sent() {
        let (mut signaller, send_count) = counting_signaller();
        signaller.on_audio_sent();
        signaller.on_audio_interrupted();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 0);
        signaller.on_audio_sent();
        signaller.did_change_mute(true);
        assert_eq!(send_count.get(), 1);
    }
}
