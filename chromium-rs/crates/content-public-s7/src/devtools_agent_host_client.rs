// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/devtools_agent_host_client.h` and `.cc`.
//!
//! A client is held by the agent host as a weak pointer, and the client
//! methods take `&self`, so that the client keeps its state behind its own
//! lock or cell.

use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::devtools_agent_host::DevToolsAgentHost;
use crate::stand_ins::RenderFrameHost;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `DevToolsAgentHostClient::PeerMetadata::TransportType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TransportType {
    /// The transport is not known.
    #[default]
    Unknown,
    /// A pipe, for the remote debugging pipe handler.
    Pipe,
    /// A WebSocket, for the remote debugging server.
    WebSocket,
}

/// `DevToolsAgentHostClient::PeerMetadata`: the transport type and the peer
/// endpoint, for remote debugging clients.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeerMetadata {
    /// The transport type.
    pub transport_type: TransportType,
    /// The peer address, if known.
    pub peer_address: Option<IPEndPoint>,
}

/// `content::DevToolsAgentHostClient`: a client that can attach to a
/// `DevToolsAgentHost` and start debugging it.
pub trait DevToolsAgentHostClient {
    /// `DevToolsAgentHostClient::DispatchProtocolMessage`: dispatches a
    /// protocol message on the client.
    fn dispatch_protocol_message(&self, agent_host: &dyn DevToolsAgentHost, message: &[u8]);

    /// `DevToolsAgentHostClient::AgentHostClosed`: the attached agent host was
    /// closed.
    fn agent_host_closed(&self, agent_host: &dyn DevToolsAgentHost);

    /// `DevToolsAgentHostClient::MayAttachToURL`: whether the client may attach
    /// to the URL. May be called before the navigation commits.
    fn may_attach_to_url(&self, url: &GURL, is_webui: bool) -> bool {
        let _ = (url, is_webui);
        true
    }

    /// `DevToolsAgentHostClient::MayAttachToRenderFrameHost`.
    fn may_attach_to_render_frame_host(&self, render_frame_host: &dyn RenderFrameHost) -> bool {
        let _ = render_frame_host;
        true
    }

    /// `DevToolsAgentHostClient::MayAttachToWorker`: for dedicated, shared and
    /// service workers, and worklets. Checked again when a service worker
    /// starts or restarts, or a shared worker restarts.
    fn may_attach_to_worker(&self, agent_host: &dyn DevToolsAgentHost) -> bool {
        let _ = agent_host;
        true
    }

    /// `DevToolsAgentHostClient::IsTrusted`: whether the client is in the same
    /// trust domain. Defaults to true; restricted clients return false.
    fn is_trusted(&self) -> bool {
        true
    }

    /// `DevToolsAgentHostClient::MayReadLocalFiles`: whether the client may read
    /// local files over the protocol. Defaults to true.
    fn may_read_local_files(&self) -> bool {
        true
    }

    /// `DevToolsAgentHostClient::MayWriteLocalFiles`: whether the client may
    /// write local files over the protocol. Defaults to true.
    fn may_write_local_files(&self) -> bool {
        true
    }

    /// `DevToolsAgentHostClient::AllowUnsafeOperations`: operations that may
    /// be used to gain privileges. Defaults to false.
    fn allow_unsafe_operations(&self) -> bool {
        false
    }

    /// `DevToolsAgentHostClient::GetNavigationInitiatorOrigin`: if set,
    /// navigations are also treated as renderer-initiated from this origin.
    fn get_navigation_initiator_origin(&self) -> Option<Origin> {
        None
    }

    /// `DevToolsAgentHostClient::UsesBinaryProtocol`. Defaults to false.
    fn uses_binary_protocol(&self) -> bool {
        false
    }

    /// `DevToolsAgentHostClient::GetTypeForMetrics`: "DevTools", "Extension",
    /// "RemoteDebugger" or "Other", for the UMA histogram. Defaults to "Other".
    fn get_type_for_metrics(&self) -> String {
        "Other".to_string()
    }

    /// `DevToolsAgentHostClient::GetPeerMetadata`. Defaults to empty metadata.
    fn get_peer_metadata(&self) -> PeerMetadata {
        PeerMetadata::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Client;

    impl DevToolsAgentHostClient for Client {
        fn dispatch_protocol_message(&self, _agent_host: &dyn DevToolsAgentHost, _message: &[u8]) {}
        fn agent_host_closed(&self, _agent_host: &dyn DevToolsAgentHost) {}
    }

    #[test]
    fn defaults_allow_attaching_and_trust_the_client() {
        let client = Client;
        assert!(client.may_attach_to_url(&GURL::default(), false));
        assert!(client.is_trusted());
        assert!(client.may_read_local_files());
        assert!(client.may_write_local_files());
    }

    #[test]
    fn defaults_restrict_unsafe_and_binary_use() {
        let client = Client;
        assert!(!client.allow_unsafe_operations());
        assert!(!client.uses_binary_protocol());
        assert_eq!(client.get_navigation_initiator_origin(), None);
        assert_eq!(client.get_type_for_metrics(), "Other");
        assert_eq!(client.get_peer_metadata(), PeerMetadata::default());
        assert_eq!(
            client.get_peer_metadata().transport_type,
            TransportType::Unknown
        );
    }
}
