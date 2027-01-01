// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `chrome/browser`: the files of the slice that are listed
//! below. Each file has a module of the same name, except `prefs`, which is
//! `context_hub/prefs`.
//!
//! C++ files covered:
//!
//! - `chrome/browser/context_hub/topics/topics_feedback_url_util.{h,cc}` as
//!   [`topics_feedback_url_util`]
//! - `chrome/browser/contextual_tasks/contextual_tasks_context_signal_utils.{h,cc}`
//!   as [`contextual_tasks_context_signal_utils`]
//! - `chrome/browser/contextual_tasks/contextual_tasks_auto_suggestion_manager.{h,cc}`
//!   as [`contextual_tasks_auto_suggestion_manager`]
//! - `chrome/browser/country_locale_filter/country_locale_filter.{h,cc}` as
//!   [`country_locale_filter`]
//! - `chrome/browser/context_hub/prefs.{h,cc}` as [`prefs`]
//! - `chrome/browser/context_hub/memory_bank/in_memory_memory_bank.{h,cc}` as
//!   [`in_memory_memory_bank`]
//! - `chrome/browser/context_hub/memory_bank/noop_memory_bank.{h,cc}` as
//!   [`noop_memory_bank`]
//! - `chrome/browser/context_hub/tab_group_store/tab_group_store.h` as
//!   [`tab_group_store`]
//! - `chrome/browser/device_identity/device_oauth2_token_store.h` as
//!   [`device_oauth2_token_store`]
//! - `chrome/browser/enterprise/connectors/reporting/extension_actor_attribution_metrics.h`
//!   as [`extension_actor_attribution_metrics`]
//! - `chrome/browser/companion/text_finder/text_highlighter.{h,cc}` as
//!   [`text_highlighter`]. Partly ported, see below.
//!
//! Headers that are not in the slice but are needed here:
//!
//! - `chrome/browser/context_hub/tab_group_store/tab_group_entry.h` as
//!   [`tab_group_entry`], a plain data type.
//! - `chrome/browser/context_hub/memory_bank/memory_bank.h` as [`memory_bank`].
//!   That header is in `chrome-browser-s33`, which is planned and not ported, so
//!   its interface is repeated here.
//!
//! ## State
//!
//! This crate has not been accepted, because the broker of the Nearby
//! connections is not ported, and some of its files have not been compared
//! with the C++.
//!
//! ## Not ported
//!
//! - `chrome/browser/ash/secure_channel/nearby_connection_broker_impl.{h,cc}`.
//!   None of it is ported yet. It needs the Nearby Connections mojom types, the
//!   `NearbyEndpointFinder` and the mojo bindings of the remote side.
//! - `TextHighlighter::DidFinishAttachment` in `text_highlighter`. The
//!   `AttachmentCallback` of `chrome-browser-s33` does not pass the `rect`
//!   argument, which the histogram needs, and its `AnnotationAgent` has no
//!   `ScrollIntoView`. Both are in `chrome-browser-s33`, which is not ported,
//!   so the method is missing. `TextHighlighter::new` and
//!   `get_text_directive` are ported, and the constructor takes the attachment
//!   callback from its caller.
//! - `base::RecordAction` in `contextual_tasks_auto_suggestion_manager`. User
//!   actions are kept in a list that `user_actions()` returns. `base::
//!   UmaHistogramBoolean` records into `chromium_base::metrics::Histograms`.
//!
//! ## Tests not ported
//!
//! - `chrome/browser/ash/secure_channel/nearby_connection_broker_impl_unittest.cc`
//!   is not ported, because its class is not ported.
//!
//! ## Differences from the C++
//!
//! - Text is bytes where the C++ `std::string` may hold bytes that are not
//!   UTF-8: the topics feedback URL, the signal utils and the refresh token.
//!   Country and locale lists in `country_locale_filter` are `&str`: they are
//!   feature parameters, and ASCII separators split them without changing
//!   multi-byte characters.
//! - `base::i18n::LanguageTag` is the trait [`country_locale_filter::LanguageTag`].
//!   An entry that does not parse matches no locale. The tests use a test-only
//!   tag that canonicalizes only the forms they use, not the ICU canonicalization.
//! - `base::Time::Now()` of the memory bank is the [`in_memory_memory_bank::Now`]
//!   trait. `base::RandGenerator` takes any `chromium_base::token::Random`.
//! - `base::LRUCache` of the memory bank is a small list, most recently used
//!   first, with the same order and the same eviction of the least recently
//!   used entry. It holds 50 entries.
//! - A C++ callback that may be null is an `Option`. Where the C++ runs a callback
//!   without a null check, the Rust code runs it only when it is present.
//! - The observers of the memory bank are `Rc<dyn MemoryBankObserver>`, held
//!   weakly by `chromium_base::observers::ObserverList`.
//! - The C++ `raw_ptr` observer of `DeviceOAuth2TokenStore` is
//!   [`device_oauth2_token_store::ObserverSlot`], which holds a `Weak`.
//! - `std::u16string` titles are `Vec<u16>`.

pub mod contextual_tasks_auto_suggestion_manager;
pub mod contextual_tasks_context_signal_utils;
pub mod country_locale_filter;
pub mod device_oauth2_token_store;
pub mod extension_actor_attribution_metrics;
pub mod in_memory_memory_bank;
pub mod memory_bank;
pub mod noop_memory_bank;
pub mod prefs;
pub mod tab_group_entry;
pub mod tab_group_store;
pub mod text_highlighter;
pub mod topics_feedback_url_util;
