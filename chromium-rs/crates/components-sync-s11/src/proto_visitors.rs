// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/protocol/proto_visitors.h`.
//!
//! `VisitProtoFields(visitor, proto)` calls the visitor for each field of a sync
//! message, in the order of the C++ code, and does nothing else. Only fields that
//! are present are visited, except for repeated fields and `google.protobuf.Timestamp`
//! fields, which are always visited.
//!
//! The C++ macros are the methods of [`ProtoFieldVisitor`]:
//! `VISIT` is `visit`, `VISIT_BYTES` is `visit_bytes`, `VISIT_ENUM` is `visit_enum`,
//! `VISIT_SECRET` is `visit_secret`, and `VISIT_REP` and `VISIT_REP_BYTES` are
//! `visit` and `visit_bytes` on the repeated field.

use chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics;
use chromium_proto::components::sync::protocol::agile_encryption_keys::{
    AgileSymmetricKey, AgileSymmetricKeySet, AgileSymmetricKeySet_Key,
    AgileSymmetricKey_Aes256GcmKey, AgileSymmetricKey_Chacha20Poly1305Key,
};
use chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics;
use chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics;
use chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics;
use chromium_proto::components::sync::protocol::app_specifics::{
    AppNotificationSettings, AppSpecifics, LinkedAppIconInfo,
};
use chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics;
use chromium_proto::components::sync::protocol::attachment::Attachment;
use chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::{
    AutofillEntitySuppressionSpecifics, AutofillEntitySuppressionSpecifics_Confirmation,
    AutofillEntitySuppressionSpecifics_Suppression, EntitySuppressionKey,
    EntitySuppressionKey_Attribute,
};
use chromium_proto::components::sync::protocol::autofill_specifics::{
    AutofillProfileSpecifics, AutofillSpecifics, AutofillWalletSpecifics, BankAccountDetails,
    BnplCreationOption, BnplIssuerDetails, CardBenefit, CardBenefit_CategoryBenefit,
    CardBenefit_FlatRateBenefit, CardBenefit_MerchantBenefit, CardIssuer, CloudTokenData,
    DeviceDetails, EligiblePriceRange, EwalletCreationOption, EwalletDetails, PaymentInstrument,
    PaymentInstrumentCreationOption, PaymentsCustomerData, PixCreationOption,
    WalletCreditCardCloudTokenData, WalletMaskedCreditCard, WalletMaskedIban,
    WalletMetadataSpecifics, WalletPostalAddress,
};
use chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics;
use chromium_proto::components::sync::protocol::autofill_valuable_specifics::{
    Any, AutofillValuableSpecifics, DriverLicense, EventTicket, FlightReservation,
    KnownTravelerNumber, LoyaltyCard, NaiveDate, NationalIdCard, Offer, Order, Passport,
    RedressNumber, Shipment, TransitPass, VehicleRegistration,
};
use chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics;
use chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::{
    AutofillWalletUsageSpecifics, AutofillWalletUsageSpecifics_VirtualCardUsageData,
};
use chromium_proto::components::sync::protocol::bookmark_specifics::{BookmarkSpecifics, MetaInfo};
use chromium_proto::components::sync::protocol::client_commands::{
    ClientCommand, CustomNudgeDelay,
};
use chromium_proto::components::sync::protocol::client_debug_info::{
    DebugEventInfo, DebugInfo, SyncCycleCompletedEventInfo, TypeHint,
};
use chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics;
use chromium_proto::components::sync::protocol::contact_info_specifics::{
    ContactInfoSpecifics, ContactInfoSpecifics_Observation, ContactInfoSpecifics_StringToken,
    ContactInfoSpecifics_TokenMetadata,
};
use chromium_proto::components::sync::protocol::contextual_task_specifics::{
    ContextualTask, ContextualTaskSpecifics, UrlResource,
};
use chromium_proto::components::sync::protocol::cookie_specifics::{
    CookieSpecifics, CookieSpecifics_SerializedCookiePartitionKey,
};
use chromium_proto::components::sync::protocol::data_type_progress_marker::{
    DataTypeContext, DataTypeProgressMarker, GarbageCollectionDirective,
    GarbageCollectionDirective_CollaborationGarbageCollection, GetUpdateTriggers,
};
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};
use chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin;
use chromium_proto::components::sync::protocol::device_info_specifics::{
    BrowserActuatorSpecificFields, ChromeVersionInfo, DeviceInfoSpecifics, FeatureSpecificFields,
    GooglePlayServicesVersionInfo, InvalidationSpecificFields, PersonalContextSpecificFields,
    PhoneAsASecurityKeySpecificFields, SharingSpecificFields,
};
use chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics;
use chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics;
use chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::{
    EncryptedTabContextItemSpecifics, TabContextItemContent,
};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::entity_metadata::{
    EntityMetadata, EntityMetadata_AttachmentMetadata,
    EntityMetadata_AttachmentMetadata_PendingUpload, EntityMetadata_CollaborationMetadata,
    EntityMetadata_CollaborationMetadata_Attribution,
};
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics;
use chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics;
use chromium_proto::components::sync::protocol::gaia_password_reuse::{
    GaiaPasswordReuse, GaiaPasswordReuse_PasswordReuseDetected,
    GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus,
    GaiaPasswordReuse_PasswordReuseDialogInteraction, GaiaPasswordReuse_PasswordReuseLookup,
};
use chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics;
use chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo;
use chromium_proto::components::sync::protocol::history_delete_directive_specifics::{
    GlobalIdDirective, HistoryDeleteDirectiveSpecifics, TimeRangeDirective, UrlDirective,
};
use chromium_proto::components::sync::protocol::history_specifics::{
    HistorySpecifics, HistorySpecifics_Category, HistorySpecifics_PageTransition,
    HistorySpecifics_RedirectEntry,
};
use chromium_proto::components::sync::protocol::journey_specifics::{
    JourneySpecifics, JourneySpecifics_Collection, JourneySpecifics_CollectionItem,
    JourneySpecifics_ContinuationQuery, JourneySpecifics_HistoryEntry,
};
use chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics;
use chromium_proto::components::sync::protocol::nigori_local_data::{
    CrossUserSharingKeys, CryptographerData, CustomPassphraseKeyDerivationParams, NigoriLocalData,
    NigoriModel,
};
use chromium_proto::components::sync::protocol::nigori_specifics::{
    CrossUserSharingPrivateKey, CrossUserSharingPublicKey, NigoriKey, NigoriSpecifics,
    NigoriSpecifics_TrustedVaultDebugInfo, TrustedVaultAutoUpgradeExperimentGroup,
};
use chromium_proto::components::sync::protocol::note_entity::NoteEntity;
use chromium_proto::components::sync::protocol::notebook_specifics::{Notebook, NotebookSpecifics};
use chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics;
use chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics;
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
    IncomingPasswordSharingInvitationSpecifics, OutgoingPasswordSharingInvitationSpecifics,
    PasswordSharingInvitationData, PasswordSharingInvitationData_PasswordGroupData,
    PasswordSharingInvitationData_PasswordGroupElementData, UserDisplayInfo, UserInfo,
};
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordIssues, PasswordIssues_PasswordIssue, PasswordSpecifics, PasswordSpecificsData,
    PasswordSpecificsData_Notes, PasswordSpecificsData_Notes_Note, PasswordSpecificsMetadata,
};
use chromium_proto::components::sync::protocol::persisted_entity_data::PersistedEntityData;
use chromium_proto::components::sync::protocol::power_bookmark_specifics::{
    PowerBookmarkSpecifics, PowerEntity,
};
use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
use chromium_proto::components::sync::protocol::printer_specifics::{
    PrinterPPDReference, PrinterSpecifics,
};
use chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics;
use chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics;
use chromium_proto::components::sync::protocol::product_comparison_specifics::{
    ComparisonData, ProductComparison, ProductComparisonItem, ProductComparisonSpecifics,
};
use chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics;
use chromium_proto::components::sync::protocol::saved_tab_group_specifics::{
    SavedTabGroup, SavedTabGroupSpecifics, SavedTabGroupTab,
};
use chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics;
use chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics;
use chromium_proto::components::sync::protocol::send_tab_to_self_specifics::{
    FormField, FormFieldInfo, PageContext, ScrollPosition, SendTabToSelfSpecifics, TextFragmentData,
};
use chromium_proto::components::sync::protocol::session_specifics::{
    SessionHeader, SessionSpecifics, SessionTab, SessionTabScreenshot, SessionWindow,
};
use chromium_proto::components::sync::protocol::shared_comment_specifics::{
    CommentData, CommentData_Attribution, CommentData_Attribution_CommentTarget,
    CommentData_Attribution_CommentTarget_FragmentLink, CommentData_Attribution_InReplyTo,
    CommentData_OrderKey, SharedCommentSpecifics, SharedUrlContext,
    SharedUrlContext_UrlRepresentation,
};
use chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::{
    SharedTabDetails, SharedTabGroupAccountDataSpecifics, SharedTabGroupDetails,
};
use chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::{
    SharedTab, SharedTabGroup, SharedTabGroupDataSpecifics,
};
use chromium_proto::components::sync::protocol::sharing_message_specifics::{
    SharingMessageSpecifics, SharingMessageSpecifics_ChannelConfiguration,
    SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration,
    SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration,
};
use chromium_proto::components::sync::protocol::skill_specifics::{SimpleSkill, SkillSpecifics};
use chromium_proto::components::sync::protocol::sync::{
    ChromiumExtensionsActivity, ClientConfigParams, ClientStatus, ClientToServerMessage,
    ClientToServerResponse, ClientToServerResponse_Error, CommitMessage, CommitResponse,
    CommitResponse_EntryResponse, GetUpdatesMessage, GetUpdatesResponse,
};
use chromium_proto::components::sync::protocol::sync_entity::{
    SyncEntity, SyncEntity_CollaborationMetadata, SyncEntity_CollaborationMetadata_Attribution,
    SyncEntity_CollaborationMetadata_PerFieldAttribution,
};
use chromium_proto::components::sync::protocol::sync_invalidations_payload::{
    SyncInvalidationsPayload, SyncInvalidationsPayload_DataTypeInvalidation,
};
use chromium_proto::components::sync::protocol::tab_context_container_access_token::{
    TabContextContainerAccessToken, TabContextContainerAccessToken_Payload,
};
use chromium_proto::components::sync::protocol::tab_group_attribution_metadata::{
    AttributionMetadata, AttributionMetadata_Attribution,
    AttributionMetadata_Attribution_AttributionDeviceInfo,
};
use chromium_proto::components::sync::protocol::tab_navigation::{
    NavigationRedirect, ReplacedNavigation, TabNavigation,
};
use chromium_proto::components::sync::protocol::theme_android_specifics::{
    ChromeColorInfo, ThemeAndroidSpecifics,
};
use chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics;
use chromium_proto::components::sync::protocol::theme_specifics::{
    ThemeSpecifics, ThemeSpecifics_AutogeneratedColorTheme, ThemeSpecifics_Empty,
};
use chromium_proto::components::sync::protocol::theme_types::{
    NtpCustomBackground, UserColorTheme,
};
use chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics;
use chromium_proto::components::sync::protocol::unencrypted_sharing_message::{
    DesktopToMobilePromoMessage, PushNotificationMessage, PushNotificationMessage_Image,
    SendTabToSelfPush, SendTabToSelfPush_Image, UnencryptedSharingMessage,
};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use chromium_proto::components::sync::protocol::user_consent_specifics::{
    UserConsentSpecifics, UserConsentSpecifics_SessionId,
};
use chromium_proto::components::sync::protocol::user_consent_types::{
    UserConsentTypes_AccountPasswordsConsent, UserConsentTypes_ArcBackupAndRestoreConsent,
    UserConsentTypes_ArcGoogleLocationServiceConsent,
    UserConsentTypes_ArcPlayTermsOfServiceConsent,
    UserConsentTypes_AssistantActivityControlConsent, UserConsentTypes_RecorderSpeakerLabelConsent,
    UserConsentTypes_SyncConsent, UserConsentTypes_UnifiedConsent,
    UserConsentTypes_WalletPrivatePassConsent,
};
use chromium_proto::components::sync::protocol::user_event_specifics::{
    UserEventSpecifics, UserEventSpecifics_FlocIdComputed, UserEventSpecifics_GaiaPasswordCaptured,
    UserEventSpecifics_Test,
};
use chromium_proto::components::sync::protocol::web_app_specifics::{
    WebAppIconInfo, WebAppSpecifics,
};
use chromium_proto::components::sync::protocol::webauthn_credential_specifics::{
    WebauthnCredentialSpecifics, WebauthnCredentialSpecifics_Encrypted,
    WebauthnCredentialSpecifics_Encrypted_CmtgKey,
};
use chromium_proto::components::sync::protocol::wifi_configuration_specifics::{
    WifiConfigurationSpecifics, WifiConfigurationSpecifics_ProxyConfiguration,
    WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration,
};
use chromium_proto::components::sync::protocol::workspace_desk_specifics::{
    WorkspaceDeskSpecifics, WorkspaceDeskSpecifics_App, WorkspaceDeskSpecifics_AppOneOf,
    WorkspaceDeskSpecifics_ArcApp, WorkspaceDeskSpecifics_ArcApp_WindowSize,
    WorkspaceDeskSpecifics_BrowserAppWindow, WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab,
    WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup, WorkspaceDeskSpecifics_ChromeApp,
    WorkspaceDeskSpecifics_Desk, WorkspaceDeskSpecifics_ProgressiveWebApp,
    WorkspaceDeskSpecifics_WindowBound,
};
use chromium_proto::google::protobuf::timestamp::Timestamp;
use components_sync_base_2::data_type::get_num_data_types;

/// `VisitProtoFields` visitor: receives the name and value of each field.
///
/// `proto` is the message that has the field. The field name is the name in the
/// `.proto` file, as in C++ (`#field`).
pub trait ProtoFieldVisitor {
    /// `Visit`: a field of any type, including repeated fields and messages.
    fn visit<P: ?Sized, T: ?Sized>(&mut self, proto: &P, field_name: &'static str, value: &T);
    /// `VisitBytes`: a `bytes` field, or a repeated `bytes` field.
    fn visit_bytes<P: ?Sized, T: ?Sized>(&mut self, proto: &P, field_name: &'static str, value: &T);
    /// `VisitEnum`: an enum field.
    fn visit_enum<P: ?Sized, T: ?Sized>(&mut self, proto: &P, field_name: &'static str, value: &T);
    /// `VisitSecret`: a field whose contents must not be reported.
    fn visit_secret<P: ?Sized, T: ?Sized>(
        &mut self,
        proto: &P,
        field_name: &'static str,
        value: &T,
    );
}

/// A sync message whose fields are visited by `VisitProtoFields`.
pub trait VisitProtoFields {
    /// Calls `visitor` for each field of the message.
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V);
}

/// `syncer::VisitProtoFields(visitor, proto)`.
pub fn visit_proto_fields<P: VisitProtoFields + ?Sized, V: ProtoFieldVisitor + ?Sized>(
    visitor: &mut V,
    proto: &P,
) {
    proto.visit_fields(visitor);
}

impl VisitProtoFields for AgileSymmetricKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_legacy_nigori() {
            visitor.visit(self, "legacy_nigori", self.legacy_nigori());
        }
        if self.has_aes_256_gcm() {
            visitor.visit(self, "aes_256_gcm", self.aes_256_gcm());
        }
        if self.has_chacha20_poly1305() {
            visitor.visit(self, "chacha20_poly1305", self.chacha20_poly1305());
        }
    }
}

impl VisitProtoFields for AgileSymmetricKey_Aes256GcmKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key() {
            visitor.visit_secret(self, "key", self.key());
        }
    }
}

impl VisitProtoFields for AgileSymmetricKey_Chacha20Poly1305Key {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key() {
            visitor.visit_secret(self, "key", self.key());
        }
    }
}

impl VisitProtoFields for AgileSymmetricKeySet {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_primary_key_id() {
            visitor.visit(self, "primary_key_id", &self.primary_key_id());
        }
        visitor.visit(self, "key", &self.key);
    }
}

impl VisitProtoFields for AgileSymmetricKeySet_Key {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key_data() {
            visitor.visit(self, "key_data", self.key_data());
        }
        if self.has_key_id() {
            visitor.visit(self, "key_id", &self.key_id());
        }
    }
}

impl VisitProtoFields for AppListSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_item_id() {
            visitor.visit(self, "item_id", self.item_id());
        }
        if self.has_item_type() {
            visitor.visit_enum(self, "item_type", &self.item_type());
        }
        if self.has_item_name() {
            visitor.visit(self, "item_name", self.item_name());
        }
        if self.has_parent_id() {
            visitor.visit(self, "parent_id", self.parent_id());
        }
        if self.has_item_ordinal() {
            visitor.visit(self, "item_ordinal", self.item_ordinal());
        }
        if self.has_item_pin_ordinal() {
            visitor.visit(self, "item_pin_ordinal", self.item_pin_ordinal());
        }
        if self.has_promise_package_id() {
            visitor.visit(self, "promise_package_id", self.promise_package_id());
        }
    }
}

impl VisitProtoFields for AppNotificationSettings {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_initial_setup_done() {
            visitor.visit(self, "initial_setup_done", &self.initial_setup_done());
        }
        if self.has_disabled() {
            visitor.visit(self, "disabled", &self.disabled());
        }
        if self.has_oauth_client_id() {
            visitor.visit(self, "oauth_client_id", self.oauth_client_id());
        }
    }
}

impl VisitProtoFields for AppSettingSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_extension_setting() {
            visitor.visit(self, "extension_setting", self.extension_setting());
        }
    }
}

impl VisitProtoFields for AppSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_extension() {
            visitor.visit(self, "extension", self.extension());
        }
        if self.has_notification_settings() {
            visitor.visit(self, "notification_settings", self.notification_settings());
        }
        if self.has_app_launch_ordinal() {
            visitor.visit(self, "app_launch_ordinal", self.app_launch_ordinal());
        }
        if self.has_page_ordinal() {
            visitor.visit(self, "page_ordinal", self.page_ordinal());
        }
        if self.has_launch_type() {
            visitor.visit_enum(self, "launch_type", &self.launch_type());
        }
        visitor.visit(self, "linked_app_icons", &self.linked_app_icons);
        if self.has_bookmark_app_url() {
            visitor.visit(self, "bookmark_app_url", self.bookmark_app_url());
        }
        if self.has_bookmark_app_description() {
            visitor.visit(
                self,
                "bookmark_app_description",
                self.bookmark_app_description(),
            );
        }
        if self.has_bookmark_app_icon_color() {
            visitor.visit(
                self,
                "bookmark_app_icon_color",
                self.bookmark_app_icon_color(),
            );
        }
        if self.has_bookmark_app_scope() {
            visitor.visit(self, "bookmark_app_scope", self.bookmark_app_scope());
        }
        if self.has_bookmark_app_theme_color() {
            visitor.visit(
                self,
                "bookmark_app_theme_color",
                &self.bookmark_app_theme_color(),
            );
        }
    }
}

impl VisitProtoFields for ArcPackageSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_package_name() {
            visitor.visit(self, "package_name", self.package_name());
        }
        if self.has_package_version() {
            visitor.visit(self, "package_version", &self.package_version());
        }
        if self.has_last_backup_android_id() {
            visitor.visit(
                self,
                "last_backup_android_id",
                &self.last_backup_android_id(),
            );
        }
        if self.has_last_backup_time() {
            visitor.visit(self, "last_backup_time", &self.last_backup_time());
        }
    }
}

impl VisitProtoFields for AutofillProfileSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_deprecated_origin() {
            visitor.visit(self, "deprecated_origin", self.deprecated_origin());
        }
        if self.has_use_count() {
            visitor.visit(self, "use_count", &self.use_count());
        }
        if self.has_use_date() {
            visitor.visit(self, "use_date", &self.use_date());
        }
        if self.has_profile_label() {
            visitor.visit(self, "profile_label", self.profile_label());
        }
        visitor.visit(self, "name_first", &self.name_first);
        visitor.visit(self, "name_middle", &self.name_middle);
        visitor.visit(self, "name_last_first", &self.name_last_first);
        visitor.visit(self, "name_last_conjunction", &self.name_last_conjunction);
        visitor.visit(self, "name_last_second", &self.name_last_second);
        visitor.visit(self, "name_last", &self.name_last);
        visitor.visit(self, "name_full", &self.name_full);
        visitor.visit(self, "name_first_status", &self.name_first_status);
        visitor.visit(self, "name_middle_status", &self.name_middle_status);
        visitor.visit(self, "name_last_first_status", &self.name_last_first_status);
        visitor.visit(
            self,
            "name_last_conjunction_status",
            &self.name_last_conjunction_status,
        );
        visitor.visit(
            self,
            "name_last_second_status",
            &self.name_last_second_status,
        );
        visitor.visit(self, "name_last_status", &self.name_last_status);
        visitor.visit(self, "name_full_status", &self.name_full_status);
        if self.has_alternative_full_name() {
            visitor.visit(self, "alternative_full_name", self.alternative_full_name());
        }
        if self.has_alternative_given_name() {
            visitor.visit(
                self,
                "alternative_given_name",
                self.alternative_given_name(),
            );
        }
        if self.has_alternative_family_name() {
            visitor.visit(
                self,
                "alternative_family_name",
                self.alternative_family_name(),
            );
        }
        if self.has_alternative_full_name_status() {
            visitor.visit_enum(
                self,
                "alternative_full_name_status",
                &self.alternative_full_name_status(),
            );
        }
        if self.has_alternative_given_name_status() {
            visitor.visit_enum(
                self,
                "alternative_given_name_status",
                &self.alternative_given_name_status(),
            );
        }
        if self.has_alternative_family_name_status() {
            visitor.visit_enum(
                self,
                "alternative_family_name_status",
                &self.alternative_family_name_status(),
            );
        }
        visitor.visit(self, "email_address", &self.email_address);
        if self.has_company_name() {
            visitor.visit(self, "company_name", self.company_name());
        }
        if self.has_address_home_line1() {
            visitor.visit(self, "address_home_line1", self.address_home_line1());
        }
        if self.has_address_home_line2() {
            visitor.visit(self, "address_home_line2", self.address_home_line2());
        }
        if self.has_address_home_city() {
            visitor.visit(self, "address_home_city", self.address_home_city());
        }
        if self.has_address_home_state() {
            visitor.visit(self, "address_home_state", self.address_home_state());
        }
        if self.has_address_home_zip() {
            visitor.visit(self, "address_home_zip", self.address_home_zip());
        }
        if self.has_address_home_zip_prefix() {
            visitor.visit(
                self,
                "address_home_zip_prefix",
                self.address_home_zip_prefix(),
            );
        }
        if self.has_address_home_zip_suffix() {
            visitor.visit(
                self,
                "address_home_zip_suffix",
                self.address_home_zip_suffix(),
            );
        }
        if self.has_address_home_country() {
            visitor.visit(self, "address_home_country", self.address_home_country());
        }
        if self.has_address_home_landmark() {
            visitor.visit(self, "address_home_landmark", self.address_home_landmark());
        }
        if self.has_address_home_overflow() {
            visitor.visit(self, "address_home_overflow", self.address_home_overflow());
        }
        if self.has_address_home_between_streets() {
            visitor.visit(
                self,
                "address_home_between_streets",
                self.address_home_between_streets(),
            );
        }
        if self.has_address_home_between_streets_1() {
            visitor.visit(
                self,
                "address_home_between_streets_1",
                self.address_home_between_streets_1(),
            );
        }
        if self.has_address_home_between_streets_2() {
            visitor.visit(
                self,
                "address_home_between_streets_2",
                self.address_home_between_streets_2(),
            );
        }
        if self.has_address_home_between_streets_or_landmark() {
            visitor.visit(
                self,
                "address_home_between_streets_or_landmark",
                self.address_home_between_streets_or_landmark(),
            );
        }
        if self.has_address_home_overflow_and_landmark() {
            visitor.visit(
                self,
                "address_home_overflow_and_landmark",
                self.address_home_overflow_and_landmark(),
            );
        }
        if self.has_address_home_admin_level_2() {
            visitor.visit(
                self,
                "address_home_admin_level_2",
                self.address_home_admin_level_2(),
            );
        }
        if self.has_address_home_street_address() {
            visitor.visit(
                self,
                "address_home_street_address",
                self.address_home_street_address(),
            );
        }
        if self.has_address_home_sorting_code() {
            visitor.visit(
                self,
                "address_home_sorting_code",
                self.address_home_sorting_code(),
            );
        }
        if self.has_address_home_dependent_locality() {
            visitor.visit(
                self,
                "address_home_dependent_locality",
                self.address_home_dependent_locality(),
            );
        }
        if self.has_address_home_dependent_sub_locality() {
            visitor.visit(
                self,
                "address_home_dependent_sub_locality",
                self.address_home_dependent_sub_locality(),
            );
        }
        if self.has_address_home_thoroughfare_name() {
            visitor.visit(
                self,
                "address_home_thoroughfare_name",
                self.address_home_thoroughfare_name(),
            );
        }
        if self.has_address_home_thoroughfare_number() {
            visitor.visit(
                self,
                "address_home_thoroughfare_number",
                self.address_home_thoroughfare_number(),
            );
        }
        if self.has_address_home_subpremise_name() {
            visitor.visit(
                self,
                "address_home_subpremise_name",
                self.address_home_subpremise_name(),
            );
        }
        if self.has_address_home_apt() {
            visitor.visit(self, "address_home_apt", self.address_home_apt());
        }
        if self.has_address_home_apt_num() {
            visitor.visit(self, "address_home_apt_num", self.address_home_apt_num());
        }
        if self.has_address_home_apt_type() {
            visitor.visit(self, "address_home_apt_type", self.address_home_apt_type());
        }
        if self.has_address_home_street_location_and_locality() {
            visitor.visit(
                self,
                "address_home_street_location_and_locality",
                self.address_home_street_location_and_locality(),
            );
        }
        if self.has_address_home_thoroughfare_number_and_apt() {
            visitor.visit(
                self,
                "address_home_thoroughfare_number_and_apt",
                self.address_home_thoroughfare_number_and_apt(),
            );
        }
        if self.has_address_home_city_status() {
            visitor.visit_enum(
                self,
                "address_home_city_status",
                &self.address_home_city_status(),
            );
        }
        if self.has_address_home_state_status() {
            visitor.visit_enum(
                self,
                "address_home_state_status",
                &self.address_home_state_status(),
            );
        }
        if self.has_address_home_zip_status() {
            visitor.visit_enum(
                self,
                "address_home_zip_status",
                &self.address_home_zip_status(),
            );
        }
        if self.has_address_home_zip_prefix_status() {
            visitor.visit_enum(
                self,
                "address_home_zip_prefix_status",
                &self.address_home_zip_prefix_status(),
            );
        }
        if self.has_address_home_zip_suffix_status() {
            visitor.visit_enum(
                self,
                "address_home_zip_suffix_status",
                &self.address_home_zip_suffix_status(),
            );
        }
        if self.has_address_home_country_status() {
            visitor.visit_enum(
                self,
                "address_home_country_status",
                &self.address_home_country_status(),
            );
        }
        if self.has_address_home_landmark_status() {
            visitor.visit_enum(
                self,
                "address_home_landmark_status",
                &self.address_home_landmark_status(),
            );
        }
        if self.has_address_home_overflow_status() {
            visitor.visit_enum(
                self,
                "address_home_overflow_status",
                &self.address_home_overflow_status(),
            );
        }
        if self.has_address_home_between_streets_status() {
            visitor.visit_enum(
                self,
                "address_home_between_streets_status",
                &self.address_home_between_streets_status(),
            );
        }
        if self.has_address_home_between_streets_1_status() {
            visitor.visit_enum(
                self,
                "address_home_between_streets_1_status",
                &self.address_home_between_streets_1_status(),
            );
        }
        if self.has_address_home_between_streets_2_status() {
            visitor.visit_enum(
                self,
                "address_home_between_streets_2_status",
                &self.address_home_between_streets_2_status(),
            );
        }
        if self.has_address_home_between_streets_or_landmark_status() {
            visitor.visit_enum(
                self,
                "address_home_between_streets_or_landmark_status",
                &self.address_home_between_streets_or_landmark_status(),
            );
        }
        if self.has_address_home_overflow_and_landmark_status() {
            visitor.visit_enum(
                self,
                "address_home_overflow_and_landmark_status",
                &self.address_home_overflow_and_landmark_status(),
            );
        }
        if self.has_address_home_admin_level_2_status() {
            visitor.visit_enum(
                self,
                "address_home_admin_level_2_status",
                &self.address_home_admin_level_2_status(),
            );
        }
        if self.has_address_home_street_address_status() {
            visitor.visit_enum(
                self,
                "address_home_street_address_status",
                &self.address_home_street_address_status(),
            );
        }
        if self.has_address_home_sorting_code_status() {
            visitor.visit_enum(
                self,
                "address_home_sorting_code_status",
                &self.address_home_sorting_code_status(),
            );
        }
        if self.has_address_home_dependent_locality_status() {
            visitor.visit_enum(
                self,
                "address_home_dependent_locality_status",
                &self.address_home_dependent_locality_status(),
            );
        }
        if self.has_address_home_dependent_sub_locality_status() {
            visitor.visit_enum(
                self,
                "address_home_dependent_sub_locality_status",
                &self.address_home_dependent_sub_locality_status(),
            );
        }
        if self.has_address_home_thoroughfare_name_status() {
            visitor.visit_enum(
                self,
                "address_home_thoroughfare_name_status",
                &self.address_home_thoroughfare_name_status(),
            );
        }
        if self.has_address_home_thoroughfare_number_status() {
            visitor.visit_enum(
                self,
                "address_home_thoroughfare_number_status",
                &self.address_home_thoroughfare_number_status(),
            );
        }
        if self.has_address_home_subpremise_name_status() {
            visitor.visit_enum(
                self,
                "address_home_subpremise_name_status",
                &self.address_home_subpremise_name_status(),
            );
        }
        if self.has_address_home_apt_status() {
            visitor.visit_enum(
                self,
                "address_home_apt_status",
                &self.address_home_apt_status(),
            );
        }
        if self.has_address_home_apt_num_status() {
            visitor.visit_enum(
                self,
                "address_home_apt_num_status",
                &self.address_home_apt_num_status(),
            );
        }
        if self.has_address_home_apt_type_status() {
            visitor.visit_enum(
                self,
                "address_home_apt_type_status",
                &self.address_home_apt_type_status(),
            );
        }
        if self.has_address_home_street_location_and_locality_status() {
            visitor.visit_enum(
                self,
                "address_home_street_location_and_locality_status",
                &self.address_home_street_location_and_locality_status(),
            );
        }
        if self.has_address_home_thoroughfare_number_and_apt_status() {
            visitor.visit_enum(
                self,
                "address_home_thoroughfare_number_and_apt_status",
                &self.address_home_thoroughfare_number_and_apt_status(),
            );
        }
        if self.has_address_home_language_code() {
            visitor.visit(
                self,
                "address_home_language_code",
                self.address_home_language_code(),
            );
        }
        visitor.visit(
            self,
            "phone_home_whole_number",
            &self.phone_home_whole_number,
        );
        if self.has_validity_state_bitfield() {
            visitor.visit(
                self,
                "validity_state_bitfield",
                &self.validity_state_bitfield(),
            );
        }
    }
}

impl VisitProtoFields for AutofillSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
        visitor.visit(self, "usage_timestamp", &self.usage_timestamp);
        if self.has_profile() {
            visitor.visit(self, "profile", self.profile());
        }
    }
}

impl VisitProtoFields for AutofillWalletCredentialSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_instrument_id() {
            visitor.visit(self, "instrument_id", self.instrument_id());
        }
        if self.has_cvc() {
            visitor.visit_secret(self, "cvc", self.cvc());
        }
        if self.has_last_updated_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "last_updated_time_unix_epoch_millis",
                &self.last_updated_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for AutofillWalletUsageSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_virtual_card_usage_data() {
            visitor.visit(
                self,
                "virtual_card_usage_data",
                self.virtual_card_usage_data(),
            );
        }
    }
}

impl VisitProtoFields for AutofillWalletUsageSpecifics_VirtualCardUsageData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_instrument_id() {
            visitor.visit(self, "instrument_id", &self.instrument_id());
        }
        if self.has_virtual_card_last_four() {
            visitor.visit(
                self,
                "virtual_card_last_four",
                self.virtual_card_last_four(),
            );
        }
        if self.has_merchant_url() {
            visitor.visit(self, "merchant_url", self.merchant_url());
        }
        if self.has_merchant_app_package() {
            visitor.visit(self, "merchant_app_package", self.merchant_app_package());
        }
    }
}

impl VisitProtoFields for AutofillWalletSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_masked_card() {
            visitor.visit(self, "masked_card", self.masked_card());
        }
        if self.has_address() {
            visitor.visit(self, "address", self.address());
        }
        if self.has_customer_data() {
            visitor.visit(self, "customer_data", self.customer_data());
        }
        if self.has_cloud_token_data() {
            visitor.visit(self, "cloud_token_data", self.cloud_token_data());
        }
        if self.has_payment_instrument() {
            visitor.visit(self, "payment_instrument", self.payment_instrument());
        }
        if self.has_payment_instrument_creation_option() {
            visitor.visit(
                self,
                "payment_instrument_creation_option",
                self.payment_instrument_creation_option(),
            );
        }
    }
}

impl VisitProtoFields for BnplCreationOption {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_issuer_id() {
            visitor.visit(self, "issuer_id", self.issuer_id());
        }
        visitor.visit(self, "eligible_price_range", &self.eligible_price_range);
    }
}

impl VisitProtoFields for BnplIssuerDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_issuer_id() {
            visitor.visit(self, "issuer_id", self.issuer_id());
        }
        visitor.visit(self, "eligible_price_range", &self.eligible_price_range);
    }
}

impl VisitProtoFields for BookmarkSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_favicon() {
            visitor.visit_bytes(self, "favicon", self.favicon());
        }
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_legacy_canonicalized_title() {
            visitor.visit(
                self,
                "legacy_canonicalized_title",
                self.legacy_canonicalized_title(),
            );
        }
        if self.has_creation_time_us() {
            visitor.visit(self, "creation_time_us", &self.creation_time_us());
        }
        if self.has_icon_url() {
            visitor.visit(self, "icon_url", self.icon_url());
        }
        visitor.visit(self, "meta_info", &self.meta_info);
        if self.has_full_title() {
            visitor.visit(self, "full_title", self.full_title());
        }
        if self.has_parent_guid() {
            visitor.visit(self, "parent_guid", self.parent_guid());
        }
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_unique_position() {
            visitor.visit(self, "unique_position", self.unique_position());
        }
        if self.has_last_used_time_us() {
            visitor.visit(self, "last_used_time_us", &self.last_used_time_us());
        }
    }
}

impl VisitProtoFields for ChromiumExtensionsActivity {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_extension_id() {
            visitor.visit(self, "extension_id", self.extension_id());
        }
        if self.has_bookmark_writes_since_last_commit() {
            visitor.visit(
                self,
                "bookmark_writes_since_last_commit",
                &self.bookmark_writes_since_last_commit(),
            );
        }
    }
}

impl VisitProtoFields for CollaborationGroupSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_collaboration_id() {
            visitor.visit(self, "collaboration_id", self.collaboration_id());
        }
        if self.has_changed_at_timestamp_millis_since_unix_epoch() {
            visitor.visit(
                self,
                "changed_at_timestamp_millis_since_unix_epoch",
                &self.changed_at_timestamp_millis_since_unix_epoch(),
            );
        }
        if self.has_consistency_token() {
            visitor.visit(self, "consistency_token", self.consistency_token());
        }
    }
}

impl VisitProtoFields for ComparisonData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
    }
}

impl VisitProtoFields for ProductComparison {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
    }
}

impl VisitProtoFields for ProductComparisonItem {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_product_comparison_uuid() {
            visitor.visit(
                self,
                "product_comparison_uuid",
                self.product_comparison_uuid(),
            );
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_unique_position() {
            visitor.visit(self, "unique_position", self.unique_position());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
    }
}

impl VisitProtoFields for ProductComparisonSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_creation_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "creation_time_unix_epoch_millis",
                &self.creation_time_unix_epoch_millis(),
            );
        }
        if self.has_update_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "update_time_unix_epoch_millis",
                &self.update_time_unix_epoch_millis(),
            );
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        visitor.visit(self, "data", &self.data);
        if self.has_product_comparison() {
            visitor.visit(self, "product_comparison", self.product_comparison());
        }
        if self.has_product_comparison_item() {
            visitor.visit(
                self,
                "product_comparison_item",
                self.product_comparison_item(),
            );
        }
    }
}

impl VisitProtoFields for ContactInfoSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_address_type() {
            visitor.visit_enum(self, "address_type", &self.address_type());
        }
        if self.has_use_count() {
            visitor.visit(self, "use_count", &self.use_count());
        }
        if self.has_use_date_unix_epoch_seconds() {
            visitor.visit(
                self,
                "use_date_unix_epoch_seconds",
                &self.use_date_unix_epoch_seconds(),
            );
        }
        if self.has_date_modified_unix_epoch_seconds() {
            visitor.visit(
                self,
                "date_modified_unix_epoch_seconds",
                &self.date_modified_unix_epoch_seconds(),
            );
        }
        if self.has_language_code() {
            visitor.visit(self, "language_code", self.language_code());
        }
        if self.has_profile_label() {
            visitor.visit(self, "profile_label", self.profile_label());
        }
        if self.has_initial_creator_id() {
            visitor.visit(self, "initial_creator_id", &self.initial_creator_id());
        }
        if self.has_last_modifier_id() {
            visitor.visit(self, "last_modifier_id", &self.last_modifier_id());
        }
        if self.has_name_first() {
            visitor.visit(self, "name_first", self.name_first());
        }
        if self.has_name_middle() {
            visitor.visit(self, "name_middle", self.name_middle());
        }
        if self.has_name_last() {
            visitor.visit(self, "name_last", self.name_last());
        }
        if self.has_name_last_first() {
            visitor.visit(self, "name_last_first", self.name_last_first());
        }
        if self.has_name_last_conjunction() {
            visitor.visit(self, "name_last_conjunction", self.name_last_conjunction());
        }
        if self.has_name_last_second() {
            visitor.visit(self, "name_last_second", self.name_last_second());
        }
        if self.has_name_full() {
            visitor.visit(self, "name_full", self.name_full());
        }
        if self.has_alternative_full_name() {
            visitor.visit(self, "alternative_full_name", self.alternative_full_name());
        }
        if self.has_alternative_given_name() {
            visitor.visit(
                self,
                "alternative_given_name",
                self.alternative_given_name(),
            );
        }
        if self.has_alternative_family_name() {
            visitor.visit(
                self,
                "alternative_family_name",
                self.alternative_family_name(),
            );
        }
        if self.has_email_address() {
            visitor.visit(self, "email_address", self.email_address());
        }
        if self.has_company_name() {
            visitor.visit(self, "company_name", self.company_name());
        }
        if self.has_address_city() {
            visitor.visit(self, "address_city", self.address_city());
        }
        if self.has_address_state() {
            visitor.visit(self, "address_state", self.address_state());
        }
        if self.has_address_zip() {
            visitor.visit(self, "address_zip", self.address_zip());
        }
        if self.has_address_zip_prefix() {
            visitor.visit(self, "address_zip_prefix", self.address_zip_prefix());
        }
        if self.has_address_zip_suffix() {
            visitor.visit(self, "address_zip_suffix", self.address_zip_suffix());
        }
        if self.has_address_country() {
            visitor.visit(self, "address_country", self.address_country());
        }
        if self.has_address_street_address() {
            visitor.visit(
                self,
                "address_street_address",
                self.address_street_address(),
            );
        }
        if self.has_address_sorting_code() {
            visitor.visit(self, "address_sorting_code", self.address_sorting_code());
        }
        if self.has_address_dependent_locality() {
            visitor.visit(
                self,
                "address_dependent_locality",
                self.address_dependent_locality(),
            );
        }
        if self.has_address_dependent_sub_locality() {
            visitor.visit(
                self,
                "address_dependent_sub_locality",
                self.address_dependent_sub_locality(),
            );
        }
        if self.has_address_thoroughfare_name() {
            visitor.visit(
                self,
                "address_thoroughfare_name",
                self.address_thoroughfare_name(),
            );
        }
        if self.has_address_thoroughfare_number() {
            visitor.visit(
                self,
                "address_thoroughfare_number",
                self.address_thoroughfare_number(),
            );
        }
        if self.has_address_subpremise_name() {
            visitor.visit(
                self,
                "address_subpremise_name",
                self.address_subpremise_name(),
            );
        }
        if self.has_address_apt() {
            visitor.visit(self, "address_apt", self.address_apt());
        }
        if self.has_address_apt_num() {
            visitor.visit(self, "address_apt_num", self.address_apt_num());
        }
        if self.has_address_apt_type() {
            visitor.visit(self, "address_apt_type", self.address_apt_type());
        }
        if self.has_address_floor() {
            visitor.visit(self, "address_floor", self.address_floor());
        }
        if self.has_address_landmark() {
            visitor.visit(self, "address_landmark", self.address_landmark());
        }
        if self.has_address_between_streets() {
            visitor.visit(
                self,
                "address_between_streets",
                self.address_between_streets(),
            );
        }
        if self.has_address_admin_level_2() {
            visitor.visit(self, "address_admin_level_2", self.address_admin_level_2());
        }
        if self.has_phone_home_whole_number() {
            visitor.visit(
                self,
                "phone_home_whole_number",
                self.phone_home_whole_number(),
            );
        }
        if self.has_address_street_location() {
            visitor.visit(
                self,
                "address_street_location",
                self.address_street_location(),
            );
        }
        if self.has_address_overflow() {
            visitor.visit(self, "address_overflow", self.address_overflow());
        }
        if self.has_address_between_streets_1() {
            visitor.visit(
                self,
                "address_between_streets_1",
                self.address_between_streets_1(),
            );
        }
        if self.has_address_between_streets_2() {
            visitor.visit(
                self,
                "address_between_streets_2",
                self.address_between_streets_2(),
            );
        }
        if self.has_address_between_streets_or_landmark() {
            visitor.visit(
                self,
                "address_between_streets_or_landmark",
                self.address_between_streets_or_landmark(),
            );
        }
        if self.has_address_overflow_and_landmark() {
            visitor.visit(
                self,
                "address_overflow_and_landmark",
                self.address_overflow_and_landmark(),
            );
        }
        if self.has_address_street_location_and_locality() {
            visitor.visit(
                self,
                "address_street_location_and_locality",
                self.address_street_location_and_locality(),
            );
        }
        if self.has_address_thoroughfare_number_and_apt() {
            visitor.visit(
                self,
                "address_thoroughfare_number_and_apt",
                self.address_thoroughfare_number_and_apt(),
            );
        }
        if self.has_invisible_in_autofill() {
            visitor.visit(self, "invisible_in_autofill", &self.invisible_in_autofill());
        }
    }
}

impl VisitProtoFields for ContactInfoSpecifics_Observation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_type() {
            visitor.visit(self, "type", &self.r#type());
        }
        if self.has_form_hash() {
            visitor.visit(self, "form_hash", &self.form_hash());
        }
    }
}

impl VisitProtoFields for ContactInfoSpecifics_TokenMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
        visitor.visit(self, "observations", &self.observations);
        if self.has_value_hash() {
            visitor.visit(self, "value_hash", &self.value_hash());
        }
    }
}

impl VisitProtoFields for ContactInfoSpecifics_StringToken {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
        if self.has_metadata() {
            visitor.visit(self, "metadata", self.metadata());
        }
    }
}

impl VisitProtoFields for CookieSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_unique_key() {
            visitor.visit(self, "unique_key", self.unique_key());
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_value() {
            visitor.visit_secret(self, "value", self.value());
        }
        if self.has_domain() {
            visitor.visit(self, "domain", self.domain());
        }
        if self.has_path() {
            visitor.visit(self, "path", self.path());
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        if self.has_expiry_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "expiry_time_windows_epoch_micros",
                &self.expiry_time_windows_epoch_micros(),
            );
        }
        if self.has_last_access_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "last_access_time_windows_epoch_micros",
                &self.last_access_time_windows_epoch_micros(),
            );
        }
        if self.has_last_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "last_update_time_windows_epoch_micros",
                &self.last_update_time_windows_epoch_micros(),
            );
        }
        if self.has_secure() {
            visitor.visit(self, "secure", &self.secure());
        }
        if self.has_httponly() {
            visitor.visit(self, "httponly", &self.httponly());
        }
        if self.has_site_restrictions() {
            visitor.visit_enum(self, "site_restrictions", &self.site_restrictions());
        }
        if self.has_priority() {
            visitor.visit_enum(self, "priority", &self.priority());
        }
        if self.has_source_scheme() {
            visitor.visit_enum(self, "source_scheme", &self.source_scheme());
        }
        if self.has_partition_key() {
            visitor.visit(self, "partition_key", self.partition_key());
        }
        if self.has_source_port() {
            visitor.visit(self, "source_port", &self.source_port());
        }
        if self.has_source_type() {
            visitor.visit_enum(self, "source_type", &self.source_type());
        }
    }
}

impl VisitProtoFields for CookieSpecifics_SerializedCookiePartitionKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_top_level_site() {
            visitor.visit(self, "top_level_site", self.top_level_site());
        }
        if self.has_has_cross_site_ancestor() {
            visitor.visit(
                self,
                "has_cross_site_ancestor",
                &self.has_cross_site_ancestor(),
            );
        }
    }
}

impl VisitProtoFields for CustomNudgeDelay {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_datatype_id() {
            visitor.visit(self, "datatype_id", &self.datatype_id());
        }
        if self.has_delay_ms() {
            visitor.visit(self, "delay_ms", &self.delay_ms());
        }
    }
}

impl VisitProtoFields for ClientCommand {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_set_sync_poll_interval() {
            visitor.visit(
                self,
                "set_sync_poll_interval",
                &self.set_sync_poll_interval(),
            );
        }
        if self.has_max_commit_batch_size() {
            visitor.visit(self, "max_commit_batch_size", &self.max_commit_batch_size());
        }
        if self.has_max_target_commit_batch_specifics_bytes() {
            visitor.visit(
                self,
                "max_target_commit_batch_specifics_bytes",
                &self.max_target_commit_batch_specifics_bytes(),
            );
        }
        if self.has_throttle_delay_seconds() {
            visitor.visit(
                self,
                "throttle_delay_seconds",
                &self.throttle_delay_seconds(),
            );
        }
        if self.has_client_invalidation_hint_buffer_size() {
            visitor.visit(
                self,
                "client_invalidation_hint_buffer_size",
                &self.client_invalidation_hint_buffer_size(),
            );
        }
        visitor.visit(self, "custom_nudge_delays", &self.custom_nudge_delays);
        if self.has_extension_types_max_tokens() {
            visitor.visit(
                self,
                "extension_types_max_tokens",
                &self.extension_types_max_tokens(),
            );
        }
        if self.has_extension_types_refill_interval_seconds() {
            visitor.visit(
                self,
                "extension_types_refill_interval_seconds",
                &self.extension_types_refill_interval_seconds(),
            );
        }
        if self.has_extension_types_depleted_quota_nudge_delay_seconds() {
            visitor.visit(
                self,
                "extension_types_depleted_quota_nudge_delay_seconds",
                &self.extension_types_depleted_quota_nudge_delay_seconds(),
            );
        }
    }
}

impl VisitProtoFields for ClientConfigParams {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "enabled_type_ids", &self.enabled_type_ids);
        if self.has_tabs_datatype_enabled() {
            visitor.visit(self, "tabs_datatype_enabled", &self.tabs_datatype_enabled());
        }
        if self.has_cookie_jar_mismatch() {
            visitor.visit(self, "cookie_jar_mismatch", &self.cookie_jar_mismatch());
        }
        if self.has_single_client() {
            visitor.visit(self, "single_client", &self.single_client());
        }
        visitor.visit(
            self,
            "devices_fcm_registration_tokens",
            &self.devices_fcm_registration_tokens,
        );
        if self.has_single_client_with_standalone_invalidations() {
            visitor.visit(
                self,
                "single_client_with_standalone_invalidations",
                &self.single_client_with_standalone_invalidations(),
            );
        }
        visitor.visit(
            self,
            "fcm_registration_tokens_for_interested_clients",
            &self.fcm_registration_tokens_for_interested_clients,
        );
        if self.has_single_client_with_old_invalidations() {
            visitor.visit(
                self,
                "single_client_with_old_invalidations",
                &self.single_client_with_old_invalidations(),
            );
        }
    }
}

impl VisitProtoFields for ClientStatus {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_is_sync_feature_enabled() {
            visitor.visit(
                self,
                "is_sync_feature_enabled",
                &self.is_sync_feature_enabled(),
            );
        }
    }
}

impl VisitProtoFields for ClientToServerMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_share() {
            visitor.visit(self, "share", self.share());
        }
        if self.has_protocol_version() {
            visitor.visit(self, "protocol_version", &self.protocol_version());
        }
        if self.has_commit() {
            visitor.visit(self, "commit", self.commit());
        }
        if self.has_get_updates() {
            visitor.visit(self, "get_updates", self.get_updates());
        }
        if self.has_store_birthday() {
            visitor.visit(self, "store_birthday", self.store_birthday());
        }
        if self.has_debug_info() {
            visitor.visit(self, "debug_info", self.debug_info());
        }
        if self.has_client_status() {
            visitor.visit(self, "client_status", self.client_status());
        }
        if self.has_invalidator_client_id() {
            visitor.visit(self, "invalidator_client_id", self.invalidator_client_id());
        }
    }
}

impl VisitProtoFields for ClientToServerResponse {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_commit() {
            visitor.visit(self, "commit", self.commit());
        }
        if self.has_get_updates() {
            visitor.visit(self, "get_updates", self.get_updates());
        }
        if self.has_error() {
            visitor.visit(self, "error", self.error());
        }
        if self.has_error_code() {
            visitor.visit_enum(self, "error_code", &self.error_code());
        }
        if self.has_error_message() {
            visitor.visit(self, "error_message", self.error_message());
        }
        if self.has_store_birthday() {
            visitor.visit(self, "store_birthday", self.store_birthday());
        }
        if self.has_client_command() {
            visitor.visit(self, "client_command", self.client_command());
        }
        visitor.visit(self, "migrated_data_type_id", &self.migrated_data_type_id);
    }
}

impl VisitProtoFields for ClientToServerResponse_Error {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_error_type() {
            visitor.visit_enum(self, "error_type", &self.error_type());
        }
        if self.has_error_description() {
            visitor.visit(self, "error_description", self.error_description());
        }
        if self.has_action() {
            visitor.visit_enum(self, "action", &self.action());
        }
        visitor.visit(self, "error_data_type_ids", &self.error_data_type_ids);
    }
}

impl VisitProtoFields for CommitMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "entries", &self.entries);
        if self.has_cache_guid() {
            visitor.visit(self, "cache_guid", self.cache_guid());
        }
        visitor.visit(self, "extensions_activity", &self.extensions_activity);
        if self.has_config_params() {
            visitor.visit(self, "config_params", self.config_params());
        }
        visitor.visit(self, "client_contexts", &self.client_contexts);
    }
}

impl VisitProtoFields for CommitResponse {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "entryresponse", &self.entryresponse);
    }
}

impl VisitProtoFields for CommitResponse_EntryResponse {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_response_type() {
            visitor.visit_enum(self, "response_type", &self.response_type());
        }
        if self.has_id_string() {
            visitor.visit(self, "id_string", self.id_string());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
        if self.has_error_message() {
            visitor.visit(self, "error_message", self.error_message());
        }
        if self.has_attachment_id() {
            visitor.visit(self, "attachment_id", self.attachment_id());
        }
    }
}

impl VisitProtoFields for DataTypeContext {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_data_type_id() {
            visitor.visit(self, "data_type_id", &self.data_type_id());
        }
        if self.has_context() {
            visitor.visit(self, "context", self.context());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
    }
}

impl VisitProtoFields for DataTypeProgressMarker {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_data_type_id() {
            visitor.visit(self, "data_type_id", &self.data_type_id());
        }
        if self.has_token() {
            visitor.visit_bytes(self, "token", self.token());
        }
        if self.has_get_update_triggers() {
            visitor.visit(self, "get_update_triggers", self.get_update_triggers());
        }
        if self.has_gc_directive() {
            visitor.visit(self, "gc_directive", self.gc_directive());
        }
    }
}

impl VisitProtoFields for GarbageCollectionDirective {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_version_watermark() {
            visitor.visit(self, "version_watermark", &self.version_watermark());
        }
        if self.has_collaboration_gc() {
            visitor.visit(self, "collaboration_gc", self.collaboration_gc());
        }
        if self.has_clear_metadata() {
            visitor.visit(self, "clear_metadata", &self.clear_metadata());
        }
    }
}

impl VisitProtoFields for GarbageCollectionDirective_CollaborationGarbageCollection {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(
            self,
            "active_collaboration_ids",
            &self.active_collaboration_ids,
        );
    }
}

impl VisitProtoFields for DebugEventInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_singleton_event() {
            visitor.visit_enum(self, "singleton_event", &self.singleton_event());
        }
        if self.has_sync_cycle_completed_event_info() {
            visitor.visit(
                self,
                "sync_cycle_completed_event_info",
                self.sync_cycle_completed_event_info(),
            );
        }
        if self.has_nudging_datatype() {
            visitor.visit(self, "nudging_datatype", &self.nudging_datatype());
        }
        visitor.visit(
            self,
            "datatypes_notified_from_server",
            &self.datatypes_notified_from_server,
        );
    }
}

impl VisitProtoFields for DebugInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "events", &self.events);
        if self.has_cryptographer_ready() {
            visitor.visit(self, "cryptographer_ready", &self.cryptographer_ready());
        }
        if self.has_cryptographer_has_pending_keys() {
            visitor.visit(
                self,
                "cryptographer_has_pending_keys",
                &self.cryptographer_has_pending_keys(),
            );
        }
        if self.has_events_dropped() {
            visitor.visit(self, "events_dropped", &self.events_dropped());
        }
    }
}

impl VisitProtoFields for DeletionOrigin {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_chromium_version() {
            visitor.visit(self, "chromium_version", self.chromium_version());
        }
        if self.has_google_play_services_apk_version_name() {
            visitor.visit(
                self,
                "google_play_services_apk_version_name",
                self.google_play_services_apk_version_name(),
            );
        }
        if self.has_file_name_hash() {
            visitor.visit(self, "file_name_hash", &self.file_name_hash());
        }
        if self.has_file_line_number() {
            visitor.visit(self, "file_line_number", &self.file_line_number());
        }
        if self.has_file_name_possibly_truncated() {
            visitor.visit(
                self,
                "file_name_possibly_truncated",
                self.file_name_possibly_truncated(),
            );
        }
        if self.has_unique_source_tag_no_pii_possibly_truncated() {
            visitor.visit(
                self,
                "unique_source_tag_no_pii_possibly_truncated",
                self.unique_source_tag_no_pii_possibly_truncated(),
            );
        }
        if self.has_google_play_services_deletion_origin_type() {
            visitor.visit(
                self,
                "google_play_services_deletion_origin_type",
                &self.google_play_services_deletion_origin_type(),
            );
        }
        if self.has_google_play_services_sdk_version() {
            visitor.visit(
                self,
                "google_play_services_sdk_version",
                self.google_play_services_sdk_version(),
            );
        }
        if self.has_google_play_services_device_form_factor() {
            visitor.visit_enum(
                self,
                "google_play_services_device_form_factor",
                &self.google_play_services_device_form_factor(),
            );
        }
    }
}

impl VisitProtoFields for DeviceInfoSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_cache_guid() {
            visitor.visit(self, "cache_guid", self.cache_guid());
        }
        if self.has_client_name() {
            visitor.visit(self, "client_name", self.client_name());
        }
        if self.has_device_type() {
            visitor.visit_enum(self, "device_type", &self.device_type());
        }
        if self.has_sync_user_agent() {
            visitor.visit(self, "sync_user_agent", self.sync_user_agent());
        }
        if self.has_chrome_version() {
            visitor.visit(self, "chrome_version", self.chrome_version());
        }
        if self.has_signin_scoped_device_id() {
            visitor.visit(
                self,
                "signin_scoped_device_id",
                self.signin_scoped_device_id(),
            );
        }
        if self.has_last_updated_timestamp() {
            visitor.visit(
                self,
                "last_updated_timestamp",
                &self.last_updated_timestamp(),
            );
        }
        if self.has_feature_fields() {
            visitor.visit(self, "feature_fields", self.feature_fields());
        }
        if self.has_sharing_fields() {
            visitor.visit(self, "sharing_fields", self.sharing_fields());
        }
        if self.has_model() {
            visitor.visit(self, "model", self.model());
        }
        if self.has_manufacturer() {
            visitor.visit(self, "manufacturer", self.manufacturer());
        }
        if self.has_pulse_interval_in_minutes() {
            visitor.visit(
                self,
                "pulse_interval_in_minutes",
                &self.pulse_interval_in_minutes(),
            );
        }
        if self.has_invalidation_fields() {
            visitor.visit(self, "invalidation_fields", self.invalidation_fields());
        }
        if self.has_paask_fields() {
            visitor.visit(self, "paask_fields", self.paask_fields());
        }
        if self.has_full_hardware_class() {
            visitor.visit(self, "full_hardware_class", self.full_hardware_class());
        }
        if self.has_chrome_version_info() {
            visitor.visit(self, "chrome_version_info", self.chrome_version_info());
        }
        if self.has_google_play_services_version_info() {
            visitor.visit(
                self,
                "google_play_services_version_info",
                self.google_play_services_version_info(),
            );
        }
        if self.has_os_type() {
            visitor.visit_enum(self, "os_type", &self.os_type());
        }
        if self.has_device_form_factor() {
            visitor.visit_enum(self, "device_form_factor", &self.device_form_factor());
        }
        if self.has_android_os_build_fingerprint_prefix() {
            visitor.visit(
                self,
                "android_os_build_fingerprint_prefix",
                self.android_os_build_fingerprint_prefix(),
            );
        }
        if self.has_server_determined_model_name() {
            visitor.visit(
                self,
                "server_determined_model_name",
                self.server_determined_model_name(),
            );
        }
        if self.has_personal_context_fields() {
            visitor.visit(
                self,
                "personal_context_fields",
                self.personal_context_fields(),
            );
        }
        if self.has_browser_actuator_fields() {
            visitor.visit(
                self,
                "browser_actuator_fields",
                self.browser_actuator_fields(),
            );
        }
    }
}

impl VisitProtoFields for DesktopToMobilePromoMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_push_notification() {
            visitor.visit(self, "push_notification", self.push_notification());
        }
        if self.has_promo_type() {
            visitor.visit(self, "promo_type", &self.promo_type());
        }
    }
}

impl VisitProtoFields for EligiblePriceRange {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_currency() {
            visitor.visit(self, "currency", self.currency());
        }
        if self.has_min_price_in_micros() {
            visitor.visit(self, "min_price_in_micros", &self.min_price_in_micros());
        }
        if self.has_max_price_in_micros() {
            visitor.visit(self, "max_price_in_micros", &self.max_price_in_micros());
        }
    }
}

impl VisitProtoFields for FeatureSpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_send_tab_to_self_receiving_enabled() {
            visitor.visit(
                self,
                "send_tab_to_self_receiving_enabled",
                &self.send_tab_to_self_receiving_enabled(),
            );
        }
        if self.has_send_tab_to_self_receiving_type() {
            visitor.visit_enum(
                self,
                "send_tab_to_self_receiving_type",
                &self.send_tab_to_self_receiving_type(),
            );
        }
        if self.has_auto_sign_out_last_signin_timestamp_windows_epoch_micros() {
            visitor.visit(
                self,
                "auto_sign_out_last_signin_timestamp_windows_epoch_micros",
                &self.auto_sign_out_last_signin_timestamp_windows_epoch_micros(),
            );
        }
        if self.has_desktop_to_ios_promo_receiving_enabled() {
            visitor.visit(
                self,
                "desktop_to_ios_promo_receiving_enabled",
                &self.desktop_to_ios_promo_receiving_enabled(),
            );
        }
        visitor.visit(
            self,
            "desktop_to_ios_promo_receiving_types",
            &self.desktop_to_ios_promo_receiving_types,
        );
        if self.has_glic_experimental_triggering_state() {
            visitor.visit_enum(
                self,
                "glic_experimental_triggering_state",
                &self.glic_experimental_triggering_state(),
            );
        }
        if self.has_glic_experimental_triggering_version() {
            visitor.visit(
                self,
                "glic_experimental_triggering_version",
                &self.glic_experimental_triggering_version(),
            );
        }
        visitor.visit(
            self,
            "glic_experimental_triggering_capabilities",
            &self.glic_experimental_triggering_capabilities,
        );
    }
}

impl VisitProtoFields for SharingSpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "enabled_features", &self.enabled_features);
        if self.has_sender_id_fcm_token_v2() {
            visitor.visit(
                self,
                "sender_id_fcm_token_v2",
                self.sender_id_fcm_token_v2(),
            );
        }
        if self.has_sender_id_p256dh_v2() {
            visitor.visit_bytes(self, "sender_id_p256dh_v2", self.sender_id_p256dh_v2());
        }
        if self.has_sender_id_auth_secret_v2() {
            visitor.visit_secret(
                self,
                "sender_id_auth_secret_v2",
                self.sender_id_auth_secret_v2(),
            );
        }
        if self.has_chime_representative_target_id() {
            visitor.visit(
                self,
                "chime_representative_target_id",
                self.chime_representative_target_id(),
            );
        }
    }
}

impl VisitProtoFields for PhoneAsASecurityKeySpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_tunnel_server_domain() {
            visitor.visit(self, "tunnel_server_domain", &self.tunnel_server_domain());
        }
        if self.has_contact_id() {
            visitor.visit_bytes(self, "contact_id", self.contact_id());
        }
        if self.has_id() {
            visitor.visit(self, "id", &self.id());
        }
        if self.has_peer_public_key_x962() {
            visitor.visit_bytes(self, "peer_public_key_x962", self.peer_public_key_x962());
        }
        if self.has_google_credential_id() {
            visitor.visit_bytes(self, "google_credential_id", self.google_credential_id());
        }
        if self.has_secret() {
            visitor.visit_secret(self, "secret", self.secret());
        }
    }
}

impl VisitProtoFields for ChromeVersionInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_version_number() {
            visitor.visit(self, "version_number", self.version_number());
        }
    }
}

impl VisitProtoFields for GooglePlayServicesVersionInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_apk_version_name() {
            visitor.visit(self, "apk_version_name", self.apk_version_name());
        }
    }
}

impl VisitProtoFields for PersonalContextSpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_p256dh_v2() {
            visitor.visit_bytes(self, "p256dh_v2", self.p256dh_v2());
        }
        if self.has_serialized_tink_keyset() {
            visitor.visit_bytes(
                self,
                "serialized_tink_keyset",
                self.serialized_tink_keyset(),
            );
        }
        if self.has_eligible_for_spii() {
            visitor.visit(self, "eligible_for_spii", &self.eligible_for_spii());
        }
    }
}

impl VisitProtoFields for BrowserActuatorSpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_colocation_serialized_tink_keyset() {
            visitor.visit_bytes(
                self,
                "colocation_serialized_tink_keyset",
                self.colocation_serialized_tink_keyset(),
            );
        }
    }
}

impl VisitProtoFields for DictionarySpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_word() {
            visitor.visit(self, "word", self.word());
        }
    }
}

impl VisitProtoFields for EncryptedData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key_name() {
            visitor.visit(self, "key_name", self.key_name());
        }
        if self.has_blob() {
            visitor.visit_bytes(self, "blob", self.blob());
        }
        if self.has_blob_v2() {
            visitor.visit_bytes(self, "blob_v2", self.blob_v2());
        }
        if self.has_key_id_v2() {
            visitor.visit(self, "key_id_v2", &self.key_id_v2());
        }
    }
}

impl VisitProtoFields for TabContextItemContent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_raw_data() {
            visitor.visit_bytes(self, "raw_data", self.raw_data());
        }
        if self.has_gzip_compressed_data() {
            visitor.visit_bytes(self, "gzip_compressed_data", self.gzip_compressed_data());
        }
    }
}

impl VisitProtoFields for EncryptedTabContextItemSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_container_id() {
            visitor.visit(self, "container_id", self.container_id());
        }
        if self.has_item_id() {
            visitor.visit(self, "item_id", self.item_id());
        }
        if self.has_deprecated_encrypted_content() {
            visitor.visit(
                self,
                "deprecated_encrypted_content",
                self.deprecated_encrypted_content(),
            );
        }
        if self.has_encrypted_content() {
            visitor.visit_bytes(self, "encrypted_content", self.encrypted_content());
        }
    }
}

impl VisitProtoFields for EncryptedTabContextContainerSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_deprecated_encryption_key() {
            visitor.visit(
                self,
                "deprecated_encryption_key",
                self.deprecated_encryption_key(),
            );
        }
        if self.has_container_access_token() {
            visitor.visit_bytes(
                self,
                "container_access_token",
                self.container_access_token(),
            );
        }
        if self.has_encryption_key() {
            visitor.visit_secret(self, "encryption_key", self.encryption_key());
        }
    }
}

impl VisitProtoFields for EntityMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_client_tag_hash() {
            visitor.visit(self, "client_tag_hash", self.client_tag_hash());
        }
        if self.has_server_id() {
            visitor.visit(self, "server_id", self.server_id());
        }
        if self.has_is_deleted() {
            visitor.visit(self, "is_deleted", &self.is_deleted());
        }
        if self.has_sequence_number() {
            visitor.visit(self, "sequence_number", &self.sequence_number());
        }
        if self.has_acked_sequence_number() {
            visitor.visit(self, "acked_sequence_number", &self.acked_sequence_number());
        }
        if self.has_server_version() {
            visitor.visit(self, "server_version", &self.server_version());
        }
        if self.has_creation_time() {
            visitor.visit(self, "creation_time", &self.creation_time());
        }
        if self.has_modification_time() {
            visitor.visit(self, "modification_time", &self.modification_time());
        }
        if self.has_specifics_hash() {
            visitor.visit(self, "specifics_hash", self.specifics_hash());
        }
        if self.has_base_specifics_hash() {
            visitor.visit(self, "base_specifics_hash", self.base_specifics_hash());
        }
        if self.has_possibly_trimmed_base_specifics() {
            visitor.visit(
                self,
                "possibly_trimmed_base_specifics",
                self.possibly_trimmed_base_specifics(),
            );
        }
        if self.has_deleted_by_version() {
            visitor.visit(self, "deleted_by_version", self.deleted_by_version());
        }
        if self.has_collaboration() {
            visitor.visit(self, "collaboration", self.collaboration());
        }
        if self.has_deletion_origin() {
            visitor.visit(self, "deletion_origin", self.deletion_origin());
        }
        if self.has_attachment_metadata() {
            visitor.visit(self, "attachment_metadata", self.attachment_metadata());
        }
    }
}

impl VisitProtoFields for EntityMetadata_AttachmentMetadata_PendingUpload {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_file_path() {
            visitor.visit(self, "file_path", self.file_path());
        }
        if self.has_upload_url() {
            visitor.visit(self, "upload_url", self.upload_url());
        }
    }
}

impl VisitProtoFields for EntityMetadata_AttachmentMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_attachment() {
            visitor.visit(self, "attachment", self.attachment());
        }
        if self.has_pending_upload() {
            visitor.visit(self, "pending_upload", self.pending_upload());
        }
    }
}

impl VisitProtoFields for EntityMetadata_CollaborationMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_collaboration_id() {
            visitor.visit(self, "collaboration_id", self.collaboration_id());
        }
        if self.has_creation_attribution() {
            visitor.visit(self, "creation_attribution", self.creation_attribution());
        }
        if self.has_last_update_attribution() {
            visitor.visit(
                self,
                "last_update_attribution",
                self.last_update_attribution(),
            );
        }
    }
}

impl VisitProtoFields for EntityMetadata_CollaborationMetadata_Attribution {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_obfuscated_gaia_id() {
            visitor.visit(self, "obfuscated_gaia_id", self.obfuscated_gaia_id());
        }
    }
}

impl VisitProtoFields for EntitySpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        // static_assert(64 == GetNumDataTypes()): checked at run time, since the
        // count is not a constant.
        assert_eq!(get_num_data_types(), 64);
        if self.has_encrypted() {
            visitor.visit(self, "encrypted", self.encrypted());
        }
        if self.has_account_setting() {
            visitor.visit(self, "account_setting", self.account_setting());
        }
        if self.has_app() {
            visitor.visit(self, "app", self.app());
        }
        if self.has_app_list() {
            visitor.visit(self, "app_list", self.app_list());
        }
        if self.has_app_setting() {
            visitor.visit(self, "app_setting", self.app_setting());
        }
        if self.has_arc_package() {
            visitor.visit(self, "arc_package", self.arc_package());
        }
        if self.has_autofill() {
            visitor.visit(self, "autofill", self.autofill());
        }
        if self.has_autofill_entity_suppression() {
            visitor.visit(
                self,
                "autofill_entity_suppression",
                self.autofill_entity_suppression(),
            );
        }
        if self.has_autofill_profile() {
            visitor.visit(self, "autofill_profile", self.autofill_profile());
        }
        if self.has_autofill_valuable() {
            visitor.visit(self, "autofill_valuable", self.autofill_valuable());
        }
        if self.has_autofill_valuable_metadata() {
            visitor.visit(
                self,
                "autofill_valuable_metadata",
                self.autofill_valuable_metadata(),
            );
        }
        if self.has_autofill_wallet() {
            visitor.visit(self, "autofill_wallet", self.autofill_wallet());
        }
        if self.has_autofill_wallet_credential() {
            visitor.visit(
                self,
                "autofill_wallet_credential",
                self.autofill_wallet_credential(),
            );
        }
        if self.has_autofill_wallet_usage() {
            visitor.visit(self, "autofill_wallet_usage", self.autofill_wallet_usage());
        }
        if self.has_bookmark() {
            visitor.visit(self, "bookmark", self.bookmark());
        }
        if self.has_collaboration_group() {
            visitor.visit(self, "collaboration_group", self.collaboration_group());
        }
        if self.has_contact_info() {
            visitor.visit(self, "contact_info", self.contact_info());
        }
        if self.has_cookie() {
            visitor.visit(self, "cookie", self.cookie());
        }
        if self.has_device_info() {
            visitor.visit(self, "device_info", self.device_info());
        }
        if self.has_dictionary() {
            visitor.visit(self, "dictionary", self.dictionary());
        }
        if self.has_encrypted_tab_context_container() {
            visitor.visit(
                self,
                "encrypted_tab_context_container",
                self.encrypted_tab_context_container(),
            );
        }
        if self.has_encrypted_tab_context_item() {
            visitor.visit(
                self,
                "encrypted_tab_context_item",
                self.encrypted_tab_context_item(),
            );
        }
        if self.has_extension() {
            visitor.visit(self, "extension", self.extension());
        }
        if self.has_extension_setting() {
            visitor.visit(self, "extension_setting", self.extension_setting());
        }
        if self.has_history() {
            visitor.visit(self, "history", self.history());
        }
        if self.has_history_delete_directive() {
            visitor.visit(
                self,
                "history_delete_directive",
                self.history_delete_directive(),
            );
        }
        if self.has_incoming_password_sharing_invitation() {
            visitor.visit(
                self,
                "incoming_password_sharing_invitation",
                self.incoming_password_sharing_invitation(),
            );
        }
        if self.has_managed_user_setting() {
            visitor.visit(self, "managed_user_setting", self.managed_user_setting());
        }
        if self.has_nigori() {
            visitor.visit(self, "nigori", self.nigori());
        }
        if self.has_os_preference() {
            visitor.visit(self, "os_preference", self.os_preference());
        }
        if self.has_os_priority_preference() {
            visitor.visit(
                self,
                "os_priority_preference",
                self.os_priority_preference(),
            );
        }
        if self.has_outgoing_password_sharing_invitation() {
            visitor.visit(
                self,
                "outgoing_password_sharing_invitation",
                self.outgoing_password_sharing_invitation(),
            );
        }
        if self.has_password() {
            visitor.visit(self, "password", self.password());
        }
        if self.has_preference() {
            visitor.visit(self, "preference", self.preference());
        }
        if self.has_printer() {
            visitor.visit(self, "printer", self.printer());
        }
        if self.has_printers_authorization_server() {
            visitor.visit(
                self,
                "printers_authorization_server",
                self.printers_authorization_server(),
            );
        }
        if self.has_priority_preference() {
            visitor.visit(self, "priority_preference", self.priority_preference());
        }
        if self.has_product_comparison() {
            visitor.visit(self, "product_comparison", self.product_comparison());
        }
        if self.has_reading_list() {
            visitor.visit(self, "reading_list", self.reading_list());
        }
        if self.has_saved_tab_group() {
            visitor.visit(self, "saved_tab_group", self.saved_tab_group());
        }
        if self.has_search_engine() {
            visitor.visit(self, "search_engine", self.search_engine());
        }
        if self.has_security_event() {
            visitor.visit(self, "security_event", self.security_event());
        }
        if self.has_send_tab_to_self() {
            visitor.visit(self, "send_tab_to_self", self.send_tab_to_self());
        }
        if self.has_session() {
            visitor.visit(self, "session", self.session());
        }
        if self.has_shared_comment() {
            visitor.visit(self, "shared_comment", self.shared_comment());
        }
        if self.has_shared_tab_group_account_data() {
            visitor.visit(
                self,
                "shared_tab_group_account_data",
                self.shared_tab_group_account_data(),
            );
        }
        if self.has_shared_tab_group_data() {
            visitor.visit(self, "shared_tab_group_data", self.shared_tab_group_data());
        }
        if self.has_sharing_message() {
            visitor.visit(self, "sharing_message", self.sharing_message());
        }
        if self.has_theme() {
            visitor.visit(self, "theme", self.theme());
        }
        if self.has_theme_android() {
            visitor.visit(self, "theme_android", self.theme_android());
        }
        if self.has_theme_ios() {
            visitor.visit(self, "theme_ios", self.theme_ios());
        }
        if self.has_typed_url() {
            visitor.visit(self, "typed_url", self.typed_url());
        }
        if self.has_user_consent() {
            visitor.visit(self, "user_consent", self.user_consent());
        }
        if self.has_user_event() {
            visitor.visit(self, "user_event", self.user_event());
        }
        if self.has_wallet_metadata() {
            visitor.visit(self, "wallet_metadata", self.wallet_metadata());
        }
        if self.has_web_app() {
            visitor.visit(self, "web_app", self.web_app());
        }
        if self.has_webauthn_credential() {
            visitor.visit(self, "webauthn_credential", self.webauthn_credential());
        }
        if self.has_wifi_configuration() {
            visitor.visit(self, "wifi_configuration", self.wifi_configuration());
        }
        if self.has_workspace_desk() {
            visitor.visit(self, "workspace_desk", self.workspace_desk());
        }
        if self.has_webauthn_credential() {
            visitor.visit(self, "webauthn_credential", self.webauthn_credential());
        }
        if self.has_ai_thread() {
            visitor.visit(self, "ai_thread", self.ai_thread());
        }
        if self.has_contextual_task() {
            visitor.visit(self, "contextual_task", self.contextual_task());
        }
        if self.has_skill() {
            visitor.visit(self, "skill", self.skill());
        }
        if self.has_gemini_thread() {
            visitor.visit(self, "gemini_thread", self.gemini_thread());
        }
        if self.has_notebook() {
            visitor.visit(self, "notebook", self.notebook());
        }
        if self.has_journey() {
            visitor.visit(self, "journey", self.journey());
        }
    }
}

impl VisitProtoFields for ExtensionSettingSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_extension_id() {
            visitor.visit(self, "extension_id", self.extension_id());
        }
        if self.has_key() {
            visitor.visit(self, "key", self.key());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
    }
}

impl VisitProtoFields for ExtensionSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_version() {
            visitor.visit(self, "version", self.version());
        }
        if self.has_update_url() {
            visitor.visit(self, "update_url", self.update_url());
        }
        if self.has_enabled() {
            visitor.visit(self, "enabled", &self.enabled());
        }
        if self.has_incognito_enabled() {
            visitor.visit(self, "incognito_enabled", &self.incognito_enabled());
        }
        if self.has_remote_install() {
            visitor.visit(self, "remote_install", &self.remote_install());
        }
        if self.has_all_urls_enabled() {
            visitor.visit(self, "all_urls_enabled", &self.all_urls_enabled());
        }
        if self.has_disable_reasons() {
            visitor.visit(self, "disable_reasons", &self.disable_reasons());
        }
        visitor.visit(self, "disable_reasons_list", &self.disable_reasons_list);
        if self.has_withhold_permissions() {
            visitor.visit(self, "withhold_permissions", &self.withhold_permissions());
        }
    }
}

impl VisitProtoFields for GetUpdateTriggers {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "notification_hint", &self.notification_hint);
        if self.has_client_dropped_hints() {
            visitor.visit(self, "client_dropped_hints", &self.client_dropped_hints());
        }
        if self.has_invalidations_out_of_sync() {
            visitor.visit(
                self,
                "invalidations_out_of_sync",
                &self.invalidations_out_of_sync(),
            );
        }
        if self.has_local_modification_nudges() {
            visitor.visit(
                self,
                "local_modification_nudges",
                &self.local_modification_nudges(),
            );
        }
        if self.has_datatype_refresh_nudges() {
            visitor.visit(
                self,
                "datatype_refresh_nudges",
                &self.datatype_refresh_nudges(),
            );
        }
        if self.has_server_dropped_hints() {
            visitor.visit(self, "server_dropped_hints", &self.server_dropped_hints());
        }
        if self.has_initial_sync_in_progress() {
            visitor.visit(
                self,
                "initial_sync_in_progress",
                &self.initial_sync_in_progress(),
            );
        }
        if self.has_sync_for_resolve_conflict_in_progress() {
            visitor.visit(
                self,
                "sync_for_resolve_conflict_in_progress",
                &self.sync_for_resolve_conflict_in_progress(),
            );
        }
    }
}

impl VisitProtoFields for GetUpdatesCallerInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_notifications_enabled() {
            visitor.visit(self, "notifications_enabled", &self.notifications_enabled());
        }
    }
}

impl VisitProtoFields for GetUpdatesMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_caller_info() {
            visitor.visit(self, "caller_info", self.caller_info());
        }
        if self.has_fetch_folders() {
            visitor.visit(self, "fetch_folders", &self.fetch_folders());
        }
        visitor.visit(self, "from_progress_marker", &self.from_progress_marker);
        if self.has_streaming() {
            visitor.visit(self, "streaming", &self.streaming());
        }
        if self.has_need_encryption_key() {
            visitor.visit(self, "need_encryption_key", &self.need_encryption_key());
        }
        if self.has_get_updates_origin() {
            visitor.visit_enum(self, "get_updates_origin", &self.get_updates_origin());
        }
        if self.has_is_retry() {
            visitor.visit(self, "is_retry", &self.is_retry());
        }
        visitor.visit(self, "client_contexts", &self.client_contexts);
    }
}

impl VisitProtoFields for GetUpdatesResponse {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "entries", &self.entries);
        if self.has_changes_remaining() {
            visitor.visit(self, "changes_remaining", &self.changes_remaining());
        }
        visitor.visit(self, "new_progress_marker", &self.new_progress_marker);
        visitor.visit(self, "context_mutations", &self.context_mutations);
    }
}

impl VisitProtoFields for GlobalIdDirective {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "global_id", &self.global_id);
        if self.has_start_time_usec() {
            visitor.visit(self, "start_time_usec", &self.start_time_usec());
        }
        if self.has_end_time_usec() {
            visitor.visit(self, "end_time_usec", &self.end_time_usec());
        }
    }
}

impl VisitProtoFields for HistoryDeleteDirectiveSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_global_id_directive() {
            visitor.visit(self, "global_id_directive", self.global_id_directive());
        }
        if self.has_time_range_directive() {
            visitor.visit(self, "time_range_directive", self.time_range_directive());
        }
        if self.has_url_directive() {
            visitor.visit(self, "url_directive", self.url_directive());
        }
    }
}

impl VisitProtoFields for IncomingPasswordSharingInvitationSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_sender_info() {
            visitor.visit(self, "sender_info", self.sender_info());
        }
        if self.has_encrypted_password_sharing_invitation_data() {
            visitor.visit_bytes(
                self,
                "encrypted_password_sharing_invitation_data",
                self.encrypted_password_sharing_invitation_data(),
            );
        }
        if self.has_client_only_unencrypted_data() {
            visitor.visit(
                self,
                "client_only_unencrypted_data",
                self.client_only_unencrypted_data(),
            );
        }
        if self.has_recipient_key_version() {
            visitor.visit(self, "recipient_key_version", &self.recipient_key_version());
        }
    }
}

impl VisitProtoFields for InvalidationSpecificFields {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_instance_id_token() {
            visitor.visit(self, "instance_id_token", self.instance_id_token());
        }
        visitor.visit(
            self,
            "interested_data_type_ids",
            &self.interested_data_type_ids,
        );
    }
}

impl VisitProtoFields for LinkedAppIconInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_size() {
            visitor.visit(self, "size", &self.size());
        }
    }
}

impl VisitProtoFields for ManagedUserSettingSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
    }
}

impl VisitProtoFields for MetaInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key() {
            visitor.visit(self, "key", self.key());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
    }
}

impl VisitProtoFields for DataTypeState {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_progress_marker() {
            visitor.visit(self, "progress_marker", self.progress_marker());
        }
        if self.has_type_context() {
            visitor.visit(self, "type_context", self.type_context());
        }
        if self.has_encryption_key_name() {
            visitor.visit(self, "encryption_key_name", self.encryption_key_name());
        }
        if self.has_initial_sync_state() {
            visitor.visit_enum(self, "initial_sync_state", &self.initial_sync_state());
        }
        if self.has_cache_guid() {
            visitor.visit(self, "cache_guid", self.cache_guid());
        }
        if self.has_authenticated_obfuscated_gaia_id() {
            visitor.visit(
                self,
                "authenticated_obfuscated_gaia_id",
                self.authenticated_obfuscated_gaia_id(),
            );
        }
        visitor.visit(self, "invalidations", &self.invalidations);
        if self.has_notes_enabled_before_initial_sync_for_passwords() {
            visitor.visit(
                self,
                "notes_enabled_before_initial_sync_for_passwords",
                &self.notes_enabled_before_initial_sync_for_passwords(),
            );
        }
    }
}

impl VisitProtoFields for DataTypeState_Invalidation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_hint() {
            visitor.visit(self, "hint", self.hint());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
    }
}

impl VisitProtoFields for NavigationRedirect {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
    }
}

impl VisitProtoFields for ReplacedNavigation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_first_committed_url() {
            visitor.visit(self, "first_committed_url", self.first_committed_url());
        }
        if self.has_first_timestamp_msec() {
            visitor.visit(self, "first_timestamp_msec", &self.first_timestamp_msec());
        }
        if self.has_first_page_transition() {
            visitor.visit_enum(self, "first_page_transition", &self.first_page_transition());
        }
    }
}

impl VisitProtoFields for CryptographerData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_key_bag() {
            visitor.visit(self, "key_bag", self.key_bag());
        }
        if self.has_primary_key_name() {
            visitor.visit(self, "primary_key_name", self.primary_key_name());
        }
        if self.has_cross_user_sharing_keys() {
            visitor.visit(
                self,
                "cross_user_sharing_keys",
                self.cross_user_sharing_keys(),
            );
        }
    }
}

impl VisitProtoFields for CrossUserSharingKeys {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "private_key", &self.private_key);
    }
}

impl VisitProtoFields for CustomPassphraseKeyDerivationParams {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_custom_passphrase_key_derivation_method() {
            visitor.visit(
                self,
                "custom_passphrase_key_derivation_method",
                &self.custom_passphrase_key_derivation_method(),
            );
        }
        if self.has_custom_passphrase_key_derivation_salt() {
            visitor.visit(
                self,
                "custom_passphrase_key_derivation_salt",
                self.custom_passphrase_key_derivation_salt(),
            );
        }
    }
}

impl VisitProtoFields for NigoriModel {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_cryptographer_data() {
            visitor.visit(self, "cryptographer_data", self.cryptographer_data());
        }
        if self.has_pending_keys() {
            visitor.visit(self, "pending_keys", self.pending_keys());
        }
        if self.has_passphrase_type() {
            visitor.visit(self, "passphrase_type", &self.passphrase_type());
        }
        if self.has_keystore_migration_time() {
            visitor.visit(
                self,
                "keystore_migration_time",
                &self.keystore_migration_time(),
            );
        }
        if self.has_custom_passphrase_time() {
            visitor.visit(
                self,
                "custom_passphrase_time",
                &self.custom_passphrase_time(),
            );
        }
        if self.has_custom_passphrase_key_derivation_params() {
            visitor.visit(
                self,
                "custom_passphrase_key_derivation_params",
                self.custom_passphrase_key_derivation_params(),
            );
        }
        if self.has_encrypt_everything() {
            visitor.visit(self, "encrypt_everything", &self.encrypt_everything());
        }
        visitor.visit(
            self,
            "encrypted_types_specifics_field_number",
            &self.encrypted_types_specifics_field_number,
        );
        visitor.visit(self, "keystore_key", &self.keystore_key);
        if self.has_pending_keystore_decryptor_token() {
            visitor.visit(
                self,
                "pending_keystore_decryptor_token",
                self.pending_keystore_decryptor_token(),
            );
        }
        if self.has_trusted_vault_debug_info() {
            visitor.visit(
                self,
                "trusted_vault_debug_info",
                self.trusted_vault_debug_info(),
            );
        }
        if self.has_cross_user_sharing_public_key() {
            visitor.visit(
                self,
                "cross_user_sharing_public_key",
                self.cross_user_sharing_public_key(),
            );
        }
    }
}

impl VisitProtoFields for NigoriLocalData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_data_type_state() {
            visitor.visit(self, "data_type_state", self.data_type_state());
        }
        if self.has_entity_metadata() {
            visitor.visit(self, "entity_metadata", self.entity_metadata());
        }
        if self.has_nigori_model() {
            visitor.visit(self, "nigori_model", self.nigori_model());
        }
    }
}

impl VisitProtoFields for CrossUserSharingPublicKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
        if self.has_x25519_public_key() {
            visitor.visit_bytes(self, "x25519_public_key", self.x25519_public_key());
        }
    }
}

impl VisitProtoFields for CrossUserSharingPrivateKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
        if self.has_x25519_private_key() {
            visitor.visit_secret(self, "x25519_private_key", self.x25519_private_key());
        }
    }
}

impl VisitProtoFields for NigoriKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_encryption_key() {
            visitor.visit_secret(self, "encryption_key", self.encryption_key());
        }
        if self.has_mac_key() {
            visitor.visit_secret(self, "mac_key", self.mac_key());
        }
    }
}

impl VisitProtoFields for NigoriSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_encryption_keybag() {
            visitor.visit(self, "encryption_keybag", self.encryption_keybag());
        }
        if self.has_keybag_is_frozen() {
            visitor.visit(self, "keybag_is_frozen", &self.keybag_is_frozen());
        }
        if self.has_encrypt_everything() {
            visitor.visit(self, "encrypt_everything", &self.encrypt_everything());
        }
        if self.has_server_only_was_missing_keystore_migration_time() {
            visitor.visit(
                self,
                "server_only_was_missing_keystore_migration_time",
                &self.server_only_was_missing_keystore_migration_time(),
            );
        }
        if self.has_sync_tab_favicons() {
            visitor.visit(self, "sync_tab_favicons", &self.sync_tab_favicons());
        }
        if self.has_passphrase_type() {
            visitor.visit(self, "passphrase_type", &self.passphrase_type());
        }
        if self.has_keystore_decryptor_token() {
            visitor.visit(
                self,
                "keystore_decryptor_token",
                self.keystore_decryptor_token(),
            );
        }
        if self.has_keystore_migration_time() {
            visitor.visit(
                self,
                "keystore_migration_time",
                &self.keystore_migration_time(),
            );
        }
        if self.has_custom_passphrase_time() {
            visitor.visit(
                self,
                "custom_passphrase_time",
                &self.custom_passphrase_time(),
            );
        }
        if self.has_custom_passphrase_key_derivation_method() {
            visitor.visit(
                self,
                "custom_passphrase_key_derivation_method",
                &self.custom_passphrase_key_derivation_method(),
            );
        }
        if self.has_custom_passphrase_key_derivation_salt() {
            visitor.visit(
                self,
                "custom_passphrase_key_derivation_salt",
                self.custom_passphrase_key_derivation_salt(),
            );
        }
        if self.has_trusted_vault_debug_info() {
            visitor.visit(
                self,
                "trusted_vault_debug_info",
                self.trusted_vault_debug_info(),
            );
        }
        if self.has_cross_user_sharing_public_key() {
            visitor.visit(
                self,
                "cross_user_sharing_public_key",
                self.cross_user_sharing_public_key(),
            );
        }
    }
}

impl VisitProtoFields for WebauthnCredentialSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_sync_id() {
            visitor.visit_bytes(self, "sync_id", self.sync_id());
        }
        if self.has_credential_id() {
            visitor.visit_bytes(self, "credential_id", self.credential_id());
        }
        if self.has_rp_id() {
            visitor.visit(self, "rp_id", self.rp_id());
        }
        if self.has_user_id() {
            visitor.visit_bytes(self, "user_id", self.user_id());
        }
        visitor.visit_bytes(
            self,
            "newly_shadowed_credential_ids",
            &self.newly_shadowed_credential_ids,
        );
        if self.has_creation_time() {
            visitor.visit(self, "creation_time", &self.creation_time());
        }
        if self.has_user_name() {
            visitor.visit(self, "user_name", self.user_name());
        }
        if self.has_user_display_name() {
            visitor.visit(self, "user_display_name", self.user_display_name());
        }
        if self.has_third_party_payments_support() {
            visitor.visit(
                self,
                "third_party_payments_support",
                &self.third_party_payments_support(),
            );
        }
        if self.has_last_used_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "last_used_time_windows_epoch_micros",
                &self.last_used_time_windows_epoch_micros(),
            );
        }
        if self.has_key_version() {
            visitor.visit(self, "key_version", &self.key_version());
        }
        if self.has_device_authorization_key_version() {
            visitor.visit(
                self,
                "device_authorization_key_version",
                &self.device_authorization_key_version(),
            );
        }
        if self.has_private_key() {
            visitor.visit_secret(self, "private_key", self.private_key());
        }
        if self.has_encrypted() {
            visitor.visit_secret(self, "encrypted", self.encrypted());
        }
        if self.has_security_domain_encrypted() {
            visitor.visit_secret(
                self,
                "security_domain_encrypted",
                self.security_domain_encrypted(),
            );
        }
        if self.has_edited_by_user() {
            visitor.visit(self, "edited_by_user", &self.edited_by_user());
        }
        if self.has_hidden() {
            visitor.visit(self, "hidden", &self.hidden());
        }
        if self.has_hidden_time() {
            visitor.visit(self, "hidden_time", &self.hidden_time());
        }
    }
}

impl VisitProtoFields for WebauthnCredentialSpecifics_Encrypted {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_private_key() {
            visitor.visit_secret(self, "private_key", self.private_key());
        }
        if self.has_hmac_secret() {
            visitor.visit_secret(self, "hmac_secret", self.hmac_secret());
        }
        if self.has_cred_blob() {
            visitor.visit_secret(self, "cred_blob", self.cred_blob());
        }
        if self.has_large_blob() {
            visitor.visit_secret(self, "large_blob", self.large_blob());
        }
        if self.has_large_blob_uncompressed_size() {
            visitor.visit(
                self,
                "large_blob_uncompressed_size",
                &self.large_blob_uncompressed_size(),
            );
        }
        visitor.visit(self, "cmtg_keys", &self.cmtg_keys);
    }
}

impl VisitProtoFields for WebauthnCredentialSpecifics_Encrypted_CmtgKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_private_key() {
            visitor.visit_secret(self, "private_key", self.private_key());
        }
        if self.has_creation_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "creation_time_unix_epoch_millis",
                &self.creation_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for HistorySpecifics_PageTransition {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_core_transition() {
            visitor.visit_enum(self, "core_transition", &self.core_transition());
        }
        if self.has_blocked() {
            visitor.visit(self, "blocked", &self.blocked());
        }
        if self.has_forward_back() {
            visitor.visit(self, "forward_back", &self.forward_back());
        }
        if self.has_from_address_bar() {
            visitor.visit(self, "from_address_bar", &self.from_address_bar());
        }
        if self.has_home_page() {
            visitor.visit(self, "home_page", &self.home_page());
        }
    }
}

impl VisitProtoFields for HistorySpecifics_RedirectEntry {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_originator_visit_id() {
            visitor.visit(self, "originator_visit_id", &self.originator_visit_id());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_hidden() {
            visitor.visit(self, "hidden", &self.hidden());
        }
        if self.has_redirect_type() {
            visitor.visit_enum(self, "redirect_type", &self.redirect_type());
        }
    }
}

impl VisitProtoFields for HistorySpecifics_Category {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_weight() {
            visitor.visit(self, "weight", &self.weight());
        }
    }
}

impl VisitProtoFields for HistorySpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_visit_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "visit_time_windows_epoch_micros",
                &self.visit_time_windows_epoch_micros(),
            );
        }
        if self.has_originator_cache_guid() {
            visitor.visit(self, "originator_cache_guid", self.originator_cache_guid());
        }
        visitor.visit(self, "redirect_entries", &self.redirect_entries);
        if self.has_redirect_chain_start_incomplete() {
            visitor.visit(
                self,
                "redirect_chain_start_incomplete",
                &self.redirect_chain_start_incomplete(),
            );
        }
        if self.has_redirect_chain_end_incomplete() {
            visitor.visit(
                self,
                "redirect_chain_end_incomplete",
                &self.redirect_chain_end_incomplete(),
            );
        }
        if self.has_redirect_chain_middle_trimmed() {
            visitor.visit(
                self,
                "redirect_chain_middle_trimmed",
                &self.redirect_chain_middle_trimmed(),
            );
        }
        if self.has_page_transition() {
            visitor.visit(self, "page_transition", self.page_transition());
        }
        if self.has_originator_referring_visit_id() {
            visitor.visit(
                self,
                "originator_referring_visit_id",
                &self.originator_referring_visit_id(),
            );
        }
        if self.has_originator_opener_visit_id() {
            visitor.visit(
                self,
                "originator_opener_visit_id",
                &self.originator_opener_visit_id(),
            );
        }
        if self.has_originator_cluster_id() {
            visitor.visit(self, "originator_cluster_id", &self.originator_cluster_id());
        }
        if self.has_visit_duration_micros() {
            visitor.visit(self, "visit_duration_micros", &self.visit_duration_micros());
        }
        if self.has_browser_type() {
            visitor.visit_enum(self, "browser_type", &self.browser_type());
        }
        if self.has_window_id() {
            visitor.visit(self, "window_id", &self.window_id());
        }
        if self.has_tab_id() {
            visitor.visit(self, "tab_id", &self.tab_id());
        }
        if self.has_task_id() {
            visitor.visit(self, "task_id", &self.task_id());
        }
        if self.has_root_task_id() {
            visitor.visit(self, "root_task_id", &self.root_task_id());
        }
        if self.has_parent_task_id() {
            visitor.visit(self, "parent_task_id", &self.parent_task_id());
        }
        if self.has_http_response_code() {
            visitor.visit(self, "http_response_code", &self.http_response_code());
        }
        if self.has_page_language() {
            visitor.visit(self, "page_language", self.page_language());
        }
        if self.has_password_state() {
            visitor.visit_enum(self, "password_state", &self.password_state());
        }
        if self.has_favicon_url() {
            visitor.visit(self, "favicon_url", self.favicon_url());
        }
        if self.has_referrer_url() {
            visitor.visit(self, "referrer_url", self.referrer_url());
        }
        if self.has_has_url_keyed_image() {
            visitor.visit(self, "has_url_keyed_image", &self.has_url_keyed_image());
        }
        visitor.visit(self, "categories", &self.categories);
        visitor.visit(self, "related_searches", &self.related_searches);
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
    }
}

impl VisitProtoFields for TrustedVaultAutoUpgradeExperimentGroup {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_cohort() {
            visitor.visit(self, "cohort", &self.cohort());
        }
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_type_index() {
            visitor.visit(self, "type_index", &self.type_index());
        }
    }
}

impl VisitProtoFields for NigoriSpecifics_TrustedVaultDebugInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_migration_time() {
            visitor.visit(self, "migration_time", &self.migration_time());
        }
        if self.has_key_version() {
            visitor.visit(self, "key_version", &self.key_version());
        }
        if self.has_auto_upgrade_experiment_group() {
            visitor.visit(
                self,
                "auto_upgrade_experiment_group",
                self.auto_upgrade_experiment_group(),
            );
        }
        if self.has_auto_upgrade_experiment_group_modification_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "auto_upgrade_experiment_group_modification_time_unix_epoch_millis",
                &self.auto_upgrade_experiment_group_modification_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for OsPreferenceSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_preference() {
            visitor.visit(self, "preference", self.preference());
        }
    }
}

impl VisitProtoFields for OsPriorityPreferenceSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_preference() {
            visitor.visit(self, "preference", self.preference());
        }
    }
}

impl VisitProtoFields for OutgoingPasswordSharingInvitationSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_recipient_user_id() {
            visitor.visit(self, "recipient_user_id", self.recipient_user_id());
        }
        if self.has_encrypted_password_sharing_invitation_data() {
            visitor.visit_bytes(
                self,
                "encrypted_password_sharing_invitation_data",
                self.encrypted_password_sharing_invitation_data(),
            );
        }
        if self.has_client_only_unencrypted_data() {
            visitor.visit(
                self,
                "client_only_unencrypted_data",
                self.client_only_unencrypted_data(),
            );
        }
        if self.has_recipient_key_version() {
            visitor.visit(self, "recipient_key_version", &self.recipient_key_version());
        }
        if self.has_sender_key_version() {
            visitor.visit(self, "sender_key_version", &self.sender_key_version());
        }
    }
}

impl VisitProtoFields for PasswordSharingInvitationData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_password_group_data() {
            visitor.visit(self, "password_group_data", self.password_group_data());
        }
    }
}

impl VisitProtoFields for PasswordSharingInvitationData_PasswordGroupData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_username_value() {
            visitor.visit(self, "username_value", self.username_value());
        }
        if self.has_password_value() {
            visitor.visit_secret(self, "password_value", self.password_value());
        }
        visitor.visit(self, "element_data", &self.element_data);
    }
}

impl VisitProtoFields for PasswordSharingInvitationData_PasswordGroupElementData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_scheme() {
            visitor.visit(self, "scheme", &self.scheme());
        }
        if self.has_signon_realm() {
            visitor.visit(self, "signon_realm", self.signon_realm());
        }
        if self.has_origin() {
            visitor.visit(self, "origin", self.origin());
        }
        if self.has_username_element() {
            visitor.visit(self, "username_element", self.username_element());
        }
        if self.has_password_element() {
            visitor.visit(self, "password_element", self.password_element());
        }
        if self.has_display_name() {
            visitor.visit(self, "display_name", self.display_name());
        }
        if self.has_avatar_url() {
            visitor.visit(self, "avatar_url", self.avatar_url());
        }
    }
}

impl VisitProtoFields for PasswordSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_encrypted() {
            visitor.visit(self, "encrypted", self.encrypted());
        }
        if self.has_unencrypted_metadata() {
            visitor.visit(self, "unencrypted_metadata", self.unencrypted_metadata());
        }
        if self.has_client_only_encrypted_data() {
            visitor.visit(
                self,
                "client_only_encrypted_data",
                self.client_only_encrypted_data(),
            );
        }
        if self.has_encrypted_notes_backup() {
            visitor.visit(
                self,
                "encrypted_notes_backup",
                self.encrypted_notes_backup(),
            );
        }
    }
}

impl VisitProtoFields for PasswordSpecificsData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_scheme() {
            visitor.visit(self, "scheme", &self.scheme());
        }
        if self.has_signon_realm() {
            visitor.visit(self, "signon_realm", self.signon_realm());
        }
        if self.has_origin() {
            visitor.visit(self, "origin", self.origin());
        }
        if self.has_action() {
            visitor.visit(self, "action", self.action());
        }
        if self.has_username_element() {
            visitor.visit(self, "username_element", self.username_element());
        }
        if self.has_username_value() {
            visitor.visit(self, "username_value", self.username_value());
        }
        if self.has_password_element() {
            visitor.visit(self, "password_element", self.password_element());
        }
        if self.has_password_value() {
            visitor.visit_secret(self, "password_value", self.password_value());
        }
        if self.has_preferred() {
            visitor.visit(self, "preferred", &self.preferred());
        }
        if self.has_date_created() {
            visitor.visit(self, "date_created", &self.date_created());
        }
        if self.has_blacklisted() {
            visitor.visit(self, "blacklisted", &self.blacklisted());
        }
        if self.has_type() {
            visitor.visit(self, "type", &self.r#type());
        }
        if self.has_times_used() {
            visitor.visit(self, "times_used", &self.times_used());
        }
        if self.has_display_name() {
            visitor.visit(self, "display_name", self.display_name());
        }
        if self.has_avatar_url() {
            visitor.visit(self, "avatar_url", self.avatar_url());
        }
        if self.has_federation_url() {
            visitor.visit(self, "federation_url", self.federation_url());
        }
        if self.has_date_last_used() {
            visitor.visit(self, "date_last_used", &self.date_last_used());
        }
        if self.has_password_issues() {
            visitor.visit(self, "password_issues", self.password_issues());
        }
        if self.has_date_password_modified_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_password_modified_windows_epoch_micros",
                &self.date_password_modified_windows_epoch_micros(),
            );
        }
        if self.has_notes() {
            visitor.visit(self, "notes", self.notes());
        }
        if self.has_sender_email() {
            visitor.visit(self, "sender_email", self.sender_email());
        }
        if self.has_sender_name() {
            visitor.visit(self, "sender_name", self.sender_name());
        }
        if self.has_date_received_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_received_windows_epoch_micros",
                &self.date_received_windows_epoch_micros(),
            );
        }
        if self.has_sharing_notification_displayed() {
            visitor.visit(
                self,
                "sharing_notification_displayed",
                &self.sharing_notification_displayed(),
            );
        }
        if self.has_sender_profile_image_url() {
            visitor.visit(
                self,
                "sender_profile_image_url",
                self.sender_profile_image_url(),
            );
        }
        if self.has_date_last_filled_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_last_filled_windows_epoch_micros",
                &self.date_last_filled_windows_epoch_micros(),
            );
        }
        if self.has_actor_login_approved() {
            visitor.visit(self, "actor_login_approved", &self.actor_login_approved());
        }
    }
}

impl VisitProtoFields for PasswordIssues {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_leaked_password_issue() {
            visitor.visit(self, "leaked_password_issue", self.leaked_password_issue());
        }
        if self.has_reused_password_issue() {
            visitor.visit(self, "reused_password_issue", self.reused_password_issue());
        }
        if self.has_weak_password_issue() {
            visitor.visit(self, "weak_password_issue", self.weak_password_issue());
        }
        if self.has_phished_password_issue() {
            visitor.visit(
                self,
                "phished_password_issue",
                self.phished_password_issue(),
            );
        }
    }
}

impl VisitProtoFields for PasswordIssues_PasswordIssue {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_date_first_detection_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_first_detection_windows_epoch_micros",
                &self.date_first_detection_windows_epoch_micros(),
            );
        }
        if self.has_is_muted() {
            visitor.visit(self, "is_muted", &self.is_muted());
        }
        if self.has_trigger_notification_from_backend_on_detection() {
            visitor.visit(
                self,
                "trigger_notification_from_backend_on_detection",
                &self.trigger_notification_from_backend_on_detection(),
            );
        }
    }
}

impl VisitProtoFields for PasswordSpecificsData_Notes {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "note", &self.note);
    }
}

impl VisitProtoFields for PasswordSpecificsData_Notes_Note {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_unique_display_name() {
            visitor.visit(self, "unique_display_name", self.unique_display_name());
        }
        if self.has_value() {
            visitor.visit_secret(self, "value", self.value());
        }
        if self.has_date_created_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_created_windows_epoch_micros",
                &self.date_created_windows_epoch_micros(),
            );
        }
        if self.has_hide_by_default() {
            visitor.visit(self, "hide_by_default", &self.hide_by_default());
        }
    }
}

impl VisitProtoFields for PasswordSpecificsMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_blacklisted() {
            visitor.visit(self, "blacklisted", &self.blacklisted());
        }
        if self.has_date_last_used_windows_epoch_micros() {
            visitor.visit(
                self,
                "date_last_used_windows_epoch_micros",
                &self.date_last_used_windows_epoch_micros(),
            );
        }
        if self.has_password_issues() {
            visitor.visit(self, "password_issues", self.password_issues());
        }
        if self.has_type() {
            visitor.visit(self, "type", &self.r#type());
        }
    }
}

impl VisitProtoFields for PowerBookmarkSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_power_type() {
            visitor.visit_enum(self, "power_type", &self.power_type());
        }
        if self.has_creation_time_usec() {
            visitor.visit(self, "creation_time_usec", &self.creation_time_usec());
        }
        if self.has_update_time_usec() {
            visitor.visit(self, "update_time_usec", &self.update_time_usec());
        }
        if self.has_power_entity() {
            visitor.visit(self, "power_entity", self.power_entity());
        }
    }
}

impl VisitProtoFields for PowerEntity {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_note_entity() {
            visitor.visit(self, "note_entity", self.note_entity());
        }
    }
}

impl VisitProtoFields for NoteEntity {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_plain_text() {
            visitor.visit(self, "plain_text", self.plain_text());
        }
        if self.has_rich_text() {
            visitor.visit(self, "rich_text", self.rich_text());
        }
        if self.has_target_type() {
            visitor.visit_enum(self, "target_type", &self.target_type());
        }
        if self.has_current_note_version() {
            visitor.visit(self, "current_note_version", &self.current_note_version());
        }
    }
}

impl VisitProtoFields for PersistedEntityData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_specifics() {
            visitor.visit(self, "specifics", self.specifics());
        }
    }
}

impl VisitProtoFields for PreferenceSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
    }
}

impl VisitProtoFields for PrinterPPDReference {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_user_supplied_ppd_url() {
            visitor.visit(self, "user_supplied_ppd_url", self.user_supplied_ppd_url());
        }
        if self.has_effective_make_and_model() {
            visitor.visit(
                self,
                "effective_make_and_model",
                self.effective_make_and_model(),
            );
        }
        if self.has_autoconf() {
            visitor.visit(self, "autoconf", &self.autoconf());
        }
    }
}

impl VisitProtoFields for PrinterSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_display_name() {
            visitor.visit(self, "display_name", self.display_name());
        }
        if self.has_description() {
            visitor.visit(self, "description", self.description());
        }
        if self.has_manufacturer() {
            visitor.visit(self, "manufacturer", self.manufacturer());
        }
        if self.has_model() {
            visitor.visit(self, "model", self.model());
        }
        if self.has_uri() {
            visitor.visit(self, "uri", self.uri());
        }
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_ppd_reference() {
            visitor.visit(self, "ppd_reference", self.ppd_reference());
        }
        if self.has_make_and_model() {
            visitor.visit(self, "make_and_model", self.make_and_model());
        }
    }
}

impl VisitProtoFields for PrintersAuthorizationServerSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uri() {
            visitor.visit(self, "uri", self.uri());
        }
    }
}

impl VisitProtoFields for PriorityPreferenceSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_preference() {
            visitor.visit(self, "preference", self.preference());
        }
    }
}

impl VisitProtoFields for PushNotificationMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_text() {
            visitor.visit(self, "text", self.text());
        }
        visitor.visit(self, "icon", &self.icon);
        if self.has_favicon() {
            visitor.visit(self, "favicon", self.favicon());
        }
        if self.has_destination_url() {
            visitor.visit(self, "destination_url", self.destination_url());
        }
        if self.has_placeholder_title() {
            visitor.visit(self, "placeholder_title", self.placeholder_title());
        }
        if self.has_placeholder_body() {
            visitor.visit(self, "placeholder_body", self.placeholder_body());
        }
        if self.has_push_notification_client_id() {
            visitor.visit(
                self,
                "push_notification_client_id",
                self.push_notification_client_id(),
            );
        }
    }
}

impl VisitProtoFields for PushNotificationMessage_Image {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_alt_text() {
            visitor.visit(self, "alt_text", self.alt_text());
        }
    }
}

impl VisitProtoFields for ReadingListSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_entry_id() {
            visitor.visit(self, "entry_id", self.entry_id());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_creation_time_us() {
            visitor.visit(self, "creation_time_us", &self.creation_time_us());
        }
        if self.has_update_time_us() {
            visitor.visit(self, "update_time_us", &self.update_time_us());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
        if self.has_first_read_time_us() {
            visitor.visit(self, "first_read_time_us", &self.first_read_time_us());
        }
        if self.has_update_title_time_us() {
            visitor.visit(self, "update_title_time_us", &self.update_title_time_us());
        }
        if self.has_estimated_read_time_seconds() {
            visitor.visit(
                self,
                "estimated_read_time_seconds",
                &self.estimated_read_time_seconds(),
            );
        }
    }
}

impl VisitProtoFields for SavedTabGroupSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        if self.has_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "update_time_windows_epoch_micros",
                &self.update_time_windows_epoch_micros(),
            );
        }
        if self.has_group() {
            visitor.visit(self, "group", self.group());
        }
        if self.has_tab() {
            visitor.visit(self, "tab", self.tab());
        }
        if self.has_attribution_metadata() {
            visitor.visit(self, "attribution_metadata", self.attribution_metadata());
        }
    }
}

impl VisitProtoFields for SavedTabGroup {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_position() {
            visitor.visit(self, "position", &self.position());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_color() {
            visitor.visit_enum(self, "color", &self.color());
        }
        if self.has_pinned_position() {
            visitor.visit(self, "pinned_position", &self.pinned_position());
        }
        if self.has_bookmark_node_id() {
            visitor.visit(self, "bookmark_node_id", self.bookmark_node_id());
        }
        if self.has_projects_position() {
            visitor.visit(self, "projects_position", &self.projects_position());
        }
    }
}

impl VisitProtoFields for SavedTabGroupTab {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_position() {
            visitor.visit(self, "position", &self.position());
        }
        if self.has_group_guid() {
            visitor.visit(self, "group_guid", self.group_guid());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
    }
}

impl VisitProtoFields for AttributionMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_created() {
            visitor.visit(self, "created", self.created());
        }
        if self.has_updated() {
            visitor.visit(self, "updated", self.updated());
        }
    }
}

impl VisitProtoFields for AttributionMetadata_Attribution {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_device_info() {
            visitor.visit(self, "device_info", self.device_info());
        }
    }
}

impl VisitProtoFields for AttributionMetadata_Attribution_AttributionDeviceInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_cache_guid() {
            visitor.visit(self, "cache_guid", self.cache_guid());
        }
    }
}

impl VisitProtoFields for SearchEngineSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_short_name() {
            visitor.visit(self, "short_name", self.short_name());
        }
        if self.has_keyword() {
            visitor.visit(self, "keyword", self.keyword());
        }
        if self.has_favicon_url() {
            visitor.visit(self, "favicon_url", self.favicon_url());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_safe_for_autoreplace() {
            visitor.visit(self, "safe_for_autoreplace", &self.safe_for_autoreplace());
        }
        if self.has_originating_url() {
            visitor.visit(self, "originating_url", self.originating_url());
        }
        if self.has_date_created() {
            visitor.visit(self, "date_created", &self.date_created());
        }
        if self.has_input_encodings() {
            visitor.visit(self, "input_encodings", self.input_encodings());
        }
        if self.has_suggestions_url() {
            visitor.visit(self, "suggestions_url", self.suggestions_url());
        }
        if self.has_prepopulate_id() {
            visitor.visit(self, "prepopulate_id", &self.prepopulate_id());
        }
        if self.has_autogenerate_keyword() {
            visitor.visit(self, "autogenerate_keyword", &self.autogenerate_keyword());
        }
        if self.has_last_modified() {
            visitor.visit(self, "last_modified", &self.last_modified());
        }
        if self.has_sync_guid() {
            visitor.visit(self, "sync_guid", self.sync_guid());
        }
        visitor.visit(self, "alternate_urls", &self.alternate_urls);
        if self.has_image_url() {
            visitor.visit(self, "image_url", self.image_url());
        }
        if self.has_search_url_post_params() {
            visitor.visit(
                self,
                "search_url_post_params",
                self.search_url_post_params(),
            );
        }
        if self.has_suggestions_url_post_params() {
            visitor.visit(
                self,
                "suggestions_url_post_params",
                self.suggestions_url_post_params(),
            );
        }
        if self.has_image_url_post_params() {
            visitor.visit(self, "image_url_post_params", self.image_url_post_params());
        }
        if self.has_new_tab_url() {
            visitor.visit(self, "new_tab_url", self.new_tab_url());
        }
        if self.has_is_active() {
            visitor.visit_enum(self, "is_active", &self.is_active());
        }
        if self.has_starter_pack_id() {
            visitor.visit(self, "starter_pack_id", &self.starter_pack_id());
        }
    }
}

impl VisitProtoFields for SendTabToSelfPush {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_text() {
            visitor.visit(self, "text", self.text());
        }
        visitor.visit(self, "icon", &self.icon);
        if self.has_favicon() {
            visitor.visit(self, "favicon", self.favicon());
        }
        if self.has_destination_url() {
            visitor.visit(self, "destination_url", self.destination_url());
        }
        if self.has_placeholder_title() {
            visitor.visit(self, "placeholder_title", self.placeholder_title());
        }
        if self.has_placeholder_body() {
            visitor.visit(self, "placeholder_body", self.placeholder_body());
        }
        if self.has_entry_unique_guid() {
            visitor.visit(self, "entry_unique_guid", self.entry_unique_guid());
        }
    }
}

impl VisitProtoFields for SendTabToSelfPush_Image {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_alt_text() {
            visitor.visit(self, "alt_text", self.alt_text());
        }
    }
}

impl VisitProtoFields for SendTabToSelfSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_shared_time_usec() {
            visitor.visit(self, "shared_time_usec", &self.shared_time_usec());
        }
        if self.has_device_name() {
            visitor.visit(self, "device_name", self.device_name());
        }
        if self.has_target_device_sync_cache_guid() {
            visitor.visit(
                self,
                "target_device_sync_cache_guid",
                self.target_device_sync_cache_guid(),
            );
        }
        if self.has_opened() {
            visitor.visit(self, "opened", &self.opened());
        }
        if self.has_notification_dismissed() {
            visitor.visit(
                self,
                "notification_dismissed",
                &self.notification_dismissed(),
            );
        }
        if self.has_page_context() {
            visitor.visit(self, "page_context", self.page_context());
        }
        if self.has_encrypted_page_context() {
            visitor.visit(
                self,
                "encrypted_page_context",
                self.encrypted_page_context(),
            );
        }
        visitor.visit(self, "navigation", &self.navigation);
        if self.has_current_navigation_index() {
            visitor.visit(
                self,
                "current_navigation_index",
                &self.current_navigation_index(),
            );
        }
        if self.has_received_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "received_time_windows_epoch_micros",
                &self.received_time_windows_epoch_micros(),
            );
        }
        if self.has_opened_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "opened_time_windows_epoch_micros",
                &self.opened_time_windows_epoch_micros(),
            );
        }
        if self.has_activated_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "activated_time_windows_epoch_micros",
                &self.activated_time_windows_epoch_micros(),
            );
        }
    }
}

impl VisitProtoFields for TextFragmentData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_text_start() {
            visitor.visit(self, "text_start", self.text_start());
        }
        if self.has_text_end() {
            visitor.visit(self, "text_end", self.text_end());
        }
        if self.has_prefix() {
            visitor.visit(self, "prefix", self.prefix());
        }
        if self.has_suffix() {
            visitor.visit(self, "suffix", self.suffix());
        }
    }
}

impl VisitProtoFields for ScrollPosition {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_text_fragment() {
            visitor.visit(self, "text_fragment", self.text_fragment());
        }
    }
}

impl VisitProtoFields for PageContext {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_form_field_info() {
            visitor.visit(self, "form_field_info", self.form_field_info());
        }
        if self.has_scroll_position() {
            visitor.visit(self, "scroll_position", self.scroll_position());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
    }
}

impl VisitProtoFields for FormFieldInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "fields", &self.fields);
    }
}

impl VisitProtoFields for FormField {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id_attribute() {
            visitor.visit(self, "id_attribute", self.id_attribute());
        }
        if self.has_name_attribute() {
            visitor.visit(self, "name_attribute", self.name_attribute());
        }
        if self.has_form_control_type() {
            visitor.visit(self, "form_control_type", self.form_control_type());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
        if self.has_form_signature() {
            visitor.visit(self, "form_signature", &self.form_signature());
        }
        if self.has_field_signature() {
            visitor.visit(self, "field_signature", &self.field_signature());
        }
        visitor.visit(self, "autofill_types", &self.autofill_types);
    }
}

impl VisitProtoFields for SessionHeader {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_session_start_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "session_start_time_unix_epoch_millis",
                &self.session_start_time_unix_epoch_millis(),
            );
        }
        visitor.visit(self, "window", &self.window);
        if self.has_client_name() {
            visitor.visit(self, "client_name", self.client_name());
        }
        if self.has_device_type() {
            visitor.visit_enum(self, "device_type", &self.device_type());
        }
        if self.has_device_form_factor() {
            visitor.visit_enum(self, "device_form_factor", &self.device_form_factor());
        }
    }
}

impl VisitProtoFields for SessionSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_session_tag() {
            visitor.visit(self, "session_tag", self.session_tag());
        }
        if self.has_header() {
            visitor.visit(self, "header", self.header());
        }
        if self.has_tab() {
            visitor.visit(self, "tab", self.tab());
        }
        if self.has_tab_screenshot() {
            visitor.visit(self, "tab_screenshot", self.tab_screenshot());
        }
        if self.has_tab_node_id() {
            visitor.visit(self, "tab_node_id", &self.tab_node_id());
        }
    }
}

impl VisitProtoFields for SessionTab {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_tab_id() {
            visitor.visit(self, "tab_id", &self.tab_id());
        }
        if self.has_window_id() {
            visitor.visit(self, "window_id", &self.window_id());
        }
        if self.has_tab_visual_index() {
            visitor.visit(self, "tab_visual_index", &self.tab_visual_index());
        }
        if self.has_current_navigation_index() {
            visitor.visit(
                self,
                "current_navigation_index",
                &self.current_navigation_index(),
            );
        }
        if self.has_pinned() {
            visitor.visit(self, "pinned", &self.pinned());
        }
        if self.has_extension_app_id() {
            visitor.visit(self, "extension_app_id", self.extension_app_id());
        }
        visitor.visit(self, "navigation", &self.navigation);
        if self.has_favicon() {
            visitor.visit_bytes(self, "favicon", self.favicon());
        }
        if self.has_favicon_type() {
            visitor.visit_enum(self, "favicon_type", &self.favicon_type());
        }
        if self.has_favicon_source() {
            visitor.visit(self, "favicon_source", self.favicon_source());
        }
        visitor.visit(self, "variation_id", &self.variation_id);
        if self.has_browser_type() {
            visitor.visit_enum(self, "browser_type", &self.browser_type());
        }
        if self.has_last_active_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "last_active_time_unix_epoch_millis",
                &self.last_active_time_unix_epoch_millis(),
            );
        }
        if self.has_saved_tab_guid() {
            visitor.visit(self, "saved_tab_guid", self.saved_tab_guid());
        }
    }
}

impl VisitProtoFields for SessionTabScreenshot {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_screenshot_data() {
            visitor.visit_bytes(self, "screenshot_data", self.screenshot_data());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_timestamp_unix_epoch_millis() {
            visitor.visit(
                self,
                "timestamp_unix_epoch_millis",
                &self.timestamp_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for SessionWindow {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_window_id() {
            visitor.visit(self, "window_id", &self.window_id());
        }
        if self.has_selected_tab_index() {
            visitor.visit(self, "selected_tab_index", &self.selected_tab_index());
        }
        visitor.visit(self, "tab", &self.tab);
        if self.has_browser_type() {
            visitor.visit_enum(self, "browser_type", &self.browser_type());
        }
    }
}

impl VisitProtoFields for SharedTabGroup {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_color() {
            visitor.visit_enum(self, "color", &self.color());
        }
        if self.has_originating_tab_group_guid() {
            visitor.visit(
                self,
                "originating_tab_group_guid",
                self.originating_tab_group_guid(),
            );
        }
    }
}

impl VisitProtoFields for SharedTab {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_shared_tab_group_guid() {
            visitor.visit(self, "shared_tab_group_guid", self.shared_tab_group_guid());
        }
        if self.has_unique_position() {
            visitor.visit(self, "unique_position", self.unique_position());
        }
    }
}

impl VisitProtoFields for SharedTabGroupDataSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_tab_group() {
            visitor.visit(self, "tab_group", self.tab_group());
        }
        if self.has_tab() {
            visitor.visit(self, "tab", self.tab());
        }
        if self.has_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "update_time_windows_epoch_micros",
                &self.update_time_windows_epoch_micros(),
            );
        }
    }
}

impl VisitProtoFields for SharingMessageSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_message_id() {
            visitor.visit(self, "message_id", self.message_id());
        }
        if self.has_channel_configuration() {
            visitor.visit(self, "channel_configuration", self.channel_configuration());
        }
        if self.has_payload() {
            visitor.visit_bytes(self, "payload", self.payload());
        }
        if self.has_unencrypted_payload() {
            visitor.visit(self, "unencrypted_payload", self.unencrypted_payload());
        }
    }
}

impl VisitProtoFields for SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_token() {
            visitor.visit(self, "token", self.token());
        }
        if self.has_ttl() {
            visitor.visit(self, "ttl", &self.ttl());
        }
        if self.has_priority() {
            visitor.visit(self, "priority", &self.priority());
        }
    }
}

impl VisitProtoFields for SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_device_token() {
            visitor.visit_bytes(self, "device_token", self.device_token());
        }
        if self.has_channel_type() {
            visitor.visit_enum(self, "channel_type", &self.channel_type());
        }
        if self.has_type_id() {
            visitor.visit(self, "type_id", self.type_id());
        }
        if self.has_representative_target_id() {
            visitor.visit(
                self,
                "representative_target_id",
                self.representative_target_id(),
            );
        }
    }
}

impl VisitProtoFields for SharingMessageSpecifics_ChannelConfiguration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_fcm() {
            visitor.visit(self, "fcm", self.fcm());
        }
        if self.has_server() {
            visitor.visit_bytes(self, "server", self.server());
        }
        if self.has_chime() {
            visitor.visit(self, "chime", self.chime());
        }
    }
}

impl VisitProtoFields for SyncCycleCompletedEventInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_num_server_conflicts() {
            visitor.visit(self, "num_server_conflicts", &self.num_server_conflicts());
        }
        if self.has_num_updates_downloaded() {
            visitor.visit(
                self,
                "num_updates_downloaded",
                &self.num_updates_downloaded(),
            );
        }
        if self.has_caller_info() {
            visitor.visit(self, "caller_info", self.caller_info());
        }
        if self.has_get_updates_origin() {
            visitor.visit_enum(self, "get_updates_origin", &self.get_updates_origin());
        }
    }
}

impl VisitProtoFields for SyncEntity {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id_string() {
            visitor.visit(self, "id_string", self.id_string());
        }
        if self.has_parent_id_string() {
            visitor.visit(self, "parent_id_string", self.parent_id_string());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
        if self.has_mtime() {
            visitor.visit(self, "mtime", &self.mtime());
        }
        if self.has_ctime() {
            visitor.visit(self, "ctime", &self.ctime());
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_non_unique_name() {
            visitor.visit(self, "non_unique_name", self.non_unique_name());
        }
        if self.has_server_defined_unique_tag() {
            visitor.visit(
                self,
                "server_defined_unique_tag",
                self.server_defined_unique_tag(),
            );
        }
        if self.has_unique_position() {
            visitor.visit(self, "unique_position", self.unique_position());
        }
        if self.has_deleted() {
            visitor.visit(self, "deleted", &self.deleted());
        }
        if self.has_originator_cache_guid() {
            visitor.visit(self, "originator_cache_guid", self.originator_cache_guid());
        }
        if self.has_originator_client_item_id() {
            visitor.visit(
                self,
                "originator_client_item_id",
                self.originator_client_item_id(),
            );
        }
        if self.has_specifics() {
            visitor.visit(self, "specifics", self.specifics());
        }
        if self.has_folder() {
            visitor.visit(self, "folder", &self.folder());
        }
        if self.has_client_tag_hash() {
            visitor.visit(self, "client_tag_hash", self.client_tag_hash());
        }
        if self.has_collaboration() {
            visitor.visit(self, "collaboration", self.collaboration());
        }
        if self.has_deletion_origin() {
            visitor.visit(self, "deletion_origin", self.deletion_origin());
        }
        if self.has_attachment() {
            visitor.visit(self, "attachment", self.attachment());
        }
    }
}

impl VisitProtoFields for Attachment {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_temporary_blob_id() {
            visitor.visit(self, "temporary_blob_id", self.temporary_blob_id());
        }
        if self.has_attachment_id() {
            visitor.visit(self, "attachment_id", self.attachment_id());
        }
    }
}

impl VisitProtoFields for SyncEntity_CollaborationMetadata {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_collaboration_id() {
            visitor.visit(self, "collaboration_id", self.collaboration_id());
        }
        if self.has_creation_attribution() {
            visitor.visit(self, "creation_attribution", self.creation_attribution());
        }
        if self.has_last_update_attribution() {
            visitor.visit(
                self,
                "last_update_attribution",
                self.last_update_attribution(),
            );
        }
        visitor.visit(self, "per_field_attributions", &self.per_field_attributions);
    }
}

impl VisitProtoFields for SyncEntity_CollaborationMetadata_Attribution {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_obfuscated_gaia_id() {
            visitor.visit(self, "obfuscated_gaia_id", self.obfuscated_gaia_id());
        }
    }
}

impl VisitProtoFields for SyncEntity_CollaborationMetadata_PerFieldAttribution {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_attribution_name() {
            visitor.visit(self, "attribution_name", self.attribution_name());
        }
        if self.has_last_update_obfuscated_gaia_id() {
            visitor.visit(
                self,
                "last_update_obfuscated_gaia_id",
                self.last_update_obfuscated_gaia_id(),
            );
        }
        if self.has_mtime() {
            visitor.visit(self, "mtime", &self.mtime());
        }
    }
}

impl VisitProtoFields for SyncInvalidationsPayload {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(
            self,
            "data_type_invalidations",
            &self.data_type_invalidations,
        );
        if self.has_hint() {
            visitor.visit_bytes(self, "hint", self.hint());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
        if self.has_server_publish_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "server_publish_time_unix_epoch_millis",
                &self.server_publish_time_unix_epoch_millis(),
            );
        }
        if self.has_server_dispatch_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "server_dispatch_time_unix_epoch_millis",
                &self.server_dispatch_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for SyncInvalidationsPayload_DataTypeInvalidation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_data_type_id() {
            visitor.visit(self, "data_type_id", &self.data_type_id());
        }
    }
}

impl VisitProtoFields for SecurityEventSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_gaia_password_reuse_event() {
            visitor.visit(
                self,
                "gaia_password_reuse_event",
                self.gaia_password_reuse_event(),
            );
        }
        if self.has_event_time_usec() {
            visitor.visit(self, "event_time_usec", &self.event_time_usec());
        }
    }
}

impl VisitProtoFields for GaiaPasswordReuse {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_reuse_detected() {
            visitor.visit(self, "reuse_detected", self.reuse_detected());
        }
        if self.has_reuse_lookup() {
            visitor.visit(self, "reuse_lookup", self.reuse_lookup());
        }
        if self.has_dialog_interaction() {
            visitor.visit(self, "dialog_interaction", self.dialog_interaction());
        }
    }
}

impl VisitProtoFields for GaiaPasswordReuse_PasswordReuseDetected {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_status() {
            visitor.visit(self, "status", self.status());
        }
    }
}

impl VisitProtoFields for GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_enabled() {
            visitor.visit(self, "enabled", &self.enabled());
        }
        if self.has_safe_browsing_reporting_population() {
            visitor.visit_enum(
                self,
                "safe_browsing_reporting_population",
                &self.safe_browsing_reporting_population(),
            );
        }
    }
}

impl VisitProtoFields for GaiaPasswordReuse_PasswordReuseDialogInteraction {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_interaction_result() {
            visitor.visit_enum(self, "interaction_result", &self.interaction_result());
        }
    }
}

impl VisitProtoFields for GaiaPasswordReuse_PasswordReuseLookup {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_lookup_result() {
            visitor.visit_enum(self, "lookup_result", &self.lookup_result());
        }
        if self.has_verdict() {
            visitor.visit_enum(self, "verdict", &self.verdict());
        }
        if self.has_verdict_token() {
            visitor.visit(self, "verdict_token", self.verdict_token());
        }
    }
}

impl VisitProtoFields for UserDisplayInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_email() {
            visitor.visit(self, "email", self.email());
        }
        if self.has_display_name() {
            visitor.visit(self, "display_name", self.display_name());
        }
        if self.has_profile_image_url() {
            visitor.visit(self, "profile_image_url", self.profile_image_url());
        }
    }
}

impl VisitProtoFields for UserInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_user_id() {
            visitor.visit(self, "user_id", self.user_id());
        }
        if self.has_user_display_info() {
            visitor.visit(self, "user_display_info", self.user_display_info());
        }
        if self.has_cross_user_sharing_public_key() {
            visitor.visit(
                self,
                "cross_user_sharing_public_key",
                self.cross_user_sharing_public_key(),
            );
        }
    }
}

impl VisitProtoFields for UserEventSpecifics_GaiaPasswordCaptured {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_event_trigger() {
            visitor.visit_enum(self, "event_trigger", &self.event_trigger());
        }
    }
}

impl VisitProtoFields for UserEventSpecifics_FlocIdComputed {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_floc_id() {
            visitor.visit(self, "floc_id", &self.floc_id());
        }
    }
}

impl VisitProtoFields for Timestamp {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "seconds", &self.seconds);
        visitor.visit(self, "nanos", &self.nanos);
    }
}

impl VisitProtoFields for TabContextContainerAccessToken_Payload {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_deprecated_container_key() {
            visitor.visit(
                self,
                "deprecated_container_key",
                self.deprecated_container_key(),
            );
        }
        if self.has_obfuscated_gaia_id() {
            visitor.visit(self, "obfuscated_gaia_id", self.obfuscated_gaia_id());
        }
        if self.has_container_id() {
            visitor.visit(self, "container_id", self.container_id());
        }
        if self.has_container_key() {
            visitor.visit_secret(self, "container_key", self.container_key());
        }
    }
}

impl VisitProtoFields for TabContextContainerAccessToken {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_encrypted_payload() {
            visitor.visit_bytes(self, "encrypted_payload", self.encrypted_payload());
        }
        if self.has_expire_time() {
            visitor.visit(self, "expire_time", self.expire_time());
        }
    }
}

impl VisitProtoFields for TabNavigation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_virtual_url() {
            visitor.visit(self, "virtual_url", self.virtual_url());
        }
        if self.has_referrer() {
            visitor.visit(self, "referrer", self.referrer());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_page_transition() {
            visitor.visit_enum(self, "page_transition", &self.page_transition());
        }
        if self.has_redirect_type() {
            visitor.visit_enum(self, "redirect_type", &self.redirect_type());
        }
        if self.has_unique_id() {
            visitor.visit(self, "unique_id", &self.unique_id());
        }
        if self.has_timestamp_msec() {
            visitor.visit(self, "timestamp_msec", &self.timestamp_msec());
        }
        if self.has_navigation_forward_back() {
            visitor.visit(
                self,
                "navigation_forward_back",
                &self.navigation_forward_back(),
            );
        }
        if self.has_navigation_from_address_bar() {
            visitor.visit(
                self,
                "navigation_from_address_bar",
                &self.navigation_from_address_bar(),
            );
        }
        if self.has_navigation_home_page() {
            visitor.visit(self, "navigation_home_page", &self.navigation_home_page());
        }
        if self.has_global_id() {
            visitor.visit(self, "global_id", &self.global_id());
        }
        if self.has_favicon_url() {
            visitor.visit(self, "favicon_url", self.favicon_url());
        }
        if self.has_blocked_state() {
            visitor.visit_enum(self, "blocked_state", &self.blocked_state());
        }
        if self.has_http_status_code() {
            visitor.visit(self, "http_status_code", &self.http_status_code());
        }
        if self.has_obsolete_referrer_policy() {
            visitor.visit(
                self,
                "obsolete_referrer_policy",
                &self.obsolete_referrer_policy(),
            );
        }
        if self.has_is_restored() {
            visitor.visit(self, "is_restored", &self.is_restored());
        }
        visitor.visit(self, "navigation_redirect", &self.navigation_redirect);
        if self.has_last_navigation_redirect_url() {
            visitor.visit(
                self,
                "last_navigation_redirect_url",
                self.last_navigation_redirect_url(),
            );
        }
        if self.has_correct_referrer_policy() {
            visitor.visit(
                self,
                "correct_referrer_policy",
                &self.correct_referrer_policy(),
            );
        }
        if self.has_page_language() {
            visitor.visit(self, "page_language", self.page_language());
        }
        if self.has_password_state() {
            visitor.visit_enum(self, "password_state", &self.password_state());
        }
        if self.has_task_id() {
            visitor.visit(self, "task_id", &self.task_id());
        }
        visitor.visit(self, "ancestor_task_id", &self.ancestor_task_id);
        if self.has_replaced_navigation() {
            visitor.visit(self, "replaced_navigation", self.replaced_navigation());
        }
    }
}

impl VisitProtoFields for ThemeSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_use_custom_theme() {
            visitor.visit(self, "use_custom_theme", &self.use_custom_theme());
        }
        if self.has_use_system_theme_by_default() {
            visitor.visit(
                self,
                "use_system_theme_by_default",
                &self.use_system_theme_by_default(),
            );
        }
        if self.has_custom_theme_name() {
            visitor.visit(self, "custom_theme_name", self.custom_theme_name());
        }
        if self.has_custom_theme_id() {
            visitor.visit(self, "custom_theme_id", self.custom_theme_id());
        }
        if self.has_custom_theme_update_url() {
            visitor.visit(
                self,
                "custom_theme_update_url",
                self.custom_theme_update_url(),
            );
        }
        if self.has_autogenerated_color_theme() {
            visitor.visit(
                self,
                "autogenerated_color_theme",
                self.autogenerated_color_theme(),
            );
        }
        if self.has_user_color_theme() {
            visitor.visit(self, "user_color_theme", self.user_color_theme());
        }
        if self.has_grayscale_theme_enabled() {
            visitor.visit(
                self,
                "grayscale_theme_enabled",
                self.grayscale_theme_enabled(),
            );
        }
        if self.has_browser_color_scheme() {
            visitor.visit_enum(self, "browser_color_scheme", &self.browser_color_scheme());
        }
        if self.has_ntp_background() {
            visitor.visit(self, "ntp_background", self.ntp_background());
        }
    }
}

impl VisitProtoFields for ThemeSpecifics_AutogeneratedColorTheme {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_color() {
            visitor.visit(self, "color", &self.color());
        }
    }
}

impl VisitProtoFields for ThemeAndroidSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_use_custom_theme() {
            visitor.visit(self, "use_custom_theme", &self.use_custom_theme());
        }
        if self.has_ntp_background() {
            visitor.visit(self, "ntp_background", self.ntp_background());
        }
        if self.has_user_color_theme() {
            visitor.visit(self, "user_color_theme", self.user_color_theme());
        }
        if self.has_chrome_color_info() {
            visitor.visit(self, "chrome_color_info", self.chrome_color_info());
        }
    }
}

impl VisitProtoFields for ChromeColorInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_theme_color_id() {
            visitor.visit(self, "theme_color_id", &self.theme_color_id());
        }
        if self.has_last_daily_update_timestamp_unix_epoch_millis() {
            visitor.visit(
                self,
                "last_daily_update_timestamp_unix_epoch_millis",
                &self.last_daily_update_timestamp_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for ThemeIosSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_user_color_theme() {
            visitor.visit(self, "user_color_theme", self.user_color_theme());
        }
        if self.has_ntp_background() {
            visitor.visit(self, "ntp_background", self.ntp_background());
        }
    }
}

impl VisitProtoFields for UserColorTheme {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_color() {
            visitor.visit(self, "color", &self.color());
        }
        if self.has_browser_color_variant() {
            visitor.visit_enum(self, "browser_color_variant", &self.browser_color_variant());
        }
    }
}

impl VisitProtoFields for ThemeSpecifics_Empty {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, _visitor: &mut V) {}
}

impl VisitProtoFields for NtpCustomBackground {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_attribution_line_1() {
            visitor.visit(self, "attribution_line_1", self.attribution_line_1());
        }
        if self.has_attribution_line_2() {
            visitor.visit(self, "attribution_line_2", self.attribution_line_2());
        }
        if self.has_attribution_action_url() {
            visitor.visit(
                self,
                "attribution_action_url",
                self.attribution_action_url(),
            );
        }
        if self.has_collection_id() {
            visitor.visit(self, "collection_id", self.collection_id());
        }
        if self.has_resume_token() {
            visitor.visit(self, "resume_token", self.resume_token());
        }
        if self.has_refresh_timestamp_unix_epoch_seconds() {
            visitor.visit(
                self,
                "refresh_timestamp_unix_epoch_seconds",
                &self.refresh_timestamp_unix_epoch_seconds(),
            );
        }
        if self.has_main_color() {
            visitor.visit(self, "main_color", &self.main_color());
        }
    }
}

impl VisitProtoFields for TimeRangeDirective {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_start_time_usec() {
            visitor.visit(self, "start_time_usec", &self.start_time_usec());
        }
        if self.has_end_time_usec() {
            visitor.visit(self, "end_time_usec", &self.end_time_usec());
        }
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
    }
}

impl VisitProtoFields for UrlDirective {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_end_time_usec() {
            visitor.visit(self, "end_time_usec", &self.end_time_usec());
        }
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
    }
}

impl VisitProtoFields for TypeHint {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_data_type_id() {
            visitor.visit(self, "data_type_id", &self.data_type_id());
        }
        if self.has_has_valid_hint() {
            visitor.visit(self, "has_valid_hint", &self.has_valid_hint());
        }
    }
}

impl VisitProtoFields for TypedUrlSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_hidden() {
            visitor.visit(self, "hidden", &self.hidden());
        }
        visitor.visit(self, "visits", &self.visits);
        visitor.visit(self, "visit_transitions", &self.visit_transitions);
    }
}

impl VisitProtoFields for UnencryptedSharingMessage {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_sender_guid() {
            visitor.visit(self, "sender_guid", self.sender_guid());
        }
        if self.has_sender_device_name() {
            visitor.visit(self, "sender_device_name", self.sender_device_name());
        }
    }
}

impl VisitProtoFields for UniquePosition {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_value() {
            visitor.visit_bytes(self, "value", self.value());
        }
        if self.has_compressed_value() {
            visitor.visit_bytes(self, "compressed_value", self.compressed_value());
        }
        if self.has_uncompressed_length() {
            visitor.visit(self, "uncompressed_length", &self.uncompressed_length());
        }
        if self.has_custom_compressed_v1() {
            visitor.visit_bytes(self, "custom_compressed_v1", self.custom_compressed_v1());
        }
    }
}

impl VisitProtoFields for UserConsentSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_locale() {
            visitor.visit(self, "locale", self.locale());
        }
        if self.has_client_consent_time_usec() {
            visitor.visit(
                self,
                "client_consent_time_usec",
                &self.client_consent_time_usec(),
            );
        }
        if self.has_session_id() {
            visitor.visit(self, "session_id", self.session_id());
        }
        if self.has_obfuscated_gaia_id() {
            visitor.visit(self, "obfuscated_gaia_id", self.obfuscated_gaia_id());
        }
        if self.has_sync_consent() {
            visitor.visit(self, "sync_consent", self.sync_consent());
        }
        if self.has_arc_backup_and_restore_consent() {
            visitor.visit(
                self,
                "arc_backup_and_restore_consent",
                self.arc_backup_and_restore_consent(),
            );
        }
        if self.has_arc_location_service_consent() {
            visitor.visit(
                self,
                "arc_location_service_consent",
                self.arc_location_service_consent(),
            );
        }
        if self.has_arc_play_terms_of_service_consent() {
            visitor.visit(
                self,
                "arc_play_terms_of_service_consent",
                self.arc_play_terms_of_service_consent(),
            );
        }
        if self.has_assistant_activity_control_consent() {
            visitor.visit(
                self,
                "assistant_activity_control_consent",
                self.assistant_activity_control_consent(),
            );
        }
        if self.has_account_passwords_consent() {
            visitor.visit(
                self,
                "account_passwords_consent",
                self.account_passwords_consent(),
            );
        }
        if self.has_recorder_speaker_label_consent() {
            visitor.visit(
                self,
                "recorder_speaker_label_consent",
                self.recorder_speaker_label_consent(),
            );
        }
        if self.has_wallet_private_pass_consent() {
            visitor.visit(
                self,
                "wallet_private_pass_consent",
                self.wallet_private_pass_consent(),
            );
        }
    }
}

impl VisitProtoFields for UserConsentSpecifics_SessionId {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_most_significant_uuid_bits() {
            visitor.visit(
                self,
                "most_significant_uuid_bits",
                &self.most_significant_uuid_bits(),
            );
        }
        if self.has_least_significant_uuid_bits() {
            visitor.visit(
                self,
                "least_significant_uuid_bits",
                &self.least_significant_uuid_bits(),
            );
        }
    }
}

impl VisitProtoFields for UserConsentTypes_ArcBackupAndRestoreConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_ArcGoogleLocationServiceConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_ArcPlayTermsOfServiceConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_play_terms_of_service_text_length() {
            visitor.visit(
                self,
                "play_terms_of_service_text_length",
                &self.play_terms_of_service_text_length(),
            );
        }
        if self.has_play_terms_of_service_hash() {
            visitor.visit(
                self,
                "play_terms_of_service_hash",
                self.play_terms_of_service_hash(),
            );
        }
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_AssistantActivityControlConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_ui_audit_key() {
            visitor.visit(self, "ui_audit_key", self.ui_audit_key());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
        if self.has_setting_type() {
            visitor.visit_enum(self, "setting_type", &self.setting_type());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_SyncConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_UnifiedConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_AccountPasswordsConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_RecorderSpeakerLabelConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
    }
}

impl VisitProtoFields for UserConsentTypes_WalletPrivatePassConsent {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "description_grd_ids", &self.description_grd_ids);
        if self.has_confirmation_grd_id() {
            visitor.visit(self, "confirmation_grd_id", &self.confirmation_grd_id());
        }
    }
}

impl VisitProtoFields for UserEventSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_event_time_usec() {
            visitor.visit(self, "event_time_usec", &self.event_time_usec());
        }
        if self.has_navigation_id() {
            visitor.visit(self, "navigation_id", &self.navigation_id());
        }
        if self.has_session_id() {
            visitor.visit(self, "session_id", &self.session_id());
        }
        if self.has_test_event() {
            visitor.visit(self, "test_event", self.test_event());
        }
        if self.has_gaia_password_reuse_event() {
            visitor.visit(
                self,
                "gaia_password_reuse_event",
                self.gaia_password_reuse_event(),
            );
        }
        if self.has_gaia_password_captured_event() {
            visitor.visit(
                self,
                "gaia_password_captured_event",
                self.gaia_password_captured_event(),
            );
        }
        if self.has_floc_id_computed_event() {
            visitor.visit(
                self,
                "floc_id_computed_event",
                self.floc_id_computed_event(),
            );
        }
    }
}

impl VisitProtoFields for UserEventSpecifics_Test {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, _visitor: &mut V) {}
}

impl VisitProtoFields for CloudTokenData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_suffix() {
            visitor.visit(self, "suffix", self.suffix());
        }
        if self.has_exp_month() {
            visitor.visit(self, "exp_month", &self.exp_month());
        }
        if self.has_exp_year() {
            visitor.visit(self, "exp_year", &self.exp_year());
        }
        if self.has_art_fife_url() {
            visitor.visit(self, "art_fife_url", self.art_fife_url());
        }
        if self.has_instrument_token() {
            visitor.visit(self, "instrument_token", self.instrument_token());
        }
    }
}

impl VisitProtoFields for PaymentInstrument {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "supported_rails", &self.supported_rails);
        if self.has_display_icon_url() {
            visitor.visit(self, "display_icon_url", self.display_icon_url());
        }
        if self.has_instrument_id() {
            visitor.visit(self, "instrument_id", &self.instrument_id());
        }
        if self.has_bank_account() {
            visitor.visit(self, "bank_account", self.bank_account());
        }
        if self.has_nickname() {
            visitor.visit(self, "nickname", self.nickname());
        }
        if self.has_iban() {
            visitor.visit(self, "iban", self.iban());
        }
        if self.has_ewallet_details() {
            visitor.visit(self, "ewallet_details", self.ewallet_details());
        }
        if self.has_device_details() {
            visitor.visit(self, "device_details", self.device_details());
        }
        if self.has_bnpl_issuer_details() {
            visitor.visit(self, "bnpl_issuer_details", self.bnpl_issuer_details());
        }
        visitor.visit(self, "action_required", &self.action_required);
    }
}

impl VisitProtoFields for PaymentInstrumentCreationOption {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_buy_now_pay_later_option() {
            visitor.visit(
                self,
                "buy_now_pay_later_option",
                self.buy_now_pay_later_option(),
            );
        }
        if self.has_ewallet_creation_option() {
            visitor.visit(
                self,
                "ewallet_creation_option",
                self.ewallet_creation_option(),
            );
        }
        if self.has_pix_creation_option() {
            visitor.visit(self, "pix_creation_option", self.pix_creation_option());
        }
    }
}

impl VisitProtoFields for EwalletCreationOption {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_issuer_id() {
            visitor.visit(self, "issuer_id", self.issuer_id());
        }
        if self.has_issuer_display_name() {
            visitor.visit(self, "issuer_display_name", self.issuer_display_name());
        }
        visitor.visit(
            self,
            "supported_payment_link_uris",
            &self.supported_payment_link_uris,
        );
    }
}

impl VisitProtoFields for PixCreationOption {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, _visitor: &mut V) {}
}

impl VisitProtoFields for BankAccountDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_bank_name() {
            visitor.visit(self, "bank_name", self.bank_name());
        }
        if self.has_account_number_suffix() {
            visitor.visit(self, "account_number_suffix", self.account_number_suffix());
        }
        if self.has_account_type() {
            visitor.visit_enum(self, "account_type", &self.account_type());
        }
    }
}

impl VisitProtoFields for EwalletDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_ewallet_name() {
            visitor.visit(self, "ewallet_name", self.ewallet_name());
        }
        if self.has_account_display_name() {
            visitor.visit(self, "account_display_name", self.account_display_name());
        }
        visitor.visit(
            self,
            "supported_payment_link_uris",
            &self.supported_payment_link_uris,
        );
    }
}

impl VisitProtoFields for DeviceDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_is_fido_enrolled() {
            visitor.visit(self, "is_fido_enrolled", &self.is_fido_enrolled());
        }
    }
}

impl VisitProtoFields for CardBenefit {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_benefit_id() {
            visitor.visit(self, "benefit_id", self.benefit_id());
        }
        if self.has_benefit_description() {
            visitor.visit(self, "benefit_description", self.benefit_description());
        }
        if self.has_start_time_unix_epoch_milliseconds() {
            visitor.visit(
                self,
                "start_time_unix_epoch_milliseconds",
                &self.start_time_unix_epoch_milliseconds(),
            );
        }
        if self.has_end_time_unix_epoch_milliseconds() {
            visitor.visit(
                self,
                "end_time_unix_epoch_milliseconds",
                &self.end_time_unix_epoch_milliseconds(),
            );
        }
        if self.has_flat_rate_benefit() {
            visitor.visit(self, "flat_rate_benefit", self.flat_rate_benefit());
        }
        if self.has_category_benefit() {
            visitor.visit(self, "category_benefit", self.category_benefit());
        }
        if self.has_merchant_benefit() {
            visitor.visit(self, "merchant_benefit", self.merchant_benefit());
        }
    }
}

impl VisitProtoFields for CardBenefit_FlatRateBenefit {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, _visitor: &mut V) {}
}

impl VisitProtoFields for CardBenefit_CategoryBenefit {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_category_benefit_type() {
            visitor.visit_enum(self, "category_benefit_type", &self.category_benefit_type());
        }
    }
}

impl VisitProtoFields for CardBenefit_MerchantBenefit {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "merchant_domain", &self.merchant_domain);
    }
}

impl VisitProtoFields for CardIssuer {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_issuer() {
            visitor.visit_enum(self, "issuer", &self.issuer());
        }
        if self.has_issuer_id() {
            visitor.visit(self, "issuer_id", self.issuer_id());
        }
    }
}

impl VisitProtoFields for WalletMaskedCreditCard {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_status() {
            visitor.visit_enum(self, "status", &self.status());
        }
        if self.has_name_on_card() {
            visitor.visit(self, "name_on_card", self.name_on_card());
        }
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_last_four() {
            visitor.visit(self, "last_four", self.last_four());
        }
        if self.has_exp_month() {
            visitor.visit(self, "exp_month", &self.exp_month());
        }
        if self.has_exp_year() {
            visitor.visit(self, "exp_year", &self.exp_year());
        }
        if self.has_billing_address_id() {
            visitor.visit(self, "billing_address_id", self.billing_address_id());
        }
        if self.has_bank_name() {
            visitor.visit(self, "bank_name", self.bank_name());
        }
        if self.has_nickname() {
            visitor.visit(self, "nickname", self.nickname());
        }
        if self.has_card_issuer() {
            visitor.visit(self, "card_issuer", self.card_issuer());
        }
        if self.has_instrument_id() {
            visitor.visit(self, "instrument_id", &self.instrument_id());
        }
        if self.has_virtual_card_enrollment_state() {
            visitor.visit_enum(
                self,
                "virtual_card_enrollment_state",
                &self.virtual_card_enrollment_state(),
            );
        }
        if self.has_card_art_url() {
            visitor.visit(self, "card_art_url", self.card_art_url());
        }
        if self.has_product_description() {
            visitor.visit(self, "product_description", self.product_description());
        }
        if self.has_virtual_card_enrollment_type() {
            visitor.visit_enum(
                self,
                "virtual_card_enrollment_type",
                &self.virtual_card_enrollment_type(),
            );
        }
        visitor.visit(self, "card_benefit", &self.card_benefit);
        if self.has_product_terms_url() {
            visitor.visit(self, "product_terms_url", self.product_terms_url());
        }
        if self.has_card_info_retrieval_enrollment_state() {
            visitor.visit_enum(
                self,
                "card_info_retrieval_enrollment_state",
                &self.card_info_retrieval_enrollment_state(),
            );
        }
        if self.has_card_benefit_source() {
            visitor.visit_enum(self, "card_benefit_source", &self.card_benefit_source());
        }
        if self.has_card_creation_source() {
            visitor.visit_enum(self, "card_creation_source", &self.card_creation_source());
        }
    }
}

impl VisitProtoFields for WalletMetadataSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_use_count() {
            visitor.visit(self, "use_count", &self.use_count());
        }
        if self.has_use_date() {
            visitor.visit(self, "use_date", &self.use_date());
        }
        if self.has_card_billing_address_id() {
            visitor.visit(
                self,
                "card_billing_address_id",
                self.card_billing_address_id(),
            );
        }
        if self.has_address_has_converted() {
            visitor.visit(self, "address_has_converted", &self.address_has_converted());
        }
    }
}

impl VisitProtoFields for WalletPostalAddress {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_recipient_name() {
            visitor.visit(self, "recipient_name", self.recipient_name());
        }
        if self.has_company_name() {
            visitor.visit(self, "company_name", self.company_name());
        }
        visitor.visit(self, "street_address", &self.street_address);
        if self.has_address_1() {
            visitor.visit(self, "address_1", self.address_1());
        }
        if self.has_address_2() {
            visitor.visit(self, "address_2", self.address_2());
        }
        if self.has_address_3() {
            visitor.visit(self, "address_3", self.address_3());
        }
        if self.has_address_4() {
            visitor.visit(self, "address_4", self.address_4());
        }
        if self.has_postal_code() {
            visitor.visit(self, "postal_code", self.postal_code());
        }
        if self.has_sorting_code() {
            visitor.visit(self, "sorting_code", self.sorting_code());
        }
        if self.has_country_code() {
            visitor.visit(self, "country_code", self.country_code());
        }
        if self.has_phone_number() {
            visitor.visit(self, "phone_number", self.phone_number());
        }
        if self.has_language_code() {
            visitor.visit(self, "language_code", self.language_code());
        }
    }
}

impl VisitProtoFields for PaymentsCustomerData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
    }
}

impl VisitProtoFields for WalletCreditCardCloudTokenData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_card_id() {
            visitor.visit(self, "masked_card_id", self.masked_card_id());
        }
        if self.has_suffix() {
            visitor.visit(self, "suffix", self.suffix());
        }
        if self.has_exp_month() {
            visitor.visit(self, "exp_month", &self.exp_month());
        }
        if self.has_exp_year() {
            visitor.visit(self, "exp_year", &self.exp_year());
        }
        if self.has_art_fife_url() {
            visitor.visit(self, "art_fife_url", self.art_fife_url());
        }
        if self.has_instrument_token() {
            visitor.visit(self, "instrument_token", self.instrument_token());
        }
    }
}

impl VisitProtoFields for WalletMaskedIban {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_instrument_id() {
            visitor.visit(self, "instrument_id", self.instrument_id());
        }
        if self.has_prefix() {
            visitor.visit(self, "prefix", self.prefix());
        }
        if self.has_suffix() {
            visitor.visit(self, "suffix", self.suffix());
        }
        if self.has_length() {
            visitor.visit(self, "length", &self.length());
        }
        if self.has_nickname() {
            visitor.visit(self, "nickname", self.nickname());
        }
    }
}

impl VisitProtoFields for WebAppIconInfo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_size_in_px() {
            visitor.visit(self, "size_in_px", &self.size_in_px());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_purpose() {
            visitor.visit_enum(self, "purpose", &self.purpose());
        }
    }
}

impl VisitProtoFields for WebAppSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_start_url() {
            visitor.visit(self, "start_url", self.start_url());
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_user_display_mode_default() {
            visitor.visit_enum(
                self,
                "user_display_mode_default",
                &self.user_display_mode_default(),
            );
        }
        if self.has_theme_color() {
            visitor.visit(self, "theme_color", &self.theme_color());
        }
        if self.has_scope() {
            visitor.visit(self, "scope", self.scope());
        }
        visitor.visit(self, "icon_infos", &self.icon_infos);
        if self.has_user_page_ordinal() {
            visitor.visit(self, "user_page_ordinal", self.user_page_ordinal());
        }
        if self.has_user_launch_ordinal() {
            visitor.visit(self, "user_launch_ordinal", self.user_launch_ordinal());
        }
        if self.has_relative_manifest_id() {
            visitor.visit(self, "relative_manifest_id", self.relative_manifest_id());
        }
        if self.has_user_display_mode_cros() {
            visitor.visit_enum(
                self,
                "user_display_mode_cros",
                &self.user_display_mode_cros(),
            );
        }
        visitor.visit(self, "trusted_icons", &self.trusted_icons);
        if self.has_migrated_from_manifest_id() {
            visitor.visit(
                self,
                "migrated_from_manifest_id",
                self.migrated_from_manifest_id(),
            );
        }
    }
}

impl VisitProtoFields for WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_http_proxy_url() {
            visitor.visit(self, "http_proxy_url", self.http_proxy_url());
        }
        if self.has_http_proxy_port() {
            visitor.visit(self, "http_proxy_port", &self.http_proxy_port());
        }
        if self.has_secure_http_proxy_url() {
            visitor.visit(self, "secure_http_proxy_url", self.secure_http_proxy_url());
        }
        if self.has_secure_http_proxy_port() {
            visitor.visit(
                self,
                "secure_http_proxy_port",
                &self.secure_http_proxy_port(),
            );
        }
        if self.has_socks_host_url() {
            visitor.visit(self, "socks_host_url", self.socks_host_url());
        }
        if self.has_socks_host_port() {
            visitor.visit(self, "socks_host_port", &self.socks_host_port());
        }
        visitor.visit(self, "excluded_domains", &self.excluded_domains);
    }
}

impl VisitProtoFields for WifiConfigurationSpecifics_ProxyConfiguration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_proxy_option() {
            visitor.visit_enum(self, "proxy_option", &self.proxy_option());
        }
        if self.has_autoconfiguration_url() {
            visitor.visit(self, "autoconfiguration_url", self.autoconfiguration_url());
        }
        if self.has_manual_proxy_configuration() {
            visitor.visit(
                self,
                "manual_proxy_configuration",
                self.manual_proxy_configuration(),
            );
        }
    }
}

impl VisitProtoFields for WifiConfigurationSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_hex_ssid() {
            visitor.visit_bytes(self, "hex_ssid", self.hex_ssid());
        }
        if self.has_security_type() {
            visitor.visit_enum(self, "security_type", &self.security_type());
        }
        if self.has_passphrase() {
            visitor.visit_secret(self, "passphrase", self.passphrase());
        }
        if self.has_automatically_connect() {
            visitor.visit_enum(self, "automatically_connect", &self.automatically_connect());
        }
        if self.has_is_preferred() {
            visitor.visit_enum(self, "is_preferred", &self.is_preferred());
        }
        if self.has_proxy_configuration() {
            visitor.visit(self, "proxy_configuration", self.proxy_configuration());
        }
        visitor.visit(self, "custom_dns", &self.custom_dns);
        if self.has_last_connected_timestamp() {
            visitor.visit(
                self,
                "last_connected_timestamp",
                &self.last_connected_timestamp(),
            );
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_created_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "created_time_windows_epoch_micros",
                &self.created_time_windows_epoch_micros(),
            );
        }
        if self.has_updated_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "updated_time_windows_epoch_micros",
                &self.updated_time_windows_epoch_micros(),
            );
        }
        if self.has_desk() {
            visitor.visit(self, "desk", self.desk());
        }
        if self.has_desk_type() {
            visitor.visit_enum(self, "desk_type", &self.desk_type());
        }
        if self.has_client_cache_guid() {
            visitor.visit(self, "client_cache_guid", self.client_cache_guid());
        }
        if self.has_device_form_factor() {
            visitor.visit_enum(self, "device_form_factor", &self.device_form_factor());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_App {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_window_bound() {
            visitor.visit(self, "window_bound", self.window_bound());
        }
        if self.has_window_state() {
            visitor.visit_enum(self, "window_state", &self.window_state());
        }
        if self.has_z_index() {
            visitor.visit(self, "z_index", &self.z_index());
        }
        if self.has_app() {
            visitor.visit(self, "app", self.app());
        }
        if self.has_window_id() {
            visitor.visit(self, "window_id", &self.window_id());
        }
        if self.has_display_id() {
            visitor.visit(self, "display_id", &self.display_id());
        }
        if self.has_pre_minimized_window_state() {
            visitor.visit_enum(
                self,
                "pre_minimized_window_state",
                &self.pre_minimized_window_state(),
            );
        }
        if self.has_snap_percentage() {
            visitor.visit(self, "snap_percentage", &self.snap_percentage());
        }
        if self.has_container() {
            visitor.visit_enum(self, "container", &self.container());
        }
        if self.has_disposition() {
            visitor.visit_enum(self, "disposition", &self.disposition());
        }
        if self.has_app_name() {
            visitor.visit(self, "app_name", self.app_name());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_override_url() {
            visitor.visit(self, "override_url", self.override_url());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_AppOneOf {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_browser_app_window() {
            visitor.visit(self, "browser_app_window", self.browser_app_window());
        }
        if self.has_chrome_app() {
            visitor.visit(self, "chrome_app", self.chrome_app());
        }
        if self.has_progress_web_app() {
            visitor.visit(self, "progress_web_app", self.progress_web_app());
        }
        if self.has_arc_app() {
            visitor.visit(self, "arc_app", self.arc_app());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_BrowserAppWindow {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "tabs", &self.tabs);
        if self.has_active_tab_index() {
            visitor.visit(self, "active_tab_index", &self.active_tab_index());
        }
        if self.has_show_as_app() {
            visitor.visit(self, "show_as_app", &self.show_as_app());
        }
        visitor.visit(self, "tab_groups", &self.tab_groups);
        if self.has_first_non_pinned_tab_index() {
            visitor.visit(
                self,
                "first_non_pinned_tab_index",
                &self.first_non_pinned_tab_index(),
            );
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_ChromeApp {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_Desk {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "apps", &self.apps);
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_ProgressiveWebApp {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_WindowBound {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_top() {
            visitor.visit(self, "top", &self.top());
        }
        if self.has_left() {
            visitor.visit(self, "left", &self.left());
        }
        if self.has_width() {
            visitor.visit(self, "width", &self.width());
        }
        if self.has_height() {
            visitor.visit(self, "height", &self.height());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_ArcApp {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_app_id() {
            visitor.visit(self, "app_id", self.app_id());
        }
        if self.has_minimum_size() {
            visitor.visit(self, "minimum_size", self.minimum_size());
        }
        if self.has_maximum_size() {
            visitor.visit(self, "maximum_size", self.maximum_size());
        }
        if self.has_bounds_in_root() {
            visitor.visit(self, "bounds_in_root", self.bounds_in_root());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_ArcApp_WindowSize {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_width() {
            visitor.visit(self, "width", &self.width());
        }
        if self.has_height() {
            visitor.visit(self, "height", &self.height());
        }
    }
}

impl VisitProtoFields for WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_first_index() {
            visitor.visit(self, "first_index", &self.first_index());
        }
        if self.has_last_index() {
            visitor.visit(self, "last_index", &self.last_index());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_color() {
            visitor.visit_enum(self, "color", &self.color());
        }
        if self.has_is_collapsed() {
            visitor.visit(self, "is_collapsed", &self.is_collapsed());
        }
    }
}

impl VisitProtoFields for AutofillValuableSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_is_editable() {
            visitor.visit(self, "is_editable", &self.is_editable());
        }
        if self.has_loyalty_card() {
            visitor.visit(self, "loyalty_card", self.loyalty_card());
        }
        if self.has_vehicle_registration() {
            visitor.visit(self, "vehicle_registration", self.vehicle_registration());
        }
        if self.has_flight_reservation() {
            visitor.visit(self, "flight_reservation", self.flight_reservation());
        }
        if self.has_passport() {
            visitor.visit(self, "passport", self.passport());
        }
        if self.has_driver_license() {
            visitor.visit(self, "driver_license", self.driver_license());
        }
        if self.has_national_id_card() {
            visitor.visit(self, "national_id_card", self.national_id_card());
        }
        if self.has_redress_number() {
            visitor.visit(self, "redress_number", self.redress_number());
        }
        if self.has_known_traveler_number() {
            visitor.visit(self, "known_traveler_number", self.known_traveler_number());
        }
        if self.has_serialized_chrome_valuables_metadata() {
            visitor.visit(
                self,
                "serialized_chrome_valuables_metadata",
                self.serialized_chrome_valuables_metadata(),
            );
        }
        if self.has_event_ticket() {
            visitor.visit(self, "event_ticket", self.event_ticket());
        }
        if self.has_transit_pass() {
            visitor.visit(self, "transit_pass", self.transit_pass());
        }
        if self.has_offer() {
            visitor.visit(self, "offer", self.offer());
        }
        if self.has_order() {
            visitor.visit(self, "order", self.order());
        }
        if self.has_shipment() {
            visitor.visit(self, "shipment", self.shipment());
        }
        if self.has_pass_view_url() {
            visitor.visit(self, "pass_view_url", self.pass_view_url());
        }
        if self.has_legal_message_token() {
            visitor.visit_bytes(self, "legal_message_token", self.legal_message_token());
        }
    }
}

impl VisitProtoFields for Any {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_type_url() {
            visitor.visit(self, "type_url", self.type_url());
        }
        if self.has_value() {
            visitor.visit_bytes(self, "value", self.value());
        }
    }
}

impl VisitProtoFields for NaiveDate {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_day() {
            visitor.visit(self, "day", &self.day());
        }
        if self.has_month() {
            visitor.visit(self, "month", &self.month());
        }
        if self.has_year() {
            visitor.visit(self, "year", &self.year());
        }
    }
}

impl VisitProtoFields for LoyaltyCard {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_merchant_name() {
            visitor.visit(self, "merchant_name", self.merchant_name());
        }
        if self.has_program_name() {
            visitor.visit(self, "program_name", self.program_name());
        }
        if self.has_program_logo() {
            visitor.visit(self, "program_logo", self.program_logo());
        }
        if self.has_loyalty_card_number() {
            visitor.visit(self, "loyalty_card_number", self.loyalty_card_number());
        }
        visitor.visit(self, "merchant_domains", &self.merchant_domains);
    }
}

impl VisitProtoFields for VehicleRegistration {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_vehicle_make() {
            visitor.visit(self, "vehicle_make", self.vehicle_make());
        }
        if self.has_vehicle_model() {
            visitor.visit(self, "vehicle_model", self.vehicle_model());
        }
        if self.has_vehicle_year() {
            visitor.visit(self, "vehicle_year", self.vehicle_year());
        }
        if self.has_vehicle_identification_number() {
            visitor.visit(
                self,
                "vehicle_identification_number",
                self.vehicle_identification_number(),
            );
        }
        if self.has_vehicle_license_plate() {
            visitor.visit(self, "vehicle_license_plate", self.vehicle_license_plate());
        }
        if self.has_license_plate_region() {
            visitor.visit(self, "license_plate_region", self.license_plate_region());
        }
        if self.has_license_plate_country() {
            visitor.visit(self, "license_plate_country", self.license_plate_country());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
        if self.has_issuer_name() {
            visitor.visit(self, "issuer_name", self.issuer_name());
        }
        if self.has_issue_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "issue_date_unix_epoch_micros",
                &self.issue_date_unix_epoch_micros(),
            );
        }
        if self.has_expiration_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "expiration_date_unix_epoch_micros",
                &self.expiration_date_unix_epoch_micros(),
            );
        }
        if self.has_logo_url() {
            visitor.visit(self, "logo_url", self.logo_url());
        }
        if self.has_owner_address() {
            visitor.visit(self, "owner_address", self.owner_address());
        }
    }
}

impl VisitProtoFields for FlightReservation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_flight_number() {
            visitor.visit(self, "flight_number", self.flight_number());
        }
        if self.has_flight_ticket_number() {
            visitor.visit(self, "flight_ticket_number", self.flight_ticket_number());
        }
        if self.has_flight_confirmation_code() {
            visitor.visit(
                self,
                "flight_confirmation_code",
                self.flight_confirmation_code(),
            );
        }
        if self.has_passenger_name() {
            visitor.visit(self, "passenger_name", self.passenger_name());
        }
        if self.has_departure_airport() {
            visitor.visit(self, "departure_airport", self.departure_airport());
        }
        if self.has_arrival_airport() {
            visitor.visit(self, "arrival_airport", self.arrival_airport());
        }
        if self.has_departure_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "departure_date_unix_epoch_micros",
                &self.departure_date_unix_epoch_micros(),
            );
        }
        if self.has_arrival_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "arrival_date_unix_epoch_micros",
                &self.arrival_date_unix_epoch_micros(),
            );
        }
        if self.has_airline_logo() {
            visitor.visit(self, "airline_logo", self.airline_logo());
        }
        if self.has_carrier_code() {
            visitor.visit(self, "carrier_code", self.carrier_code());
        }
        if self.has_departure_airport_utc_offset_seconds() {
            visitor.visit(
                self,
                "departure_airport_utc_offset_seconds",
                &self.departure_airport_utc_offset_seconds(),
            );
        }
        if self.has_arrival_airport_utc_offset_seconds() {
            visitor.visit(
                self,
                "arrival_airport_utc_offset_seconds",
                &self.arrival_airport_utc_offset_seconds(),
            );
        }
        if self.has_issuer_name() {
            visitor.visit(self, "issuer_name", self.issuer_name());
        }
        visitor.visit(self, "issuer_domains", &self.issuer_domains);
    }
}

impl VisitProtoFields for Passport {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_number() {
            visitor.visit(self, "masked_number", self.masked_number());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
        if self.has_country_code() {
            visitor.visit(self, "country_code", self.country_code());
        }
        if self.has_issue_date() {
            visitor.visit(self, "issue_date", self.issue_date());
        }
        if self.has_expiration_date() {
            visitor.visit(self, "expiration_date", self.expiration_date());
        }
    }
}

impl VisitProtoFields for DriverLicense {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_number() {
            visitor.visit(self, "masked_number", self.masked_number());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
        if self.has_country_code() {
            visitor.visit(self, "country_code", self.country_code());
        }
        if self.has_region() {
            visitor.visit(self, "region", self.region());
        }
        if self.has_issue_date() {
            visitor.visit(self, "issue_date", self.issue_date());
        }
        if self.has_expiration_date() {
            visitor.visit(self, "expiration_date", self.expiration_date());
        }
    }
}

impl VisitProtoFields for NationalIdCard {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_number() {
            visitor.visit(self, "masked_number", self.masked_number());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
        if self.has_country_code() {
            visitor.visit(self, "country_code", self.country_code());
        }
        if self.has_issue_date() {
            visitor.visit(self, "issue_date", self.issue_date());
        }
        if self.has_expiration_date() {
            visitor.visit(self, "expiration_date", self.expiration_date());
        }
    }
}

impl VisitProtoFields for RedressNumber {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_number() {
            visitor.visit(self, "masked_number", self.masked_number());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
    }
}

impl VisitProtoFields for KnownTravelerNumber {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_masked_number() {
            visitor.visit(self, "masked_number", self.masked_number());
        }
        if self.has_owner_name() {
            visitor.visit(self, "owner_name", self.owner_name());
        }
        if self.has_expiration_date() {
            visitor.visit(self, "expiration_date", self.expiration_date());
        }
    }
}

impl VisitProtoFields for EventTicket {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_ticket_holder_name() {
            visitor.visit(self, "ticket_holder_name", self.ticket_holder_name());
        }
        if self.has_event_name() {
            visitor.visit(self, "event_name", self.event_name());
        }
        if self.has_event_venue_name() {
            visitor.visit(self, "event_venue_name", self.event_venue_name());
        }
        if self.has_event_venue_address() {
            visitor.visit(self, "event_venue_address", self.event_venue_address());
        }
        if self.has_ticket_number() {
            visitor.visit(self, "ticket_number", self.ticket_number());
        }
        if self.has_issuer_name() {
            visitor.visit(self, "issuer_name", self.issuer_name());
        }
        if self.has_event_start_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "event_start_time_windows_epoch_micros",
                &self.event_start_time_windows_epoch_micros(),
            );
        }
        if self.has_event_end_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "event_end_time_windows_epoch_micros",
                &self.event_end_time_windows_epoch_micros(),
            );
        }
        if self.has_logo_url() {
            visitor.visit(self, "logo_url", self.logo_url());
        }
        visitor.visit(self, "issuer_domains", &self.issuer_domains);
    }
}

impl VisitProtoFields for TransitPass {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_agency_name() {
            visitor.visit(self, "agency_name", self.agency_name());
        }
        if self.has_passenger_name() {
            visitor.visit(self, "passenger_name", self.passenger_name());
        }
        if self.has_transit_pass_number() {
            visitor.visit(self, "transit_pass_number", self.transit_pass_number());
        }
        if self.has_agency_logo_url() {
            visitor.visit(self, "agency_logo_url", self.agency_logo_url());
        }
        visitor.visit(self, "agency_domains", &self.agency_domains);
    }
}

impl VisitProtoFields for Offer {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_issuer_name() {
            visitor.visit(self, "issuer_name", self.issuer_name());
        }
        if self.has_provider_name() {
            visitor.visit(self, "provider_name", self.provider_name());
        }
        if self.has_offer_short_title() {
            visitor.visit(self, "offer_short_title", self.offer_short_title());
        }
        if self.has_expiration_time_unix_epoch_micros() {
            visitor.visit(
                self,
                "expiration_time_unix_epoch_micros",
                &self.expiration_time_unix_epoch_micros(),
            );
        }
        if self.has_offer_code() {
            visitor.visit(self, "offer_code", self.offer_code());
        }
        if self.has_offer_title_image_url() {
            visitor.visit(self, "offer_title_image_url", self.offer_title_image_url());
        }
        visitor.visit(self, "issuer_domains", &self.issuer_domains);
        if self.has_description() {
            visitor.visit(self, "description", self.description());
        }
        if self.has_issue_time_unix_epoch_micros() {
            visitor.visit(
                self,
                "issue_time_unix_epoch_micros",
                &self.issue_time_unix_epoch_micros(),
            );
        }
    }
}

impl VisitProtoFields for Order {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_id() {
            visitor.visit(self, "id", self.id());
        }
        if self.has_account() {
            visitor.visit(self, "account", self.account());
        }
        if self.has_order_date() {
            visitor.visit(self, "order_date", self.order_date());
        }
        if self.has_merchant_name() {
            visitor.visit(self, "merchant_name", self.merchant_name());
        }
        if self.has_merchant_domain() {
            visitor.visit(self, "merchant_domain", self.merchant_domain());
        }
        visitor.visit(self, "product_names", &self.product_names);
    }
}

impl VisitProtoFields for Shipment {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_tracking_number() {
            visitor.visit(self, "tracking_number", self.tracking_number());
        }
        if self.has_delivery_zip_code() {
            visitor.visit(self, "delivery_zip_code", self.delivery_zip_code());
        }
        if self.has_shipping_date() {
            visitor.visit(self, "shipping_date", self.shipping_date());
        }
        if self.has_carrier_name() {
            visitor.visit(self, "carrier_name", self.carrier_name());
        }
        if self.has_carrier_domain() {
            visitor.visit(self, "carrier_domain", self.carrier_domain());
        }
        if self.has_merchant_name() {
            visitor.visit(self, "merchant_name", self.merchant_name());
        }
        visitor.visit(self, "product_names", &self.product_names);
    }
}

impl VisitProtoFields for AutofillValuableMetadataSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_valuable_id() {
            visitor.visit(self, "valuable_id", self.valuable_id());
        }
        if self.has_use_count() {
            visitor.visit(self, "use_count", &self.use_count());
        }
        if self.has_last_used_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "last_used_date_unix_epoch_micros",
                &self.last_used_date_unix_epoch_micros(),
            );
        }
        if self.has_last_modified_date_unix_epoch_micros() {
            visitor.visit(
                self,
                "last_modified_date_unix_epoch_micros",
                &self.last_modified_date_unix_epoch_micros(),
            );
        }
        if self.has_pass_type() {
            visitor.visit_enum(self, "pass_type", &self.pass_type());
        }
    }
}

impl VisitProtoFields for AccountSettingSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_bool_value() {
            visitor.visit(self, "bool_value", &self.bool_value());
        }
        if self.has_string_value() {
            visitor.visit(self, "string_value", self.string_value());
        }
        if self.has_int_value() {
            visitor.visit(self, "int_value", &self.int_value());
        }
    }
}

impl VisitProtoFields for SharedTabDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_shared_tab_group_guid() {
            visitor.visit(self, "shared_tab_group_guid", self.shared_tab_group_guid());
        }
        if self.has_last_seen_timestamp_windows_epoch() {
            visitor.visit(
                self,
                "last_seen_timestamp_windows_epoch",
                &self.last_seen_timestamp_windows_epoch(),
            );
        }
    }
}

impl VisitProtoFields for SharedTabGroupDetails {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_pinned_position() {
            visitor.visit(self, "pinned_position", &self.pinned_position());
        }
        if self.has_projects_position() {
            visitor.visit(self, "projects_position", &self.projects_position());
        }
    }
}

impl VisitProtoFields for SharedTabGroupAccountDataSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_collaboration_id() {
            visitor.visit(self, "collaboration_id", self.collaboration_id());
        }
        if self.has_shared_tab_details() {
            visitor.visit(self, "shared_tab_details", self.shared_tab_details());
        }
        if self.has_shared_tab_group_details() {
            visitor.visit(
                self,
                "shared_tab_group_details",
                self.shared_tab_group_details(),
            );
        }
        if self.has_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "update_time_windows_epoch_micros",
                &self.update_time_windows_epoch_micros(),
            );
        }
    }
}

impl VisitProtoFields for CommentData_Attribution_CommentTarget_FragmentLink {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_fragment() {
            visitor.visit(self, "fragment", self.fragment());
        }
        if self.has_text_preview() {
            visitor.visit(self, "text_preview", self.text_preview());
        }
    }
}

impl VisitProtoFields for CommentData_Attribution_CommentTarget {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_shared_url_context_uuid() {
            visitor.visit(
                self,
                "shared_url_context_uuid",
                self.shared_url_context_uuid(),
            );
        }
        if self.has_link_fragment() {
            visitor.visit(self, "link_fragment", self.link_fragment());
        }
    }
}

impl VisitProtoFields for CommentData_Attribution_InReplyTo {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_parent_id() {
            visitor.visit(self, "parent_id", self.parent_id());
        }
    }
}

impl VisitProtoFields for CommentData_Attribution {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_top_level() {
            visitor.visit(self, "top_level", self.top_level());
        }
        if self.has_parent() {
            visitor.visit(self, "parent", self.parent());
        }
    }
}

impl VisitProtoFields for CommentData_OrderKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_device_guid() {
            visitor.visit(self, "device_guid", self.device_guid());
        }
        if self.has_local_sequence() {
            visitor.visit(self, "local_sequence", &self.local_sequence());
        }
    }
}

impl VisitProtoFields for CommentData {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_text() {
            visitor.visit(self, "text", self.text());
        }
        if self.has_attribution() {
            visitor.visit(self, "attribution", self.attribution());
        }
        if self.has_order_key() {
            visitor.visit(self, "order_key", self.order_key());
        }
    }
}

impl VisitProtoFields for SharedUrlContext_UrlRepresentation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_source() {
            visitor.visit_enum(self, "source", &self.source());
        }
        if self.has_value() {
            visitor.visit(self, "value", self.value());
        }
        if self.has_version() {
            visitor.visit(self, "version", self.version());
        }
    }
}

impl VisitProtoFields for SharedUrlContext {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        visitor.visit(self, "representations", &self.representations);
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
    }
}

impl VisitProtoFields for SharedCommentSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_context_id() {
            visitor.visit(self, "context_id", self.context_id());
        }
        if self.has_proto_version() {
            visitor.visit(self, "proto_version", &self.proto_version());
        }
        if self.has_comment() {
            visitor.visit(self, "comment", self.comment());
        }
        if self.has_shared_url_context() {
            visitor.visit(self, "shared_url_context", self.shared_url_context());
        }
    }
}

impl VisitProtoFields for SkillSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_icon() {
            visitor.visit(self, "icon", self.icon());
        }
        if self.has_simple_skill() {
            visitor.visit(self, "simple_skill", self.simple_skill());
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        if self.has_last_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "last_update_time_windows_epoch_micros",
                &self.last_update_time_windows_epoch_micros(),
            );
        }
        if self.has_schema_version() {
            visitor.visit(self, "schema_version", &self.schema_version());
        }
        if self.has_skill_source() {
            visitor.visit_enum(self, "skill_source", &self.skill_source());
        }
        if self.has_source_skill_id() {
            visitor.visit(self, "source_skill_id", self.source_skill_id());
        }
        if self.has_enabled() {
            visitor.visit(self, "enabled", &self.enabled());
        }
    }
}

impl VisitProtoFields for SimpleSkill {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_prompt() {
            visitor.visit(self, "prompt", self.prompt());
        }
        if self.has_description() {
            visitor.visit(self, "description", self.description());
        }
    }
}

impl VisitProtoFields for GeminiThreadSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_conversation_id() {
            visitor.visit(self, "conversation_id", self.conversation_id());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_last_turn_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "last_turn_time_unix_epoch_millis",
                &self.last_turn_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for NotebookSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_uuid() {
            visitor.visit(self, "uuid", self.uuid());
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        if self.has_update_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "update_time_windows_epoch_micros",
                &self.update_time_windows_epoch_micros(),
            );
        }
        if self.has_notebook() {
            visitor.visit(self, "notebook", self.notebook());
        }
        if self.has_schema_version() {
            visitor.visit(self, "schema_version", &self.schema_version());
        }
    }
}

impl VisitProtoFields for Notebook {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, _visitor: &mut V) {}
}

impl VisitProtoFields for JourneySpecifics_HistoryEntry {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_visit_timestamp_windows_epoch_micros() {
            visitor.visit(
                self,
                "visit_timestamp_windows_epoch_micros",
                &self.visit_timestamp_windows_epoch_micros(),
            );
        }
    }
}

impl VisitProtoFields for JourneySpecifics_ContinuationQuery {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_prompt() {
            visitor.visit(self, "prompt", self.prompt());
        }
    }
}

impl VisitProtoFields for JourneySpecifics_CollectionItem {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_history_entry() {
            visitor.visit(self, "history_entry", self.history_entry());
        }
    }
}

impl VisitProtoFields for JourneySpecifics_Collection {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        visitor.visit(self, "items", &self.items);
    }
}

impl VisitProtoFields for JourneySpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_journey_id() {
            visitor.visit(self, "journey_id", self.journey_id());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_emoji() {
            visitor.visit(self, "emoji", self.emoji());
        }
        if self.has_overview() {
            visitor.visit(self, "overview", self.overview());
        }
        if self.has_short_overview() {
            visitor.visit(self, "short_overview", self.short_overview());
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        visitor.visit(self, "history_entries", &self.history_entries);
        visitor.visit(self, "continuation_queries", &self.continuation_queries);
        visitor.visit(self, "collections", &self.collections);
    }
}

impl VisitProtoFields for AiThreadSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_type() {
            visitor.visit_enum(self, "type", &self.r#type());
        }
        if self.has_server_id() {
            visitor.visit(self, "server_id", self.server_id());
        }
        if self.has_conversation_turn_id() {
            visitor.visit(self, "conversation_turn_id", self.conversation_turn_id());
        }
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_last_turn_time_unix_epoch_millis() {
            visitor.visit(
                self,
                "last_turn_time_unix_epoch_millis",
                &self.last_turn_time_unix_epoch_millis(),
            );
        }
    }
}

impl VisitProtoFields for ContextualTask {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_title() {
            visitor.visit(self, "title", self.title());
        }
        if self.has_thread_id() {
            visitor.visit(self, "thread_id", self.thread_id());
        }
        if self.has_thread_type() {
            visitor.visit_enum(self, "thread_type", &self.thread_type());
        }
    }
}

impl VisitProtoFields for UrlResource {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_task_guid() {
            visitor.visit(self, "task_guid", self.task_guid());
        }
        if self.has_url() {
            visitor.visit(self, "url", self.url());
        }
    }
}

impl VisitProtoFields for ContextualTaskSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_contextual_task() {
            visitor.visit(self, "contextual_task", self.contextual_task());
        }
        if self.has_url_resource() {
            visitor.visit(self, "url_resource", self.url_resource());
        }
        if self.has_version() {
            visitor.visit(self, "version", &self.version());
        }
    }
}

impl VisitProtoFields for EntitySuppressionKey_Attribute {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_name() {
            visitor.visit(self, "name", self.name());
        }
        if self.has_value_hash() {
            visitor.visit_bytes(self, "value_hash", self.value_hash());
        }
    }
}

impl VisitProtoFields for EntitySuppressionKey {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_entity_type_name() {
            visitor.visit(self, "entity_type_name", self.entity_type_name());
        }
        visitor.visit(self, "attributes", &self.attributes);
    }
}

impl VisitProtoFields for AutofillEntitySuppressionSpecifics_Suppression {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_hash() {
            visitor.visit(self, "hash", &self.hash());
        }
    }
}

impl VisitProtoFields for AutofillEntitySuppressionSpecifics_Confirmation {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_hash() {
            visitor.visit(self, "hash", &self.hash());
        }
    }
}

impl VisitProtoFields for AutofillEntitySuppressionSpecifics {
    fn visit_fields<V: ProtoFieldVisitor + ?Sized>(&self, visitor: &mut V) {
        if self.has_guid() {
            visitor.visit(self, "guid", self.guid());
        }
        if self.has_entity_suppression_key() {
            visitor.visit(
                self,
                "entity_suppression_key",
                self.entity_suppression_key(),
            );
        }
        if self.has_creation_time_windows_epoch_micros() {
            visitor.visit(
                self,
                "creation_time_windows_epoch_micros",
                &self.creation_time_windows_epoch_micros(),
            );
        }
        if self.has_entity_suppression_hash() {
            visitor.visit(
                self,
                "entity_suppression_hash",
                &self.entity_suppression_hash(),
            );
        }
        if self.has_suppression() {
            visitor.visit(self, "suppression", self.suppression());
        }
        if self.has_confirmation() {
            visitor.visit(self, "confirmation", self.confirmation());
        }
    }
}

#[cfg(test)]
mod tests;
