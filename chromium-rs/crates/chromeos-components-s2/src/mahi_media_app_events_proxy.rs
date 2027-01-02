// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mahi/public/cpp/mahi_media_app_events_proxy.h`
//! and `.cc`.
//!
//! The C++ keeps the current proxy in a process-wide pointer, which the
//! constructor sets and the destructor clears. Here that pointer is per
//! thread and holds a `Weak`, so it does not keep the proxy alive.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;
use ui_gfx_s2::geometry::rect::Rect;

/// `MahiMediaAppEventsProxy::Observer`. The methods that the C++ does not
/// override have empty bodies here too.
pub trait MahiMediaAppEventsObserver {
    fn on_pdf_get_focus(&self, _client_id: UnguessableToken) {}
    /// The context menu here is not the system context menu but the one
    /// implemented by the media app.
    fn on_pdf_context_menu_shown(&self, _anchor: &Rect) {}
    fn on_pdf_context_menu_hide(&self) {}
    fn on_pdf_closed(&self, _client_id: UnguessableToken) {}
}

/// `chromeos::MahiMediaAppEventsProxy`: the pure virtual methods.
pub trait MahiMediaAppEventsProxy {
    fn on_pdf_get_focus(&self, client_id: UnguessableToken);
    fn on_pdf_context_menu_shown(&self, client_id: UnguessableToken, anchor: &Rect);
    fn on_pdf_context_menu_hide(&self);
    fn on_pdf_closed(&self, client_id: UnguessableToken);
    fn add_observer(&self, observer: Weak<dyn MahiMediaAppEventsObserver>);
    fn remove_observer(&self, observer: &Weak<dyn MahiMediaAppEventsObserver>);
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn MahiMediaAppEventsProxy>>> =
        const { RefCell::new(None) };
    /// Set while a [`ScopedMahiMediaAppEventsProxySetter`] exists.
    static SETTER_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// `MahiMediaAppEventsProxy::Get()`: the current proxy, if any.
pub fn get() -> Option<Rc<dyn MahiMediaAppEventsProxy>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes a proxy the instance that [`get`] returns, as the C++ constructor of
/// `MahiMediaAppEventsProxy` does. Dropping the guard ends it, as the C++
/// destructor does.
pub struct MahiMediaAppEventsProxyRegistration {
    proxy: Weak<dyn MahiMediaAppEventsProxy>,
}

impl MahiMediaAppEventsProxyRegistration {
    pub fn new(proxy: &Rc<dyn MahiMediaAppEventsProxy>) -> Self {
        INSTANCE.with(|instance| {
            debug_assert!(instance.borrow().is_none(), "a proxy is already registered");
            *instance.borrow_mut() = Some(Rc::downgrade(proxy));
        });
        Self {
            proxy: Rc::downgrade(proxy),
        }
    }
}

impl Drop for MahiMediaAppEventsProxyRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.proxy));
            debug_assert!(is_this, "the registered proxy is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

/// `ScopedMahiMediaAppEventsProxySetter`: replaces the current proxy until it
/// is dropped. Only one exists at a time; a second one panics, as the C++
/// `NOTREACHED()` does.
pub struct ScopedMahiMediaAppEventsProxySetter {
    real_proxy_instance: Option<Weak<dyn MahiMediaAppEventsProxy>>,
}

impl ScopedMahiMediaAppEventsProxySetter {
    pub fn new(proxy: Option<&Rc<dyn MahiMediaAppEventsProxy>>) -> Self {
        assert!(
            !SETTER_ACTIVE.with(Cell::get),
            "only one scoped proxy setter at a time"
        );
        SETTER_ACTIVE.with(|active| active.set(true));
        // Save the real instance and replace it with the given one.
        let real_proxy_instance = INSTANCE.with(|instance| instance.borrow().clone());
        INSTANCE.with(|instance| *instance.borrow_mut() = proxy.map(Rc::downgrade));
        Self {
            real_proxy_instance,
        }
    }
}

impl Drop for ScopedMahiMediaAppEventsProxySetter {
    fn drop(&mut self) {
        SETTER_ACTIVE.with(|active| active.set(false));
        let real = self.real_proxy_instance.take();
        INSTANCE.with(|instance| *instance.borrow_mut() = real);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls it gets.
    #[derive(Default)]
    struct FakeProxy {
        focus_calls: RefCell<Vec<UnguessableToken>>,
        observers: RefCell<Vec<Weak<dyn MahiMediaAppEventsObserver>>>,
    }

    impl MahiMediaAppEventsProxy for FakeProxy {
        fn on_pdf_get_focus(&self, client_id: UnguessableToken) {
            self.focus_calls.borrow_mut().push(client_id);
        }
        fn on_pdf_context_menu_shown(&self, _client_id: UnguessableToken, _anchor: &Rect) {}
        fn on_pdf_context_menu_hide(&self) {}
        fn on_pdf_closed(&self, _client_id: UnguessableToken) {}
        fn add_observer(&self, observer: Weak<dyn MahiMediaAppEventsObserver>) {
            self.observers.borrow_mut().push(observer);
        }
        fn remove_observer(&self, observer: &Weak<dyn MahiMediaAppEventsObserver>) {
            self.observers
                .borrow_mut()
                .retain(|existing| !Weak::ptr_eq(existing, observer));
        }
    }

    struct NoopObserver;
    impl MahiMediaAppEventsObserver for NoopObserver {}

    fn token() -> UnguessableToken {
        UnguessableToken::create(&chromium_base::token::SystemRandom)
    }

    #[test]
    fn get_is_empty_until_a_proxy_is_registered() {
        assert!(get().is_none());
        let proxy: Rc<dyn MahiMediaAppEventsProxy> = Rc::new(FakeProxy::default());
        {
            let _registration = MahiMediaAppEventsProxyRegistration::new(&proxy);
            assert!(get().is_some());
        }
        assert!(get().is_none());
    }

    #[test]
    fn setter_replaces_and_restores_the_instance() {
        let real: Rc<dyn MahiMediaAppEventsProxy> = Rc::new(FakeProxy::default());
        let _registration = MahiMediaAppEventsProxyRegistration::new(&real);
        let fake: Rc<dyn MahiMediaAppEventsProxy> = Rc::new(FakeProxy::default());
        {
            let _setter = ScopedMahiMediaAppEventsProxySetter::new(Some(&fake));
            assert!(get().is_some_and(|current| Rc::ptr_eq(&current, &fake)));
        }
        assert!(get().is_some_and(|current| Rc::ptr_eq(&current, &real)));
    }

    #[test]
    #[should_panic(expected = "only one scoped proxy setter")]
    fn second_setter_panics() {
        let _outer = ScopedMahiMediaAppEventsProxySetter::new(None);
        let _inner = ScopedMahiMediaAppEventsProxySetter::new(None);
    }

    #[test]
    fn observers_are_added_and_removed_by_identity() {
        let proxy = FakeProxy::default();
        let observer: Rc<dyn MahiMediaAppEventsObserver> = Rc::new(NoopObserver);
        let weak = Rc::downgrade(&observer);
        proxy.add_observer(weak.clone());
        assert_eq!(proxy.observers.borrow().len(), 1);
        proxy.remove_observer(&weak);
        assert!(proxy.observers.borrow().is_empty());
    }

    #[test]
    fn focus_is_forwarded_to_the_registered_proxy() {
        let fake = Rc::new(FakeProxy::default());
        let proxy: Rc<dyn MahiMediaAppEventsProxy> = fake.clone();
        let _registration = MahiMediaAppEventsProxyRegistration::new(&proxy);
        let client = token();
        if let Some(current) = get() {
            current.on_pdf_get_focus(client);
        }
        assert_eq!(fake.focus_calls.borrow().as_slice(), &[client]);
    }
}
