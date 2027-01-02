// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/drive/request_util.h` and `.cc`.

use chromium_base::value::{Dict, Value};

/// `google_apis::util::kIfMatchAllHeader`.
pub const IF_MATCH_ALL_HEADER: &str = "If-Match: *";

/// `google_apis::util::kContentTypeApplicationJson`.
pub const CONTENT_TYPE_APPLICATION_JSON: &str = "application/json";

/// etag matching header.
const IF_MATCH_HEADER_PREFIX: &str = "If-Match: ";

const PARENT_LINK_KIND: &str = "drive#fileLink";

/// `GenerateIfMatchHeader`: matches any version when the etag is empty, and
/// the given version otherwise.
pub fn generate_if_match_header(etag: &str) -> String {
    if etag.is_empty() {
        IF_MATCH_ALL_HEADER.to_string()
    } else {
        format!("{IF_MATCH_HEADER_PREFIX}{etag}")
    }
}

/// `CreateParentValue`: a `{"kind": "drive#fileLink", "id": file_id}` dictionary.
pub fn create_parent_value(file_id: &str) -> Dict {
    let mut parent = Dict::new();
    parent.insert(
        "kind".to_string(),
        Value::String(PARENT_LINK_KIND.to_string()),
    );
    parent.insert("id".to_string(), Value::String(file_id.to_string()));
    parent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_if_match_header_cases() {
        // The header matched to all etag should be returned for empty etag.
        assert_eq!("If-Match: *", generate_if_match_header(""));
        // Otherwise, the returned header should be matched to the given etag.
        assert_eq!("If-Match: abcde", generate_if_match_header("abcde"));
        assert_eq!("If-Match: fake_etag", generate_if_match_header("fake_etag"));
    }

    #[test]
    fn create_parent_value_has_kind_and_id() {
        let parent = create_parent_value("file-id");
        assert_eq!(parent.len(), 2);
        assert_eq!(
            parent.get("kind"),
            Some(&Value::String("drive#fileLink".to_string()))
        );
        assert_eq!(
            parent.get("id"),
            Some(&Value::String("file-id".to_string()))
        );
    }
}
