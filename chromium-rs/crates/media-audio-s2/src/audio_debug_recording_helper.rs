// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_debug_recording_helper.h` and `.cc`.
//!
//! The helper is always held in an `Rc`, because the reply of the file
//! creation callback refers to it through a `Weak`. The C++ `SequenceChecker`
//! is left out: the helper is used on one thread, and `OnData` is called on
//! that thread too.

use std::cell::RefCell;
use std::fs::File;
use std::rc::{Rc, Weak};

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;

use crate::audio_debug_file_writer::{AudioDebugFileWriter, Ptr};

/// The stream types of debug recording. The C++ `AudioDebugRecordingStreamType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioDebugRecordingStreamType {
    Input = 0,
    Output = 1,
    Loopback = 2,
    VoiceIsolation = 3,
}

/// Interface for feeding data to a recorder.
pub trait AudioDebugRecorder {
    /// If debug recording is enabled, copies audio data and makes sure it's
    /// written on the right thread. Otherwise ignores the data.
    fn on_data(&self, source: &AudioBus<'_>);
}

/// The reply of the file creation, which is called with the file that was
/// created. `None` is a file that is not valid. The C++
/// `base::OnceCallback<void(base::File)>`.
pub type CreateWavFileReply = Box<dyn FnOnce(Option<File>)>;

/// Creates the debug recording file for a stream and calls `reply` with it.
/// The C++ `CreateWavFileCallback`, which is also called repeatedly by the
/// manager.
pub type CreateWavFileCallback = Rc<dyn Fn(AudioDebugRecordingStreamType, u32, CreateWavFileReply)>;

/// A helper that can be enabled and disabled. The manager drives the helpers
/// through this trait, as the C++ manager calls the virtual methods.
pub trait DebugRecordingHelper: AudioDebugRecorder {
    /// Enables debug recording. Runs `create_file_callback` synchronously to
    /// create the debug recording file.
    fn enable_debug_recording(
        &self,
        stream_type: AudioDebugRecordingStreamType,
        id: u32,
        create_file_callback: CreateWavFileCallback,
    );

    /// Disables debug recording, and destroys the file writer.
    fn disable_debug_recording(&self);
}

/// Creates the writers of a helper. The C++ virtual
/// `CreateAudioDebugFileWriter` and `WillDestroyAudioDebugFileWriter`.
pub trait AudioDebugWriterFactory {
    /// Creates a writer for `file`, which is valid.
    fn create_writer(&self, params: &AudioParameters, file: File) -> Ptr;

    /// Notifies that the writer is about to be destroyed. No special action is
    /// required by default.
    fn will_destroy_writer(&self) {}
}

/// The factory that creates the real `AudioDebugFileWriter`.
struct DefaultWriterFactory;

impl AudioDebugWriterFactory for DefaultWriterFactory {
    fn create_writer(&self, params: &AudioParameters, file: File) -> Ptr {
        AudioDebugFileWriter::create(params, Some(file))
    }
}

/// A helper class for those who want to use AudioDebugFileWriter. It handles
/// copying AudioBus data, and creating and deleting the AudioDebugFileWriter
/// at enable and disable. `on_data` and the other methods must be called on
/// the same thread.
pub struct AudioDebugRecordingHelper {
    params: AudioParameters,
    /// The writer. `None` while debug recording is disabled.
    file_writer: RefCell<Option<Ptr>>,
    /// Runs in destructor if set.
    on_destruction_closure: Option<Box<dyn FnOnce()>>,
    writer_factory: Box<dyn AudioDebugWriterFactory>,
    weak_self: Weak<Self>,
}

impl AudioDebugRecordingHelper {
    /// Creates a helper for streams with `params`. `on_destruction_closure`
    /// runs when the helper is destroyed.
    pub fn new(
        params: &AudioParameters,
        on_destruction_closure: Option<Box<dyn FnOnce()>>,
    ) -> Rc<Self> {
        Self::with_writer_factory(
            params,
            on_destruction_closure,
            Box::new(DefaultWriterFactory),
        )
    }

    /// Creates a helper that creates its writers with `writer_factory`.
    pub fn with_writer_factory(
        params: &AudioParameters,
        on_destruction_closure: Option<Box<dyn FnOnce()>>,
        writer_factory: Box<dyn AudioDebugWriterFactory>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            params: params.clone(),
            file_writer: RefCell::new(None),
            on_destruction_closure,
            writer_factory,
            weak_self: weak.clone(),
        })
    }

    /// Passed to the create file callback in enable_debug_recording, to be
    /// called after the debug recording file was created.
    fn start_debug_recording_to_file(&self, file: Option<File>) {
        let mut file_writer = self.file_writer.borrow_mut();
        match file {
            // The C++ logs the error and resets the writer.
            None => *file_writer = None,
            Some(file) => {
                *file_writer = Some(self.writer_factory.create_writer(&self.params, file));
            }
        }
    }
}

impl Drop for AudioDebugRecordingHelper {
    fn drop(&mut self) {
        if let Some(on_destruction_closure) = self.on_destruction_closure.take() {
            on_destruction_closure();
        }
    }
}

impl DebugRecordingHelper for AudioDebugRecordingHelper {
    fn enable_debug_recording(
        &self,
        stream_type: AudioDebugRecordingStreamType,
        id: u32,
        create_file_callback: CreateWavFileCallback,
    ) {
        let weak_self = self.weak_self.clone();
        create_file_callback(
            stream_type,
            id,
            Box::new(move |file| {
                if let Some(helper) = weak_self.upgrade() {
                    helper.start_debug_recording_to_file(file);
                }
            }),
        );
    }

    fn disable_debug_recording(&self) {
        // The writer is taken out first, so that it is destroyed without the
        // borrow held, as the C++ holds no lock while it is destroyed.
        let writer = self.file_writer.borrow_mut().take();
        if let Some(writer) = writer {
            self.writer_factory.will_destroy_writer();
            drop(writer);
        }
    }
}

impl AudioDebugRecorder for AudioDebugRecordingHelper {
    fn on_data(&self, source: &AudioBus<'_>) {
        // The C++ uses a try-lock here, and drops the data when the lock is
        // held. Here a borrow is held only while the writer is changed.
        if let Ok(file_writer) = self.file_writer.try_borrow() {
            if let Some(writer) = file_writer.as_ref() {
                writer.write(source);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::audio_debug_file_writer::AudioDebugWriter;
    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;
    use media_base_s12::audio_sample_types::{Float32SampleTypeTraits, SampleTypeTraits};

    /// The events of the mock writers and factory, in order.
    type Log = Rc<RefCell<Vec<String>>>;

    /// A writer that checks the data it is given against the reference data.
    struct MockWriter {
        log: Log,
        reference: Vec<Vec<f32>>,
    }

    impl AudioDebugWriter for MockWriter {
        fn write(&self, data: &AudioBus<'_>) {
            assert_eq!(self.reference.len() as i32, data.channels());
            for (ch, expected) in self.reference.iter().enumerate() {
                assert_eq!(data.channel(ch as i32), expected.as_slice());
            }
            self.log.borrow_mut().push("write".to_owned());
        }
    }

    impl Drop for MockWriter {
        fn drop(&mut self) {
            self.log.borrow_mut().push("destructor".to_owned());
        }
    }

    struct MockFactory {
        log: Log,
        reference: Vec<Vec<f32>>,
    }

    impl AudioDebugWriterFactory for MockFactory {
        fn create_writer(&self, _params: &AudioParameters, _file: File) -> Ptr {
            self.log.borrow_mut().push("create".to_owned());
            Box::new(MockWriter {
                log: Rc::clone(&self.log),
                reference: self.reference.clone(),
            })
        }

        fn will_destroy_writer(&self) {
            self.log.borrow_mut().push("will_destroy".to_owned());
        }
    }

    fn unique_temp_path() -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "debug_recording_helper_{}_{}.wav",
            std::process::id(),
            n
        ))
    }

    /// A create-file callback that makes a real file, and records the paths.
    fn create_wav_file_callback(
        expected_type: AudioDebugRecordingStreamType,
        expected_id: u32,
        paths: Rc<RefCell<Vec<PathBuf>>>,
    ) -> CreateWavFileCallback {
        Rc::new(move |stream_type, id, reply| {
            assert_eq!(stream_type, expected_type);
            assert_eq!(id, expected_id);
            let path = unique_temp_path();
            let file = File::create(&path).ok();
            // Run the reply with a valid file, so that the writer is created.
            reply(file);
            paths.borrow_mut().push(path);
        })
    }

    fn remove_files(paths: &Rc<RefCell<Vec<PathBuf>>>, expected_count: usize) {
        assert_eq!(paths.borrow().len(), expected_count);
        for path in paths.borrow_mut().drain(..) {
            std::fs::remove_file(&path).expect("the debug recording file can be removed");
        }
    }

    fn helper_with_log(
        params: &AudioParameters,
        reference: Vec<Vec<f32>>,
        log: &Log,
        on_destruction: Option<Box<dyn FnOnce()>>,
    ) -> Rc<AudioDebugRecordingHelper> {
        AudioDebugRecordingHelper::with_writer_factory(
            params,
            on_destruction,
            Box::new(MockFactory {
                log: Rc::clone(log),
                reference,
            }),
        )
    }

    // Creates a helper with an on destruction closure, and verifies that it's run.
    #[test]
    fn test_destruction_closure() {
        let params = AudioParameters::default();
        let log: Log = Rc::default();
        let destroyed = Rc::new(RefCell::new(false));
        let destroyed_in_closure = Rc::clone(&destroyed);
        let helper = helper_with_log(
            &params,
            Vec::new(),
            &log,
            Some(Box::new(move || *destroyed_in_closure.borrow_mut() = true)),
        );
        assert!(!*destroyed.borrow());
        drop(helper);
        assert!(*destroyed.borrow());
    }

    // Verifies that disable can be called without being enabled.
    #[test]
    fn only_disable() {
        let params = AudioParameters::default();
        let log: Log = Rc::default();
        let helper = helper_with_log(&params, Vec::new(), &log, None);
        helper.disable_debug_recording();
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn enable_disable() {
        let params = AudioParameters::default();
        let log: Log = Rc::default();
        let paths = Rc::new(RefCell::new(Vec::new()));
        let helper = helper_with_log(&params, Vec::new(), &log, None);
        let stream_type = AudioDebugRecordingStreamType::Input;
        let callback = create_wav_file_callback(stream_type, 1, Rc::clone(&paths));

        helper.enable_debug_recording(stream_type, 1, Rc::clone(&callback));
        helper.disable_debug_recording();

        helper.enable_debug_recording(stream_type, 1, callback);
        helper.disable_debug_recording();

        assert_eq!(
            log.borrow().as_slice(),
            [
                "create",
                "will_destroy",
                "destructor",
                "create",
                "will_destroy",
                "destructor"
            ]
        );
        remove_files(&paths, 2);
    }

    #[test]
    fn on_data() {
        // Only channel layout and frames per buffer is used in the file writer
        // and AudioBus, the other parameters are ignored.
        let number_of_frames = 100;
        let params = AudioParameters::new(
            Format::PcmLinear,
            ChannelLayoutConfig::stereo(),
            0,
            number_of_frames,
        );

        // Setup some data.
        let number_of_samples = (number_of_frames * params.channels()) as usize;
        // The C++ step is an integer division of int16 max by the frames.
        let step = (i32::from(i16::MAX) / number_of_frames) as f32;
        let source_data: Vec<f32> = (0..number_of_samples).map(|i| i as f32 * step).collect();
        let mut audio_bus = AudioBus::create(params.channels(), number_of_frames);
        let channels = audio_bus.channels() as usize;
        // FromInterleaved<Float32SampleTypeTraits> does not clip the values.
        for ch in 0..channels {
            for frame in 0..number_of_frames as usize {
                let sample = source_data[frame * channels + ch];
                audio_bus.channel_mut(ch as i32)[frame] = Float32SampleTypeTraits::to_float(sample);
            }
        }
        let reference: Vec<Vec<f32>> = (0..params.channels())
            .map(|ch| audio_bus.channel(ch).to_vec())
            .collect();

        let log: Log = Rc::default();
        let paths = Rc::new(RefCell::new(Vec::new()));
        let helper = helper_with_log(&params, reference, &log, None);
        let stream_type = AudioDebugRecordingStreamType::Input;
        let callback = create_wav_file_callback(stream_type, 1, Rc::clone(&paths));

        // Should not do anything.
        helper.on_data(&audio_bus);

        helper.enable_debug_recording(stream_type, 1, Rc::clone(&callback));
        helper.on_data(&audio_bus);
        helper.disable_debug_recording();

        // Enable again, this time with two OnData() calls, then disable, then
        // one call after disabling, which does not write.
        helper.enable_debug_recording(stream_type, 1, callback);
        helper.on_data(&audio_bus);
        helper.on_data(&audio_bus);
        helper.disable_debug_recording();
        helper.on_data(&audio_bus);

        assert_eq!(
            log.borrow().as_slice(),
            [
                "create",
                "write",
                "will_destroy",
                "destructor",
                "create",
                "write",
                "write",
                "will_destroy",
                "destructor",
            ]
        );
        remove_files(&paths, 2);
    }
}
