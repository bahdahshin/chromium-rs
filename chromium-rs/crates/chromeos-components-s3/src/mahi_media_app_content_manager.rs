// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mahi/public/cpp/mahi_media_app_content_manager.h`
//! and `.cc`.
//!
//! The C++ keeps the current instance in a process-wide pointer, which the
//! constructor sets and the destructor clears. Here that pointer is per thread
//! and holds a `Weak`, as in `mahi_media_app_events_proxy`.
//!
//! `ash::MahiMediaAppClient` (`chrome/browser/ash/mahi/media_app`) and
//! `aura::Window` are not ported by any crate. The client is taken as a trait
//! object, and the window as `&dyn Any`, which the implementation can
//! downcast.
//!
//! The C++ `std::string` and `std::u16string_view` values are passed as `String`
//! and `&[u16]`. The selected text and the file name come from the UI, and are
//! kept as they are.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_components_s2::mahi_types::MahiGetContentCallback;
use chromeos_components_s2::mahi_util::ButtonType;
use chromium_base::token::UnguessableToken;
use ui_gfx_s2::geometry::rect::Rect;

/// `ash::MahiMediaAppClient`: a client of the media app content manager. The
/// manager only stores it, and calls it through the implementation.
pub trait MahiMediaAppClient {}

/// `MahiMediaAppContentManager`: the media app PDF content provider of the
/// Mahi feature. The methods take `&self`; an implementation keeps its state in
/// cells. The field `active_client_id_` of the C++ base class is a value that
/// the implementation stores, and [`active_client_id`] returns.
///
/// [`active_client_id`]: MahiMediaAppContentManager::active_client_id
pub trait MahiMediaAppContentManager {
    /// Keeps track of the current active client (i.e. the media app window).
    /// `None` is the empty token that the C++ default constructor gives.
    fn active_client_id(&self) -> Option<UnguessableToken>;

    /// Requests the attributes of the PDF file that is loaded in the media app.
    /// `client_id` makes it possible to get the info from a given client.
    fn get_file_name(&self, client_id: UnguessableToken) -> Option<String>;

    fn get_content(&self, client_id: UnguessableToken, callback: MahiGetContentCallback);

    /// Forwards a click of the Mahi context menu on the media app surface to
    /// the Mahi manager, which shows the pop-up UI and requests the service.
    fn on_mahi_context_menu_clicked(
        &self,
        display_id: i64,
        button_type: ButtonType,
        question: &[u16],
        mahi_menu_bounds: &Rect,
    );

    /// Client registration and removal.
    fn add_client(&self, client_id: UnguessableToken, client: Weak<dyn MahiMediaAppClient>);

    fn remove_client(&self, client_id: UnguessableToken);

    /// Whether the window is observed by the manager. Callers may suppress the
    /// focus events of this window, so that they do not override the media app
    /// PDF focus events.
    fn observing_window(&self, window: &dyn Any) -> bool;

    /// Tries to activate the window of `client_id`.
    fn activate_client_window(&self, client_id: UnguessableToken) -> bool;

    /// Sets the current user selected text.
    fn set_selected_text(&self, selected_text: &str);

    fn get_selected_text(&self) -> String;
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn MahiMediaAppContentManager>>> =
        const { RefCell::new(None) };
    /// Set while a [`ScopedMahiMediaAppContentManagerSetter`] exists.
    static SETTER_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// `MahiMediaAppContentManager::Get()`: the current manager, if any.
pub fn get() -> Option<Rc<dyn MahiMediaAppContentManager>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes a manager the instance that [`get`] returns, as the C++ constructor
/// does. Dropping the guard ends it, as the C++ destructor does.
pub struct MahiMediaAppContentManagerRegistration {
    manager: Weak<dyn MahiMediaAppContentManager>,
}

impl MahiMediaAppContentManagerRegistration {
    pub fn new(manager: &Rc<dyn MahiMediaAppContentManager>) -> Self {
        INSTANCE.with(|instance| {
            debug_assert!(
                instance.borrow().is_none(),
                "a manager is already registered"
            );
            *instance.borrow_mut() = Some(Rc::downgrade(manager));
        });
        Self {
            manager: Rc::downgrade(manager),
        }
    }
}

impl Drop for MahiMediaAppContentManagerRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.manager));
            debug_assert!(is_this, "the registered manager is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

/// `ScopedMahiMediaAppContentManagerSetter`: replaces the current manager until
/// it is dropped. Only one exists at a time; a second one panics, as the C++
/// `NOTREACHED()` does.
pub struct ScopedMahiMediaAppContentManagerSetter {
    real_content_manager_instance: Option<Weak<dyn MahiMediaAppContentManager>>,
}

impl ScopedMahiMediaAppContentManagerSetter {
    pub fn new(manager: Option<&Rc<dyn MahiMediaAppContentManager>>) -> Self {
        assert!(
            !SETTER_ACTIVE.with(Cell::get),
            "only one scoped manager setter at a time"
        );
        SETTER_ACTIVE.with(|active| active.set(true));
        // Save the real manager instance and replace it with the given one.
        let real_content_manager_instance = INSTANCE.with(|instance| instance.borrow().clone());
        INSTANCE.with(|instance| *instance.borrow_mut() = manager.map(Rc::downgrade));
        Self {
            real_content_manager_instance,
        }
    }
}

impl Drop for ScopedMahiMediaAppContentManagerSetter {
    fn drop(&mut self) {
        SETTER_ACTIVE.with(|active| active.set(false));
        let real = self.real_content_manager_instance.take();
        INSTANCE.with(|instance| *instance.borrow_mut() = real);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClient;
    impl MahiMediaAppClient for FakeClient {}

    /// Records the calls that reach it.
    #[derive(Default)]
    struct FakeManager {
        selected: RefCell<String>,
        clients: RefCell<Vec<UnguessableToken>>,
    }

    impl MahiMediaAppContentManager for FakeManager {
        fn active_client_id(&self) -> Option<UnguessableToken> {
            None
        }
        fn get_file_name(&self, _client_id: UnguessableToken) -> Option<String> {
            None
        }
        fn get_content(&self, _client_id: UnguessableToken, callback: MahiGetContentCallback) {
            callback(None);
        }
        fn on_mahi_context_menu_clicked(
            &self,
            _display_id: i64,
            _button_type: ButtonType,
            _question: &[u16],
            _mahi_menu_bounds: &Rect,
        ) {
        }
        fn add_client(&self, client_id: UnguessableToken, _client: Weak<dyn MahiMediaAppClient>) {
            self.clients.borrow_mut().push(client_id);
        }
        fn remove_client(&self, client_id: UnguessableToken) {
            self.clients.borrow_mut().retain(|id| *id != client_id);
        }
        fn observing_window(&self, _window: &dyn Any) -> bool {
            false
        }
        fn activate_client_window(&self, _client_id: UnguessableToken) -> bool {
            false
        }
        fn set_selected_text(&self, selected_text: &str) {
            *self.selected.borrow_mut() = selected_text.to_owned();
        }
        fn get_selected_text(&self) -> String {
            self.selected.borrow().clone()
        }
    }

    /// Whether two trait objects are the same allocation.
    fn same_object(
        a: &Rc<dyn MahiMediaAppContentManager>,
        b: &Rc<dyn MahiMediaAppContentManager>,
    ) -> bool {
        std::ptr::eq(Rc::as_ptr(a) as *const (), Rc::as_ptr(b) as *const ())
    }

    #[test]
    fn get_returns_the_registered_manager_until_it_is_dropped() {
        assert!(get().is_none());
        let manager: Rc<dyn MahiMediaAppContentManager> = Rc::new(FakeManager::default());
        {
            let _registration = MahiMediaAppContentManagerRegistration::new(&manager);
            assert!(get().is_some());
        }
        assert!(get().is_none());
    }

    #[test]
    fn scoped_setter_replaces_and_restores_the_instance() {
        let real: Rc<dyn MahiMediaAppContentManager> = Rc::new(FakeManager::default());
        let _registration = MahiMediaAppContentManagerRegistration::new(&real);
        let fake: Rc<dyn MahiMediaAppContentManager> = Rc::new(FakeManager::default());
        {
            let _setter = ScopedMahiMediaAppContentManagerSetter::new(Some(&fake));
            let current = get().expect("the fake is set");
            assert!(same_object(&current, &fake));
        }
        let restored = get().expect("the real one is restored");
        assert!(same_object(&restored, &real));
    }

    #[test]
    fn selected_text_and_clients_round_trip() {
        let manager = FakeManager::default();
        manager.set_selected_text("hello");
        assert_eq!(manager.get_selected_text(), "hello");
        let token = UnguessableToken::deserialize(1, 2).expect("non-zero");
        let client: Rc<dyn MahiMediaAppClient> = Rc::new(FakeClient);
        manager.add_client(token, Rc::downgrade(&client));
        assert_eq!(manager.clients.borrow().len(), 1);
        manager.remove_client(token);
        assert!(manager.clients.borrow().is_empty());
    }
}
