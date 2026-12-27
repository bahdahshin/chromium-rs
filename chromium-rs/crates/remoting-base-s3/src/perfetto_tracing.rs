// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/perfetto_tracing.h` and `.cc`.
//!
//! The Perfetto SDK is a library that no crate has, so its calls are the trait
//! [`TraceSink`]. The logic around them is ported here: the track descriptors
//! that are sent and their fields, the thread names that are sent once at
//! start-up and then on each change, the per-screen track registry that is
//! cleared with each trace session, and the frame trace IDs.
//!
//! The C++ observers are called by the Perfetto SDK and by `base`. Here the
//! host calls [`PerfettoTracing::on_thread_name_changed`],
//! [`PerfettoTracing::on_session_setup`] and
//! [`PerfettoTracing::on_session_stop`] at the same moments.
//!
//! The state that the C++ keeps in globals is owned by [`PerfettoTracing`],
//! so each value has its own state and tests can run in parallel.

use std::collections::BTreeSet;

/// Perfetto TrackEvent category `remoting`.
pub const REMOTING_TRACE_CATEGORY: &str = "remoting";
/// Perfetto TrackEvent category `remoting.video`.
pub const REMOTING_VIDEO_TRACE_CATEGORY: &str = "remoting.video";
/// Perfetto TrackEvent category `remoting.debug`.
pub const REMOTING_DEBUG_TRACE_CATEGORY: &str = "remoting.debug";
/// Enabled-categories wildcard for `remoting.*`. It is not a category of
/// `TRACE_EVENT`.
pub const REMOTING_SUBCATEGORIES_PATTERN: &str = "remoting.*";

/// `perfetto::Track`: a track, identified by its UUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    /// The track's UUID.
    pub uuid: u64,
}

/// `perfetto::ThreadTrack`: the track of one OS thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadTrack {
    /// The track itself.
    pub track: Track,
    /// The thread ID.
    pub tid: i32,
    /// Whether the track must not be merged with system tracks.
    pub disallow_merging_with_system_tracks: bool,
}

/// `perfetto::protos::gen::TrackDescriptor`, with the fields that this crate
/// sets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackDescriptor {
    /// The UUID of the track.
    pub uuid: u64,
    /// The UUID of the parent track, or 0 for none.
    pub parent_uuid: u64,
    /// The name of the track.
    pub name: Option<String>,
    /// Whether the track must not be merged with system tracks.
    pub disallow_merging_with_system_tracks: bool,
    /// How tracks with the same parent and name are merged.
    pub sibling_merge_behavior: Option<SiblingMergeBehavior>,
    /// The process that the track belongs to.
    pub process: Option<ProcessDescriptor>,
    /// The thread that the track belongs to.
    pub thread: Option<ThreadDescriptor>,
}

/// `TrackDescriptor::SiblingMergeBehavior`. Only `SIBLING_MERGE_BEHAVIOR_NONE`
/// is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiblingMergeBehavior {
    /// `SIBLING_MERGE_BEHAVIOR_NONE`: siblings with the same name are not
    /// merged.
    None,
}

/// `perfetto::protos::gen::ProcessDescriptor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessDescriptor {
    /// The process ID.
    pub pid: i32,
    /// The process name, if one was given.
    pub process_name: Option<String>,
    /// The command-line arguments. This crate never fills them in, so that
    /// the trace does not record command-line switches.
    pub cmdline: Vec<String>,
}

/// `perfetto::protos::gen::ThreadDescriptor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadDescriptor {
    /// The process ID.
    pub pid: i32,
    /// The thread ID.
    pub tid: i32,
    /// The name of the thread track.
    pub thread_name: String,
}

/// The options of `Tracing::Initialize` that this crate sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TracingInitArgs {
    /// `platform_options.real_process_id`: `base::GetCurrentProcId()`.
    pub real_process_id: i32,
    /// `shmem_size_hint_kb`: 4 MiB.
    pub shmem_size_hint_kb: u32,
    /// `shmem_batch_commits_duration_ms`.
    pub shmem_batch_commits_duration_ms: u32,
    /// `shmem_direct_patching_enabled`.
    pub shmem_direct_patching_enabled: bool,
    /// `use_monotonic_clock`.
    pub use_monotonic_clock: bool,
    /// `disallow_merging_with_system_tracks`.
    pub disallow_merging_with_system_tracks: bool,
    /// `process_uuid`: a non-zero random UUID, so that the SDK does not read
    /// `/proc/self/stat`.
    pub process_uuid: u64,
    /// `log_message_callback = &OnPerfettoLogMessage`. It is always set. The
    /// host must send the SDK's log messages to [`on_perfetto_log_message`].
    pub log_message_callback: bool,
}

/// The calls that this crate makes to the Perfetto SDK and to `base`.
///
/// The in-process backend and the task runner of the SDK's platform are set up
/// by [`TraceSink::initialize`]. The SDK's log callback is wired by the host to
/// [`on_perfetto_log_message`].
pub trait TraceSink {
    /// `perfetto::Tracing::IsInitialized()`.
    fn is_initialized(&self) -> bool;

    /// `perfetto::Tracing::Initialize(init_args)`, with the in-process backend
    /// and the platform on a sequenced task runner of `base`.
    fn initialize(&mut self, args: &TracingInitArgs);

    /// `base::TrackEvent::Register()`.
    fn register_track_events(&mut self);

    /// `InitializeWebRtcModule()`.
    fn initialize_webrtc_module(&mut self);

    /// `base::TrackEvent::AddSessionObserver()`. The host then calls
    /// [`PerfettoTracing::on_session_setup`] and
    /// [`PerfettoTracing::on_session_stop`].
    fn add_session_observer(&mut self);

    /// `base::ThreadIdNameManager::Observer` added. The host then calls
    /// [`PerfettoTracing::on_thread_name_changed`].
    fn add_thread_name_observer(&mut self);

    /// `base::ThreadIdNameManager::RemoveObserver()`.
    fn remove_thread_name_observer(&mut self);

    /// `base::ThreadIdNameManager::GetIds()` with `GetName()` of each ID. A
    /// `None` name is a thread without a name.
    fn thread_ids_and_names(&self) -> Vec<(i32, Option<String>)>;

    /// `base::ThreadIdNameManager::GetNameForCurrentThread()`.
    fn current_thread_name(&self) -> Option<String>;

    /// `base::GetCurrentProcId()`.
    fn current_process_id(&self) -> i32;

    /// `perfetto::ProcessTrack::Current()`.
    fn current_process_track(&self) -> Track;

    /// `perfetto::ThreadTrack::Current()`.
    fn current_thread_track(&self) -> ThreadTrack;

    /// `perfetto::ThreadTrack::ForThread(tid)`.
    fn thread_track(&self, tid: i32) -> ThreadTrack;

    /// `perfetto::NamedTrack(name, id, parent)`, or `NamedTrack::Global` when
    /// `parent` is `None`.
    fn named_track(&self, name: &str, id: u64, parent: Option<Track>) -> Track;

    /// `Track::Serialize()`: a descriptor with the UUIDs of the track set.
    fn serialize_track(&self, track: Track) -> TrackDescriptor;

    /// `base::TrackEvent::SetTrackDescriptor(track, descriptor)`.
    fn set_track_descriptor(&mut self, track: Track, descriptor: TrackDescriptor);

    /// `base::RandUint64()`.
    fn random_u64(&mut self) -> u64;

    /// `perfetto::Tracing::ResetForTesting()`.
    fn reset_for_testing(&mut self);

    /// `logging::ShouldCreateLogMessage(severity)`.
    fn should_create_log_message(&self, severity: i32) -> bool;

    /// `logging::LogMessage(file, line, severity).stream() << message`.
    fn write_log_message(&mut self, file: &str, line: i32, severity: i32, message: &str);
}

/// The log callback of the SDK. Perfetto log levels start at `kLogDebug` (0),
/// and Chromium's severities start at `LOGGING_VERBOSE` (-1), so the
/// severity is the level minus one.
pub fn on_perfetto_log_message<S: TraceSink>(
    sink: &mut S,
    level: i32,
    file: &str,
    line: i32,
    message: &str,
) {
    let severity = level.wrapping_sub(1);
    if !sink.should_create_log_message(severity) {
        return;
    }
    sink.write_log_message(file, line, severity, message);
}

/// Sends the descriptor of the process track, with the process name. The
/// command line is not sent.
fn set_process_track_descriptor<S: TraceSink>(sink: &mut S, process_name: &str) {
    debug_assert!(!process_name.is_empty());
    let process_track = sink.current_process_track();
    let mut descriptor = sink.serialize_track(process_track);
    descriptor.disallow_merging_with_system_tracks = true;
    let pid = sink.current_process_id();
    descriptor.process = Some(ProcessDescriptor {
        pid,
        process_name: (!process_name.is_empty()).then(|| process_name.to_owned()),
        cmdline: Vec::new(),
    });
    sink.set_track_descriptor(process_track, descriptor);
}

/// Sends the descriptor of a thread track. An empty name sends nothing.
fn set_thread_track_descriptor<S: TraceSink>(sink: &mut S, track: ThreadTrack, thread_name: &str) {
    if thread_name.is_empty() {
        return;
    }
    let mut descriptor = sink.serialize_track(track.track);
    if track.disallow_merging_with_system_tracks {
        descriptor.disallow_merging_with_system_tracks = true;
    }
    let pid = sink.current_process_id();
    descriptor.thread = Some(ThreadDescriptor {
        pid,
        tid: track.tid,
        thread_name: thread_name.to_owned(),
    });
    sink.set_track_descriptor(track.track, descriptor);
}

/// The thread name observer. It is registered once, and its first
/// registration sends the names of the threads that exist already. Later
/// trace sessions do not send them again, so that custom track names are not
/// overwritten.
#[derive(Debug, Default)]
struct ThreadNameObserver {
    registered: bool,
}

impl ThreadNameObserver {
    fn register<S: TraceSink>(&mut self, sink: &mut S) {
        if self.registered {
            return;
        }
        self.registered = true;
        sink.add_thread_name_observer();

        // Threads that exist before the start, and the calling thread, which
        // `thread_ids_and_names` leaves out on the main thread.
        for (tid, name) in sink.thread_ids_and_names() {
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                let track = sink.thread_track(tid);
                set_thread_track_descriptor(sink, track, &name);
            }
        }
        if let Some(name) = sink.current_thread_name().filter(|name| !name.is_empty()) {
            let track = sink.current_thread_track();
            set_thread_track_descriptor(sink, track, &name);
        }
    }

    fn unregister<S: TraceSink>(&mut self, sink: &mut S) {
        if self.registered {
            self.registered = false;
            sink.remove_thread_name_observer();
        }
    }
}

/// The screen tracks that have their descriptor in the current trace session.
/// Each session has a new generation, so a descriptor is sent again in each
/// session.
#[derive(Debug)]
struct ScreenTrackRegistry {
    generation: u64,
    registered_screen_ids: BTreeSet<i64>,
}

impl ScreenTrackRegistry {
    /// Adds the session observer once, so that the set is cleared at each
    /// session even when another test resets Perfetto directly.
    fn new<S: TraceSink>(sink: &mut S) -> Self {
        sink.add_session_observer();
        Self {
            generation: 0,
            registered_screen_ids: BTreeSet::new(),
        }
    }

    /// Returns whether the screen has its descriptor, and the current
    /// generation.
    fn is_registered(&self, screen_id: i64) -> (bool, u64) {
        (
            self.registered_screen_ids.contains(&screen_id),
            self.generation,
        )
    }

    /// Marks the screen as registered, unless the generation has changed since
    /// `is_registered` was asked.
    fn mark_registered(&mut self, screen_id: i64, generation: u64) {
        if self.generation == generation {
            self.registered_screen_ids.insert(screen_id);
        }
    }

    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.registered_screen_ids.clear();
    }

    fn on_setup(&mut self) {
        self.reset();
    }

    fn on_stop(&mut self) {
        self.reset();
    }
}

/// The state of the tracing of this process: the SDK, the thread name observer,
/// the screen tracks and the frame trace IDs. The C++ functions of
/// `perfetto_tracing.h` are its methods.
pub struct PerfettoTracing<S: TraceSink> {
    sink: S,
    thread_name_observer: ThreadNameObserver,
    screen_tracks: ScreenTrackRegistry,
    frame_id_prefix: Option<u64>,
    next_frame_counter: u32,
}

impl<S: TraceSink> PerfettoTracing<S> {
    /// Creates the state. The session observer of the screen tracks is added
    /// here, once.
    pub fn new(mut sink: S) -> Self {
        let screen_tracks = ScreenTrackRegistry::new(&mut sink);
        Self {
            sink,
            thread_name_observer: ThreadNameObserver::default(),
            screen_tracks,
            frame_id_prefix: None,
            next_frame_counter: 1,
        }
    }

    /// `InitPerfettoTracing()`. It initializes the SDK once, registers the
    /// categories, names the process track and sends the thread names. It can
    /// be called again to change the process name.
    pub fn init_perfetto_tracing(&mut self, process_name: &str) {
        if !self.sink.is_initialized() {
            let mut process_uuid = 0;
            while process_uuid == 0 {
                process_uuid = self.sink.random_u64();
            }
            let args = TracingInitArgs {
                real_process_id: self.sink.current_process_id(),
                shmem_size_hint_kb: 4 * 1024,
                shmem_batch_commits_duration_ms: 1000,
                shmem_direct_patching_enabled: true,
                use_monotonic_clock: true,
                disallow_merging_with_system_tracks: true,
                process_uuid,
                log_message_callback: true,
            };
            self.sink.initialize(&args);
        }

        self.sink.register_track_events();
        self.sink.initialize_webrtc_module();

        set_process_track_descriptor(&mut self.sink, process_name);
        self.thread_name_observer.register(&mut self.sink);
        self.screen_tracks.reset();
    }

    /// `SetCurrentThreadTrackName()`. It changes the name of the current
    /// thread track, and not the OS name of the thread. Before the SDK is
    /// initialized it does nothing.
    pub fn set_current_thread_track_name(&mut self, thread_name: &str) {
        if !self.sink.is_initialized() {
            return;
        }
        let track = self.sink.current_thread_track();
        set_thread_track_descriptor(&mut self.sink, track, thread_name);
    }

    /// `GetPerfettoScreenTrack()`. The descriptor of the screen track is sent
    /// once for each screen and session, as a child of the process track.
    pub fn get_perfetto_screen_track(&mut self, screen_id: i64) -> Track {
        if !self.sink.is_initialized() {
            return self.sink.named_track("Screen", screen_id as u64, None);
        }

        let process_track = self.sink.current_process_track();
        let screen_track = self
            .sink
            .named_track("Screen", screen_id as u64, Some(process_track));
        let (registered, generation) = self.screen_tracks.is_registered(screen_id);
        if !registered {
            let mut descriptor = self.sink.serialize_track(screen_track);
            descriptor.name = Some(format!("Screen {screen_id}"));
            descriptor.sibling_merge_behavior = Some(SiblingMergeBehavior::None);
            self.sink.set_track_descriptor(screen_track, descriptor);
            self.screen_tracks.mark_registered(screen_id, generation);
        }
        screen_track
    }

    /// `NextPerfettoFrameTraceId()`. The IDs have a random non-zero prefix in
    /// the upper 32 bits, and a counter from 1 in the lower 32 bits.
    pub fn next_perfetto_frame_trace_id(&mut self) -> u64 {
        let prefix = match self.frame_id_prefix {
            Some(prefix) => prefix,
            None => {
                let mut prefix = 0;
                while prefix == 0 {
                    prefix = self.sink.random_u64() & 0xFFFF_FFFF_0000_0000;
                }
                self.frame_id_prefix = Some(prefix);
                prefix
            }
        };
        let counter = self.next_frame_counter;
        self.next_frame_counter = self.next_frame_counter.wrapping_add(1);
        prefix | u64::from(counter)
    }

    /// `ResetPerfettoTracingForTesting()`. Call it only when no trace session
    /// is active.
    pub fn reset_perfetto_tracing_for_testing(&mut self) {
        self.thread_name_observer.unregister(&mut self.sink);
        self.screen_tracks.reset();
        self.sink.reset_for_testing();
    }

    /// `ThreadNameObserver::OnThreadNameChanged()`, called by the host when a
    /// thread is named. It sends the name of the current thread's track once
    /// the SDK is initialized.
    pub fn on_thread_name_changed(&mut self, name: Option<&str>) {
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            return;
        };
        if self.sink.is_initialized() {
            let track = self.sink.current_thread_track();
            set_thread_track_descriptor(&mut self.sink, track, name);
        }
    }

    /// `ScreenTrackRegistry::OnSetup()`, called by the host when a trace
    /// session is set up.
    pub fn on_session_setup(&mut self) {
        self.screen_tracks.on_setup();
    }

    /// `ScreenTrackRegistry::OnStop()`, called by the host when a trace session
    /// stops.
    pub fn on_session_stop(&mut self) {
        self.screen_tracks.on_stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROCESS_UUID: u64 = 1;
    const CURRENT_PID: i32 = 4242;
    const NAMED_TRACK_BASE: u64 = 1000;
    const GLOBAL_TRACK_BASE: u64 = 2000;
    const THREAD_TRACK_BASE: u64 = 3000;

    /// A sink that records the calls. The UUIDs are fixed: screen tracks have
    /// `1000 + id` as parent of the process track, global named tracks have
    /// `2000 + id`, and thread tracks have `3000 + tid`.
    struct FakeSink {
        initialized: bool,
        init_args: Vec<TracingInitArgs>,
        track_event_registrations: u32,
        webrtc_initializations: u32,
        session_observers: u32,
        thread_name_observer_registered: bool,
        thread_names: Vec<(i32, Option<String>)>,
        current_tid: i32,
        current_thread_name: Option<String>,
        descriptors: Vec<(u64, TrackDescriptor)>,
        rng_state: u64,
        min_log_severity: i32,
        logs: Vec<(String, i32, i32, String)>,
    }

    impl FakeSink {
        fn new() -> Self {
            Self {
                initialized: false,
                init_args: Vec::new(),
                track_event_registrations: 0,
                webrtc_initializations: 0,
                session_observers: 0,
                thread_name_observer_registered: false,
                thread_names: Vec::new(),
                current_tid: 0,
                current_thread_name: None,
                descriptors: Vec::new(),
                rng_state: 1,
                min_log_severity: -1,
                logs: Vec::new(),
            }
        }
    }

    fn thread_uuid(tid: i32) -> u64 {
        THREAD_TRACK_BASE + tid as u64
    }

    impl TraceSink for FakeSink {
        fn is_initialized(&self) -> bool {
            self.initialized
        }

        fn initialize(&mut self, args: &TracingInitArgs) {
            self.init_args.push(args.clone());
            self.initialized = true;
        }

        fn register_track_events(&mut self) {
            self.track_event_registrations += 1;
        }

        fn initialize_webrtc_module(&mut self) {
            self.webrtc_initializations += 1;
        }

        fn add_session_observer(&mut self) {
            self.session_observers += 1;
        }

        fn add_thread_name_observer(&mut self) {
            self.thread_name_observer_registered = true;
        }

        fn remove_thread_name_observer(&mut self) {
            self.thread_name_observer_registered = false;
        }

        fn thread_ids_and_names(&self) -> Vec<(i32, Option<String>)> {
            self.thread_names.clone()
        }

        fn current_thread_name(&self) -> Option<String> {
            self.current_thread_name.clone()
        }

        fn current_process_id(&self) -> i32 {
            CURRENT_PID
        }

        fn current_process_track(&self) -> Track {
            Track { uuid: PROCESS_UUID }
        }

        fn current_thread_track(&self) -> ThreadTrack {
            self.thread_track(self.current_tid)
        }

        fn thread_track(&self, tid: i32) -> ThreadTrack {
            ThreadTrack {
                track: Track {
                    uuid: thread_uuid(tid),
                },
                tid,
                disallow_merging_with_system_tracks: false,
            }
        }

        fn named_track(&self, _name: &str, id: u64, parent: Option<Track>) -> Track {
            let base = if parent.is_some() {
                NAMED_TRACK_BASE
            } else {
                GLOBAL_TRACK_BASE
            };
            Track { uuid: base + id }
        }

        fn serialize_track(&self, track: Track) -> TrackDescriptor {
            let parent_uuid = if track.uuid == PROCESS_UUID
                || (GLOBAL_TRACK_BASE..THREAD_TRACK_BASE).contains(&track.uuid)
            {
                0
            } else {
                PROCESS_UUID
            };
            TrackDescriptor {
                uuid: track.uuid,
                parent_uuid,
                ..TrackDescriptor::default()
            }
        }

        fn set_track_descriptor(&mut self, track: Track, descriptor: TrackDescriptor) {
            self.descriptors.push((track.uuid, descriptor));
        }

        fn random_u64(&mut self) -> u64 {
            self.rng_state = self
                .rng_state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.rng_state
        }

        fn reset_for_testing(&mut self) {
            self.initialized = false;
        }

        fn should_create_log_message(&self, severity: i32) -> bool {
            severity >= self.min_log_severity
        }

        fn write_log_message(&mut self, file: &str, line: i32, severity: i32, message: &str) {
            self.logs
                .push((file.to_owned(), line, severity, message.to_owned()));
        }
    }

    fn new_tracing() -> PerfettoTracing<FakeSink> {
        PerfettoTracing::new(FakeSink::new())
    }

    /// Starts a trace session: the descriptors of earlier sessions are
    /// dropped, and the session observer is called.
    fn begin_session(tracing: &mut PerfettoTracing<FakeSink>) {
        tracing.sink.descriptors.clear();
        tracing.on_session_setup();
    }

    fn descriptors_of(sink: &FakeSink, uuid: u64) -> Vec<&TrackDescriptor> {
        sink.descriptors
            .iter()
            .filter(|(sent_uuid, _)| *sent_uuid == uuid)
            .map(|(_, descriptor)| descriptor)
            .collect()
    }

    /// Checks that each screen track has exactly one descriptor in the
    /// session, with the process track as parent, and that no other screen
    /// descriptor was sent.
    fn check_screen_tracks(sink: &FakeSink, expected: &[(Track, &str)]) {
        for (track, name) in expected {
            let found = descriptors_of(sink, track.uuid);
            assert_eq!(found.len(), 1, "descriptors of {name}");
            assert_eq!(found[0].name.as_deref(), Some(*name));
            assert_eq!(found[0].parent_uuid, PROCESS_UUID);
            assert_eq!(
                found[0].sibling_merge_behavior,
                Some(SiblingMergeBehavior::None)
            );
        }
        let screen_count = sink
            .descriptors
            .iter()
            .filter(|(_, descriptor)| {
                descriptor
                    .name
                    .as_deref()
                    .is_some_and(|name| name.starts_with("Screen "))
            })
            .count();
        assert_eq!(screen_count, expected.len());
    }

    #[test]
    fn constants_have_the_chromium_category_names() {
        assert_eq!(REMOTING_TRACE_CATEGORY, "remoting");
        assert_eq!(REMOTING_VIDEO_TRACE_CATEGORY, "remoting.video");
        assert_eq!(REMOTING_DEBUG_TRACE_CATEGORY, "remoting.debug");
        assert_eq!(REMOTING_SUBCATEGORIES_PATTERN, "remoting.*");
    }

    #[test]
    fn process_track_descriptor_sets_name_and_pid_without_cmdline() {
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");

        let process_descriptors: Vec<&TrackDescriptor> = tracing
            .sink
            .descriptors
            .iter()
            .filter(|(_, descriptor)| descriptor.process.is_some())
            .map(|(_, descriptor)| descriptor)
            .collect();
        assert_eq!(process_descriptors.len(), 1);
        let descriptor = process_descriptors[0];
        let process = descriptor.process.as_ref().expect("process descriptor");
        assert_eq!(
            process.process_name.as_deref(),
            Some("CRD UnitTest Process")
        );
        assert_eq!(process.pid, CURRENT_PID);
        assert!(process.cmdline.is_empty());
        assert!(descriptor.disallow_merging_with_system_tracks);
        assert_eq!(descriptor.uuid, PROCESS_UUID);
    }

    #[test]
    fn init_passes_the_chromium_settings_to_the_sdk_once() {
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert_eq!(tracing.sink.init_args.len(), 1);
        let args = &tracing.sink.init_args[0];
        assert_eq!(args.real_process_id, CURRENT_PID);
        assert_eq!(args.shmem_size_hint_kb, 4 * 1024);
        assert_eq!(args.shmem_batch_commits_duration_ms, 1000);
        assert!(args.shmem_direct_patching_enabled);
        assert!(args.use_monotonic_clock);
        assert!(args.disallow_merging_with_system_tracks);
        assert_ne!(args.process_uuid, 0);
        assert!(args.log_message_callback);

        // A second call does not initialize the SDK again.
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert_eq!(tracing.sink.init_args.len(), 1);
    }

    #[test]
    fn registers_chromium_and_webrtc_categories() {
        // The events themselves are recorded by the SDK, so only the calls
        // that the initialization makes are checked here.
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert_eq!(tracing.sink.track_event_registrations, 1);
        assert_eq!(tracing.sink.webrtc_initializations, 1);

        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert_eq!(tracing.sink.track_event_registrations, 2);
        assert_eq!(tracing.sink.webrtc_initializations, 2);
    }

    #[test]
    fn thread_name_observer_records_named_threads() {
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert!(tracing.sink.thread_name_observer_registered);

        // The capture thread is named after the start, so the observer sees it.
        tracing.sink.current_tid = 42;
        tracing.sink.current_thread_name = Some("CRD Capture Thread".to_owned());
        begin_session(&mut tracing);
        tracing.on_thread_name_changed(Some("CRD Capture Thread"));

        let descriptors = descriptors_of(&tracing.sink, thread_uuid(42));
        assert_eq!(descriptors.len(), 1);
        let thread = descriptors[0].thread.as_ref().expect("thread descriptor");
        assert_eq!(thread.thread_name, "CRD Capture Thread");
        assert_eq!(thread.tid, 42);
        assert_eq!(thread.pid, CURRENT_PID);
    }

    #[test]
    fn thread_name_observer_snapshots_existing_threads_only_once() {
        let mut tracing = new_tracing();
        tracing.sink.thread_names = vec![
            (7, Some("CRD Existing".to_owned())),
            (8, None),
            (9, Some(String::new())),
        ];
        tracing.sink.current_tid = 1;
        tracing.sink.current_thread_name = Some("CRD Main".to_owned());
        tracing.init_perfetto_tracing("CRD UnitTest Process");

        let names: Vec<(u64, String)> = tracing
            .sink
            .descriptors
            .iter()
            .filter_map(|(uuid, descriptor)| {
                descriptor
                    .thread
                    .as_ref()
                    .map(|thread| (*uuid, thread.thread_name.clone()))
            })
            .collect();
        assert_eq!(
            names,
            vec![
                (thread_uuid(7), "CRD Existing".to_owned()),
                (thread_uuid(1), "CRD Main".to_owned()),
            ]
        );

        // The second start does not send the names again.
        tracing.sink.descriptors.clear();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert!(tracing
            .sink
            .descriptors
            .iter()
            .all(|(_, descriptor)| descriptor.thread.is_none()));

        // After a reset the observer is registered again, and it snapshots
        // the threads again.
        tracing.reset_perfetto_tracing_for_testing();
        assert!(!tracing.sink.thread_name_observer_registered);
        tracing.sink.descriptors.clear();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert!(tracing.sink.thread_name_observer_registered);
        assert_eq!(descriptors_of(&tracing.sink, thread_uuid(7)).len(), 1);
    }

    #[test]
    fn set_current_thread_track_name_persists_across_sessions() {
        let mut tracing = new_tracing();
        // The OS name of the encoder thread, which the SDK sends at the start.
        tracing.sink.thread_names = vec![(77, Some("CRD VideoEncoder".to_owned()))];
        tracing.init_perfetto_tracing("CRD UnitTest Process");

        tracing.sink.current_tid = 77;
        tracing.set_current_thread_track_name("CRD VideoEncoder (screen_0)");

        // Two more starts, one with a repeated init, do not overwrite the
        // custom name with the OS name.
        for _ in 0..2 {
            tracing.init_perfetto_tracing("CRD UnitTest Process");
        }

        let names: Vec<&str> = tracing
            .sink
            .descriptors
            .iter()
            .filter_map(|(uuid, descriptor)| {
                if *uuid != thread_uuid(77) {
                    return None;
                }
                descriptor
                    .thread
                    .as_ref()
                    .map(|thread| thread.thread_name.as_str())
            })
            .collect();
        assert_eq!(names, ["CRD VideoEncoder", "CRD VideoEncoder (screen_0)"]);
    }

    #[test]
    fn set_current_thread_track_name_does_nothing_before_init() {
        let mut tracing = new_tracing();
        tracing.sink.current_tid = 5;
        tracing.set_current_thread_track_name("CRD VideoEncoder");
        assert!(tracing.sink.descriptors.is_empty());
    }

    #[test]
    fn screen_track_descriptor_registers_parent_for_counters() {
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");

        // First session: screen 0 is asked for twice, screen 1 once.
        begin_session(&mut tracing);
        let screen0 = tracing.get_perfetto_screen_track(0);
        let screen0_again = tracing.get_perfetto_screen_track(0);
        let screen1 = tracing.get_perfetto_screen_track(1);
        assert_eq!(screen0, screen0_again);
        check_screen_tracks(
            &tracing.sink,
            &[(screen0, "Screen 0"), (screen1, "Screen 1")],
        );

        // A second session without a reset also sends the descriptor once.
        begin_session(&mut tracing);
        let screen0 = tracing.get_perfetto_screen_track(0);
        check_screen_tracks(&tracing.sink, &[(screen0, "Screen 0")]);

        // The registry survives a reset and a new start in the same process.
        tracing.reset_perfetto_tracing_for_testing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        begin_session(&mut tracing);
        let screen0 = tracing.get_perfetto_screen_track(0);
        check_screen_tracks(&tracing.sink, &[(screen0, "Screen 0")]);
    }

    #[test]
    fn screen_track_before_init_is_a_global_track_without_descriptor() {
        let mut tracing = new_tracing();
        let track = tracing.get_perfetto_screen_track(0);
        assert_ne!(track.uuid, 0);
        assert_eq!(track.uuid, GLOBAL_TRACK_BASE);
        assert!(tracing.sink.descriptors.is_empty());
    }

    #[test]
    fn coexists_with_base_tracing_environment_in_same_shard() {
        // The base test environment is emulated by the SDK's initialized flag:
        // it starts the SDK on its own, and its reset clears the flag.
        let mut tracing = new_tracing();

        tracing.init_perfetto_tracing("CRD Coexist Process");
        assert!(tracing
            .sink
            .descriptors
            .iter()
            .any(
                |(_, descriptor)| descriptor.process.as_ref().is_some_and(|process| {
                    process.process_name.as_deref() == Some("CRD Coexist Process")
                })
            ));
        tracing.reset_perfetto_tracing_for_testing();

        tracing.init_perfetto_tracing("CRD Standalone Process");
        tracing.reset_perfetto_tracing_for_testing();

        // Before the SDK is initialized, the screen track is a global track.
        tracing.sink.descriptors.clear();
        assert_ne!(tracing.get_perfetto_screen_track(0).uuid, 0);
        assert!(tracing.sink.descriptors.is_empty());

        for _ in 0..2 {
            tracing.sink.initialized = true;
            begin_session(&mut tracing);
            let screen0 = tracing.get_perfetto_screen_track(0);
            check_screen_tracks(&tracing.sink, &[(screen0, "Screen 0")]);
        }

        tracing.init_perfetto_tracing("CRD Reinit Process");
        begin_session(&mut tracing);
        let screen0 = tracing.get_perfetto_screen_track(0);
        check_screen_tracks(&tracing.sink, &[(screen0, "Screen 0")]);
        tracing.reset_perfetto_tracing_for_testing();
    }

    #[test]
    fn generates_non_zero_process_prefixed_ids() {
        let mut tracing = new_tracing();
        let id1 = tracing.next_perfetto_frame_trace_id();
        let id2 = tracing.next_perfetto_frame_trace_id();
        assert_ne!(id1, 0);
        assert_ne!(id1 & 0xFFFF_FFFF_0000_0000, 0);
        assert_eq!(id1 & 0xFFFF_FFFF_0000_0000, id2 & 0xFFFF_FFFF_0000_0000);
        assert_eq!(id2 & 0xFFFF_FFFF, (id1 & 0xFFFF_FFFF) + 1);
    }

    #[test]
    fn log_messages_use_chromium_severity() {
        let mut sink = FakeSink::new();
        sink.min_log_severity = -1;
        // Perfetto level 1 (info) is Chromium's INFO, 0.
        on_perfetto_log_message(&mut sink, 1, "file.cc", 12, "hello");
        // Perfetto level 0 (debug) is LOGGING_VERBOSE, -1.
        on_perfetto_log_message(&mut sink, 0, "file.cc", 13, "verbose");
        assert_eq!(
            sink.logs,
            vec![
                ("file.cc".to_owned(), 12, 0, "hello".to_owned()),
                ("file.cc".to_owned(), 13, -1, "verbose".to_owned()),
            ]
        );

        // A message below the minimum severity is dropped.
        sink.min_log_severity = 0;
        on_perfetto_log_message(&mut sink, 0, "file.cc", 14, "dropped");
        assert_eq!(sink.logs.len(), 2);
    }

    #[test]
    fn session_observer_is_added_once() {
        let mut tracing = new_tracing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        tracing.reset_perfetto_tracing_for_testing();
        tracing.init_perfetto_tracing("CRD UnitTest Process");
        assert_eq!(tracing.sink.session_observers, 1);
    }
}
