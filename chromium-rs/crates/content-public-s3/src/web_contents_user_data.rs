// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/web_contents_user_data.h`: data that an object
//! keeps for one `WebContents`, found again through the contents.
//!
//! In C++ the class `WebContentsUserData<T>` is a base of `T`, and it is
//! stored with `SupportsUserData`, keyed by the address of `T::kUserDataKey`.
//! Here `T` holds a [`WebContentsUserDataBase`] as a field, the key is the
//! [`TypeId`] of `T`, and the free functions take the place of the static
//! members. The `WEB_CONTENTS_USER_DATA_KEY_DECL` and
//! `WEB_CONTENTS_USER_DATA_KEY_IMPL` macros are not needed: the `TypeId` is
//! unique for each type.
//!
//! The reference that `GetWebContents()` returns is a `Weak` pointer here, so
//! it can return `None` after the contents are gone. In C++ that reference
//! would dangle.

use std::any::{Any, TypeId};
use std::rc::{Rc, Weak};

/// What a `WebContents` provides to user data: `SupportsUserData`, the store
/// of the data by key. The implementation keeps the data alive as long as the
/// contents do.
///
/// The values are shared (`Rc`), so that `get_user_data` can return an owned
/// handle. A store behind a `RefCell` cannot return a plain reference to a
/// value, which is why the C++ `T*` of `FromWebContents` is an `Rc<T>` here.
pub trait WebContentsUserDataHost {
    /// `SetUserData(key, data)`: stores `data` under `key`, replacing any value
    /// there.
    fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>);

    /// `GetUserData(key)`: the value stored under `key`, if any.
    fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>>;
}

/// `WebContentsUserData<T>::web_contents_`: the contents that the data
/// belongs to. The data is stored in the contents, so this is a `Weak`
/// pointer, which does not keep them alive.
pub struct WebContentsUserDataBase<W: ?Sized> {
    web_contents: Weak<W>,
}

impl<W: ?Sized> WebContentsUserDataBase<W> {
    /// `WebContentsUserData(WebContents&)`.
    pub fn new(web_contents: &Rc<W>) -> Self {
        Self {
            web_contents: Rc::downgrade(web_contents),
        }
    }

    /// `GetWebContents()`. The C++ reference is `None` here once the contents
    /// are dropped.
    pub fn get_web_contents(&self) -> Option<Rc<W>> {
        self.web_contents.upgrade()
    }
}

/// `WebContentsUserData<T>::UserDataKey()`: the key of `T` in the store of
/// the contents.
pub fn user_data_key<T: Any>() -> TypeId {
    TypeId::of::<T>()
}

/// `WebContentsUserData<T>::FromWebContents(WebContents*)`: the data of type
/// `T` that `contents` holds, if any. The C++ const and non-const overloads
/// are one function here.
pub fn from_web_contents<T: Any, W: WebContentsUserDataHost + ?Sized>(
    contents: &W,
) -> Option<Rc<T>> {
    contents
        .get_user_data(user_data_key::<T>())
        .and_then(|data| data.downcast::<T>().ok())
}

/// `WebContentsUserData<T>::CreateForWebContents(WebContents*, args...)`.
///
/// `make` builds the `T` from the contents and the arguments that the C++
/// variadic template forwards: a closure takes the place of `args...`. The
/// value is stored only when `contents` does not hold a `T` yet.
pub fn create_for_web_contents<T: Any, W: WebContentsUserDataHost + ?Sized>(
    contents: &Rc<W>,
    make: impl FnOnce(&Rc<W>) -> T,
) {
    if from_web_contents::<T, W>(contents).is_none() {
        contents.set_user_data(user_data_key::<T>(), Rc::new(make(contents)));
    }
}

/// `WebContentsUserData<T>::GetOrCreateForWebContents(WebContents*, args...)`:
/// the stored `T`, created with `make` first when there is none.
pub fn get_or_create_for_web_contents<T: Any, W: WebContentsUserDataHost + ?Sized>(
    contents: &Rc<W>,
    make: impl FnOnce(&Rc<W>) -> T,
) -> Option<Rc<T>> {
    if from_web_contents::<T, W>(contents).is_none() {
        create_for_web_contents::<T, W>(contents, make);
    }
    from_web_contents::<T, W>(contents)
}

#[cfg(test)]
mod tests {
    //! Ports of `content/browser/web_contents/web_contents_user_data_unittest.cc`.
    //! The C++ test uses `RenderViewHostTestHarness` and `WebContentsTester`.
    //! Here a small `WebContentsUserDataHost` stands in for the contents.

    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A `WebContents` stand-in with only the user data store.
    #[derive(Default)]
    struct FakeWebContents {
        user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    }

    impl WebContentsUserDataHost for FakeWebContents {
        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            self.user_data.borrow_mut().insert(key, data);
        }

        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.user_data.borrow().get(&key).cloned()
        }
    }

    /// `WebContentsAttachedClass1`.
    struct AttachedClass1 {
        _base: WebContentsUserDataBase<FakeWebContents>,
    }

    impl AttachedClass1 {
        fn new(contents: &Rc<FakeWebContents>) -> Self {
            Self {
                _base: WebContentsUserDataBase::new(contents),
            }
        }
    }

    /// `WebContentsAttachedClass2`.
    struct AttachedClass2 {
        _base: WebContentsUserDataBase<FakeWebContents>,
    }

    impl AttachedClass2 {
        fn new(contents: &Rc<FakeWebContents>) -> Self {
            Self {
                _base: WebContentsUserDataBase::new(contents),
            }
        }
    }

    /// `AttachedClassWithParams`: its constructor takes `param1` and `param2`.
    struct AttachedClassWithParams {
        param1: i32,
        param2: i32,
    }

    fn attached1(contents: &Rc<FakeWebContents>) -> Option<Rc<AttachedClass1>> {
        from_web_contents::<AttachedClass1, _>(contents.as_ref())
    }

    fn attached2(contents: &Rc<FakeWebContents>) -> Option<Rc<AttachedClass2>> {
        from_web_contents::<AttachedClass2, _>(contents.as_ref())
    }

    fn create1(contents: &Rc<FakeWebContents>) {
        create_for_web_contents(contents, AttachedClass1::new);
    }

    fn create2(contents: &Rc<FakeWebContents>) {
        create_for_web_contents(contents, AttachedClass2::new);
    }

    #[test]
    fn one_instance_two_attachments() {
        let contents = Rc::new(FakeWebContents::default());
        assert!(attached1(&contents).is_none());
        assert!(attached2(&contents).is_none());

        create1(&contents);
        let class1 = attached1(&contents).expect("class1 is attached");
        assert!(attached2(&contents).is_none());

        create2(&contents);
        let class1_again = attached1(&contents).expect("class1 is still attached");
        let class2 = attached2(&contents).expect("class2 is attached");
        assert!(Rc::ptr_eq(&class1, &class1_again));
        assert_ne!(
            Rc::as_ptr(&class1) as *const (),
            Rc::as_ptr(&class2) as *const ()
        );
    }

    #[test]
    fn two_instances_one_attachment() {
        let contents1 = Rc::new(FakeWebContents::default());
        let contents2 = Rc::new(FakeWebContents::default());
        assert!(attached1(&contents1).is_none());
        assert!(attached1(&contents2).is_none());

        create1(&contents1);
        let one_class = attached1(&contents1).expect("contents1 has class1");
        assert!(attached1(&contents2).is_none());

        create1(&contents2);
        let one_class_again = attached1(&contents1).expect("contents1 still has class1");
        let two_class = attached1(&contents2).expect("contents2 has class1");
        assert!(Rc::ptr_eq(&one_class, &one_class_again));
        assert!(!Rc::ptr_eq(&one_class, &two_class));
    }

    #[test]
    fn idempotence() {
        let contents = Rc::new(FakeWebContents::default());
        assert!(attached1(&contents).is_none());

        create1(&contents);
        let clazz = attached1(&contents).expect("class1 is attached");

        create1(&contents);
        let class_again = attached1(&contents).expect("class1 is still attached");
        assert!(Rc::ptr_eq(&clazz, &class_again));
    }

    #[test]
    fn create_with_parameters() {
        let contents = Rc::new(FakeWebContents::default());
        assert!(from_web_contents::<AttachedClassWithParams, _>(contents.as_ref()).is_none());

        // The C++ `NonCopyableNonMovableClass(42)` is moved into the
        // constructor. Here the value is the `i32` it held.
        create_for_web_contents(&contents, |_| AttachedClassWithParams {
            param1: 1,
            param2: 42,
        });
        let instance = from_web_contents::<AttachedClassWithParams, _>(contents.as_ref())
            .expect("instance is attached");
        assert_eq!(1, instance.param1);
        assert_eq!(42, instance.param2);
    }

    #[test]
    fn get_or_create_creates_once() {
        let contents = Rc::new(FakeWebContents::default());
        let first =
            get_or_create_for_web_contents(&contents, AttachedClass1::new).expect("created");
        let second = get_or_create_for_web_contents(&contents, AttachedClass1::new).expect("found");
        assert!(Rc::ptr_eq(&first, &second));
    }

    #[test]
    fn base_does_not_keep_contents_alive() {
        let contents = Rc::new(FakeWebContents::default());
        let base = WebContentsUserDataBase::new(&contents);
        assert!(base.get_web_contents().is_some());
        drop(contents);
        assert!(base.get_web_contents().is_none());
    }
}
