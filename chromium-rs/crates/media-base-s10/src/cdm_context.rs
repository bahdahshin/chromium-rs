// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_context.h` and `.cc`: the context of a content
//! decryption module (CDM) that a media player uses.
//!
//! The Windows, Android and Fuchsia accessors are left out, as the C++ only
//! compiles them there. The ChromeOS accessor returns a class of the ChromeOS
//! CDM factory daemon, which no crate has. Its return type is the marker
//! trait [`ChromeOsCdmContext`].

use std::rc::Rc;

use chromium_base::token::UnguessableToken;
use media_base_s5::renderer::RendererType;

use crate::callback_registry::CallbackRegistration;
use crate::decryptor::Decryptor;

/// `CdmContext::Event`: an event in a CDM that a media player should know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdmEvent {
    /// A key is newly usable, e.g. a new key is available, or a previously
    /// expired key has been renewed.
    HasAdditionalUsableKey,
    /// A hardware reset happened. Some hardware context, e.g. the hardware
    /// decoder context, may be lost.
    HardwareContextReset,
}

/// `CdmContext::EventCB`: notified of a [`CdmEvent`]. Shared, so that it can be
/// posted to other threads.
pub type EventCb = Rc<dyn Fn(CdmEvent)>;

/// The ChromeOS `CdmContext` accessor's return type. The class is not ported
/// (it is in no crate), so this marker trait stands in for it.
pub trait ChromeOsCdmContext {}

/// `CdmContext`. The default methods are the C++ defaults: no event
/// registration, no decryptor, no CDM id and no required renderer.
pub trait CdmContext {
    /// `CdmContext::RegisterEventCB`: registers `event_cb`. Returns `None` when
    /// the registration fails. The caller keeps the returned registration to
    /// keep the callback. Dropping it unregisters the callback.
    fn register_event_cb(&mut self, event_cb: EventCb) -> Option<Box<dyn CallbackRegistration>> {
        let _ = event_cb;
        None
    }

    /// `CdmContext::GetDecryptor`: the decryptor of the CDM. `None` when the
    /// CDM has no decryptor, as for platform CDMs where decryption happens
    /// along with decoding.
    fn get_decryptor(&mut self) -> Option<&mut dyn Decryptor> {
        None
    }

    /// `CdmContext::GetCdmId`: an ID that finds a remote CDM, in which case
    /// this CDM is a proxy to it. `None` when a remote CDM is not supported,
    /// e.g. when this CDM is a local one.
    fn get_cdm_id(&self) -> Option<UnguessableToken> {
        None
    }

    /// `CdmContext::GetRequiredRendererType`: the renderer type that this CDM
    /// requires, or `None` when the CDM works with the default renderer.
    fn get_required_renderer_type(&self) -> Option<RendererType> {
        None
    }

    /// `CdmContext::GetChromeOsCdmContext`: the ChromeOS CDM context, when the
    /// context is backed by the ChromeOS CDM factory daemon. `None` otherwise.
    fn get_chrome_os_cdm_context(&mut self) -> Option<&mut dyn ChromeOsCdmContext> {
        None
    }
}

/// `CdmContext::CdmIdToString`: the CDM ID as text, or `"null"` for no ID.
pub fn cdm_id_to_string(cdm_id: Option<&UnguessableToken>) -> String {
    match cdm_id {
        Some(id) => id.to_string(),
        None => "null".to_string(),
    }
}

/// `CdmContextRef`: keeps a [`CdmContext`] alive while it lives.
pub trait CdmContextRef {
    /// Returns the CDM context, which stays alive as long as this reference
    /// does. This never returns nothing.
    fn get_cdm_context(&mut self) -> &mut dyn CdmContext;
}
