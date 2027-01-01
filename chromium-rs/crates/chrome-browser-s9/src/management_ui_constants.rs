// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! String constants of `chrome/browser/ui/webui/management/management_ui_constants.h`:
//! the ids of the localized strings of the management page.
//! The names and values are the C++ ones. Each constant is declared in the build
//! where the C++ declares it. All of them are here, so the Linux and ChromeOS
//! sides are both available.

pub const ON_PREM_REPORTING_EXTENSION_STABLE_ID: &str = "emahakmocgideepebncgnmlmliepgpgb";
pub const ON_PREM_REPORTING_EXTENSION_BETA_ID: &str = "kigjhoekjcpdfjpimbdjegmgecmlicaf";
pub const POLICY_KEY_REPORT_MACHINE_ID_DATA: &str = "report_machine_id_data";
pub const POLICY_KEY_REPORT_USER_ID_DATA: &str = "report_user_id_data";
pub const POLICY_KEY_REPORT_VERSION_DATA: &str = "report_version_data";
pub const POLICY_KEY_REPORT_POLICY_DATA: &str = "report_policy_data";
pub const POLICY_KEY_REPORT_EXTENSIONS_DATA: &str = "report_extensions_data";
pub const POLICY_KEY_REPORT_SYSTEM_TELEMETRY_DATA: &str = "report_system_telemetry_data";
pub const POLICY_KEY_REPORT_USER_BROWSING_DATA: &str = "report_user_browsing_data";
pub const POLICY_KEY_REPORT_VISITED_URL_DATA: &str = "report_visited_url_data";
pub const MANAGEMENT_EXTENSION_REPORT_MACHINE_NAME: &str = "managementExtensionReportMachineName";
pub const MANAGEMENT_EXTENSION_REPORT_MACHINE_NAME_ADDRESS: &str =
    "managementExtensionReportMachineNameAddress";
pub const MANAGEMENT_EXTENSION_REPORT_USERNAME: &str = "managementExtensionReportUsername";
pub const MANAGEMENT_EXTENSION_REPORT_VERSION: &str = "managementExtensionReportVersion";
pub const MANAGEMENT_EXTENSION_REPORT_EXTENSIONS_PLUGIN: &str =
    "managementExtensionReportExtensionsPlugin";
pub const MANAGEMENT_EXTENSION_REPORT_PERF_CRASH: &str = "managementExtensionReportPerfCrash";
pub const MANAGEMENT_EXTENSION_REPORT_USER_BROWSING_DATA: &str =
    "managementExtensionReportUserBrowsingData";
pub const MANAGEMENT_EXTENSION_REPORT_VISITED_URL: &str = "managementExtensionReportVisitedUrl";
pub const THREAT_PROTECTION_TITLE: &str = "threatProtectionTitle";
pub const MANAGEMENT_DATA_LOSS_PREVENTION_NAME: &str = "managementDataLossPreventionName";
pub const MANAGEMENT_DATA_LOSS_PREVENTION_PERMISSIONS: &str =
    "managementDataLossPreventionPermissions";
pub const MANAGEMENT_MALWARE_SCANNING_NAME: &str = "managementMalwareScanningName";
pub const MANAGEMENT_MALWARE_SCANNING_PERMISSIONS: &str = "managementMalwareScanningPermissions";
pub const MANAGEMENT_ENTERPRISE_REPORTING_EVENT: &str = "managementEnterpriseReportingEvent";
pub const MANAGEMENT_ENTERPRISE_REPORTING_VISIBLE_DATA: &str =
    "managementEnterpriseReportingVisibleData";
pub const MANAGEMENT_ON_FILE_ATTACHED_EVENT: &str = "managementOnFileAttachedEvent";
pub const MANAGEMENT_ON_FILE_ATTACHED_VISIBLE_DATA: &str = "managementOnFileAttachedVisibleData";
pub const MANAGEMENT_ON_FILE_DOWNLOADED_EVENT: &str = "managementOnFileDownloadedEvent";
pub const MANAGEMENT_ON_FILE_DOWNLOADED_VISIBLE_DATA: &str =
    "managementOnFileDownloadedVisibleData";
pub const MANAGEMENT_ON_BULK_DATA_ENTRY_EVENT: &str = "managementOnBulkDataEntryEvent";
pub const MANAGEMENT_ON_BULK_DATA_ENTRY_VISIBLE_DATA: &str = "managementOnBulkDataEntryVisibleData";
pub const MANAGEMENT_ON_DATA_COPIED_EVENT: &str = "managementOnDataCopiedEvent";
pub const MANAGEMENT_ON_DATA_COPIED_VISIBLE_DATA: &str = "managementOnDataCopiedVisibleData";
pub const MANAGEMENT_ON_PRINT_EVENT: &str = "managementOnPrintEvent";
pub const MANAGEMENT_ON_PRINT_VISIBLE_DATA: &str = "managementOnPrintVisibleData";
pub const MANAGEMENT_ON_NETWORK_REQUEST_EVENT: &str = "managementOnNetworkRequestEvent";
pub const MANAGEMENT_ON_NETWORK_REQUEST_VISIBLE_DATA: &str =
    "managementOnNetworkRequestVisibleData";
pub const MANAGEMENT_ON_PAGE_VISITED_EVENT: &str = "managementOnPageVisitedEvent";
pub const MANAGEMENT_ON_PAGE_VISITED_VISIBLE_DATA: &str = "managementOnPageVisitedVisibleData";
pub const MANAGEMENT_ON_SECURE_GATEWAY_EVENT: &str = "managementOnSecureGatewayEvent";
pub const MANAGEMENT_ON_SECURE_GATEWAY_VISIBLE_DATA: &str = "managementOnSecureGatewayVisibleData";
pub const MANAGEMENT_ON_EXTENSION_TELEMETRY_EVENT: &str = "managementOnExtensionTelemetryEvent";
pub const MANAGEMENT_ON_EXTENSION_TELEMETRY_VISIBLE_DATA: &str =
    "managementOnExtensionTelemetryVisibleData";
pub const MANAGEMENT_LEGACY_TECH_REPORT: &str = "managementLegacyTechReport";
pub const MANAGEMENT_LEGACY_TECH_REPORT_NO_LINK: &str = "managementLegacyTechReportNoLink";
pub const REPORTING_TYPE_DEVICE: &str = "device";
pub const REPORTING_TYPE_EXTENSIONS: &str = "extensions";
pub const REPORTING_TYPE_SECURITY: &str = "security";
pub const REPORTING_TYPE_USER: &str = "user";
pub const REPORTING_TYPE_USER_ACTIVITY: &str = "user-activity";
pub const REPORTING_TYPE_LEGACY_TECH: &str = "legacy-tech";
pub const REPORTING_TYPE_URL: &str = "url";
pub const PROFILE_REPORTING_EXPLANATION: &str = "profileReportingExplanation";
pub const PROFILE_REPORTING_OVERVIEW: &str = "profileReportingOverview";
pub const PROFILE_REPORTING_USERNAME: &str = "profileReportingUsername";
pub const PROFILE_REPORTING_BROWSER: &str = "profileReportingBrowser";
pub const PROFILE_REPORTING_EXTENSION: &str = "profileReportingExtension";
pub const PROFILE_REPORTING_POLICY: &str = "profileReportingPolicy";
pub const PROFILE_REPORTING_LEARN_MORE: &str = "profileReportingLearnMore";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS) || BUILDFLAG(IS_LINUX)` in the C++.
pub const MANAGEMENT_SCREEN_CAPTURE_EVENT: &str = "managementScreenCaptureEvent";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS) || BUILDFLAG(IS_LINUX)` in the C++.
pub const MANAGEMENT_SCREEN_CAPTURE_DATA: &str = "managementScreenCaptureData";
/// Declared under `#if !BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_DEVICE_SIGNALS_DISCLOSURE: &str = "managementDeviceSignalsDisclosure";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_LOG_UPLOAD_ENABLED: &str = "managementLogUploadEnabled";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_LOG_UPLOAD_ENABLED_NO_LINK: &str = "managementLogUploadEnabledNoLink";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_ACTIVITY_TIMES: &str = "managementReportActivityTimes";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_DEVICE_AUDIO_STATUS: &str = "managementReportDeviceAudioStatus";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_DEVICE_GRAPHICS_STATUS: &str = "managementReportDeviceGraphicsStatus";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_DEVICE_PERIPHERALS: &str = "managementReportDevicePeripherals";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_NETWORK_DATA: &str = "managementReportNetworkData";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_HARDWARE_DATA: &str = "managementReportHardwareData";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_USERS: &str = "managementReportUsers";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_CRASH_REPORTS: &str = "managementReportCrashReports";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_APP_INFO_AND_ACTIVITY: &str = "managementReportAppInfoAndActivity";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_EXTENSIONS: &str = "managementReportExtensions";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_ANDROID_APPLICATIONS: &str = "managementReportAndroidApplications";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_PRINT_JOBS: &str = "managementReportPrintJobs";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_LOGIN_LOGOUT: &str = "managementReportLoginLogout";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_CRD_SESSIONS: &str = "managementReportCRDSessions";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_DLP_EVENTS: &str = "managementReportDlpEvents";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_ALL_WEBSITE_INFO_AND_ACTIVITY: &str =
    "managementReportAllWebsiteInfoAndActivity";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_WEBSITE_INFO_AND_ACTIVITY: &str =
    "managementReportWebsiteInfoAndActivity";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_ON_FILE_TRANSFER_EVENT: &str = "managementOnFileTransferEvent";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_ON_FILE_TRANSFER_VISIBLE_DATA: &str = "managementOnFileTransferVisibleData";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_PRINTING: &str = "managementPrinting";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_CROSTINI: &str = "managementCrostini";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_CROSTINI_CONTAINER_CONFIGURATION: &str =
    "managementCrostiniContainerConfiguration";
/// Declared under `#if BUILDFLAG(IS_CHROMEOS)` in the C++.
pub const MANAGEMENT_REPORT_FILE_EVENTS: &str = "managementReportFileEvents";
