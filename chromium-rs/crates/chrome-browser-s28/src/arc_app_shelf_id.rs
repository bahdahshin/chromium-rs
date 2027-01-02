// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/shelf/arc_app_shelf_id.h` and `.cc`.

use chrome_browser_s11::intent::Intent;
use chromium_base::strings::trim_ascii_whitespace;
use components_autofill_s13::id_util::id_is_valid;

/// `kShelfGroupIntentPrefix`.
const SHELF_GROUP_INTENT_PREFIX: &str = "S.org.chromium.arc.shelf_group_id=";
/// `kShelfGroupPrefix`.
const SHELF_GROUP_PREFIX: &str = "shelf_group:";

/// `arc::ArcAppShelfId`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArcAppShelfId {
    shelf_group_id: String,
    app_id: String,
}

impl ArcAppShelfId {
    /// `ArcAppShelfId(shelf_group_id, app_id)`.
    ///
    /// # Panics
    ///
    /// Panics if `app_id` is not a valid crx file id, as the C++ `CHECK` does.
    pub fn new(shelf_group_id: &str, app_id: &str) -> Self {
        assert!(
            id_is_valid(app_id.as_bytes()),
            "ArcAppShelfId: invalid app id"
        );
        Self {
            shelf_group_id: shelf_group_id.to_owned(),
            app_id: app_id.to_owned(),
        }
    }

    /// `FromString()`: an id from a string with the syntax
    /// `shelf_group:group_id:app_id`. If the `shelf_group` prefix is absent,
    /// the input is treated as an app id. If the app id is not valid, the result
    /// is empty, and `valid()` is false.
    pub fn from_string(id: &str) -> Self {
        if id.starts_with(SHELF_GROUP_PREFIX) {
            let parts: Vec<&str> = id
                .split(':')
                .map(trim_ascii_whitespace)
                .filter(|part| !part.is_empty())
                .collect();
            if let [_, group, app] = parts.as_slice() {
                if id_is_valid(app.as_bytes()) {
                    return Self::new(group, app);
                }
            }
        } else if id_is_valid(id.as_bytes()) {
            return Self::new("", id);
        }
        Self::default()
    }

    /// `FromIntentAndAppId()`: an id from an app id and the optional shelf group
    /// id that is encoded into `intent`.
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

    /// `ToString()`: the string representation of this id.
    pub fn to_string_repr(&self) -> String {
        if !self.has_shelf_group_id() {
            return self.app_id.clone();
        }
        format!(
            "{}{}:{}",
            SHELF_GROUP_PREFIX, self.shelf_group_id, self.app_id
        )
    }

    /// Whether the id has a shelf group id.
    pub fn has_shelf_group_id(&self) -> bool {
        !self.shelf_group_id.is_empty()
    }

    /// `shelf_group_id()`.
    pub fn shelf_group_id(&self) -> &str {
        &self.shelf_group_id
    }

    /// `app_id()`.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// `valid()`: an id is valid when it has an app id.
    pub fn valid(&self) -> bool {
        !self.app_id.is_empty()
    }
}

impl PartialOrd for ArcAppShelfId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ArcAppShelfId {
    /// `operator<`: compares the shelf group ids, then the app ids.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.shelf_group_id
            .cmp(&other.shelf_group_id)
            .then_with(|| self.app_id.cmp(&other.app_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SHELF_GROUP_ID: &str = "test_shelf_group_id";
    const TEST_APP_ID: &str = "mconboelelhjpkbdhhiijkgcimoangdj";
    const TEST_INTENT_WITH_SHELF_GROUP: &str =
        "#Intent;S.org.chromium.arc.shelf_group_id=test_shelf_group_id;S.other=tmp;end";
    const TEST_INTENT_WITHOUT_SHELF_GROUP: &str = "#Intent;S.other=tmp;end";

    #[test]
    fn base_test_aaa() {
        let shelf_id1 = ArcAppShelfId::new(TEST_SHELF_GROUP_ID, TEST_APP_ID);
        assert!(shelf_id1.has_shelf_group_id());
        assert_eq!(shelf_id1.shelf_group_id(), TEST_SHELF_GROUP_ID);
        assert_eq!(shelf_id1.app_id(), TEST_APP_ID);
        let shelf_id2 = ArcAppShelfId::from_string(&shelf_id1.to_string_repr());
        assert_eq!(shelf_id1.shelf_group_id(), shelf_id2.shelf_group_id());
        assert_eq!(shelf_id1.app_id(), shelf_id2.app_id());

        let shelf_id3 = ArcAppShelfId::new("", TEST_APP_ID);
        assert!(!shelf_id3.has_shelf_group_id());
        assert_eq!(shelf_id3.app_id(), TEST_APP_ID);
        let shelf_id4 = ArcAppShelfId::from_string(&shelf_id3.to_string_repr());
        assert_eq!(shelf_id3.shelf_group_id(), shelf_id4.shelf_group_id());
        assert_eq!(shelf_id3.app_id(), shelf_id4.app_id());

        let shelf_id5 =
            ArcAppShelfId::from_intent_and_app_id(TEST_INTENT_WITH_SHELF_GROUP, TEST_APP_ID);
        assert!(shelf_id5.has_shelf_group_id());
        assert_eq!(shelf_id5.shelf_group_id(), TEST_SHELF_GROUP_ID);
        assert_eq!(shelf_id5.app_id(), TEST_APP_ID);

        let shelf_id6 =
            ArcAppShelfId::from_intent_and_app_id(TEST_INTENT_WITHOUT_SHELF_GROUP, TEST_APP_ID);
        assert!(!shelf_id6.has_shelf_group_id());
        assert_eq!(shelf_id6.app_id(), TEST_APP_ID);

        let shelf_id7 = ArcAppShelfId::from_intent_and_app_id("", TEST_APP_ID);
        assert!(!shelf_id7.has_shelf_group_id());
        assert_eq!(shelf_id7.app_id(), TEST_APP_ID);
    }

    #[test]
    fn from_string() {
        // A string containing just a valid crx id string yields a valid id.
        assert!(ArcAppShelfId::from_string(TEST_APP_ID).valid());
        // A serialized string with a group id and valid crx id yields a valid id.
        let id = ArcAppShelfId::new(TEST_SHELF_GROUP_ID, TEST_APP_ID);
        assert!(ArcAppShelfId::from_string(&id.to_string_repr()).valid());
        // An empty string yields an invalid id.
        assert!(!ArcAppShelfId::from_string("").valid());
        // A string with just a group id yields an invalid id.
        assert!(!ArcAppShelfId::from_string(TEST_SHELF_GROUP_ID).valid());
        // A string with arbitrary text (possibly a non-crx id) yields an invalid id.
        assert!(!ArcAppShelfId::from_string("ShelfWindowWatcher0").valid());
    }

    #[test]
    fn ordering_compares_group_then_app() {
        let a = ArcAppShelfId::new("a", TEST_APP_ID);
        let b = ArcAppShelfId::new("b", TEST_APP_ID);
        assert!(a < b);
        let same_group_other_app = ArcAppShelfId::new("a", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert!(same_group_other_app < a);
    }
}
