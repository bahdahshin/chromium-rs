// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/guest_view/web_view/web_view_constants.{h,cc}`:
//! the event and property names of the WebView API, and the ClearData masks.
//! The C++ `kFoo` names are `FOO` here.

pub const EVENT_AUDIO_STATE_CHANGED: &str = "webViewInternal.onAudioStateChanged";
pub const EVENT_CLOSE: &str = "webViewInternal.onClose";
pub const EVENT_CONSOLE_MESSAGE: &str = "webViewInternal.onConsoleMessage";
pub const EVENT_CONTENT_LOAD: &str = "webViewInternal.onContentLoad";
pub const EVENT_CONTEXT_MENU_SHOW: &str = "chromeWebViewInternal.onContextMenuShow";
pub const EVENT_DIALOG: &str = "webViewInternal.onDialog";
pub const EVENT_EXIT: &str = "webViewInternal.onExit";
pub const EVENT_EXIT_FULLSCREEN: &str = "webViewInternal.onExitFullscreen";
pub const EVENT_FIND_REPLY: &str = "webViewInternal.onFindReply";
pub const EVENT_FRAME_NAME_CHANGED: &str = "webViewInternal.onFrameNameChanged";
pub const EVENT_HEADERS_RECEIVED: &str = "webViewInternal.onHeadersReceived";
pub const EVENT_LOAD_ABORT: &str = "webViewInternal.onLoadAbort";
pub const EVENT_LOAD_COMMIT: &str = "webViewInternal.onLoadCommit";
pub const EVENT_LOAD_PROGRESS: &str = "webViewInternal.onLoadProgress";
pub const EVENT_LOAD_REDIRECT: &str = "webViewInternal.onLoadRedirect";
pub const EVENT_LOAD_START: &str = "webViewInternal.onLoadStart";
pub const EVENT_LOAD_STOP: &str = "webViewInternal.onLoadStop";
pub const EVENT_NEW_WINDOW: &str = "webViewInternal.onNewWindow";
pub const EVENT_PERMISSION_REQUEST: &str = "webViewInternal.onPermissionRequest";
pub const EVENT_RESPONSE_STARTED: &str = "webViewInternal.onResponseStarted";
pub const EVENT_RESPONSIVE: &str = "webViewInternal.onResponsive";
pub const EVENT_SIZE_CHANGED: &str = "webViewInternal.onSizeChanged";
pub const EVENT_UNRESPONSIVE: &str = "webViewInternal.onUnresponsive";
pub const EVENT_ZOOM_CHANGE: &str = "webViewInternal.onZoomChange";
pub const AUDIBLE: &str = "audible";
pub const CONTEXT_MENU_ITEMS: &str = "items";
pub const DEFAULT_PROMPT_TEXT: &str = "defaultPromptText";
pub const FIND_SEARCH_TEXT: &str = "searchText";
pub const FIND_FINAL_UPDATE: &str = "finalUpdate";
pub const INITIAL_HEIGHT: &str = "initialHeight";
pub const INITIAL_WIDTH: &str = "initialWidth";
pub const LAST_UNLOCKED_BY_SELF: &str = "lastUnlockedBySelf";
pub const LEVEL: &str = "level";
pub const LINE: &str = "line";
pub const MESSAGE: &str = "message";
pub const MESSAGE_TEXT: &str = "messageText";
pub const MESSAGE_TYPE: &str = "messageType";
pub const NAME: &str = "name";
pub const NEW_HEIGHT: &str = "newHeight";
pub const NEW_URL: &str = "newUrl";
pub const NEW_WIDTH: &str = "newWidth";
pub const OLD_HEIGHT: &str = "oldHeight";
pub const OLD_URL: &str = "oldUrl";
pub const ORIGIN: &str = "origin";
pub const PERMISSION: &str = "permission";
pub const PERMISSION_TYPE_DIALOG: &str = "dialog";
pub const PERMISSION_TYPE_DOWNLOAD: &str = "download";
pub const PERMISSION_TYPE_FILE_SYSTEM: &str = "filesystem";
pub const PERMISSION_TYPE_FULLSCREEN: &str = "fullscreen";
pub const PERMISSION_TYPE_GEOLOCATION: &str = "geolocation";
pub const PERMISSION_TYPE_HID: &str = "hid";
pub const PERMISSION_TYPE_LOAD_PLUGIN: &str = "loadplugin";
pub const PERMISSION_TYPE_MEDIA: &str = "media";
pub const PERMISSION_TYPE_NEW_WINDOW: &str = "newwindow";
pub const PERMISSION_TYPE_POINTER_LOCK: &str = "pointerLock";
pub const PERMISSION_TYPE_CLIPBOARD_READ_WRITE: &str = "clipboardReadWrite";
pub const PERMISSION_TYPE_CLIPBOARD_SANITIZED_WRITE: &str = "clipboardSanitizedWrite";
pub const OLD_WIDTH: &str = "oldWidth";
pub const PROCESS_ID: &str = "processId";
pub const PROGRESS: &str = "progress";
pub const REASON: &str = "reason";
pub const REQUEST_ID: &str = "requestId";
pub const REQUEST_INFO: &str = "requestInfo";
pub const SOURCE_ID: &str = "sourceId";
pub const TARGET_URL: &str = "targetUrl";
pub const WINDOW_ID: &str = "windowId";
pub const WINDOW_OPEN_DISPOSITION: &str = "windowOpenDisposition";
pub const OLD_ZOOM_FACTOR: &str = "oldZoomFactor";
pub const NEW_ZOOM_FACTOR: &str = "newZoomFactor";
pub const MENU_ITEM_COMMAND_ID: &str = "commandId";
pub const MENU_ITEM_LABEL: &str = "label";
pub const PERSIST_PREFIX: &str = "persist:";
pub const STORAGE_PARTITION_ID: &str = "partition";
pub const WEB_VIEW_CONTENT_SCRIPT_MANAGER_KEY_NAME: &str = "web_view_content_script_manager";

/// The C++ `kMaxOutstandingPermissionRequests`.
pub const MAX_OUTSTANDING_PERMISSION_REQUESTS: u32 = 1024;

// ClearData API constants.
pub const WEB_VIEW_REMOVE_DATA_MASK_CACHE: u32 = 1 << 0;
pub const WEB_VIEW_REMOVE_DATA_MASK_COOKIES: u32 = 1 << 1;
pub const WEB_VIEW_REMOVE_DATA_MASK_FILE_SYSTEMS: u32 = 1 << 2;
pub const WEB_VIEW_REMOVE_DATA_MASK_INDEXEDDB: u32 = 1 << 3;
pub const WEB_VIEW_REMOVE_DATA_MASK_LOCAL_STORAGE: u32 = 1 << 4;
pub const WEB_VIEW_REMOVE_DATA_MASK_SESSION_COOKIES: u32 = 1 << 5;
pub const WEB_VIEW_REMOVE_DATA_MASK_PERSISTENT_COOKIES: u32 = 1 << 6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names_match_the_cc_file() {
        assert_eq!("webViewInternal.onClose", EVENT_CLOSE);
        assert_eq!(
            "chromeWebViewInternal.onContextMenuShow",
            EVENT_CONTEXT_MENU_SHOW
        );
        assert_eq!("webViewInternal.onZoomChange", EVENT_ZOOM_CHANGE);
    }

    #[test]
    fn permission_type_names_match_the_cc_file() {
        assert_eq!("pointerLock", PERMISSION_TYPE_POINTER_LOCK);
        assert_eq!(
            "clipboardSanitizedWrite",
            PERMISSION_TYPE_CLIPBOARD_SANITIZED_WRITE
        );
        assert_eq!("persist:", PERSIST_PREFIX);
    }

    #[test]
    fn remove_data_masks_are_single_bits() {
        assert_eq!(1, WEB_VIEW_REMOVE_DATA_MASK_CACHE);
        assert_eq!(1 << 6, WEB_VIEW_REMOVE_DATA_MASK_PERSISTENT_COOKIES);
        assert_eq!(1024, MAX_OUTSTANDING_PERMISSION_REQUESTS);
    }
}
