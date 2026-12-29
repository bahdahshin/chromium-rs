// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/pulse_audio_capturer.{h,cc}`.
//!
//! The C++ keeps the pipe reader in a process-wide `LazyInstance`. Here it is
//! per thread, in a `thread_local`, so tests on different threads do not share
//! it. The environment variable and the command line are passed in, instead of
//! being read from the process.
//!
//! The task runner is a type parameter of [`initialize_pipe_reader`], and the
//! reader is made by a closure that the caller supplies, because the task runner
//! trait is in `remoting-protocol-s1`, which this crate does not depend on.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_proto::remoting::proto::audio::{AudioPacket, AudioPacket_Encoding};
use remoting_base_s2::protocol::audio_source::{AudioSource, PacketCapturedCallback};
use remoting_host_s1::audio_capturer::AudioCapturer;
use remoting_host_s2::audio_silence_detector::AudioSilenceDetector;
use remoting_host_s2::linux::audio_pipe_reader::{
    AudioPipeReaderRef, StreamObserver, BYTES_PER_SAMPLE, CHANNELS, SAMPLING_RATE,
};

/// `kAudioPipeSwitchName`. The legacy command-line switch passed by
/// `linux_me2me_host.py` in M156 and earlier. Kept for in-place host upgrades
/// where the Python supervisor remains running.
const AUDIO_PIPE_SWITCH_NAME: &str = "audio-pipe-name";

/// The environment variable that names the audio pipe.
pub const AUDIO_PIPE_ENV_VAR: &str = "CHROME_REMOTE_DESKTOP_AUDIO_PIPE";

thread_local! {
    /// `g_pulseaudio_pipe_sink_reader`. `None` when no reader was initialized.
    static PULSEAUDIO_PIPE_SINK_READER: RefCell<Option<Rc<AudioPipeReaderRef>>> =
        const { RefCell::new(None) };
}

/// Finds the pipe path: the environment variable if it is set and not empty,
/// else the legacy switch. An empty path means there is none.
fn find_pipe_path(
    get_var: &dyn Fn(&str) -> Option<OsString>,
    command_line: Option<&CommandLine>,
) -> PathBuf {
    if let Some(env_pipe) = get_var(AUDIO_PIPE_ENV_VAR) {
        if !env_pipe.is_empty() {
            return PathBuf::from(env_pipe);
        }
    }
    match command_line {
        Some(command_line) => PathBuf::from(command_line.switch_value(AUDIO_PIPE_SWITCH_NAME)),
        None => PathBuf::new(),
    }
}

/// `PulseAudioCapturer::InitializePipeReader`: must be called to configure the
/// capturer before the first capturer is created. `task_runner` is the handle of
/// the I/O thread, which `create_reader` passes to `AudioPipeReader::create` with
/// the path. Returns true if the pipe reader was initialized.
///
/// `task_runner` is `None` when there is no thread, as in C++. Then no reader is
/// made, and any reader that was set is cleared.
pub fn initialize_pipe_reader<T>(
    task_runner: Option<T>,
    get_var: impl Fn(&str) -> Option<OsString>,
    command_line: Option<&CommandLine>,
    create_reader: impl FnOnce(T, &Path) -> AudioPipeReaderRef,
) -> bool {
    let pipe_reader = match task_runner {
        Some(task_runner) => {
            let pipe_path = find_pipe_path(&get_var, command_line);
            if pipe_path.as_os_str().is_empty() {
                None
            } else {
                Some(Rc::new(create_reader(task_runner, &pipe_path)))
            }
        }
        None => None,
    };
    let initialized = pipe_reader.is_some();
    PULSEAUDIO_PIPE_SINK_READER.with(|reader| *reader.borrow_mut() = pipe_reader);
    initialized
}

/// `PulseAudioCapturer::IsSupported`: true if a pipe reader was initialized on
/// this thread.
pub fn is_supported() -> bool {
    PULSEAUDIO_PIPE_SINK_READER.with(|reader| reader.borrow().is_some())
}

/// `PulseAudioCapturer::Create`: returns `None` if no pipe reader was
/// initialized on this thread.
pub fn create() -> Option<Box<dyn AudioCapturer>> {
    let reader = PULSEAUDIO_PIPE_SINK_READER.with(|reader| reader.borrow().clone())?;
    Some(Box::new(PulseAudioCapturer::new(reader)))
}

/// The observer of the pipe reader, which makes packets from the data that is
/// read. It is the C++ `this` of `PulseAudioCapturer` as an observer.
struct PacketObserver {
    callback: RefCell<Option<PacketCapturedCallback>>,
    silence_detector: RefCell<AudioSilenceDetector>,
}

impl StreamObserver for PacketObserver {
    /// `PulseAudioCapturer::OnDataRead`.
    fn on_data_read(&self, data: Rc<Vec<u8>>) {
        // The C++ DCHECK. With no callback, the data is dropped.
        let callback = self.callback.borrow().clone();
        debug_assert!(callback.is_some());

        let silent = self.silence_detector.borrow_mut().is_silence(&data);
        if silent {
            return;
        }

        let packet = AudioPacket {
            data: vec![data.as_ref().clone()],
            encoding: Some(AudioPacket_Encoding::ENCODING_RAW),
            sampling_rate: Some(SAMPLING_RATE),
            bytes_per_sample: Some(BYTES_PER_SAMPLE),
            channels: Some(CHANNELS),
            ..AudioPacket::default()
        };
        if let Some(callback) = callback {
            callback(Box::new(packet));
        }
    }
}

/// `PulseAudioCapturer`: captures audio by reading samples from a PulseAudio
/// "pipe" sink.
pub struct PulseAudioCapturer {
    pipe_reader: Rc<AudioPipeReaderRef>,
    observer: Rc<PacketObserver>,
}

impl PulseAudioCapturer {
    /// The constructor, which takes the pipe reader.
    fn new(pipe_reader: Rc<AudioPipeReaderRef>) -> Self {
        Self {
            pipe_reader,
            observer: Rc::new(PacketObserver {
                callback: RefCell::new(None),
                silence_detector: RefCell::new(AudioSilenceDetector::new(0)),
            }),
        }
    }

    /// The observer that is registered with the pipe reader.
    fn observer_ref(&self) -> Rc<dyn StreamObserver> {
        self.observer.clone()
    }
}

impl Drop for PulseAudioCapturer {
    /// `~PulseAudioCapturer`: removes the observer from the pipe reader.
    fn drop(&mut self) {
        self.pipe_reader.remove_observer(&self.observer_ref());
    }
}

impl AudioSource for PulseAudioCapturer {
    /// `PulseAudioCapturer::Start`.
    fn start(&mut self, callback: PacketCapturedCallback) -> bool {
        *self.observer.callback.borrow_mut() = Some(callback);
        self.observer
            .silence_detector
            .borrow_mut()
            .reset(SAMPLING_RATE.0, CHANNELS.0);
        self.pipe_reader.add_observer(&self.observer_ref());
        true
    }
}

impl AudioCapturer for PulseAudioCapturer {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of `CHROME_REMOTE_DESKTOP_AUDIO_PIPE` in these tests: unset.
    fn no_env(_name: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn not_supported_without_env_var_or_switch() {
        let command_line = CommandLine::from_argv(["program"]);
        let created = initialize_pipe_reader(Some(()), no_env, Some(&command_line), |_, _| {
            panic!("no reader is made without a pipe path")
        });
        assert!(!created);
        assert!(!is_supported());
        assert!(create().is_none());
    }

    #[test]
    fn no_task_runner_means_no_reader() {
        let command_line = CommandLine::from_argv(["program", "--audio-pipe-name=/tmp/pipe"]);
        let created: bool =
            initialize_pipe_reader::<()>(None, no_env, Some(&command_line), |_, _| {
                panic!("no reader is made without a task runner")
            });
        assert!(!created);
        assert!(!is_supported());
    }

    #[test]
    fn pipe_path_prefers_non_empty_env_var() {
        let command_line = CommandLine::from_argv(["program", "--audio-pipe-name=switch_pipe"]);
        let env = |name: &str| (name == AUDIO_PIPE_ENV_VAR).then(|| OsString::from("env_pipe"));
        assert_eq!(
            find_pipe_path(&env, Some(&command_line)),
            PathBuf::from("env_pipe")
        );
        let empty_env = |name: &str| (name == AUDIO_PIPE_ENV_VAR).then(OsString::new);
        assert_eq!(
            find_pipe_path(&empty_env, Some(&command_line)),
            PathBuf::from("switch_pipe")
        );
        assert_eq!(find_pipe_path(&no_env, None), PathBuf::new());
    }

    fn packet_observer(threshold: i32) -> (PacketObserver, Rc<RefCell<Vec<AudioPacket>>>) {
        let packets = Rc::new(RefCell::new(Vec::new()));
        let packets_in_callback = packets.clone();
        let callback: PacketCapturedCallback = Rc::new(move |packet| {
            packets_in_callback.borrow_mut().push(*packet);
        });
        let observer = PacketObserver {
            callback: RefCell::new(Some(callback)),
            silence_detector: RefCell::new(AudioSilenceDetector::new(threshold)),
        };
        observer
            .silence_detector
            .borrow_mut()
            .reset(SAMPLING_RATE.0, CHANNELS.0);
        (observer, packets)
    }

    #[test]
    fn non_silent_data_is_sent_as_raw_packet() {
        let (observer, packets) = packet_observer(0);
        // Non-silent samples, as in the C++ tests.
        let non_silent_samples = vec![1_u8; 16];
        observer.on_data_read(Rc::new(non_silent_samples.clone()));

        let packets = packets.borrow();
        assert_eq!(packets.len(), 1);
        let packet = &packets[0];
        assert_eq!(packet.data.len(), 1);
        assert_eq!(packet.data[0], non_silent_samples);
        assert_eq!(packet.encoding, Some(AudioPacket_Encoding::ENCODING_RAW));
        assert_eq!(packet.sampling_rate, Some(SAMPLING_RATE));
        assert_eq!(packet.bytes_per_sample, Some(BYTES_PER_SAMPLE));
        assert_eq!(packet.channels, Some(CHANNELS));
    }

    #[test]
    fn silent_data_is_dropped() {
        let (observer, packets) = packet_observer(0);
        // The detector counts silent bytes, and a packet is silence once more than
        // sampling rate * channels (48000 * 2 = 96000) of them have been seen.
        observer.on_data_read(Rc::new(vec![0_u8; 96_002]));
        assert!(packets.borrow().is_empty());
        // Short data is not silence yet.
        observer.on_data_read(Rc::new(vec![0_u8; 16]));
        assert!(packets.borrow().is_empty());
    }
}
