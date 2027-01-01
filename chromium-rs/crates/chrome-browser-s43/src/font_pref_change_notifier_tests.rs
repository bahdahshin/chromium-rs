// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `font_pref_change_notifier_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use cc_base_s3::pref_names_util::WEBKIT_FONT_PREF_PREFIX;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

use crate::font_pref_change_notifier::{Callback, FontPrefChangeNotifier, Registrar};

/// An in-memory user pref store. It never has a read error. Like the real
/// stores, it tells its observers when a value changes.
struct MemoryStore {
    values: RefCell<Dict>,
    observers: RefCell<Vec<Rc<dyn PrefStoreObserver>>>,
}

impl PrefStore for MemoryStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }

    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.borrow_mut().push(Rc::clone(observer));
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }
}

impl WriteablePrefStore for MemoryStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, _flags: u32) {
        self.values.borrow_mut().remove(key);
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        let observers = self.observers.borrow().clone();
        for observer in &observers {
            observer.on_pref_value_changed(key);
        }
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A pref service with the font prefs `font1`, `font2` and `font3` registered.
fn make_service(font_names: &[String]) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    for name in font_names {
        registry.register_preference(
            name,
            Value::String(String::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
    let store: Rc<dyn PersistentPrefStore> = Rc::new(MemoryStore {
        values: RefCell::new(Dict::new()),
        observers: RefCell::new(Vec::new()),
    });
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(store));
    factory.create(registry)
}

/// A callback that appends the pref name to `list`.
fn append_to(list: &Rc<RefCell<Vec<String>>>) -> Callback {
    let list = Rc::clone(list);
    Rc::new(move |name: &str| list.borrow_mut().push(name.to_string()))
}

#[test]
fn registrars() {
    let prefix = std::str::from_utf8(WEBKIT_FONT_PREF_PREFIX).expect("the prefix is ASCII");
    let font1 = format!("{prefix}font1");
    let font2 = format!("{prefix}font2");
    let font3 = format!("{prefix}font3");
    let service = make_service(&[font1.clone(), font2.clone(), font3.clone()]);

    // Registrar 0 will outlive the notifier.
    let fonts0 = Rc::new(RefCell::new(Vec::new()));
    let mut reg0 = Registrar::new();

    let mut notifier = Some(FontPrefChangeNotifier::new(&service));
    reg0.register(notifier.as_ref().expect("set above"), append_to(&fonts0));

    // Registrar 1 will be manually unregistered.
    let fonts1 = Rc::new(RefCell::new(Vec::new()));
    let mut reg1 = Registrar::new();
    reg1.register(notifier.as_ref().expect("set above"), append_to(&fonts1));

    // Registrar 2 unregisters itself when it goes out of scope.
    let fonts2 = Rc::new(RefCell::new(Vec::new()));
    {
        let mut reg2 = Registrar::new();
        reg2.register(notifier.as_ref().expect("set above"), append_to(&fonts2));

        // All lists should get the font.
        service.set_string(&font1, "1");
        assert_eq!(*fonts0.borrow(), vec![font1.clone()]);
        assert_eq!(*fonts1.borrow(), vec![font1.clone()]);
        assert_eq!(*fonts2.borrow(), vec![font1.clone()]);
    }

    // Now that registrar 2 is gone, only 0 and 1 should get changes.
    service.set_string(&font2, "2");
    assert_eq!(*fonts0.borrow(), vec![font1.clone(), font2.clone()]);
    assert_eq!(*fonts1.borrow(), vec![font1.clone(), font2.clone()]);
    assert_eq!(*fonts2.borrow(), vec![font1.clone()]);

    // Manually unregister registrar 1.
    reg1.unregister();
    assert!(!reg1.is_registered());

    // Only registrar 0 should see changes now.
    service.set_string(&font3, "3");
    assert_eq!(
        *fonts0.borrow(),
        vec![font1.clone(), font2.clone(), font3.clone()]
    );
    assert_eq!(*fonts1.borrow(), vec![font1.clone(), font2.clone()]);
    assert_eq!(*fonts2.borrow(), vec![font1.clone()]);

    notifier.take();
    // Registrar 0 should have been automatically unregistered.
    assert!(!reg0.is_registered());
}

#[test]
fn non_font_prefs_are_ignored() {
    let prefix = std::str::from_utf8(WEBKIT_FONT_PREF_PREFIX).expect("the prefix is ASCII");
    let font1 = format!("{prefix}font1");
    let other = "browser.other_pref".to_string();
    let service = make_service(&[font1.clone(), other.clone()]);

    let fonts = Rc::new(RefCell::new(Vec::new()));
    let notifier = FontPrefChangeNotifier::new(&service);
    let mut registrar = Registrar::new();
    registrar.register(&notifier, append_to(&fonts));

    service.set_string(&other, "value");
    assert!(fonts.borrow().is_empty());
    service.set_string(&font1, "value");
    assert_eq!(*fonts.borrow(), vec![font1]);
}
