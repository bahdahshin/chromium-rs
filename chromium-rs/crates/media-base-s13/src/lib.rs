// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/base` and `media/midi`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/base/video_codec_string_parsers.h` and `.cc`, in
//!   [`video_codec_string_parsers`].
//! - `media/midi/message_util.h` and `.cc`, in [`message_util`].
//! - `media/midi/midi_manager.h` and `.cc`, in [`midi_manager`]. The enums and
//!   the struct of `midi_service.mojom` that it uses are in
//!   [`midi_service_mojom`].
//! - The part of `media/midi/midi_service.h` and `.cc` that the manager needs,
//!   in [`midi_service`].
//!
//! ## Not ported
//!
//! - `media/midi/midi_manager.cc`: `MidiManager::Create()` is missing. The
//!   Linux build takes it from `midi_manager_alsa.cc`, which no crate has, and
//!   the Android, Windows and Apple builds take it from their own files. The
//!   body of the fallback for the other platforms is
//!   [`midi_manager::MidiManager::create_on_unsupported_platform`].
//! - `media/midi/midi_service.h` and `.cc`: the default constructor and
//!   `ManagerFactory::Create()`, which choose the platform manager,
//!   `MidiService::task_service()` and `GetTaskRunner()`. They need
//!   `media/midi/task_service.cc` and the threads of the platform managers,
//!   which are in no crate. `MidiService::Shutdown` releases the manager at
//!   once, instead of posting its destruction to a task runner.
//! - `media/midi/midi_manager.h`: `MidiManager::kMaxPendingClientCount` is
//!   [`midi_manager::MidiManager::MAX_PENDING_CLIENT_COUNT`].
//! - `media/base/video_codec_string_parsers.h`: `MEDIA_EXPORT` only sets symbol
//!   visibility, and has no meaning in Rust.
//! - `media/midi/message_util.h`: `MIDI_EXPORT` only sets symbol visibility.
//!
//! ## Tests not ported
//!
//! - `media/base/video_codec_string_parsers_unittest.cc`: all nine TESTs are
//!   ported, in `video_codec_string_parsers::tests`.
//! - `media/midi/message_util_unittest.cc`: both TESTs are ported, in
//!   `message_util::tests`.
//! - `media/midi/midi_manager_unittest.cc`: six of its nine TESTs are ported,
//!   in `midi_manager::tests`: `StartAndEndSession`,
//!   `StartAndEndSessionWithError`, `StartMultipleSessions`,
//!   `TooManyPendingSessions`, `AbortSession` and `ReproduceLifecycleRace`.
//!   Not ported:
//!   - `PlatformMidiManagerTest.CreatePlatformMidiManager` and
//!     `PlatformMidiManagerTest.InstanceIdOverflow`: they start the platform
//!     manager, which is `midi_manager_alsa.cc` on Linux, in no crate. The
//!     second one also needs `TaskService::OverflowInstanceIdForTesting`.
//!   - `MidiManagerTest.MidiManagerAndroidConcurrency`: compiled only for
//!     Android.
//!
//! ## Differences from the C++
//!
//! - Codec ids are `&str`. The C++ takes `std::string_view` of any bytes, but a
//!   codec id that is not UTF-8 is not a valid codec id, and the C++ rejects it
//!   too.
//! - The MIDI manager is single threaded: its state sits in a `RefCell`, and
//!   clients are held with `Weak`, so the manager does not own them. Clients
//!   are `Rc<dyn MidiManagerClient>`.
//! - `MidiManager::get_output_port_state` returns `None` for an unknown port,
//!   where the C++ returns the state of a port that does not exist.
//! - The C++ manager keeps the task runner of the first session, and its
//!   `CompleteInitialization` returns early once that runner is gone. This
//!   port has no thread to check, so the check is not made.
//! - `MidiService::timestamp_to_time_delta_delay` takes the current time as an
//!   argument.
//! - `IsValidWebMIDIData` takes a [`chromium_base::metrics::Histograms`] to
//!   record the SysEx size histogram, instead of a global histogram.
//! - `GetMessageLength` matches every byte, so it has no `NOTREACHED` path.

pub mod message_util;
pub mod midi_manager;
pub mod midi_service;
pub mod midi_service_mojom;
pub mod video_codec_string_parsers;
