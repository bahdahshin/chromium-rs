// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/click_link_policy.{h,cc}`.
//!
//! `base::expected<GURL, LinkDisqualificationReason>` is `Result<GURL,
//! LinkDisqualificationReason>`. The destination is parsed with the default
//! [`url_parse_s1::Url`] functions.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
    AXRole, ClickabilityReason, ContentAttributeType,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::apc_node_resolver::ResolvedApcNode;

/// Reason a target node from an actionable `AnnotatedPageContent` snapshot is
/// not eligible for autonomous safe-link navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkDisqualificationReason {
    NotAnchor,
    InteractionDisabled,
    InteractiveAriaRole,
    MissingOrInvalidUrl,
    DisallowedScheme,
}

/// `IsDisallowedInteractiveWidgetClickabilityReason()`.
///
/// `CLICKABILITY_REASON_CLICK_HANDLER` and `CLICKABILITY_REASON_MOUSE_CLICK` are
/// allowed, because many standard navigation links attach analytics or router
/// click handlers.
fn is_disallowed_interactive_widget_clickability_reason(reason: ClickabilityReason) -> bool {
    matches!(
        reason,
        ClickabilityReason::CLICKABILITY_REASON_ARIA_HAS_POPUP
            | ClickabilityReason::CLICKABILITY_REASON_ARIA_EXPANDED_TRUE
            | ClickabilityReason::CLICKABILITY_REASON_ARIA_EXPANDED_FALSE
            | ClickabilityReason::CLICKABILITY_REASON_ARIA_TOGGLE
            | ClickabilityReason::CLICKABILITY_REASON_ARIA_SELECTABLE
            | ClickabilityReason::CLICKABILITY_REASON_EDITABLE
    )
}

/// Deterministically evaluates whether `resolved_node` from an actionable
/// `AnnotatedPageContent` snapshot is an enabled HTTP or HTTPS `<a>` link
/// eligible for autonomous navigation.
///
/// Returns the resolved destination on success, or the first reason the target
/// is disqualified. Target URLs that are invalid, use embedded credentials, or
/// use non-HTTP(S) schemes are rejected.
///
/// Visibility and occlusion checks are out of scope for APC-based policy
/// evaluation. Same-document and fragment-link filtering and SPA
/// `history.pushState()` links are also not handled here. `<a download>`,
/// `<a ping>`, `Content-Disposition: attachment` and delegated ancestor `click`
/// listeners are not detected.
pub fn qualify_safe_link(
    resolved_node: &ResolvedApcNode<'_>,
) -> Result<GURL, LinkDisqualificationReason> {
    let attrs = resolved_node.node.content_attributes();
    if attrs.attribute_type() != ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR
        || !attrs.has_anchor_data()
    {
        return Err(LinkDisqualificationReason::NotAnchor);
    }

    if resolved_node.in_disabled_subtree
        || !attrs
            .interaction_info()
            .interaction_disabled_reasons
            .is_empty()
    {
        return Err(LinkDisqualificationReason::InteractionDisabled);
    }

    // Blink only populates `aria_role` when an explicit `role="..."` attribute is
    // present. A strict allowlist disqualifies widget anchors such as
    // `role="button"`, `role="menuitem"`, `role="checkbox"` or `role="treeitem"`.
    if attrs.has_aria_role() && attrs.aria_role() != AXRole::AX_ROLE_LINK {
        return Err(LinkDisqualificationReason::InteractiveAriaRole);
    }

    if attrs
        .interaction_info()
        .clickability_reasons
        .iter()
        .any(|reason| is_disallowed_interactive_widget_clickability_reason(*reason))
    {
        return Err(LinkDisqualificationReason::InteractiveAriaRole);
    }

    let target_url = GURL::from_bytes(&Url::default(), attrs.anchor_data().url().as_bytes());
    if !target_url.is_valid() || target_url.has_username() || target_url.has_password() {
        return Err(LinkDisqualificationReason::MissingOrInvalidUrl);
    }
    if !target_url.scheme_is_http_or_https() {
        return Err(LinkDisqualificationReason::DisallowedScheme);
    }

    Ok(target_url)
}

/// `ToStringView()`: a stable snake_case identifier for journaling `reason`.
pub fn to_string_view(reason: LinkDisqualificationReason) -> &'static str {
    match reason {
        LinkDisqualificationReason::NotAnchor => "not_anchor",
        LinkDisqualificationReason::InteractionDisabled => "interaction_disabled",
        LinkDisqualificationReason::InteractiveAriaRole => "interactive_aria_role",
        LinkDisqualificationReason::MissingOrInvalidUrl => "missing_or_invalid_url",
        LinkDisqualificationReason::DisallowedScheme => "disallowed_scheme",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
        AnchorData, ContentAttributes, ContentAttributes_ContentDataOneof, ContentNode,
        InteractionDisabledReason,
    };
    use url_parse_s1::gurl;

    fn make_anchor(dom_node_id: i32, url: &str) -> ContentNode {
        let attrs = ContentAttributes {
            common_ancestor_dom_node_id: Some(dom_node_id),
            attribute_type: Some(ContentAttributeType::CONTENT_ATTRIBUTE_ANCHOR),
            content_data: Some(ContentAttributes_ContentDataOneof::AnchorData(AnchorData {
                url: Some(url.to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };
        ContentNode {
            content_attributes: Some(attrs),
            ..Default::default()
        }
    }

    /// Mutable access to the attributes of `node`, which `make_anchor` sets.
    fn attrs_mut(node: &mut ContentNode) -> &mut ContentAttributes {
        node.content_attributes
            .get_or_insert_with(ContentAttributes::default)
    }

    fn resolved(node: &ContentNode) -> ResolvedApcNode<'_> {
        ResolvedApcNode {
            node,
            in_disabled_subtree: false,
            search_container: None,
        }
    }

    fn add_clickability_reason(node: &mut ContentNode, reason: ClickabilityReason) {
        attrs_mut(node)
            .interaction_info
            .get_or_insert_with(Default::default)
            .clickability_reasons
            .push(reason);
    }

    #[test]
    fn qualify_safe_link_accepts_valid_http_and_https_links() {
        let same_origin = make_anchor(1, "https://example.com/article/42");
        assert_eq!(
            qualify_safe_link(&resolved(&same_origin)),
            Ok(gurl("https://example.com/article/42"))
        );

        let cross_origin = make_anchor(2, "http://news.example.org/story?id=7#chapter-2");
        assert_eq!(
            qualify_safe_link(&resolved(&cross_origin)),
            Ok(gurl("http://news.example.org/story?id=7#chapter-2"))
        );

        let fragment_link = make_anchor(3, "https://example.com/inbox#section");
        assert_eq!(
            qualify_safe_link(&resolved(&fragment_link)),
            Ok(gurl("https://example.com/inbox#section"))
        );

        let mut explicit_link_role = make_anchor(4, "https://example.com/about");
        attrs_mut(&mut explicit_link_role).aria_role = Some(AXRole::AX_ROLE_LINK);
        assert_eq!(
            qualify_safe_link(&resolved(&explicit_link_role)),
            Ok(gurl("https://example.com/about"))
        );

        let allowed_reasons = [
            ClickabilityReason::CLICKABILITY_REASON_CLICK_HANDLER,
            ClickabilityReason::CLICKABILITY_REASON_MOUSE_CLICK,
            ClickabilityReason::CLICKABILITY_REASON_CURSOR_POINTER,
        ];
        for reason in allowed_reasons {
            let mut node = make_anchor(5, "https://example.com/docs");
            add_clickability_reason(&mut node, reason);
            assert_eq!(
                qualify_safe_link(&resolved(&node)),
                Ok(gurl("https://example.com/docs")),
                "reason {}",
                reason.0
            );
        }
    }

    #[test]
    fn qualify_safe_link_rejects_non_anchor() {
        let mut button = make_anchor(1, "https://example.com/dest");
        attrs_mut(&mut button).attribute_type =
            Some(ContentAttributeType::CONTENT_ATTRIBUTE_FORM_CONTROL);
        assert_eq!(
            qualify_safe_link(&resolved(&button)),
            Err(LinkDisqualificationReason::NotAnchor)
        );

        let mut anchor_without_data = make_anchor(2, "https://example.com/dest");
        attrs_mut(&mut anchor_without_data).content_data = None;
        assert_eq!(
            qualify_safe_link(&resolved(&anchor_without_data)),
            Err(LinkDisqualificationReason::NotAnchor)
        );
    }

    #[test]
    fn qualify_safe_link_rejects_interaction_disabled() {
        let mut disabled = make_anchor(1, "https://example.com/dest");
        attrs_mut(&mut disabled)
            .interaction_info
            .get_or_insert_with(Default::default)
            .interaction_disabled_reasons
            .push(InteractionDisabledReason::INTERACTION_DISABLED_REASON_ARIA_DISABLED);
        assert_eq!(
            qualify_safe_link(&resolved(&disabled)),
            Err(LinkDisqualificationReason::InteractionDisabled)
        );

        let enabled = make_anchor(2, "https://example.com/dest");
        let in_disabled_subtree = ResolvedApcNode {
            node: &enabled,
            in_disabled_subtree: true,
            search_container: None,
        };
        assert_eq!(
            qualify_safe_link(&in_disabled_subtree),
            Err(LinkDisqualificationReason::InteractionDisabled)
        );
    }

    #[test]
    fn qualify_safe_link_enforces_strict_aria_role_allowlist() {
        let disallowed_roles = [
            AXRole::AX_ROLE_BUTTON,
            AXRole::AX_ROLE_MENUITEM,
            AXRole::AX_ROLE_CHECKBOX,
            AXRole::AX_ROLE_RADIOBUTTON,
            AXRole::AX_ROLE_TREEITEM,
            AXRole::AX_ROLE_TAB,
            AXRole::AX_ROLE_SWITCH,
        ];
        for role in disallowed_roles {
            let mut node = make_anchor(1, "https://example.com/action");
            attrs_mut(&mut node).aria_role = Some(role);
            assert_eq!(
                qualify_safe_link(&resolved(&node)),
                Err(LinkDisqualificationReason::InteractiveAriaRole),
                "role {}",
                role.0
            );
        }
    }

    #[test]
    fn qualify_safe_link_rejects_interactive_clickability_reasons() {
        let disallowed_reasons = [
            ClickabilityReason::CLICKABILITY_REASON_ARIA_HAS_POPUP,
            ClickabilityReason::CLICKABILITY_REASON_ARIA_EXPANDED_TRUE,
            ClickabilityReason::CLICKABILITY_REASON_ARIA_EXPANDED_FALSE,
            ClickabilityReason::CLICKABILITY_REASON_ARIA_TOGGLE,
            ClickabilityReason::CLICKABILITY_REASON_ARIA_SELECTABLE,
            ClickabilityReason::CLICKABILITY_REASON_EDITABLE,
        ];
        for reason in disallowed_reasons {
            let mut node = make_anchor(1, "https://example.com/menu");
            add_clickability_reason(&mut node, reason);
            assert_eq!(
                qualify_safe_link(&resolved(&node)),
                Err(LinkDisqualificationReason::InteractiveAriaRole),
                "reason {}",
                reason.0
            );
        }

        // Allowed clickability reasons do not mask disallowed widget reasons.
        let mut mixed = make_anchor(2, "https://example.com/menu");
        add_clickability_reason(
            &mut mixed,
            ClickabilityReason::CLICKABILITY_REASON_CLICK_HANDLER,
        );
        add_clickability_reason(
            &mut mixed,
            ClickabilityReason::CLICKABILITY_REASON_ARIA_HAS_POPUP,
        );
        assert_eq!(
            qualify_safe_link(&resolved(&mixed)),
            Err(LinkDisqualificationReason::InteractiveAriaRole)
        );
    }

    #[test]
    fn qualify_safe_link_rejects_invalid_and_disallowed_urls() {
        let invalid_urls = [
            "",
            "/relative/path",
            "https://user:pass@example.com/dest",
            "https://:pass@example.com/dest",
            "https://trusted.example@evil.example/",
            "https://x@example.com/inbox#delete",
        ];
        for url in invalid_urls {
            let node = make_anchor(1, url);
            assert_eq!(
                qualify_safe_link(&resolved(&node)),
                Err(LinkDisqualificationReason::MissingOrInvalidUrl),
                "url {url}"
            );
        }

        let disallowed_urls = [
            "javascript:void(0)",
            "mailto:user@example.com",
            "tel:+15551234567",
            "chrome://settings",
            "file:///etc/passwd",
            "data:text/html,hi",
            "blob:https://example.com/1234",
        ];
        for url in disallowed_urls {
            let node = make_anchor(2, url);
            assert_eq!(
                qualify_safe_link(&resolved(&node)),
                Err(LinkDisqualificationReason::DisallowedScheme),
                "url {url}"
            );
        }
    }

    #[test]
    fn reason_to_string_returns_stable_names() {
        assert_eq!(
            to_string_view(LinkDisqualificationReason::NotAnchor),
            "not_anchor"
        );
        assert_eq!(
            to_string_view(LinkDisqualificationReason::InteractionDisabled),
            "interaction_disabled"
        );
        assert_eq!(
            to_string_view(LinkDisqualificationReason::InteractiveAriaRole),
            "interactive_aria_role"
        );
        assert_eq!(
            to_string_view(LinkDisqualificationReason::MissingOrInvalidUrl),
            "missing_or_invalid_url"
        );
        assert_eq!(
            to_string_view(LinkDisqualificationReason::DisallowedScheme),
            "disallowed_scheme"
        );
    }
}
