// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `chromeos/ash/components`:
//!
//! - `boca/session_api/session_parser.h` and `.cc`: [`session_parser`].
//! - `browser_context_helper/file_flusher.h` and `.cc`: [`file_flusher`].
//! - `carrier_lock/provisioning_config_fetcher.h`: [`provisioning_config_fetcher`].
//! - `carrier_lock/provisioning_config_fetcher_impl.h` and `.cc`:
//!   [`provisioning_config_fetcher_impl`].
//! - `dbus/usb/usbguard_observer.h`: [`usbguard_observer`].
//! - `emoji/gif_tenor_api_fetcher.h` and `.cc`: [`gif_tenor_api_fetcher`].
//! - `hid_detection/hid_detection_manager.h` and `.cc`: [`hid_detection_manager`].
//! - `login/auth/challenge_response/known_user_pref_utils.h` and `.cc`:
//!   [`known_user_pref_utils`].
//!
//! The crate also has [`shared_url_request_loader`], which is not a C++ file. It
//! is the `RequestLoader` of `components-endpoint-fetcher-s1` over a
//! `SharedURLLoaderFactory`, which the `EndpointFetcher` of the Tenor requests
//! uses.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of the files above is ported. The LOG and VLOG messages are
//! not written, because the crate has no logging (see the differences below).
//!
//! ## Tests not ported
//!
//! None. Every `TEST`, `TEST_F` and `TEST_P` of the four unit test files is
//! ported, with the same inputs and expected values:
//!
//! - `gif_tenor_api_fetcher_unittest.cc`: `FetchCategories`, `FetchFeaturedGifs`,
//!   `FetchGifSearch` and `FetchGifsByIds` are [`gif_tenor_api_fetcher`] tests of
//!   the same names. They send their requests through a fake `RequestLoader`,
//!   which answers each request with the status and body of the C++ test.
//! - `provisioning_config_fetcher_unittest.cc`: the seven tests are
//!   [`provisioning_config_fetcher_impl`] tests named `carrier_lock_request_*`.
//!   They run `request_config` and the response handler through a fake
//!   `SharedURLLoaderFactory` (`test_network`), which records the request and
//!   answers it through the client pipe, and they read the upload from the
//!   recorded request.
//! - `session_parser_unittest.cc` and `file_flusher_unittest.cc`: all tests are
//!   ported, in [`session_parser`] and [`file_flusher`].
//!
//! ## Differences from the C++
//!
//! - `session_parser`: the functions that read the Spotlight feature take a
//!   `FeatureList`, which is passed explicitly here. List items that are
//!   not dictionaries read as empty dictionaries.
//! - `file_flusher`: the flush runs on the thread of the `TaskQueue`, during the
//!   task that starts the job, and not on a thread pool. The callbacks run as
//!   later tasks of the same queue, in the same order. `FileFlusher::new` takes
//!   the queue. Symbolic links are not followed when the directory is read.
//!   Path containment uses whole path components.
//! - `provisioning_config_fetcher_impl`: the API key is a constructor argument
//!   (C++ reads it from the build). `GetSignedConfig` returns bytes. The
//!   `kInitializationFailed` path is taken when no URL loader factory is given.
//!   `ParseFromString` clears the message and keeps the fields it parsed before
//!   a failure, as the C++ does. The loader is stored before the download
//!   starts, so a download that completes at once resets it.
//! - `gif_tenor_api_fetcher`: the `Fetch*` functions are associated functions of
//!   `GifTenorApiFetcher`, generic over the `RequestLoader`, so that a test can
//!   use a fake. The `channel` of `ash::GetChannel()` is a parameter. The
//!   `EndpointFetcher` has no identity, as C++ passes `nullptr`, so the
//!   identity type is [`gif_tenor_api_fetcher::NoIdentity`], which has no value.
//!   `FetchGifSearchCancellable` returns the fetcher, and dropping it cancels the
//!   request. The escaping of query values is the one of `net-base-s1`, which
//!   writes a space as `+`. A NUL in the full GIF URL cuts it, as `GURL(const
//!   char*)` does, but not in the preview URL, which is built from a
//!   `std::string` in C++.
//! - `shared_url_request_loader`: the headers are read by name, because
//!   `HeaderList` has no iterator. Only the names in `KNOWN_REQUEST_HEADERS` are
//!   sent: `Content-Type`, `X-Developer-Key`, `Authorization` and
//!   `x-goog-api-key`. The requests of this crate set no other header. The API
//!   key is one value for every channel. The response headers are parsed without
//!   the time and content-type helpers, and the histograms of the response code
//!   are not recorded. `set_site_for_cookies` uses an empty list of public
//!   suffixes. A request is kept in the loader until it completes, so dropping
//!   the loader cancels it.
//! - `hid_detection_manager`: the delegate is shared (`Rc<RefCell<dyn Delegate>>`),
//!   where C++ holds a raw pointer. Without a delegate, a status change sends
//!   nothing.
//! - `known_user_pref_utils`, `file_flusher`, `hid_detection_manager` and
//!   `provisioning_config_fetcher_impl`: the `LOG` and `VLOG` messages are not
//!   written, since the crate has no logging.
//! - `usbguard_observer`: `CheckedObserver` is not needed, the observer is a trait.

pub mod file_flusher;
pub mod gif_tenor_api_fetcher;
pub mod hid_detection_manager;
pub mod known_user_pref_utils;
pub mod provisioning_config_fetcher;
pub mod provisioning_config_fetcher_impl;
pub mod session_parser;
pub mod shared_url_request_loader;
#[cfg(test)]
mod test_network;
pub mod usbguard_observer;
