// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `chromeos/ash/components`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/components/chaps_util/chaps_slot_session.h` and `.cc`:
//!   [`chaps_slot_session`].
//! - `chromeos/ash/components/dbus/oobe_config/oobe_configuration_metrics.h`
//!   and `.cc`: [`oobe_configuration_metrics`].
//! - `chromeos/ash/components/dbus/shill/shill_client_helper.h` and `.cc`:
//!   [`shill_client_helper`].
//! - `chromeos/ash/components/file_manager/profile_mount_registry.h` and `.cc`:
//!   [`profile_mount_registry`].
//! - `chromeos/ash/components/hid_detection/hid_detection_utils.h` and `.cc`:
//!   [`hid_detection_utils`].
//! - `chromeos/ash/components/kcer/token_key_finder.h` and `.cc`:
//!   [`token_key_finder`].
//! - `chromeos/ash/components/kcer/token_results_merger.h`:
//!   [`token_results_merger`].
//! - `chromeos/ash/components/local_search_service/public/mojom/types_mojom_traits.h`
//!   and `.cc`: [`types_mojom_traits`].
//! - `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/trap.h` and
//!   `.cc`: [`mojo_legacy_trap`].
//! - `chromeos/ash/components/multidevice/secure_message_delegate.h` and `.cc`:
//!   [`secure_message_delegate`].
//!
//! ## Not ported
//!
//! - `dlopen`, `dlsym` and `dlclose` of `libchaps.so`. The loading is the trait
//!   [`chaps_slot_session::ChapsLibrary`], which the caller supplies. The
//!   `base::ScopedBlockingCall` of the sessions is not ported.
//! - The message types of `third_party/securemessage/proto`. They are the
//!   associated types of [`secure_message_delegate::SecureMessageDelegate`].
//! - The shill names `shill::kMonitorPropertyChanged`,
//!   `shill::kCellularApnProperty` and `shill::kCellularCustomApnListProperty`.
//!   They are not in the source tree, and they come in as [`shill_client_helper::ShillNames`].
//! - `base::i18n::GetLanguageTagFromString`. The caller gives it to
//!   [`types_mojom_traits::data_from_mojom`].
//!
//! ## Tests not ported
//!
//! All the `TEST_F` and `TEST` functions of the three unit test files are
//! ported: `token_key_finder_unittest.cc` (8 tests), `token_results_merger_unittest.cc`
//! (6 tests) and `types_mojom_traits_unittest.cc` (5 tests). The C++ tests of
//! the two kcer files use `base::OneShotTimer` with mock time. The ports run
//! the callbacks in the order that the timers fire, and do not model the time.
//! The mojo serialization in the mojom test is replaced by the conversion to the
//! mojom type and back. The locale part of the mojom test uses a small stand-in
//! for `base::i18n::GetLanguageTagFromString`, which is ICU-based and has no
//! crate here. So that part checks only that the locale is passed through the
//! function and that an invalid tag becomes an unset locale.
//!
//! ## Differences from the C++
//!
//! - The PKCS #11 types are Rust types. The `CK_RV` values come from
//!   `chromeos_ash_s14::pkcs11_definitions`. `CK_INVALID_HANDLE` is 0, the value
//!   of the PKCS #11 specification, since `pkcs11t.h` is not in the source tree.
//!   A `CK_ATTRIBUTE` value is a `Vec<u8>`, which the library writes into.
//! - The `dbus/dbus-protocol.h` error names are the strings that other ported
//!   crates use, since the header is not in the source tree.
//! - [`shill_client_helper::ShillClientHelper`] is generic over the transport
//!   of `dbus_s2`. Its observers are `Rc`s, compared by identity. The released
//!   callback receives a helper handle. The `RefHolder` releases on drop, on the
//!   thread of the port.
//! - The `UmaHistogram*` calls record into the histograms of the current thread
//!   (`chromeos_ash_s8::uma`). `UmaHistogramCustomTimes` records the duration in
//!   milliseconds, and its buckets are not reproduced. The C++ builds the
//!   `.Success` and `.Failure` histogram names with `base::StrCat`; here they
//!   are written out, with the same text.
//! - `TokenKeyFinder` and `TokenResultsMerger` use `Rc` and `RefCell`. Their
//!   destructors check the counts with `assert_eq!`, which is the `CHECK` of
//!   the C++. `TokenResultsMerger` accepts any type `T`. The C++ `static_assert`
//!   limits it to the kcer types.
//! - The conversions of `types_mojom_traits` are functions. The mojom `content`
//!   is a UTF-8 `String`, so `content_to_mojom` replaces an unpaired UTF-16
//!   surrogate with U+FFFD. `data_from_mojom` gives the locale through the
//!   caller's function, and an invalid tag becomes an unset locale.
//! - `ChapsSlotSessionFactoryImpl` is made with the library that the caller
//!   supplies. On the paths where the C++ does not close the library, the handle
//!   is dropped here, which unloads it.
//! - `AppendValueDataAsVariant` logs a list item that is not a dictionary, and
//!   leaves it out. The C++ takes the dictionary of each item without a type
//!   test before it writes the item.
//! - `CreateOptions` and `UnwrapOptions` start with the default of the enum
//!   type. The C++ leaves those fields uninitialized.
//! - The `LOG(ERROR)` messages go through `chromeos_ash_s1::logging`.
//! - `ProfileMountRegistry` uses `storage_browser_s1::file_path::FilePath`, a
//!   `std::sync::Mutex` and a `OnceLock` for the singleton.

pub mod chaps_slot_session;
pub mod hid_detection_utils;
pub mod mojo_legacy_trap;
pub mod oobe_configuration_metrics;
pub mod profile_mount_registry;
pub mod secure_message_delegate;
pub mod shill_client_helper;
pub mod token_key_finder;
pub mod token_results_merger;
pub mod types_mojom_traits;
