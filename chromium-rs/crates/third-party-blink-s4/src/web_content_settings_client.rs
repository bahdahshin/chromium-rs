// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_content_settings_client.h`.
//!
//! The class has only virtual methods with default bodies, so it is a trait
//! whose default methods are the C++ bodies. The embedder implements the
//! methods it needs.

use url_parse_s1::GURL;

/// `base::OnceCallback<void(bool)>`.
pub type BoolCallback = Box<dyn FnOnce(bool)>;

/// The kind of storage whose access is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageType {
    CacheStorage,
    IndexedDb,
    FileSystem,
    WebLocks,
    LocalStorage,
    SessionStorage,
}

/// Controls the content settings of a frame: storage, scripts, images,
/// clipboard and mixed content.
pub trait WebContentSettingsClient {
    /// Only used for a client on a worker thread. Clones this client so that
    /// another worker thread can use it. The default returns `None`.
    fn clone_client(&mut self) -> Option<Box<dyn WebContentSettingsClient>> {
        None
    }

    /// Controls whether access to `storage_type` is allowed for this frame.
    /// Runs asynchronously: `callback` is called with the answer. The default
    /// allows access.
    fn allow_storage_access(&mut self, storage_type: StorageType, callback: BoolCallback) {
        let _ = storage_type;
        callback(true);
    }

    /// Controls whether access to `storage_type` is allowed for this frame.
    /// Blocks until done. The default allows access.
    fn allow_storage_access_sync(&mut self, storage_type: StorageType) -> bool {
        let _ = storage_type;
        true
    }

    /// Controls whether insecure scripts are allowed to execute for this frame.
    /// The default returns `enabled_per_settings`.
    fn allow_running_insecure_content(&mut self, enabled_per_settings: bool, url: &GURL) -> bool {
        let _ = url;
        enabled_per_settings
    }

    /// Controls whether access to read the clipboard is allowed. The default
    /// denies access.
    fn allow_read_from_clipboard(&mut self) -> bool {
        false
    }

    /// Controls whether access to write the clipboard is allowed. The default
    /// denies access.
    fn allow_write_to_clipboard(&mut self) -> bool {
        false
    }

    /// Reports that passive mixed content was found at `url`.
    fn passive_insecure_content_found(&mut self, url: &GURL) {
        let _ = url;
    }

    /// Notifies the client that the frame would have executed script if script
    /// were enabled.
    fn did_not_allow_script(&mut self) {}

    /// Notifies the client that the frame would have loaded an image if images
    /// were enabled.
    fn did_not_allow_image(&mut self) {}

    /// Controls whether mixed content autoupgrades are allowed in this frame.
    /// The default allows them.
    fn should_autoupgrade_mixed_content(&mut self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Defaults;
    impl WebContentSettingsClient for Defaults {}

    #[test]
    fn defaults_match_cpp() {
        let mut client = Defaults;
        let url = url_parse_s1::gurl("https://a.com/");
        assert!(client.clone_client().is_none());
        assert!(client.allow_storage_access_sync(StorageType::IndexedDb));
        assert!(client.allow_running_insecure_content(true, &url));
        assert!(!client.allow_running_insecure_content(false, &url));
        assert!(!client.allow_read_from_clipboard());
        assert!(!client.allow_write_to_clipboard());
        assert!(client.should_autoupgrade_mixed_content());
    }

    #[test]
    fn async_storage_access_defaults_to_allowed() {
        let mut client = Defaults;
        let answer = Rc::new(Cell::new(false));
        let seen = Rc::clone(&answer);
        client.allow_storage_access(
            StorageType::LocalStorage,
            Box::new(move |allowed| seen.set(allowed)),
        );
        assert!(answer.get());
    }
}
