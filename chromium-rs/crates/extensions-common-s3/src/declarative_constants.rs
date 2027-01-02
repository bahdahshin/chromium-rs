// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/api/declarative/declarative_constants.{h,cc}`.

/// `declarative_content_constants::kOnPageChanged`.
pub const ON_PAGE_CHANGED: &str = "declarativeContent.onPageChanged";
/// `declarative_content_constants::kAllFrames`.
pub const ALL_FRAMES: &str = "allFrames";
/// `declarative_content_constants::kCss`.
pub const CSS: &str = "css";
/// `declarative_content_constants::kInstanceType`.
pub const INSTANCE_TYPE: &str = "instanceType";
/// `declarative_content_constants::kIsBookmarked`.
pub const IS_BOOKMARKED: &str = "isBookmarked";
/// `declarative_content_constants::kJs`.
pub const JS: &str = "js";
/// `declarative_content_constants::kMatchAboutBlank`.
pub const MATCH_ABOUT_BLANK: &str = "matchAboutBlank";
/// `declarative_content_constants::kPageUrl`.
pub const PAGE_URL: &str = "pageUrl";
/// `declarative_content_constants::kPageStateMatcherType`.
pub const PAGE_STATE_MATCHER_TYPE: &str = "declarativeContent.PageStateMatcher";
/// `declarative_content_constants::kShowAction`.
pub const SHOW_ACTION: &str = "declarativeContent.ShowAction";
/// `declarative_content_constants::kRequestContentScript`.
pub const REQUEST_CONTENT_SCRIPT: &str = "declarativeContent.RequestContentScript";
/// `declarative_content_constants::kSetIcon`.
pub const SET_ICON: &str = "declarativeContent.SetIcon";
/// `declarative_content_constants::kLegacyShowAction`.
pub const LEGACY_SHOW_ACTION: &str = "declarativeContent.ShowPageAction";

/// `declarative_content_constants::ContentActionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentActionType {
    ShowAction = 0,
    SetIcon = 1,
    RequestContentScript = 2,
}

impl ContentActionType {
    /// `kMaxValue`, which is `kRequestContentScript`.
    pub const MAX_VALUE: ContentActionType = ContentActionType::RequestContentScript;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_strings() {
        assert_eq!("declarativeContent.onPageChanged", ON_PAGE_CHANGED);
        assert_eq!("allFrames", ALL_FRAMES);
        assert_eq!("css", CSS);
        assert_eq!("instanceType", INSTANCE_TYPE);
        assert_eq!("isBookmarked", IS_BOOKMARKED);
        assert_eq!("js", JS);
        assert_eq!("matchAboutBlank", MATCH_ABOUT_BLANK);
        assert_eq!("pageUrl", PAGE_URL);
        assert_eq!(
            "declarativeContent.PageStateMatcher",
            PAGE_STATE_MATCHER_TYPE
        );
        assert_eq!("declarativeContent.ShowAction", SHOW_ACTION);
        assert_eq!(
            "declarativeContent.RequestContentScript",
            REQUEST_CONTENT_SCRIPT
        );
        assert_eq!("declarativeContent.SetIcon", SET_ICON);
        assert_eq!("declarativeContent.ShowPageAction", LEGACY_SHOW_ACTION);
    }

    #[test]
    fn action_type_values() {
        assert_eq!(0, ContentActionType::ShowAction as i32);
        assert_eq!(1, ContentActionType::SetIcon as i32);
        assert_eq!(2, ContentActionType::RequestContentScript as i32);
        assert_eq!(
            ContentActionType::RequestContentScript,
            ContentActionType::MAX_VALUE
        );
    }
}
