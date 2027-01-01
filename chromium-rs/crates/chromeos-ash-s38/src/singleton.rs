// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The process-wide instance of an abstract class, such as the C++ `g_instance`
//! of `SettingsAppManager`.
//!
//! The C++ instance is a pointer to the base class. Here each trait object type has
//! its own instance, and it is held weakly, so that it is no longer found once its
//! owner drops it. The instances are per thread, as the other state of this crate.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

thread_local! {
    /// Each value is a `Weak<T>`, stored as `Box<dyn Any>` under `TypeId::of::<T>()`.
    static INSTANCES: RefCell<HashMap<TypeId, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

/// Makes `instance` the instance of `T`. Returns false, and changes nothing, when an
/// instance of `T` is still alive. The C++ CHECKs that there is none.
pub fn set_instance<T: ?Sized + 'static>(instance: &Rc<T>) -> bool {
    INSTANCES.with(|instances| {
        let mut instances = instances.borrow_mut();
        let id = TypeId::of::<T>();
        let alive = instances
            .get(&id)
            .and_then(|existing| existing.downcast_ref::<Weak<T>>())
            .is_some_and(|existing| existing.strong_count() > 0);
        if alive {
            return false;
        }
        instances.insert(id, Box::new(Rc::downgrade(instance)));
        true
    })
}

/// The instance of `T`, if one is alive.
pub fn get_instance<T: ?Sized + 'static>() -> Option<Rc<T>> {
    INSTANCES.with(|instances| {
        instances
            .borrow()
            .get(&TypeId::of::<T>())
            .and_then(|existing| existing.downcast_ref::<Weak<T>>())
            .and_then(Weak::upgrade)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Named {
        fn name(&self) -> &'static str;
    }

    struct First;
    impl Named for First {
        fn name(&self) -> &'static str {
            "first"
        }
    }

    #[test]
    fn instance_is_found_until_dropped() {
        assert!(get_instance::<dyn Named>().is_none());
        let instance: Rc<dyn Named> = Rc::new(First);
        assert!(set_instance(&instance));
        let found = get_instance::<dyn Named>().expect("instance is set");
        assert_eq!(found.name(), "first");
        drop(found);
        drop(instance);
        assert!(get_instance::<dyn Named>().is_none());
    }

    #[test]
    fn second_instance_is_refused_while_the_first_is_alive() {
        let first: Rc<dyn Named> = Rc::new(First);
        assert!(set_instance(&first));
        let second: Rc<dyn Named> = Rc::new(First);
        assert!(!set_instance(&second));
        let found = get_instance::<dyn Named>().expect("first is still set");
        assert!(Rc::ptr_eq(&found, &first));
    }
}
