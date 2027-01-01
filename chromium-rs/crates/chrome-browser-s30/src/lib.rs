// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of one slice of `chrome/`: the web app update
//! dialog types, the GPM PIN crypto, the web share file store, the Compose
//! and Glic enums and features, the INI parser, the Chrome Companero token
//! loader, the read-anything distillers, and the delayed callback group.
//!
//! C++ files covered, each as a module:
//!
//! - `chrome/browser/web_applications/ui_manager/update_dialog_types.{h,cc}`
//!   as [`update_dialog_types`]
//! - `chrome/browser/webauthn/gpm_pin_crypto.{h,cc}` as [`gpm_pin_crypto`]
//! - `chrome/browser/webshare/store_file_task.{h,cc}` as [`store_file_task`]
//! - `chrome/renderer/accessibility/read_anything/read_anything_distiller.h`
//!   as [`read_anything_distiller`]
//! - `chrome/renderer/accessibility/read_anything/read_anything_readability_distiller.{h,cc}`
//!   as [`read_anything_readability_distiller`]
//! - `chrome/renderer/chromeos_delayed_callback_group.{h,cc}` as
//!   [`chromeos_delayed_callback_group`]
//! - `chrome/common/compose/type_conversions.{h,cc}` as [`type_conversions`]
//! - `chrome/common/extensions/glic_tab_picker_features.{h,cc}` as
//!   [`glic_tab_picker_features`]
//! - `chrome/common/ini_parser.{h,cc}` as [`ini_parser`]
//! - `chrome/common/request_header_integrity/chrome_companero_loader.{h,cc}`
//!   as [`chrome_companero_loader`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging (`VLOG`, `LOG`), and the sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `SEQUENCE_CHECKER`, `GUARDED_BY`). The Rust types are used from one thread,
//!   except the token cache of [`chrome_companero_loader`], which locks.
//! - The generated Mojo and proto classes that no crate has: the
//!   `ChromeCompanero` interface, the `ShareService` and `Blob` interfaces, the
//!   `read_anything` and `compose` mojom enums, and the
//!   `EnclaveLocalState::WrappedPIN` message. Each is taken as a trait, as a
//!   struct, or as an enum ported from its `.mojom` or `.proto` file in the
//!   source tree. See "Differences from the C++".
//! - The Mojo data pipe creation failure (`CreateDataPipe`), which the
//!   in-process pipe does not have.
//!
//! ## Tests not ported
//!
//! All `TEST`, `TEST_F` and `DISABLED_` tests of the five unit test files of
//! the slice are ported: `store_file_task_unittest.cc`,
//! `type_conversions_unittest.cc`, `ini_parser_unittest.cc`,
//! `chrome_companero_loader_unittest.cc` and
//! `chromeos_delayed_callback_group_unittest.cc`. The `DISABLED_TimeoutAndRun`
//! test is ported as `timeout_and_run`, because the port passes it.
//!
//! ## Differences from the C++
//!
//! - `update_dialog_types`: the titles are `String`, from the `std::u16string`.
//!   Unpaired surrogates cannot be stored.
//! - `type_conversions`: the `compose::mojom` enums (`InputMode`,
//!   `StyleModifier`, `UserFeedback`) are written here from `compose.mojom`.
//!   `ComposeStatus` is from `components-compose-s1`.
//! - `glic_tab_picker_features`: the feature state is read from a
//!   `FeatureList` that the caller passes, not from the global list.
//! - `ini_parser`: the text is bytes. Each key and value is `&[u8]` and is
//!   checked to be UTF-8 when it is stored. `DictionaryValueIniParser` stores
//!   each value under a section and key, so a repeated key keeps the last value.
//! - `gpm_pin_crypto`: the cryptography is the [`gpm_pin_crypto::PinCrypto`]
//!   trait. The `CHECK` of [`gpm_pin_crypto::check_pin_invariants`] returns the
//!   line of this file where the check failed, where C++ returns `__LINE__`
//!   of its file. `WrappedPin` is a struct with the fields of the proto, and
//!   its serialized form is written by hand in the proto3 wire format.
//! - `store_file_task`: the task is an `Rc<RefCell<_>>`, and its blob and
//!   pipe watcher are traits. A blob without a handle is reported as an
//!   internal error. The share errors are the three that the file uses.
//!   `O_NOFOLLOW` has the value for the architecture, as in the C++ headers.
//!   The skip-copying flag is per thread.
//! - `read_anything_distiller`: the `ui::AXTree` is a type parameter, since
//!   only its pointer is passed on.
//! - `read_anything_readability_distiller`: the reply of the browser holds a
//!   token instead of a `WeakPtr`: a new request replaces the token, so the
//!   replies of the old request do nothing.
//! - `chromeos_delayed_callback_group`: one thread, with no lock. The posted
//!   timers hold a `Weak` reference to the group, so a group that is dropped
//!   does not wait for its timer. Dropping it posts all the callbacks with
//!   `Timeout`. Times come from the clock of the expiration queue.
//! - `chrome_companero_loader`: the cache is [`chrome_companero_loader::TokenCache`],
//!   shared through [`chrome_companero_loader::shared_token_cache`], which
//!   stands for `ChromeCompaneroLoader::GetInstance`. The loader itself is
//!   constructed by the owner of the process. The refresh timer is a posted
//!   task that is cancelled and posted again. `ConcurrentCacheReads` reads
//!   the cache with an explicit time.
//!

pub mod chrome_companero_loader;
pub mod chromeos_delayed_callback_group;
pub mod glic_tab_picker_features;
pub mod gpm_pin_crypto;
pub mod ini_parser;
pub mod read_anything_distiller;
pub mod read_anything_readability_distiller;
pub mod store_file_task;
pub mod type_conversions;
pub mod update_dialog_types;
