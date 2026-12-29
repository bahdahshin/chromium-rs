// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the TEST_F of `audio_system_to_service_adapter_unittest.cc`.
//!
//! The C++ tests use the real `audio::SystemInfo` on a mock audio manager. That
//! class is not in any slice, so the tests use a fake `SystemInfo` that answers
//! with the values that the C++ mock manager gives. The tests are about the
//! adapter's connection handling, and the values pass through the adapter the
//! same way.
//!
//! The `AudioSystemTestTemplate` instance at the end of the C++ file is ported
//! too: its 16 typed tests run the adapter with the values that the template's
//! `SetUp` gives to the mock audio manager. The fake [`TemplateSystemInfo`]
//! gives the same values, and each test changes one of them, as the C++ test
//! does with the mock.
//!
//! Not ported: the `SystemInfoVoiceIsolationTest` tests. They are compiled only
//! with `BUILDFLAG(CHROME_WIDE_ECHO_CANCELLATION)`, which `media-base-s2` sets
//! to false, and they test `audio::SystemInfo` (in no slice), not the adapter.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::media::mojo::mojom::audio_parameters::AudioParameters as MojomAudioParameters;
use chromium_mojom::services::audio::public::mojom::audio_device_description::AudioDeviceDescription as MojomAudioDeviceDescription;
use chromium_mojom::services::audio::public::mojom::system_info::SystemInfo;
use media_base_s1::audio_parameters::{AudioParameters, Format, TELEPHONE_SAMPLE_RATE};
use media_base_s1::channel_layout::ChannelLayoutConfig;
use media_base_s10::audio_system::AudioSystem;
use net_url_request_s2::audio_device_description::{
    AudioDeviceDescription, AudioDeviceDescriptions, LocalizedAudioStrings,
};

use crate::audio_device_description_mojom_traits::to_mojom as device_description_to_mojom;
use crate::audio_parameters_mojom_traits::audio_parameters_to_mojom;
use crate::audio_system_to_service_adapter::{AudioSystemToServiceAdapter, SystemInfoBinder};

const DEFAULT_DEVICE_ID: &str = "default";
const DEFAULT_NAME: &str = "Default";
const COMMUNICATIONS_NAME: &str = "Communications";

struct TestStrings;

impl LocalizedAudioStrings for TestStrings {
    fn default_audio_device_name(&self) -> String {
        DEFAULT_NAME.to_owned()
    }
    fn communications_audio_device_name(&self) -> String {
        COMMUNICATIONS_NAME.to_owned()
    }
}

/// The `SystemInfo` that answers with fixed values, for the connection loss tests.
struct FakeSystemInfo {
    params: Option<MojomAudioParameters>,
    descriptions: Vec<MojomAudioDeviceDescription>,
    associated_id: Option<String>,
}

impl SystemInfo for FakeSystemInfo {
    fn get_input_stream_parameters(
        &self,
        _device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
        callback(self.params.clone());
    }

    fn get_output_stream_parameters(
        &self,
        _device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
        callback(self.params.clone());
    }

    fn has_input_devices(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(true);
    }

    fn has_output_devices(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(true);
    }

    fn get_input_device_descriptions(
        &self,
        callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
        callback(self.descriptions.clone());
    }

    fn get_output_device_descriptions(
        &self,
        callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
        callback(self.descriptions.clone());
    }

    fn get_associated_output_device_id(
        &self,
        _input_device_id: String,
        callback: Box<dyn FnOnce(Option<String>)>,
    ) {
        callback(self.associated_id.clone());
    }

    fn get_input_device_info(
        &self,
        _input_device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>, Option<String>)>,
    ) {
        callback(self.params.clone(), self.associated_id.clone());
    }
}

type ReceiverSlot<T> = Rc<RefCell<Option<Receiver<T>>>>;

/// `AudioSystemToServiceAdapterTestBase` and `ConnectionLossTest`.
struct ConnectionLossFixture {
    queue: TaskQueue,
    /// `system_info_bind_requested_`.
    bind_requests: Rc<Cell<u32>>,
    /// `system_info_receiver_`: bound while the adapter is connected.
    receiver: ReceiverSlot<dyn SystemInfo>,
    params: AudioParameters,
    device_descriptions: AudioDeviceDescriptions,
    associated_id: String,
    audio_system: AudioSystemToServiceAdapter,
}

impl ConnectionLossFixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let params = AudioParameters::unavailable_device_params();
        let associated_id = "associated_id".to_owned();
        let device_descriptions = vec![AudioDeviceDescription::new(
            "device_name".to_owned(),
            "device_id".to_owned(),
            "group_id".to_owned(),
            false,
            false,
        )];
        let fake: Rc<dyn SystemInfo> = Rc::new(FakeSystemInfo {
            params: Some(audio_parameters_to_mojom(&params)),
            descriptions: device_descriptions
                .iter()
                .map(device_description_to_mojom)
                .collect(),
            associated_id: Some(associated_id.clone()),
        });
        let bind_requests = Rc::new(Cell::new(0));
        let receiver: ReceiverSlot<dyn SystemInfo> = Rc::new(RefCell::new(None));
        let binder: SystemInfoBinder = {
            let bind_requests = bind_requests.clone();
            let receiver = receiver.clone();
            Box::new(move |pending: PendingReceiver<dyn SystemInfo>| {
                bind_requests.set(bind_requests.get() + 1);
                *receiver.borrow_mut() = Some(pending.bind(fake.clone()));
            })
        };
        let audio_system = AudioSystemToServiceAdapter::new_without_disconnect_timeout(
            queue.clone(),
            binder,
            Rc::new(TestStrings),
        );
        Self {
            queue,
            bind_requests,
            receiver,
            params,
            device_descriptions,
            associated_id,
            audio_system,
        }
    }

    fn is_bound(&self) -> bool {
        self.receiver.borrow().is_some()
    }

    /// `system_info_receiver_->reset()`: the connection is lost.
    fn lose_connection(&self) {
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
    }

    /// `base::RunLoop().RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }
}

/// Records the results of the callbacks of one test.
type Results<T> = Rc<RefCell<Vec<T>>>;

fn same_params(actual: &Option<AudioParameters>, expected: &AudioParameters) -> bool {
    actual
        .as_ref()
        .is_some_and(|params| params.equals(expected))
}

fn stream_parameters_test(for_input: bool) {
    let mut f = ConnectionLossFixture::new();
    let results: Results<Option<AudioParameters>> = Rc::default();
    assert!(!f.is_bound());
    {
        // Succeeds. Should bind.
        let sink = results.clone();
        let callback =
            Box::new(move |params: Option<AudioParameters>| sink.borrow_mut().push(params));
        if for_input {
            f.audio_system
                .get_input_stream_parameters(DEFAULT_DEVICE_ID, callback);
        } else {
            f.audio_system
                .get_output_stream_parameters(DEFAULT_DEVICE_ID, callback);
        }
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
        assert_eq!(results.borrow().len(), 1);
        assert!(same_params(&results.borrow()[0], &f.params));
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Fails correctly on connection loss. Should be already bound.
        let sink = results.clone();
        let callback =
            Box::new(move |params: Option<AudioParameters>| sink.borrow_mut().push(params));
        if for_input {
            f.audio_system
                .get_input_stream_parameters(DEFAULT_DEVICE_ID, callback);
        } else {
            f.audio_system
                .get_output_stream_parameters(DEFAULT_DEVICE_ID, callback);
        }
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    assert_eq!(f.bind_requests.get(), 1);
    assert_eq!(results.borrow().len(), 2);
    assert!(results.borrow()[1].is_none());
}

fn has_devices_test(for_input: bool) {
    let mut f = ConnectionLossFixture::new();
    let results: Results<bool> = Rc::default();
    assert!(!f.is_bound());
    {
        // Succeeds. Should bind.
        let results = results.clone();
        let callback = Box::new(move |answer: bool| results.borrow_mut().push(answer));
        if for_input {
            f.audio_system.has_input_devices(callback);
        } else {
            f.audio_system.has_output_devices(callback);
        }
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Fails correctly on connection loss. Should be already bound.
        let results = results.clone();
        let callback = Box::new(move |answer: bool| results.borrow_mut().push(answer));
        if for_input {
            f.audio_system.has_input_devices(callback);
        } else {
            f.audio_system.has_output_devices(callback);
        }
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    assert_eq!(*results.borrow(), vec![true, false]);
}

fn device_descriptions_test(for_input: bool) {
    let mut f = ConnectionLossFixture::new();
    let results: Results<AudioDeviceDescriptions> = Rc::default();
    assert!(!f.is_bound());
    {
        // Succeeds. Should bind.
        let results = results.clone();
        f.audio_system.get_device_descriptions(
            for_input,
            Box::new(move |descriptions: AudioDeviceDescriptions| {
                results.borrow_mut().push(descriptions)
            }),
        );
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Fails correctly on connection loss. Should be already bound.
        let results = results.clone();
        f.audio_system.get_device_descriptions(
            for_input,
            Box::new(move |descriptions: AudioDeviceDescriptions| {
                results.borrow_mut().push(descriptions)
            }),
        );
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    let results = results.borrow();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0], f.device_descriptions);
    assert!(results[1].is_empty());
}

#[test]
fn get_associated_output_device_id_full_connection_test() {
    let mut f = ConnectionLossFixture::new();
    let results: Results<Option<String>> = Rc::default();
    let record = |results: &Results<Option<String>>| {
        let results = results.clone();
        Box::new(move |id: Option<String>| results.borrow_mut().push(id))
    };
    assert!(!f.is_bound());
    {
        // Succeeds. Should bind.
        f.audio_system
            .get_associated_output_device_id("", record(&results));
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Succeeds second time. Should be already bound.
        f.audio_system
            .get_associated_output_device_id("", record(&results));
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Fails correctly on connection loss.
        f.audio_system
            .get_associated_output_device_id("", record(&results));
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    {
        // Fails correctly on connection loss if already unbound. Should re-bind
        // after connection loss.
        f.audio_system
            .get_associated_output_device_id("", record(&results));
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    {
        // Finally succeeds again. Should bind.
        f.audio_system
            .get_associated_output_device_id("", record(&results));
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 3);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    assert_eq!(
        *results.borrow(),
        vec![
            Some(f.associated_id.clone()),
            Some(f.associated_id.clone()),
            None,
            None,
            Some(f.associated_id.clone()),
        ]
    );
}

#[test]
fn get_input_stream_parameters() {
    stream_parameters_test(true);
}

#[test]
fn get_output_stream_parameters() {
    stream_parameters_test(false);
}

#[test]
fn has_input_devices() {
    has_devices_test(true);
}

#[test]
fn has_output_devices() {
    has_devices_test(false);
}

#[test]
fn get_input_device_descriptions() {
    device_descriptions_test(true);
}

#[test]
fn get_output_device_descriptions() {
    device_descriptions_test(false);
}

#[test]
fn get_input_device_info() {
    let mut f = ConnectionLossFixture::new();
    let results: Results<(Option<AudioParameters>, Option<String>)> = Rc::default();
    assert!(!f.is_bound());
    {
        // Succeeds. Should bind.
        let results = results.clone();
        f.audio_system.get_input_device_info(
            "device-id",
            Box::new(move |params: Option<AudioParameters>, id: Option<String>| {
                results.borrow_mut().push((params, id))
            }),
        );
        f.run_until_idle();
        assert_eq!(f.bind_requests.get(), 1);
    }
    f.run_until_idle();
    assert!(f.is_bound());
    {
        // Fails correctly on connection loss. Should be already bound.
        let results = results.clone();
        f.audio_system.get_input_device_info(
            "device-id",
            Box::new(move |params: Option<AudioParameters>, id: Option<String>| {
                results.borrow_mut().push((params, id))
            }),
        );
        f.lose_connection();
        f.run_until_idle();
    }
    f.run_until_idle();
    assert!(!f.is_bound());
    let results = results.borrow();
    assert_eq!(results.len(), 2);
    let (params, id) = &results[0];
    assert!(same_params(params, &f.params));
    assert_eq!(id.as_deref(), Some(f.associated_id.as_str()));
    assert!(results[1].0.is_none() && results[1].1.is_none());
}

/// Runs the queue until none of its tasks is left.
fn fast_forward_until_no_tasks_remain(queue: &TaskQueue) {
    for _ in 0..1000 {
        if queue.pending_count() == 0 {
            return;
        }
        queue.fast_forward_by(TimeDelta::from_secs(1));
    }
}

const RESPONSE_DELAY: TimeDelta = TimeDelta::from_millis(10);
const SOME_DEVICE_ID: &str = "Some device";
const VALID_REPLY_ID: &str = "If you can read it you received the reply";

/// `AudioSystemToServiceAdapterDisconnectTest::MockSystemInfo`: answers
/// `GetAssociatedOutputDeviceID` after `RESPONSE_DELAY`, and drops the other
/// calls, as the C++ NOTIMPLEMENTED() does.
struct DelayedSystemInfo {
    queue: TaskQueue,
}

impl SystemInfo for DelayedSystemInfo {
    fn get_input_stream_parameters(
        &self,
        _device_id: String,
        _callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
    }

    fn get_output_stream_parameters(
        &self,
        _device_id: String,
        _callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
    }

    fn has_input_devices(&self, _callback: Box<dyn FnOnce(bool)>) {}

    fn has_output_devices(&self, _callback: Box<dyn FnOnce(bool)>) {}

    fn get_input_device_descriptions(
        &self,
        _callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
    }

    fn get_output_device_descriptions(
        &self,
        _callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
    }

    fn get_associated_output_device_id(
        &self,
        _input_device_id: String,
        callback: Box<dyn FnOnce(Option<String>)>,
    ) {
        self.queue.post_delayed(RESPONSE_DELAY, move || {
            callback(Some(VALID_REPLY_ID.to_owned()));
        });
    }

    fn get_input_device_info(
        &self,
        _input_device_id: String,
        _callback: Box<dyn FnOnce(Option<MojomAudioParameters>, Option<String>)>,
    ) {
    }
}

/// `AudioSystemToServiceAdapterDisconnectTest`.
struct DisconnectFixture {
    queue: TaskQueue,
    /// `system_info_receiver_`.
    receiver: ReceiverSlot<dyn SystemInfo>,
    client_connected: Rc<Cell<u32>>,
    client_disconnected: Rc<Cell<u32>>,
    response_received: Results<Option<String>>,
}

impl DisconnectFixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            receiver: Rc::default(),
            client_connected: Rc::new(Cell::new(0)),
            client_disconnected: Rc::new(Cell::new(0)),
            response_received: Rc::default(),
        }
    }

    /// `BindSystemInfoReceiver()`: each bind counts as a connection. The
    /// receiver resets, and counts the disconnect, when the pipe is closed.
    fn binder(&self) -> SystemInfoBinder {
        let queue = self.queue.clone();
        let receiver_slot = self.receiver.clone();
        let connected = self.client_connected.clone();
        let disconnected = self.client_disconnected.clone();
        Box::new(move |pending: PendingReceiver<dyn SystemInfo>| {
            connected.set(connected.get() + 1);
            let mock: Rc<dyn SystemInfo> = Rc::new(DelayedSystemInfo {
                queue: queue.clone(),
            });
            let receiver = pending.bind(mock);
            let weak = Rc::downgrade(&receiver_slot);
            let disconnected = disconnected.clone();
            // `OnConnectionError()`: resets the receiver, then counts the disconnect.
            receiver.set_disconnect_handler(move || {
                if let Some(slot) = weak.upgrade() {
                    let receiver = slot.borrow_mut().take();
                    drop(receiver);
                }
                disconnected.set(disconnected.get() + 1);
            });
            *receiver_slot.borrow_mut() = Some(receiver);
        })
    }

    fn adapter(&self, disconnect_timeout: TimeDelta) -> AudioSystemToServiceAdapter {
        AudioSystemToServiceAdapter::new(
            self.queue.clone(),
            self.binder(),
            disconnect_timeout,
            Rc::new(TestStrings),
        )
    }

    fn request(&self, adapter: &mut AudioSystemToServiceAdapter) {
        let response_received = self.response_received.clone();
        adapter.get_associated_output_device_id(
            SOME_DEVICE_ID,
            Box::new(move |id| response_received.borrow_mut().push(id)),
        );
    }

    fn replies(&self) -> Vec<Option<String>> {
        self.response_received.borrow().clone()
    }
}

/// `ResponseDelayIsShorterThanDisconnectTimeout`, and the two tests that follow it.
fn disconnect_after_one_reply(disconnect_timeout: TimeDelta) {
    let f = DisconnectFixture::new();
    let mut adapter = f.adapter(disconnect_timeout);
    f.request(&mut adapter);
    f.queue.fast_forward_by(RESPONSE_DELAY);
    assert_eq!(f.client_connected.get(), 1);
    assert_eq!(f.client_disconnected.get(), 0);
    assert_eq!(f.replies(), vec![Some(VALID_REPLY_ID.to_owned())]);
    f.queue.fast_forward_by(disconnect_timeout);
    assert_eq!(f.client_connected.get(), 1);
    assert_eq!(f.client_disconnected.get(), 1);
}

#[test]
fn response_delay_is_shorter_than_disconnect_timeout() {
    disconnect_after_one_reply(TimeDelta::from_millis(20));
}

#[test]
fn response_delay_is_longer_than_disconnect_timeout() {
    disconnect_after_one_reply(TimeDelta::from_millis(5));
}

#[test]
fn disconnect_timeout_is_reset_on_second_request() {
    let disconnect_timeout = TimeDelta::from_millis(15);
    let f = DisconnectFixture::new();
    let mut adapter = f.adapter(disconnect_timeout);
    f.request(&mut adapter);
    f.queue.fast_forward_by(RESPONSE_DELAY);
    assert_eq!(f.client_connected.get(), 1);
    assert_eq!(f.client_disconnected.get(), 0);
    assert_eq!(f.replies().len(), 1);

    f.request(&mut adapter);
    f.queue.fast_forward_by(RESPONSE_DELAY);
    assert_eq!(f.client_connected.get(), 1);
    assert_eq!(f.client_disconnected.get(), 0);
    assert_eq!(f.replies().len(), 2);

    f.queue.fast_forward_by(disconnect_timeout);
    assert_eq!(f.client_connected.get(), 1);
    assert_eq!(f.client_disconnected.get(), 1);
}

#[test]
fn does_not_disconnect_if_no_timeout() {
    let f = DisconnectFixture::new();
    let mut adapter = f.adapter(TimeDelta::ZERO);
    f.request(&mut adapter);
    assert_eq!(f.client_connected.get(), 1);
    fast_forward_until_no_tasks_remain(&f.queue);
    assert_eq!(f.client_disconnected.get(), 0);
    assert_eq!(f.replies(), vec![Some(VALID_REPLY_ID.to_owned())]);
}

// The `AudioSystemTestTemplate` tests. The C++ fixture gives the mock audio
// manager the values below in its `SetUp`, and each test changes one of them.

/// The input stream parameters that `SetUp` of the template gives.
fn default_input_params() -> AudioParameters {
    AudioParameters::new(
        Format::PcmLinear,
        ChannelLayoutConfig::mono(),
        TELEPHONE_SAMPLE_RATE,
        TELEPHONE_SAMPLE_RATE / 10,
    )
}

/// The output stream parameters that `SetUp` of the template gives.
fn default_output_params() -> AudioParameters {
    AudioParameters::new(
        Format::PcmLinear,
        ChannelLayoutConfig::mono(),
        TELEPHONE_SAMPLE_RATE,
        TELEPHONE_SAMPLE_RATE / 20,
    )
}

fn description(name: &str, id: &str, group: &str) -> AudioDeviceDescription {
    AudioDeviceDescription::new(
        name.to_owned(),
        id.to_owned(),
        group.to_owned(),
        false,
        false,
    )
}

/// The fake `SystemInfo` of the template tests: the state of the mock audio
/// manager, which the C++ tests set one value at a time.
struct TemplateSystemInfo {
    has_input: bool,
    has_output: bool,
    input_params: AudioParameters,
    output_params: AudioParameters,
    input_descriptions: AudioDeviceDescriptions,
    output_descriptions: AudioDeviceDescriptions,
    associated_id: Option<String>,
}

impl TemplateSystemInfo {
    /// The mock audio manager after `SetUp` of the template, with no
    /// associated output device.
    fn new() -> Self {
        Self {
            has_input: true,
            has_output: true,
            input_params: default_input_params(),
            output_params: default_output_params(),
            input_descriptions: Vec::new(),
            output_descriptions: Vec::new(),
            associated_id: None,
        }
    }
}

impl SystemInfo for TemplateSystemInfo {
    fn get_input_stream_parameters(
        &self,
        _device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
        callback(
            self.has_input
                .then(|| audio_parameters_to_mojom(&self.input_params)),
        );
    }

    fn get_output_stream_parameters(
        &self,
        _device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>)>,
    ) {
        callback(
            self.has_output
                .then(|| audio_parameters_to_mojom(&self.output_params)),
        );
    }

    fn has_input_devices(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(self.has_input);
    }

    fn has_output_devices(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(self.has_output);
    }

    fn get_input_device_descriptions(
        &self,
        callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
        callback(
            self.input_descriptions
                .iter()
                .map(device_description_to_mojom)
                .collect(),
        );
    }

    fn get_output_device_descriptions(
        &self,
        callback: Box<dyn FnOnce(Vec<MojomAudioDeviceDescription>)>,
    ) {
        callback(
            self.output_descriptions
                .iter()
                .map(device_description_to_mojom)
                .collect(),
        );
    }

    fn get_associated_output_device_id(
        &self,
        _input_device_id: String,
        callback: Box<dyn FnOnce(Option<String>)>,
    ) {
        callback(self.associated_id.clone());
    }

    fn get_input_device_info(
        &self,
        _input_device_id: String,
        callback: Box<dyn FnOnce(Option<MojomAudioParameters>, Option<String>)>,
    ) {
        callback(
            self.has_input
                .then(|| audio_parameters_to_mojom(&self.input_params)),
            self.associated_id.clone(),
        );
    }
}

/// The adapter on top of the fake `SystemInfo` of the template.
struct TemplateFixture {
    queue: TaskQueue,
    audio_system: AudioSystemToServiceAdapter,
    /// Keeps the receiver of the bound pipe alive.
    _receiver: ReceiverSlot<dyn SystemInfo>,
}

impl TemplateFixture {
    fn new(info: TemplateSystemInfo) -> Self {
        let queue = TaskQueue::default();
        let fake: Rc<dyn SystemInfo> = Rc::new(info);
        let receiver: ReceiverSlot<dyn SystemInfo> = Rc::new(RefCell::new(None));
        let binder: SystemInfoBinder = {
            let receiver = receiver.clone();
            Box::new(move |pending: PendingReceiver<dyn SystemInfo>| {
                *receiver.borrow_mut() = Some(pending.bind(fake.clone()));
            })
        };
        let audio_system = AudioSystemToServiceAdapter::new_without_disconnect_timeout(
            queue.clone(),
            binder,
            Rc::new(TestStrings),
        );
        Self {
            queue,
            audio_system,
            _receiver: receiver,
        }
    }
}

/// Takes the values that a callback pushed, and runs the queue until idle.
fn take_results<T>(queue: &TaskQueue, results: &Results<T>) -> Vec<T> {
    queue.run_until_idle();
    std::mem::take(&mut *results.borrow_mut())
}

fn template_stream_parameters(
    f: &mut TemplateFixture,
    for_input: bool,
    device_id: &str,
) -> Vec<Option<AudioParameters>> {
    let results: Results<Option<AudioParameters>> = Rc::default();
    let sink = results.clone();
    let callback = Box::new(move |params: Option<AudioParameters>| sink.borrow_mut().push(params));
    if for_input {
        f.audio_system
            .get_input_stream_parameters(device_id, callback);
    } else {
        f.audio_system
            .get_output_stream_parameters(device_id, callback);
    }
    take_results(&f.queue, &results)
}

fn template_has_devices(f: &mut TemplateFixture, for_input: bool) -> Vec<bool> {
    let results: Results<bool> = Rc::default();
    let sink = results.clone();
    let callback = Box::new(move |answer: bool| sink.borrow_mut().push(answer));
    if for_input {
        f.audio_system.has_input_devices(callback);
    } else {
        f.audio_system.has_output_devices(callback);
    }
    take_results(&f.queue, &results)
}

fn template_device_descriptions(
    f: &mut TemplateFixture,
    for_input: bool,
) -> Vec<AudioDeviceDescriptions> {
    let results: Results<AudioDeviceDescriptions> = Rc::default();
    let sink = results.clone();
    f.audio_system.get_device_descriptions(
        for_input,
        Box::new(move |descriptions: AudioDeviceDescriptions| sink.borrow_mut().push(descriptions)),
    );
    take_results(&f.queue, &results)
}

fn template_input_device_info(
    f: &mut TemplateFixture,
    input_device_id: &str,
) -> Vec<(Option<AudioParameters>, Option<String>)> {
    let results: Results<(Option<AudioParameters>, Option<String>)> = Rc::default();
    let sink = results.clone();
    f.audio_system.get_input_device_info(
        input_device_id,
        Box::new(move |params: Option<AudioParameters>, id: Option<String>| {
            sink.borrow_mut().push((params, id))
        }),
    );
    take_results(&f.queue, &results)
}

#[test]
fn template_get_input_stream_parameters_normal() {
    let mut f = TemplateFixture::new(TemplateSystemInfo::new());
    let results = template_stream_parameters(&mut f, true, DEFAULT_DEVICE_ID);
    assert_eq!(results.len(), 1);
    assert!(same_params(&results[0], &default_input_params()));
}

#[test]
fn template_get_input_stream_parameters_no_device() {
    let mut info = TemplateSystemInfo::new();
    info.has_input = false;
    let mut f = TemplateFixture::new(info);
    let results = template_stream_parameters(&mut f, true, DEFAULT_DEVICE_ID);
    assert_eq!(results.len(), 1);
    assert!(results[0].is_none());
}

#[test]
fn template_get_output_stream_parameters() {
    let mut f = TemplateFixture::new(TemplateSystemInfo::new());
    let results = template_stream_parameters(&mut f, false, "non-default-device-id");
    assert_eq!(results.len(), 1);
    assert!(same_params(&results[0], &default_output_params()));
}

#[test]
fn template_get_output_stream_parameters_for_default_device_no_devices() {
    let mut info = TemplateSystemInfo::new();
    info.has_output = false;
    let mut f = TemplateFixture::new(info);
    let results = template_stream_parameters(&mut f, false, DEFAULT_DEVICE_ID);
    assert_eq!(results.len(), 1);
    assert!(results[0].is_none());
}

#[test]
fn template_get_output_stream_parameters_for_non_default_device_no_devices() {
    let mut info = TemplateSystemInfo::new();
    info.has_output = false;
    let mut f = TemplateFixture::new(info);
    let results = template_stream_parameters(&mut f, false, "non-default-device-id");
    assert_eq!(results.len(), 1);
    assert!(results[0].is_none());
}

#[test]
fn template_has_input_devices() {
    let mut f = TemplateFixture::new(TemplateSystemInfo::new());
    assert_eq!(template_has_devices(&mut f, true), vec![true]);
}

#[test]
fn template_has_no_input_devices() {
    let mut info = TemplateSystemInfo::new();
    info.has_input = false;
    let mut f = TemplateFixture::new(info);
    assert_eq!(template_has_devices(&mut f, true), vec![false]);
}

#[test]
fn template_has_output_devices() {
    let mut f = TemplateFixture::new(TemplateSystemInfo::new());
    assert_eq!(template_has_devices(&mut f, false), vec![true]);
}

#[test]
fn template_has_no_output_devices() {
    let mut info = TemplateSystemInfo::new();
    info.has_output = false;
    let mut f = TemplateFixture::new(info);
    assert_eq!(template_has_devices(&mut f, false), vec![false]);
}

#[test]
fn template_get_input_device_descriptions_no_input_devices() {
    let mut info = TemplateSystemInfo::new();
    info.output_descriptions = vec![description(
        "output_device_name",
        "output_device_id",
        "group_id",
    )];
    let mut f = TemplateFixture::new(info);
    let results = template_device_descriptions(&mut f, true);
    assert_eq!(results.len(), 1);
    assert!(results[0].is_empty());
}

#[test]
fn template_get_input_device_descriptions() {
    let mut info = TemplateSystemInfo::new();
    info.output_descriptions = vec![description(
        "output_device_name",
        "output_device_id",
        "group_id",
    )];
    info.input_descriptions = vec![
        description("input_device_name1", "input_device_id1", "group_id1"),
        description("input_device_name2", "input_device_id2", "group_id2"),
    ];
    let expected = info.input_descriptions.clone();
    let mut f = TemplateFixture::new(info);
    let results = template_device_descriptions(&mut f, true);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0], expected);
}

#[test]
fn template_get_output_device_descriptions_no_input_devices() {
    let mut info = TemplateSystemInfo::new();
    info.input_descriptions = vec![description(
        "input_device_name",
        "input_device_id",
        "group_id",
    )];
    let mut f = TemplateFixture::new(info);
    let results = template_device_descriptions(&mut f, false);
    assert_eq!(results.len(), 1);
    assert!(results[0].is_empty());
}

#[test]
fn template_get_output_device_descriptions() {
    let mut info = TemplateSystemInfo::new();
    info.input_descriptions = vec![description(
        "input_device_name",
        "input_device_id",
        "group_id",
    )];
    info.output_descriptions = vec![
        description("output_device_name1", "output_device_id1", "group_id1"),
        description("output_device_name2", "output_device_id2", "group_id2"),
    ];
    let expected = info.output_descriptions.clone();
    let mut f = TemplateFixture::new(info);
    let results = template_device_descriptions(&mut f, false);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0], expected);
}

#[test]
fn template_get_associated_output_device_id() {
    let mut info = TemplateSystemInfo::new();
    info.associated_id = Some("associated_id".to_owned());
    let mut f = TemplateFixture::new(info);
    let results: Results<Option<String>> = Rc::default();
    let sink = results.clone();
    f.audio_system.get_associated_output_device_id(
        "",
        Box::new(move |id: Option<String>| sink.borrow_mut().push(id)),
    );
    assert_eq!(
        take_results(&f.queue, &results),
        vec![Some("associated_id".to_owned())]
    );
}

#[test]
fn template_get_input_device_info_no_association() {
    let mut f = TemplateFixture::new(TemplateSystemInfo::new());
    let results = template_input_device_info(&mut f, "non-default-device-id");
    assert_eq!(results.len(), 1);
    assert!(same_params(&results[0].0, &default_input_params()));
    assert_eq!(results[0].1, None);
}

#[test]
fn template_get_input_device_info_with_association() {
    let mut info = TemplateSystemInfo::new();
    info.associated_id = Some("associated_id".to_owned());
    let mut f = TemplateFixture::new(info);
    let results = template_input_device_info(&mut f, "non-default-device-id");
    assert_eq!(results.len(), 1);
    assert!(same_params(&results[0].0, &default_input_params()));
    assert_eq!(results[0].1.as_deref(), Some("associated_id"));
}
