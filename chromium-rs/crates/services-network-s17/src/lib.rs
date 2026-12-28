// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `services/network`, slice 17.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! Ported, with all their functions:
//! - `services/network/accept_ch_frame_interceptor.{h,cc}`: [`accept_ch_frame_interceptor`].
//! - `services/network/cookie_access_delegate_impl.{h,cc}`: [`cookie_access_delegate_impl`].
//! - `services/network/partial_decoder.{h,cc}`: [`partial_decoder`].
//! - `services/network/public/cpp/address_family_mojom_traits.{h,cc}`: [`address_family_mojom_traits`].
//! - `services/network/public/cpp/cache_storage_side_data_writer_mojom_traits.h`: [`cache_storage_side_data_writer_mojom_traits`].
//! - `services/network/public/cpp/cert_verifier/cert_verifier_mojom_traits.{h,cc}`: [`cert_verifier_mojom_traits`].
//! - `services/network/public/cpp/content_decoding_util.{h,cc}`: [`content_decoding_util`].
//! - `services/network/public/cpp/cors/cors_mojom_traits.{h,cc}`: [`cors_mojom_traits`].
//! - `services/network/public/cpp/cross_origin_embedder_policy_mojom_traits.{h,cc}`: [`cross_origin_embedder_policy_mojom_traits`].
//! - `services/network/public/cpp/cross_origin_resource_policy.{h,cc}`: [`cross_origin_resource_policy`].
//! - `services/network/public/cpp/document_isolation_policy_mojom_traits.{h,cc}`: [`document_isolation_policy_mojom_traits`].
//! - `services/network/public/cpp/headers_matcher.{h,cc}`: [`headers_matcher`].
//! - `services/network/public/cpp/integrity_policy_mojom_traits.{h,cc}`: [`integrity_policy_mojom_traits`].
//! - `services/network/public/cpp/sct_status_flags_mojom_traits.{h,cc}`: [`sct_status_flags_mojom_traits`].
//!
//! Partly ported:
//! - `services/network/public/cpp/cross_thread_pending_shared_url_loader_factory.{h,cc}`: [`cross_thread_pending_shared_url_loader_factory`].
//!   The factories and the pending factory forward calls on the thread that
//!   made them. The branch that posts a call to the thread of the base factory
//!   is not ported (see below).
//!
//! ## Not ported
//!
//! - The posting branches of `cross_thread_pending_shared_url_loader_factory`.
//!   The C++ runs a call on the base factory's thread by posting it when the
//!   caller is on another thread. The factories hold `Rc` values, which are not
//!   `Send`. A factory therefore never leaves its thread, and the branch cannot
//!   run here. The rows of `State::DeleteOnCorrectThread` and
//!   `StateDeleterTraits::Destruct` are `missing` for the same reason.
//!
//! The brotli, gzip and zstd decoders are in no slice. [`content_decoding_util::decode`]
//! and [`partial_decoder::PartialDecoder::new`] take them as a
//! `DecodingSourceStreamFactory` argument.
//! `CookieAccessDelegateImpl` takes the URL checks as a `TrustworthyDeps`, and
//! the CORP check takes a [`cross_origin_resource_policy::CorpDeps`], since
//! the URL parser and the public suffix list are in other slices.
//!
//! ## Tests not ported
//!
//! - `content_decoding_util_unittest.cc`: `DecodeGzip`, `DecodeBrotli`,
//!   `DecodeZstd`, `DecodeGzipLarge`, `DecodeError`, `DecodeGzipAndBrotli` and
//!   `DecodeDeflate`. They need a real gzip, brotli or zstd decoder, which is
//!   in no slice. The other tests of the file are ported with a pass-through
//!   decoder: `DecodeEmptyData` as `empty_input_gives_an_empty_list`.
//! - `cross_thread_pending_shared_url_loader_factory_unittest.cc`: all four
//!   tests (`Basic`, `FurtherClone`, `CloneThirdThread`, `CloneLoaderThread`)
//!   of the fixture with a loader thread. Each test moves the pending factory
//!   to a loader thread and checks which thread each call runs on. The calls
//!   carry `PendingReceiver`, `PendingRemote` and `URLRequest` values, and the
//!   pipe ends of `chromium-mojom` are `Rc`-based and not `Send`. Nothing
//!   that carries them can be posted to another thread in safe Rust. These
//!   tests need `chromium-mojom` pipe ends that are `Send`, which is a change in
//!   that crate. The tests in `cross_thread_pending_shared_url_loader_factory`
//!   check the same-thread forwarding with a counting base factory.
//!
//! The other tests are ported with the inputs and expected values of the C++
//! tests. `cross_origin_resource_policy_unittest.cc` uses a public suffix
//! list that is not in any slice, so the tests use
//! [`cross_origin_resource_policy`]'s test module, with the public suffixes
//! they need.
//!
//! `RequestParams` takes the certificate `ok_cert.pem` as DER bytes, decoded
//! from its PEM body in the test. The X.509 parser is a fake that makes a
//! certificate from those bytes.
//!
//! The tests of `partial_decoder_unittest.cc` (ten tests) and of
//! `accept_ch_frame_interceptor_unittest.cc` (sixteen tests) are ported with the
//! same inputs and expected values. Gzip is faked: no gzip codec is in any
//! slice. `net::CompressGzip` is replaced by a fake encoding, and the fake
//! decoder decodes it. The tests check the data path of `PartialDecoder`, not the
//! codec. `RunUntil` and `TestFuture` are replaced by running the task queue
//! until idle.
//!
//! ## Differences from the C++
//!
//! - Header names and values, and other C++ strings, are `Vec<u8>` or `&[u8]`.
//! - `GURL` specs are ASCII, so the mojom `Url` string is made with a lossy
//!   conversion that changes nothing.
//! - The mojom traits are functions that convert to and from the Rust mojom
//!   types. A `Read` that fails returns `None`.
//! - `PartialDecoder::new` returns `None` where the C++ constructor leaves a
//!   null decoding stream, and also if the decoded buffer size does not fit in an `i32`.
//! - `AcceptCHFrameInterceptor::on_connected` takes a `UrlFunctions` argument,
//!   for `url::Origin::Create`. The feature flags and UMA histograms are passed
//!   in, not global. Trace events are not ported.
//! - A closed observer receiver counts as unbound at once. The C++ does so only
//!   when its disconnect handler runs, in a later task.
//! - `CacheStorageSideDataWriterTag`'s clone gives `None` where the C++ gives an
//!   empty `PendingRemote`, which `chromium-mojom` cannot make.
//! - The mojom trait tests check the conversions between the mojom structs and
//!   the Rust types. They do not encode and decode a Mojo message, as the C++
//!   `SerializeAndDeserialize` does.
//!
pub mod accept_ch_frame_interceptor;
pub mod address_family_mojom_traits;
pub mod cache_storage_side_data_writer_mojom_traits;
pub mod cert_verifier_mojom_traits;
pub mod content_decoding_util;
pub mod cookie_access_delegate_impl;
pub mod cors_mojom_traits;
pub mod cross_origin_embedder_policy_mojom_traits;
pub mod cross_origin_resource_policy;
pub mod cross_thread_pending_shared_url_loader_factory;
pub mod document_isolation_policy_mojom_traits;
pub mod headers_matcher;
pub mod integrity_policy_mojom_traits;
pub mod partial_decoder;
pub mod sct_status_flags_mojom_traits;
