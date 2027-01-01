// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/public/cpp/vr_device_provider.h` and its `.cc`.
//!
//! Both classes are traits. The mojom types of the C++ (`XRDeviceId`,
//! `XRDeviceDataPtr`, `XRRuntime`) and `content::WebContents` have no crate in
//! this tree. The traits take them as associated types, which the caller
//! chooses.

use crate::xr_frame_sink_client::XrFrameSinkClientFactory;

/// `device::VRDeviceProviderClient`: receives the runtimes that a provider
/// adds and removes.
pub trait VrDeviceProviderClient {
    /// `device::mojom::XRDeviceId`.
    type DeviceId;
    /// `device::mojom::XRDeviceDataPtr`.
    type DeviceData;
    /// `mojo::PendingRemote<device::mojom::XRRuntime>`.
    type Runtime;
    /// The root compositor frame sink parameters of the factory.
    type RootCompositorFrameSinkParams;

    /// Adds a runtime with its id and data.
    fn add_runtime(
        &mut self,
        id: Self::DeviceId,
        device_data: Self::DeviceData,
        runtime: Self::Runtime,
    );

    /// Removes the runtime with the given id.
    fn remove_runtime(&mut self, id: Self::DeviceId);

    /// Called when the provider has finished its initialization.
    fn on_provider_initialized(&mut self);

    /// The factory of the frame sink clients of this client.
    fn get_xr_frame_sink_client_factory(
        &mut self,
    ) -> XrFrameSinkClientFactory<Self::RootCompositorFrameSinkParams>;
}

/// `device::VRDeviceProvider`.
pub trait VrDeviceProvider {
    /// `content::WebContents`, which the caller provides.
    type WebContents: ?Sized;
    /// The client type of this provider.
    type Client: VrDeviceProviderClient;

    /// Initializes the provider. `initializing_web_contents` is usable
    /// synchronously, but the provider does not own it. The client must
    /// outlive the provider. Called only once.
    fn initialize(
        &mut self,
        client: &mut Self::Client,
        initializing_web_contents: &Self::WebContents,
    );

    /// Returns true when the initialization is complete.
    fn initialized(&self) -> bool;
}
