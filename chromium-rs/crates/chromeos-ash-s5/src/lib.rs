// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `network/cellular_esim_profile.h` and `.cc`: [`network::cellular_esim_profile`]
//! - `network/network_metadata_observer.h` and `.cc`:
//!   [`network::network_metadata_observer`]
//! - `phonehub/message_receiver.h` and `.cc`: [`phonehub::message_receiver`]
//! - `phonehub/message_sender.h`: [`phonehub::message_sender`]
//! - `phonehub/pref_names.h` and `.cc`: [`phonehub::pref_names`]
//! - `proximity_auth/messenger.h`: [`proximity_auth::messenger`]
//! - `report/device_metrics/use_case/psm_client_manager.h` and `.cc`:
//!   [`report::device_metrics::use_case::psm_client_manager`]
//! - `report/device_metrics/use_case/use_case.h` and `.cc`:
//!   [`report::device_metrics::use_case::use_case`]
//! - `report/utils/psm_utils.h` and `.cc`: [`report::utils::psm_utils`]
//! - `report/utils/uma_utils.h` and `.cc`: [`report::utils::uma_utils`]
//! - `tether/device_id_tether_network_guid_map.h` and `.cc`:
//!   [`tether::device_id_tether_network_guid_map`]
//! - `tether/tether_host_fetcher.h` and `.cc`: [`tether::tether_host_fetcher`]
//!
//! ## Not ported
//!
//! - `phonehub/message_receiver_impl.cc` and `phonehub/message_sender_impl.cc`
//!   are not in this slice, and no crate in `crates/INDEX.tsv` has them. The
//!   traits [`phonehub::message_receiver::Observer`] and
//!   [`phonehub::message_sender::MessageSender`] are ported, but their
//!   implementations are not.
//! - The Private Membership RLWE client (`private_membership_rlwe_client.h`) is
//!   not ported. [`report::device_metrics::use_case::psm_client_manager::PsmClientLibrary`]
//!   takes its client and error types as associated types.
//! - `proximity_auth/messenger_observer.h` is in `chromeos-ash-s3`. The
//!   `ash::secure_channel::ClientChannel` type is not in any crate. The
//!   [`proximity_auth::messenger::Messenger`] trait takes both as associated types.
//! - `LOG(ERROR)` in `psm_utils.cc` is not ported, as logging is left out.
//! - `base::CheckedObserver`, the base class of the observers, is not ported.
//! - The subclasses of `UseCase` (for example the 1DA, 28DA and churn use cases)
//!   are in other files, and are not in this slice.
//!
//! ## Tests not ported
//!
//! - `phonehub/message_receiver_unittest.cc`, all 11 tests: they test
//!   `MessageReceiverImpl`, which is in `message_receiver_impl.cc` and is not
//!   ported (see above). It needs `secure_channel::ConnectionManager` and
//!   `PhoneHubStructuredMetricsLogger`, which no crate has. They cannot run
//!   against the traits of this crate.
//! - `phonehub/message_sender_unittest.cc`, all 13 tests: they test
//!   `MessageSenderImpl`, which is in `message_sender_impl.cc` and is not ported.
//!   It needs `PhoneHubStructuredMetricsLogger` and
//!   `PhoneHubUiReadinessRecorder`, which no crate has.
//! - `report/utils/psm_utils_unittest.cc`, `PsmUtilsTest.GeneratePsmIdentifier`:
//!   its expected value is an HMAC-SHA-256 that BoringSSL computes. The HMAC is
//!   [`crypto_s1::primitives::Primitives`], which the test cannot implement
//!   without writing cryptography, so the expected value is not checked. The test
//!   `generate_psm_identifier_passes_seed_and_joined_message` checks the input of
//!   the HMAC, and the upper case hex of a fixed fake digest, instead.
//!
//! Ported as they are in C++: `CellularESimProfileTest.ConvertToAndFromDictionary`,
//! `CellularESimProfileTest.InvalidDictionary`,
//! `PsmUtilsTest.GeneratePsmIdentifierMissingParameters`,
//! `UmaUtilsTest.RecordNetErrorCode` and `UmaUtilsTest.RecordCheckMembershipCases`.
//!
//! ## Differences from the C++
//!
//! - The observer lists are [`chromium_base::observers::ObserverList`], which holds
//!   the observers weakly, so the caller keeps each `Rc` alive.
//! - Each observer gets its own copy of a message, as in C++. Where the C++ passes
//!   a message by `const&`, the Rust passes a reference.
//! - [`network::cellular_esim_profile::State`] has only the four values. The C++
//!   casts any number to the enum. A stored number other than 0 to 3 gives `None`
//!   from `from_dictionary_value`, where the C++ keeps the profile.
//! - The name and nickname of an eSIM profile are UTF-16 (`Vec<u16>`), as in C++.
//!   In a dictionary they are UTF-8 strings, which are written with the unpaired
//!   surrogates replaced by U+FFFD, as `base::UTF16ToUTF8` does.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`] that the
//!   caller passes in, in place of the global UMA functions.
//! - The binary inputs of the PSM functions, the seed and the keys, are `&[u8]`.
//! - [`report::device_metrics::use_case::use_case::UseCase`] is a trait. The
//!   methods that change the use case take `&mut self`. The parameters are returned
//!   from `get_params`, where the C++ stores them in `params_`.
//! - [`tether::device_id_tether_network_guid_map::DeviceIdTetherNetworkGuidMap`] is
//!   a struct. Its methods are virtual in C++, but a Rust struct cannot be overridden.
//! - `PsmClientManager` checks `plaintext_ids` in debug builds only, as `DCHECK`
//!   does.

pub mod network {
    pub mod cellular_esim_profile;
    pub mod network_metadata_observer;
}

pub mod phonehub {
    pub mod message_receiver;
    pub mod message_sender;
    pub mod pref_names;
}

pub mod proximity_auth {
    pub mod messenger;
}

pub mod report {
    pub mod device_metrics {
        pub mod use_case {
            pub mod psm_client_manager;
            // The file is named after the C++ header, as the module inside the folder.
            #[allow(clippy::module_inception)]
            pub mod use_case;
        }
    }
    pub mod utils {
        pub mod psm_utils;
        pub mod uma_utils;
    }
}

pub mod tether {
    pub mod device_id_tether_network_guid_map;
    pub mod tether_host_fetcher;
}
