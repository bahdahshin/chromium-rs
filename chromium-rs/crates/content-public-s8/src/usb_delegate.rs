// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/usb_delegate.h`: the delegate that decides
//! which USB devices a page may use.
//!
//! The page, the chooser, the WebUSB request types and their callbacks are in
//! other slices, so they are associated types of `UsbDelegate`.

use std::rc::Weak;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbDevice, UsbDeviceClient, UsbDeviceInfo,
};
use content_public_s2::browser_context::BrowserContext;
use content_public_s7::stand_ins::RenderFrameHost;
use url_s3::origin::Origin;

/// `UsbDelegate::Observer`. All methods are pure virtual in the C++ code.
pub trait UsbDelegateObserver {
    fn on_device_added(&self, device: &UsbDeviceInfo);
    fn on_device_removed(&self, device: &UsbDeviceInfo);
    fn on_device_manager_connection_error(&self);
    fn on_permission_revoked(&self, origin: &Origin);
}

/// `content::UsbDelegate`.
pub trait UsbDelegate {
    /// `content::BrowserContext` of the calls that take one.
    type Context: BrowserContext;
    /// `content::Page`.
    type Page: ?Sized;
    /// `content::UsbChooser`, returned by `run_chooser`.
    type Chooser: ?Sized;
    /// `blink::mojom::WebUsbRequestDeviceOptionsPtr`.
    type RequestDeviceOptions;
    /// `blink::mojom::WebUsbService::GetPermissionCallback`.
    type GetPermissionCallback;
    /// `blink::mojom::WebUsbService::GetDevicesCallback`.
    type GetDevicesCallback;

    /// `AdjustProtectedInterfaceClasses`: changes `classes` in place.
    fn adjust_protected_interface_classes(
        &self,
        browser_context: &Self::Context,
        origin: &Origin,
        frame: Option<&dyn RenderFrameHost>,
        classes: &mut Vec<u8>,
    );

    /// `RunChooser`.
    fn run_chooser(
        &self,
        frame: &dyn RenderFrameHost,
        options: Self::RequestDeviceOptions,
        callback: Self::GetPermissionCallback,
    ) -> Box<Self::Chooser>;

    /// `PageMayUseUsb`.
    fn page_may_use_usb(&self, page: &Self::Page) -> bool;

    /// `CanRequestDevicePermission`.
    fn can_request_device_permission(
        &self,
        browser_context: &Self::Context,
        origin: &Origin,
    ) -> bool;

    /// `RevokeDevicePermissionWebInitiated`.
    fn revoke_device_permission_web_initiated(
        &self,
        browser_context: &Self::Context,
        origin: &Origin,
        device: &UsbDeviceInfo,
    );

    /// `GetDeviceInfo`: `None` where the C++ returns a null pointer.
    fn get_device_info(&self, browser_context: &Self::Context, guid: &str)
        -> Option<UsbDeviceInfo>;

    /// `HasDevicePermission`.
    fn has_device_permission(
        &self,
        browser_context: &Self::Context,
        frame: Option<&dyn RenderFrameHost>,
        origin: &Origin,
        device_info: &UsbDeviceInfo,
    ) -> bool;

    /// `GetDevices`.
    fn get_devices(&self, browser_context: &Self::Context, callback: Self::GetDevicesCallback);

    /// `GetDevice`.
    fn get_device(
        &self,
        browser_context: &Self::Context,
        guid: &str,
        blocked_interface_classes: &[u8],
        device_receiver: PendingReceiver<dyn UsbDevice>,
        device_client: PendingRemote<dyn UsbDeviceClient>,
    );

    /// `AddObserver`. The observer is held weakly.
    fn add_observer(
        &self,
        browser_context: &Self::Context,
        observer: Weak<dyn UsbDelegateObserver>,
    );

    /// `RemoveObserver`.
    fn remove_observer(
        &self,
        browser_context: &Self::Context,
        observer: &Weak<dyn UsbDelegateObserver>,
    );

    /// `IsServiceWorkerAllowedForOrigin`.
    fn is_service_worker_allowed_for_origin(&self, origin: &Origin) -> bool;

    /// `IncrementConnectionCount`.
    fn increment_connection_count(&self, browser_context: &Self::Context, origin: &Origin);

    /// `DecrementConnectionCount`.
    fn decrement_connection_count(&self, browser_context: &Self::Context, origin: &Origin);
}
