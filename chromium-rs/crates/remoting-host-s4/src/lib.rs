// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the GVariant helpers and the host type environment of
//! `remoting/host/linux`.
//!
//! ## C++ files covered
//!
//! - `remoting/host/linux/gvariant_ref.h` and `.cc`
//! - `remoting/host/linux/gvariant_dict_builder.h` and `.cc`
//! - `remoting/host/linux/host_type_environment.h` and `.cc`
//!
//! ## Not ported
//!
//! - GLib. `GVariantRef` wraps a `GVariant*` in C++. The port keeps the value
//!   in Rust: `Arc`-shared nodes that hold the type string and the children.
//!   No `GVariant*` is exposed and nothing is serialized to GVariant bytes.
//! - `GVariantBase::raw()`, `release()`, `Take()`, `Ref()`, `RefSink()` and the
//!   `...Unchecked` variants, which take or give GLib pointers. They have no
//!   equivalent here, since the reference count is the `Arc`.
//! - The default constructor of `GVariantRef`, which is an empty value in the
//!   C++ class. A Rust value always holds a GVariant.
//! - `std::tuple_size` and `std::tuple_element` specializations. They make
//!   C++ structured bindings work on `GVariantRef`. In Rust, use `get()`.
//! - The generic `std::variant` conversion. A Rust enum has no automatic
//!   conversion, so each enum needs its own `ToGVariant` and `FromGVariant`
//!   impls. The `Variant` test is ported with three such enums, written in the
//!   test module. Those impls are test code, so the test checks the GVariant
//!   values and the order in which the alternatives are tried, not a generic
//!   mapping.
//! - `C` strings. `c_string()` returns the same text as `string_view()`
//!   without the NUL byte.
//! - Logging. `LOG(ERROR)` calls in `host_type_environment` are left out, as
//!   in the other crates.
//!
//! ## Tests not ported
//!
//! - The `static_assert` checks in the C++ tests are compile-time checks of
//!   the static types. There are no static types here, so they are not ported.
//!   The run-time results next to them are ported.
//!
//! ## Differences from the C++
//!
//! - The type of a `GVariantRef` is checked at run time. C++ `GVariantRef<C>`
//!   has a compile-time type string. Here `GVariantRef` has `get_type()`, and
//!   `from_value()` and `into_value()` check the type. Where C++ `From()` and
//!   `Into()` only compile for a type that always converts, the port returns
//!   an error instead.
//! - The C++ tests parse GVariant text with `g_variant_parse()`. The Rust tests
//!   build the expected values with the constructors.
//! - `GVariantRef::look_up()` returns `None` for a value that is not an array
//!   of dictionary entries. The C++ function is available only for the type
//!   `a{?*}` and its subtypes.
//! - `Destructure()` and `TryDestructure()` are `try_destructure()` and
//!   `destructure()`, which calls it. Both check the container and the number
//!   of children at run time and return an error. `Destructure()` asserts
//!   in C++, where this returns an error.
//! - Maps: `BTreeMap` needs `Ord` keys. A `double` key is therefore not
//!   supported. A duplicate key keeps its first value, as `std::map::insert()`
//!   does.
//! - Strings: `String` and `&str` are valid UTF-8 by construction. Bytes from
//!   outside are checked with `string_from_utf8()`, which returns an error for
//!   invalid UTF-8.
//! - Object paths and type signatures are checked with the rules of
//!   `g_variant_is_object_path()` and `g_variant_is_signature()`. The signature
//!   check is a definite, complete type string without `m`, of at most 255
//!   bytes. The C++ `TryFrom()` functions check the string up to its first
//!   NUL byte, since they use `c_str()`. Here the whole string is checked, so
//!   a string with an embedded NUL byte is not a valid path or signature.
//! - `GVariantDictBuilder::add()` returns an error for a value that can't be
//!   converted, where C++ returns the builder. `build()` returns an error where
//!   C++ cannot fail.
//! - `host_type_environment`: the commands run with `std::process::Command`.
//!   Output is read as UTF-8 with replacement characters. A failure to start
//!   a command, or a non-zero exit status, is reported as `false` or `None`,
//!   as in C++. Nothing is logged.
//! - `uid_t` is `u32`.

pub mod linux;
