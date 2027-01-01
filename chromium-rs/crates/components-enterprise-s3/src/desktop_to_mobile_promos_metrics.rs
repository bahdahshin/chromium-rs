// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/desktop_to_mobile_promos/desktop_to_mobile_promos_metrics.{h,cc}`.

use chromium_base::metrics::Histograms;
use components_feature_engagement_s1::promos_types::{BubbleType, PromoType};

/// `DesktopPromoBubbleType`, for the `BubbleView.Created` histogram. The values
/// are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopPromoBubbleType {
    Reminder = 0,
    QRCode = 1,
    ReminderConfirmation = 2,
}

/// `DesktopPromoActionType`, for the `Action` histogram. The values are
/// persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopPromoActionType {
    Accept = 0,
    Cancel = 1,
    Dismiss = 2,
}

/// `PromoTypeToString()`: the name of the promo in the histogram names.
pub fn promo_type_to_string(promo_type: PromoType) -> &'static str {
    match promo_type {
        PromoType::Password => "Password",
        PromoType::EnhancedBrowsing => "EnhancedBrowsing",
        PromoType::Lens => "Lens",
        PromoType::Address => "Address",
        PromoType::Payment => "Payment",
        PromoType::TabGroups => "TabGroups",
        PromoType::PriceTracking => "PriceTracking",
        PromoType::Safety => "Safety",
    }
}

/// `BubbleTypeToString()`: the name of the bubble in the histogram names.
pub fn bubble_type_to_string(bubble_type: BubbleType) -> &'static str {
    match bubble_type {
        BubbleType::QRCode => "QRCode",
        BubbleType::Reminder => "Reminder",
        BubbleType::ReminderConfirmation => "ReminderConfirmation",
    }
}

/// `BubbleTypeToDesktopPromoBubbleType()`.
pub fn bubble_type_to_desktop_promo_bubble_type(bubble_type: BubbleType) -> DesktopPromoBubbleType {
    match bubble_type {
        BubbleType::Reminder => DesktopPromoBubbleType::Reminder,
        BubbleType::QRCode => DesktopPromoBubbleType::QRCode,
        BubbleType::ReminderConfirmation => DesktopPromoBubbleType::ReminderConfirmation,
    }
}

/// `LogDesktopPromoBubbleCreated()`: records
/// `UserEducation.DesktopToIOSPromo.<promo>.BubbleView.Created`.
pub fn log_desktop_promo_bubble_created(
    histograms: &Histograms,
    promo_type: PromoType,
    bubble_type: BubbleType,
) {
    histograms.record(
        &format!(
            "UserEducation.DesktopToIOSPromo.{}.BubbleView.Created",
            promo_type_to_string(promo_type)
        ),
        i64::from(bubble_type_to_desktop_promo_bubble_type(bubble_type) as i32),
    );
}

/// `LogDesktopPromoAction()`: records
/// `UserEducation.DesktopToIOSPromo.<promo>.<bubble>.Action`.
pub fn log_desktop_promo_action(
    histograms: &Histograms,
    promo_type: PromoType,
    bubble_type: BubbleType,
    action: DesktopPromoActionType,
) {
    histograms.record(
        &format!(
            "UserEducation.DesktopToIOSPromo.{}.{}.Action",
            promo_type_to_string(promo_type),
            bubble_type_to_string(bubble_type)
        ),
        i64::from(action as i32),
    );
}
