//! Port of `chrome/installer/setup/setup_constants.h`. The extern values come from
//! `setup_constants.cc`, the Chromium-branded constants are included as well.

pub const ELEVATED_TRACING_SERVICE_EXE: &str = "elevated_tracing_service.exe";
pub const INVALID_DM_TOKEN: &str = "INVALID_DM_TOKEN";
pub const CHROME_ARCHIVE: &str = "chrome.7z";
pub const CHROME_COMPRESSED_ARCHIVE: &str = "chrome.packed.7z";
pub const VISUAL_ELEMENTS: &str = "VisualElements";
pub const VISUAL_ELEMENTS_MANIFEST: &str = "chrome.VisualElementsManifest.xml";
pub const INSTALL_SOURCE_DIR: &str = "source";
pub const INSTALL_SOURCE_CHROME_DIR: &str = "Chrome-bin";
pub const MEDIA_PLAYER_REG_PATH: &str = "Software\\Microsoft\\MediaPlayer\\ShimInclusionList";
pub const OS_UPDATE_HANDLER_EXE: &str = "os_update_handler.exe";
pub const PEH_FORCE_INSTALL: &str = "force-install";

pub mod switches {
    pub const DEVELOPER: &str = "developer";
    pub const SET_ESTIMATED_SIZE_VALUE: &str = "set-estimated-size-value";
    pub const CLEANUP_FOR_DOWNGRADE_OPERATION: &str = "cleanup-for-downgrade-operation";
    pub const CLEANUP_FOR_DOWNGRADE_VERSION: &str = "cleanup-for-downgrade-version";
    pub const CONFIGURE_BROWSER_IN_DIRECTORY: &str = "configure-browser-in-directory";
    pub const SET_DISPLAY_VERSION_PRODUCT: &str = "set-display-version-product";
    pub const SET_DISPLAY_VERSION_VALUE: &str = "set-display-version-value";
    pub const STARTUP_EVENT_HANDLE: &str = "startup-event-handle";
}
