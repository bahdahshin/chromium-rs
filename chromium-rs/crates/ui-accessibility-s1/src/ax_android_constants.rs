// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/ax_android_constants.h` and `.cc`.
//!
//! The class names are the Android view class names that the accessibility
//! tree reports. Each C++ `kAX...Classname` constant is an `AX_..._CLASSNAME`
//! constant here, with the same text.

pub const AX_AUTO_COMPLETE_TEXT_VIEW_CLASSNAME: &str = "android.widget.AutoCompleteTextView";
pub const AX_ABS_LIST_VIEW_CLASSNAME: &str = "android.widget.AbsListView";
pub const AX_ALERT_DIALOG_CLASSNAME: &str = "android.app.AlertDialog";
pub const AX_BANNER_CLASSNAME: &str = "android.accessibility.role.Banner";
pub const AX_BLOCKQUOTE_CLASSNAME: &str = "android.text.style.QuoteSpan";
pub const AX_BUTTON_CLASSNAME: &str = "android.widget.Button";
pub const AX_CHECK_BOX_CLASSNAME: &str = "android.widget.CheckBox";
pub const AX_CHECKED_TEXT_VIEW_CLASSNAME: &str = "android.widget.CheckedTextView";
pub const AX_CODE_CLASSNAME: &str = "android.accessibility.role.Code";
pub const AX_COMMENT_CLASSNAME: &str = "android.accessibility.role.Comment";
pub const AX_COMPLEMENTARY_CLASSNAME: &str = "android.accessibility.role.Complementary";
pub const AX_COMPOUND_BUTTON_CLASSNAME: &str = "android.widget.CompoundButton";
pub const AX_CONTENT_INFO_CLASSNAME: &str = "android.accessibility.role.ContentInfo";
pub const AX_DATE_PICKER_CLASSNAME: &str = "android.widget.DatePicker";
pub const AX_DELETION_CLASSNAME: &str = "android.accessibility.role.Deletion";
pub const AX_EDIT_TEXT_CLASSNAME: &str = "android.widget.EditText";
pub const AX_EMPHASIS_CLASSNAME: &str = "android.accessibility.role.Emphasis";
pub const AX_FORM_CLASSNAME: &str = "android.accessibility.role.Form";
pub const AX_GRID_VIEW_CLASSNAME: &str = "android.widget.GridView";
pub const AX_HORIZONTAL_SCROLL_VIEW_CLASSNAME: &str = "android.widget.HorizontalScrollView";
pub const AX_IMAGE_CLASSNAME: &str = "android.widget.Image";
pub const AX_IMAGE_BUTTON_CLASSNAME: &str = "android.widget.ImageButton";
pub const AX_IMAGE_VIEW_CLASSNAME: &str = "android.widget.ImageView";
pub const AX_INSERTION_CLASSNAME: &str = "android.accessibility.role.Insertion";
pub const AX_LIST_VIEW_CLASSNAME: &str = "android.widget.ListView";
pub const AX_MAIN_CONTENT_CLASSNAME: &str = "android.accessibility.role.MainContent";
pub const AX_MARK_CLASSNAME: &str = "android.accessibility.role.Mark";
pub const AX_MENU_ITEM_CLASSNAME: &str = "android.view.MenuItem";
pub const AX_MULTI_AUTO_COMPLETE_TEXT_VIEW_CLASSNAME: &str =
    "android.widget.MultiAutoCompleteTextView";
pub const AX_NAVIGATION_VIEW_CLASSNAME: &str =
    "com.google.android.material.navigation.NavigationView";
pub const AX_NOTE_CLASSNAME: &str = "android.accessibility.role.Note";
pub const AX_PAGER_CLASSNAME: &str = "android.support.v4.view.ViewPager";
pub const AX_PROGRESS_BAR_CLASSNAME: &str = "android.widget.ProgressBar";
pub const AX_RADIO_BUTTON_CLASSNAME: &str = "android.widget.RadioButton";
pub const AX_RADIO_GROUP_CLASSNAME: &str = "android.widget.RadioGroup";
pub const AX_REGION_CLASSNAME: &str = "android.accessibility.role.Region";
pub const AX_SCROLL_VIEW_CLASSNAME: &str = "android.widget.ScrollView";
pub const AX_SEARCH_VIEW_CLASSNAME: &str = "android.widget.SearchView";
pub const AX_SECTION_FOOTER_CLASSNAME: &str = "android.accessibility.role.SectionFooter";
pub const AX_SECTION_HEADER_CLASSNAME: &str = "android.accessibility.role.SectionHeader";
pub const AX_SEEK_BAR_CLASSNAME: &str = "android.widget.SeekBar";
pub const AX_SPINNER_CLASSNAME: &str = "android.widget.Spinner";
pub const AX_STRONG_CLASSNAME: &str = "android.accessibility.role.Strong";
pub const AX_SUBSCRIPT_SPAN_CLASSNAME: &str = "android.text.style.SubscriptSpan";
pub const AX_SUGGESTION_CLASSNAME: &str = "android.accessibility.role.Suggestion";
pub const AX_SUPERSCRIPT_SPAN_CLASSNAME: &str = "android.text.style.SuperscriptSpan";
pub const AX_SWITCH_CLASSNAME: &str = "android.widget.Switch";
pub const AX_TAB_WIDGET_CLASSNAME: &str = "android.widget.TabWidget";
pub const AX_TERM_CLASSNAME: &str = "android.accessibility.role.Term";
pub const AX_TEXT_VIEW_CLASSNAME: &str = "android.widget.TextView";
pub const AX_TIME_PICKER_CLASSNAME: &str = "android.widget.TimePicker";
pub const AX_TOGGLE_BUTTON_CLASSNAME: &str = "android.widget.ToggleButton";
pub const AX_VIEW_CLASSNAME: &str = "android.view.View";
pub const AX_VIEW_GROUP_CLASSNAME: &str = "android.view.ViewGroup";
pub const AX_WEB_VIEW_CLASSNAME: &str = "android.webkit.WebView";

/// `kSecurePasswordBullet`: the character that hides a password.
pub const SECURE_PASSWORD_BULLET: u16 = 0x2022;

/// `kAXAndroidInvalidViewId`: matches `View.NO_ID` in `android.view.View`.
pub const AX_ANDROID_INVALID_VIEW_ID: i32 = -1;

/// `kAXAndroidUndefinedSelectionIndex`: a selection index that is not set.
pub const AX_ANDROID_UNDEFINED_SELECTION_INDEX: i32 = -1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names_and_bullet() {
        assert_eq!(AX_VIEW_CLASSNAME, "android.view.View");
        assert_eq!(AX_WEB_VIEW_CLASSNAME, "android.webkit.WebView");
        assert_eq!(AX_MENU_ITEM_CLASSNAME, "android.view.MenuItem");
        assert_eq!(SECURE_PASSWORD_BULLET, 0x2022);
        assert_eq!(AX_ANDROID_INVALID_VIEW_ID, -1);
    }

    #[test]
    fn undefined_selection_index() {
        assert_eq!(AX_ANDROID_UNDEFINED_SELECTION_INDEX, -1);
    }
}
