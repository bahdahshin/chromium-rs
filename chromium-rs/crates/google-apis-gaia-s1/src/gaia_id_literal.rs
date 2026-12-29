// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/gaia_id_literal.h`, and the `GaiaId::Literal` class of
//! `google_apis/gaia/gaia_id.h` (built with `UNIT_TEST`): a Gaia ID written as
//! a string literal in tests and tools, which converts to a `GaiaId`.

use std::fmt;

use crate::gaia_id::GaiaId;

/// A Gaia ID borrowed from text, which converts into a [`GaiaId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GaiaIdLiteral<'a> {
    gaia_id: &'a str,
}

impl<'a> GaiaIdLiteral<'a> {
    /// Creates a literal from its text.
    pub const fn new(gaia_id: &'a str) -> GaiaIdLiteral<'a> {
        GaiaIdLiteral { gaia_id }
    }
}

impl From<GaiaIdLiteral<'_>> for GaiaId {
    /// The C++ `operator GaiaId()`, the implicit conversion.
    fn from(literal: GaiaIdLiteral<'_>) -> GaiaId {
        GaiaId::new(literal.gaia_id.to_string())
    }
}

impl fmt::Display for GaiaIdLiteral<'_> {
    /// The C++ `ToString()`, through `ToString` of `Display`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.gaia_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_to_gaia_id() {
        let id: GaiaId = GaiaIdLiteral::new("42").into();
        assert_eq!(id.as_str(), "42");
    }

    #[test]
    fn to_string_is_the_text() {
        assert_eq!(GaiaIdLiteral::new("42").to_string(), "42");
    }
}
