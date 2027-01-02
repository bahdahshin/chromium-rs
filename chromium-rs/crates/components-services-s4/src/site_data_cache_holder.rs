// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/persistence/site_data/site_data_cache_holder.{h,cc}`.
//!
//! The C++ cache is attached to a `content::BrowserContext` as user data. The
//! browser context is in no crate, so it is the trait
//! [`SupportsSiteDataCache`], with the three calls that the C++ makes on the
//! user data of a browser context. The cache is `SiteDataCache` in C++, so it
//! is the type parameter `C` here.
//!
//! The C++ user data holds the cache by a raw reference, which does not own it.
//! Here the user data holds an `Rc<C>`, so the attached cache is kept alive
//! while it is attached.
//!
//! The C++ `DCHECK_CURRENTLY_ON(BrowserThread::UI)` is not ported: the browser
//! context is not shared between threads in Rust, and the trait takes `&self`.

use std::rc::Rc;

/// `SiteDataCacheUserData`: the user data that holds the attached cache.
pub struct SiteDataCacheUserData<C: ?Sized> {
    /// `cache_`: the cache of the browser context.
    cache: Rc<C>,
}

impl<C: ?Sized> SiteDataCacheUserData<C> {
    /// `SiteDataCacheUserData(SiteDataCache* cache)`.
    pub fn new(cache: Rc<C>) -> Self {
        Self { cache }
    }

    /// `cache()`: the cache of this user data.
    pub fn cache(&self) -> Rc<C> {
        Rc::clone(&self.cache)
    }
}

/// The user data of a browser context (`base::SupportsUserData`), for the key
/// of the site data cache.
pub trait SupportsSiteDataCache<C: ?Sized> {
    /// `GetUserData(kSiteDataCacheUserDataKey)`: the user data, if one is set.
    fn site_data_cache_user_data(&self) -> Option<Rc<SiteDataCacheUserData<C>>>;

    /// `SetUserData(kSiteDataCacheUserDataKey, ...)`. Called only when no user
    /// data is set.
    fn set_site_data_cache_user_data(&self, data: Rc<SiteDataCacheUserData<C>>);

    /// `RemoveUserData(kSiteDataCacheUserDataKey)`. Called only when user data
    /// is set.
    fn remove_site_data_cache_user_data(&self);
}

/// `GetUserData(browser_context)`.
fn get_user_data<C: ?Sized, B: SupportsSiteDataCache<C> + ?Sized>(
    browser_context: &B,
) -> Option<Rc<SiteDataCacheUserData<C>>> {
    browser_context.site_data_cache_user_data()
}

/// `performance_manager::SiteDataCacheHolder`: attaches a cache to a browser
/// context. The C++ class has no constructor; here it has no fields.
pub struct SiteDataCacheHolder;

impl SiteDataCacheHolder {
    /// `Set(browser_context, cache)`: attaches `cache`. There must not already
    /// be a cache attached to `browser_context`.
    pub fn set<C: ?Sized, B: SupportsSiteDataCache<C> + ?Sized>(browser_context: &B, cache: Rc<C>) {
        assert!(
            get_user_data(browser_context).is_none(),
            "a site data cache is already attached"
        );
        browser_context.set_site_data_cache_user_data(Rc::new(SiteDataCacheUserData::new(cache)));
    }

    /// `Clear(browser_context)`: detaches the cache. There must be a cache
    /// attached to `browser_context`.
    pub fn clear<C: ?Sized, B: SupportsSiteDataCache<C> + ?Sized>(browser_context: &B) {
        assert!(
            get_user_data(browser_context).is_some(),
            "no site data cache is attached"
        );
        browser_context.remove_site_data_cache_user_data();
    }

    /// `Get(browser_context)`: the attached cache, or `None` if there is none.
    pub fn get<C: ?Sized, B: SupportsSiteDataCache<C> + ?Sized>(
        browser_context: &B,
    ) -> Option<Rc<C>> {
        get_user_data(browser_context).map(|user_data| user_data.cache())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// A site data cache, for the tests.
    #[derive(Debug, PartialEq)]
    struct Cache {
        id: u32,
    }

    /// A browser context whose user data is one slot.
    #[derive(Default)]
    struct Context {
        user_data: RefCell<Option<Rc<SiteDataCacheUserData<Cache>>>>,
    }

    impl SupportsSiteDataCache<Cache> for Context {
        fn site_data_cache_user_data(&self) -> Option<Rc<SiteDataCacheUserData<Cache>>> {
            self.user_data.borrow().clone()
        }

        fn set_site_data_cache_user_data(&self, data: Rc<SiteDataCacheUserData<Cache>>) {
            *self.user_data.borrow_mut() = Some(data);
        }

        fn remove_site_data_cache_user_data(&self) {
            *self.user_data.borrow_mut() = None;
        }
    }

    #[test]
    fn get_without_a_cache_is_none() {
        let context = Context::default();
        assert!(SiteDataCacheHolder::get(&context).is_none());
    }

    #[test]
    fn set_then_get_returns_the_attached_cache() {
        let context = Context::default();
        let cache = Rc::new(Cache { id: 7 });
        SiteDataCacheHolder::set(&context, Rc::clone(&cache));
        let found = SiteDataCacheHolder::get(&context).expect("a cache is attached");
        assert!(Rc::ptr_eq(&found, &cache));
        assert_eq!(*found, Cache { id: 7 });
    }

    #[test]
    fn clear_detaches_the_cache() {
        let context = Context::default();
        SiteDataCacheHolder::set(&context, Rc::new(Cache { id: 1 }));
        SiteDataCacheHolder::clear(&context);
        assert!(SiteDataCacheHolder::get(&context).is_none());
    }

    #[test]
    fn set_twice_fails_and_keeps_the_first_cache() {
        let context = Context::default();
        let first = Rc::new(Cache { id: 1 });
        SiteDataCacheHolder::set(&context, Rc::clone(&first));
        let result = catch_unwind(AssertUnwindSafe(|| {
            SiteDataCacheHolder::set(&context, Rc::new(Cache { id: 2 }));
        }));
        assert!(result.is_err());
        let found = SiteDataCacheHolder::get(&context).expect("a cache is attached");
        assert!(Rc::ptr_eq(&found, &first));
    }

    #[test]
    fn clear_without_a_cache_fails() {
        let context = Context::default();
        let result = catch_unwind(AssertUnwindSafe(|| SiteDataCacheHolder::clear(&context)));
        assert!(result.is_err());
    }

    #[test]
    fn attached_cache_is_kept_alive() {
        let context = Context::default();
        let cache = Rc::new(Cache { id: 3 });
        let weak = Rc::downgrade(&cache);
        SiteDataCacheHolder::set(&context, cache);
        // The caller's reference is gone, but the attached cache is kept.
        assert!(weak.upgrade().is_some());
        SiteDataCacheHolder::clear(&context);
        assert!(weak.upgrade().is_none());
    }
}
