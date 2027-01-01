// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/growth/metrics.{h,cc}`.
//!
//! The histogram names, the button enum, and the three `Record...` functions.
//! A `Record...` function records the sparse UMA histogram, and, when the
//! feature and the caller allow it, one `Growth_Ui_*` structured metrics event.
//!
//! The generated event classes are in no crate, so the event is the small enum
//! [`GrowthUiEvent`] with the fields that the C++ builders set. The client is
//! the trait [`StructuredMetricsClient`], which the caller supplies in place of
//! `metrics::structured::StructuredMetricsClient::Record`. The feature list is
//! passed in, in place of the global `FeatureList`.
//!
//! `CAMPAIGNS_LOG(DEBUG)` is not ported: it is logging.

use ash_constants_s1::ash_features::is_growth_campaigns_cr_os_events_enabled;
use chromeos_ash_s3::campaigns_utils::get_histogram_max_campaign_id;
use chromeos_ash_s8::uma::uma_histogram_sparse;
use chromium_base::feature::FeatureList;

/// `CampaignButtonId`: which button of the campaign UI was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampaignButtonId {
    /// The primary button.
    Primary = 0,
    /// The secondary button.
    Secondary = 1,
    /// Neither primary nor secondary. A notification can have more than two
    /// buttons, although that is uncommon.
    Others = 2,
    /// Usually the X button.
    Close = 3,
}

impl CampaignButtonId {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Close;
}

/// `GetButtonPressedHistogramName`, such as
/// `Ash.Growth.Ui.ButtonPressed.Button1.Campaigns500`.
pub fn get_button_pressed_histogram_name(campaign_id: i32, button_id: CampaignButtonId) -> String {
    format!(
        "Ash.Growth.Ui.ButtonPressed.Button{}.Campaigns{}",
        button_id as i32,
        get_histogram_max_campaign_id(campaign_id)
    )
}

/// `GetDismissedHistogramName`, such as `Ash.Growth.Ui.Dismissed.Campaigns500`.
pub fn get_dismissed_histogram_name(campaign_id: i32) -> String {
    format!(
        "Ash.Growth.Ui.Dismissed.Campaigns{}",
        get_histogram_max_campaign_id(campaign_id)
    )
}

/// `GetImpressionHistogramName`, such as `Ash.Growth.Ui.Impression.Campaigns500`.
pub fn get_impression_histogram_name(campaign_id: i32) -> String {
    format!(
        "Ash.Growth.Ui.Impression.Campaigns{}",
        get_histogram_max_campaign_id(campaign_id)
    )
}

/// One `Growth_Ui_*` event of the structured metrics, with the fields that the
/// C++ builders set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowthUiEvent {
    /// `Growth_Ui_ButtonPressed`: `SetCampaignId` and `SetButtonId`.
    ButtonPressed {
        campaign_id: i32,
        button_id: CampaignButtonId,
    },
    /// `Growth_Ui_Dismissed`: `SetCampaignId`.
    Dismissed { campaign_id: i32 },
    /// `Growth_Ui_Impression`: `SetCampaignId`.
    Impression { campaign_id: i32 },
}

/// `metrics::structured::StructuredMetricsClient::Record`: the client that gets
/// the events.
pub trait StructuredMetricsClient {
    /// Records `event`.
    fn record(&self, event: GrowthUiEvent);
}

/// `RecordButtonPressed(campaign_id, button_id, should_log_cros_events)`.
pub fn record_button_pressed(
    features: &FeatureList,
    client: &dyn StructuredMetricsClient,
    campaign_id: i32,
    button_id: CampaignButtonId,
    should_log_cros_events: bool,
) {
    let histogram_name = get_button_pressed_histogram_name(campaign_id, button_id);
    uma_histogram_sparse(&histogram_name, campaign_id);
    if is_growth_campaigns_cr_os_events_enabled(features) && should_log_cros_events {
        client.record(GrowthUiEvent::ButtonPressed {
            campaign_id,
            button_id,
        });
    }
}

/// `RecordDismissed(campaign_id, should_log_cros_events)`.
pub fn record_dismissed(
    features: &FeatureList,
    client: &dyn StructuredMetricsClient,
    campaign_id: i32,
    should_log_cros_events: bool,
) {
    let histogram_name = get_dismissed_histogram_name(campaign_id);
    uma_histogram_sparse(&histogram_name, campaign_id);
    if is_growth_campaigns_cr_os_events_enabled(features) && should_log_cros_events {
        client.record(GrowthUiEvent::Dismissed { campaign_id });
    }
}

/// `RecordImpression(campaign_id, should_log_cros_events)`.
pub fn record_impression(
    features: &FeatureList,
    client: &dyn StructuredMetricsClient,
    campaign_id: i32,
    should_log_cros_events: bool,
) {
    let histogram_name = get_impression_histogram_name(campaign_id);
    uma_histogram_sparse(&histogram_name, campaign_id);
    if is_growth_campaigns_cr_os_events_enabled(features) && should_log_cros_events {
        client.record(GrowthUiEvent::Impression { campaign_id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_values_match_the_cpp_enum() {
        assert_eq!(CampaignButtonId::Primary as i32, 0);
        assert_eq!(CampaignButtonId::Secondary as i32, 1);
        assert_eq!(CampaignButtonId::Others as i32, 2);
        assert_eq!(CampaignButtonId::Close as i32, 3);
        assert_eq!(CampaignButtonId::MAX_VALUE, CampaignButtonId::Close);
    }

    use std::cell::RefCell;

    /// Keeps the events that it gets.
    #[derive(Default)]
    struct RecordingClient {
        events: RefCell<Vec<GrowthUiEvent>>,
    }

    impl StructuredMetricsClient for RecordingClient {
        fn record(&self, event: GrowthUiEvent) {
            self.events.borrow_mut().push(event);
        }
    }

    #[test]
    fn record_functions_log_events_only_when_allowed() {
        let features = FeatureList::default();
        let client = RecordingClient::default();
        record_button_pressed(&features, &client, 7, CampaignButtonId::Close, true);
        record_dismissed(&features, &client, 7, false);
        record_impression(&features, &client, 7, true);
        assert_eq!(
            *client.events.borrow(),
            vec![
                GrowthUiEvent::ButtonPressed {
                    campaign_id: 7,
                    button_id: CampaignButtonId::Close,
                },
                GrowthUiEvent::Impression { campaign_id: 7 },
            ]
        );
    }

    #[test]
    fn histogram_names() {
        // Campaign ids start at 0, and 500 campaigns share one histogram.
        assert_eq!(
            get_button_pressed_histogram_name(0, CampaignButtonId::Secondary),
            "Ash.Growth.Ui.ButtonPressed.Button1.Campaigns500"
        );
        assert_eq!(
            get_dismissed_histogram_name(0),
            "Ash.Growth.Ui.Dismissed.Campaigns500"
        );
        assert_eq!(
            get_impression_histogram_name(0),
            "Ash.Growth.Ui.Impression.Campaigns500"
        );
        // Campaign 500 is the first one of the next histogram.
        assert_eq!(
            get_impression_histogram_name(500),
            "Ash.Growth.Ui.Impression.Campaigns1000"
        );
    }
}
