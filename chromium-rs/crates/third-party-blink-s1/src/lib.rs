// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the public headers of `third_party/blink/public/common`
//! (messaging, permissions, indexeddb, loader, manifest, service worker router),
//! and of `third_party/blink/common/permissions/permission_utils.cc`.
//!
//! ## State
//!
//! This crate has not been accepted, because 34 tests of the throttling URL
//! loader are not ported, and the manifest and some other files have not been
//! compared with the C++.
//!
//! ## Ported
//!
//! - `third_party/blink/public/common/messaging/cloneable_message.h`, with
//!   `ShallowClone` and `EnsureDataIsOwned` from `cloneable_message.cc`.
//!   `ShallowClone` takes the clone of each mojo pending remote from a
//!   [`cloneable_message::PendingRemoteCloner`], since the mojo `Clone()` calls
//!   are not in this port.
//! - `third_party/blink/public/common/permissions/permission_utils.h`
//! - `third_party/blink/common/permissions/permission_utils.cc`
//! - `third_party/blink/public/common/indexeddb/indexeddb_key.h`
//! - `third_party/blink/common/indexeddb/indexeddb_key.cc`: the constructors are
//!   the `IndexedDBKey::from_*` functions, `Clone()` is `Clone`, and the rest is
//!   ported as written.
//! - `third_party/blink/public/common/loader/url_loader_throttle.h`, with the
//!   default bodies of `third_party/blink/common/loader/url_loader_throttle.cc`.
//! - `third_party/blink/public/common/loader/throttling_url_loader.h`: only the
//!   trait `ClientReceiverDelegate` and `kFollowRedirectReason`. The file is not
//!   complete, see below.
//! - `third_party/blink/public/common/manifest/manifest_invariants.h`, with the
//!   string table of `third_party/blink/common/manifest/manifest_invariants.cc`.
//! - `third_party/blink/public/common/safe_url_pattern.h`
//! - `third_party/blink/public/common/manifest/manifest.h`: the data, the
//!   getters, the `Builder` setters, `Build` and `BuildChecked`, the
//!   constructors, `CreateDefault`, `GetDefaultScope`, `ValidateInvariants` and
//!   the `operator==` functions, in [`manifest_builder`] and `manifest.rs`.
//! - `third_party/blink/common/manifest/manifest.cc` and
//!   `manifest_invariants.cc`: the functions of those files, in
//!   [`manifest_builder`] and `manifest_invariants.rs`.
//! - `third_party/blink/common/manifest/manifest_unittest.cc`: all 19 tests
//!   (`ManifestInvariantsTest` Invariant1 to Invariant14, and `ManifestTest`
//!   CreateDefault, GetDefaultScope, ToBuilderRoundTrip,
//!   SharedDataCopyAndBuilderIsolation and Equality), in `manifest_unittest.rs`.
//!   The helpers are a fake, whose MIME type, control character, scheme and
//!   display mode rules follow the C++ helpers (see that file). The language
//!   tags are kept as written, so the tests use `LanguageTag` without
//!   validation (see below).
//! - `third_party/blink/public/common/messaging/message_port_descriptor.h` and
//!   `message_port_descriptor.cc`: the descriptor, its pair, the instrumentation
//!   delegate and the serialization states.
//! - `third_party/blink/public/common/service_worker/service_worker_router_rule.h`,
//!   with the operators of `service_worker_router_rule.cc`.
//!
//! The enums of the blink manifest mojom files (`display_mode.mojom`,
//! `manifest.mojom`, `manifest_launch_handler.mojom`,
//! `manifest_migration_behavior.mojom`) are not in `chromium-mojom`. They are
//! ported in [`manifest_types`].
//!
//! ## Not ported
//!
//! - `third_party/blink/common/loader/throttling_url_loader.cc`: the class
//!   `ThrottlingURLLoader` is ported in [`throttling_url_loader`]. It differs
//!   from C++ in these ways. `chromium-mojom` has no `Receiver` that can be
//!   unbound, paused or reset with a reason, so the client side is a
//!   `ClientTarget` of this crate that queues messages while paused and forwards
//!   to a `Remote` after unbind. The reset reason of
//!   `ResetWithReason` is not sent, since pipes carry no reason. The
//!   `DCHECK_IS_ON()` check `CheckThrottleWillNotCauseCorsPreflight` and the
//!   `TRACE_EVENT` calls are not ported. The `DeleteSoon` of throttles is
//!   replaced by `Rc` lifetimes. The body that is absent is replaced by a closed
//!   data pipe. A header name that is not UTF-8 closes the URL loader pipe. The
//!   factory, the redirect computation and the header conversion are supplied
//!   through the traits `ThrottlingUrlLoaderEnv` and `ThrottlingUrlLoaderFactory`.
//! - The blink helpers that `manifest.cc` and `manifest_invariants.cc` call,
//!   `IsValidFileHandlerMimeType` and `IsValidManifestDisplayMode`
//!   (`manifest/manifest_util.cc`), `IsValidCustomHandlerScheme`
//!   (`custom_handlers/protocol_handler_utils.cc`), `IsIsolatedAppScheme`
//!   (`scheme_registry.cc`) and `ContainsUnicodeControlOrFormat`
//!   (`renderer/platform/text/character.cc`), are defined in files outside this
//!   slice. They are the methods of [`manifest_builder::ManifestHelpers`], which
//!   the caller supplies.
//! - `liburlpattern::Part` is not in the tree. `SafeUrlPattern` takes the part
//!   type as a parameter `P`.
//! - `base::i18n::LanguageTag` (`base/i18n/language_tag.h` and `.cc`) is not
//!   ported. [`manifest_types::LanguageTag`] keeps the tag text only, without
//!   validation and without the canonical form.
//! - `PrintTo` (gtest printing) is not ported.
//! - `ENABLE_PROTECTED_MEDIA_IDENTIFIER_PERMISSION` is not defined anywhere in
//!   the source tree. `PermissionDescriptorInfoToPermissionType` takes the
//!   branch that is not defined: it returns no permission type for
//!   `PROTECTED_MEDIA_IDENTIFIER`.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/common/loader/throttling_url_loader_unittest.cc`, 34
//!   tests, is not ported yet. The class they drive is ported, see above. The
//!   fixture needs a fake `ThrottlingUrlLoaderEnv` with the redirect
//!   computation, and a fake `ThrottlingUrlLoaderFactory` that binds the
//!   pending receiver and remote of the mojom pipes.
//! - `third_party/blink/common/manifest/manifest_unittest.cc`: all 19 tests
//!   are ported in `manifest_unittest.rs`, see above. The assertions are not
//!   yet compared one by one: the C++ file has 154 `EXPECT_` and `ASSERT_`
//!   lines, and `manifest_unittest.rs` has 78 lines with an assert.
//! - `base/i18n/language_tag_unittest.cc`, `language_tag_matcher_unittest.cc` and
//!   `language_tag_list_helper_unittest.cc`: 106 tests, left out. Each one runs a
//!   class of `base/i18n` whose implementation file is in no slice and in no crate
//!   (`language_tag.cc`, `language_tag_matcher.cc`, `language_tag_list_helper.cc`,
//!   `language_tag_value_converters.cc`). This slice has only its interface, the
//!   stand-in [`manifest_types::LanguageTag`]. The tests depend on the generated
//!   tables of those classes (ISO 639-2 codes, the likely-subtags data and the
//!   ICU locale converter), so they cannot run against the stand-in. The names:
//!
//!   - `base::i18n::LanguageTag` (`base/i18n/language_tag.cc`), 60 tests:
//!     `LanguageTagTest.CompileTimeTags`,
//!     `LanguageTagTest.CompileTimeTagsWithPrivateUse`,
//!     `LanguageTagTest.IsUndefined`,
//!     `LanguageTagTest.ParseAndSubtagsString`,
//!     `LanguageTagTest.ValueConversions`,
//!     `LanguageTagTest.InvalidLocales`,
//!     `LanguageTagTest.ValidButUnknowLocales`,
//!     `LanguageTagTest.ToLegacyICUFormat`,
//!     `LanguageTagTest.ComplexLocales`, `LanguageTagTest.NumericRegions`,
//!     `LanguageTagTest.ThreeLetterLanguages`,
//!     `LanguageTagIso639_2Test.German`, `LanguageTagIso639_2Test.Spanish`,
//!     `LanguageTagIso639_2Test.Portuguese`,
//!     `LanguageTagIso639_2Test.French`, `LanguageTagIso639_2Test.Chinese`,
//!     `LanguageTagIso639_2SpecialCodesTest.SpecialCodes`,
//!     `LanguageTagIso639_2PrivateUseTest.PrivateUseRanges`,
//!     `LanguageTagIso639_2Test.OtherCommonLanguages`,
//!     `LanguageTagTest.Variants`, `LanguageTagTest.Extensions`,
//!     `LanguageTagTest.ExtensionFormatting`,
//!     `LanguageTagTest.ExtensionBadlyFormed`,
//!     `LanguageTagTest.MultipleExtensions`,
//!     `LanguageTagTest.PrivateUseSubtags`,
//!     `LanguageTagTest.LongBcp47Tags`, `LanguageTagTest.PrivateUseTags`,
//!     `LanguageTagTest.LocaleWithAtSign`,
//!     `LanguageTagTest.LegacyIcuIgnoresPosixEncoding`,
//!     `LanguageTagTest.LegacyIcuRobustness`,
//!     `LanguageTagTest.LegacyIcuRepeatedKeys`,
//!     `LanguageTagTest.LegacyIcuBadlyFormed`,
//!     `LanguageTagTest.LegacyIcuLongTags`,
//!     `LanguageTagTest.LegacyIcuWellFormedTags`,
//!     `LanguageTagTest.CopyAndMove`, `LanguageTagTest.Canonicalize`,
//!     `LanguageTagTest.LegacyLanguages`,
//!     `LanguageTagTest.UndefinedLanguageTag`,
//!     `LanguageTagTest.CanCreateFixedFlatSet`,
//!     `LanguageTagTest.GetLanguageSubtag`,
//!     `LanguageTagTest.GetRegionSubtag`,
//!     `LanguageTagTest.GetScriptSubtag`,
//!     `LanguageTagTest.GetVariantSubtags`,
//!     `LanguageTagTest.GetParentEnUs`,
//!     `LanguageTagTest.GetParentSrLatnRs`,
//!     `LanguageTagTest.GetParentWithExtension`,
//!     `LanguageTagTest.GetParentWithMultipleExtensions`,
//!     `LanguageTagTest.GetParentWithVariantsAndExtension`,
//!     `LanguageTagTest.GetParentConstexpr`,
//!     `LanguageTagTest.GetParentWithPrivateUseSubtags`,
//!     `LanguageTagTest.GetLineage`, `LanguageTagTest.GetLineageNoParents`,
//!     `LanguageTagTest.ExtensionMutation`,
//!     `LanguageTagTest.WithExtensionRemoved`,
//!     `LanguageTagAllCodesTest.VerifyAllLangCodeFunctions`,
//!     `IcuLocaleConverterTest.FromLanguageTag`,
//!     `IcuLocaleConverterTest.ToLanguageTag`,
//!     `LanguageTagTest.SubtagAccessorsUnsafeReader`,
//!     `LanguageTagTest.SubtagAccessorsConstexpr`,
//!     `LanguageTagTest.GetExtensionUnsafeReader`
//!   - `base::i18n::LanguageTagMatcher` (`base/i18n/language_tag_matcher.cc`), 31 tests:
//!     `LanguageTagMatcherTest.EnglishRegionalFallbackCanada`,
//!     `LanguageTagMatcherTest.EnglishUsAsDefault`,
//!     `LanguageTagMatcherTest.EnglishGbAsDefault`,
//!     `LanguageTagMatcherTest.EnglishRegionalFallback`,
//!     `LanguageTagMatcherTest.ExactMatch`,
//!     `LanguageTagMatcherTest.Catalan`,
//!     `LanguageTagMatcherTest.CatalanLegacy`,
//!     `LanguageTagMatcherTest.FallbackMatch`,
//!     `LanguageTagMatcherTest.NoMatch`,
//!     `LanguageTagMatcherTest.NoMatchEnglishPreferredAgainstNonEnglish`,
//!     `LanguageTagMatcherTest.SpanishLatinAmerica`,
//!     `LanguageTagMatcherTest.SpanishMexico`,
//!     `LanguageTagMatcherTest.PortugueseBrazil`,
//!     `LanguageTagMatcherTest.TlMatchesFil`,
//!     `LanguageTagMatcherTest.MultipleEnglishLocales`,
//!     `LanguageTagMatcherTest.ChineseLanguagesChina`,
//!     `LanguageTagMatcherTest.ChineseLanguagesHantToTaiwan`,
//!     `LanguageTagMatcherTest.TaiwanChineseDoesNotMatchChinese`,
//!     `LanguageTagMatcherTest.ChineseRegions_ZhTwSupported`,
//!     `LanguageTagMatcherTest.ChineseRegions_ZhCnSupported`,
//!     `LanguageTagMatcherTest.ChineseRegions_ScriptAffinity`,
//!     `LanguageTagMatcherTest.ChineseScriptMatchesRegion`,
//!     `LanguageTagMatcherTest.MultipleChineseRegions`,
//!     `LanguageTagMatcherTest.ComplexFallback`,
//!     `LanguageTagMatcherTest.LikelySubtagsMatch`,
//!     `LanguageTagMatcherTest.LikelySubtagsNoMatch`,
//!     `LanguageTagMatcherTest.SerboCroatian`,
//!     `LanguageTagMatcherTest.ChineseVariantsAndExtensions`,
//!     `LanguageTagMatcherTest.ChineseLatin`,
//!     `LanguageTagMatcherTest.HindiLatin`,
//!     `LanguageTagMatcherTest.DefaultMatch`
//!   - `base::i18n::LanguageTagListHelper` (`base/i18n/language_tag_list_helper.cc`), 15 tests:
//!     `LanguageTagListHelperTest.GetLanguageTagListFromString`, `LanguageT
//!     agListHelperTest.GetLanguageTagListFromStringCanonicalizesTags`, `La
//!     nguageTagListHelperTest.GetLanguageTagListFromStringTrimsWhitespace`
//!     , `LanguageTagListHelperTest.GetLanguageTagListFromStringSkipsEmptyA
//!     ndMalformedTags`, `LanguageTagListHelperTest.GetLanguageTagListFromS
//!     tringKeepsDuplicates`, `LanguageTagListHelperTest.GetLanguageTagList
//!     FromStringWithoutValidTags`,
//!     `LanguageTagListHelperTest.GetLanguageTagListFromStringWithFilter`,
//!     `LanguageTagListHelperTest.FilterIsCalledWithValidTagsInOrder`,
//!     `LanguageTagListHelperTest.FilterCanRemoveDuplicates`,
//!     `LanguageTagListHelperTest.GetLanguageTagListFromStringList`, `Langu
//!     ageTagListHelperTest.GetLanguageTagListFromStringListCanonicalizesTa
//!     gs`, `LanguageTagListHelperTest.GetLanguageTagListFromStringListSkip
//!     sMalformedTags`, `LanguageTagListHelperTest.GetLanguageTagListFromSt
//!     ringListWithFilter`,
//!     `LanguageTagListHelperTest.LanguageTagListToString`,
//!     `LanguageTagListHelperTest.RoundTrip`
//!
//!   The file `base/i18n/language_tag_perftest.cc` holds two performance tests,
//!   `LanguageTagPerfTest.SmallTag` and `LanguageTagPerfTest.LargeTag`. They are
//!   benchmarks, not unit tests, and time the same class, so they are left out too.
//! - `third_party/blink/common/messaging/message_port_descriptor_unittest.cc` is
//!   ported in `message_port_descriptor.rs`. Its three death tests are compiled
//!   in debug builds only, since the C++ `DCHECK`s they check are `debug_assert!`s.
//!
//! ## Differences from the C++
//!
//! - `CloneableMessage::encoded_message` is an owned `Vec<u8>`, not a view.
//!   `ShallowClone` copies the bytes, and `EnsureDataIsOwned` always copies.
//! - Strings are `Vec<u16>` (`std::u16string`) or `Vec<u8>` (binary), not Rust
//!   `String`, so that the bytes are kept as they are.
//! - An empty `UnguessableToken` is `None`, since the token has no default value.
//!   This applies to `CloneableMessage::sender_agent_cluster_id` and to
//!   `MessagePortDescriptor::id`.
//! - `ToPermissionStatus` and `PermissionDescriptorToPermissionType` panic, as
//!   the C++ `NOTREACHED` and `CHECK` end the process. Both say so under
//!   `# Panics`. The `NOTREACHED` in `IndexedDBKey::CompareTo` panics too, in a
//!   private method.
//! - `UrlLoaderThrottleDelegate` methods take `&self`, and the delegate is held
//!   by `Weak`. A dropped delegate is treated as unset.
//! - `IndexedDBKey::DebugString` formats numbers with Rust's `Display`.
//! - `MessagePortDescriptorPair::default()` creates a channel, as the C++
//!   default constructor does. `MessagePortDescriptorPair::new` takes the two
//!   ports.
//! - `MessagePortDescriptor` uses `dyn Any` as the `ExecutionContext` of the
//!   instrumentation delegate, since the blink execution context is not ported.
//! - The C++ `DCHECK`s of `message_port_descriptor.cc` are `debug_assert!`s, and
//!   their death tests are compiled only in debug builds.
//! - The C++ `DCHECK_EQ(DEFERRED_NONE, deferred_stage_)` and
//!   `DCHECK(!loader_completed_)` at the start of `ThrottlingURLLoader::Start`
//!   are `debug_assert!`s in [`throttling_url_loader`]. A release build goes on,
//!   as the C++ release build does.
//! - `Manifest` equality does not compare the cached origin, as the C++
//!   `operator==` does. The derived `PartialEq` of `ManifestData` is not
//!   provided, since it would compare the origin.
//!
pub mod cloneable_message;
pub mod indexeddb_key;
pub mod manifest;
pub mod manifest_builder;
pub mod manifest_invariants;
pub mod manifest_types;
#[cfg(test)]
mod manifest_unittest;
pub mod message_port_descriptor;
pub mod permission_utils;
pub mod safe_url_pattern;
pub mod service_worker_router_rule;
pub mod throttling_url_loader;
pub mod url_loader_throttle;
