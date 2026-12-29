// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui-base-s2` slice of Chromium's `ui/base/l10n`,
//! `ui/base/resource` and `ui/gl/solid_color_pool_base`.
//!
//! Covers these files, one module for each pair with the same name:
//!
//! - `ui/base/l10n/l10n_util.{h,cc}`: [`l10n_util`]
//! - `ui/base/resource/resource_bundle.{h,cc}`: [`resource_bundle`]
//! - `ui/gl/solid_color_pool_base.{h,cc}`: [`solid_color_pool_base`]
//!
//! The Windows, Apple, Android and Fuchsia code is not ported. The Linux and
//! ChromeOS code is. Where a branch depends on the platform, it reads a flag
//! that the caller sets: [`l10n_util::L10nServices::is_chromeos`] and
//! [`resource_bundle::BundleOptions`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `SolidColorPoolFactory` (`ui/gl/solid_color_pool_base.h`). It names the
//!   `IDCompositionDevice3` device, which exists only on Windows. The pool
//!   takes a [`solid_color_pool_base::SolidColorFiller`] instead.
//! - ICU, the BCP 47 language tag library (`base/i18n/language_tag.h`), the
//!   locale matchers (`ui/base/l10n/chromium_language_matcher.h`,
//!   `l10n_util_collator.h`) and the default ICU locale. They are the methods
//!   of [`l10n_util::L10nServices`], and [`l10n_util::LanguageTag`] is the tag
//!   type. The caller implements them.
//! - `DataPack` and `ResourceHandle` (`ui/base/resource/data_pack.h`,
//!   `resource_handle.h`). They are [`resource_bundle::DataPackLoader`] and
//!   [`resource_bundle::ResourceHandle`], which the caller implements.
//! - The codecs `gfx::PNGCodec`, `gfx::JPEGCodec`, `ImageOperations::Resize`,
//!   `compression::*`, Brotli, zstd, `net::GZipHeader`, `GURL` validity, and
//!   the Lottie parsing of `lottie_resource.h`. They are the methods of
//!   [`resource_bundle::ResourceCodecs`].
//! - The font lists, which `ui-gfx-s2` leaves as an interface. They are
//!   [`resource_bundle::FontListFactory`].
//! - `ui/base/ui_base_paths.h` (`PathService`). The paths are in
//!   [`resource_bundle::Paths`].
//! - `ui/base/resource/resource_bundle_android.{h,cc}`,
//!   `resource_bundle_win.{h,cc}` and `resource_bundle_fuchsia.cc`: they are
//!   other platforms, and they are not in this slice.
//! - `resource_bundle_auralinux.cc` is Linux code. Its only function is
//!   `ResourceBundle::GetNativeImageNamed`, which returns `GetImageNamed`. The
//!   port does the same in `get_native_image_named`.
//! - Crash keys (`base/debug/crash_logging.h`), `DumpWithoutCrashing`, `LOG`,
//!   `DUMP_WILL_BE_NOTREACHED` and trace events. They only report, so they are
//!   left out.
//! - `CheckForDuplicateResources`, which is only called when `DCHECK_IS_ON()`.
//! - `ui::ResourceBundle::GetImageSkiaNamed` returns the `ImageSkia` as a copy,
//!   since `ImageSkia` shares its pixels.
//! - The `Delegate` lifetime. The C++ bundle does not own the delegate. Here
//!   the bundle owns it.
//!
//! ## Tests not ported
//!
//! `l10n/l10n_util_unittest.cc`, 25 tests, 19 ported in [`l10n_util`]: the
//! GLib locale tests, the display names, the user-facing locales, the accept
//! languages, `KeepAcceptedLanguages`, `ScopedApplicationLocale` with its
//! number and list formats, and `SortStringsUsingFunction`. The fakes of the
//! tests hold the locale data: the `.pak` files, the platform and
//! accept-language matcher rules, the
//! display names and the environment. Those tables are data, not the ICU
//! algorithms, so the tests check the order of the l10n logic. Not ported:
//!
//! - `GetAppLocale_NoPlatformHasDefaultLocale`: its body runs only where the
//!   platform has no default locale. On the GLib build it does nothing.
//! - `GetAppLocaleWin`: Windows only.
//! - `SetRtlForTestingInvalidatesIsLayoutRtlCache`: Android only.
//! - `PlatformLocalesIsSorted`, `AcceptLanguageMatcher` and
//!   `AllLegacyAcceptLanguagesWork`: each checks only the data of the
//!   platform or accept-language matcher, which this crate takes as a trait.
//!   No logic of this crate is between the test and that data.
//!
//! `ScopedApplicationLocaleFormatsNumbers` and
//! `ScopedApplicationLocaleFormatsLists` are ported with a fake formatter.
//! The fake formats numbers with the separators of `en` and `de`, and lists
//! with the list patterns of the six locales of the test. It reads the default
//! ICU locale that the scoped locale sets, so the test checks that the scoped
//! locale reaches the formatter. The ICU formatting itself is not checked.
//!
//! The `ToUpper` and `ToLower` part of `GetDisplayNameForLocale` is ported as
//! `to_upper_and_to_lower_work_with_embedded_nul`, with a fake case mapping
//! that uses the Rust case mapping. `base/i18n/case_conversion.cc` is in no
//! slice, so the ICU mapping is not checked.
//!
//! `resource/resource_bundle_unittest.cc`, 29 tests, all ported in
//! [`resource_bundle`], with the C++ names. The sample packs are the byte
//! arrays of `data_pack_literal.cc`, and the compressed payloads inside them
//! are the C++ bytes. The codecs are fakes, except zstd. Differences:
//!
//! - The gzip and Brotli streams are not decompressed. The fake codec knows
//!   the exact streams of the C++ fixtures, and returns the text that the C++
//!   comments name. The zstd frames are decoded from their raw blocks, and
//!   the test codec does not decode any other frame.
//! - `LoadDataResourceIntoCompressedEmpty` writes its pack with the test writer,
//!   which has the version 5 layout. `GetRawDataResourceWhileAddingDataPack`
//!   reads the 15 bytes of `kEmptyPakData`, which are version 4.
//! - The test packs are read by a reader of the version 4 and version 5
//!   layouts that is part of the tests, not by `DataPack`, which is no crate.
//! - `GetLocalizedStringEmptyEntryDoesNotDump` checks the strings, and that no
//!   dump is counted. The port has no crash reporter. It counts the
//!   `DumpWithoutCrashing` calls of [`resource_bundle::ResourceBundle::get_localized_string`]
//!   in [`resource_bundle::ResourceBundle::dump_without_crashing_calls`]. Only
//!   the branch without locale resources counts one. The
//!   `DUMP_WILL_BE_NOTREACHED` of a missing bitmap is not counted.
//! - `GetRawDataResourceWhileAddingDataPack` runs its reads on the test thread,
//!   before and after the packs are added. The bundle is not `Send`, so it is
//!   not read from a second thread here.
//! - The PNG decoder and the resizer of the image tests read and write only the
//!   size. The image tests check sizes, scales and representations.
//! - The Lottie parser reads the `"w"` and `"h"` of the text.
//! - `LocaleDataPakExists` writes its locale file into a directory of the
//!   system temporary folder, and removes it afterwards.
//!
//! ## Differences from the C++
//!
//! - Strings are `Vec<u16>` ([`l10n_util::String16`]) and `Vec<u8>` where C++
//!   uses `std::string` for resource data, since those may hold any bytes.
//! - `gfx::Image`, `gfx::ImageSkia` and `ImageModel` are the types of
//!   `ui-gfx-s1` and `ui-base-s1`. Clones share their pixels, as the C++ does.
//! - Resource lookups return owned copies of the bytes. The C++ returns views
//!   into the packs. The packs are shared with the image sources, so they are
//!   in a `RefCell`, and a view cannot outlive the borrow.
//! - The bundle is not `Send`, and the C++ locks are not ported. The bundle
//!   is used on one thread. Each test makes its own [`resource_bundle::SharedInstance`]
//!   instead of a global, so tests do not share state.
//! - The shared instance is a slot that the caller owns. The C++ keeps it in a
//!   global, and `SharedInstanceSwapperForTesting` restores it on drop.
//! - Failures that the C++ turns into a crash (`CHECK`, `NOTREACHED`) on data
//!   from a file, a pack or a codec return `None` or `false` instead. These
//!   are the locale file load with `crash_on_failure`, an image that does not
//!   decode, a Lottie or zstd resource that is damaged, and a `DecompressInto`
//!   that does not produce the header's size. The checks on the caller's API
//!   use (`CHECK` on an empty path, a missing image that the delegate did not
//!   provide, `CheckCanOverrideStringResources`) still panic, with `# Panics`
//!   notes.
//! - A decompress that fails gives an empty result. The C++ `DCHECK` is off in
//!   release builds, which leaves zero bytes of the header's size. The port
//!   does not allocate what the header claims, so it cannot be told apart.
//! - The header's size of a resource is passed to the codec as the expected
//!   size. The decoder allocates only what the data produces, and the result
//!   must have exactly that size.
//! - `LoadDataResourceInto` decompresses before it calls the allocator, so the
//!   allocator is not called when the data is damaged.
//! - `GetLoadedLocale` returns the tag string, not a `LanguageTag`.
//! - When the Lanczos resize of a 1x fallback image returns nothing,
//!   `BitmapImageSource::get_image_for_scale` gives an empty `ImageSkiaRep`.
//!   The C++ gives a rep of an empty bitmap at the same scale.
//! - `GetUserFacingUILocaleList` is computed on each call, instead of being
//!   cached in a static.
//! - The `DVLOG` statistics in `TrimAfterCommit` are not logged.
//!
//! The C++ comment on `CreateEmptyBitmap` says it is bright red, and the code
//! erases it to yellow. The port follows the code.

pub mod l10n_util;
pub mod resource_bundle;
pub mod solid_color_pool_base;
