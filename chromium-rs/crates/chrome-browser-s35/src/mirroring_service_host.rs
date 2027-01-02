// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/mirroring_service_host.{h,cc}`.
//!
//! Both classes are interfaces. [`MirroringServiceHost`] starts, pauses and
//! resumes a mirroring session, and [`MirroringServiceHostFactory`] creates the
//! hosts. The implementation is elsewhere.
//!
//! The mojo types of the C++ (`mojom::SessionParametersPtr`, the session
//! observer and the cast message channels) are in no crate of the tree, so
//! they are associated types of the trait. The C++ `UniquePtr` with a
//! `base::OnTaskRunnerDeleter` is a `Box`: the deletion on the UI thread is not
//! ported.
//!
//! The UI thread checks of the C++ constructors and destructors are not ported,
//! since the Rust types have no thread identity.

use std::rc::{Rc, Weak};

use chromium_base::value::Value;
use content_public_s1::frame_tree_node_id::FrameTreeNodeId;
use url_s2::gurl::GURL;

/// `mirroring::MirroringServiceHost`: a mirroring session through the
/// Mirroring Service. Dropping the host stops the session.
pub trait MirroringServiceHost {
    /// `mojom::SessionParametersPtr`.
    type SessionParameters;
    /// `mojo::PendingRemote<mojom::SessionObserver>`: gets the lifecycle events.
    type SessionObserver;
    /// `mojo::PendingRemote<mojom::CastMessageChannel>`: the messages to the
    /// mirroring receiver.
    type OutboundChannel;
    /// `mojo::PendingReceiver<mojom::CastMessageChannel>`: the messages from the
    /// mirroring receiver to the Mirroring Service.
    type InboundChannel;

    /// `Start(session_params, observer, outbound_channel, inbound_channel,
    /// sink_name)`: starts a mirroring session.
    fn start(
        &mut self,
        session_params: Self::SessionParameters,
        observer: Self::SessionObserver,
        outbound_channel: Self::OutboundChannel,
        inbound_channel: Self::InboundChannel,
        sink_name: &str,
    );

    /// `GetTabSourceId()`: the tab of the active mirroring session, if any.
    fn get_tab_source_id(&self) -> Option<FrameTreeNodeId>;

    /// `GetMirroringStats(json_stats_cb)`: calls `json_stats_cb` with the
    /// statistics of the current mirroring sessions.
    fn get_mirroring_stats(&mut self, json_stats_cb: Box<dyn FnOnce(Value)>);

    /// `Pause(on_paused_callback)`: pauses the current mirroring session through
    /// the VideoCaptureHost.
    fn pause(&mut self, on_paused_callback: Box<dyn FnOnce()>);

    /// `Resume(on_resumed_callback)`: resumes the current mirroring session
    /// through the VideoCaptureHost.
    fn resume(&mut self, on_resumed_callback: Box<dyn FnOnce()>);
}

/// `mirroring::MirroringServiceHost::GetWeakPtr()`: a weak handle to a host.
/// The host must be in an `Rc`, which is how its owners keep it.
pub fn get_weak_ptr<H: MirroringServiceHost + ?Sized>(host: &Rc<H>) -> Weak<H> {
    Rc::downgrade(host)
}

/// `mirroring::MirroringServiceHostFactory`: creates the hosts. Must be used on
/// the UI thread.
pub trait MirroringServiceHostFactory {
    /// The host that the factory creates.
    type Host: MirroringServiceHost;

    /// `GetForTab(frame_tree_node_id)`: a host for the tab.
    fn get_for_tab(&self, frame_tree_node_id: FrameTreeNodeId) -> Box<Self::Host>;

    /// `GetForDesktop(media_id)`: a host for the desktop, or for the screen or
    /// window with `media_id`.
    fn get_for_desktop(&self, media_id: Option<&str>) -> Box<Self::Host>;

    /// `GetForOffscreenTab(presentation_url, presentation_id,
    /// frame_tree_node_id)`: a host for an offscreen tab.
    fn get_for_offscreen_tab(
        &self,
        presentation_url: &GURL,
        presentation_id: &str,
        frame_tree_node_id: FrameTreeNodeId,
    ) -> Box<Self::Host>;
}
