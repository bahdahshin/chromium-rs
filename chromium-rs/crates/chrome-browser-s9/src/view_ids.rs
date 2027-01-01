// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! `ViewID` of `chrome/browser/ui/view_ids.h`: identifiers of views.

/// Identifier of a view. The values are the C++ `ViewID` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ViewId(pub i32);

impl ViewId {
    pub const VIEW_ID_NONE: ViewId = ViewId(0);
    pub const VIEW_ID_MINIMIZE_BUTTON: ViewId = ViewId(1);
    pub const VIEW_ID_MAXIMIZE_BUTTON: ViewId = ViewId(2);
    pub const VIEW_ID_RESTORE_BUTTON: ViewId = ViewId(3);
    pub const VIEW_ID_CLOSE_BUTTON: ViewId = ViewId(4);
    pub const VIEW_ID_WINDOW_ICON: ViewId = ViewId(5);
    pub const VIEW_ID_WINDOW_TITLE: ViewId = ViewId(6);
    pub const VIEW_ID_WEB_APP_FRAME_TOOLBAR: ViewId = ViewId(7);
    pub const VIEW_ID_WEB_APP_ORIGIN_TEXT: ViewId = ViewId(8);
    pub const VIEW_ID_TAB_0: ViewId = ViewId(9);
    pub const VIEW_ID_TAB_1: ViewId = ViewId(10);
    pub const VIEW_ID_TAB_2: ViewId = ViewId(11);
    pub const VIEW_ID_TAB_3: ViewId = ViewId(12);
    pub const VIEW_ID_TAB_4: ViewId = ViewId(13);
    pub const VIEW_ID_TAB_5: ViewId = ViewId(14);
    pub const VIEW_ID_TAB_6: ViewId = ViewId(15);
    pub const VIEW_ID_TAB_7: ViewId = ViewId(16);
    pub const VIEW_ID_TAB_8: ViewId = ViewId(17);
    pub const VIEW_ID_TAB_9: ViewId = ViewId(18);
    pub const VIEW_ID_TAB_LAST: ViewId = ViewId(19);
    pub const VIEW_ID_TAB: ViewId = ViewId(20);
    pub const VIEW_ID_TAB_STRIP: ViewId = ViewId(21);
    pub const VIEW_ID_NEW_TAB_PROMO: ViewId = ViewId(22);
    pub const VIEW_ID_TOOLBAR: ViewId = ViewId(1000);
    pub const VIEW_ID_BACK_BUTTON: ViewId = ViewId(1001);
    pub const VIEW_ID_FORWARD_BUTTON: ViewId = ViewId(1002);
    pub const VIEW_ID_RELOAD_BUTTON: ViewId = ViewId(1003);
    pub const VIEW_ID_HOME_BUTTON: ViewId = ViewId(1004);
    pub const VIEW_ID_STAR_BUTTON: ViewId = ViewId(1005);
    pub const VIEW_ID_EXTENSIONS_MENU_BUTTON: ViewId = ViewId(1006);
    pub const VIEW_ID_APP_MENU: ViewId = ViewId(1007);
    pub const VIEW_ID_BROWSER_ACTION_TOOLBAR: ViewId = ViewId(1008);
    pub const VIEW_ID_BROWSER_ACTION: ViewId = ViewId(1009);
    pub const VIEW_ID_FEEDBACK_BUTTON: ViewId = ViewId(1010);
    pub const VIEW_ID_LOCATION_ICON: ViewId = ViewId(1011);
    pub const VIEW_ID_OMNIBOX: ViewId = ViewId(1012);
    pub const VIEW_ID_SCRIPT_BUBBLE: ViewId = ViewId(1013);
    pub const VIEW_ID_SAVE_CREDIT_CARD_BUTTON: ViewId = ViewId(1014);
    pub const VIEW_ID_SAVE_IBAN_BUTTON: ViewId = ViewId(1015);
    pub const VIEW_ID_MIGRATE_LOCAL_CREDIT_CARD_BUTTON: ViewId = ViewId(1016);
    pub const VIEW_ID_TRANSLATE_BUTTON: ViewId = ViewId(1017);
    pub const VIEW_ID_AVATAR_BUTTON: ViewId = ViewId(1018);
    pub const VIEW_ID_WEBAUTHN_BUTTON: ViewId = ViewId(1019);
    pub const VIEW_ID_MANAGEMENT_BUTTON: ViewId = ViewId(1020);
    pub const VIEW_ID_CONTENT_SETTING_JAVASCRIPT: ViewId = ViewId(1021);
    pub const VIEW_ID_CONTENT_SETTING_POPUP: ViewId = ViewId(1022);
    pub const VIEW_ID_BOOKMARK_BAR: ViewId = ViewId(1023);
    pub const VIEW_ID_ALL_BOOKMARKS: ViewId = ViewId(1024);
    pub const VIEW_ID_MANAGED_BOOKMARKS: ViewId = ViewId(1025);
    pub const VIEW_ID_BOOKMARK_BAR_ELEMENT: ViewId = ViewId(1026);
    pub const VIEW_ID_FIND_IN_PAGE_TEXT_FIELD: ViewId = ViewId(1027);
    pub const VIEW_ID_FIND_IN_PAGE_PREVIOUS_BUTTON: ViewId = ViewId(1028);
    pub const VIEW_ID_FIND_IN_PAGE_NEXT_BUTTON: ViewId = ViewId(1029);
    pub const VIEW_ID_FIND_IN_PAGE_PREVIOUS_OUTSIDE_VIEWPORT_BUTTON: ViewId = ViewId(1030);
    pub const VIEW_ID_FIND_IN_PAGE_NEXT_OUTSIDE_VIEWPORT_BUTTON: ViewId = ViewId(1031);
    pub const VIEW_ID_FIND_IN_PAGE_MATCH_CASE_BUTTON: ViewId = ViewId(1032);
    pub const VIEW_ID_FIND_IN_PAGE_CLOSE_BUTTON: ViewId = ViewId(1033);
    pub const VIEW_ID_TAB_CONTAINER: ViewId = ViewId(1034);
    pub const VIEW_ID_DEV_TOOLS_DOCKED: ViewId = ViewId(1035);
    pub const VIEW_ID_LENS_OVERLAY: ViewId = ViewId(1036);
    pub const VIEW_ID_READ_ANYTHING_OVERLAY: ViewId = ViewId(1037);
    pub const VIEW_ID_ACTOR_OVERLAY: ViewId = ViewId(1038);
    pub const VIEW_ID_CONTENTS_SPLIT: ViewId = ViewId(1039);
    pub const VIEW_ID_INFO_BAR_CONTAINER: ViewId = ViewId(1040);
    pub const VIEW_ID_APP_IDENTITY_UPDATE_HEADER: ViewId = ViewId(1041);
    pub const VIEW_ID_PREDEFINED_COUNT: ViewId = ViewId(1042);
    pub const VIEW_ID_ACTION_BOX_BUTTON: ViewId = ViewId(1043);
    pub const VIEW_ID_MEDIA_PICKER_SCREEN_SCROLL_VIEW: ViewId = ViewId(1044);
}
