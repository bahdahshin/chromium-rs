// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/speech/speech_audio_level_observer.{h,cc}`.
//!
//! The relay passes the normalized speech audio level to its observers on the UI
//! thread. The C++ class is attached to a `WebContents` as user data. That
//! attachment belongs to the content layer, so [`SpeechAudioLevelObserver::new`]
//! takes no `WebContents`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `SpeechAudioLevelObserver::Observer`.
pub trait Observer {
    /// Called on the UI thread with the normalized speech audio `level`, in
    /// `[0.0, 1.0]`, where `0.0` is silence or the ambient noise floor.
    fn on_speech_audio_level_changed(&self, level: f32);
}

/// Per-WebContents relay for live speech recognition audio levels.
#[derive(Default)]
pub struct SpeechAudioLevelObserver {
    observers: ObserverList<dyn Observer>,
}

impl SpeechAudioLevelObserver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// Passes `level` to every observer. `level` must be in `[0.0, 1.0]`.
    pub fn notify_speech_audio_level_changed(&self, level: f32) {
        debug_assert!(level >= 0.0);
        debug_assert!(level <= 1.0);
        self.observers
            .notify(|observer| observer.on_speech_audio_level_changed(level));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recorder {
        levels: RefCell<Vec<f32>>,
    }

    impl Observer for Recorder {
        fn on_speech_audio_level_changed(&self, level: f32) {
            self.levels.borrow_mut().push(level);
        }
    }

    #[test]
    fn notifies_added_observers_only() {
        let relay = SpeechAudioLevelObserver::new();
        let first = Rc::new(Recorder::default());
        let second = Rc::new(Recorder::default());
        let first_dyn: Rc<dyn Observer> = first.clone();
        let second_dyn: Rc<dyn Observer> = second.clone();
        relay.add_observer(&first_dyn);
        relay.add_observer(&second_dyn);
        relay.notify_speech_audio_level_changed(0.25);
        relay.remove_observer(&first_dyn);
        relay.notify_speech_audio_level_changed(0.0);
        assert_eq!(vec![0.25], *first.levels.borrow());
        assert_eq!(vec![0.25, 0.0], *second.levels.borrow());
    }
}
