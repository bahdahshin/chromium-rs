// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_debug_recording_manager.h` and `.cc`.
//!
//! The manager keeps the helpers in a `BTreeMap`, which orders them by id as
//! the C++ `std::map` does. The helpers are owned by the recorders that
//! `register_debug_recording_source` returns. The manager holds `Weak`
//! references, and the helpers unregister themselves when they are destroyed.
//! The state is shared with the unregister callbacks through an `Rc`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;

use crate::audio_debug_recording_helper::{
    AudioDebugRecorder, AudioDebugRecordingHelper, AudioDebugRecordingStreamType,
    CreateWavFileCallback, DebugRecordingHelper,
};

/// Running id of the recording sources. The C++ global `g_next_stream_id`,
/// which is one per process here too.
static NEXT_STREAM_ID: AtomicU32 = AtomicU32::new(1);

/// Creates the helper for a source. Its `FnOnce` runs when the helper is
/// destroyed. The C++ virtual `CreateAudioDebugRecordingHelper`.
pub type HelperFactory =
    Box<dyn Fn(&AudioParameters, Box<dyn FnOnce()>) -> Rc<dyn DebugRecordingHelper>>;

/// The state that the helpers reach through a `Weak` reference.
#[derive(Default)]
struct State {
    /// Map type from source id to recorder and stream type (input/output).
    helpers: BTreeMap<
        u32,
        (
            Weak<dyn DebugRecordingHelper>,
            AudioDebugRecordingStreamType,
        ),
    >,
    /// Callback for creating debug recording files. When this is set, debug
    /// recording is enabled.
    create_file_callback: Option<CreateWavFileCallback>,
}

/// A manager for audio debug recording that handles registration of data
/// sources and hands them a recorder (AudioDebugRecordingHelper) to feed data
/// to. The recorder will unregister with the manager automatically when
/// deleted. When debug recording is enabled, it is enabled on all recorders and
/// constructs a unique file name for each recorder by using a running ID.
///
/// AudioDebugRecordingManager is created when
/// AudioManager::InitializeDebugRecording() is called. If it is not created,
/// neither is AudioDebugRecordingHelper or AudioDebugFileWriter.
pub struct AudioDebugRecordingManager {
    state: Rc<RefCell<State>>,
    helper_factory: HelperFactory,
}

impl AudioDebugRecordingManager {
    /// Creates a manager whose helpers are AudioDebugRecordingHelper.
    pub fn new() -> Self {
        Self::with_helper_factory(Box::new(
            |params: &AudioParameters,
             on_destruction: Box<dyn FnOnce()>|
             -> Rc<dyn DebugRecordingHelper> {
                AudioDebugRecordingHelper::new(params, Some(on_destruction))
            },
        ))
    }

    /// Creates a manager whose helpers are made by `helper_factory`.
    pub fn with_helper_factory(helper_factory: HelperFactory) -> Self {
        Self {
            state: Rc::new(RefCell::new(State::default())),
            helper_factory,
        }
    }

    /// Enables debug recording. The callback is stored, and it is called for
    /// every registered source.
    pub fn enable_debug_recording(&self, create_file_callback: CreateWavFileCallback) {
        // The helpers are collected first, so that no borrow is held while
        // they run.
        let helpers: Vec<(
            u32,
            Rc<dyn DebugRecordingHelper>,
            AudioDebugRecordingStreamType,
        )> = {
            let mut state = self.state.borrow_mut();
            state.create_file_callback = Some(Rc::clone(&create_file_callback));
            state
                .helpers
                .iter()
                .filter_map(|(&id, (helper, stream_type))| {
                    helper.upgrade().map(|helper| (id, helper, *stream_type))
                })
                .collect()
        };
        for (id, helper, stream_type) in helpers {
            helper.enable_debug_recording(stream_type, id, Rc::clone(&create_file_callback));
        }
    }

    /// Disables debug recording, on all the registered helpers.
    pub fn disable_debug_recording(&self) {
        let helpers: Vec<Rc<dyn DebugRecordingHelper>> = {
            let state = self.state.borrow();
            debug_assert!(state.create_file_callback.is_some());
            state
                .helpers
                .values()
                .filter_map(|(helper, _)| helper.upgrade())
                .collect()
        };
        for helper in &helpers {
            helper.disable_debug_recording();
        }
        self.state.borrow_mut().create_file_callback = None;
    }

    /// Registers a source and returns a wrapped recorder. `stream_type` is
    /// added to the base filename, along with a unique running ID.
    pub fn register_debug_recording_source(
        &self,
        stream_type: AudioDebugRecordingStreamType,
        params: &AudioParameters,
    ) -> Box<dyn AudioDebugRecorder> {
        let id = NEXT_STREAM_ID.fetch_add(1, Ordering::Relaxed);

        // Normally, the manager will outlive the one who registers and owns the
        // returned recorder. But to not require this we use a weak pointer.
        let state = Rc::downgrade(&self.state);
        let recording_helper = (self.helper_factory)(
            params,
            Box::new(move || unregister_debug_recording_source(&state, id)),
        );

        // The callback is copied out first: no borrow of the state is held
        // while the helper runs the callback, which may reach the manager.
        if self.is_debug_recording_enabled() {
            let create_file_callback = self.state.borrow().create_file_callback.clone();
            if let Some(create_file_callback) = create_file_callback {
                recording_helper.enable_debug_recording(stream_type, id, create_file_callback);
            }
        }

        self.state
            .borrow_mut()
            .helpers
            .insert(id, (Rc::downgrade(&recording_helper), stream_type));

        Box::new(RecorderHandle(recording_helper))
    }

    /// Whether debug recording is enabled. The C++ `IsDebugRecordingEnabled`.
    fn is_debug_recording_enabled(&self) -> bool {
        self.state.borrow().create_file_callback.is_some()
    }

    /// The number of registered helpers. Used by the tests.
    #[cfg(test)]
    fn helper_count(&self) -> usize {
        self.state.borrow().helpers.len()
    }
}

impl Default for AudioDebugRecordingManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Unregisters a source. Called when its helper is destroyed.
fn unregister_debug_recording_source(state: &Weak<RefCell<State>>, id: u32) {
    let Some(state) = state.upgrade() else {
        return;
    };
    let removed = state.borrow_mut().helpers.remove(&id);
    assert!(
        removed.is_some(),
        "CHECK(debug_recording_helpers_.contains(id))"
    );
}

/// The recorder that a source owns. Destroying it destroys the helper, unless
/// the manager still holds it, which it never does.
struct RecorderHandle(Rc<dyn DebugRecordingHelper>);

impl AudioDebugRecorder for RecorderHandle {
    fn on_data(&self, source: &AudioBus<'_>) {
        self.0.on_data(source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use media_base_s1::channel_layout::ChannelLayoutConfig;

    /// The stream type expected to be added to the file name.
    const STREAM_TYPE: AudioDebugRecordingStreamType = AudioDebugRecordingStreamType::Output;

    /// The calls to the mock helpers, in order: (stream type, id) for enable,
    /// and the id for disable.
    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Enable(AudioDebugRecordingStreamType, u32),
        Disable(u32),
        Destroyed(u32),
    }

    type Calls = Rc<RefCell<Vec<Call>>>;

    /// Mock to verify enable and disable calls.
    struct MockHelper {
        /// The id that the manager gave in the last enable call.
        id: Cell<u32>,
        calls: Calls,
        on_destruction: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl AudioDebugRecorder for MockHelper {
        fn on_data(&self, _source: &AudioBus<'_>) {}
    }

    impl DebugRecordingHelper for MockHelper {
        fn enable_debug_recording(
            &self,
            stream_type: AudioDebugRecordingStreamType,
            id: u32,
            _create_file_callback: CreateWavFileCallback,
        ) {
            self.id.set(id);
            self.calls.borrow_mut().push(Call::Enable(stream_type, id));
        }

        fn disable_debug_recording(&self) {
            self.calls.borrow_mut().push(Call::Disable(self.id.get()));
        }
    }

    impl Drop for MockHelper {
        fn drop(&mut self) {
            self.calls.borrow_mut().push(Call::Destroyed(self.id.get()));
            // The mock runs the destruction closure, so that the unregister
            // does not depend on the real helper.
            let on_destruction = self.on_destruction.borrow_mut().take();
            if let Some(on_destruction) = on_destruction {
                on_destruction();
            }
        }
    }

    /// The manager whose helpers are mocks. The mocks record their calls in
    /// `calls`. The mock does not know the id that the manager assigns, so its
    /// calls are recorded with the id that the manager passes to enable.
    fn mock_manager(calls: &Calls) -> AudioDebugRecordingManager {
        let calls = Rc::clone(calls);
        AudioDebugRecordingManager::with_helper_factory(Box::new(
            move |_params: &AudioParameters,
                  on_destruction: Box<dyn FnOnce()>|
                  -> Rc<dyn DebugRecordingHelper> {
                Rc::new(MockHelper {
                    id: Cell::new(0),
                    calls: Rc::clone(&calls),
                    on_destruction: RefCell::new(Some(on_destruction)),
                })
            },
        ))
    }

    fn create_wav_file(
        _stream_type: AudioDebugRecordingStreamType,
        _id: u32,
        _reply: Box<dyn FnOnce(Option<std::fs::File>)>,
    ) {
    }

    fn callback() -> CreateWavFileCallback {
        Rc::new(create_wav_file)
    }

    fn params() -> AudioParameters {
        AudioParameters::new(
            media_base_s1::audio_parameters::Format::PcmLinear,
            ChannelLayoutConfig::stereo(),
            48000,
            480,
        )
    }

    /// Ids of the recorders, as the enable calls record them.
    fn enabled_ids(calls: &Calls) -> Vec<u32> {
        calls
            .borrow()
            .iter()
            .filter_map(|c| match c {
                Call::Enable(_, id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    // Shouldn't do anything but store the callback, i.e. no calls to
    // recorders.
    #[test]
    fn enable_disable() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        manager.enable_debug_recording(callback());
        manager.disable_debug_recording();
        assert!(calls.borrow().is_empty());
    }

    // Tests registration and automatic unregistration on destruction of a
    // recorder.
    #[test]
    fn register_automatic_unregister_at_delete() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        let params = params();
        let mut recorders = vec![
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
        ];
        assert_eq!(3, recorders.len());
        assert_eq!(recorders.len(), manager.helper_count());
        while !recorders.is_empty() {
            recorders.pop();
            assert_eq!(recorders.len(), manager.helper_count());
        }
        assert_eq!(0, recorders.len());
    }

    // Registers sources, then enables and disables. The enable calls come in
    // id order, and each helper is disabled.
    #[test]
    fn register_enable_disable() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        let params = params();
        let recorders = vec![
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
        ];
        assert_eq!(3, recorders.len());
        assert_eq!(recorders.len(), manager.helper_count());

        let registered: Vec<u32> = manager.state.borrow().helpers.keys().copied().collect();
        manager.enable_debug_recording(callback());
        assert_eq!(enabled_ids(&calls), registered);
        assert!(enabled_ids(&calls).windows(2).all(|w| w[0] < w[1]));
        // Each source is enabled with its own stream type.
        assert!(calls
            .borrow()
            .iter()
            .all(|c| matches!(c, Call::Enable(t, _) if *t == STREAM_TYPE)));

        calls.borrow_mut().clear();
        manager.disable_debug_recording();
        let disabled = calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Disable(_)))
            .count();
        assert_eq!(disabled, 3);
        drop(recorders);
    }

    // Test enabling first, then registering. This should call enable on the
    // recorders that are registered afterwards.
    #[test]
    fn enable_register_disable() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        manager.enable_debug_recording(callback());

        let params = params();
        let recorders = vec![
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
            manager.register_debug_recording_source(STREAM_TYPE, &params),
        ];
        assert_eq!(3, recorders.len());
        assert_eq!(recorders.len(), manager.helper_count());
        assert_eq!(enabled_ids(&calls).len(), 3);
        assert!(calls
            .borrow()
            .iter()
            .all(|c| matches!(c, Call::Enable(t, _) if *t == STREAM_TYPE)));

        calls.borrow_mut().clear();
        manager.disable_debug_recording();
        let disabled = calls
            .borrow()
            .iter()
            .filter(|c| matches!(c, Call::Disable(_)))
            .count();
        assert_eq!(disabled, 3);
        drop(recorders);
    }

    // The ids of the sources increase, as the process-wide counter does. Other
    // tests use the counter too, so only the order is checked.
    #[test]
    fn source_ids_increase() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        let params = params();
        let _a = manager.register_debug_recording_source(STREAM_TYPE, &params);
        let _b = manager.register_debug_recording_source(STREAM_TYPE, &params);
        manager.enable_debug_recording(callback());
        let enabled = enabled_ids(&calls);
        assert_eq!(enabled.len(), 2);
        assert!(enabled[0] < enabled[1]);
    }

    #[test]
    fn unregister_keeps_others() {
        let calls: Calls = Rc::default();
        let manager = mock_manager(&calls);
        let params = params();
        let first = manager.register_debug_recording_source(STREAM_TYPE, &params);
        let second = manager.register_debug_recording_source(STREAM_TYPE, &params);
        assert_eq!(manager.helper_count(), 2);
        drop(first);
        assert_eq!(manager.helper_count(), 1);
        drop(second);
        assert_eq!(manager.helper_count(), 0);
    }
}
