// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `audio_input_stream_data_interceptor_unittest.cc`.
//!
//! The gMock mocks are recording fakes. `StrictMock` is a fake that records
//! every call, and the tests check the calls and the returned values.

use super::*;

use std::cell::Cell;

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_glitch_info::AudioGlitchInfo;

const K_MAX_VOLUME: f64 = 0.1234;
const K_NEW_VOLUME: f64 = 0.2345;
const K_VOLUME: f64 = 0.3456;

/// The calls that the stream and the recorders received.
#[derive(Default)]
struct StreamCalls {
    open: usize,
    start_with_callback: usize,
    stop: usize,
    close: usize,
    max_volume: usize,
    set_volume: Vec<f64>,
    get_volume: usize,
    set_agc: Vec<bool>,
    get_agc: usize,
    is_muted: usize,
    set_output_device: Vec<String>,
    /// The values that the calls return.
    open_outcome: OpenOutcome,
    max_volume_result: f64,
    volume_result: f64,
    agc_result: bool,
    muted_result: bool,
}

/// The stream of the tests: it records each call.
struct FakeStream {
    calls: Rc<RefCell<StreamCalls>>,
}

impl AudioInputStream for FakeStream {
    fn open(&mut self) -> OpenOutcome {
        let mut calls = self.calls.borrow_mut();
        calls.open += 1;
        calls.open_outcome
    }
    fn start(&mut self, _callback: &mut dyn AudioInputCallback) {
        self.calls.borrow_mut().start_with_callback += 1;
    }
    fn stop(&mut self) {
        self.calls.borrow_mut().stop += 1;
    }
    fn close(&mut self) {
        self.calls.borrow_mut().close += 1;
    }
    fn get_max_volume(&mut self) -> f64 {
        let mut calls = self.calls.borrow_mut();
        calls.max_volume += 1;
        calls.max_volume_result
    }
    fn set_volume(&mut self, volume: f64) {
        self.calls.borrow_mut().set_volume.push(volume);
    }
    fn get_volume(&mut self) -> f64 {
        let mut calls = self.calls.borrow_mut();
        calls.get_volume += 1;
        calls.volume_result
    }
    fn set_automatic_gain_control(&mut self, enabled: bool) -> bool {
        let mut calls = self.calls.borrow_mut();
        calls.set_agc.push(enabled);
        calls.agc_result
    }
    fn get_automatic_gain_control(&mut self) -> bool {
        let mut calls = self.calls.borrow_mut();
        calls.get_agc += 1;
        calls.agc_result
    }
    fn is_muted(&mut self) -> bool {
        let mut calls = self.calls.borrow_mut();
        calls.is_muted += 1;
        calls.muted_result
    }
    fn set_output_device_for_aec(&mut self, output_device_id: &str) {
        self.calls
            .borrow_mut()
            .set_output_device
            .push(output_device_id.to_owned());
    }
}

/// The debug recorder: it counts what it gets, and its drops.
struct FakeRecorder {
    data_calls: Rc<Cell<usize>>,
    drops: Rc<Cell<usize>>,
    last_bus_id: Rc<Cell<Option<*const f32>>>,
}

impl AudioDebugRecorder for FakeRecorder {
    fn on_data(&self, source: &AudioBus<'_>) {
        self.data_calls.set(self.data_calls.get() + 1);
        self.last_bus_id.set(Some(source.channel(0).as_ptr()));
    }
}

impl Drop for FakeRecorder {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

/// One `OnData` or `OnError` that the client received.
#[derive(Default)]
struct ClientCalls {
    data: Vec<(Option<*const f32>, TimeTicks, f64, AudioGlitchInfo)>,
    errors: Vec<AudioInputCallbackError>,
}

/// The client callback of the tests.
struct FakeClient {
    calls: Rc<RefCell<ClientCalls>>,
}

impl AudioInputCallback for FakeClient {
    fn on_data(
        &mut self,
        source: Option<&AudioBus>,
        capture_time: TimeTicks,
        volume: f64,
        audio_glitch_info: &AudioGlitchInfo,
    ) {
        self.calls.borrow_mut().data.push((
            source.map(|bus| bus.channel(0).as_ptr()),
            capture_time,
            volume,
            *audio_glitch_info,
        ));
    }
    fn on_error(&mut self, error_code: AudioInputCallbackError) {
        self.calls.borrow_mut().errors.push(error_code);
    }
}

/// The recorders that the factory creates, and how often.
struct Factory {
    created: Rc<Cell<usize>>,
    data_calls: Rc<Cell<usize>>,
    drops: Rc<Cell<usize>>,
    last_bus_id: Rc<Cell<Option<*const f32>>>,
}

impl Factory {
    fn new() -> Self {
        Self {
            created: Rc::new(Cell::new(0)),
            data_calls: Rc::new(Cell::new(0)),
            drops: Rc::new(Cell::new(0)),
            last_bus_id: Rc::new(Cell::new(None)),
        }
    }

    fn callback(&self) -> CreateDebugRecorderCb {
        let created = Rc::clone(&self.created);
        let data_calls = Rc::clone(&self.data_calls);
        let drops = Rc::clone(&self.drops);
        let last_bus_id = Rc::clone(&self.last_bus_id);
        Box::new(move || {
            created.set(created.get() + 1);
            Box::new(FakeRecorder {
                data_calls: Rc::clone(&data_calls),
                drops: Rc::clone(&drops),
                last_bus_id: Rc::clone(&last_bus_id),
            })
        })
    }
}

fn interceptor(factory: &Factory) -> (AudioInputStreamDataInterceptor, Rc<RefCell<StreamCalls>>) {
    let calls = Rc::new(RefCell::new(StreamCalls::default()));
    let stream = FakeStream {
        calls: Rc::clone(&calls),
    };
    (
        AudioInputStreamDataInterceptor::new(factory.callback(), Box::new(stream)),
        calls,
    )
}

fn bus_id(bus: &AudioBus<'_>) -> *const f32 {
    bus.channel(0).as_ptr()
}

fn test_set_automatic_gain_control(enable: bool, agc_is_supported: bool) {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().agc_result = agc_is_supported;
    assert_eq!(
        agc_is_supported,
        interceptor.set_automatic_gain_control(enable)
    );
    assert_eq!(vec![enable], calls.borrow().set_agc);
    interceptor.close();
    assert_eq!(1, calls.borrow().close);
}

#[test]
fn open() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    assert_eq!(OpenOutcome::Success, interceptor.open());
    assert_eq!(1, calls.borrow().open);
    interceptor.close();
    assert_eq!(1, calls.borrow().close);
}

#[test]
fn start() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    let client_calls = Rc::new(RefCell::new(ClientCalls::default()));
    let client: Rc<RefCell<dyn AudioInputCallback>> = Rc::new(RefCell::new(FakeClient {
        calls: Rc::clone(&client_calls),
    }));
    interceptor.start(client);
    assert_eq!(1, calls.borrow().start_with_callback);
    assert_eq!(1, factory.created.get());

    let audio_bus = AudioBus::create(1, 1);
    let time = TimeTicks::from_origin(TimeDelta::from_millis(1234));
    let glitch_info = AudioGlitchInfo {
        duration: TimeDelta::from_millis(123),
        count: 5,
    };
    // The audio data goes to both the client and the recorder.
    interceptor.on_data(Some(&audio_bus), time, K_VOLUME, &glitch_info);
    {
        let client_calls = client_calls.borrow();
        assert_eq!(1, client_calls.data.len());
        let (source, capture_time, volume, info) = client_calls.data[0];
        assert_eq!(Some(bus_id(&audio_bus)), source);
        assert_eq!(time, capture_time);
        assert_eq!(K_VOLUME, volume);
        assert_eq!(glitch_info, info);
    }
    assert_eq!(1, factory.data_calls.get());
    assert_eq!(Some(bus_id(&audio_bus)), factory.last_bus_id.get());

    // Errors are propagated to the client.
    interceptor.on_error(AudioInputCallbackError::RuntimeError);
    assert_eq!(
        vec![AudioInputCallbackError::RuntimeError],
        client_calls.borrow().errors
    );

    interceptor.close();
    assert_eq!(1, calls.borrow().close);
}

#[test]
fn stop() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    let client: Rc<RefCell<dyn AudioInputCallback>> = Rc::new(RefCell::new(FakeClient {
        calls: Rc::new(RefCell::new(ClientCalls::default())),
    }));
    interceptor.start(client);
    assert_eq!(0, factory.drops.get());

    interceptor.stop();
    assert_eq!(1, calls.borrow().stop);
    // Stop drops the recorder.
    assert_eq!(1, factory.drops.get());

    interceptor.close();
    assert_eq!(1, calls.borrow().close);
}

#[test]
fn close() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    assert!(interceptor.get_underlying_stream_for_testing().is_some());
    interceptor.close();
    assert_eq!(1, calls.borrow().close);
    assert!(interceptor.get_underlying_stream_for_testing().is_none());
}

#[test]
fn close_releases_the_debug_recorder_and_the_callback() {
    let factory = Factory::new();
    let (mut interceptor, _calls) = interceptor(&factory);
    let client: Rc<RefCell<dyn AudioInputCallback>> = Rc::new(RefCell::new(FakeClient {
        calls: Rc::new(RefCell::new(ClientCalls::default())),
    }));
    interceptor.start(client);
    assert_eq!(0, factory.drops.get());

    // The C++ Close() deletes the object, and with it the recorder.
    interceptor.close();
    assert_eq!(1, factory.drops.get());
}

#[test]
fn get_max_volume() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().max_volume_result = K_MAX_VOLUME;
    assert_eq!(K_MAX_VOLUME, interceptor.get_max_volume());
    interceptor.close();
}

#[test]
fn set_volume() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    interceptor.set_volume(K_NEW_VOLUME);
    assert_eq!(vec![K_NEW_VOLUME], calls.borrow().set_volume);
    interceptor.close();
}

#[test]
fn get_volume() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().volume_result = K_VOLUME;
    assert_eq!(K_VOLUME, interceptor.get_volume());
    interceptor.close();
}

#[test]
fn set_automatic_gain_control_true_when_supported() {
    test_set_automatic_gain_control(true, true);
}

#[test]
fn set_automatic_gain_control_false_when_supported() {
    test_set_automatic_gain_control(false, true);
}

#[test]
fn set_automatic_gain_control_true_when_not_supported() {
    test_set_automatic_gain_control(true, false);
}

#[test]
fn set_automatic_gain_control_false_when_not_supported() {
    test_set_automatic_gain_control(false, false);
}

#[test]
fn get_automatic_gain_control_true() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().agc_result = true;
    assert!(interceptor.get_automatic_gain_control());
    interceptor.close();
}

#[test]
fn get_automatic_gain_control_false() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().agc_result = false;
    assert!(!interceptor.get_automatic_gain_control());
    interceptor.close();
}

#[test]
fn is_muted_true() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().muted_result = true;
    assert!(interceptor.is_muted());
    interceptor.close();
}

#[test]
fn is_muted_false() {
    let factory = Factory::new();
    let (mut interceptor, calls) = interceptor(&factory);
    calls.borrow_mut().muted_result = false;
    assert!(!interceptor.is_muted());
    interceptor.close();
}
