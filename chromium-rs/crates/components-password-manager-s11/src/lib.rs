// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/password_manager/core/browser`,
//! and of two files of other directories that were in the same slice.
//!
//! C++ files covered:
//!
//! - `components/password_manager/core/browser/export/csv_writer.h` and `.cc`
//!   as [`csv_writer`]
//! - `components/password_manager/core/browser/first_cct_page_load_passwords_ukm_recorder.h`
//!   and `.cc` as [`first_cct_page_load_passwords_ukm_recorder`]
//! - `components/password_manager/core/browser/password_requirements_service.h`
//!   and `.cc` as [`password_requirements_service`]
//! - `components/password_manager/core/browser/password_reuse_detector_impl.h`
//!   and `.cc` as [`password_reuse_detector_impl`]
//! - `components/password_manager/core/browser/remote_actor/remote_actor_config.h`
//!   and `.cc` as [`remote_actor_config`]
//! - `components/password_manager/core/browser/remote_actor/remote_actor_credential_permission_client.h`
//!   and `.cc` as [`remote_actor_credential_permission_client`]
//! - `components/password_manager/core/browser/sharing/password_sharing_recipients_downloader.h`
//!   and `.cc` as [`password_sharing_recipients_downloader`]
//! - `printing/backend/print_backend_dummy.cc` as [`print_backend_dummy`]. The
//!   C++ file is compiled only without `PRINT_BACKEND_AVAILABLE`; the port
//!   keeps its behaviour and is not selected on any platform here.
//! - `gpu/command_buffer/client/gles2_lib.h` and `.cc` as [`gles2_lib`]
//!
//! `lru_cache` is not a C++ file: it is the cache that
//! `password_requirements_service` uses in place of the C++ `LRUCache`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the files above is left out.
//!
//! ## Tests not ported
//!
//! - The unit tests of `password_requirements_service_unittest.cc` and
//!   `password_reuse_detector_impl_unittest.cc` use the C++ fixtures with a
//!   single-thread task environment and a mock clock. The Rust tests use the
//!   [`chromium_base::task::TaskQueue`] and fakes of the same behavior, and
//!   the same inputs and expected values.
//! - The UKM tests are not compared with the metric definitions of `ukm.xml`,
//!   which are not in this tree. The names of the entries and metrics are
//!   the C++ strings.
//! - `remote_actor_credential_permission_client_unittest.cc` and
//!   `password_sharing_recipients_downloader_unittest.cc` are ported in the
//!   modules of the same names, with the same inputs and expected values. The
//!   C++ fixtures are replaced by a fake transport.
//! - `gpu/command_buffer/client` has no unit test for `gles2_lib`, and
//!   `printing/backend` has none for `print_backend_dummy`.
//!
//! ## Differences from the C++
//!
//! - `PasswordReuseDetectorImpl` is not generic over `GaiaUrlEnvironment`. The
//!   constructor takes the Gaia origin check as a closure, so that no fake of
//!   the Gaia URL environment is needed. The check is the same for the
//!   Gaia URLs of the tests.
//! - The password hashes take the primitives and the random source as
//!   parameters, instead of using the global ones.
//! - `create_password_requirements_service` takes the spec downloader as
//!   an `Option<Rc<dyn SpecDownloader>>`, in place of the C++
//!   `SharedURLLoaderFactory`. The caches are `Rc<RefCell<_>>`, not
//!   `WeakPtr`, and no user callback runs while a `RefCell` is borrowed.
//! - `csv_writer` only ports the Linux end-of-line `"\n"`. The Windows branch
//!   is not ported, because it is not compiled on this target.
//! - `VLOG` and `DVLOG` logging is not ported. The sequence checkers are not
//!   ported, because Rust's ownership rules already keep one owner per value.
//! - `CHECK` becomes `assert!`. No code path that handles external data panics.
//! - The permission client takes its transport and its command line as values.
//!   Its completion callbacks run before the call returns, since the transport
//!   answers inside `start`. The C++ posts those tasks.
//! - The recipients downloader does not call the OAuth token fetcher or the
//!   `SimpleURLLoader` itself. The embedder starts them through
//!   `PasswordSharingRecipientsTransport`, and reports their results with
//!   `access_token_fetched` and `on_simple_loader_complete`.
//! - `gles2_lib` keeps the GL context as `Rc<dyn Any>` in a thread-local, since
//!   `GLES2Interface` is not dyn compatible. `get_gl_context::<T>()` downcasts it.

pub mod csv_writer;
pub mod first_cct_page_load_passwords_ukm_recorder;
pub mod gles2_lib;
pub mod lru_cache;
pub mod password_requirements_service;
pub mod password_reuse_detector_impl;
pub mod password_sharing_recipients_downloader;
pub mod print_backend_dummy;
pub mod remote_actor_config;
pub mod remote_actor_credential_permission_client;
