// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/gcm_driver/crypto` and of
//! other files of the same slice.
//!
//! ## State
//!
//! This crate has not been accepted, because two tests of the message
//! encrypter are not ported, and the expected values of several other tests
//! have not been compared with the C++.
//!
//! ## C++ files ported
//!
//! - `components/gcm_driver/features.h` and `features.cc`: [`features`].
//! - `components/media_router/common/media_sink.h` and `.cc`: [`media_sink`].
//! - `components/live_caption/greedy_text_stabilizer.h` and `.cc`:
//!   [`greedy_text_stabilizer`]. Its 7 unit tests are ported.
//! - `components/feature_engagement/internal/blocked_iph_features.h` and `.cc`:
//!   [`blocked_iph_features`]. Its 13 unit tests are ported.
//! - `components/gcm_driver/crypto/message_payload_parser.h` and `.cc`:
//!   [`message_payload_parser`]. Its 5 unit tests are ported.
//! - `components/gcm_driver/crypto/gcm_message_cryptographer.h` and `.cc`:
//!   [`gcm_message_cryptographer`]. Its 12 unit tests (18 instantiations) are
//!   ported.
//! - `components/critical_actions/core/browser/critical_action_history_utils.h`
//!   and `.cc`: [`critical_action_history_utils`]. Its 16 unit tests are
//!   ported.
//! - `components/contextual_search/consent_kit/consent_kit_url_builder.h` and
//!   `.cc`: [`consent_kit_url_builder`]. Its 4 unit tests are ported.
//! - `components/speech/audio_encoder.h` and `.cc`: [`audio_encoder`]. The C++
//!   has no unit test file for it, and the tests here check the same calls.
//! - `components/ownership/owner_key_util_impl.h` and `.cc`:
//!   [`owner_key_util_impl`]. Its 2 unit tests are ported.
//! - `components/encrypted_messages/message_encrypter.h` and `.cc`:
//!   [`message_encrypter`]. One of its 3 unit tests is ported, see below.
//! - `components/exo/wayland/wayland_protocol_logger.h` and `.cc`:
//!   [`wayland_protocol_logger`]. Its unit tests are ported against a fake of
//!   the libwayland calls, except one that is `DISABLED_` in the C++.
//! - `components/sqlite_vfs/mojom/sqlite_vfs_mojom_traits.h` and `.cc`:
//!   [`sqlite_vfs_mojom_traits`]. Its 2 tests, with their 6 instantiations, are
//!   ported.
//!
//! ## Not ported
//!
//! - `components/exo/wayland/wayland_protocol_logger.cc`, the function
//!   `LogToPerfetto`: the default handler writes a trace event through the
//!   perfetto `TRACE_EVENT` macros, and tracing is not in the tree. The default
//!   handler here is `default_handler`, which does nothing.
//!
//! ## Tests not ported
//!
//! - `message_encrypter_unittest.cc`, `DecrypterWorksWithProperKey`: it
//!   decrypts a 1,700-byte known message from the C++ test. The test-only
//!   AES-128-CTR-HMAC-SHA256 of this crate does not verify its tag. The X25519
//!   and HKDF of the same test are checked against RFC vectors and by a round
//!   trip. BoringSSL's AEAD layout is not in the tree, so the exact layout of
//!   the known message is not confirmed, and the test is left out rather than
//!   passed with a guessed layout.
//! - `message_encrypter_unittest.cc`, `DecrypterFailsWithWrongKey`: it uses the
//!   same known message, so it is left out with it. The wrong-key case without
//!   that message is not checked by another test.
//! - `wayland_protocol_logger_unittest.cc`, `DISABLED_LogsObjectsAndStrings`: it
//!   is `DISABLED_` in the C++, with a comment that names bug b/335767378. The
//!   other 7 tests are ported.
//!
//! ## Differences from the C++
//!
//! - The feature flags are read from a `FeatureList` that the caller passes in,
//!   instead of the global list.
//! - `MediaSink()` leaves the provider ID at the zero value of the enum. The C++
//!   leaves that member unset.
//! - The ICU collator is the trait [`media_sink::Collator`], which the caller
//!   supplies. No crate has an ICU collator.
//! - `GreedyTextStabilizer` takes its text as `&str`. Its cuts are only at ASCII
//!   bytes, so it never splits a character. Its tokenizer is local, because no
//!   crate has `base::StringTokenizer`.
//! - `BlockedIphFeatures` is a plain struct. The process-wide singleton is a
//!   `Mutex` in [`blocked_iph_features::get_instance`], which takes the command
//!   line to read, instead of the current process's command line. The C++ lock
//!   is the `MutexGuard`, so there is no separate `GetLock()`. The tests use
//!   their own instances and a fake of `test::ScopedIphFeatureList`, which does
//!   not enable features.
//! - `MessagePayloadParser::failure_reason()` returns `None` when the message is
//!   valid. The C++ DCHECKs that case. The accessors of valid data panic where
//!   the C++ CHECKs.
//! - The salt, public key and ciphertext are `Vec<u8>`, because they are binary.
//! - `gcm_message_cryptographer`: the primitives (HKDF, the AEAD, the random
//!   bytes) are traits that the caller passes in, instead of BoringSSL. The
//!   tests use a test-only AES-128-GCM over the reference AES-CTR of `crypto-s1`,
//!   and a test-only P-256 ECDH in `test_support`. Their results are checked
//!   against the C++ vectors, not against BoringSSL.
//! - `critical_action_history_utils`: the `std::map` of visit IDs is a
//!   `HashMap`. The `base::Time` values are `chromium_base::time::Time`.
//! - `consent_kit_url_builder`: `base::i18n::LanguageTag` has no crate. The
//!   [`consent_kit_url_builder::LanguageTag`] keeps only the tag string, and
//!   [`consent_kit_url_builder::get_known_language_tag`] does not check the
//!   tag against ICU. The session ID is made by `generate_random_v4_uuid` from
//!   a caller-supplied `Random`, instead of `base::Uuid`.
//! - `audio_encoder`: libFLAC is not in the tree. The encoder is the trait
//!   `FlacStreamEncoder`, which the caller supplies. The `FLAC__StreamEncoder`
//!   deleter is the `Drop` of the implementation.
//! - `owner_key_util_impl`: NSS is not in the tree. Its three calls are the
//!   trait [`owner_key_util_impl::NssKeyOps`], which the caller supplies. The
//!   key size, the exponent and the RSA check of a found key are ported. The
//!   file operations are ported too.
//! - `message_encrypter`: the key library and the AEAD library are the traits
//!   `KeyLibrary` and `AeadLibrary` of `crypto_s2`, and HKDF takes the
//!   `Primitives` of `crypto_s1`. The test key library has a test-only X25519
//!   (checked against RFC 7748) and a test-only AES-128-CTR-HMAC-SHA256. These
//!   are not BoringSSL. The plaintext and the label are bytes.
//! - `wayland_protocol_logger`: libwayland is not in the tree. The messages are
//!   plain data ([`wayland_protocol_logger::WlProtocolLoggerMessage`]), and the
//!   calls that install a logger are the trait
//!   [`wayland_protocol_logger::WlDisplayLibrary`]. `arguments_count` is the
//!   length of the arguments. An argument whose kind does not match its signature
//!   character is formatted as `<Wayland argument mismatch>`, since a Rust enum
//!   has no union to read. The formatted strings are bytes, so that a Wayland
//!   string is not changed. A fixed-point number is formatted by
//!   `double_to_string`, as `base::NumberToString` formats a double.
//! - `sqlite_vfs_mojom_traits`: the mojom handles are `chromium_mojom` types,
//!   and the wrapping and unwrapping of a file or a shared memory region is the
//!   trait [`sqlite_vfs_mojom_traits::FileHandles`]. The `async` flag of the
//!   mojom files is `false`, as on Linux. A read file has no `created` flag,
//!   since that is not sent.

pub mod audio_encoder;
pub mod blocked_iph_features;
pub mod consent_kit_url_builder;
pub mod critical_action_history_utils;
pub mod features;
pub mod gcm_message_cryptographer;
pub mod greedy_text_stabilizer;
pub mod media_sink;
pub mod message_encrypter;
pub mod message_payload_parser;
pub mod owner_key_util_impl;
pub mod sqlite_vfs_mojom_traits;
pub mod wayland_protocol_logger;
