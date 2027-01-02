// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Keys and event names of the `webNavigation` extension API.
//!
//! Port of `chrome/browser/extensions/api/web_navigation/web_navigation_api_constants.{h,cc}`.

/// `kErrorKey`.
pub const ERROR_KEY: &str = "error";
/// `kDocumentIdKey`.
pub const DOCUMENT_ID_KEY: &str = "documentId";
/// `kDocumentLifecycleKey`.
pub const DOCUMENT_LIFECYCLE_KEY: &str = "documentLifecycle";
/// `kFrameIdKey`.
pub const FRAME_ID_KEY: &str = "frameId";
/// `kFrameTypeKey`.
pub const FRAME_TYPE_KEY: &str = "frameType";
/// `kParentDocumentIdKey`.
pub const PARENT_DOCUMENT_ID_KEY: &str = "parentDocumentId";
/// `kParentFrameIdKey`.
pub const PARENT_FRAME_ID_KEY: &str = "parentFrameId";
/// `kProcessIdKey`.
pub const PROCESS_ID_KEY: &str = "processId";
/// `kReplacedTabIdKey`.
pub const REPLACED_TAB_ID_KEY: &str = "replacedTabId";
/// `kSourceFrameIdKey`.
pub const SOURCE_FRAME_ID_KEY: &str = "sourceFrameId";
/// `kSourceProcessIdKey`.
pub const SOURCE_PROCESS_ID_KEY: &str = "sourceProcessId";
/// `kSourceTabIdKey`.
pub const SOURCE_TAB_ID_KEY: &str = "sourceTabId";
/// `kTabIdKey`.
pub const TAB_ID_KEY: &str = "tabId";
/// `kTimeStampKey`.
pub const TIME_STAMP_KEY: &str = "timeStamp";
/// `kTransitionTypeKey`.
pub const TRANSITION_TYPE_KEY: &str = "transitionType";
/// `kTransitionQualifiersKey`.
pub const TRANSITION_QUALIFIERS_KEY: &str = "transitionQualifiers";
/// `kUrlKey`.
pub const URL_KEY: &str = "url";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_api_names() {
        assert_eq!(ERROR_KEY, "error");
        assert_eq!(DOCUMENT_ID_KEY, "documentId");
        assert_eq!(DOCUMENT_LIFECYCLE_KEY, "documentLifecycle");
        assert_eq!(FRAME_ID_KEY, "frameId");
        assert_eq!(FRAME_TYPE_KEY, "frameType");
        assert_eq!(PARENT_DOCUMENT_ID_KEY, "parentDocumentId");
        assert_eq!(PARENT_FRAME_ID_KEY, "parentFrameId");
        assert_eq!(PROCESS_ID_KEY, "processId");
        assert_eq!(REPLACED_TAB_ID_KEY, "replacedTabId");
        assert_eq!(SOURCE_FRAME_ID_KEY, "sourceFrameId");
        assert_eq!(SOURCE_PROCESS_ID_KEY, "sourceProcessId");
        assert_eq!(SOURCE_TAB_ID_KEY, "sourceTabId");
        assert_eq!(TAB_ID_KEY, "tabId");
        assert_eq!(TIME_STAMP_KEY, "timeStamp");
        assert_eq!(TRANSITION_TYPE_KEY, "transitionType");
        assert_eq!(TRANSITION_QUALIFIERS_KEY, "transitionQualifiers");
        assert_eq!(URL_KEY, "url");
    }
}
