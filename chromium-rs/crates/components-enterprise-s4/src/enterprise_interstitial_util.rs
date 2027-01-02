// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/connectors/core/enterprise_interstitial_util.cc`.

use chromium_proto::components::safe_browsing::core::common::proto::realtimeapi::MatchedUrlNavigationRule;
use components_prefs_s2::unsafe_resource::UnsafeResource;
use url_parse_s1::gurl;

/// `GetCustomMessageFromNavigationRule` (anonymous namespace).
fn get_custom_message_from_navigation_rule(rule: &MatchedUrlNavigationRule) -> Vec<u16> {
    let mut custom_message: Vec<u16> = Vec::new();
    if rule.has_custom_message() {
        for custom_segment in &rule.custom_message().message_segments {
            let text = custom_segment.text();
            if custom_segment.has_link() && gurl(custom_segment.link()).is_valid() {
                push_str(&mut custom_message, "<a target=\"_blank\" href=\"");
                push_str(&mut custom_message, custom_segment.link());
                push_str(&mut custom_message, "\">");
                push_str(&mut custom_message, text);
                push_str(&mut custom_message, "</a>");
            } else {
                push_str(&mut custom_message, text);
            }
        }
    }
    custom_message
}

/// Appends the UTF-16 form of `text` (`base::UTF8ToUTF16`; the input is
/// already valid UTF-8).
fn push_str(out: &mut Vec<u16>, text: &str) {
    out.extend(text.encode_utf16());
}

/// `GetUrlFilteringCustomMessage`: returns the custom message of the highest
/// severity matched navigation rule of the first unsafe resource, as UTF-16.
pub fn get_url_filtering_custom_message<M>(unsafe_resources: &[UnsafeResource<M>]) -> Vec<u16> {
    let mut custom_message: Vec<u16> = Vec::new();
    let mut highest_severity_verdict: i32 = 0;
    if let Some(first) = unsafe_resources.first() {
        let threat_infos = &first.rt_lookup_response.threat_info;
        if !threat_infos.is_empty() {
            // If it exists, We pick a non-empty custom message from all matched rules
            // at the same highest severity level.
            for threat_info in threat_infos {
                if !threat_info.has_matched_url_navigation_rule() || !threat_info.has_verdict_type()
                {
                    continue;
                }
                let current_verdict: i32 = threat_info.verdict_type().0;
                // Verdict type is an enum from 1 to 100 representing the danger
                // confidence level.
                if current_verdict >= highest_severity_verdict {
                    let message = get_custom_message_from_navigation_rule(
                        threat_info.matched_url_navigation_rule(),
                    );
                    if !message.is_empty() {
                        custom_message = message;
                    }
                    highest_severity_verdict = current_verdict;
                }
            }
        }
    }
    custom_message
}
