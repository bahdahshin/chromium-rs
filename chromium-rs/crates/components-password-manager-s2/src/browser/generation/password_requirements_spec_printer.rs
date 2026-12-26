// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/generation/password_requirements_spec_printer.h`
//! and `.cc`: prints a password requirements spec for logs.
//!
//! The C++ `operator<<` overloads are functions here, since the spec type is
//! defined in another crate.

use chromium_proto::components::autofill::core::browser::proto::password_requirements::{
    PasswordRequirementsSpec, PasswordRequirementsSpec_CharacterClass,
};
use std::fmt::{self, Write};

/// `operator<<(ostream, PasswordRequirementsSpec::CharacterClass)`: writes
/// `{character_set: "...", min: N, max: N, }`, with each field only when it is
/// set.
pub fn write_character_class(
    out: &mut impl Write,
    character_class: &PasswordRequirementsSpec_CharacterClass,
) -> fmt::Result {
    out.write_str("{")?;
    if character_class.has_character_set() {
        write!(
            out,
            "character_set: \"{}\", ",
            character_class.character_set()
        )?;
    }
    if character_class.has_min() {
        write!(out, "min: {}, ", character_class.min())?;
    }
    if character_class.has_max() {
        write!(out, "max: {}, ", character_class.max())?;
    }
    out.write_str("}")
}

/// `operator<<(ostream, PasswordRequirementsSpec)`: writes each field that is
/// set, in the order of the C++ code.
///
/// The `numeric` field is written from the value of `alphabetic()`, as the C++
/// code does.
pub fn write_spec(out: &mut impl Write, spec: &PasswordRequirementsSpec) -> fmt::Result {
    out.write_str("{")?;
    if spec.has_priority() {
        write!(out, "priority: {}, ", spec.priority())?;
    }
    if spec.has_spec_version() {
        write!(out, "spec_version: {}, ", spec.spec_version())?;
    }
    if spec.has_min_length() {
        write!(out, "min_length: {}, ", spec.min_length())?;
    }
    if spec.has_max_length() {
        write!(out, "max_length: {}, ", spec.max_length())?;
    }
    if spec.has_lower_case() {
        out.write_str("lower_case: ")?;
        write_character_class(out, spec.lower_case())?;
        out.write_str(", ")?;
    }
    if spec.has_upper_case() {
        out.write_str("upper_case: ")?;
        write_character_class(out, spec.upper_case())?;
        out.write_str(", ")?;
    }
    if spec.has_alphabetic() {
        out.write_str("alphabetic: ")?;
        write_character_class(out, spec.alphabetic())?;
        out.write_str(", ")?;
    }
    if spec.has_numeric() {
        out.write_str("numeric: ")?;
        write_character_class(out, spec.alphabetic())?;
        out.write_str(", ")?;
    }
    if spec.has_symbols() {
        out.write_str("symbols: ")?;
        write_character_class(out, spec.symbols())?;
        out.write_str(", ")?;
    }
    out.write_str("}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_spec_prints_braces() {
        let mut out = String::new();
        assert!(write_spec(&mut out, &PasswordRequirementsSpec::default()).is_ok());
        assert_eq!(out, "{}");
    }
}
