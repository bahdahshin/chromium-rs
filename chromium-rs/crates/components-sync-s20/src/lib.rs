// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of `components/sync/nigori` and related code:
//!
//! - `components/sync/nigori/nigori_sync_bridge_impl.{h,cc}`, in
//!   [`nigori_sync_bridge_impl`].
//! - `components/feed/core/v2/algorithm.h`, in [`algorithm`].
//! - `gpu/command_buffer/service/drm_modifiers_filter_dawn.{h,cc}`, in
//!   [`drm_modifiers_filter_dawn`].
//! - `gpu/command_buffer/service/drm_modifiers_filter_vulkan.{h,cc}`, in
//!   [`drm_modifiers_filter_vulkan`].
//! - `components/safe_browsing/core/browser/sync/safe_browsing_primary_account_token_fetcher.{h,cc}`,
//!   in [`safe_browsing_primary_account_token_fetcher`].
//! - `components/safe_browsing/core/browser/sync/safe_browsing_sync_observer_impl.{h,cc}`,
//!   in [`safe_browsing_sync_observer_impl`].
//! - `components/feed/core/v2/public/ntp_feed_content_fetcher.{h,cc}`, in
//!   [`ntp_feed_content_fetcher`].
//! - `chrome/services/file_util/regular_archive_analysis_delegate.{h,cc}`, in
//!   [`regular_archive_analysis_delegate`].
//! - `chrome/services/file_util/single_file_tar_xz_file_extractor.{h,cc}`, in
//!   [`single_file_tar_xz_file_extractor`].
//!
//! The `DrmModifiersFilter` interface of `ui/gfx` has no crate here, so it is
//! in [`drm_modifiers_filter`].
//!
//! ## State
//!
//! This crate has not been accepted, because the values in the 92 tests of the
//! Nigori bridge have not been compared with the C++, and one of these tests
//! lacks a check.
//!
//! ## Not ported
//!
//! Every function of the files above is in `PORTED.tsv`, with a Rust name. The
//! parts that are not in this crate are the ones below.
//!
//! - The RAR parts of `regular_archive_analysis_delegate` are generic type
//!   parameters, not the unrar classes. `third_party/unrar/google/unrar_delegates.h`
//!   is not in the tree, so `RarReaderDelegate` and `RarWriterDelegate` are
//!   supplied by the caller with `From<File>`.
//! - The LZMA SDK is not in the tree. The xz decoder is the trait
//!   [`single_file_tar_xz_file_extractor::XzUnpacker`], which the caller
//!   implements. The CRC tables that the C++ constructor makes are the decoder's
//!   business, so the constructor here makes no tables.
//! - The zip library (`third_party/zlib/google`) is not in the tree. Its reader
//!   and writer delegates are the traits `ReaderDelegate` and
//!   `FileWriterDelegate` in `regular_archive_analysis_delegate`.
//!
//! ## Tests not ported
//!
//! The C++ tests of these files that are not ported are listed below. All 92
//! tests of `components/sync/nigori/nigori_sync_bridge_impl_unittest.cc` are
//! ported, with the fakes of the fixture, under their C++ names in snake case.
//!
//! `chrome/services/file_util/single_file_tar_xz_file_extractor_unittest.cc`:
//!
//! - `SingleFileTarXzFileExtractorTest.Extract`, `ZeroByteFile`, `ExtractBigFile`
//!   and `CorruptedFile` read `.tar.xz` files of `chrome/test/data/image_writer_private`.
//!   These files are not in the source tree, and the xz decoder is the caller's
//!   trait, so these four tests cannot run here. The in-memory tests of
//!   `single_file_tar_xz_file_extractor` cover the same inputs as far as they
//!   can be built in memory: a tar archive of `foo\n`, an empty file and 2 MiB of
//!   zeros, with a pass-through decoder. They check the extraction loop, the tar
//!   reader and the results, not the decompression.
//! - `SingleFileTarXzFileExtractorTest.ExtractNonExistentTarXz` is ported as
//!   `non_existent_tar_xz_gives_generic_error`.
//!
//! `components/feed/core/v2/algorithm_unittest.cc`, all four tests, are ported
//! as `diff_sorted_range` tests. `components/feed/core/v2/public/ntp_feed_content_fetcher_unittest.cc`
//! has no `TEST` macros. `drm_modifiers_filter_vulkan_unittest.cc` has one test,
//! ported as `filter_unsupported`. Its `MAYBE_` name is not disabled under the
//! address sanitizer here. The three safe-browsing sync observer tests and the
//! six token fetcher tests are ported under their snake-case names.
//!
//! ## Differences from the C++
//!
//! - `ntp_feed_content_fetcher`: the constructor takes the arguments of the C++
//!   constructor. `PrefService` is `FeedNetworkServices::prefs`, and the URL
//!   loader factory is `FeedLoaderFactory`. The `signin::IdentityManager` is
//!   [`ntp_feed_content_fetcher::NtpIdentityManager`]. `GetLanguageTag` and
//!   `IsOffline` return what the C++ returns.
//! - `regular_archive_analysis_delegate`: `base::File` is `std::fs::File`, and
//!   `ReadAtCurrentPos` reads until the buffer is full or the file ends. The
//!   ZIP writer and the RAR readers are type parameters made with `From<File>`.
//! - `single_file_tar_xz_file_extractor`: the LZMA SDK decoder is the trait
//!   `XzUnpacker`. `ExtractorFile` and `StdFile` are the ones of
//!   `single_file_tar_file_extractor` in `chrome-services-s7`. Its
//!   `read_at_current_pos` makes one read, where the C++ makes a best-effort
//!   read. For a regular file the two give the same data.
//!
//! - `nigori_sync_bridge_impl`: the C++ global `FeatureList`, clock, random
//!   source and histograms are passed to the constructor. The processor is
//!   shared as `Rc<RefCell<P>>`, and `ModelReadyToSync` is called with the
//!   bridge while the processor is borrowed. A processor that calls back into
//!   the bridge through the same processor would panic. The sequence checks
//!   (`DCHECK_CALLED_ON_VALID_SEQUENCE`) are not ported.
//! - `nigori_sync_bridge_impl`: C++ `CHECK`s become `assert!`. This includes
//!   `GetKeyDerivationParamsForPendingKeys`, which asserts that a custom
//!   passphrase has its key derivation parameters. The C++ `DCHECK`s become
//!   `debug_assert!`. Some C++ `NOTREACHED()`s return a value instead, as
//!   described in the code of each function.
//! - `nigori_sync_bridge_impl`: a state that cannot be written to the local
//!   proto (a keystore key or salt that is not UTF-8) is not stored. See
//!   `nigori_state` in `components-sync-s6`.
//! - `drm_modifiers_filter_dawn`: the Dawn adapter is the trait `DawnAdapter`,
//!   and `HasEquivalentBufferFormat` is passed as a function, because it is
//!   defined in no source file of this tree. The DRM constants are taken from
//!   `/usr/include/drm/drm_fourcc.h`, because `third_party/libdrm` is not in the
//!   tree. `to_dawn_format` in `gpu-command-buffer-s13` asserts on formats that
//!   Dawn does not map, as the C++ `NOTREACHED` does, so the tests do not call
//!   `new`.
//! - `safe_browsing_primary_account_token_fetcher`: the identity manager is the
//!   trait `SafeBrowsingIdentityManager`. The C++ test `SuccessWithConsentedPrimaryAccount`
//!   uses `kSync` consent, and the Rust fake ignores the consent level.
//! - `safe_browsing_sync_observer_impl`: `SyncService` is the trait
//!   `SyncServiceObservable`, which is in place of the generic C++ observer.
//! - `algorithm`: `DiffSortedRange` is generic over the two slices and the
//!   visitor.
//! - `drm_modifiers_filter_vulkan`: `populate_vk_drm_formats_and_modifiers`
//!   takes `chromeos`, which is `BUILDFLAG(IS_CHROMEOS)`. Without it the
//!   function adds nothing, as the C++ function does outside ChromeOS.

pub mod algorithm;
pub mod drm_modifiers_filter;
pub mod drm_modifiers_filter_dawn;
pub mod drm_modifiers_filter_vulkan;
pub mod nigori_sync_bridge_impl;
pub mod ntp_feed_content_fetcher;
pub mod regular_archive_analysis_delegate;
pub mod safe_browsing_primary_account_token_fetcher;
pub mod safe_browsing_sync_observer_impl;
pub mod single_file_tar_xz_file_extractor;
