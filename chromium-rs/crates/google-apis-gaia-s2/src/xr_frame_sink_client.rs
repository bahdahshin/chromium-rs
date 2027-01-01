// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/public/cpp/xr_frame_sink_client.h` and its `.cc`.
//!
//! `XrFrameSinkClient` is a trait. The C++ `viz::mojom::RootCompositorFrameSinkParamsPtr`
//! has no crate in this tree, so the trait takes it as the associated type
//! `RootCompositorFrameSinkParams`. The caller chooses that type.

use chromium_mojom::services::viz::public::mojom::compositing::frame_sink_id::FrameSinkId;
use chromium_mojom::services::viz::public::mojom::compositing::surface_id::SurfaceId;
use services_network_s3::renderer_process_id::RendererProcessId;

/// `device::DomOverlaySetup`: whether DOMOverlay should be set up, and whether
/// the initialization should fail when it cannot be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DomOverlaySetup {
    #[default]
    None,
    Required,
    Optional,
}

/// `device::XrFrameSinkClient`.
///
/// Registers and unregisters a `RootCompositorFrameSink` for a XR runtime, on
/// the UI thread. The methods that the C++ says may be called from any thread
/// are still plain methods here: the caller decides the thread.
pub trait XrFrameSinkClient {
    /// The root compositor frame sink parameters (`viz::mojom::RootCompositorFrameSinkParams`).
    type RootCompositorFrameSinkParams;

    /// Registers and sets up a RootCompositorFrameSink. `on_initialized` runs
    /// on the UI thread. If a `SurfaceId` is returned through it, the
    /// compositor can render DOM content.
    fn initialize_root_compositor_frame_sink(
        &mut self,
        root_params: Self::RootCompositorFrameSinkParams,
        dom_setup: DomOverlaySetup,
        on_initialized: Box<dyn FnOnce()>,
    );

    /// Shuts down a RootCompositorFrameSink when its drawing surface is
    /// destroyed. Called on the UI thread.
    fn surface_destroyed(&mut self);

    /// The `SurfaceId` of the DOM content to render, if any.
    fn get_dom_surface(&mut self) -> Option<SurfaceId>;

    /// `FrameSinkId()`.
    fn frame_sink_id(&mut self) -> FrameSinkId;
}

/// `device::XrFrameSinkClientFactory`: creates a client for a renderer frame.
/// It runs on the UI thread, so the client is created and destroyed there.
pub type XrFrameSinkClientFactory<P> = Box<
    dyn Fn(RendererProcessId, i32) -> Box<dyn XrFrameSinkClient<RootCompositorFrameSinkParams = P>>,
>;
