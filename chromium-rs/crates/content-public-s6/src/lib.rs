// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of two pairs of files from Chromium:
//!
//! - `content/public/common/content_switches.h` and `.cc`, in
//!   [`content_switches`].
//! - `content/browser/cross_origin_storage/cross_origin_storage_staging_writer.h`
//!   and `.cc`, in [`cross_origin_storage_staging_writer`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `content/public/common/content_switches.h`: eleven switches are declared
//!   there, but no file of the source tree defines them, so their values are
//!   not known and they are not here: `kDisable2dCanvasImageChromium`,
//!   `kDisableDisplayList2dCanvas`, `kEnableDisplayList2dCanvas`,
//!   `kEnableWebVR`, `kForceDisplayList2dCanvas`, `kMHTMLGeneratorOption`,
//!   `kMHTMLSkipNostoreAll`, `kMHTMLSkipNostoreMain`, `kPrefetchArgumentGpu`,
//!   `kPrefetchArgumentOther` and `kPrefetchArgumentRenderer`.
//! - `cross_origin_storage_staging_writer.cc`: the `DLOG` messages are left
//!   out. No `base::SequenceChecker` is used; every method takes `&mut self`.
//!
//! ## Tests not ported
//!
//! - `content/public/common/content_switches.cc` has no unit test.
//! - `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`:
//!   the seven `CrossOriginStorageStagingWriterTest` tests of the file are
//!   ported in `cross_origin_storage_staging_writer`, with the same inputs and
//!   expected values, as the tests named `cpp_*`. The other tests of the file
//!   drive `CrossOriginStorageRegistry`, which is in no crate of this slice.
//! - `cross_origin_storage_unittest.cc` drives the manager of Cross-Origin
//!   Storage, which is in no crate of this slice.
//! - Other tests of `cross_origin_storage_staging_writer` in this crate are
//!   written from the C++ code, not copied from a test file.
//!
//! ## Differences from the C++
//!
//! - `content_switches`: every constant that the `.cc` file defines is here,
//!   including those for Android, iOS, Linux, Windows and the IPC fuzzer. The
//!   ones that only some systems declare have a doc line that says so. Names
//!   lose the leading `k` and are in upper snake case. Some of the C++ comment
//!   blocks are left out: the ones that are about future work.
//! - `cross_origin_storage_staging_writer`: `base::File` is the trait
//!   [`cross_origin_storage_staging_writer::StagingFile`]. `base::FilePath` is a
//!   `PathBuf`. The thread pool, the deletion on a background thread, the
//!   hashing primitives and the data pipe watcher are taken from the trait
//!   [`cross_origin_storage_staging_writer::StagingEnvironment`] and its
//!   `PipeWatcher`. The environment's watcher must make the caller call
//!   `on_data_pipe_readable` on the writer when the pipe is ready.
//! - The writer reads the data pipe with `read(64 KiB)` at a time. The C++
//!   `BeginReadData` gives all the bytes it has, so the writes to the file are
//!   cut at different points. The digest, the file and the results are the
//!   same.
//! - `WriteStream` aborts when the cancellation flag is set, and the callback is
//!   dropped without being run, because the discard that the C++ code calls
//!   first resets it. The Rust port does the same.
//! - `Result` is `StagingWriterResult` in Rust, because `Result` is the standard
//!   type. Its move operations are the Rust moves. A moved-from value is not
//!   dropped, so it does not delete anything, as in the C++.
//! - `CrossOriginStorageStagingWriter::new` takes the default maximum size,
//!   `new_with_max_size_bytes` takes it as an argument.

pub mod content_switches;
pub mod cross_origin_storage_staging_writer;
