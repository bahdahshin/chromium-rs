// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's services/network/public/cpp and of some
//! files of services/network.
//!
//! Ported, with every function of the file:
//!
//! - `public/cpp/constants.h` and `constants.cc`
//! - `public/cpp/p2p_socket_type.h`
//! - `public/cpp/network_context_getter.h`
//! - `public/cpp/shared_url_loader_factory.h` and `.cc`
//! - `public/cpp/data_element.h` and `.cc`
//! - `public/cpp/resource_request_body.h` and `.cc`
//! - `devtools_durable_msg_accounting_delegate.h`
//! - `devtools_durable_msg_writer.h`
//! - `dns_config_change_manager.h` and `.cc`
//! - `enterprise/encryption/chunked_encryptor.h` and `.cc`
//! - `enterprise/encryption/encrypted_cache_entry_hasher.h` and `.cc`
//! - `host_resolver_mdns_listener.h` and `.cc`
//!
//! ## State
//!
//! This crate has not been accepted, because the readers of data pipes are
//! missing.
//!
//! ## Not ported
//!
//! The files below are not ported yet. Their rows in PORTED.tsv say why.
//!
//! - `chunked_data_pipe_upload_data_stream.h` and `.cc`, and
//!   `data_pipe_element_reader.h` and `.cc`. They need a watcher that tells when
//!   a mojo data pipe is readable. The data pipe in `chromium-mojom` has no
//!   such notification.
//! - `disk_cache/mojo_backend_file_operations.h` and `.cc`, and
//!   `disk_cache/mojo_backend_file_operations_factory.h` and `.cc`.
//!
//! `ResourceRequestBody::SetToReadOnceStream` is declared in
//! `resource_request_body.h`, but no `.cc` in the C++ tree defines it, so it is
//! not ported.
//!
//! ## Tests not ported
//!
//! - `chunked_data_pipe_upload_data_stream_unittest.cc`: all 41 tests of
//!   `ChunkedDataPipeUploadDataStreamTest`. They need the watcher above.
//! - `data_pipe_element_reader_unittest.cc`: all six tests of
//!   `DataPipeElementReaderTest`, for the same reason.
//!
//! The tests of `dns_config_change_manager_unittest.cc` are ported: `Notification`,
//! `MultipleNotification` and `MultipleClients`.
//!
//! ## Differences from the C++
//!
//! - `constants.cc`: the three restrictions IDs are process-wide `OnceLock`s.
//!   `get_noop_network_restrictions_id` takes the command line, because the C++
//!   reads the command line of the current process.
//! - `data_element.h`: C++ `DataElement()` is `DataElement::Invalid`. `type()`
//!   returns `None` for it, where C++ calls NOTREACHED. `As<T>` and `TryAs<T>`
//!   return `Option`, where C++ `std::get` throws on a mismatch. Each mojo pipe
//!   is an `Option`, since a `PendingRemote` has no empty state here.
//!   `CloneDataPipeGetter` and `Clone` take a `TaskQueue`, because the mojo pipes
//!   need one. A file path is a `PathBuf`, and file contents and byte strings
//!   are `&[u8]`, since C++ strings may hold any bytes.
//! - `resource_request_body.h`: the body is built with `&mut self` and then
//!   shared as an `Rc`, which replaces `scoped_refptr`.
//! - `shared_url_loader_factory.h`: `SharedURLLoaderFactory` and
//!   `PendingSharedURLLoaderFactory` are traits. The C++ `Clone()` that returns
//!   a pending factory is `clone_pending`. The mojo `Clone(receiver)` is
//!   `clone_receiver`, which forwards to `URLLoaderFactory::clone`.
//!   `NetworkContextGetter` returns a shared `Rc` where C++ returns a raw
//!   pointer.
//! - `p2p_socket_type.h`: `P2PPacketInfo` takes the packet options as a type
//!   parameter, since `webrtc::AsyncSocketPacketOptions` is not ported.
//! - `dns_config_change_manager.h`: `DnsConfigChangeManager::new` returns an `Rc`
//!   and registers it as a DNS observer. The observer list holds observers
//!   weakly, so the C++ destructor has nothing to remove.
//! - `enterprise/encryption/chunked_encryptor.h`: the HKDF comes from the
//!   [`crypto_s1::primitives::Primitives`] passed to `create_header` and
//!   `parse_header`, the random bytes from a
//!   [`third_party_api::crypto::SecureRandom`], and the AEAD from a
//!   [`crypto_s2::aead::AeadLibrary`] passed to [`ChunkedEncryptor::new`].
//!   `ChunkedEncryptor::encrypt_chunk` takes `&self`, since the C++ method does
//!   not change the object. The tests use a fake HKDF and a fake AEAD, which
//!   are not the real algorithms. They check the round trip, the header
//!   layout and the failures, but not the bytes that AES-GCM-SIV gives.
//! - `enterprise/encryption/encrypted_cache_entry_hasher.h`: the C++ calls
//!   `crypto::hmac::SignSha256` directly. The port takes the
//!   [`crypto_s1::primitives::Primitives`] that compute it as a second
//!   constructor argument, since BoringSSL is not ported.
//! - `devtools_durable_msg_*`: `DevtoolsDurableMessage` is not ported, so the
//!   accounting delegate takes the message type as a parameter.
//! - `host_resolver_mdns_listener.h`: the constructor takes `&dyn HostResolver`,
//!   where C++ takes a pointer that must not be null. The C++ listener is its
//!   own delegate. Here the listener is given an `Rc` of a small delegate, which
//!   holds the shared state weakly. `Start` takes a `Box<dyn FnOnce()>` for the
//!   cancellation callback. The C++ DCHECKs are `debug_assert!`s. If the
//!   internal listener is missing, `Start` returns
//!   `ERR_FAILED`. The net-to-mojom conversions of the enums, `IPEndPoint` and
//!   `HostPortPair` are local to the module. No C++ unit test exists for this
//!   file, so the tests in the module were written from the C++.

pub mod constants;
pub mod data_element;
pub mod devtools_durable_msg_accounting_delegate;
pub mod devtools_durable_msg_writer;
pub mod dns_config_change_manager;
pub mod host_resolver_mdns_listener;
pub mod network_context_getter;
pub mod p2p_socket_type;
pub mod resource_request_body;
pub mod shared_url_loader_factory;

pub mod enterprise;
