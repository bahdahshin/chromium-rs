// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/smart_card_delegate.h`.

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s7::stand_ins::RenderFrameHost;

/// `SmartCardDelegate::PermissionObserver`: a `base::CheckedObserver`.
pub trait SmartCardPermissionObserver {
    /// `OnPermissionRevoked(origin)`.
    fn on_permission_revoked(&self, origin: &url_s3::origin::Origin);
}

/// `content::SmartCardDelegate`.
pub trait SmartCardDelegate {
    /// `device::mojom::SmartCardContextFactory`. The mojom binding is not
    /// generated in this slice, so the remote is an associated type.
    type SmartCardContextFactoryRemote;

    /// `GetSmartCardContextFactory(rfh)`.
    fn get_smart_card_context_factory(
        &self,
        render_frame_host: &dyn RenderFrameHost,
    ) -> Self::SmartCardContextFactoryRemote;
    /// `IsPermissionBlocked(rfh)`.
    fn is_permission_blocked(&self, render_frame_host: &dyn RenderFrameHost) -> bool;
    /// `HasReaderPermission(rfh, reader_name)`.
    fn has_reader_permission(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        reader_name: &str,
    ) -> bool;
    /// `NotifyConnectionUsed(rfh)`.
    fn notify_connection_used(&self, render_frame_host: &dyn RenderFrameHost);
    /// `NotifyLastConnectionLost(rfh)`.
    fn notify_last_connection_lost(&self, render_frame_host: &dyn RenderFrameHost);
    /// `AddObserver(rfh, observer)`.
    fn add_observer(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        observer: std::rc::Rc<dyn SmartCardPermissionObserver>,
    );
    /// `RemoveObserver(rfh, observer)`.
    fn remove_observer(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        observer: &std::rc::Rc<dyn SmartCardPermissionObserver>,
    );
    /// `RequestReaderPermission(rfh, reader_name, callback)`.
    fn request_reader_permission(
        &self,
        render_frame_host: &dyn RenderFrameHost,
        reader_name: &str,
        callback: Box<dyn FnOnce(bool)>,
    );
    /// `SetEmulationFactory(frame_id, factory_getter)`.
    fn set_emulation_factory(
        &self,
        frame_id: GlobalRenderFrameHostId,
        factory_getter: Box<dyn Fn() -> Self::SmartCardContextFactoryRemote>,
    );
    /// `ClearEmulationFactory(frame_id)`.
    fn clear_emulation_factory(&self, frame_id: GlobalRenderFrameHostId);
}
