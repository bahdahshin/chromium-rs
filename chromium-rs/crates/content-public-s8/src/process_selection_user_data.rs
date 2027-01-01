// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/process_selection_user_data.{h,cc}`: user
//! data that travels with a process selection, and a weak reference to it.
//!
//! `base::SupportsUserData` stores objects by a key. The key of the C++ code is
//! the address of `T::kUserDataKey`, and here it is the `TypeId` of `T`. The
//! `base::SafeRef` of the C++ code is a `Weak` here: the holder of the object
//! is the `Rc` that the caller keeps.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// `content::ProcessSelectionUserData`.
#[derive(Default)]
pub struct ProcessSelectionUserData {
    user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
}

impl ProcessSelectionUserData {
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetSafeRef`: a reference to this object that lives as long as it does.
    /// Every `Rc` of the object must be kept by the caller.
    pub fn get_safe_ref(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `SupportsUserData::SetUserData` for `T`, under `T`'s key.
    pub fn set_user_data<T: Any>(&self, data: Rc<T>) {
        self.user_data.borrow_mut().insert(TypeId::of::<T>(), data);
    }

    /// `SupportsUserData::GetUserData` for `T`, under `T`'s key.
    pub fn get_user_data<T: Any>(&self) -> Option<Rc<T>> {
        let data = self.user_data.borrow().get(&TypeId::of::<T>())?.clone();
        data.downcast::<T>().ok()
    }
}

/// `ProcessSelectionUserData::Data<T>::UserDataKey`: the key of `T`. The C++
/// key is the address of `T::kUserDataKey`, and here it is the `TypeId`.
pub fn user_data_key<T: Any>() -> TypeId {
    TypeId::of::<T>()
}

/// `ProcessSelectionUserData::Data<T>::FromProcessSelectionUserData` for a
/// reference that may be null (the `std::optional<SafeRef>` overload).
pub fn from_process_selection_user_data<T: Any>(
    data: Option<&Weak<ProcessSelectionUserData>>,
) -> Option<Rc<T>> {
    let data = data?.upgrade()?;
    data.get_user_data::<T>()
}

/// `ProcessSelectionUserData::Data<T>::FromProcessSelectionUserData` for an
/// object.
pub fn from_process_selection_user_data_ref<T: Any>(
    data: &ProcessSelectionUserData,
) -> Option<Rc<T>> {
    data.get_user_data::<T>()
}
