// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/video_stream_event_router.{h,cc}`.
//!
//! The router keeps weak pointers to the observers, as the C++ code keeps
//! `WeakPtr`s. Its `WeakPtr` of itself is [`VideoStreamEventRouter::get_weak_ptr`],
//! which needs the router inside an `Rc`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::strings::string_to_int;
use remoting_codec_s1::webrtc_video_encoder::EncodedFrame;

use crate::video_channel_state_observer::{EncodedImageCallbackResult, VideoChannelStateObserver};

/// The stream name of a single stream, which is not a screen in the multi-stream
/// mode.
const SINGLE_STREAM_NAME: &str = "screen_stream";

type Observer = Weak<RefCell<dyn VideoChannelStateObserver>>;

/// Routes the encoded-frame events of each video stream to its observer.
#[derive(Default)]
pub struct VideoStreamEventRouter {
    /// `None` is the null pointer. An observer that has expired is also invalid.
    single_stream_state_observer: Option<Observer>,
    /// `webrtc::ScreenId` to observer.
    multi_stream_state_observers: BTreeMap<i64, Option<Observer>>,
}

impl VideoStreamEventRouter {
    /// `VideoStreamEventRouter()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetWeakPtr()`: a weak pointer to the router, which lives in `router`.
    pub fn get_weak_ptr(router: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(router)
    }

    /// `OnEncodedFrameSent()`: sends the result of a frame to the observer of
    /// `screen_id`. The C++ warning for a missing observer is not ported.
    pub fn on_encoded_frame_sent(
        &mut self,
        screen_id: i64,
        result: EncodedImageCallbackResult,
        frame: &EncodedFrame,
    ) {
        if let Some(observer) = self.get_observer(screen_id) {
            observer.borrow_mut().on_encoded_frame_sent(result, frame);
        }
    }

    /// `SetVideoChannelStateObserver()`: registers `observer` for the stream
    /// `stream_name`. `None` is the null observer. A name that is not valid is
    /// ignored, with the C++ error log not ported.
    pub fn set_video_channel_state_observer(
        &mut self,
        stream_name: &str,
        observer: Option<Observer>,
    ) {
        if stream_name == SINGLE_STREAM_NAME {
            self.single_stream_state_observer = observer;
            // Switching to a single stream removes the multi-stream observers.
            self.multi_stream_state_observers.clear();
            return;
        }

        // Clear the single stream observer, in case the mode has changed.
        self.single_stream_state_observer = None;

        // The screen ID is the part after the last underscore.
        let Some((_, screen_id_text)) = stream_name.rsplit_once('_') else {
            return;
        };
        let Some(screen_id) = string_to_int::<i64>(screen_id_text) else {
            return;
        };

        self.multi_stream_state_observers
            .insert(screen_id, observer);
    }

    /// `GetObserver()`: the live observer of `screen_id`. An expired multi-stream
    /// observer is removed.
    fn get_observer(
        &mut self,
        screen_id: i64,
    ) -> Option<Rc<RefCell<dyn VideoChannelStateObserver>>> {
        if let Some(observer) = self
            .single_stream_state_observer
            .as_ref()
            .and_then(Weak::upgrade)
        {
            return Some(observer);
        }

        // Look the entry up first, so that it can be removed after the borrow.
        let found = self
            .multi_stream_state_observers
            .get(&screen_id)
            .map(|entry| entry.as_ref().and_then(Weak::upgrade));
        match found {
            None => None,
            Some(Some(observer)) => Some(observer),
            Some(None) => {
                self.multi_stream_state_observers.remove(&screen_id);
                None
            }
        }
    }
}
