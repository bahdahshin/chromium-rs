// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/pref_names.h`. The Android names are
//! here as well, and they are used only on Android.

pub const COMMERCE_DAILY_METRICS_LAST_UPDATE_TIME: &str = "commerce_daily_metrics_last_update_time";
pub const PRICE_EMAIL_NOTIFICATIONS_ENABLED: &str = "price_tracking.email_notifications_enabled";
pub const PRICE_TRACKING_HOME_MODULE_ENABLED: &str = "home.module.price_tracking.enabled";
pub const PRODUCT_SPECIFICATIONS_ACCEPTED_DISCLOSURE_VERSION: &str =
    "product_specifications.accepted_disclosure_version";
pub const PRODUCT_SPECIFICATIONS_ENTRY_POINT_LAST_DISMISSED_TIME: &str =
    "product_specifications_entry_point_last_dismissed_time";
pub const PRODUCT_SPECIFICATIONS_ENTRY_POINT_SHOW_INTERVAL_IN_DAYS: &str =
    "product_specifications_entry_point_show_interval_in_days";
pub const SHOPPING_LIST_BOOKMARK_LAST_UPDATE_TIME: &str = "shopping_list_bookmark_last_update_time";
pub const SHOPPING_LIST_ENABLED_PREF_NAME: &str = "shopping_list_enabled";

pub const COMMERCE_SUBSCRIPTIONS_CHROME_MANAGED_TIMESTAMP: &str =
    "commerce_subscriptions.chrome_managed_timestamp";
pub const PRICE_TRACKING_ANNOTATIONS_ENABLED_METRICS_TIMESTAMP: &str =
    "price_tracking.annotations_enabled_metrics_timestamp";
pub const PRICE_TRACKING_CHROME_MANAGED_NOTIFICATIONS_TIMESTAMPS: &str =
    "price_tracking.chrome_managed_notifications_timestamps";
pub const PRICE_TRACKING_PRICE_WELCOME_MESSAGE_CARD_ENABLED: &str =
    "price_tracking.price_welcome_message_card_enabled";
pub const PRICE_TRACKING_PRICE_WELCOME_MESSAGE_CARD_SHOW_COUNT: &str =
    "price_tracking.price_welcome_message_card_show_count";
pub const PRICE_TRACKING_TAB_IDS_WITH_PRICE_DROP: &str = "price_tracking.tab_ids_with_price_drop";
pub const PRICE_TRACKING_TRACK_PRICES_ON_TABS: &str = "price_tracking.track_prices_on_tabs";
pub const PRICE_TRACKING_USER_MANAGED_NOTIFICATIONS_TIMESTAMPS: &str =
    "price_tracking.user_managed_notifications_timestamps";
