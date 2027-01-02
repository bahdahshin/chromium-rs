// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/constants.{h,cc}`: the names, paths, ids and
//! messages of the extensions system, and the `extension_misc` namespace.
//!
//! Every C++ `char` array becomes a `&str`, and every `base::FilePath::CharType`
//! array becomes a `&str` with the same text. Where the C++ differs between
//! ChromeOS and Linux, both values are given, and a function takes the platform
//! as a parameter.

use chromium_base::time::TimeDelta;

pub const EXTENSION_SCHEME: &str = "chrome-extension";
pub const EXTENSION_INVALID_REQUEST_URL: &str = "chrome-extension://invalid/";
pub const DYNAMIC_STRINGS_JS_PATH: &str = "/strings.m.js";
pub const DYNAMIC_STRINGS_MODULE_TEMPLATE: &str = "import {loadTimeData} from 'chrome://resources/js/load_time_data.js';\nloadTimeData.data = %s;\nexport {loadTimeData};\n";
pub const MANIFEST_FILENAME: &str = "manifest.json";
pub const DIFFERENTIAL_FINGERPRINT_FILENAME: &str = "manifest.fingerprint";
pub const LOCALE_FOLDER: &str = "_locales";
pub const MESSAGES_FILENAME: &str = "messages.json";
pub const GZIPPED_MESSAGES_FILENAME: &str = "messages.json.gz";
pub const PLATFORM_SPECIFIC_FOLDER: &str = "_platform_specific";
pub const METADATA_FOLDER: &str = "_metadata";
pub const VERIFIED_CONTENTS_FILENAME: &str = "verified_contents.json";
pub const COMPUTED_HASHES_FILENAME: &str = "computed_hashes.json";
pub const INDEXED_RULESET_DIRECTORY: &str = "generated_indexed_rulesets";
pub const INSTALL_DIRECTORY_NAME: &str = "Extensions";
pub const UNPACKED_INSTALL_DIRECTORY_NAME: &str = "UnpackedExtensions";
pub const TEMP_EXTENSION_NAME: &str = "CRX_INSTALL";
pub const DECODED_MESSAGE_CATALOGS_FILENAME: &str = "DECODED_MESSAGE_CATALOGS";
pub const GENERATED_BACKGROUND_PAGE_FILENAME: &str = "_generated_background_page.html";
pub const FAVICON_SOURCE_PATH: &str = "_favicon";
pub const MODULES_DIR: &str = "_modules";
pub const EXTENSION_FILE_EXTENSION: &str = ".crx";
pub const EXTENSION_KEY_FILE_EXTENSION: &str = ".pem";
pub const LOCAL_APP_SETTINGS_DIRECTORY_NAME: &str = "Local App Settings";
pub const LOCAL_EXTENSION_SETTINGS_DIRECTORY_NAME: &str = "Local Extension Settings";
pub const SYNC_APP_SETTINGS_DIRECTORY_NAME: &str = "Sync App Settings";
pub const SYNC_EXTENSION_SETTINGS_DIRECTORY_NAME: &str = "Sync Extension Settings";
pub const MANAGED_SETTINGS_DIRECTORY_NAME: &str = "Managed Extension Settings";
pub const STATE_STORE_NAME: &str = "Extension State";
pub const RULES_STORE_NAME: &str = "Extension Rules";
pub const SCRIPTS_STORE_NAME: &str = "Extension Scripts";
pub const SETTINGS_DATABASE_UMA_CLIENT_NAME: &str = "Settings";
pub const RULES_DATABASE_UMA_CLIENT_NAME: &str = "Rules";
pub const STATE_DATABASE_UMA_CLIENT_NAME: &str = "State";
pub const SCRIPTS_DATABASE_UMA_CLIENT_NAME: &str = "Scripts";
pub const MIME_TYPE_JPEG: &str = "image/jpeg";
pub const MIME_TYPE_PNG: &str = "image/png";
pub const WEB_STORE_APP_ID: &str = "ahfgeienlihckogmohjhadlkjgocpleb";
pub const UPDATE_URL_DATA: &str = "update_url_data";

/// `kDefaultUpdateFrequency`.
pub const DEFAULT_UPDATE_FREQUENCY: TimeDelta = TimeDelta::from_hours(5);

/// `kMainThreadId`.
pub const MAIN_THREAD_ID: i32 = 0;

/// `kWebstoreSignaturesPublicKey`: the DER public key of the Web Store.
pub static WEBSTORE_SIGNATURES_PUBLIC_KEY: &[u8] = &[
    0x30, 0x82, 0x01, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0f, 0x00, 0x30, 0x82, 0x01, 0x0a, 0x02, 0x82, 0x01, 0x01,
    0x00, 0x8f, 0xfb, 0xbf, 0x5c, 0x37, 0x63, 0x94, 0x3c, 0xb0, 0xee, 0x01, 0xc4, 0xb5, 0xa6, 0x9a,
    0xb1, 0x9f, 0x46, 0x74, 0x6f, 0x16, 0x38, 0xa0, 0x32, 0x27, 0x35, 0xdd, 0xf0, 0x71, 0x6b, 0x0e,
    0xdc, 0xf6, 0x25, 0xcb, 0xb2, 0xed, 0xea, 0xfb, 0x32, 0xd5, 0xaf, 0x1e, 0x03, 0x43, 0x03, 0x46,
    0xf0, 0xa7, 0x39, 0xdb, 0x23, 0x96, 0x1d, 0x65, 0xe5, 0x78, 0x51, 0xf0, 0x84, 0xb0, 0x0e, 0x12,
    0xac, 0x0e, 0x5b, 0xdc, 0xc9, 0xd6, 0x4c, 0x7c, 0x00, 0xd5, 0xb8, 0x1b, 0x88, 0x33, 0x3e, 0x2f,
    0xda, 0xeb, 0xaa, 0xf7, 0x1a, 0x75, 0xc2, 0xae, 0x3a, 0x54, 0xde, 0x37, 0x8f, 0x10, 0xd2, 0x28,
    0xe6, 0x84, 0x79, 0x4d, 0x15, 0xb4, 0xf3, 0xbd, 0x3f, 0x56, 0xd3, 0x3c, 0x3f, 0x18, 0xab, 0xfc,
    0x2e, 0x05, 0xc0, 0x1e, 0x08, 0x31, 0xb6, 0x61, 0xd0, 0xfd, 0x9f, 0x4f, 0x3f, 0x64, 0x0d, 0x17,
    0x93, 0xbc, 0xad, 0x41, 0xc7, 0x48, 0xbe, 0x00, 0x27, 0xa8, 0x4d, 0x70, 0x42, 0x92, 0x05, 0x54,
    0xa6, 0x6d, 0xb8, 0xde, 0x56, 0x6e, 0x20, 0x49, 0x70, 0xee, 0x10, 0x3e, 0x6b, 0xd2, 0x7c, 0x31,
    0xbd, 0x1b, 0x6e, 0xa4, 0x3c, 0x46, 0x62, 0x9f, 0x08, 0x66, 0x93, 0xf9, 0x2a, 0x51, 0x31, 0xa8,
    0xdb, 0xb5, 0x9d, 0xb9, 0x0f, 0x73, 0xe8, 0xa0, 0x09, 0x32, 0x01, 0xe9, 0x7b, 0x2a, 0x8a, 0x36,
    0xa0, 0xcf, 0x17, 0xb0, 0x50, 0x70, 0x9d, 0xa2, 0xf9, 0xa4, 0x6f, 0x62, 0x4d, 0xb6, 0xc9, 0x31,
    0xfc, 0xf3, 0x08, 0x12, 0xff, 0x93, 0xbd, 0x62, 0x31, 0xd8, 0x1c, 0xea, 0x1a, 0x9e, 0xf5, 0x81,
    0x28, 0x7f, 0x75, 0x5e, 0xd2, 0x27, 0x7a, 0xc2, 0x96, 0xf5, 0x9d, 0xdb, 0x18, 0xfc, 0x76, 0xdc,
    0x46, 0xf0, 0x57, 0xc0, 0x58, 0x34, 0xc8, 0x22, 0x2d, 0x2a, 0x65, 0x75, 0xa7, 0xd9, 0x08, 0x62,
    0xcd, 0x02, 0x03, 0x01, 0x00, 0x01,
];

/// `AppLaunchSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AppLaunchSource {
    SourceNone = 0,
    SourceUntracked = 1,
    SourceAppLauncher = 2,
    SourceNewTabPage = 3,
    SourceReload = 4,
    SourceRestart = 5,
    SourceLoadAndLaunch = 6,
    SourceCommandLine = 7,
    SourceFileHandler = 8,
    SourceUrlHandler = 9,
    SourceSystemTray = 10,
    SourceAboutPage = 11,
    SourceKeyboard = 12,
    SourceExtensionsPage = 13,
    SourceManagementApi = 14,
    SourceEphemeralAppDeprecated = 15,
    SourceBackground = 16,
    SourceKiosk = 17,
    SourceChromeInternal = 18,
    SourceTest = 19,
    SourceInstalledNotification = 20,
    SourceContextMenu = 21,
    SourceArc = 22,
    /// App launch triggered by a URL.
    SourceIntentUrl = 23,
    /// App launched during OS login.
    SourceRunOnOsLogin = 24,
    /// App launch via protocol handler.
    SourceProtocolHandler = 25,
    /// APP launch via reparenting.
    SourceReparenting = 26,
    /// App launch from chrome://apps (App Home).
    SourceAppHomePage = 27,
    /// App launch from Focus Mode panel.
    SourceFocusMode = 28,
    /// App launch from Sparky.
    SourceSparky = 29,
}

impl AppLaunchSource {
    /// `AppLaunchSource::kMaxValue`.
    pub const MAX_VALUE: AppLaunchSource = AppLaunchSource::SourceSparky;
}

/// `LaunchType`. The `LAUNCH_TYPE_*` names of the C++ are the same values, and
/// are the associated constants below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LaunchType {
    /// `kInvalid`.
    Invalid = -1,
    /// `kPinned`, also `kFirst`.
    Pinned = 0,
    /// `kRegular`, also `kDefault`.
    Regular = 1,
    /// `kFullscreen`.
    Fullscreen = 2,
    /// `kWindow`.
    Window = 3,
}

impl LaunchType {
    /// `kFirst`.
    pub const FIRST: LaunchType = LaunchType::Pinned;
    /// `kDefault`.
    pub const DEFAULT: LaunchType = LaunchType::Regular;
    /// `LAUNCH_TYPE_INVALID`.
    pub const LAUNCH_TYPE_INVALID: LaunchType = LaunchType::Invalid;
    /// `LAUNCH_TYPE_FIRST`.
    pub const LAUNCH_TYPE_FIRST: LaunchType = LaunchType::Pinned;
    /// `LAUNCH_TYPE_PINNED`.
    pub const LAUNCH_TYPE_PINNED: LaunchType = LaunchType::Pinned;
    /// `LAUNCH_TYPE_REGULAR`.
    pub const LAUNCH_TYPE_REGULAR: LaunchType = LaunchType::Regular;
    /// `LAUNCH_TYPE_FULLSCREEN`.
    pub const LAUNCH_TYPE_FULLSCREEN: LaunchType = LaunchType::Fullscreen;
    /// `LAUNCH_TYPE_WINDOW`.
    pub const LAUNCH_TYPE_WINDOW: LaunchType = LaunchType::Window;
    /// `LAUNCH_TYPE_DEFAULT`.
    pub const LAUNCH_TYPE_DEFAULT: LaunchType = LaunchType::Regular;
}

/// `kNumLaunchTypes`, also `NUM_LAUNCH_TYPES`: the number of launch types.
pub const NUM_LAUNCH_TYPES: i32 = 4;

/// `extension_misc`: ids, icon sizes and the helper functions.
pub mod extension_misc {
    /// `kUnknownTabId`.
    pub const UNKNOWN_TAB_ID: i32 = -1;
    /// `kUnknownWindowId`.
    pub const UNKNOWN_WINDOW_ID: i32 = -1;
    /// `kCurrentWindowId`.
    pub const CURRENT_WINDOW_ID: i32 = -2;
    /// `ExtensionIcons`.
    pub type ExtensionIcons = i32;
    pub const EXTENSION_ICON_GIGANTOR: ExtensionIcons = 512;
    pub const EXTENSION_ICON_EXTRA_LARGE: ExtensionIcons = 256;
    pub const EXTENSION_ICON_LARGE: ExtensionIcons = 128;
    pub const EXTENSION_ICON_MEDIUM: ExtensionIcons = 48;
    pub const EXTENSION_ICON_SMALL: ExtensionIcons = 32;
    pub const EXTENSION_ICON_SMALLISH: ExtensionIcons = 24;
    pub const EXTENSION_ICON_MINI: ExtensionIcons = 20;
    pub const EXTENSION_ICON_BITTY: ExtensionIcons = 16;
    pub const EXTENSION_ICON_INVALID: ExtensionIcons = 0;

    /// `kChromeVoxExtensionId` in a ChromeOS build.
    pub const CHROME_VOX_EXTENSION_ID_CHROMEOS: &str = "mndnfokpggljbaajbnioimlmbfngpief";
    /// `kChromeVoxExtensionId` in a build for other systems (Linux).
    pub const CHROME_VOX_EXTENSION_ID_LINUX: &str = "kgejglhpjiefppelpmljglcjbhoiplfn";

    /// `kChromeVoxExtensionId` for the given platform.
    pub const fn chrome_vox_extension_id(is_chromeos: bool) -> &'static str {
        if is_chromeos {
            CHROME_VOX_EXTENSION_ID_CHROMEOS
        } else {
            CHROME_VOX_EXTENSION_ID_LINUX
        }
    }

    pub const PDF_EXTENSION_ID: &str = "mhjfbmdgcfjbbpaeojofohoefgiehjai";
    pub const QUICK_OFFICE_COMPONENT_EXTENSION_ID: &str = "bpmcpldpdmajfigpchkicefoigmkfalc";
    pub const QUICK_OFFICE_INTERNAL_EXTENSION_ID: &str = "ehibbfinohgbchlgdbfpikodjaojhccn";
    pub const QUICK_OFFICE_EXTENSION_ID: &str = "gbkeegbaiigmenfmjfclcdgdpimamgkj";
    pub const MIME_HANDLER_PRIVATE_TEST_EXTENSION_ID: &str = "oickdpebdnfbgkcaoklfcdhjniefkcji";
    pub const CHROME_RESOURCES_TEST_EXTENSION_ID: &str = "gappgneknoemdkoefaaiaefeamkamdpf";
    pub const INDIGO_EXTENSION_ID: &str = "gcgachbpjjonjloecffgdajegokngglh";
    pub const AIM_ELIGIBILITY_EXTENSION_ID: &str = "kabpfonokkamggpgbldambnmkliehlbh";
    pub const NEW_TAB_PAGE_EXTENSION_ID: &str = "hejfefaejbacaldempbfhnjlknekjbja";
    pub const CONTEXTUAL_TASKS_EXTENSION_ID: &str = "glbjnfimcajjenihimblfaponejbkoph";
    pub const FILES_MANAGER_APP_ID: &str = "hhaomjibdihmijegdhdafkllkbggdgoj";
    pub const FILES_MANAGER_SWA_ID: &str = "fkiggjmkendpmbegkagpmagjepfkpmeb";
    pub const CALCULATOR_APP_ID: &str = "joodangkbfjnajiiifokapkpmhfnpleo";
    pub const CALENDAR_DEMO_APP_ID: &str = "fpgfohogebplgnamlafljlcidjedbdeb";
    pub const CAMERA_APP_ID: &str = "njfbnohfdkmbmnjapinfcopialeghnmh";
    pub const GMAIL_APP_ID: &str = "pjkljhegncpnkpknbcohdijeoejaedia";
    pub const GOOGLE_DOCS_DEMO_APP_ID: &str = "chdaoodbokekbiiphekbfjdmiodccljl";
    pub const GOOGLE_DOCS_PWA_APP_ID: &str = "cepkndkdlbllfhpfhledabdcdbidehkd";
    pub const GOOGLE_DRIVE_APP_ID: &str = "apdfllckaahabafndbhieahigkjlhalf";
    pub const GOOGLE_MEET_PWA_APP_ID: &str = "dkainijpcknoofiakgccliajhbmlbhji";
    pub const GOOGLE_SHEETS_DEMO_APP_ID: &str = "nifkmgcdokhkjghdlgflonppnefddien";
    pub const GOOGLE_SHEETS_PWA_APP_ID: &str = "hcgjdbbnhkmopplfiibmdgghhdhbiidh";
    pub const GOOGLE_SLIDES_DEMO_APP_ID: &str = "hdmobeajeoanbanmdlabnbnlopepchip";
    pub const GOOGLE_KEEP_APP_ID: &str = "hmjkmjkepdijhoojdojkdfohbdgmmhki";
    pub const YOUTUBE_APP_ID: &str = "blpcfgokakmgnkcojhhkbfbldkacnbeo";
    pub const YOUTUBE_PWA_APP_ID: &str = "agimnkijcaahngcdmfeangaknmldooml";
    pub const SPOTIFY_APP_ID: &str = "pjibgclleladliembfgfagdaldikeohf";
    pub const BE_FUNKY_APP_ID: &str = "fjoomcalbeohjbnlcneddljemclcekeg";
    pub const CLIPCHAMP_APP_ID: &str = "pfepfhbcedkbjdkanpimmmdjfgoddhkg";
    pub const GE_FORCE_NOW_APP_ID: &str = "egmafekfmcnknbdlbfbhafbllplmjlhn";
    pub const ZOOM_APP_ID: &str = "ddamjdmghnhnicfnliimfobemngigiom";
    pub const SUMO_APP_ID: &str = "genadphlobhbpdnafiphnppelkagmghm";
    pub const GEMINI_APP_ID: &str = "caidcmannjgahlnbpmidmiecjcoiiigg";
    pub const GEMINI_APP_BY_POLICY_ID: &str = "gdfaincndogidkdcdkhapmbffkckdkhn";
    pub const ADOBE_SPARK_APP_ID: &str = "magefboookdoiehjohjmbjmkepngibhm";
    pub const GOOGLE_DOCS_APP_ID: &str = "aohghmighlieiainnegkcijnfilokake";
    pub const GOOGLE_SHEETS_APP_ID: &str = "felcaaldnbdncclmgdcncolpebgiejap";
    pub const GOOGLE_SLIDES_APP_ID: &str = "aapocclcgogkmnckokdopfmhonfmgoek";
    pub const IN_APP_PAYMENTS_SUPPORT_APP_ID: &str = "nmmhkkegccagdldgiimedpiccmgmieda";
    pub const SIGNIN_PROFILE_TEST_EXTENSION_ID: &str = "mecfefiddjlmabpeilblgegnbioikfmp";
    pub const GUEST_MODE_TEST_EXTENSION_ID: &str = "behllobkkfkfnphdnhnkndlbkcpglgmj";
    pub const AMAZON_LUNA_APP_ID_CA: &str = "agmpcdnpkedhhjldepagpgebdindblfd";
    pub const AMAZON_LUNA_APP_ID_DE: &str = "lhedecbjcehgjijkmihhhfmdicbkkgkm";
    pub const AMAZON_LUNA_APP_ID_ES: &str = "befdkfemegjbohkncpbchjcgndhgajfg";
    pub const AMAZON_LUNA_APP_ID_FR: &str = "khklcoifabacgdieoekhmfcilgfmdmbh";
    pub const AMAZON_LUNA_APP_ID_IT: &str = "agcdabkknemgfgbjdpckaehhncgkfcdi";
    pub const AMAZON_LUNA_APP_ID_NL: &str = "opkohmiamoeiojmgmhgelaaieecjifod";
    pub const AMAZON_LUNA_APP_ID_PL: &str = "alddamigfjonblpigkpieckmhbjdgadd";
    pub const AMAZON_LUNA_APP_ID_UK: &str = "aolalpmkbpdlpjhmhhmcobipjkhlimkj";
    pub const AMAZON_LUNA_APP_ID_US: &str = "mdjpfbokiopdhidmalnpnmekjbajopld";
    pub const BOOSTEROID_APP_ID: &str = "ncjnbebeamfkkddkofiijnlpkcnobgin";
    pub const COOL_MATH_GAMES_APP_ID: &str = "moflhbhdponafajiefoaamnkbhpigdoc";
    pub const NOW_GG_APP_ID_UK: &str = "nphngfagcmpkdicidafibmfcijfighif";
    pub const NOW_GG_APP_ID_US: &str = "dgfmnbibgdaghllenpkjalbnljbffabj";
    pub const POKI_APP_ID: &str = "nccldcgjjeeglpgcgebibmhmkakanigi";
    pub const XBOX_CLOUD_GAMING_APP_ID: &str = "chcecgcbjkilfgeccdhoeaillkophnhg";
    pub const HIGHLIGHTS_APP_ID: &str = "lpmakjfjcconjeehbidjclhdlpjmfjjj";
    pub const SCREENSAVER_APP_ID: &str = "mnoijifedipmbjaoekhadjcijipaijjc";
    pub const NEW_ATTRACT_LOOP_APP_ID: &str = "igilkdghcdehjdcpndaodgnjgdggiemm";
    pub const NEW_HIGHLIGHTS_APP_ID: &str = "enchmnkoajljphdmahljlebfmpkkbnkj";
    pub const DEMO_MODE_SWA: &str = "bmpphkbpdoljalglilnffmikoggpdolg";
    pub const POLICY_BLOCKED_SCRIPTING: &str =
        "This page cannot be scripted due to an ExtensionsSettings policy.";
    pub const COOKIES_ALLOWED_INCOGNITO_ERROR_MESSAGE: &str =
        "Third-party cookies are blocked in incognito and cannot be re-allowed.";
    pub const INCOGNITO_ERROR_MESSAGE: &str =
        "You do not have permission to access incognito preferences.";
    pub const INCOGNITO_SESSION_ONLY_ERROR_MESSAGE: &str = "You cannot set a preference with scope 'incognito_session_only' when no incognito window is open.";
    pub const INVALID_COLOR_ERROR: &str = "The color specification could not be parsed.";
    pub const DOCS_OFFLINE_EXTENSION_ID: &str = "ghbmnnjooekpmoecnnnilnnbdlolhkhi";
    pub const ID: &str = "id";
    pub const EXTENSION_REQUEST_TIMESTAMP: &str = "timestamp";
    pub const EXTENSION_WORKFLOW_JUSTIFICATION: &str = "justification";
    pub const STAGING_ATTRACT_LOOP_APP_ID: &str = "aefaeciooibphdopnjjmgjdlckdcfbae";
    pub const STAGING_HIGHLIGHTS_APP_ID: &str = "glochkamldfopmdlegmcnjmgkopfiplb";
    pub const BLAZEY_ATTRACT_LOOP_APP_ID: &str = "lceekekmpiieklnpocjfahfakahjkhha";
    pub const BLAZEY_HIGHLIGHTS_APP_ID: &str = "jbpnmbcpgemgfblnjfhnmlffhkofekmf";

    /// `kContentVerificationDefaultBlockSize`.
    pub const CONTENT_VERIFICATION_DEFAULT_BLOCK_SIZE: i32 = 4096;

    /// `IsDemoModeChromeApp()`.
    pub fn is_demo_mode_chrome_app(extension_id: &str) -> bool {
        [
            HIGHLIGHTS_APP_ID,
            SCREENSAVER_APP_ID,
            STAGING_ATTRACT_LOOP_APP_ID,
            STAGING_HIGHLIGHTS_APP_ID,
            NEW_ATTRACT_LOOP_APP_ID,
            NEW_HIGHLIGHTS_APP_ID,
            BLAZEY_ATTRACT_LOOP_APP_ID,
            BLAZEY_HIGHLIGHTS_APP_ID,
        ]
        .contains(&extension_id)
    }

    /// `IsSystemUIApp()`. The ChromeVox id is the ChromeOS one, as in the C++
    /// ChromeOS build.
    pub fn is_system_ui_app(extension_id: &str) -> bool {
        [
            CHROME_VOX_EXTENSION_ID_CHROMEOS,
            FILES_MANAGER_APP_ID,
            HIGHLIGHTS_APP_ID,
            SCREENSAVER_APP_ID,
        ]
        .contains(&extension_id)
    }

    /// `IsQuickOfficeExtension()`. `is_chromeos` adds the ChromeOS component
    /// extension id.
    pub fn is_quick_office_extension(extension_id: &str, is_chromeos: bool) -> bool {
        if is_chromeos && extension_id == QUICK_OFFICE_COMPONENT_EXTENSION_ID {
            return true;
        }
        [
            QUICK_OFFICE_INTERNAL_EXTENSION_ID,
            QUICK_OFFICE_EXTENSION_ID,
        ]
        .contains(&extension_id)
    }

    /// `IsPreinstalledAppId()`.
    pub fn is_preinstalled_app_id(app_id: &str) -> bool {
        [
            GMAIL_APP_ID,
            GOOGLE_DOCS_APP_ID,
            GOOGLE_DRIVE_APP_ID,
            GOOGLE_SHEETS_APP_ID,
            GOOGLE_SLIDES_APP_ID,
            YOUTUBE_APP_ID,
        ]
        .contains(&app_id)
    }
}

#[cfg(test)]
mod tests {
    use super::extension_misc::*;
    use super::*;

    #[test]
    fn string_constants_have_their_cpp_values() {
        assert_eq!(EXTENSION_SCHEME, "chrome-extension");
        assert_eq!(EXTENSION_INVALID_REQUEST_URL, "chrome-extension://invalid/");
        assert_eq!(MANIFEST_FILENAME, "manifest.json");
        assert_eq!(LOCALE_FOLDER, "_locales");
        assert_eq!(GZIPPED_MESSAGES_FILENAME, "messages.json.gz");
        assert_eq!(UPDATE_URL_DATA, "update_url_data");
        assert_eq!(WEB_STORE_APP_ID, "ahfgeienlihckogmohjhadlkjgocpleb");
        assert_eq!(
            DYNAMIC_STRINGS_MODULE_TEMPLATE,
            "import {loadTimeData} from 'chrome://resources/js/load_time_data.js';\n\
             loadTimeData.data = %s;\nexport {loadTimeData};\n"
        );
    }

    #[test]
    fn webstore_key_is_the_der_public_key() {
        assert_eq!(WEBSTORE_SIGNATURES_PUBLIC_KEY.len(), 294);
        assert_eq!(
            &WEBSTORE_SIGNATURES_PUBLIC_KEY[..4],
            &[0x30, 0x82, 0x01, 0x22]
        );
        assert_eq!(
            &WEBSTORE_SIGNATURES_PUBLIC_KEY[290..],
            &[0x03, 0x01, 0x00, 0x01]
        );
    }

    #[test]
    fn default_update_frequency_is_five_hours() {
        assert_eq!(DEFAULT_UPDATE_FREQUENCY, TimeDelta::from_hours(5));
        assert_eq!(MAIN_THREAD_ID, 0);
    }

    #[test]
    fn app_launch_source_values() {
        assert_eq!(AppLaunchSource::SourceNone as i32, 0);
        assert_eq!(AppLaunchSource::SourceArc as i32, 22);
        assert_eq!(AppLaunchSource::MAX_VALUE, AppLaunchSource::SourceSparky);
        assert_eq!(AppLaunchSource::MAX_VALUE as i32, 29);
    }

    #[test]
    fn launch_type_values_and_aliases() {
        assert_eq!(LaunchType::Invalid as i32, -1);
        assert_eq!(LaunchType::Pinned as i32, 0);
        assert_eq!(LaunchType::Window as i32, 3);
        assert_eq!(LaunchType::FIRST, LaunchType::Pinned);
        assert_eq!(LaunchType::DEFAULT, LaunchType::Regular);
        assert_eq!(LaunchType::LAUNCH_TYPE_DEFAULT, LaunchType::Regular);
        assert_eq!(NUM_LAUNCH_TYPES, 4);
    }

    #[test]
    fn icon_and_tab_ids() {
        assert_eq!(EXTENSION_ICON_GIGANTOR, 512);
        assert_eq!(EXTENSION_ICON_SMALLISH, 24);
        assert_eq!(EXTENSION_ICON_INVALID, 0);
        assert_eq!(UNKNOWN_TAB_ID, -1);
        assert_eq!(CURRENT_WINDOW_ID, -2);
        assert_eq!(CONTENT_VERIFICATION_DEFAULT_BLOCK_SIZE, 4096);
    }

    #[test]
    fn chrome_vox_id_depends_on_the_platform() {
        assert_eq!(
            chrome_vox_extension_id(true),
            "mndnfokpggljbaajbnioimlmbfngpief"
        );
        assert_eq!(
            chrome_vox_extension_id(false),
            "kgejglhpjiefppelpmljglcjbhoiplfn"
        );
    }

    #[test]
    fn system_ui_and_demo_mode_sets() {
        assert!(is_system_ui_app(CHROME_VOX_EXTENSION_ID_CHROMEOS));
        assert!(is_system_ui_app(FILES_MANAGER_APP_ID));
        assert!(is_system_ui_app(SCREENSAVER_APP_ID));
        assert!(!is_system_ui_app(GMAIL_APP_ID));
        assert!(is_demo_mode_chrome_app(HIGHLIGHTS_APP_ID));
        assert!(is_demo_mode_chrome_app(BLAZEY_HIGHLIGHTS_APP_ID));
        assert!(!is_demo_mode_chrome_app(FILES_MANAGER_APP_ID));
    }

    #[test]
    fn quick_office_depends_on_the_platform() {
        assert!(is_quick_office_extension(QUICK_OFFICE_EXTENSION_ID, false));
        assert!(is_quick_office_extension(
            QUICK_OFFICE_INTERNAL_EXTENSION_ID,
            true
        ));
        assert!(is_quick_office_extension(
            QUICK_OFFICE_COMPONENT_EXTENSION_ID,
            true
        ));
        assert!(!is_quick_office_extension(
            QUICK_OFFICE_COMPONENT_EXTENSION_ID,
            false
        ));
        assert!(!is_quick_office_extension(PDF_EXTENSION_ID, true));
    }

    #[test]
    fn preinstalled_app_ids() {
        assert!(is_preinstalled_app_id(GMAIL_APP_ID));
        assert!(is_preinstalled_app_id(YOUTUBE_APP_ID));
        assert!(!is_preinstalled_app_id(ZOOM_APP_ID));
        assert!(!is_preinstalled_app_id(""));
    }
}
