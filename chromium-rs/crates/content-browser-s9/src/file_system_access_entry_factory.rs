// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/file_system_access_entry_factory.h`.
//!
//! The header is an interface, so the C++ class becomes the trait
//! [`FileSystemAccessEntryFactory`]. Its implementations are in other crates.
//! The C++ `RefCountedThreadSafe` with `DeleteOnUIThread` is left to the
//! caller, who holds the factory as an `Rc` or `Arc` of the trait object.

use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::ipc::constants::kRoutingIdNone;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_directory_handle::FileSystemAccessEntry;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_transfer_token::FileSystemAccessTransferToken;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s7::file_system_access_permission_context::{
    AccessTrigger as PermissionAccessTrigger, PathInfo,
};
use storage_browser_s1::file_system_url::FileSystemURL;
use third_party_blink_s3::storage_key::StorageKey;
use url_s2::gurl::GURL;

/// `FileSystemAccessEntryFactory::AccessTrigger`.
pub type AccessTrigger = PermissionAccessTrigger;

/// `FileSystemAccessEntryFactory::BindingContext`: the context from which a
/// created handle is used. It is the input of the security and permission
/// checks. `url` is the URL most relevant to the use, which SafeBrowsing and
/// the Quarantine Service verify later when the handle is written.
#[derive(Clone, Debug)]
pub struct BindingContext {
    pub storage_key: StorageKey,
    pub url: GURL,
    pub frame_id: GlobalRenderFrameHostId,
    pub is_worker: bool,
    /// Whether this execution context should be treated as third-party for
    /// non-sandboxed File System Access checks. Always true when
    /// `storage_key.is_third_party_context()` is true, and also true when the
    /// context is not fully first-party despite having a first-party
    /// `storage_key`.
    pub is_third_party_context: bool,
}

impl BindingContext {
    /// The constructor for frames that have an associated RenderFrameHost,
    /// such as dedicated workers. `is_worker` is `false` by default in C++.
    pub fn new_for_frame(
        storage_key: StorageKey,
        url: GURL,
        frame_id: GlobalRenderFrameHostId,
        is_worker: bool,
    ) -> Self {
        let is_third_party_context = storage_key.is_third_party_context();
        BindingContext {
            storage_key,
            url,
            frame_id,
            is_worker,
            is_third_party_context,
        }
    }

    /// The constructor for execution contexts without a RenderFrameHost, such
    /// as service workers and shared workers. `worker_process_id` is the child
    /// process ID, and the routing ID is `IPC::mojom::kRoutingIdNone`.
    pub fn new_for_worker(
        storage_key: StorageKey,
        url: GURL,
        worker_process_id: i32,
        is_third_party_context: bool,
    ) -> Self {
        let is_third_party_context = is_third_party_context || storage_key.is_third_party_context();
        BindingContext {
            storage_key,
            url,
            frame_id: GlobalRenderFrameHostId::from_unsafe_values(
                worker_process_id,
                kRoutingIdNone,
            ),
            is_worker: true,
            is_third_party_context,
        }
    }

    /// `process_id()`: the unsafe value of the child process ID of the frame.
    pub fn process_id(&self) -> i32 {
        self.frame_id.child_id.get_unsafe_value()
    }
}

/// `FileSystemAccessEntryFactory::SensitiveEntryReadCheck`: whether reading a
/// single-file handle via `AsBlob()` consults
/// `FileSystemAccessPermissionContext::ConfirmSensitiveEntryAccess()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensitiveEntryReadCheck {
    /// `kEnforce`: enforce the sensitive-entry blocklist on reads. Used for the
    /// picker-selected and directory-derived handles.
    Enforce,
    /// `kSkip`: skip the sensitive-entry blocklist on reads for the originally
    /// opened path. Used only for OS-initiated single-file launches (such as
    /// PWA `file_handlers`). Write operations and symlink checks remain
    /// enforced.
    Skip,
}

/// `ResolveTransferTokenCallback`: gets `None` if the token is not valid or
/// cannot be found.
pub type ResolveTransferTokenCallback = Box<dyn FnOnce(Option<FileSystemURL>)>;

/// `content::FileSystemAccessEntryFactory`.
pub trait FileSystemAccessEntryFactory {
    /// `CreateFileEntryFromPath`: creates an entry from the path to a file.
    /// Assumes the path is valid and represents a file.
    fn create_file_entry_from_path(
        &self,
        binding_context: &BindingContext,
        path_info: &PathInfo,
        access_trigger: AccessTrigger,
        read_check: SensitiveEntryReadCheck,
    ) -> FileSystemAccessEntry;

    /// `CreateDirectoryEntryFromPath`: creates an entry from the path to a
    /// directory. Assumes the path is valid and represents a directory.
    fn create_directory_entry_from_path(
        &self,
        binding_context: &BindingContext,
        path_info: &PathInfo,
        access_trigger: AccessTrigger,
    ) -> FileSystemAccessEntry;

    /// `ResolveTransferToken`: resolves a transfer token to its URL. Calls
    /// `callback` with `None` if the token is not valid or cannot be found.
    fn resolve_transfer_token(
        &self,
        transfer_token: PendingRemote<dyn FileSystemAccessTransferToken>,
        callback: ResolveTransferTokenCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> GURL {
        url_parse_s1::gurl("https://example.com/")
    }

    #[test]
    fn frame_context_takes_third_party_from_the_storage_key() {
        let storage_key = StorageKey::default();
        let frame = GlobalRenderFrameHostId::from_unsafe_values(7, 9);
        let context = BindingContext::new_for_frame(storage_key.clone(), url(), frame, false);
        assert!(!context.is_worker);
        assert_eq!(
            context.is_third_party_context,
            storage_key.is_third_party_context()
        );
        assert_eq!(context.process_id(), 7);
        assert_eq!(context.frame_id.frame_routing_id, 9);
    }

    #[test]
    fn worker_context_has_no_frame_and_is_a_worker() {
        let context = BindingContext::new_for_worker(StorageKey::default(), url(), 12, false);
        assert!(context.is_worker);
        assert_eq!(context.process_id(), 12);
        assert_eq!(context.frame_id.frame_routing_id, kRoutingIdNone);
    }

    #[test]
    fn worker_context_is_third_party_when_asked() {
        let first_party = BindingContext::new_for_worker(StorageKey::default(), url(), 1, false);
        assert_eq!(
            first_party.is_third_party_context,
            StorageKey::default().is_third_party_context()
        );
        let asked = BindingContext::new_for_worker(StorageKey::default(), url(), 1, true);
        assert!(asked.is_third_party_context);
    }

    #[test]
    fn read_check_has_the_two_variants() {
        assert_ne!(
            SensitiveEntryReadCheck::Enforce,
            SensitiveEntryReadCheck::Skip
        );
    }
}
