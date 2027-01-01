// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/devtools_agent_host.h`.
//!
//! The static functions of the class that look up or start the global DevTools
//! registry (`GetForId`, `GetOrCreateFor`, `StartRemoteDebuggingServer` and the
//! others) are defined in `devtools_agent_host_impl.cc`, not in this slice.
//! Here are the instance methods, the type names, the file descriptors, and the
//! protocol version functions, which are short.
//! Clients and agent hosts are held weakly, as the C++ keeps raw pointers.

use std::rc::{Rc, Weak};

use chromium_base::time::TimeTicks;
use url_s2::gurl::GURL;

use crate::devtools_agent_host_client::DevToolsAgentHostClient;
use crate::stand_ins::{
    BrowserContextRef, RenderFrameHost, RenderProcessHostRef, StoragePartitionRef, WebContentsRef,
};

/// `DevToolsAgentHost::RemoteDebuggingServerMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RemoteDebuggingServerMode {
    /// The default mode started by flags such as `--remote-debugging-port`. It
    /// does not need the user's explicit approval.
    #[default]
    Default,
    /// Every debugging connection is rejected unless the user approves it, or
    /// the client presents an auth token that was issued after an approval.
    WithApprovalOnly,
}

/// `DevToolsAgentHost::kTypeTab`.
pub const TYPE_TAB: &str = "tab";
/// `DevToolsAgentHost::kTypePage`.
pub const TYPE_PAGE: &str = "page";
/// `DevToolsAgentHost::kTypeFrame`.
pub const TYPE_FRAME: &str = "iframe";
/// `DevToolsAgentHost::kTypeDedicatedWorker`.
pub const TYPE_DEDICATED_WORKER: &str = "worker";
/// `DevToolsAgentHost::kTypeSharedWorker`.
pub const TYPE_SHARED_WORKER: &str = "shared_worker";
/// `DevToolsAgentHost::kTypeServiceWorker`.
pub const TYPE_SERVICE_WORKER: &str = "service_worker";
/// `DevToolsAgentHost::kTypeWorklet`.
pub const TYPE_WORKLET: &str = "worklet";
/// `DevToolsAgentHost::kTypeBrowser`.
pub const TYPE_BROWSER: &str = "browser";
/// `DevToolsAgentHost::kTypeGuest`.
pub const TYPE_GUEST: &str = "webview";
/// `DevToolsAgentHost::kTypeOther`.
pub const TYPE_OTHER: &str = "other";
/// `DevToolsAgentHost::kTypeAuctionWorklet`.
pub const TYPE_AUCTION_WORKLET: &str = "auction_worklet";
/// `DevToolsAgentHost::kTypeAssistiveTechnology`.
pub const TYPE_ASSISTIVE_TECHNOLOGY: &str = "assistive_technology";
/// `DevToolsAgentHost::kTypeBrowserUI`.
pub const TYPE_BROWSER_UI: &str = "browser_ui";

/// `DevToolsAgentHost::GetProtocolVersion`: the version of the DevTools protocol.
pub fn get_protocol_version() -> &'static str {
    "1.3"
}

/// `DevToolsAgentHost::IsSupportedProtocolVersion`: whether `version` is one of
/// the protocol versions that the browser speaks.
pub fn is_supported_protocol_version(version: &str) -> bool {
    matches!(version, "1.0" | "1.1" | "1.2" | "1.3")
}

/// `DevToolsAgentHost::kReadFD`: the file descriptor that the remote debugging
/// pipe handler reads protocol messages from.
pub const READ_FD: i32 = 3;

/// `DevToolsAgentHost::kWriteFD`: the file descriptor that the remote
/// debugging pipe handler writes protocol messages to.
pub const WRITE_FD: i32 = 4;

/// `content::DevToolsAgentHost`: the browser side of a DevTools agent.
pub trait DevToolsAgentHost {
    /// `DevToolsAgentHost::CreateIOStreamFromData`: creates a DevTools IO stream
    /// from data, and returns its handle.
    fn create_io_stream_from_data(&self, data: Rc<Vec<u8>>) -> String;

    /// `DevToolsAgentHost::AttachClient`: attaches the client to start
    /// debugging. Returns false if a policy prevents it.
    fn attach_client(&self, client: Weak<dyn DevToolsAgentHostClient>) -> bool;

    /// `DevToolsAgentHost::DetachClient`: an attached client detaches. Returns
    /// true if the detach succeeded.
    fn detach_client(&self, client: &Weak<dyn DevToolsAgentHostClient>) -> bool;

    /// `DevToolsAgentHost::IsAttached`: whether a client is attached.
    fn is_attached(&self) -> bool;

    /// `DevToolsAgentHost::DispatchProtocolMessage`: sends `message` from
    /// `client` to the agent.
    fn dispatch_protocol_message(&self, client: &Weak<dyn DevToolsAgentHostClient>, message: &[u8]);

    /// `DevToolsAgentHost::InspectElement`: inspects the element at (`x`, `y`)
    /// of the frame.
    fn inspect_element(&self, frame_host: &dyn RenderFrameHost, x: i32, y: i32);

    /// `DevToolsAgentHost::GetId`: the unique ID of the agent.
    fn get_id(&self) -> String;

    /// `DevToolsAgentHost::GetParentId`: empty if there is no parent.
    fn get_parent_id(&self) -> String;

    /// `DevToolsAgentHost::GetOpenerId`: empty if there is no opener.
    fn get_opener_id(&self) -> String;

    /// `DevToolsAgentHost::CanAccessOpener`: whether the opened window has
    /// access to its opener. False with `noopener` or with COOP.
    fn can_access_opener(&self) -> bool;

    /// `DevToolsAgentHost::GetOpenerFrameId`: the DevTools token of the
    /// opener, empty if there is none.
    fn get_opener_frame_id(&self) -> String;

    /// `DevToolsAgentHost::GetParentFrameId`: the DevTools token of the parent
    /// frame, empty for a main frame or a host that is not a frame.
    fn get_parent_frame_id(&self) -> String;

    /// `DevToolsAgentHost::GetWebContents`: the web contents, if any.
    fn get_web_contents(&self) -> Option<&dyn WebContentsRef>;

    /// `DevToolsAgentHost::GetBrowserContext`: the browser context, if known.
    fn get_browser_context(&self) -> Option<&dyn BrowserContextRef>;

    /// `DevToolsAgentHost::DisconnectWebContents`: detaches the web contents
    /// temporarily. Must be followed by `connect_web_contents`.
    fn disconnect_web_contents(&self);

    /// `DevToolsAgentHost::ConnectWebContents`: attaches the web contents.
    fn connect_web_contents(&self, web_contents: &dyn WebContentsRef);

    /// `DevToolsAgentHost::GetType`: the agent type, one of the `TYPE_*`
    /// constants.
    fn get_type(&self) -> String;

    /// `DevToolsAgentHost::GetTitle`.
    fn get_title(&self) -> String;

    /// `DevToolsAgentHost::GetDescription`.
    fn get_description(&self) -> String;

    /// `DevToolsAgentHost::GetURL`.
    fn get_url(&self) -> GURL;

    /// `DevToolsAgentHost::GetFaviconURL`.
    fn get_favicon_url(&self) -> GURL;

    /// `DevToolsAgentHost::GetFrontendURL`.
    fn get_frontend_url(&self) -> String;

    /// `DevToolsAgentHost::Activate`: returns false if it failed.
    fn activate(&self) -> bool;

    /// `DevToolsAgentHost::Reload`.
    fn reload(&self);

    /// `DevToolsAgentHost::Close`: returns false if it failed.
    fn close(&self) -> bool;

    /// `DevToolsAgentHost::GetLastActivityTime`: when the host was last active.
    fn get_last_activity_time(&self) -> TimeTicks;

    /// `DevToolsAgentHost::ForceDetachAllSessions`: terminates all debugging
    /// sessions and detaches all clients.
    fn force_detach_all_sessions(&self);

    /// `DevToolsAgentHost::GetProcessHost`: the render process, if any.
    fn get_process_host(&self) -> Option<&dyn RenderProcessHostRef>;

    /// `DevToolsAgentHost::GetStoragePartition`: the storage partition, if any.
    fn get_storage_partition(&self) -> Option<&dyn StoragePartitionRef>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names_match_the_cpp_strings() {
        assert_eq!(TYPE_TAB, "tab");
        assert_eq!(TYPE_FRAME, "iframe");
        assert_eq!(TYPE_DEDICATED_WORKER, "worker");
        assert_eq!(TYPE_SHARED_WORKER, "shared_worker");
        assert_eq!(TYPE_GUEST, "webview");
        assert_eq!(TYPE_ASSISTIVE_TECHNOLOGY, "assistive_technology");
        assert_eq!(TYPE_BROWSER_UI, "browser_ui");
    }

    #[test]
    fn protocol_file_descriptors_are_three_and_four() {
        assert_eq!(READ_FD, 3);
        assert_eq!(WRITE_FD, 4);
    }

    #[test]
    fn protocol_version_is_1_3_and_the_four_older_versions_are_supported() {
        assert_eq!(get_protocol_version(), "1.3");
        for version in ["1.0", "1.1", "1.2", "1.3"] {
            assert!(is_supported_protocol_version(version));
        }
        assert!(!is_supported_protocol_version("1.4"));
        assert!(!is_supported_protocol_version(""));
    }

    #[test]
    fn default_server_mode_does_not_need_approval() {
        assert_eq!(
            RemoteDebuggingServerMode::default(),
            RemoteDebuggingServerMode::Default
        );
    }
}
