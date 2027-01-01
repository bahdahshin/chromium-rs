// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/parent_access/parent_access_metrics_utils.h`
//! and `.cc`.
//!
//! `FlowType` is the enum `ParentAccessParams::FlowType` of
//! `parent_access_ui.mojom`. The generated bindings are not in `chromium-mojom`,
//! so the enum is declared here with the values of the `.mojom` file.

/// `parent_access_ui::mojom::ParentAccessParams::FlowType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlowType {
    WebsiteAccess,
    ExtensionAccess,
}

/// The base name of the histogram of the show dialog errors.
pub const PARENT_ACCESS_WIDGET_SHOW_DIALOG_ERROR_HISTOGRAM_BASE: &str =
    "ChromeOS.FamilyLinkUser.ParentAccessWidgetShowDialogError";
/// The base name of the histogram of the flow results.
pub const PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE: &str =
    "ChromeOS.FamilyLinkUser.ParentAccess.FlowResult";
/// The base name of the histogram of the widget errors.
pub const PARENT_ACCESS_WIDGET_ERROR_HISTOGRAM_BASE: &str =
    "ChromeOS.FamilyLinkUser.ParentAccessWidgetError";

const SUFFIX_ALL: &str = "All";
const SUFFIX_EXTENSION_APPROVALS: &str = "ExtensionApprovals";
const SUFFIX_WEB_APPROVALS: &str = "WebApprovals";

/// `GetHistogramTitleForFlowType`: the base name followed by the suffix of the
/// flow type, separated by a dot. `None` gives the suffix `All`.
pub fn get_histogram_title_for_flow_type(
    parent_access_histogram_base: &str,
    flow_type: Option<FlowType>,
) -> String {
    let suffix = match flow_type {
        None => SUFFIX_ALL,
        Some(FlowType::WebsiteAccess) => SUFFIX_WEB_APPROVALS,
        Some(FlowType::ExtensionAccess) => SUFFIX_EXTENSION_APPROVALS,
    };
    format!("{parent_access_histogram_base}.{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_for_each_flow_type() {
        let base = PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE;
        assert_eq!(
            get_histogram_title_for_flow_type(base, None),
            "ChromeOS.FamilyLinkUser.ParentAccess.FlowResult.All"
        );
        assert_eq!(
            get_histogram_title_for_flow_type(base, Some(FlowType::WebsiteAccess)),
            "ChromeOS.FamilyLinkUser.ParentAccess.FlowResult.WebApprovals"
        );
        assert_eq!(
            get_histogram_title_for_flow_type(base, Some(FlowType::ExtensionAccess)),
            "ChromeOS.FamilyLinkUser.ParentAccess.FlowResult.ExtensionApprovals"
        );
    }
}
