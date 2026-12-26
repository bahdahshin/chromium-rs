// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/public/shared_proto_database_client_list.h`
//! and `.cc`.
//!
//! `ShouldUseSharedDB` reads the feature `kProtoDBSharedMigration`. The C++
//! reads the process-wide `base::FeatureList`, and this port takes the
//! [`FeatureList`] as an argument.
//!
//! The C++ enum has a sentinel value `LAST`, which the C++ arrays use to mark
//! their end. The Rust arrays are slices, so the sentinel is not a variant.
//! `ProtoDbTypeToString` of the sentinel is `NOTREACHED` in C++, and it has no
//! Rust equivalent because there is no such value.

use chromium_base::feature::FeatureList;

pub use crate::leveldb_proto_feature_list::PROTO_DB_SHARED_MIGRATION;

/// `kFeatureEngagementName`.
pub const FEATURE_ENGAGEMENT_NAME: &str = "FeatureEngagement";

/// `ProtoDbType`. The values are used by the stores, so they must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtoDbType {
    TestDatabase0 = 0,
    TestDatabase1 = 1,
    TestDatabase2 = 2,
    FeatureEngagementEvent = 3,
    FeatureEngagementAvailability = 4,
    UsageStatsWebsiteEvent = 5,
    UsageStatsSuspension = 6,
    UsageStatsTokenMapping = 7,
    DomDistillerStore = 8,
    DownloadStore = 9,
    CachedImageMetadataStore = 10,
    FeedContentDatabase = 11,
    FeedJournalDatabase = 12,
    RemoteSuggestionsDatabase = 13,
    RemoteSuggestionsImageDatabase = 14,
    NotificationSchedulerIconStore = 15,
    NotificationSchedulerImpressionStore = 16,
    NotificationSchedulerNotificationStore = 17,
    BudgetDatabase = 18,
    StrikeDatabase = 19,
    HintCacheStore = 20,
    DownloadDb = 21,
    VideoDecodeStatsDb = 22,
    PrintJobDatabase = 23,
    GcmKeyStore = 24,
    SharedDbMetadata = 25,
    FeedStreamDatabase = 26,
    PersistedStateDatabase = 27,
    UpboardingQueryTileStore = 28,
    NearbySharePublicCertificateDatabase = 29,
    VideoTutorialsDatabase = 30,
    FeedKeyValueDatabase = 31,
    CartDatabase = 32,
    CommerceSubscriptionDatabase = 33,
    MerchantTrustSignalDatabase = 34,
    ShareHistoryDatabase = 35,
    ShareRankingDatabase = 36,
    SegmentInfoDatabase = 37,
    SignalDatabase = 38,
    SignalStorageConfigDatabase = 39,
    VideoTutorialsV2Database = 40,
    CouponDatabase = 41,
    PageEntityMetadataStore = 42,
    WebrtcVideoStatsDb = 43,
    PersistentOriginTrials = 44,
    NearbyPresenceLocalPublicCredentialDatabase = 45,
    NearbyPresencePrivateCredentialDatabase = 46,
    NearbyPresenceRemotePublicCredentialDatabase = 47,
    DiscountsDatabase = 48,
    CommerceParcelTrackingDatabase = 49,
    ClientCertificatesDatabase = 50,
    AutofillAiModelCache = 51,
    DiscountInfosDatabase = 52,
    NotificationTelemetryStore = 53,
    RecordReplayStore = 54,
}

/// `kBlocklistedDbForSharedImpl`: the databases that always have their own
/// file.
pub const BLOCKLISTED_DB_FOR_SHARED_IMPL: &[ProtoDbType] = &[
    // DB is not tied to a profile, will always be unique.
    ProtoDbType::GcmKeyStore,
    // DB Used by shared database, will always be unique.
    ProtoDbType::SharedDbMetadata,
];

/// `kObsoleteSharedProtoDbTypeClients`.
pub const OBSOLETE_SHARED_PROTO_DB_TYPE_CLIENTS: &[ProtoDbType] = &[
    ProtoDbType::DomDistillerStore,
    ProtoDbType::FeedContentDatabase,
    ProtoDbType::FeedJournalDatabase,
    ProtoDbType::VideoTutorialsDatabase,
    ProtoDbType::VideoTutorialsV2Database,
    ProtoDbType::NearbyPresenceLocalPublicCredentialDatabase,
    ProtoDbType::NearbyPresencePrivateCredentialDatabase,
    ProtoDbType::NearbyPresenceRemotePublicCredentialDatabase,
    ProtoDbType::RecordReplayStore,
];

/// `SharedProtoDatabaseClientList`.
pub struct SharedProtoDatabaseClientList;

impl SharedProtoDatabaseClientList {
    /// `ShouldUseSharedDB`: whether `db_type` uses the shared database, with the
    /// features of `features`.
    pub fn should_use_shared_db(db_type: ProtoDbType, features: &FeatureList) -> bool {
        if BLOCKLISTED_DB_FOR_SHARED_IMPL.contains(&db_type) {
            return false;
        }
        if !features.is_enabled(&PROTO_DB_SHARED_MIGRATION) {
            return false;
        }
        true
    }

    /// `ProtoDbTypeToString`: the name for UMA metrics and field trials.
    pub fn proto_db_type_to_string(db_type: ProtoDbType) -> &'static str {
        match db_type {
            ProtoDbType::TestDatabase0 => "TestDatabase0",
            ProtoDbType::TestDatabase1 => "TestDatabase1",
            ProtoDbType::TestDatabase2 => "TestDatabase2",
            ProtoDbType::FeatureEngagementEvent => "FeatureEngagementTrackerEventStore",
            ProtoDbType::FeatureEngagementAvailability => {
                "FeatureEngagementTrackerAvailabilityStore"
            }
            ProtoDbType::UsageStatsWebsiteEvent => "UsageStatsWebsiteEvent",
            ProtoDbType::UsageStatsSuspension => "UsageStatsSuspension",
            ProtoDbType::UsageStatsTokenMapping => "UsageStatsTokenMapping",
            ProtoDbType::DomDistillerStore => "DomDistillerStore",
            ProtoDbType::DownloadStore => "DownloadService",
            ProtoDbType::CachedImageMetadataStore => "CachedImageFetcherDatabase",
            ProtoDbType::FeedContentDatabase => "FeedContentDatabase",
            ProtoDbType::FeedJournalDatabase => "FeedJournalDatabase",
            ProtoDbType::RemoteSuggestionsDatabase => "NTPSnippets",
            ProtoDbType::RemoteSuggestionsImageDatabase => "NTPSnippetImages",
            ProtoDbType::NotificationSchedulerIconStore => "NotificationSchedulerIcons",
            ProtoDbType::NotificationSchedulerImpressionStore => "NotificationSchedulerImpressions",
            ProtoDbType::NotificationSchedulerNotificationStore => {
                "NotificationSchedulerNotifications"
            }
            ProtoDbType::BudgetDatabase => "BudgetManager",
            ProtoDbType::StrikeDatabase => "StrikeService",
            ProtoDbType::HintCacheStore => "PreviewsHintCacheStore",
            ProtoDbType::DownloadDb => "DownloadDB",
            ProtoDbType::VideoDecodeStatsDb => "VideoDecodeStatsDB",
            ProtoDbType::PrintJobDatabase => "PrintJobDatabase",
            ProtoDbType::GcmKeyStore => "GCMKeyStore",
            ProtoDbType::SharedDbMetadata => "Metadata",
            ProtoDbType::FeedStreamDatabase => "FeedStreamDatabase",
            ProtoDbType::PersistedStateDatabase => "PersistedStateDatabase",
            ProtoDbType::UpboardingQueryTileStore => "UpboardingQueryTileStore",
            ProtoDbType::NearbySharePublicCertificateDatabase => {
                "NearbySharePublicCertificateDatabase"
            }
            ProtoDbType::VideoTutorialsDatabase => "VideoTutorialsDatabase",
            ProtoDbType::FeedKeyValueDatabase => "FeedKeyValueDatabase",
            ProtoDbType::CartDatabase => "CartDatabase",
            ProtoDbType::CommerceSubscriptionDatabase => "CommerceSubscriptionDatabase",
            ProtoDbType::MerchantTrustSignalDatabase => "MerchantTrustSignalEventDatabase",
            ProtoDbType::ShareHistoryDatabase => "ShareHistoryDatabase",
            ProtoDbType::ShareRankingDatabase => "ShareRankingDatabase",
            ProtoDbType::SegmentInfoDatabase => "SegmentInfoDatabase",
            ProtoDbType::SignalDatabase => "SignalDatabase",
            ProtoDbType::SignalStorageConfigDatabase => "SignalStorageConfigDatabase",
            ProtoDbType::VideoTutorialsV2Database => "VideoTutorialsV2Database",
            ProtoDbType::CouponDatabase => "CouponDatabase",
            ProtoDbType::PageEntityMetadataStore => "PageEntityMetadataDatabase",
            ProtoDbType::WebrtcVideoStatsDb => "WebrtcVideoStatsDB",
            ProtoDbType::PersistentOriginTrials => "PersistentOriginTrials",
            ProtoDbType::NearbyPresenceLocalPublicCredentialDatabase => {
                "NearbyPresenceLocalPublicCredentialDatabase"
            }
            ProtoDbType::NearbyPresencePrivateCredentialDatabase => {
                "NearbyPresencePrivateCredentialDatabase"
            }
            ProtoDbType::NearbyPresenceRemotePublicCredentialDatabase => {
                "NearbyPresenceRemotePublicCredentialDatabase"
            }
            ProtoDbType::DiscountsDatabase => "DiscountsDatabase",
            ProtoDbType::CommerceParcelTrackingDatabase => "CommerceParcelTrackingDatabase",
            ProtoDbType::ClientCertificatesDatabase => "ClientCertificatesDatabase",
            ProtoDbType::AutofillAiModelCache => "AutofillAiModelCache",
            ProtoDbType::DiscountInfosDatabase => "DiscountInfosDatabase",
            ProtoDbType::NotificationTelemetryStore => "NotificationTelemetryStore",
            ProtoDbType::RecordReplayStore => "RecordReplay",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_use_shared_db_follows_the_blocklist_and_the_feature() {
        let mut features = FeatureList::default();
        assert!(SharedProtoDatabaseClientList::should_use_shared_db(
            ProtoDbType::StrikeDatabase,
            &features
        ));
        assert!(!SharedProtoDatabaseClientList::should_use_shared_db(
            ProtoDbType::GcmKeyStore,
            &features
        ));
        assert!(!SharedProtoDatabaseClientList::should_use_shared_db(
            ProtoDbType::SharedDbMetadata,
            &features
        ));
        features.set_enabled(&PROTO_DB_SHARED_MIGRATION, false);
        assert!(!SharedProtoDatabaseClientList::should_use_shared_db(
            ProtoDbType::StrikeDatabase,
            &features
        ));
    }

    #[test]
    fn proto_db_type_to_string_gives_the_cpp_names() {
        assert_eq!(
            SharedProtoDatabaseClientList::proto_db_type_to_string(ProtoDbType::TestDatabase0),
            "TestDatabase0"
        );
        assert_eq!(
            SharedProtoDatabaseClientList::proto_db_type_to_string(
                ProtoDbType::FeatureEngagementEvent
            ),
            "FeatureEngagementTrackerEventStore"
        );
        assert_eq!(
            SharedProtoDatabaseClientList::proto_db_type_to_string(ProtoDbType::RecordReplayStore),
            "RecordReplay"
        );
    }
}
