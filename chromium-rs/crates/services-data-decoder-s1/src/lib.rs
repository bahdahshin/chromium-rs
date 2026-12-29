// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Data Decoder slice of Chromium.
//!
//! ## C++ files covered
//!
//! - `services/data_decoder/gzipper.h`, `gzipper.cc`: [`gzipper`]
//! - `services/data_decoder/public/cpp/service_provider.h`, `service_provider.cc`: [`service_provider`]
//! - `services/data_decoder/public/cpp/safe_xml_parser.h`, `safe_xml_parser.cc`: [`safe_xml_parser`]
//! - `services/data_decoder/public/cpp/xml_dom.h`, `xml_dom.cc`: [`xml_dom`]
//! - `services/data_decoder/xml/dom_builder.h`, `dom_builder.cc`: [`dom_builder`]
//! - `services/data_decoder/xml_parser.h`, `xml_parser.cc`: [`xml_parser`]
//! - `services/proxy_resolver/pac_js_library.h`: [`pac_js_library`]
//! - `services/proxy_resolver/public/cpp/proxy_resolver_mojom_traits.h`, `.cc`: [`proxy_resolver_mojom_traits`]
//! - `services/passage_embeddings/passage_embedder_execution_task.h`, `.cc`: [`passage_embedder_execution_task`]
//! - `services/passage_embeddings/passage_embedder_executor.h`, `.cc`: [`passage_embedder_executor`]
//!
//! ## Not ported
//!
//! - The Rust XML decoder behind `ffi::decode_xml_bytes` and `ffi::decode_xml_str`
//!   (`services/data_decoder/xml/cxx.rs.h`). It is not in the source tree or in any
//!   crate. It is taken as the [`xml_dom::XmlDecoder`] trait, which the caller supplies.
//!   `Document::from_bytes` and `Document::from_utf8` are the logic around it.
//! - The zlib, libxml and TensorFlow Lite libraries. They are not ported and no crate
//!   has them. Their calls are the traits [`gzipper::ZlibBackend`], [`xml_parser::XmlReader`],
//!   and [`passage_embedder_execution_task::TfLiteEngine`] (with its tensor, interpreter and
//!   signature traits). The logic around each call is ported. The caller supplies the
//!   library.
//! - The mojo encoding of `proxy_resolver.mojom.ProxyInfo`, which is generated code, and
//!   the traits for `ProxyChain` in `network_param_mojom_traits`, which are not in this
//!   slice. [`proxy_resolver_mojom_traits::read`] takes the decoded chains.
//! - The `base::PassKey` checks on the `xml_dom` node constructors and setters. Only the
//!   `dom_builder` module calls them, so the pass key has nothing to check in Rust.
//!
//! ## Tests not ported
//!
//! - `services/data_decoder/gzipper_unittest.cc`: all four tests (`DeflateAndInflate`,
//!   `InflateExceedsSize`, `InflateTrimsSize`, `CompressAndUncompress`). They need real
//!   zlib, which the crate does not have.
//! - `services/data_decoder/xml_parser_unittest.cc`: all tests. They parse XML with
//!   libxml, which the crate does not have.
//! - `services/data_decoder/public/cpp/safe_xml_parser_unittest.cc`: all tests. They parse
//!   XML with `XmlParser` to get their input values, so they need libxml.
//! - `services/data_decoder/public/cpp/xml_dom_unittest.cc`: all tests. They build their
//!   documents with `Document::FromUtf8`, which needs the XML decoder. The decoder is
//!   not in the source tree or in any crate.
//! - `services/proxy_resolver/public/cpp/proxy_resolver_mojom_traits_unittest.cc`: the test
//!   serializes through a mojo message pipe, which is not in the crate. The
//!   `ProxyChain` double that it needs is private to `net-proxy-resolution-s1`.
//! - `services/passage_embeddings/passage_embedder_executor_unittest.cc`: the
//!   `Execute` tests need TensorFlow Lite models from the test data. The
//!   `FormatInput` and `GetSignature` tests are ported in `passage_embedder_executor`.
//!
//! ## Differences from the C++
//!
//! - `base::PassKey` arguments are dropped. See above.
//! - `Node` holds its children and parent with `Rc` and `Weak`, not raw pointers.
//!   `Node::parent()` returns `Option<Rc<Node>>`, and searches return `Rc<Node>`.
//! - `Node::GetTextContent()` on an element is a debug assertion (`NOTREACHED`) and
//!   returns an empty string in release builds.
//! - `Node::SetAttribute`, `SetNamespace` and `AddChild` on non-element nodes are
//!   debug assertions and do nothing, where the C++ throws `bad_variant_access`.
//! - `GetXmlElementNamespacePrefix` never matches a non-string URI. The C++ `GetString()`
//!   would CHECK-fail. The crate builds these values itself, so this does not happen.
//! - `ServiceProvider::Set` and `Get` are free functions in [`service_provider`]. The
//!   provider is an `Rc` in a thread-local, not a raw global pointer.
//! - `Gzipper::Inflate` refuses a size that does not fit in `usize`. Allocation of the
//!   output is the backend's job, so no buffer is allocated from the caller's size.
//! - `Gzipper::Uncompress` takes its size from the gzip trailer through the backend, and
//!   the backend must not allocate from it up front.
//! - `GemmaModelExecutor` skips a signature whose dimensions are negative, where the C++
//!   `checked_cast` CHECK-fails. A signature that the interpreter lists always has a
//!   runner, so a missing runner is skipped.
//! - `std::sort` in `ExtractSignatures` is not stable. The Rust sort is.
//! - `GetSignature` returns `Option`, because a reference to the last element of an empty
//!   list is not possible. The constructor makes sure the list is not empty.
//! - The `CHECK`s of the Gemma executor and of `ExtractSignatures` are `assert!`s with a
//!   `# Panics` note. The `DCHECK`s of the safe XML accessors are not checked.
//! - The XML reader keeps libxml's error messages itself, in [`xml_parser::XmlReader::errors`].
//!   The C++ installs a global libxml error handler for each parse.
//!   [`xml_parser::capture_xml_errors`] takes a message that is already formatted, so
//!   the C++ variadic arguments are not needed.
//! - `Document::from_bytes` and `Document::from_utf8` take the decoder as their first
//!   argument. The C++ reaches it through a global FFI function.
//! - Text from libxml is checked for UTF-8 where the C++ checks it. Significant whitespace
//!   is not checked in C++ either, and it is always ASCII space characters, so it is a
//!   `String`.
//! - The default `XmlParser` constructor takes a reader factory, because libxml is not
//!   ported.

#![deny(clippy::indexing_slicing)]

pub mod dom_builder;
pub mod gzipper;
pub mod pac_js_library;
pub mod passage_embedder_execution_task;
pub mod passage_embedder_executor;
pub mod proxy_resolver_mojom_traits;
pub mod safe_xml_parser;
pub mod service_provider;
pub mod xml_dom;
pub mod xml_parser;
