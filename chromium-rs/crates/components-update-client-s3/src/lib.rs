// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/net/network_impl.{h,cc}`,
//! `components/update_client/url_fetcher_downloader.{h,cc}` and
//! `components/zucchini/imposed_ensemble_matcher.{h,cc}`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/update_client/net/network_impl.cc` and `.h`: ported, with the
//!   differences below. The traffic annotation is a constant of the C++ build
//!   and has no code here.
//! - `BuildDownloadResourceRequest()` raises the request priority in
//!   Chrome for Testing builds (`CHROME_FOR_TESTING`). That build flag is not
//!   set in this port, so the priority stays at the default.
//! - Log output (`LOG(INFO)`, `LOG(WARNING)`, `LOG(ERROR)`, `VLOG(1)`) of
//!   `network_impl.cc`, `url_fetcher_downloader.cc` and
//!   `imposed_ensemble_matcher.cc`.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE()` of `url_fetcher_downloader.cc`: the
//!   sequence checks are not ported, since the caller owns the sequence.
//!
//! ## Tests
//!
//! All 71 `TEST` cases of the C++ tests are ported, with the same names in
//! snake_case:
//!
//! - `components/update_client/net/network_impl_unittest.cc`: all 48 tests, in
//!   `net/network_impl/tests.rs`. The loader is a canned fake, and the test
//!   pumps one sequence and a mock clock, instead of the C++ thread pool.
//! - `components/update_client/url_fetcher_downloader_unittest.cc`: all 22
//!   tests, in `url_fetcher_downloader/tests.rs`. They use the real
//!   `NetworkFetcherImpl` over a canned loader, real temporary directories and
//!   `ReferencePrimitives`, a fake histogram and clock, and scripted fetchers
//!   for the completions that the C++ fakes script.
//! - `components/zucchini/imposed_ensemble_matcher_unittest.cc`: the one test,
//!   `imposed_match_parser`, in `imposed_ensemble_matcher.rs`.
//!
//! The C++ `FRIEND_TEST` cases of `url_fetcher_downloader.h` are among the 22.
//!
//! ## Differences from the C++
//!
//! - `network::SimpleURLLoader` is the trait `net::SimpleUrlLoader`, created by
//!   a `SimpleUrlLoaderFactory`. The loader is not part of this crate, and the
//!   caller provides it. A loader never runs a callback inside the call that
//!   starts the transfer.
//! - `base::SequenceBound<ResumableFileWriter>` runs on the sequence of
//!   `FetcherDeps::file_sequence()`, and the reply runs on
//!   `FetcherDeps::sequence()`. The no-progress timers are `OneShotTimer`.
//! - The callbacks of the network fetcher and of the downloader hold the
//!   owner through a `Weak` reference. The C++ `base::BindOnce` holds a
//!   reference count, so a callback can keep the downloader alive there.
//!   Here a callback that runs after the owner is gone does nothing.
//! - A destroyed downloader closes its file as a failed request, as the C++
//!   destructor does. A callback that drops the owner is detected through the
//!   `destroyed` flag, not through a weak pointer.
//! - `GetStringHeader()` reads the header value as UTF-8 with replacement
//!   characters, because `NetworkFetcher` takes `&str` for the ETag, the
//!   server proof and the other headers. A header value that is not UTF-8 is
//!   changed in that case.
//! - `base::TRIM_ALL` on header values trims the six ASCII whitespace bytes.
//!   The C++ `Content-Range` arithmetic is checked: a range whose length
//!   overflows is an invalid response.
//! - The partial download file names and the cache directory names are the
//!   constants of `components-zucchini-s2::utils`.
//! - `ImposedEnsembleMatcher` takes the list of disassemblers as a
//!   [`components_zucchini_s1::element_detection::Disassemblers`] argument. The
//!   C++ uses the global list of `DetectElementFromDisassembler()`.
//! - The imposed matches are a byte string (`Vec<u8>`), as a C++ `std::string`
//!   may hold any bytes.

pub mod imposed_ensemble_matcher;
pub mod net;
pub mod url_fetcher_downloader;
