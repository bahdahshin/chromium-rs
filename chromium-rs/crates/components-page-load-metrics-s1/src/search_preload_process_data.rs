// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/google/browser/search_preload_process_data.{h,cc}`.
//!
//! The C++ keeps the data in the `base::SupportsUserData` of a
//! `content::RenderProcessHost`. The crate has no such user data yet, so the
//! two calls the class makes are the trait [`RenderProcessHostUserData`]. The
//! key of the C++ is the address of a static, which is a `TypeId` here.
//!
//! The C++ `DCHECK_CURRENTLY_ON(BrowserThread::UI)` is not ported: the data is
//! not `Send`, so it is used on one thread.

use std::any::{Any, TypeId};
use std::rc::Rc;

/// The user data of a render process host: the two calls that
/// `SearchPreloadProcessData` makes. `set_user_data` takes `&self`, so the host
/// keeps its data in a cell.
pub trait RenderProcessHostUserData {
    /// `GetUserData(key)`.
    fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>>;
    /// `SetUserData(key, data)`.
    fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>);
}

/// Holds information about DSE search preload status on a RenderProcessHost.
#[derive(Debug, Default)]
pub struct SearchPreloadProcessData {
    _private: (),
}

impl SearchPreloadProcessData {
    /// The key to store and retrieve this data from RenderProcessHost.
    fn render_process_host_user_data_key() -> TypeId {
        TypeId::of::<SearchPreloadProcessData>()
    }

    /// `SearchPreloadProcessData::Get`: the data of the process, or `None`.
    pub fn get(render_process_host: Option<&dyn RenderProcessHostUserData>) -> Option<Rc<Self>> {
        let host = render_process_host?;
        let data = host.get_user_data(Self::render_process_host_user_data_key())?;
        data.downcast::<Self>().ok()
    }

    /// `SearchPreloadProcessData::GetOrCreate`: the data of the process, which is
    /// created and stored if it is not there yet.
    pub fn get_or_create(
        render_process_host: Option<&dyn RenderProcessHostUserData>,
    ) -> Option<Rc<Self>> {
        let host = render_process_host?;
        if let Some(data) = Self::get(Some(host)) {
            return Some(data);
        }
        let data = Rc::new(Self::default());
        host.set_user_data(
            Self::render_process_host_user_data_key(),
            Rc::clone(&data) as Rc<dyn Any>,
        );
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    #[derive(Default)]
    struct FakeHost {
        data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    }

    impl RenderProcessHostUserData for FakeHost {
        fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
            self.data.borrow().get(&key).cloned()
        }

        fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
            self.data.borrow_mut().insert(key, data);
        }
    }

    #[test]
    fn null_host_gives_null() {
        assert!(SearchPreloadProcessData::get(None).is_none());
        assert!(SearchPreloadProcessData::get_or_create(None).is_none());
    }

    #[test]
    fn get_without_data_is_none() {
        let host = FakeHost::default();
        assert!(SearchPreloadProcessData::get(Some(&host)).is_none());
    }

    #[test]
    fn get_or_create_stores_one_object_per_host() {
        let host = FakeHost::default();
        let first = SearchPreloadProcessData::get_or_create(Some(&host)).expect("created");
        let second = SearchPreloadProcessData::get_or_create(Some(&host)).expect("found");
        assert!(Rc::ptr_eq(&first, &second));
        let got = SearchPreloadProcessData::get(Some(&host)).expect("stored");
        assert!(Rc::ptr_eq(&first, &got));
    }

    #[test]
    fn each_host_has_its_own_data() {
        let host1 = FakeHost::default();
        let host2 = FakeHost::default();
        let data1 = SearchPreloadProcessData::get_or_create(Some(&host1)).expect("created");
        let data2 = SearchPreloadProcessData::get_or_create(Some(&host2)).expect("created");
        assert!(!Rc::ptr_eq(&data1, &data2));
    }
}
