// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc/media_capture_indicator.h` and `.cc`.
//!
//! The header is the interface. The `content::WebContents` class is not ported
//! in this slice, so the web contents are a type parameter `W`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `MediaCaptureIndicator::Observer`. Every method does nothing by default.
pub trait MediaCaptureObserver<W: ?Sized> {
    fn on_is_capturing_video_changed(&self, web_contents: &W, is_capturing_video: bool) {
        let _ = (web_contents, is_capturing_video);
    }

    fn on_is_capturing_audio_changed(&self, web_contents: &W, is_capturing_audio: bool) {
        let _ = (web_contents, is_capturing_audio);
    }

    fn on_is_being_mirrored_changed(&self, web_contents: &W, is_being_mirrored: bool) {
        let _ = (web_contents, is_being_mirrored);
    }

    fn on_is_capturing_tab_changed(&self, web_contents: &W, is_capturing_tab: bool) {
        let _ = (web_contents, is_capturing_tab);
    }

    fn on_is_capturing_window_changed(&self, web_contents: &W, is_capturing_window: bool) {
        let _ = (web_contents, is_capturing_window);
    }

    fn on_is_capturing_display_changed(&self, web_contents: &W, is_capturing_display: bool) {
        let _ = (web_contents, is_capturing_display);
    }
}

/// `MediaCaptureIndicator`: tells its observers when web contents capture video,
/// audio, or a tab, window or display.
///
/// The observer list keeps `Weak` references. A dropped observer is never
/// called again, but the C++ destructor of `Observer` checks that it was removed
/// first, and that check is not made here.
pub trait MediaCaptureIndicator<W: ?Sized + 'static> {
    /// The observers that `AddObserver()` and `RemoveObserver()` change. The
    /// embedder notifies them through this list.
    fn observers(&self) -> &ObserverList<dyn MediaCaptureObserver<W>>;

    /// `AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn MediaCaptureObserver<W>>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn MediaCaptureObserver<W>>) {
        self.observers().remove(observer);
    }

    /// Returns true if `web_contents` or a WebContents inside it is capturing
    /// video (e.g., webcam).
    fn is_capturing_video(&self, web_contents: &W) -> bool;

    /// Returns true if `web_contents` or a WebContents inside it is capturing
    /// audio (e.g., microphone).
    fn is_capturing_audio(&self, web_contents: &W) -> bool;
}
