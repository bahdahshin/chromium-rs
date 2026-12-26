// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! `components/signin/public/base/oauth_consumer_id.h`.

/// `signin::OAuthConsumerId`: which service asks for an OAuth token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OAuthConsumerId {
    Sync = 0,
    WallpaperGooglePhotosFetcher = 1,
    WallpaperFetcherDelegate = 2,
    /// Removed from the C++ enum because it was deprecated. The value 3 is
    /// kept so that it is not reused.
    IpProtectionService = 3,
    SanitizedImageSource = 4,
    OptimizationGuideGetHints = 5,
    OptimizationGuideModelExecution = 6,
    NearbySharing = 7,
    ProjectorTokenFetcher = 8,
    AddSupervision = 9,
    ParentAccess = 10,
    /// Removed from the C++ enum because it was deprecated. The value 11 is
    /// kept so that it is not reused.
    DataSharing = 11,
    /// Removed from the C++ enum because it was deprecated. The value 12 is
    /// kept so that it is not reused.
    LauncherItemSuggest = 12,
    MarketingBackendConnector = 13,
    PasswordSyncTokenFetcher = 14,
    LocaleSwitchScreen = 15,
    TokenHandleService = 16,
    SupervisedUserListFamilyMembers = 17,
    SupervisedUserClassifyUrl = 18,
    SupervisedUserCreatePermissionRequest = 19,
    ExtensionDownloader = 20,
    EnclaveManager = 21,
    NtpDriveService = 22,
    ForceSigninVerifier = 23,
    CaptureModeDelegate = 24,
    FcmInvalidation = 25,
    NearbyShare = 26,
    AdvancedProtectionStatusManager = 27,
    PushNotification = 28,
    KAnonymityService = 29,
    FeedbackUploader = 30,
    PasswordSharingRecipientsDownloader = 31,
    WebHistoryService = 32,
    ComposeboxQueryController = 33,
    DocumentSuggestionsService = 34,
    EnterpriseSearchAggregator = 35,
    ParentPermissionDialog = 36,
    UserCloudSigninRestrictionPolicyFetcher = 37,
    CloudPolicyClientRegistration = 38,
    SafeBrowsing = 39,
    TailoredSecurityService = 40,
    LensOverlayQueryController = 41,
    TrustedVaultFrontend = 42,
    FeedNetwork = 43,
    AutofillPayments = 44,
    PaymentsAccessTokenFetcher = 45,
    SaveToDrive = 46,
    FastPair = 47,
    EduCoexistenceLoginHandler = 48,
    EduAccountLoginHandler = 49,
    ChromeosFamilyLinkUserMetricsProvider = 50,
    /// Removed from the C++ enum because it was deprecated. The value 51 is
    /// kept so that it is not reused.
    EnterpriseIdentityService = 51,
    PromotionEligibilityChecker = 52,
    PasswordManagerLeakDetection = 53,
    AndroidManagementClient = 54,
    ArcBackgroundAuthCodeFetcher = 55,
    GcmAccountTracker = 56,
    PolicyTokenForwarder = 57,
    /// Removed from the C++ enum because it was deprecated. The value 58 is
    /// kept so that it is not reused.
    PluginVmLicenseChecker = 58,
    DrivefsAuth = 59,
    /// Removed from the C++ enum because it was deprecated. The value 60 is
    /// kept so that it is not reused.
    NearbyPresenceServerClient = 60,
    CryptAuthClient = 61,
    AmbientMode = 62,
    ProfileDownloader = 63,
    DataSharingAndroid = 64,
    ExtensionsIdentityAPI = 65,
    Manta = 66,
    ChromeMemex = 67,
    DevtoolsAida = 68,
    ChromeOsBabelOrca = 69,
    ChromeOsBocaSchoolToolsAuth = 70,
    SharedDataPreview = 71,
    AccessCodeCastDiscovery = 72,
    AuthServiceDriveApi = 73,
    AuthServiceCalendar = 74,
    AuthServiceGlanceablesClassroom = 75,
    AuthServiceTasksClient = 76,
    YouTubeMusic = 77,
    ContextualTasks = 78,
    /// Removed from the C++ enum because it was deprecated. The value 79 is
    /// kept so that it is not reused.
    EnterprisePlusAddress = 79,
    GlicUserStatus = 80,
    DevtoolsGdp = 81,
    AshDriveIntegration = 82,
    AshBocaClassroomPageHandler = 83,
    AshScannerKeyedService = 84,
    AshAutotestPrivateApi = 85,
    SyncDeviceStatisticsMetrics = 86,
    PrivateAiService = 87,
    WalletPasses = 88,
    AimEligibilityService = 89,
    DevtoolsAiCode = 90,
    /// Removed from the C++ enum because it was deprecated. The value 91 is
    /// kept so that it is not reused.
    AccessibilityAnnotator = 91,
    ActorLoginPermissionService = 92,
    GapisService = 93,
    OneTimeTokenService = 94,
    MultistepFilter = 95,
    Indigo = 96,
    GlicInvokeApi = 97,
    SecureGatewayService = 98,
    DrivePickerHost = 99,
    SkillsService = 100,
    ContextMemoryService = 101,
    SyncPreview = 102,
    FpopService = 103,
    NotebooksService = 104,
    RemoteActorLoginCredentialsService = 105,
    BrowserActuator = 106,
    TabContextContainersService = 107,
    SiteTokenProvider = 108,
    DeviceAuthorizationRequest = 109,
    CmtgDeviceKeyProvider = 110,
    UserCloudManagementStatusFetcher = 111,
    GlicWebContextUpload = 112,
}

impl OAuthConsumerId {
    /// `kMaxValue`.
    pub const MAX_VALUE: OAuthConsumerId = OAuthConsumerId::GlicWebContextUpload;
}

/// Names of the OAuth consumers, as the server sees them.
pub mod oauth_consumer_name {
    pub const GLIC_USER_STATUS_NAME: &str = "glic_user_status";
    pub const INDIGO_NAME: &str = "indigo";
    pub const DRIVE_PICKER_HOST_NAME: &str = "drive_picker_host";
    pub const GLIC_INVOKE_API_NAME: &str = "glic_invoke_api";
    pub const SKILLS_SERVICE_NAME: &str = "skills_service";
    pub const CONTEXTUAL_TASKS_NAME: &str = "contextual_tasks";
    pub const BROWSER_ACTUATOR_NAME: &str = "browser_actuator";
    pub const TAB_CONTEXT_CONTAINERS_SERVICE_NAME: &str = "tab_context_containers_service";
    pub const SITE_TOKEN_PROVIDER_NAME: &str = "site_token_provider";
}
