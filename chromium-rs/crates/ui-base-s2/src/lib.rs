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
//! This crate has not been accepted, because most C++ tests of `l10n_util` and
//! many of `resource_bundle` are not ported.
//!
//! ## Not ported
//!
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
//!   `resource_bundle_win.{h,cc}`, `resource_bundle_auralinux.cc` and
//!   `resource_bundle_fuchsia.cc`: they are other platforms, and they are not
//!   in this slice.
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
//! The C++ tests that are not ported, with the reason. Each one needs something
//! this crate does not have: real ICU locale data and collation, the platform
//! language matchers, `.pak` files on disk, the real PNG and Lottie codecs, or
//! the platform locale environment.
//!
//! - `l10n/l10n_util_unittest.cc`, 25 tests, one ported. The other 24 need real ICU
//!   display names, collation and matchers, and the platform locale variables:
//!   `GetAppLocale_HasDefaultLocale_UseLocaleFromEnvironment`,
//!   `GetAppLocale_UseLocaleFromEnvironment_FirstEntryWinsOverExactFallback`,
//!   `GetAppLocaleBasicTest`, `GetAppLocale_NoPlatformHasDefaultLocale`,
//!   `GetAppLocale_PlatformHasDefaultLocale`,
//!   `GetAppLocale_PlatformHasDefaultLocalePtBr`,
//!   `GetAppLocale_SupportsLocalePreference`,
//!   `GetAppLocale_NoSupportsLocalePreference`,
//!   `GetAppLocale_NoSupportsLocalePreference_Nb`, `GetAppLocaleWin`,
//!   `SortStringsUsingFunction`, `GetDisplayNameForLocaleWithLanguageSubtagOnly`,
//!   `GetDisplayNameForLocale`, `GetDisplayNameForCountry` (`MAYBE_`),
//!   `GetUserFacingUILocaleList`, `PlatformLocalesIsSorted`,
//!   `AcceptLanguageMatcher`, `IsAcceptLanguageDisplayable`,
//!   `KeepAcceptedLanguages`, `AllLegacyAcceptLanguagesWork`,
//!   `ScopedApplicationLocale`, `ScopedApplicationLocaleFormatsNumbers`,
//!   `ScopedApplicationLocaleFormatsLists`, and
//!   `SetRtlForTestingInvalidatesIsLayoutRtlCache`.
//!   `GetDisplayNameForCountryEmptyCode` is ported as
//!   `get_display_name_for_country_empty_code`. The other tests in [`l10n_util`]
//!   are new. They run the same rules against `FakeServices`, and they are not
//!   the C++ tests.
//! - `resource/resource_bundle_unittest.cc`, 29 tests. Ported, with the C++
//!   names, in [`resource_bundle`]: `DelegateGetPathForResourcePack`,
//!   `DelegateGetImageNamed`, `DelegateGetNativeImageNamed`,
//!   `DelegateHasDataResource`, `DelegateLoadDataResourceBytes`,
//!   `DelegateGetRawDataResource`, `DelegateGetLocalizedString`,
//!   `DelegateGetLocalizedStringWithOverride`, `OverrideStringResource`,
//!   `CanOverrideStringResources` (this port always has the DCHECK on), and
//!   `GetLocaleFilePathMatchesStringOverload`. Not ported, since they need a
//!   `.pak` fixture or real codecs: `DelegateLoadDataResourceInto`,
//!   `IsCompressed`, `LocaleDataPakExists` (needs the locales directory),
//!   `ResourceBundleImageTest.HasDataResource`,
//!   `ResourceBundleImageTest.LoadDataResourceBytes`,
//!   `ResourceBundleImageTest.LoadDataResourceBytesNotFound`,
//!   `ResourceBundleImageTest.LoadDataResourceStringForScale`,
//!   `ResourceBundleImageTest.LoadLocalizedResourceString`,
//!   `ResourceBundleImageTest.GetLocalizedStringEmptyEntryDoesNotDump`,
//!   `ResourceBundleImageTest.LoadDataResourceString`,
//!   `ResourceBundleImageTest.LoadDataResourceInto`,
//!   `ResourceBundleImageTest.LoadDataResourceIntoCompressedEmpty`,
//!   `ResourceBundleImageTest.GetRawDataResource`,
//!   `ResourceBundleImageTest.GetRawDataResourceWhileAddingDataPack`,
//!   `ResourceBundleImageTest.GetImageNamed`,
//!   `ResourceBundleImageTest.GetImageNamedFallback1x`,
//!   `ResourceBundleImageTest.FallbackToNone`, and
//!   `ResourceBundleImageTest.Lottie`. Their fixtures are PNG and pak files
//!   written by the test, which need the real codecs.
//! - `gl/solid_color_pool_base_unittest.cc`: all seven tests are ported in
//!   [`solid_color_pool_base`], with the `FakeContent` of the C++ replaced by a
//!   payload id. The content pointer comparison becomes a comparison of ids.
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
//! - `GetUserFacingUILocaleList` is computed on each call, instead of being
//!   cached in a static.
//! - The `DVLOG` statistics in `TrimAfterCommit` are not logged.
//!
//! The C++ comment on `CreateEmptyBitmap` says it is bright red, and the code
//! erases it to yellow. The port follows the code.

pub mod l10n_util;
pub mod resource_bundle;
pub mod solid_color_pool_base;
