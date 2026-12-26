// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/subscriptions/commerce_subscription.h` and
//! `commerce_subscription.cc`.
//!
//! The strings of the subscriptions are `String`s. The conversion functions
//! take bytes, as C++ `std::string_view` does, and compare them exactly.

/// `SubscriptionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubscriptionType {
    /// Unspecified type.
    #[default]
    TypeUnspecified = 0,
    /// Subscription for price tracking.
    PriceTrack = 1,
}

/// `IdentifierType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IdentifierType {
    /// Unspecified identifier type.
    #[default]
    IdentifierTypeUnspecified = 0,
    /// Offer id identifier, used in chrome-managed price tracking.
    OfferId = 1,
    /// Product cluster id identifier, used in user-managed price tracking.
    ProductClusterId = 2,
}

/// `ManagementType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManagementType {
    /// Unspecified management type.
    #[default]
    TypeUnspecified = 0,
    /// Automatic chrome-managed subscription.
    ChromeManaged = 1,
    /// Explicit user-managed subscription.
    UserManaged = 2,
}

/// `UserSeenOffer`: the offer that the user saw when subscribing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserSeenOffer {
    /// Associated offer id.
    pub offer_id: String,
    /// The price upon subscribing.
    pub user_seen_price: i64,
    /// Country code of the offer.
    pub country_code: String,
    /// Locale of the offer.
    pub locale: String,
}

impl UserSeenOffer {
    /// `UserSeenOffer(offer_id, user_seen_price, country_code, locale)`.
    pub fn new(
        offer_id: String,
        user_seen_price: i64,
        country_code: String,
        locale: String,
    ) -> Self {
        Self {
            offer_id,
            user_seen_price,
            country_code,
            locale,
        }
    }
}

/// `kUnknownSubscriptionTimestamp`.
pub const UNKNOWN_SUBSCRIPTION_TIMESTAMP: i64 = 0;
/// `kInvalidSubscriptionId`.
pub const INVALID_SUBSCRIPTION_ID: u64 = 0;

/// `CommerceSubscription`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommerceSubscription {
    pub subscription_type: SubscriptionType,
    pub id_type: IdentifierType,
    pub id: String,
    pub management_type: ManagementType,
    /// The timestamp when the subscription is created on the server side. Upon
    /// successful creation on the server side, the valid timestamp will be passed
    /// back to client side and then stored locally.
    pub timestamp: i64,
    pub user_seen_offer: Option<UserSeenOffer>,
}

impl CommerceSubscription {
    /// `CommerceSubscription(type, id_type, id, management_type, timestamp,
    /// user_seen_offer)`. The timestamp is `UNKNOWN_SUBSCRIPTION_TIMESTAMP` when
    /// the caller does not have one.
    pub fn new(
        subscription_type: SubscriptionType,
        id_type: IdentifierType,
        id: String,
        management_type: ManagementType,
        timestamp: i64,
        user_seen_offer: Option<UserSeenOffer>,
    ) -> Self {
        Self {
            subscription_type,
            id_type,
            id,
            management_type,
            timestamp,
            user_seen_offer,
        }
    }
}

/// `SubscriptionTypeToString`.
pub fn subscription_type_to_string(subscription_type: SubscriptionType) -> &'static str {
    if SubscriptionType::PriceTrack == subscription_type {
        "PRICE_TRACK"
    } else {
        "TYPE_UNSPECIFIED"
    }
}

/// `StringToSubscriptionType`.
pub fn string_to_subscription_type(s: &[u8]) -> SubscriptionType {
    if s == b"PRICE_TRACK" {
        return SubscriptionType::PriceTrack;
    }
    SubscriptionType::TypeUnspecified
}

/// `SubscriptionIdTypeToString`.
pub fn subscription_id_type_to_string(id_type: IdentifierType) -> &'static str {
    match id_type {
        IdentifierType::OfferId => "OFFER_ID",
        IdentifierType::ProductClusterId => "PRODUCT_CLUSTER_ID",
        IdentifierType::IdentifierTypeUnspecified => "IDENTIFIER_TYPE_UNSPECIFIED",
    }
}

/// `StringToSubscriptionIdType`.
pub fn string_to_subscription_id_type(s: &[u8]) -> IdentifierType {
    if s == b"OFFER_ID" {
        return IdentifierType::OfferId;
    }
    if s == b"PRODUCT_CLUSTER_ID" {
        return IdentifierType::ProductClusterId;
    }
    IdentifierType::IdentifierTypeUnspecified
}

/// `SubscriptionManagementTypeToString`.
pub fn subscription_management_type_to_string(management_type: ManagementType) -> &'static str {
    match management_type {
        ManagementType::ChromeManaged => "CHROME_MANAGED",
        ManagementType::UserManaged => "USER_MANAGED",
        ManagementType::TypeUnspecified => "TYPE_UNSPECIFIED",
    }
}

/// `StringToSubscriptionManagementType`.
pub fn string_to_subscription_management_type(s: &[u8]) -> ManagementType {
    if s == b"CHROME_MANAGED" {
        return ManagementType::ChromeManaged;
    }
    if s == b"USER_MANAGED" {
        return ManagementType::UserManaged;
    }
    ManagementType::TypeUnspecified
}

/// `GetStorageKeyForSubscription`: `type_id_id`, joined with underscores.
pub fn get_storage_key_for_subscription(subscription: &CommerceSubscription) -> String {
    format!(
        "{}_{}_{}",
        subscription_type_to_string(subscription.subscription_type),
        subscription_id_type_to_string(subscription.id_type),
        subscription.id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for subscription_type in [
            SubscriptionType::TypeUnspecified,
            SubscriptionType::PriceTrack,
        ] {
            let name = subscription_type_to_string(subscription_type);
            assert_eq!(
                string_to_subscription_type(name.as_bytes()),
                subscription_type
            );
        }
        for id_type in [
            IdentifierType::IdentifierTypeUnspecified,
            IdentifierType::OfferId,
            IdentifierType::ProductClusterId,
        ] {
            let name = subscription_id_type_to_string(id_type);
            assert_eq!(string_to_subscription_id_type(name.as_bytes()), id_type);
        }
        for management_type in [
            ManagementType::TypeUnspecified,
            ManagementType::ChromeManaged,
            ManagementType::UserManaged,
        ] {
            let name = subscription_management_type_to_string(management_type);
            assert_eq!(
                string_to_subscription_management_type(name.as_bytes()),
                management_type
            );
        }
    }

    #[test]
    fn unknown_names_are_unspecified() {
        assert_eq!(
            string_to_subscription_type(b"price_track"),
            SubscriptionType::TypeUnspecified
        );
        assert_eq!(
            string_to_subscription_type(b"\xff"),
            SubscriptionType::TypeUnspecified
        );
        assert_eq!(
            string_to_subscription_id_type(b""),
            IdentifierType::IdentifierTypeUnspecified
        );
        assert_eq!(
            string_to_subscription_management_type(b"X"),
            ManagementType::TypeUnspecified
        );
    }

    #[test]
    fn storage_key_joins_the_parts() {
        let subscription = CommerceSubscription::new(
            SubscriptionType::PriceTrack,
            IdentifierType::OfferId,
            "123".to_owned(),
            ManagementType::ChromeManaged,
            UNKNOWN_SUBSCRIPTION_TIMESTAMP,
            None,
        );
        assert_eq!(
            get_storage_key_for_subscription(&subscription),
            "PRICE_TRACK_OFFER_ID_123"
        );
    }

    #[test]
    fn constants_have_the_cpp_values() {
        assert_eq!(UNKNOWN_SUBSCRIPTION_TIMESTAMP, 0);
        assert_eq!(INVALID_SUBSCRIPTION_ID, 0);
        assert_eq!(UserSeenOffer::default().user_seen_price, 0);
    }
}
