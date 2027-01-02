// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/host/glic_web_contents_manager.{h,cc}`.
//!
//! The C++ class is an interface with default methods. Here it is a trait. The
//! types that it names but does not use in this file (`Host`, the modal dialog
//! delegate, the guest contents manager and `WebContents`) are associated types,
//! so that the implementor chooses them.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_browser_s5::glic_enums::{GuestState, ZoomSource};
use chromium_base::observers::{CallbackList, Subscription};
use content_public_s2::visibility::Visibility;

/// `WebContentsChangedCallback`: runs with the active WebContents.
pub type WebContentsChangedCallback<W> = Box<dyn for<'a> Fn(Option<&'a W>)>;

/// `glic::mojom::ZoomAction`, from `glic_webui.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoomAction {
    ZoomIn,
    ZoomOut,
    Reset,
}

/// Callbacks that run once, as `base::OnceClosureList` does.
#[derive(Default)]
pub struct OnceClosureList {
    callbacks: CallbackList<()>,
}

impl OnceClosureList {
    /// `Add`: the callback runs at the next `notify`, unless the subscription
    /// is dropped first.
    pub fn add(&self, callback: Box<dyn FnOnce()>) -> Subscription {
        let slot = Rc::new(RefCell::new(Some(callback)));
        self.callbacks.add(move |_| {
            let taken = slot.borrow_mut().take();
            if let Some(callback) = taken {
                callback();
            }
        })
    }

    /// `Notify`: runs the callbacks that are still registered, in order.
    pub fn notify(&self) {
        self.callbacks.notify(&());
    }
}

/// The part of `GlicWebContentsManager` that is not virtual: the callbacks that
/// run when the manager is destroyed. An implementor embeds it, and calls
/// [`GlicWebContentsManagerBase::notify_will_destroy`] in its `Drop`.
#[derive(Default)]
pub struct GlicWebContentsManagerBase {
    will_destroy_callbacks: OnceClosureList,
}

impl GlicWebContentsManagerBase {
    /// `AddWillDestroyCallback`.
    pub fn add_will_destroy_callback(&self, callback: Box<dyn FnOnce()>) -> Subscription {
        self.will_destroy_callbacks.add(callback)
    }

    /// Runs the `AddWillDestroyCallback` callbacks, as the C++ destructor does.
    pub fn notify_will_destroy(&self) {
        self.will_destroy_callbacks.notify();
    }
}

/// `glic::GlicWebContentsManager`.
pub trait GlicWebContentsManager {
    /// `glic::Host`: the panel host that the manager is attached to.
    type Host: ?Sized;
    /// `ScopedModalDialogManagerDelegate`.
    type ModalDialogManagerDelegate: ?Sized;
    /// `GlicGuestContentsManager`: owns the guest contents and the client
    /// connection.
    type GuestContentsManager: ?Sized;
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `AttachToHost`. Called exactly once when the manager is connected to a
    /// live panel host.
    fn attach_to_host(&mut self, host: &Self::Host);

    /// `AttachModalDialogManagerDelegate`: attaches `delegate` to all the
    /// managed WebContents.
    fn attach_modal_dialog_manager_delegate(
        &mut self,
        delegate: &mut Self::ModalDialogManagerDelegate,
    );

    /// `SetVisibility`: sets the visibility of the managed WebContents.
    fn set_visibility(&mut self, visibility: Visibility);

    /// `active_web_contents`: the WebContents presented in the view hierarchy,
    /// or `None` while warming, hidden, or showing the native loading placeholder.
    fn active_web_contents(&self) -> Option<&Self::WebContents>;

    /// `IsShowingNativeLoading`.
    fn is_showing_native_loading(&self) -> bool {
        false
    }

    /// `OnPanelSizeChanged`.
    fn on_panel_size_changed(&mut self) {}

    /// `RegisterNativeLoadingChangedCallback`: the callback runs whenever
    /// `is_showing_native_loading` changes. The default never runs it.
    fn register_native_loading_changed_callback(
        &self,
        _callback: Box<dyn Fn(bool)>,
    ) -> Option<Subscription> {
        None
    }

    /// `overlay_contents`: the overlay WebUI WebContents, or `None`.
    fn overlay_contents(&self) -> Option<&Self::WebContents>;

    /// `guest_contents`: the WebClient WebContents, or `None`.
    fn guest_contents(&self) -> Option<&Self::WebContents>;

    /// `GetGuestState`: what the guest is showing, or `None` if unavailable.
    fn get_guest_state(&self) -> Option<GuestState> {
        None
    }

    /// `RegisterWebContentsChangedCallback`: runs when the active WebContents
    /// changes.
    fn register_web_contents_changed_callback(
        &self,
        callback: WebContentsChangedCallback<Self::WebContents>,
    ) -> Subscription;

    /// `guest_contents_manager`.
    fn guest_contents_manager(&mut self) -> &mut Self::GuestContentsManager;

    /// `ShouldReloadOnShow`: an error from which a reload may recover.
    fn should_reload_on_show(&self) -> bool;

    /// `IsCrashed`: whether the manager or a managed WebContents has crashed.
    fn is_crashed(&self) -> bool;

    /// `Zoom`: a zoom action on the guest contents.
    fn zoom(&mut self, _zoom_action: ZoomAction, _source: ZoomSource) {}

    /// `SetErrorCallback`: runs when the manager needs a reload.
    fn set_error_callback(&mut self, _callback: Box<dyn Fn()>) {}

    /// `AddWillDestroyCallback`: the callback runs when the manager is destroyed.
    fn add_will_destroy_callback(&self, callback: Box<dyn FnOnce()>) -> Subscription;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn will_destroy_callbacks_run_once_on_notify() {
        let base = GlicWebContentsManagerBase::default();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let subscription = base.add_will_destroy_callback(Box::new(move || {
            counter.set(counter.get() + 1);
        }));
        base.notify_will_destroy();
        base.notify_will_destroy();
        assert_eq!(count.get(), 1);
        drop(subscription);
    }

    #[test]
    fn dropped_subscription_does_not_run_the_callback() {
        let base = GlicWebContentsManagerBase::default();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let subscription = base.add_will_destroy_callback(Box::new(move || {
            counter.set(counter.get() + 1);
        }));
        drop(subscription);
        base.notify_will_destroy();
        assert_eq!(count.get(), 0);
    }
}
