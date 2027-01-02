// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `audio_capturing_callback`, with the inputs and expected values of
//! `audio_capturing_callback_unittest.cc`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;
use media_base_s14::audio_capturer_source::{CaptureCallback, ErrorCode};

use crate::audio_capturing_callback::AudioCapturingCallback;

#[test]
fn data_callback_called() {
    let queue = TaskQueue::default();
    let called = Arc::new(AtomicBool::new(false));
    let called_in_callback = Arc::clone(&called);
    let callback = AudioCapturingCallback::new(
        Box::new(move |_audio_bus, _recorded_time| {
            called_in_callback.store(true, Ordering::SeqCst);
        }),
        Box::new(|_code, _message| {}),
        None,
        &queue,
    );
    let audio_bus = AudioBus::create(2, 480);
    // The C++ test uses TimeTicks::Now(); the test checks only that the callback ran.
    let now = TimeTicks::default();
    callback.capture(&audio_bus, now, &AudioGlitchInfo::default(), 1.0);
    assert!(called.load(Ordering::SeqCst));
}

#[test]
fn error_callback_called() {
    let queue = TaskQueue::default();
    for expected_code in [ErrorCode::Unknown, ErrorCode::SystemPermissions] {
        let received: Arc<Mutex<Option<(ErrorCode, String)>>> = Arc::new(Mutex::new(None));
        let received_in_callback = Arc::clone(&received);
        let callback = AudioCapturingCallback::new(
            Box::new(|_audio_bus, _recorded_time| {}),
            Box::new(move |code, message| {
                *received_in_callback.lock().unwrap() = Some((code, message));
            }),
            None,
            &queue,
        );
        callback.on_capture_error(expected_code, "test error");
        let (code, message) = received.lock().unwrap().take().expect("error callback");
        assert_eq!(code, expected_code);
        assert!(message.contains("test error"));
    }
}

#[test]
fn error_callback_called_only_once() {
    let queue = TaskQueue::default();
    let error_count = Arc::new(AtomicUsize::new(0));
    let count_in_callback = Arc::clone(&error_count);
    let callback = AudioCapturingCallback::new(
        Box::new(|_audio_bus, _recorded_time| {}),
        Box::new(move |_code, _message| {
            count_in_callback.fetch_add(1, Ordering::SeqCst);
        }),
        None,
        &queue,
    );
    callback.on_capture_error(ErrorCode::Unknown, "first error");
    callback.on_capture_error(ErrorCode::SocketError, "second error");
    assert_eq!(error_count.load(Ordering::SeqCst), 1);
}

#[test]
fn error_callback_called_once_when_racing() {
    let queue = TaskQueue::default();
    for _ in 0..100 {
        let error_count = Arc::new(AtomicUsize::new(0));
        let count_in_callback = Arc::clone(&error_count);
        let callback = AudioCapturingCallback::new(
            Box::new(|_audio_bus, _recorded_time| {}),
            Box::new(move |_code, _message| {
                count_in_callback.fetch_add(1, Ordering::SeqCst);
            }),
            None,
            &queue,
        );
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                callback.on_capture_error(ErrorCode::SocketError, "Socket closed unexpectedly");
            });
            callback.on_capture_error(ErrorCode::Unknown, "IPC delegate state error.");
            handle.join().expect("audio thread");
        });
        assert_eq!(error_count.load(Ordering::SeqCst), 1);
    }
}
