// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The identifier of a window or tab in the sessions extension API.
//!
//! Port of `chrome/browser/extensions/api/sessions/session_id.{h,cc}`.

use std::fmt;

use chromium_base::strings::string_to_int;

/// `kIdSeparator`: between the session tag and the id of a foreign session.
const ID_SEPARATOR: char = '.';

/// `SessionId`: a window or tab id, local or in a foreign session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionId {
    /// The unique identifier of a foreign session. Empty for a local session.
    session_tag: String,
    /// The id of a window or tab object.
    id: i32,
}

impl SessionId {
    /// `SessionId::Parse`: reads a string in the format of `Display`. Returns
    /// `None` when the id part is not an integer (`StringToInt` fails).
    pub fn parse(session_string: &str) -> Option<SessionId> {
        // The tag is only taken when the separator is not the first character,
        // as in the C++, where an empty tag means a local session.
        let (session_tag, id_text) = match session_string.find(ID_SEPARATOR) {
            Some(separator) if separator > 0 => (
                &session_string[..separator],
                &session_string[separator + ID_SEPARATOR.len_utf8()..],
            ),
            _ => ("", session_string),
        };
        let id = string_to_int::<i32>(id_text)?;
        Some(SessionId::new(session_tag, id))
    }

    /// `SessionId::SessionId`.
    pub fn new(session_tag: &str, id: i32) -> SessionId {
        SessionId {
            session_tag: session_tag.to_string(),
            id,
        }
    }

    /// `SessionId::IsForeign`: true when the session tag is not empty.
    pub fn is_foreign(&self) -> bool {
        !self.session_tag.is_empty()
    }

    /// `SessionId::session_tag`.
    pub fn session_tag(&self) -> &str {
        &self.session_tag
    }

    /// `SessionId::id`.
    pub fn id(&self) -> i32 {
        self.id
    }
}

/// `SessionId::ToString`: the tag, the separator and the id for a foreign
/// session, or only the id for a local one.
impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_foreign() {
            write!(f, "{}{}{}", self.session_tag, ID_SEPARATOR, self.id)
        } else {
            write!(f, "{}", self.id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_id_has_no_tag() {
        let id = SessionId::parse("42");
        assert_eq!(id, Some(SessionId::new("", 42)));
        let id = id.expect("42 is an id");
        assert!(!id.is_foreign());
        assert_eq!(id.session_tag(), "");
        assert_eq!(id.id(), 42);
        assert_eq!(id.to_string(), "42");
    }

    #[test]
    fn foreign_id_keeps_the_tag() {
        let id = SessionId::parse("tag-1.7").expect("tag-1.7 is an id");
        assert!(id.is_foreign());
        assert_eq!(id.session_tag(), "tag-1");
        assert_eq!(id.id(), 7);
        assert_eq!(id.to_string(), "tag-1.7");
    }

    #[test]
    fn separator_at_the_start_is_not_a_tag() {
        assert_eq!(SessionId::parse(".5"), None);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        assert_eq!(SessionId::parse(""), None);
        assert_eq!(SessionId::parse("abc"), None);
        assert_eq!(SessionId::parse("5."), None);
        assert_eq!(SessionId::parse("1.2.3"), None);
        assert_eq!(SessionId::parse("99999999999"), None);
    }

    #[test]
    fn plus_sign_and_negative_numbers() {
        assert_eq!(SessionId::parse("+3"), Some(SessionId::new("", 3)));
        assert_eq!(SessionId::parse("-3"), Some(SessionId::new("", -3)));
    }

    #[test]
    fn new_builds_a_foreign_id_only_with_a_tag() {
        assert!(SessionId::new("x", 1).is_foreign());
        assert!(!SessionId::new("", 1).is_foreign());
        assert_eq!(SessionId::new("", -2).to_string(), "-2");
    }
}
