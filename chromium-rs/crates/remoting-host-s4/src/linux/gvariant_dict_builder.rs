// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gvariant_dict_builder.h` and `.cc`.

use remoting_base_s1::loggable::{Location, Loggable};
use remoting_host_s3::linux::gvariant_type::Type;

use super::gvariant_ref::{boxed_ref, DictEntry, GVariantRef, ToGVariant};

/// Builds a GVariant dictionary of type `a{sv}`: string keys and variant
/// values.
#[derive(Debug, Default)]
pub struct GVariantDictBuilder {
    entries: Vec<DictEntry<String, GVariantRef>>,
}

impl GVariantDictBuilder {
    /// Creates an empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `value`, boxed in a variant, under `key`.
    ///
    /// For booleans, use Rust's `true` and `false`. The C++ comment warns that
    /// GLib's `TRUE` and `FALSE` are `1` and `0`, which are of type `i`. Rust
    /// has no such macros.
    pub fn add<T: ToGVariant>(&mut self, key: &str, value: &T) -> Result<&mut Self, Loggable> {
        let boxed = GVariantRef::from_value(&boxed_ref(value))?;
        self.add_variant(key, boxed)
    }

    /// Adds `variant` under `key`. `variant` must have type `v`.
    pub fn add_variant(&mut self, key: &str, variant: GVariantRef) -> Result<&mut Self, Loggable> {
        if !variant.get_type().is_subtype_of(&Type::new("v")) {
            return Err(Loggable::new(
                Location::new(file!(), line!()),
                format!("Expected a variant. Found: {}", variant.get_type().as_str()),
            ));
        }
        self.entries.push(DictEntry {
            key: key.to_owned(),
            value: variant,
        });
        Ok(self)
    }

    /// Returns the dictionary of the entries added so far, of type `a{sv}`.
    pub fn build(&self) -> Result<GVariantRef, Loggable> {
        let children = self
            .entries
            .iter()
            .map(|entry| {
                GVariantRef::new_dict_entry(
                    GVariantRef::from_value(&entry.key)?,
                    entry.value.clone(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        GVariantRef::new_array(&Type::new("{sv}"), children)
    }
}
