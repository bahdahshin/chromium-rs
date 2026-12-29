// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/growth/campaigns_utils.h` and `.cc`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use chromeos_ash_s2::campaigns_constants::CampaignEvent;
use url_s2::gurl::GURL;

/// The number of `campaign_id`s that one histogram covers.
/// NOTE: Do not change the number. It is stored in the sparse histograms.
const CAMPAIGNS_COUNT_PER_HISTOGRAM: i32 = 500;

/// `GetAppGroupIdMap()`: app ids and domain names to their group event.
/// A `BTreeMap` iterates in the order of the keys, as the sorted
/// `FixedFlatMap` does.
fn app_group_id_map() -> &'static BTreeMap<&'static str, &'static str> {
    static MAP: OnceLock<BTreeMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        // PWA:
        const GOOGLE_DOCS_APP_ID_PWA: &str = "mpnpojknpmmopombnjdcgaaiekajbnjb";
        const GOOGLE_DRIVE_APP_ID_PWA: &str = "aghbiahbpaijignceidepookljebhfak";
        const GMAIL_APP_ID_PWA: &str = "fmgjjmmmlfnkbppncabfkddbjimcfncm";
        const GOOGLE_PHOTOS_APP_ID_PWA: &str = "ncmjhecbjeaamljdfahankockkkdmedg";
        // ARC:
        const GOOGLE_DOCS_APP_ID_ARC: &str = "cgiadblnmjkjbhignimpegeiplgoidhe";
        const GOOGLE_DRIVE_APP_ID_ARC: &str = "ljmhbofhbaapdhebeafbhlcapoiipfbi";
        const GMAIL_APP_ID_ARC: &str = "hhkfkjpmacfncmbapfohfocpjpdnobjg";
        const GOOGLE_PHOTOS_APP_ID_ARC: &str = "fdbkkojdbojonckghlanfaopfakedeca";
        // Domain name:
        const GOOGLE_DOCS_APP_DOMAIN: &str = "docs.google.com";
        const GOOGLE_DRIVE_APP_DOMAIN: &str = "drive.google.com";
        const GMAIL_APP_DOMAIN: &str = "mail.google.com";
        const GOOGLE_PHOTOS_APP_DOMAIN: &str = "photos.google.com";
        // A list of supported apps group events.
        const GOOGLE_DOCS_OPENED_EVENT: &str = "DocsOpened";
        const GOOGLE_DRIVE_OPENED_EVENT: &str = "DriveOpened";
        const GMAIL_OPENED_EVENT: &str = "GmailOpened";
        const GOOGLE_PHOTOS_OPENED_EVENT: &str = "PhotosOpened";
        BTreeMap::from([
            // Docs:
            (GOOGLE_DOCS_APP_ID_PWA, GOOGLE_DOCS_OPENED_EVENT),
            (GOOGLE_DOCS_APP_ID_ARC, GOOGLE_DOCS_OPENED_EVENT),
            (GOOGLE_DOCS_APP_DOMAIN, GOOGLE_DOCS_OPENED_EVENT),
            // Drive:
            (GOOGLE_DRIVE_APP_ID_PWA, GOOGLE_DRIVE_OPENED_EVENT),
            (GOOGLE_DRIVE_APP_ID_ARC, GOOGLE_DRIVE_OPENED_EVENT),
            (GOOGLE_DRIVE_APP_DOMAIN, GOOGLE_DRIVE_OPENED_EVENT),
            // Gmail:
            (GMAIL_APP_ID_PWA, GMAIL_OPENED_EVENT),
            (GMAIL_APP_ID_ARC, GMAIL_OPENED_EVENT),
            (GMAIL_APP_DOMAIN, GMAIL_OPENED_EVENT),
            // Photos:
            (GOOGLE_PHOTOS_APP_ID_PWA, GOOGLE_PHOTOS_OPENED_EVENT),
            (GOOGLE_PHOTOS_APP_ID_ARC, GOOGLE_PHOTOS_OPENED_EVENT),
            (GOOGLE_PHOTOS_APP_DOMAIN, GOOGLE_PHOTOS_OPENED_EVENT),
        ])
    })
}

/// `GetGrowthCampaignsEventNamePrefix()`. Only event names with this prefix
/// are processed by the Feature Engagement framework.
pub fn get_growth_campaigns_event_name_prefix() -> &'static str {
    "ChromeOSAshGrowthCampaigns_"
}

/// `GetEventName(event, id)`.
pub fn get_event_name(event: CampaignEvent, id: &str) -> String {
    match event {
        CampaignEvent::Impression => format!("Campaign{id}_Impression"),
        CampaignEvent::Dismissed => format!("Campaign{id}_Dismissed"),
        // Migrating `CampaignEvent::kAppOpened` to `CampaignEvent::kEvent`
        // would let the event be used for the similar case, as b/342282901 proposes.
        CampaignEvent::AppOpened => format!("AppOpened_AppId_{id}"),
        CampaignEvent::Event => format!("Event_{id}"),
        CampaignEvent::GroupImpression => format!("Group{id}_Impression"),
        CampaignEvent::GroupDismissed => format!("Group{id}_Dismissed"),
    }
}

/// `GetAppGroupId(app_id)`: the app group of an app id, or `""` if none.
pub fn get_app_group_id(app_id: &str) -> &'static str {
    app_group_id_map().get(app_id).copied().unwrap_or("")
}

/// `GetAppGroupId(const GURL& url)`: the app group of the first key that
/// `url` is in the domain of, or `""` if none. The keys are checked in order.
pub fn get_app_group_id_for_url(url: &GURL) -> &'static str {
    app_group_id_map()
        .iter()
        .find(|(domain, _)| url.domain_is(domain.as_bytes()))
        .map(|(_, group)| *group)
        .unwrap_or("")
}

/// `CreateBasicConditionParams()`: the conditions for the Feature Engagement
/// framework. `event_used` and `event_trigger` are required by its config,
/// though they are not used in campaign matching.
pub fn create_basic_condition_params() -> BTreeMap<String, String> {
    let template = |event: &str| {
        format!("name:ChromeOSAshGrowthCampaigns_Event{event};comparator:any;window:1;storage:1")
    };
    BTreeMap::from([
        ("event_used".to_string(), template("Used")),
        ("event_trigger".to_string(), template("Trigger")),
    ])
}

/// `CreateConditionParamForCap(campaign_type, id, event_type, cap)`: the query
/// string to check the impression or dismissal cap.
pub fn create_condition_param_for_cap(
    campaign_type: &str,
    id: i32,
    event_type: &str,
    cap: i32,
) -> String {
    format!(
        "name:ChromeOSAshGrowthCampaigns_{campaign_type}{id}_{event_type};comparator:<{cap};window:3650;storage:3650"
    )
}

/// `GetHistogramMaxCampaignId(campaign_id)`: the exclusive maximum campaign id
/// that the histogram of `campaign_id` covers.
///
/// For large ids the result saturates at `i32::MAX`.
pub fn get_histogram_max_campaign_id(campaign_id: i32) -> i32 {
    (campaign_id / CAMPAIGNS_COUNT_PER_HISTOGRAM)
        .saturating_add(1)
        .saturating_mul(CAMPAIGNS_COUNT_PER_HISTOGRAM)
}

/// `ToString(bool)`: `"true"` or `"false"`.
pub fn to_string_bool(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names() {
        assert_eq!(
            get_event_name(CampaignEvent::Impression, "7"),
            "Campaign7_Impression"
        );
        assert_eq!(
            get_event_name(CampaignEvent::Dismissed, "7"),
            "Campaign7_Dismissed"
        );
        assert_eq!(
            get_event_name(CampaignEvent::AppOpened, "x"),
            "AppOpened_AppId_x"
        );
        assert_eq!(get_event_name(CampaignEvent::Event, "x"), "Event_x");
        assert_eq!(
            get_event_name(CampaignEvent::GroupImpression, "G"),
            "GroupG_Impression"
        );
        assert_eq!(
            get_event_name(CampaignEvent::GroupDismissed, "G"),
            "GroupG_Dismissed"
        );
    }

    #[test]
    fn app_group_ids() {
        assert_eq!(
            get_app_group_id("mpnpojknpmmopombnjdcgaaiekajbnjb"),
            "DocsOpened"
        );
        assert_eq!(
            get_app_group_id("fdbkkojdbojonckghlanfaopfakedeca"),
            "PhotosOpened"
        );
        assert_eq!(get_app_group_id("unknown"), "");
        let url = url_s2::gurl::GURL::default();
        assert_eq!(get_app_group_id_for_url(&url), "");
    }

    #[test]
    fn condition_params() {
        let params = create_basic_condition_params();
        assert_eq!(
            params["event_used"],
            "name:ChromeOSAshGrowthCampaigns_EventUsed;comparator:any;window:1;storage:1"
        );
        assert_eq!(
            params["event_trigger"],
            "name:ChromeOSAshGrowthCampaigns_EventTrigger;comparator:any;window:1;storage:1"
        );
        assert_eq!(
            create_condition_param_for_cap("Impression", 3, "Dismissed", 2),
            "name:ChromeOSAshGrowthCampaigns_Impression3_Dismissed;comparator:<2;window:3650;storage:3650"
        );
    }

    #[test]
    fn histogram_max_campaign_id() {
        assert_eq!(get_histogram_max_campaign_id(0), 500);
        assert_eq!(get_histogram_max_campaign_id(499), 500);
        assert_eq!(get_histogram_max_campaign_id(500), 1000);
        assert_eq!(get_histogram_max_campaign_id(9999), 10000);
        assert_eq!(get_histogram_max_campaign_id(10000), 10500);
        assert_eq!(get_histogram_max_campaign_id(i32::MAX), i32::MAX);
    }

    #[test]
    fn bool_to_string() {
        assert_eq!(to_string_bool(true), "true");
        assert_eq!(to_string_bool(false), "false");
    }
}
