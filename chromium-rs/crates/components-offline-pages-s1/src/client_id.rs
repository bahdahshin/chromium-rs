// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/client_id.h` and `client_id.cc`.

use std::fmt;

/// `ClientId`: identifies the client that saved an offline page.
///
/// The namespace and the id are kept as text, as the offline pages store
/// keeps them.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientId {
    /// The namespace that identifies the client (of course 'namespace' is a
    /// reserved word, so...).
    pub name_space: String,
    /// The client specified id that allows it to uniquely identify entries
    /// within its namespace. These values are opaque to offline page systems
    /// and not used internally as an identifier.
    pub id: String,
}

impl ClientId {
    /// `ClientId(name_space, id)`.
    pub fn new(name_space: &str, id: &str) -> Self {
        Self {
            name_space: name_space.to_owned(),
            id: id.to_owned(),
        }
    }
}

impl fmt::Display for ClientId {
    /// `ClientId::ToString()`: `ClientId(<namespace>, <id>)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ClientId({}, {})", self.name_space, self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_compares_namespace_then_id() {
        let a = ClientId::new("a", "z");
        let b = ClientId::new("b", "a");
        assert!(a < b);
        assert!(ClientId::new("a", "a") < ClientId::new("a", "b"));
        assert_eq!(a.to_string(), "ClientId(a, z)");
    }
}
