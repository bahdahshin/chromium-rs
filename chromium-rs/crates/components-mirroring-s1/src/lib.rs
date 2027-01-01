// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/mirroring/service`,
//! `components/sessions/core`, `components/exo` and `components/drive`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sessions/core/session_command.{h,cc}`: [`session_command`].
//! - `components/sessions/core/command_storage_features.{h,cc}`:
//!   [`command_storage_features`].
//! - `components/sessions/core/serialized_user_agent_override.{h,cc}`:
//!   [`serialized_user_agent_override`].
//! - `components/mirroring/service/mirroring_features.{h,cc}`:
//!   [`mirroring_features`].
//! - `components/mirroring/service/mirroring_logger.{h,cc}`:
//!   [`mirroring_logger`].
//! - `components/mirroring/service/text_document_content.{h,cc}`:
//!   [`text_document_content`].
//! - `components/exo/security_delegate.h`: [`security_delegate`].
//! - `components/exo/surface_observer.h`: [`surface_observer`].
//! - `components/exo/wayland/wayland_input_delegate.{h,cc}`:
//!   [`wayland_input_delegate`].
//! - `components/exo/wayland/zcr_remote_shell_event_mapping.h`:
//!   [`zcr_remote_shell_event_mapping`].
//! - `components/exo/wayland/serial_tracker.{h,cc}`: [`serial_tracker`].
//! - `components/drive/drive_api_util.{h,cc}`: [`drive_api_util`].
//! - `components/drive/event_logger.{h,cc}`: [`event_logger`].
//! - `components/drive/file_system_core_util.{h,cc}`: [`file_system_core_util`].
//!
//! The crate is not complete. The files listed below are not ported.
//!
//! ## Not ported
//!
//! - The LOG, VLOG and DVLOG messages of all the files above. The
//!   [`mirroring_logger`] passes its messages to the
//!   [`mirroring_logger::SessionObserver`] trait instead of the console.
//!
//! ## Tests not ported
//!
//! - `components/exo/wayland/serial_tracker_unittest.cc`
//!   (`SerialTrackerTest.CheckButtonsSeparately`): it runs the Wayland server
//!   of `components/exo/wayland/server.cc` with a test client and the UI event
//!   generator (`WaylandServerTest`). Neither is in a crate, and the test needs
//!   them, not only [`serial_tracker`]. The other behaviour of the tracker is
//!   tested with a counting display in `serial_tracker`.
//!
//! The other tests of the test files are ported, with the same inputs and
//! expected values. `drive_api_util`'s `GetMd5Digest` test uses a reference MD5
//! in the test code, which is checked against the digest of the C++ test. The
//! `ClonePreservesOversizedPickleWithoutSizeWrap` test of `session_command` is
//! compiled only without `debug_assertions`, as the C++ test is compiled only
//! without DCHECK. The files without C++ tests (`mirroring_logger`,
//! `security_delegate`, `surface_observer`, `wayland_input_delegate` and
//! `zcr_remote_shell_event_mapping`) have tests that check the behaviour written
//! here instead.
//!
//! ## Differences from the C++
//!
//! - The feature states and parameters are read from a `FeatureList` that the
//!   caller passes in. C++ reads a global list.
//! - `DCHECK` is `debug_assert!`.
//! - Strings that may hold any bytes are `Vec<u8>` or `&[u8]`: the escaped query
//!   text, the resource IDs, the UA override and its metadata. Values read from a
//!   `.gdoc` file are `String`, because `base::Value` holds UTF-8 text.
//! - `LogSeverity` is defined in [`event_logger`], with the values of
//!   `base/logging/log_severity.h`. It is not taken from a crate, since no crate
//!   ports that header.
//! - The encryptor tests use a test cipher in `session_command`. It adds a tag
//!   that `open` checks, so wrong data is rejected, but it is not AES-GCM. No
//!   crate has AES-GCM, and `GetTestEncryptorForTesting` is not in any crate.
//! - `SessionCommand::GetContents<T>` is [`session_command::SessionCommand::get_contents_struct`],
//!   which takes any type that implements [`session_command::PlainData`]. That
//!   trait is written for the integer and float types and arrays of them, which
//!   have no padding. A byte view of any other `T` needs `unsafe`.
//!   [`session_command::SessionCommand::get_contents`] takes a byte slice.
//! - `EventLogger` takes `when` from the system clock, as `base::Time::Now()`.
//! - The JSON of a `.gdoc` file is read with the Chromium extensions (comments,
//!   newlines in strings, `\x` escapes), as the C++ file reader does.
//! - `SerializedUserAgentOverride::estimate_memory_usage` follows the C++ rule for
//!   a string: nothing when it is stored inline, otherwise capacity plus one. The
//!   inline size of 22 bytes is the libc++ value. It was not compared with the C++
//!   headers, and a Rust `Vec` capacity is not a C++ string capacity.
//! - `SerialTracker::shutdown` drops the display handle. `wl_display_next_serial`
//!   is the [`serial_tracker::WlDisplay`] trait.
//! - The MD5 of `get_md5_digest` takes the [`crypto_obsolete_s1::primitives::ObsoletePrimitives`]
//!   of the caller.
//! - `convert_changestamp_to_start_page_token` wraps on `i64::MAX`.
//! - [`mirroring_logger::MirroringLogger`] takes the observer as an
//!   `Option<Arc<dyn SessionObserver>>`, since the C++ `mojo::Remote` of
//!   `mojom::SessionObserver` is in no crate. `None` is an unbound remote. A call
//!   from another thread is posted to the thread of the queue that the logger
//!   was made with, and it is dropped if the logger is gone by then.
//! - [`text_document_content::TextDocumentContent::render`] returns an
//!   `Rc<VideoFrame>`. The C++ `CHECK(frame)` is a panic. The scroll offset is
//!   added with `wrapping_add` and reduced with `rem_euclid`, which gives the
//!   same rows as the C++ `%` with a fix-up for every offset that does not
//!   overflow `int`.
//! - In `TextDocumentContent`, the C++ draws a glyph and then draws a random gap
//!   in one sum, where the order of the two calls is not fixed. The port draws the
//!   glyph first.
//! - `SecurityDelegate` and `SurfaceObserver` take `aura::Window` and
//!   `exo::Surface` as an associated type, since neither is in a crate. The
//!   `ui::FileInfo` fields are `PathBuf`, and the `SendDataCallback` receives an
//!   `Rc<[u8]>` in place of `scoped_refptr<base::RefCountedMemory>`.
//!   `ui::EndpointType` is the type of `ui-base-s3`.
//! - `OverlayPriority` of [`surface_observer`] is declared in `exo/surface.h`,
//!   which no crate ports. Its values are those of that declaration.

pub mod command_storage_features;
pub mod drive_api_util;
pub mod event_logger;
pub mod file_system_core_util;
pub mod mirroring_features;
pub mod mirroring_logger;
pub mod security_delegate;
pub mod serial_tracker;
pub mod serialized_user_agent_override;
pub mod session_command;
pub mod surface_observer;
pub mod text_document_content;
pub mod wayland_input_delegate;
pub mod zcr_remote_shell_event_mapping;
