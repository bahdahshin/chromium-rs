// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/remote_cocoa/browser/application_host.h`.
//!
//! The class is the browser side of the `NSApplication` of an app shim. The
//! generated `remote_cocoa` mojom is not in the tree, so the application
//! remote is the type parameter `A`, and the caller binds it. The constructor
//! body, the destructor and `GetForNativeView` are defined in
//! `application_host.mm`, which is not in the tree. The constructor here only
//! stores its arguments. The destructor does not notify the observers. The
//! lookup of `GetForNativeView` is the trait [`NativeViewApplicationHosts`].

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `remote_cocoa::ApplicationHost::Observer`.
pub trait ApplicationHostObserver<A: ?Sized + 'static> {
    /// `OnApplicationHostDestroying(host)`.
    fn on_application_host_destroying(&self, host: &ApplicationHost<A>);
}

/// `remote_cocoa::ApplicationHost`.
pub struct ApplicationHost<A: ?Sized + 'static> {
    /// `application_remote_`: the remote of the app shim, or `None` when the
    /// caller did not bind one.
    application_remote: Option<Box<A>>,
    /// `bundle_id_`.
    bundle_id: String,
    /// `observers_`. Observers are held weakly, as in `base::ObserverList`.
    observers: ObserverList<dyn ApplicationHostObserver<A>>,
}

impl<A: ?Sized + 'static> ApplicationHost<A> {
    /// `ApplicationHost(receiver, bundle_id)`. `application` is the remote
    /// that the caller bound to the pending receiver.
    pub fn new(application: Option<Box<A>>, bundle_id: String) -> Self {
        Self {
            application_remote: application,
            bundle_id,
            observers: ObserverList::default(),
        }
    }

    /// `GetApplication()`: the remote, or `None` when there is none.
    pub fn get_application(&self) -> Option<&A> {
        self.application_remote.as_deref()
    }

    /// `AddObserver(observer)`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn ApplicationHostObserver<A>>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn ApplicationHostObserver<A>>) {
        self.observers.remove(observer);
    }

    /// `bundle_id()`: the bundle identifier of the app shim.
    pub fn bundle_id(&self) -> &str {
        &self.bundle_id
    }
}

/// `ApplicationHost::GetForNativeView(view)`: the host of the app shim that
/// owns a native view. The registry of the hosts is platform state, so it is
/// supplied by the platform through this trait.
pub trait NativeViewApplicationHosts<A: ?Sized + 'static> {
    /// `gfx::NativeView`.
    type NativeView;

    /// `GetForNativeView(view)`: the host, or `None` when the view has none.
    fn get_for_native_view(&self, view: Self::NativeView) -> Option<&ApplicationHost<A>>;
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A stand-in for `mojom::Application`.
    struct FakeApplication {
        name: &'static str,
    }

    /// An observer that records the bundle identifiers of the hosts it is told about.
    #[derive(Default)]
    struct RecordingObserver {
        destroyed: RefCell<Vec<String>>,
    }

    impl ApplicationHostObserver<FakeApplication> for RecordingObserver {
        fn on_application_host_destroying(&self, host: &ApplicationHost<FakeApplication>) {
            self.destroyed
                .borrow_mut()
                .push(host.bundle_id().to_owned());
        }
    }

    #[test]
    fn stores_the_bundle_id_and_the_application() {
        let host = ApplicationHost::new(
            Some(Box::new(FakeApplication { name: "shim" })),
            "com.example.shim".to_owned(),
        );
        assert_eq!(host.bundle_id(), "com.example.shim");
        assert_eq!(host.get_application().map(|app| app.name), Some("shim"));
    }

    #[test]
    fn application_is_none_when_not_bound() {
        let host: ApplicationHost<FakeApplication> = ApplicationHost::new(None, String::new());
        assert!(host.get_application().is_none());
        assert_eq!(host.bundle_id(), "");
    }

    #[test]
    fn observers_are_added_once_and_removed() {
        let host: ApplicationHost<FakeApplication> = ApplicationHost::new(None, String::new());
        let observer: Rc<dyn ApplicationHostObserver<FakeApplication>> =
            Rc::new(RecordingObserver::default());
        host.add_observer(&observer);
        host.add_observer(&observer);
        assert!(host.observers.has(&observer));
        host.remove_observer(&observer);
        assert!(!host.observers.has(&observer));
    }
}
