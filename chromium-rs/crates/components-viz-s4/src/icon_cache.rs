// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_cache.h` and `.cc`.
//!
//! The C++ binds its callbacks to a `WeakPtr` of the cache. Here the cache keeps
//! its state in an `Rc<RefCell<_>>`, and the callbacks hold a `Weak` to it. A
//! callback that arrives after the cache is gone is dropped without running, as
//! in C++. The state is never borrowed while a callback runs.

use chromium_base::metrics::Histograms;
use components_services_s3::icon_loader::{IconLoader, IconLoaderKey, Releaser};
use components_services_s3::icon_types::{
    IconKey, IconType, IconValue, IconValuePtr, LoadIconCallback,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use ui_gfx_s1::image_skia::ImageSkia;

/// `apps::IconLoadingMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconLoadingMethod {
    FromCache = 0,
    ViaMojomCall = 1,
    ViaNonMojomCall = 2,
}

impl IconLoadingMethod {
    /// `IconLoadingMethod::kMaxValue`, which is `kViaNonMojomCall`.
    pub const MAX_VALUE: IconLoadingMethod = IconLoadingMethod::ViaNonMojomCall;
}

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms that `RecordIconLoadMethodMetrics` records on this thread.
/// The handle shares the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `RecordIconLoadMethodMetrics`: records the method in
/// `Apps.IconLoadingMethod`.
pub fn record_icon_load_method_metrics(icon_loading_method: IconLoadingMethod) {
    HISTOGRAMS.with(|histograms| {
        histograms
            .borrow()
            .record("Apps.IconLoadingMethod", icon_loading_method as i64);
    });
}

/// `apps::IconCache::GarbageCollectionPolicy`: what triggers dropping icons that
/// are no longer used from the cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarbageCollectionPolicy {
    /// Icons are dropped as soon as their ref count hits zero: when all the
    /// releasers returned by `load_icon_from_icon_key` are dropped.
    Eager,
    /// Icons stay in the cache when their ref count hits zero. Only
    /// `sweep_released_icons` and `remove_icon` drop them.
    Explicit,
}

/// One cache entry. `apps::IconCache::Value`.
#[derive(Default)]
struct Value {
    image: ImageSkia,
    is_placeholder_icon: bool,
    ref_count: u64,
}

impl Value {
    /// `AsIconValue`.
    fn as_icon_value(&self, icon_type: IconType) -> IconValuePtr {
        Box::new(IconValue {
            icon_type,
            uncompressed: self.image.clone(),
            is_placeholder_icon: self.is_placeholder_icon,
            ..Default::default()
        })
    }
}

/// The part of the cache that the callbacks reach.
struct CacheState {
    map: BTreeMap<IconLoaderKey, Value>,
    gc_policy: GarbageCollectionPolicy,
}

/// `apps::IconCache`: an `IconLoader` that keeps the uncompressed icons of a
/// wrapped loader.
pub struct IconCache<'a> {
    state: Rc<RefCell<CacheState>>,
    /// The loader that the cache wraps. It is not owned. `None` means that there
    /// is no loader: the cache answers with empty icons.
    wrapped_loader: Option<&'a dyn IconLoader>,
}

/// `Update`: stores the image of a loaded icon, unless the icon is a placeholder
/// for an entry that has a real icon.
fn update(state: &mut CacheState, key: &IconLoaderKey, icon_value: &IconValue) {
    if icon_value.icon_type != IconType::Uncompressed && icon_value.icon_type != IconType::Standard
    {
        return;
    }
    let Some(entry) = state.map.get_mut(key) else {
        return;
    };
    // Don't let a placeholder overwrite a real icon.
    if icon_value.is_placeholder_icon && !entry.is_placeholder_icon {
        return;
    }
    entry.image = icon_value.uncompressed.clone();
}

/// `OnLoadIcon`: updates the cache, then runs the client's callback.
fn on_load_icon(
    state: &RefCell<CacheState>,
    key: &IconLoaderKey,
    callback: LoadIconCallback,
    icon_value: IconValuePtr,
) {
    update(&mut state.borrow_mut(), key, &icon_value);
    callback(icon_value);
}

/// `OnRelease`: one reference less. With the eager policy, the entry goes when
/// the count is zero.
fn on_release(state: &RefCell<CacheState>, key: &IconLoaderKey) {
    let mut state = state.borrow_mut();
    let gc_policy = state.gc_policy;
    let Some(entry) = state.map.get_mut(key) else {
        return;
    };
    let n = entry.ref_count.saturating_sub(1);
    entry.ref_count = n;
    if n == 0 && gc_policy == GarbageCollectionPolicy::Eager {
        state.map.remove(key);
    }
}

impl<'a> IconCache<'a> {
    /// `IconCache(IconLoader* wrapped_loader, GarbageCollectionPolicy gc_policy)`.
    pub fn new(
        wrapped_loader: Option<&'a dyn IconLoader>,
        gc_policy: GarbageCollectionPolicy,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(CacheState {
                map: BTreeMap::new(),
                gc_policy,
            })),
            wrapped_loader,
        }
    }

    /// `SweepReleasedIcons`: with the explicit policy, drops the entries whose
    /// ref count is zero. Does nothing with the eager policy.
    pub fn sweep_released_icons(&self) {
        let mut state = self.state.borrow_mut();
        if state.gc_policy != GarbageCollectionPolicy::Explicit {
            return;
        }
        state.map.retain(|_, entry| entry.ref_count != 0);
    }

    /// `RemoveIcon`: with the explicit policy, drops every entry of the app id
    /// `id`. Does nothing with the eager policy.
    pub fn remove_icon(&self, id: &str) {
        let mut state = self.state.borrow_mut();
        if state.gc_policy != GarbageCollectionPolicy::Explicit {
            return;
        }
        state.map.retain(|key, _| key.id != id);
    }

    /// The number of entries in the cache.
    pub fn len(&self) -> usize {
        self.state.borrow().map.len()
    }

    /// Whether the cache has no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl IconLoader for IconCache<'_> {
    /// `GetIconKey`: the key of the wrapped loader, or `None` without one.
    fn get_icon_key(&self, id: &str) -> Option<IconKey> {
        self.wrapped_loader
            .and_then(|loader| loader.get_icon_key(id))
    }

    /// `LoadIconFromIconKey`. The uncompressed and standard icons are cached, and
    /// the result holds one reference to the cache entry until it is dropped.
    ///
    /// # Panics
    ///
    /// Panics if the reference count of an entry would overflow.
    fn load_icon_from_icon_key(
        &self,
        id: &str,
        icon_key: &IconKey,
        icon_type: IconType,
        size_hint_in_dip: i32,
        allow_placeholder_icon: bool,
        callback: LoadIconCallback,
    ) -> Option<Box<Releaser>> {
        // We pass false instead of allow_placeholder_icon, as the Value already
        // records placeholder-ness. If the allow_placeholder_icon arg to this
        // function is true, we can re-use a cache hit regardless of whether the
        // previous call to the underlying wrapped_loader_ returned the placeholder
        // icon or the real icon, so we don't want to restrict our map lookup to
        // only one flavor.
        let key = IconLoaderKey::new(id, icon_key, icon_type, size_hint_in_dip, false);
        let mut cache_hit: Option<IconValuePtr> = None;
        let mut ref_count_incremented = false;
        if icon_type == IconType::Uncompressed || icon_type == IconType::Standard {
            let mut state = self.state.borrow_mut();
            let value = state.map.entry(key.clone()).or_default();
            if !value.image.is_null() && (allow_placeholder_icon || !value.is_placeholder_icon) {
                cache_hit = Some(value.as_icon_value(icon_type));
            }
            value.ref_count += 1;
            assert_ne!(value.ref_count, u64::MAX, "the reference count overflowed");
            ref_count_incremented = true;
        }

        let mut releaser: Option<Box<Releaser>> = None;
        if let Some(icon_value) = cache_hit {
            record_icon_load_method_metrics(IconLoadingMethod::FromCache);
            callback(icon_value);
        } else if let Some(loader) = self.wrapped_loader {
            let weak: Weak<RefCell<CacheState>> = Rc::downgrade(&self.state);
            let loaded_key = key.clone();
            releaser = loader.load_icon_from_icon_key(
                id,
                icon_key,
                icon_type,
                size_hint_in_dip,
                allow_placeholder_icon,
                Box::new(move |icon_value| {
                    if let Some(state) = weak.upgrade() {
                        on_load_icon(&state, &loaded_key, callback, icon_value);
                    }
                }),
            );
        } else {
            callback(Box::default());
        }

        if ref_count_incremented {
            let weak: Weak<RefCell<CacheState>> = Rc::downgrade(&self.state);
            Some(Box::new(Releaser::new(
                releaser,
                Box::new(move || {
                    if let Some(state) = weak.upgrade() {
                        on_release(&state, &key);
                    }
                }),
            )))
        } else {
            releaser
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s1::image_skia_rep::ImageSkiaRep;

    /// `HitOrMiss` of the C++ test.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum HitOrMiss {
        Hit,
        Miss,
    }

    /// `FakeIconLoader`: counts the loads, and can return placeholder icons.
    #[derive(Default)]
    struct FakeIconLoader {
        num_load_calls: Cell<u32>,
        return_placeholder_icons: Cell<bool>,
    }

    impl IconLoader for FakeIconLoader {
        fn load_icon_from_icon_key(
            &self,
            _id: &str,
            _icon_key: &IconKey,
            icon_type: IconType,
            _size_hint_in_dip: i32,
            _allow_placeholder_icon: bool,
            callback: LoadIconCallback,
        ) -> Option<Box<Releaser>> {
            self.num_load_calls.set(self.num_load_calls.get() + 1);
            let mut icon_value = Box::<IconValue>::default();
            if icon_type == IconType::Uncompressed {
                icon_value.icon_type = IconType::Uncompressed;
                icon_value.uncompressed =
                    ImageSkia::from_rep(ImageSkiaRep::placeholder(Size::new(1, 1), 1.0));
                icon_value.is_placeholder_icon = self.return_placeholder_icons.get();
            }
            callback(icon_value);
            None
        }
    }

    /// Loads an uncompressed icon through the default `load_icon` of the loader,
    /// and checks whether the cache answered.
    fn load_icon(
        loader: &dyn IconLoader,
        fake: &FakeIconLoader,
        app_id: &str,
        expect: HitOrMiss,
        allow_placeholder_icon: bool,
    ) -> Option<Box<Releaser>> {
        let before = fake.num_load_calls.get();
        let releaser = loader.load_icon(
            app_id,
            IconType::Uncompressed,
            1,
            allow_placeholder_icon,
            Box::new(|_| {}),
        );
        let after = fake.num_load_calls.get();
        let actual = if after == before {
            HitOrMiss::Hit
        } else {
            HitOrMiss::Miss
        };
        assert_eq!(expect, actual, "for {app_id}");
        releaser
    }

    fn test_basics(gc_policy: GarbageCollectionPolicy, remove_icon: bool) {
        let fake = FakeIconLoader::default();
        let cache = IconCache::new(Some(&fake), gc_policy);
        let a0 = load_icon(&cache, &fake, "apricot", HitOrMiss::Miss, false);
        drop(a0);
        let b0 = load_icon(&cache, &fake, "banana", HitOrMiss::Miss, false);
        let b1 = load_icon(&cache, &fake, "banana", HitOrMiss::Hit, false);
        drop(b0);
        drop(b1);
        let c0 = load_icon(&cache, &fake, "cherry", HitOrMiss::Miss, false);
        let c1 = load_icon(&cache, &fake, "cherry", HitOrMiss::Hit, false);
        let c2 = load_icon(&cache, &fake, "cherry", HitOrMiss::Hit, false);
        drop(c2);
        drop(c1);
        let d0 = load_icon(&cache, &fake, "durian", HitOrMiss::Miss, false);
        drop(d0);
        let c3 = load_icon(&cache, &fake, "cherry", HitOrMiss::Hit, false);
        drop(c3);
        let mut expect = HitOrMiss::Hit;
        if gc_policy == GarbageCollectionPolicy::Explicit {
            if remove_icon {
                cache.remove_icon("cherry");
                cache.remove_icon("apricot");
                expect = HitOrMiss::Miss;
            } else {
                cache.sweep_released_icons();
            }
        }
        let c4 = load_icon(&cache, &fake, "cherry", expect, false);
        drop(c4);
        drop(c0);
        if gc_policy == GarbageCollectionPolicy::Explicit {
            if remove_icon {
                cache.remove_icon("cherry");
            } else {
                cache.sweep_released_icons();
            }
        }
        let c5 = load_icon(&cache, &fake, "cherry", HitOrMiss::Miss, false);
        drop(c5);
    }

    fn test_placeholder(gc_policy: GarbageCollectionPolicy) {
        let fake = FakeIconLoader::default();
        let cache = IconCache::new(Some(&fake), gc_policy);
        fake.return_placeholder_icons.set(true);
        let f0 = load_icon(&cache, &fake, "fig", HitOrMiss::Miss, true);
        fake.return_placeholder_icons.set(false);
        // The next LoadIcon call is a kMiss, even though there is a cache entry,
        // because the cache entry holds a placeholder icon, but we have
        // allow_placeholder_icon == false.
        //
        // A side effect of the next LoadIcon call is to prime the cache with the
        // real (non-placeholder) icon.
        let f1 = load_icon(&cache, &fake, "fig", HitOrMiss::Miss, false);
        // The next two LoadIcons are both kHit's. The real icon can be served
        // from the cache, regardless of allow_placeholder_icon's value.
        let f2 = load_icon(&cache, &fake, "fig", HitOrMiss::Hit, false);
        let f3 = load_icon(&cache, &fake, "fig", HitOrMiss::Hit, true);
        drop((f0, f1, f2, f3));
    }

    fn test_after_zero_refcount(gc_policy: GarbageCollectionPolicy, remove_icon: bool) {
        let fake = FakeIconLoader::default();
        let cache = IconCache::new(Some(&fake), gc_policy);
        let w0 = load_icon(&cache, &fake, "watermelon", HitOrMiss::Miss, false);
        drop(w0);
        // We now have a zero ref-count. Whether the next LoadIcon call is kHit or
        // kMiss depends on our gc_policy.
        let expect = match gc_policy {
            GarbageCollectionPolicy::Eager => HitOrMiss::Miss,
            GarbageCollectionPolicy::Explicit => HitOrMiss::Hit,
        };
        let w1 = load_icon(&cache, &fake, "watermelon", expect, false);
        drop(w1);
        // Once again, we have a zero ref-count, but for an explicit policy, we
        // also explicitly SweepReleasedIcons(), so the next LoadIcon call should
        // get kMiss.
        if gc_policy == GarbageCollectionPolicy::Explicit {
            if remove_icon {
                cache.remove_icon("watermelon");
            } else {
                cache.sweep_released_icons();
            }
        }
        let w2 = load_icon(&cache, &fake, "watermelon", HitOrMiss::Miss, false);
        drop(w2);
    }

    #[test]
    fn eager() {
        let gc_policy = GarbageCollectionPolicy::Eager;
        test_basics(gc_policy, false);
        test_placeholder(gc_policy);
        test_after_zero_refcount(gc_policy, false);
    }

    #[test]
    fn explicit_sweep_released_icons() {
        let gc_policy = GarbageCollectionPolicy::Explicit;
        test_basics(gc_policy, false);
        test_placeholder(gc_policy);
        test_after_zero_refcount(gc_policy, false);
    }

    #[test]
    fn explicit_remove_icons() {
        let gc_policy = GarbageCollectionPolicy::Explicit;
        test_basics(gc_policy, true);
        test_placeholder(gc_policy);
        test_after_zero_refcount(gc_policy, true);
    }

    #[test]
    fn loading_method_max_value() {
        assert_eq!(IconLoadingMethod::MAX_VALUE as i64, 2);
        assert_eq!(IconLoadingMethod::FromCache as i64, 0);
    }

    #[test]
    fn cache_hit_is_recorded_as_from_cache() {
        let before = histograms().count("Apps.IconLoadingMethod", 0);
        let fake = FakeIconLoader::default();
        let cache = IconCache::new(Some(&fake), GarbageCollectionPolicy::Eager);
        let keep = load_icon(&cache, &fake, "kiwi", HitOrMiss::Miss, false);
        let hit = load_icon(&cache, &fake, "kiwi", HitOrMiss::Hit, false);
        drop((keep, hit));
        assert_eq!(histograms().count("Apps.IconLoadingMethod", 0), before + 1);
    }

    #[test]
    fn without_wrapped_loader_callback_gets_an_empty_icon() {
        let cache = IconCache::new(None, GarbageCollectionPolicy::Eager);
        assert!(cache.get_icon_key("app").is_none());
        let got = Rc::new(Cell::new(None));
        let got_in_callback = Rc::clone(&got);
        let releaser = cache.load_icon_from_icon_key(
            "app",
            &IconKey::new(),
            IconType::Uncompressed,
            1,
            false,
            Box::new(move |icon_value| got_in_callback.set(Some(icon_value.is_placeholder_icon))),
        );
        assert!(releaser.is_some());
        assert_eq!(got.get(), Some(false));
        assert_eq!(cache.len(), 1);
    }
}
