// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/protocol/proto_enum_conversions.{h,cc}`.
//!
//! `ProtoEnumToString` gives the name of a sync protocol enum value. Each enum
//! type has its own implementation, as the C++ overloads have.
//!
//! Difference from the C++: the C++ has a `NOTREACHED()` after the `switch`,
//! for a value that is not listed. Here such a value gives an empty
//! string, and nothing panics.

use chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics_ThreadType;
use chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics_AppListItemType;
use chromium_proto::components::sync::protocol::app_specifics::AppSpecifics_LaunchType;
use chromium_proto::components::sync::protocol::autofill_specifics::{
    AutofillProfileSpecifics_VerificationStatus, AutofillWalletSpecifics_WalletInfoType,
    BankAccountDetails_AccountType, CardBenefit_CategoryBenefitType, CardIssuer_Issuer,
    PaymentInstrument_ActionRequired, PaymentInstrument_SupportedRail,
    WalletMaskedCreditCard_CardBenefitSource, WalletMaskedCreditCard_CardCreationSource,
    WalletMaskedCreditCard_CardInfoRetrievalEnrollmentState,
    WalletMaskedCreditCard_VirtualCardEnrollmentState,
    WalletMaskedCreditCard_VirtualCardEnrollmentType, WalletMaskedCreditCard_WalletCardStatus,
    WalletMaskedCreditCard_WalletCardType, WalletMetadataSpecifics_Type,
};
use chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics_PassType;
use chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics_Type;
use chromium_proto::components::sync::protocol::contact_info_specifics::{
    ContactInfoSpecifics_AddressType, ContactInfoSpecifics_VerificationStatus,
};
use chromium_proto::components::sync::protocol::cookie_specifics::{
    CookieSpecifics_CookiePriority, CookieSpecifics_CookieSameSite,
    CookieSpecifics_CookieSourceScheme, CookieSpecifics_CookieSourceType,
};
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use chromium_proto::components::sync::protocol::gaia_password_reuse::{
    GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus_ReportingPopulation,
    GaiaPasswordReuse_PasswordReuseDialogInteraction_InteractionResult,
    GaiaPasswordReuse_PasswordReuseLookup_LookupResult,
    GaiaPasswordReuse_PasswordReuseLookup_ReputationVerdict,
};
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics_PassphraseType, TrustedVaultAutoUpgradeExperimentGroup_Type,
};
use chromium_proto::components::sync::protocol::note_entity::NoteEntity_TargetType;
use chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerBookmarkSpecifics_PowerType;
use chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics_ReadingListEntryStatus;
use chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup_SavedTabGroupColor;
use chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics_ActiveStatus;
use chromium_proto::components::sync::protocol::session_specifics::SessionTab_FaviconType;
use chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_Source;
use chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup_Color;
use chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration_ChimeChannelType;
use chromium_proto::components::sync::protocol::skill_specifics::SkillSource;
use chromium_proto::components::sync::protocol::sync::CommitResponse_ResponseType;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_Action, SyncEnums_BrowserType, SyncEnums_DeviceFormFactor, SyncEnums_DeviceType,
    SyncEnums_ErrorType, SyncEnums_GetUpdatesOrigin, SyncEnums_GlicExperimentalTriggeringState,
    SyncEnums_OsType, SyncEnums_PageTransition, SyncEnums_PageTransitionRedirectType,
    SyncEnums_PasswordState, SyncEnums_SendTabReceivingType, SyncEnums_SingletonDebugEventType,
};
use chromium_proto::components::sync::protocol::tab_navigation::TabNavigation_BlockedState;
use chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_BrowserColorScheme;
use chromium_proto::components::sync::protocol::theme_types::UserColorTheme_BrowserColorVariant;
use chromium_proto::components::sync::protocol::user_consent_types::{
    UserConsentTypes_AssistantActivityControlConsent_SettingType, UserConsentTypes_ConsentStatus,
};
use chromium_proto::components::sync::protocol::user_event_specifics::{
    UserEventSpecifics_FlocIdComputed_EventTrigger,
    UserEventSpecifics_GaiaPasswordCaptured_EventTrigger,
};
use chromium_proto::components::sync::protocol::web_app_specifics::{
    WebAppIconInfo_Purpose, WebAppSpecifics_UserDisplayMode,
};
use chromium_proto::components::sync::protocol::wifi_configuration_specifics::{
    WifiConfigurationSpecifics_AutomaticallyConnectOption,
    WifiConfigurationSpecifics_IsPreferredOption, WifiConfigurationSpecifics_MeteredOption,
    WifiConfigurationSpecifics_ProxyConfiguration_ProxyOption,
    WifiConfigurationSpecifics_SecurityType,
};
use chromium_proto::components::sync::protocol::workspace_desk_specifics::{
    WorkspaceDeskSpecifics_DeskType, WorkspaceDeskSpecifics_LaunchContainer,
    WorkspaceDeskSpecifics_TabGroupColor, WorkspaceDeskSpecifics_WindowOpenDisposition,
    WorkspaceDeskSpecifics_WindowState,
};

/// `ProtoEnumToString`: the C++ name of an enum value, such as `"AI_MODE"`.
/// The result is ASCII. An unlisted value gives `""`.
pub trait ProtoEnumToString {
    fn proto_enum_to_string(self) -> &'static str;
}

macro_rules! impl_proto_enum_to_string {
    ($ty:ty => $($value:ident)+) => {
        impl ProtoEnumToString for $ty {
            fn proto_enum_to_string(self) -> &'static str {
                match self {
                    $(v if v == <$ty>::$value => stringify!($value),)+
                    _ => "",
                }
            }
        }
    };
}

impl_proto_enum_to_string! { AiThreadSpecifics_ThreadType => UNKNOWN AI_MODE }
impl_proto_enum_to_string! { AppListSpecifics_AppListItemType => TYPE_APP TYPE_REMOVE_DEFAULT_APP TYPE_FOLDER TYPE_OBSOLETE_URL TYPE_PAGE_BREAK }
impl_proto_enum_to_string! { AppSpecifics_LaunchType => PINNED REGULAR FULLSCREEN WINDOW }
impl_proto_enum_to_string! { AutofillProfileSpecifics_VerificationStatus => VERIFICATION_STATUS_UNSPECIFIED PARSED FORMATTED OBSERVED USER_VERIFIED SERVER_PARSED }
impl_proto_enum_to_string! { AutofillWalletSpecifics_WalletInfoType => UNKNOWN MASKED_CREDIT_CARD POSTAL_ADDRESS CUSTOMER_DATA CREDIT_CARD_CLOUD_TOKEN_DATA PAYMENT_INSTRUMENT MASKED_IBAN PAYMENT_INSTRUMENT_CREATION_OPTION }
impl_proto_enum_to_string! { BankAccountDetails_AccountType => ACCOUNT_TYPE_UNSPECIFIED CHECKING SAVINGS CURRENT SALARY TRANSACTING_ACCOUNT }
impl_proto_enum_to_string! { BookmarkSpecifics_Type => UNSPECIFIED URL FOLDER }
impl_proto_enum_to_string! { CommitResponse_ResponseType => SUCCESS CONFLICT INVALID_MESSAGE OVER_QUOTA TRANSIENT_ERROR }
impl_proto_enum_to_string! { ContactInfoSpecifics_AddressType => REGULAR HOME WORK }
impl_proto_enum_to_string! { ContactInfoSpecifics_VerificationStatus => VERIFICATION_STATUS_UNSPECIFIED PARSED FORMATTED OBSERVED USER_VERIFIED SERVER_PARSED }
impl_proto_enum_to_string! { TrustedVaultAutoUpgradeExperimentGroup_Type => TYPE_UNSPECIFIED TREATMENT CONTROL VALIDATION }
impl_proto_enum_to_string! { NigoriSpecifics_PassphraseType => UNKNOWN IMPLICIT_PASSPHRASE KEYSTORE_PASSPHRASE FROZEN_IMPLICIT_PASSPHRASE CUSTOM_PASSPHRASE TRUSTED_VAULT_PASSPHRASE }
impl_proto_enum_to_string! { PaymentInstrument_SupportedRail => SUPPORTED_RAIL_UNKNOWN PIX IBAN PAYMENT_HYPERLINK CARD_NUMBER }
impl_proto_enum_to_string! { PaymentInstrument_ActionRequired => ACTION_REQUIRED_UNKNOWN ACCEPT_TOS }
impl_proto_enum_to_string! { PowerBookmarkSpecifics_PowerType => POWER_TYPE_UNSPECIFIED POWER_TYPE_MOCK POWER_TYPE_NOTE }
impl_proto_enum_to_string! { NoteEntity_TargetType => TARGET_TYPE_UNSPECIFIED TARGET_TYPE_PAGE }
impl_proto_enum_to_string! { ReadingListSpecifics_ReadingListEntryStatus => UNREAD READ UNSEEN }
impl_proto_enum_to_string! { SavedTabGroup_SavedTabGroupColor => SAVED_TAB_GROUP_COLOR_UNSPECIFIED SAVED_TAB_GROUP_COLOR_GREY SAVED_TAB_GROUP_COLOR_BLUE SAVED_TAB_GROUP_COLOR_RED SAVED_TAB_GROUP_COLOR_YELLOW SAVED_TAB_GROUP_COLOR_GREEN SAVED_TAB_GROUP_COLOR_PINK SAVED_TAB_GROUP_COLOR_PURPLE SAVED_TAB_GROUP_COLOR_CYAN SAVED_TAB_GROUP_COLOR_ORANGE }
impl_proto_enum_to_string! { SearchEngineSpecifics_ActiveStatus => ACTIVE_STATUS_UNSPECIFIED ACTIVE_STATUS_TRUE ACTIVE_STATUS_FALSE }
impl_proto_enum_to_string! { SessionTab_FaviconType => TYPE_WEB_FAVICON }
impl_proto_enum_to_string! { SharedTabGroup_Color => UNSPECIFIED GREY BLUE RED YELLOW GREEN PINK PURPLE CYAN ORANGE }
impl_proto_enum_to_string! { SyncEnums_GlicExperimentalTriggeringState => UNAVAILABLE NEEDS_OPT_IN READY }
impl_proto_enum_to_string! { SyncEnums_BrowserType => BROWSER_TYPE_UNKNOWN TYPE_TABBED TYPE_POPUP TYPE_CUSTOM_TAB TYPE_AUTH_TAB }
impl_proto_enum_to_string! { SyncEnums_Action => UPGRADE_CLIENT UNKNOWN_ACTION }
impl_proto_enum_to_string! { SyncEnums_DeviceType => TYPE_UNSET TYPE_WIN TYPE_MAC TYPE_LINUX TYPE_CROS TYPE_OTHER TYPE_PHONE TYPE_TABLET }
impl_proto_enum_to_string! { SyncEnums_OsType => OS_TYPE_UNSPECIFIED OS_TYPE_WINDOWS OS_TYPE_MAC OS_TYPE_LINUX OS_TYPE_CHROME_OS_ASH OS_TYPE_ANDROID OS_TYPE_IOS OS_TYPE_CHROME_OS_LACROS OS_TYPE_FUCHSIA }
impl_proto_enum_to_string! { SyncEnums_DeviceFormFactor => DEVICE_FORM_FACTOR_UNSPECIFIED DEVICE_FORM_FACTOR_DESKTOP DEVICE_FORM_FACTOR_PHONE DEVICE_FORM_FACTOR_TABLET DEVICE_FORM_FACTOR_AUTOMOTIVE DEVICE_FORM_FACTOR_WEARABLE DEVICE_FORM_FACTOR_TV }
impl_proto_enum_to_string! { SyncEnums_ErrorType => SUCCESS NOT_MY_BIRTHDAY THROTTLED TRANSIENT_ERROR MIGRATION_DONE DISABLED_BY_ADMIN PARTIAL_FAILURE CLIENT_DATA_OBSOLETE ENCRYPTION_OBSOLETE UNKNOWN }
impl_proto_enum_to_string! { SyncEnums_GetUpdatesOrigin => UNKNOWN_ORIGIN PERIODIC NEWLY_SUPPORTED_DATATYPE MIGRATION NEW_CLIENT RECONFIGURATION GU_TRIGGER PROGRAMMATIC DEVICE_STATISTICS_METRICS }
impl_proto_enum_to_string! { SyncEnums_PageTransition => LINK TYPED AUTO_BOOKMARK AUTO_SUBFRAME MANUAL_SUBFRAME GENERATED AUTO_TOPLEVEL FORM_SUBMIT RELOAD KEYWORD KEYWORD_GENERATED }
impl_proto_enum_to_string! { SyncEnums_PageTransitionRedirectType => CLIENT_REDIRECT SERVER_REDIRECT }
impl_proto_enum_to_string! { SyncEnums_SendTabReceivingType => SEND_TAB_RECEIVING_TYPE_CHROME_OR_UNSPECIFIED SEND_TAB_RECEIVING_TYPE_CHROME_AND_PUSH_NOTIFICATION }
impl_proto_enum_to_string! { SyncEnums_SingletonDebugEventType => CONNECTION_STATUS_CHANGE UPDATED_TOKEN PASSPHRASE_REQUIRED PASSPHRASE_ACCEPTED INITIALIZATION_COMPLETE STOP_SYNCING_PERMANENTLY ACTIONABLE_ERROR ENCRYPTED_TYPES_CHANGED PASSPHRASE_TYPE_CHANGED DEPRECATED_KEYSTORE_TOKEN_UPDATED CONFIGURE_COMPLETE DEPRECATED_BOOTSTRAP_TOKEN_UPDATED TRUSTED_VAULT_KEY_REQUIRED TRUSTED_VAULT_KEY_ACCEPTED }
impl_proto_enum_to_string! { TabNavigation_BlockedState => STATE_ALLOWED STATE_BLOCKED }
impl_proto_enum_to_string! { SyncEnums_PasswordState => PASSWORD_STATE_UNKNOWN NO_PASSWORD_FIELD HAS_PASSWORD_FIELD }
impl_proto_enum_to_string! { UserConsentTypes_ConsentStatus => CONSENT_STATUS_UNSPECIFIED NOT_GIVEN GIVEN }
impl_proto_enum_to_string! { GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus_ReportingPopulation => REPORTING_POPULATION_UNSPECIFIED NONE EXTENDED_REPORTING SCOUT ENHANCED_PROTECTION }
impl_proto_enum_to_string! { GaiaPasswordReuse_PasswordReuseDialogInteraction_InteractionResult => UNSPECIFIED WARNING_ACTION_TAKEN WARNING_ACTION_IGNORED WARNING_UI_IGNORED WARNING_ACTION_TAKEN_ON_SETTINGS }
impl_proto_enum_to_string! { GaiaPasswordReuse_PasswordReuseLookup_LookupResult => UNSPECIFIED ALLOWLIST_HIT CACHE_HIT REQUEST_SUCCESS REQUEST_FAILURE URL_UNSUPPORTED ENTERPRISE_ALLOWLIST_HIT TURNED_OFF_BY_POLICY }
impl_proto_enum_to_string! { GaiaPasswordReuse_PasswordReuseLookup_ReputationVerdict => VERDICT_UNSPECIFIED SAFE LOW_REPUTATION PHISHING }
impl_proto_enum_to_string! { UserEventSpecifics_GaiaPasswordCaptured_EventTrigger => UNSPECIFIED USER_LOGGED_IN EXPIRED_28D_TIMER }
impl_proto_enum_to_string! { UserEventSpecifics_FlocIdComputed_EventTrigger => UNSPECIFIED NEW REFRESHED HISTORY_DELETE }
impl_proto_enum_to_string! { WalletMaskedCreditCard_CardInfoRetrievalEnrollmentState => RETRIEVAL_UNSPECIFIED RETRIEVAL_ENROLLED RETRIEVAL_UNENROLLED_AND_NOT_ELIGIBLE RETRIEVAL_UNENROLLED_AND_ELIGIBLE }
impl_proto_enum_to_string! { WalletMaskedCreditCard_CardBenefitSource => SOURCE_UNKNOWN SOURCE_AMEX SOURCE_BMO SOURCE_CURINOS }
impl_proto_enum_to_string! { WalletMaskedCreditCard_CardCreationSource => CREATION_SOURCE_UNSPECIFIED CREATION_SOURCE_CHROME_PAYMENTS CREATION_SOURCE_NON_CHROME_PAYMENTS }
impl_proto_enum_to_string! { WalletMaskedCreditCard_VirtualCardEnrollmentState => UNSPECIFIED UNENROLLED ENROLLED UNENROLLED_AND_NOT_ELIGIBLE UNENROLLED_AND_ELIGIBLE }
impl_proto_enum_to_string! { WalletMaskedCreditCard_VirtualCardEnrollmentType => TYPE_UNSPECIFIED ISSUER NETWORK }
impl_proto_enum_to_string! { WalletMaskedCreditCard_WalletCardStatus => VALID EXPIRED }
impl_proto_enum_to_string! { WalletMaskedCreditCard_WalletCardType => UNKNOWN AMEX DISCOVER JCB MAESTRO MASTER_CARD SOLO SWITCH VISA UNIONPAY ELO VERVE }
impl_proto_enum_to_string! { CardBenefit_CategoryBenefitType => CATEGORY_BENEFIT_TYPE_UNKNOWN SUBSCRIPTION FLIGHTS DINING ENTERTAINMENT STREAMING GROCERY_STORES AIR_MILES_PARTNER ALCOHOL_STORES DRUGSTORES OFFICE_SUPPLIES RECURRING_BILLS TRANSIT TRAVEL WHOLESALE_CLUBS HOTELS CAR_RENTALS }
impl_proto_enum_to_string! { CardIssuer_Issuer => ISSUER_UNKNOWN GOOGLE EXTERNAL_ISSUER }
impl_proto_enum_to_string! { WalletMetadataSpecifics_Type => UNKNOWN CARD ADDRESS IBAN }
impl_proto_enum_to_string! { WebAppIconInfo_Purpose => UNSPECIFIED ANY MASKABLE MONOCHROME }
impl_proto_enum_to_string! { WebAppSpecifics_UserDisplayMode => UNSPECIFIED BROWSER STANDALONE TABBED }
impl_proto_enum_to_string! { WifiConfigurationSpecifics_SecurityType => SECURITY_TYPE_UNSPECIFIED SECURITY_TYPE_NONE SECURITY_TYPE_WEP SECURITY_TYPE_PSK }
impl_proto_enum_to_string! { WifiConfigurationSpecifics_AutomaticallyConnectOption => AUTOMATICALLY_CONNECT_UNSPECIFIED AUTOMATICALLY_CONNECT_DISABLED AUTOMATICALLY_CONNECT_ENABLED }
impl_proto_enum_to_string! { WifiConfigurationSpecifics_IsPreferredOption => IS_PREFERRED_UNSPECIFIED IS_PREFERRED_DISABLED IS_PREFERRED_ENABLED }
impl_proto_enum_to_string! { WifiConfigurationSpecifics_MeteredOption => METERED_OPTION_UNSPECIFIED METERED_OPTION_NO METERED_OPTION_YES METERED_OPTION_AUTO }
impl_proto_enum_to_string! { WifiConfigurationSpecifics_ProxyConfiguration_ProxyOption => PROXY_OPTION_UNSPECIFIED PROXY_OPTION_DISABLED PROXY_OPTION_AUTOMATIC PROXY_OPTION_AUTODISCOVERY PROXY_OPTION_MANUAL }
impl_proto_enum_to_string! { WorkspaceDeskSpecifics_WindowState => UNKNOWN_WINDOW_STATE NORMAL MINIMIZED MAXIMIZED FULLSCREEN PRIMARY_SNAPPED SECONDARY_SNAPPED FLOATED }
impl_proto_enum_to_string! { WorkspaceDeskSpecifics_LaunchContainer => LAUNCH_CONTAINER_UNSPECIFIED LAUNCH_CONTAINER_WINDOW LAUNCH_CONTAINER_PANEL_DEPRECATED LAUNCH_CONTAINER_TAB LAUNCH_CONTAINER_NONE }
impl_proto_enum_to_string! { WorkspaceDeskSpecifics_WindowOpenDisposition => UNKNOWN CURRENT_TAB SINGLETON_TAB NEW_FOREGROUND_TAB NEW_BACKGROUND_TAB NEW_POPUP NEW_WINDOW SAVE_TO_DISK OFF_THE_RECORD IGNORE_ACTION SWITCH_TO_TAB NEW_PICTURE_IN_PICTURE }
impl_proto_enum_to_string! { UserConsentTypes_AssistantActivityControlConsent_SettingType => SETTING_TYPE_UNSPECIFIED ALL WEB_AND_APP_ACTIVITY DEVICE_APPS }
impl_proto_enum_to_string! { WorkspaceDeskSpecifics_DeskType => UNKNOWN_TYPE TEMPLATE SAVE_AND_RECALL FLOATING_WORKSPACE }
impl_proto_enum_to_string! { WorkspaceDeskSpecifics_TabGroupColor => UNKNOWN_COLOR GREY BLUE RED YELLOW GREEN PINK PURPLE CYAN ORANGE }
impl_proto_enum_to_string! { DataTypeState_InitialSyncState => INITIAL_SYNC_STATE_UNSPECIFIED INITIAL_SYNC_PARTIALLY_DONE INITIAL_SYNC_DONE INITIAL_SYNC_UNNECESSARY }
impl_proto_enum_to_string! { CookieSpecifics_CookieSameSite => UNSPECIFIED NO_RESTRICTION LAX_MODE STRICT_MODE }
impl_proto_enum_to_string! { CookieSpecifics_CookiePriority => UNSPECIFIED_PRIORITY LOW MEDIUM HIGH }
impl_proto_enum_to_string! { CookieSpecifics_CookieSourceScheme => UNSET NON_SECURE SECURE }
impl_proto_enum_to_string! { CookieSpecifics_CookieSourceType => UNKNOWN HTTP SCRIPT OTHER }
impl_proto_enum_to_string! { SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration_ChimeChannelType => CHANNEL_TYPE_UNSPECIFIED APPLE_PUSH }
impl_proto_enum_to_string! { UserColorTheme_BrowserColorVariant => BROWSER_COLOR_VARIANT_UNSPECIFIED SYSTEM TONAL_SPOT NEUTRAL VIBRANT EXPRESSIVE }
impl_proto_enum_to_string! { ThemeSpecifics_BrowserColorScheme => BROWSER_COLOR_SCHEME_UNSPECIFIED SYSTEM LIGHT DARK }
impl_proto_enum_to_string! { SharedUrlContext_Source => SOURCE_UNSPECIFIED OMNIBOX FROM_SYNC CANONICAL_URL }
impl_proto_enum_to_string! { SkillSource => SKILL_SOURCE_UNKNOWN SKILL_SOURCE_FIRST_PARTY SKILL_SOURCE_USER_CREATED SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY SKILL_SOURCE_ENTERPRISE SKILL_SOURCE_DERIVED_FROM_ENTERPRISE }
impl_proto_enum_to_string! { AutofillValuableMetadataSpecifics_PassType => PASS_TYPE_UNSPECIFIED LOYALTY_CARD VEHICLE_REGISTRATION FLIGHT_RESERVATION PASSPORT DRIVER_LICENSE NATIONAL_ID_CARD REDRESS_NUMBER KNOWN_TRAVELER_NUMBER ORDER SHIPMENT }

#[cfg(test)]
mod tests {
    use chromium_proto::wire::EnumType;

    use super::*;

    /// `TestEnumStringsNonEmpty(T)`: every valid value from `T_MIN` to `T_MAX`
    /// has a name.
    macro_rules! test_enum_strings_non_empty {
        ($ty:ty, $min:ident, $max:ident) => {
            for i in <$ty>::$min.number()..=<$ty>::$max.number() {
                let value = <$ty>::from_number(i);
                if value.is_valid() {
                    assert!(!value.proto_enum_to_string().is_empty());
                }
            }
        };
    }

    #[test]
    fn get_app_list_item_type_string() {
        test_enum_strings_non_empty!(AppListSpecifics_AppListItemType, TYPE_APP, TYPE_PAGE_BREAK);
    }

    #[test]
    fn get_browser_type_string() {
        test_enum_strings_non_empty!(SyncEnums_BrowserType, BROWSER_TYPE_UNKNOWN, TYPE_AUTH_TAB);
    }

    #[test]
    fn get_page_transition_string() {
        test_enum_strings_non_empty!(SyncEnums_PageTransition, LINK, KEYWORD_GENERATED);
    }

    #[test]
    fn get_page_transition_qualifier_string() {
        test_enum_strings_non_empty!(
            SyncEnums_PageTransitionRedirectType,
            CLIENT_REDIRECT,
            SERVER_REDIRECT
        );
    }

    #[test]
    fn get_wifi_configuration_security_type_string() {
        test_enum_strings_non_empty!(
            WifiConfigurationSpecifics_SecurityType,
            SECURITY_TYPE_UNSPECIFIED,
            SECURITY_TYPE_PSK
        );
    }

    #[test]
    fn get_wifi_configuration_automatically_connect_option_string() {
        test_enum_strings_non_empty!(
            WifiConfigurationSpecifics_AutomaticallyConnectOption,
            AUTOMATICALLY_CONNECT_UNSPECIFIED,
            AUTOMATICALLY_CONNECT_ENABLED
        );
    }

    #[test]
    fn get_wifi_configuration_is_preferred_option_string() {
        test_enum_strings_non_empty!(
            WifiConfigurationSpecifics_IsPreferredOption,
            IS_PREFERRED_UNSPECIFIED,
            IS_PREFERRED_ENABLED
        );
    }

    #[test]
    fn get_wifi_configuration_metered_option_string() {
        test_enum_strings_non_empty!(
            WifiConfigurationSpecifics_MeteredOption,
            METERED_OPTION_UNSPECIFIED,
            METERED_OPTION_AUTO
        );
    }

    #[test]
    fn get_wifi_configuration_proxy_option_string() {
        test_enum_strings_non_empty!(
            WifiConfigurationSpecifics_ProxyConfiguration_ProxyOption,
            PROXY_OPTION_UNSPECIFIED,
            PROXY_OPTION_MANUAL
        );
    }

    #[test]
    fn get_updates_origin_string() {
        test_enum_strings_non_empty!(
            SyncEnums_GetUpdatesOrigin,
            UNKNOWN_ORIGIN,
            DEVICE_STATISTICS_METRICS
        );
    }

    #[test]
    fn get_response_type_string() {
        test_enum_strings_non_empty!(CommitResponse_ResponseType, SUCCESS, TRANSIENT_ERROR);
    }

    #[test]
    fn get_error_type_string() {
        test_enum_strings_non_empty!(SyncEnums_ErrorType, SUCCESS, UNKNOWN);
    }

    #[test]
    fn get_action_string() {
        test_enum_strings_non_empty!(SyncEnums_Action, UPGRADE_CLIENT, UNKNOWN_ACTION);
    }

    #[test]
    fn get_consent_status_string() {
        test_enum_strings_non_empty!(
            UserConsentTypes_ConsentStatus,
            CONSENT_STATUS_UNSPECIFIED,
            GIVEN
        );
    }

    #[test]
    fn get_virtual_card_enrollment_type_string() {
        test_enum_strings_non_empty!(
            WalletMaskedCreditCard_VirtualCardEnrollmentType,
            TYPE_UNSPECIFIED,
            NETWORK
        );
    }

    #[test]
    fn get_saved_tab_group_color_string() {
        test_enum_strings_non_empty!(
            SavedTabGroup_SavedTabGroupColor,
            SAVED_TAB_GROUP_COLOR_UNSPECIFIED,
            SAVED_TAB_GROUP_COLOR_ORANGE
        );
    }

    #[test]
    fn get_shared_tab_group_color_string() {
        test_enum_strings_non_empty!(SharedTabGroup_Color, UNSPECIFIED, ORANGE);
    }

    #[test]
    fn get_issuer_string() {
        test_enum_strings_non_empty!(CardIssuer_Issuer, ISSUER_UNKNOWN, EXTERNAL_ISSUER);
    }

    #[test]
    fn get_power_bookmark_power_type_string() {
        test_enum_strings_non_empty!(
            PowerBookmarkSpecifics_PowerType,
            POWER_TYPE_UNSPECIFIED,
            POWER_TYPE_NOTE
        );
    }

    #[test]
    fn get_note_target_type_string() {
        test_enum_strings_non_empty!(
            NoteEntity_TargetType,
            TARGET_TYPE_UNSPECIFIED,
            TARGET_TYPE_PAGE
        );
    }

    #[test]
    fn get_initial_sync_state_string() {
        test_enum_strings_non_empty!(
            DataTypeState_InitialSyncState,
            INITIAL_SYNC_STATE_UNSPECIFIED,
            INITIAL_SYNC_UNNECESSARY
        );
    }

    #[test]
    fn get_category_benefit_type_string() {
        test_enum_strings_non_empty!(
            CardBenefit_CategoryBenefitType,
            CATEGORY_BENEFIT_TYPE_UNKNOWN,
            CAR_RENTALS
        );
    }

    #[test]
    fn get_trusted_vault_auto_upgrade_experiment_group_type_string() {
        test_enum_strings_non_empty!(
            TrustedVaultAutoUpgradeExperimentGroup_Type,
            TYPE_UNSPECIFIED,
            VALIDATION
        );
    }

    #[test]
    fn get_browser_color_variant_string() {
        test_enum_strings_non_empty!(
            UserColorTheme_BrowserColorVariant,
            BROWSER_COLOR_VARIANT_UNSPECIFIED,
            EXPRESSIVE
        );
    }

    #[test]
    fn get_browser_color_scheme_string() {
        test_enum_strings_non_empty!(
            ThemeSpecifics_BrowserColorScheme,
            BROWSER_COLOR_SCHEME_UNSPECIFIED,
            DARK
        );
    }

    #[test]
    fn get_contact_info_address_type() {
        test_enum_strings_non_empty!(ContactInfoSpecifics_AddressType, REGULAR, WORK);
    }

    #[test]
    fn get_card_info_retrieval_enrollment_state_string() {
        test_enum_strings_non_empty!(
            WalletMaskedCreditCard_CardInfoRetrievalEnrollmentState,
            RETRIEVAL_UNSPECIFIED,
            RETRIEVAL_UNENROLLED_AND_ELIGIBLE
        );
    }

    #[test]
    fn get_card_benefit_source_string() {
        test_enum_strings_non_empty!(
            WalletMaskedCreditCard_CardBenefitSource,
            SOURCE_UNKNOWN,
            SOURCE_CURINOS
        );
    }

    #[test]
    fn get_card_creation_source_string() {
        test_enum_strings_non_empty!(
            WalletMaskedCreditCard_CardCreationSource,
            CREATION_SOURCE_UNSPECIFIED,
            CREATION_SOURCE_NON_CHROME_PAYMENTS
        );
    }

    #[test]
    fn get_action_required_string() {
        test_enum_strings_non_empty!(
            PaymentInstrument_ActionRequired,
            ACTION_REQUIRED_UNKNOWN,
            ACCEPT_TOS
        );
    }

    #[test]
    fn get_skill_source_string() {
        test_enum_strings_non_empty!(
            SkillSource,
            SKILL_SOURCE_UNKNOWN,
            SKILL_SOURCE_DERIVED_FROM_ENTERPRISE
        );
    }

    #[test]
    fn get_pass_type_string() {
        test_enum_strings_non_empty!(
            AutofillValuableMetadataSpecifics_PassType,
            PASS_TYPE_UNSPECIFIED,
            SHIPMENT
        );
    }
}
