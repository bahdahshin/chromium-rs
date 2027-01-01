// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/extensions/extension_constants.h`.
//!
//! The C++ namespaces are modules. The values are copied from the headers of
//! the source tree by a script: `extensions/common/constants.h` for the IDs of
//! the first-party extensions, and `chrome/common/extensions/extension_constants.h`
//! for the rest. The IDs of the ChromeOS extensions are in
//! `ash_constants_s3::ash_extension_constants`.
//!
//! Where the C++ differs between Linux and ChromeOS (`BUILDFLAG(IS_CHROMEOS)`
//! and `BUILDFLAG(IS_LINUX)` exclude each other), both lists are ported:
//! [`extension_misc::BUILT_IN_FIRST_PARTY_EXTENSION_IDS_LINUX`] and
//! [`extension_misc::BUILT_IN_FIRST_PARTY_EXTENSION_IDS_CHROMEOS`].

pub mod extension_urls {
    //! `namespace extension_urls`.

    /// Field to use with webstore URL for tracking launch source.
    pub const WEBSTORE_SOURCE_FIELD: &str = "utm_source";
    /// Values to use with webstore URL launch source field.
    pub const LAUNCH_SOURCE_APP_LIST: &str = "chrome-app-launcher";
    pub const LAUNCH_SOURCE_APP_LIST_SEARCH: &str = "chrome-app-launcher-search";
    pub const LAUNCH_SOURCE_APP_LIST_INFO_DIALOG: &str = "chrome-app-launcher-info-dialog";
}

pub mod extension_misc {
    //! `namespace extension_misc`.

    use crate::extension_constants::extension_misc::ids::*;

    /// The buckets used for app launches. The values are the C++ enumerators, in
    /// order, starting at 0.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum AppLaunchBucket {
        /// Launch from NTP apps section while maximized.
        AppLaunchNtpAppsMaximized,
        /// Launch from NTP apps section while collapsed.
        AppLaunchNtpAppsCollapsed,
        /// Launch from NTP apps section while in menu mode.
        AppLaunchNtpAppsMenu,
        /// Launch from NTP most visited section in any mode.
        AppLaunchNtpMostVisited,
        /// Launch from NTP recently closed section in any mode.
        AppLaunchNtpRecentlyClosed,
        /// App link clicked from bookmark bar.
        AppLaunchBookmarkBar,
        /// Navigated to an app from within a web page (like by clicking a link).
        AppLaunchContentNavigation,
        /// Launch from session restore.
        AppLaunchSessionRestore,
        /// Autolaunched at startup, like for pinned tabs.
        AppLaunchAutolaunch,
        /// Launched from omnibox app links.
        AppLaunchOmniboxApp,
        /// App URL typed directly into the omnibox (w/ instant turned off).
        AppLaunchOmniboxLocation,
        /// Navigate to an app URL via instant.
        AppLaunchOmniboxInstant,
        /// Launch via chrome.management.launchApp.
        AppLaunchExtensionApi,
        /// Launch an app via a shortcut (`--app` or `--app-id`).
        AppLaunchCmdLineApp,
        /// App launch by passing the URL on the cmd line (not using app switches).
        AppLaunchCmdLineUrl,
        /// User clicked web store launcher on NTP.
        AppLaunchNtpWebstore,
        /// App launched after the user re-enabled it on the NTP.
        AppLaunchNtpAppReEnable,
        /// URL launched using the `--app` cmd line option, but the URL does not
        /// correspond to an installed app.
        AppLaunchCmdLineAppLegacy,
        /// User clicked web store link on the NTP footer.
        AppLaunchNtpWebstoreFooter,
        /// User clicked [+] icon in apps page.
        AppLaunchNtpWebstorePlusIcon,
        /// User clicked icon in app launcher main view.
        AppLaunchAppListMain,
        /// User clicked app launcher search result.
        AppLaunchAppListSearch,
        /// User clicked the chrome app icon from the app launcher's main view.
        AppLaunchAppListMainChrome,
        /// User clicked the webstore icon from the app launcher's main view.
        AppLaunchAppListMainWebstore,
        /// User clicked the chrome app icon from the app launcher's search view.
        AppLaunchAppListSearchChrome,
        /// User clicked the webstore icon from the app launcher's search view.
        AppLaunchAppListSearchWebstore,
        AppLaunchBucketBoundary,
        AppLaunchBucketInvalid,
    }

    /// The states that an app can be in, as reported by `chrome.app.installState`.
    pub mod app_state {
        pub const NOT_INSTALLED: &str = "not_installed";
        pub const INSTALLED: &str = "installed";
        pub const DISABLED: &str = "disabled";
        pub const RUNNING: &str = "running";
        pub const CANNOT_RUN: &str = "cannot_run";
        pub const READY_TO_RUN: &str = "ready_to_run";
    }

    /// The directory names of the component extensions, relative to
    /// `DIR_COMPONENT_USER` or `DIR_RESOURCES`.
    pub const AIM_ELIGIBILITY_EXTENSION_DIR_NAME: &str = "aim_eligibility_extension";
    pub const NEW_TAB_PAGE_EXTENSION_DIR_NAME: &str = "new_tab_page_extension";

    pub mod ids {
        //! The extension IDs and keys. Values copied from the C++ headers.

        /// From `extensions/common/constants.h`.
        pub const CALCULATOR_APP_ID: &str = "joodangkbfjnajiiifokapkpmhfnpleo";
        /// From `extensions/common/constants.h`.
        pub const DOCS_OFFLINE_EXTENSION_ID: &str = "ghbmnnjooekpmoecnnnilnnbdlolhkhi";
        /// From `extensions/common/constants.h`.
        pub const GOOGLE_DRIVE_APP_ID: &str = "apdfllckaahabafndbhieahigkjlhalf";
        /// From `extensions/common/constants.h`.
        pub const GMAIL_APP_ID: &str = "pjkljhegncpnkpknbcohdijeoejaedia";
        /// From `extensions/common/constants.h`.
        pub const GOOGLE_DOCS_APP_ID: &str = "aohghmighlieiainnegkcijnfilokake";
        /// From `extensions/common/constants.h`.
        pub const GOOGLE_SHEETS_APP_ID: &str = "felcaaldnbdncclmgdcncolpebgiejap";
        /// From `extensions/common/constants.h`.
        pub const GOOGLE_SLIDES_APP_ID: &str = "aapocclcgogkmnckokdopfmhonfmgoek";
        /// From `extensions/common/constants.h`.
        pub const IN_APP_PAYMENTS_SUPPORT_APP_ID: &str = "nmmhkkegccagdldgiimedpiccmgmieda";
        /// From `extensions/common/constants.h`.
        pub const FILES_MANAGER_APP_ID: &str = "hhaomjibdihmijegdhdafkllkbggdgoj";
        pub const DATA_SAVER_EXTENSION_ID: &str = "pfmgfdlgomnbgkofeojodiodmgpgmkac";
        pub const DICTATION_CONNECTOR_EXTENSION_ID: &str = "kbglekiebdohdafflpmiejhbfdmjdbbe";
        pub const GOOGLE_MAPS_APP_ID: &str = "lneaknkopdijkpnocmklfnjbeapigfbh";
        pub const PERFETTO_UI_EXTENSION_ID: &str = "lfmkphfpdbjijhpomgecfikhfohaoine";
        pub const KEYBOARD_EXTENSION_ID: &str = "mppnpdlheglhdfmldimlhpnegondlapf";
        pub const GLIC_EXTENSION_ID: &str = "admccjkmockfdflocgggjfgdacdodkdf";
        pub const GLIC_PUBLIC_KEY: &str = "MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDZI0bgiASzP89xOCIcg2Ej0S4/2Xoi8htu1qh4M1o4V0Q8GiqJ2nU2xJ9dJYxpMQff9OtNJ3giNman1xodSImQEWtm+YVUWJKu8V5ZyGWRJTtyo0tQiyNOx/kf3/f43CtsAKtsbFqJy9i9ux7JmF+KoORP1fjBJs0zpOGXWHbqIQIDAQAB";
        pub const GLIC_TEST_EXTENSION_ID: &str = "oljbkhokcbpaencibijkoolhipplkeoc";
        pub const GLIC_TEST_PUBLIC_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAmXEAMP+pPV/eGfsrDMku2ftKAbJ0JV4ao9jhq1+b36wHEDYShjUVdQjHw6ygAv35v8F8vu8xEKqqY/vguTD8u/Xz3g0lhytN9xCR/YUaJxLGbf8Vfz39LcQxg56pHddCTDOJqUOAw3Wuq1v5TYFpuHlC3XNBL8qjWsrwVbdrOsyIum9PBNyzKX2hxpYSWIf12TRixU+ZJoEhEnh8CWodZJ2tGbptMNl03hPpGydJeTv/Tug4U6dhOIEdWzkLhaX3znm+Nn+jj0lxvcnbN79H43e79ASt1P0IRWsVI79MAvt1oyQsAvfVp6L/qCxejjzZDD/Ps0HarahFk7LLLHBcRwIDAQAB";
        pub const TTS_ENGINE_EXTENSION_ID: &str = "kfgdcmdikpmgdjhgfpbfgkomboamacbb";
        pub const COMPONENT_UPDATER_TTS_ENGINE_EXTENSION_ID: &str =
            "gjjabgpgjpampikjhjpfhneeoapjbjaf";
        pub const MEDIA_FILE_SYSTEM_PATH_PART: &str = "_";
    }

    // The ChromeOS extension IDs are in `ash_constants_s3`.
    use ash_constants_s3::ash_extension_constants as ash;

    /// `kBuiltInFirstPartyExtensionIds` on Linux. The TTS engine extensions are
    /// included there, and not on ChromeOS.
    pub const BUILT_IN_FIRST_PARTY_EXTENSION_IDS_LINUX: &[&str] = &[
        CALCULATOR_APP_ID,
        DATA_SAVER_EXTENSION_ID,
        DOCS_OFFLINE_EXTENSION_ID,
        GOOGLE_DRIVE_APP_ID,
        GMAIL_APP_ID,
        GOOGLE_DOCS_APP_ID,
        GOOGLE_MAPS_APP_ID,
        GOOGLE_SHEETS_APP_ID,
        GOOGLE_SLIDES_APP_ID,
        IN_APP_PAYMENTS_SUPPORT_APP_ID,
        TTS_ENGINE_EXTENSION_ID,
        COMPONENT_UPDATER_TTS_ENGINE_EXTENSION_ID,
    ];

    /// `kBuiltInFirstPartyExtensionIds` on ChromeOS.
    pub const BUILT_IN_FIRST_PARTY_EXTENSION_IDS_CHROMEOS: &[&str] = &[
        CALCULATOR_APP_ID,
        DATA_SAVER_EXTENSION_ID,
        DOCS_OFFLINE_EXTENSION_ID,
        GOOGLE_DRIVE_APP_ID,
        GMAIL_APP_ID,
        GOOGLE_DOCS_APP_ID,
        GOOGLE_MAPS_APP_ID,
        GOOGLE_SHEETS_APP_ID,
        GOOGLE_SLIDES_APP_ID,
        IN_APP_PAYMENTS_SUPPORT_APP_ID,
        ash::ASSESSMENT_ASSISTANT_EXTENSION_ID,
        ash::ACCESSIBILITY_COMMON_EXTENSION_ID,
        ash::CALENDAR_APP_ID,
        ash::SELECT_TO_SPEAK_EXTENSION_ID,
        ash::SWITCH_ACCESS_EXTENSION_ID,
        FILES_MANAGER_APP_ID,
        ash::FIRST_RUN_DIALOG_ID,
        ash::ESPEAK_SPEECH_SYNTHESIS_EXTENSION_ID,
        ash::GOOGLE_PHOTOS_APP_ID,
        ash::GOOGLE_PLAY_BOOKS_APP_ID,
        ash::GOOGLE_PLAY_MOVIES_APP_ID,
        ash::GOOGLE_PLAY_MUSIC_APP_ID,
        ash::GOOGLE_PLUS_APP_ID,
        ash::GOOGLE_SPEECH_SYNTHESIS_EXTENSION_ID,
        ash::TEXT_EDITOR_APP_ID,
    ];
}

#[cfg(test)]
mod tests {
    use super::extension_misc::ids::*;
    use super::extension_misc::*;

    #[test]
    fn app_launch_buckets_are_numbered_in_order() {
        assert_eq!(AppLaunchBucket::AppLaunchNtpAppsMaximized as i32, 0);
        assert_eq!(AppLaunchBucket::AppLaunchCmdLineApp as i32, 13);
        assert_eq!(AppLaunchBucket::AppLaunchAppListSearchWebstore as i32, 25);
        assert_eq!(AppLaunchBucket::AppLaunchBucketBoundary as i32, 26);
        assert_eq!(AppLaunchBucket::AppLaunchBucketInvalid as i32, 27);
    }

    #[test]
    fn chromeos_list_has_all_entries_in_order() {
        let list = BUILT_IN_FIRST_PARTY_EXTENSION_IDS_CHROMEOS;
        assert_eq!(list.len(), 25);
        assert_eq!(list.first(), Some(&CALCULATOR_APP_ID));
        assert_eq!(list.last(), Some(&"mmfbcljfglbokpmkimbfghdkjmjhdgbg"));
        assert!(!list.contains(&TTS_ENGINE_EXTENSION_ID));
    }

    #[test]
    fn linux_list_has_the_tts_engines() {
        let list = BUILT_IN_FIRST_PARTY_EXTENSION_IDS_LINUX;
        assert_eq!(list.len(), 12);
        assert_eq!(
            list.last(),
            Some(&COMPONENT_UPDATER_TTS_ENGINE_EXTENSION_ID)
        );
        assert!(list.contains(&TTS_ENGINE_EXTENSION_ID));
    }

    #[test]
    fn lists_have_no_duplicates() {
        for list in [
            BUILT_IN_FIRST_PARTY_EXTENSION_IDS_CHROMEOS,
            BUILT_IN_FIRST_PARTY_EXTENSION_IDS_LINUX,
        ] {
            let mut sorted = list.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), list.len());
        }
    }

    #[test]
    fn app_states_and_dir_names() {
        assert_eq!(app_state::READY_TO_RUN, "ready_to_run");
        assert_eq!(app_state::NOT_INSTALLED, "not_installed");
        assert_eq!(
            AIM_ELIGIBILITY_EXTENSION_DIR_NAME,
            "aim_eligibility_extension"
        );
        assert_eq!(NEW_TAB_PAGE_EXTENSION_DIR_NAME, "new_tab_page_extension");
        assert_eq!(MEDIA_FILE_SYSTEM_PATH_PART, "_");
    }
}
