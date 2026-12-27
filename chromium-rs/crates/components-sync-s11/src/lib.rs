// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's components/sync/protocol.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/sync/protocol/proto_visitors.h`: the visitor trait
//!   [`ProtoFieldVisitor`], the trait [`VisitProtoFields`] that every sync message
//!   implements, and `visit_proto_fields`, the port of `syncer::VisitProtoFields`.
//!   The visitor functions of all 290 messages and nested messages in the header
//!   are ported, including the one for `google::protobuf::Timestamp`.
//!
//! ## Not ported
//!
//! Nothing in the header is left out.
//!
//! ## Tests not ported
//!
//! The header has no unit tests of its own. The tests of this crate check the
//! visit order and presence rules with a recording visitor, and they were derived
//! by reading the C++ header.
//!
//! ## Differences from the C++
//!
//! - The C++ macros `VISIT`, `VISIT_BYTES`, `VISIT_ENUM`, `VISIT_SECRET`, `VISIT_REP`
//!   and `VISIT_REP_BYTES` are methods of [`ProtoFieldVisitor`]. The visitor
//!   methods are generic over the message and the value, so a visitor that is
//!   written in Rust takes the value by reference, and there is no overload for
//!   each C++ type.
//! - The field name is `&'static str`, as `#field` is in C++.
//! - The C++ `VisitProtoFields` overloads are trait methods. A message is
//!   visited with `visit_proto_fields(visitor, proto)`, as in C++.
//! - The `static_assert(64 == GetNumDataTypes())` of the `EntitySpecifics` visitor
//!   is an `assert_eq!` that runs each time that visitor runs, because the count
//!   is a function and not a constant.
//! - A proto field that the generated code reads with a getter is read with the
//!   same getter. Repeated fields are read from the field itself, since the
//!   generated code has no getter for them.

pub mod proto_visitors;

pub use proto_visitors::*;
