// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/clipboard_image_model_factory.h` and `.cc`: renders the
//! clipboard history items as images.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;
use ui_base_s1::image_model::ImageModel;
use ui_base_s3::data_transfer_endpoint::DataTransferEndpoint;
use ui_gfx_s1::geometry::size::Size;

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn ClipboardImageModelFactory>>> =
        const { RefCell::new(None) };
}

/// `ash::ClipboardImageModelFactory::ImageModelCallback`.
pub type ImageModelCallback = Box<dyn FnOnce(ImageModel)>;

/// `ash::ClipboardImageModelFactory`.
pub trait ClipboardImageModelFactory {
    /// Asynchronously renders `html_markup`, identified by `id`. The rendered
    /// image is passed to `callback`, as long as the request is not canceled.
    /// If the request times out, an empty image model is passed.
    fn render(
        &self,
        id: &UnguessableToken,
        html_markup: &str,
        bounding_box_size: Size,
        data_src: Option<&DataTransferEndpoint>,
        callback: ImageModelCallback,
    );

    /// Stops rendering the request `id`.
    fn cancel_request(&self, id: &UnguessableToken);

    /// Cancels all pending and running requests.
    fn cancel_all_requests(&self);

    /// Until this is called, requests are queued.
    fn activate(&self);

    /// Pauses rendering requests after `activate`.
    fn deactivate(&self);

    /// Renders all currently pending requests.
    fn render_current_pending_requests(&self);

    /// Cleans up the references to the profile during shutdown.
    fn on_shutdown(&self);
}

impl dyn ClipboardImageModelFactory {
    /// `ClipboardImageModelFactory::Get()`.
    pub fn get() -> Option<Rc<dyn ClipboardImageModelFactory>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `factory` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another factory of this thread is still registered.
pub fn register(
    factory: &Rc<dyn ClipboardImageModelFactory>,
) -> Registration<dyn ClipboardImageModelFactory> {
    singleton::register(&INSTANCE, factory)
}
