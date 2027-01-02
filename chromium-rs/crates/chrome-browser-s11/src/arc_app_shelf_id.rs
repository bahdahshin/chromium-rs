// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/shelf/arc_app_shelf_id.h` and `.cc`.
//!
//! No slice has this class. The `ShelfGroupId` test of `intent_unittest.cc`
//! needs it, so it is ported here, next to [`Intent`](crate::intent::Intent),
//! which it uses.

use std::fmt;

use chromium_base::strings::trim_ascii_whitespace;

use crate::intent::Intent;

/// The prefix of the intent extra that names the shelf group.
const SHELF_GROUP_INTENT_PREFIX: &str = "S.org.chromium.arc.shelf_group_id=";

/// The prefix of the text form that names the shelf group.
const SHELF_GROUP_PREFIX: &str = "shelf_group:";

/// `crx_file::id_util::kIdSize * 2`: the length of an extension id.
const CRX_ID_LENGTH: usize = 32;

/// `crx_file::id_util::IdIsValid`: an id of 32 letters from `a` to `p`, in
/// either case.
pub fn id_is_valid(id: &str) -> bool {
    id.len() == CRX_ID_LENGTH
        && id
            .bytes()
            .all(|byte| matches!(byte.to_ascii_lowercase(), b'a'..=b'p'))
}

/// `arc::ArcAppShelfId`: an ARC app shelf id, which is an app id (a valid
/// extension id) and an optional shelf group id. An empty app id is invalid.
///
/// The derived order is the order of `ArcAppShelfId::operator<`: by the shelf
/// group id, then by the app id.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArcAppShelfId {
    shelf_group_id: String,
    app_id: String,
}

impl ArcAppShelfId {
    /// `ArcAppShelfId(shelf_group_id, app_id)`.
    ///
    /// # Panics
    ///
    /// Panics when `app_id` is not a valid extension id, as the C++ `CHECK`
    /// does.
    pub fn new(shelf_group_id: &str, app_id: &str) -> Self {
        assert!(id_is_valid(app_id), "the app id must be a valid crx id");
        Self {
            shelf_group_id: shelf_group_id.to_owned(),
            app_id: app_id.to_owned(),
        }
    }

    /// `ArcAppShelfId::FromString`: parses `shelf_group:group_id:app_id`, or
    /// an app id alone. Returns the empty, invalid id when the text does not
    /// parse.
    pub fn from_string(id: &str) -> Self {
        if id.starts_with(SHELF_GROUP_PREFIX) {
            let parts: Vec<&str> = id
                .split(':')
                .map(trim_ascii_whitespace)
                .filter(|part| !part.is_empty())
                .collect();
            let grouped = match parts.as_slice() {
                [_, group, app_id] if id_is_valid(app_id) => Some((*group, *app_id)),
                _ => None,
            };
            if let Some((group, app_id)) = grouped {
                return Self::new(group, app_id);
            }
        } else if id_is_valid(id) {
            return Self::new("", id);
        }
        Self::default()
    }

    /// `ArcAppShelfId::FromIntentAndAppId`: the shelf group id that `intent`
    /// carries, if any, with `app_id`. An intent that does not parse carries
    /// no group.
    ///
    /// # Panics
    ///
    /// Panics when `app_id` is not a valid extension id.
    pub fn from_intent_and_app_id(intent: &str, app_id: &str) -> Self {
        if intent.is_empty() {
            return Self::new("", app_id);
        }
        let Some(parsed_intent) = Intent::get(intent) else {
            return Self::new("", app_id);
        };
        for param in parsed_intent.extra_params() {
            if let Some(group) = param.strip_prefix(SHELF_GROUP_INTENT_PREFIX) {
                return Self::new(group, app_id);
            }
        }
        Self::new("", app_id)
    }

    /// `ArcAppShelfId::has_shelf_group_id`.
    pub fn has_shelf_group_id(&self) -> bool {
        !self.shelf_group_id.is_empty()
    }

    /// `ArcAppShelfId::shelf_group_id`.
    pub fn shelf_group_id(&self) -> &str {
        &self.shelf_group_id
    }

    /// `ArcAppShelfId::app_id`.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// `ArcAppShelfId::valid`: an id with an app id.
    pub fn valid(&self) -> bool {
        !self.app_id.is_empty()
    }
}

/// `ArcAppShelfId::ToString`: the app id alone, or `shelf_group:group:app`
/// when there is a shelf group.
impl fmt::Display for ArcAppShelfId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.has_shelf_group_id() {
            write!(
                f,
                "{SHELF_GROUP_PREFIX}{}:{}",
                self.shelf_group_id, self.app_id
            )
        } else {
            f.write_str(&self.app_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_ID: &str = "abcdefghijklmnopabcdefghijklmnop";

    #[test]
    fn id_validity() {
        assert!(id_is_valid(APP_ID));
        assert!(id_is_valid("ABCDEFGHIJKLMNOPABCDEFGHIJKLMNOP"));
        assert!(!id_is_valid(""));
        assert!(!id_is_valid("abcdefghijklmnopabcdefghijklmno"));
        assert!(!id_is_valid("abcdefghijklmnopabcdefghijklmnoq"));
    }

    #[test]
    fn from_string_reads_group_and_app() {
        let id = ArcAppShelfId::from_string(&format!("shelf_group:group1:{APP_ID}"));
        assert!(id.valid());
        assert_eq!("group1", id.shelf_group_id());
        assert_eq!(APP_ID, id.app_id());
        assert_eq!(format!("shelf_group:group1:{APP_ID}"), id.to_string());
    }

    #[test]
    fn from_string_reads_an_app_id_alone() {
        let id = ArcAppShelfId::from_string(APP_ID);
        assert!(!id.has_shelf_group_id());
        assert_eq!(APP_ID, id.to_string());
        assert!(!ArcAppShelfId::from_string("not an id").valid());
        assert!(!ArcAppShelfId::from_string("shelf_group:group1").valid());
    }

    #[test]
    fn order_is_by_group_then_app() {
        let plain = ArcAppShelfId::new("", APP_ID);
        let grouped = ArcAppShelfId::new("a", APP_ID);
        assert!(plain < grouped);
        let other_app = ArcAppShelfId::new("a", "bbcdefghijklmnopabcdefghijklmnop");
        assert!(grouped < other_app);
    }
}
