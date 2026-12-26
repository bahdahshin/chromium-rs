// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A cache of Dawn shared texture memory and of the textures made from it, per
//! device. Ports `gpu/command_buffer/service/shared_image/dawn_shared_texture_cache.{h,cc}`.
//!
//! The Dawn objects are not in this tree. [`DawnObjects`] stands for the calls
//! that the cache makes, and the caller supplies them.

use std::collections::BTreeMap;

/// The Dawn types and calls that the cache uses.
pub trait DawnObjects {
    /// `wgpu::Device`. Its identity is its [`Self::device_key`].
    type Device;
    /// `wgpu::SharedTextureMemory`. Two values are equal if they are the same
    /// Dawn object.
    type SharedTextureMemory: Clone + PartialEq;
    /// `wgpu::Texture`. Two values are equal if they are the same Dawn object.
    type Texture: Clone + PartialEq;
    /// `wgpu::TextureUsage`.
    type TextureUsage: Copy + Ord;
    /// `wgpu::TextureFormat`.
    type TextureFormat: Clone + Ord;

    /// The raw pointer of the device (`device.Get()`), which keys the cache.
    fn device_key(device: &Self::Device) -> usize;
    /// `IsDeviceLost()` of the shared texture memory.
    fn is_device_lost(shared_texture_memory: &Self::SharedTextureMemory) -> bool;
    /// `Destroy()` of a texture.
    fn destroy_texture(texture: &Self::Texture);
}

/// `DawnSharedTextureCache::TextureMetadata`: the key of a cached texture.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextureMetadata<U, F> {
    pub usage: U,
    pub internal_usage: U,
    pub view_formats: Vec<F>,
}

type TextureCache<D> = BTreeMap<
    TextureMetadata<<D as DawnObjects>::TextureUsage, <D as DawnObjects>::TextureFormat>,
    <D as DawnObjects>::Texture,
>;

/// The shared texture memory of a device, and the textures cached for it.
struct SharedTextureData<D: DawnObjects> {
    shared_texture_memory: D::SharedTextureMemory,
    texture_cache: TextureCache<D>,
}

impl<D: DawnObjects> Drop for SharedTextureData<D> {
    /// Destroys the cached textures, as the C++ destructor does.
    fn drop(&mut self) {
        for texture in self.texture_cache.values() {
            D::destroy_texture(texture);
        }
    }
}

/// Per-device shared texture memory and textures. The cache is keyed by the
/// device pointer, so [`Self::erase_data_if_device_lost`] drops the entries of
/// lost devices. Otherwise a new device could reuse the address of a lost one.
pub struct DawnSharedTextureCache<D: DawnObjects> {
    shared_texture_data_cache: BTreeMap<usize, SharedTextureData<D>>,
}

impl<D: DawnObjects> Default for DawnSharedTextureCache<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: DawnObjects> DawnSharedTextureCache<D> {
    pub fn new() -> Self {
        Self {
            shared_texture_data_cache: BTreeMap::new(),
        }
    }

    /// The texture cache of `device`, or `None` if the device has no entry.
    fn texture_cache(&self, device: &D::Device) -> Option<&TextureCache<D>> {
        self.shared_texture_data_cache
            .get(&D::device_key(device))
            .map(|data| &data.texture_cache)
    }

    /// The texture cache of `device`, or `None` if the device has no entry.
    fn texture_cache_mut(&mut self, device: &D::Device) -> Option<&mut TextureCache<D>> {
        self.shared_texture_data_cache
            .get_mut(&D::device_key(device))
            .map(|data| &mut data.texture_cache)
    }

    /// `GetSharedTextureMemory(device)`: the shared texture memory of `device`, or
    /// `None` if there is none.
    pub fn get_shared_texture_memory(&self, device: &D::Device) -> Option<D::SharedTextureMemory> {
        self.shared_texture_data_cache
            .get(&D::device_key(device))
            .map(|data| data.shared_texture_memory.clone())
    }

    /// `MaybeCacheSharedTextureMemory(device, shared_texture_memory)`: caches the
    /// memory for `device`, unless it is already cached. Does nothing for `None`.
    ///
    /// # Panics
    ///
    /// Panics if a different memory is already cached for `device` (`CHECK_EQ`).
    pub fn maybe_cache_shared_texture_memory(
        &mut self,
        device: &D::Device,
        shared_texture_memory: Option<&D::SharedTextureMemory>,
    ) {
        let Some(shared_texture_memory) = shared_texture_memory else {
            return;
        };
        // Returns early if the memory is already cached.
        if let Some(cached) = self.get_shared_texture_memory(device) {
            assert!(
                cached == *shared_texture_memory,
                "a different shared texture memory is cached for this device"
            );
            return;
        }
        self.shared_texture_data_cache.insert(
            D::device_key(device),
            SharedTextureData {
                shared_texture_memory: shared_texture_memory.clone(),
                texture_cache: BTreeMap::new(),
            },
        );
    }

    /// `EraseDawnSharedTextureCache(device)`: erases the entry of `device`, and
    /// destroys its cached textures.
    pub fn erase_dawn_shared_texture_cache(&mut self, device: &D::Device) {
        self.shared_texture_data_cache
            .remove(&D::device_key(device));
    }

    /// `GetCachedWGPUTexture`: the cached texture for `device`, `usage` and
    /// `internal_usage`, or `None`.
    pub fn get_cached_wgpu_texture(
        &self,
        device: &D::Device,
        usage: D::TextureUsage,
        internal_usage: D::TextureUsage,
        view_formats: &[D::TextureFormat],
    ) -> Option<D::Texture> {
        let texture_cache = self.texture_cache(device)?;
        let key = TextureMetadata {
            usage,
            internal_usage,
            view_formats: view_formats.to_vec(),
        };
        texture_cache.get(&key).cloned()
    }

    /// `RemoveWGPUTextureFromCache(device, texture)`: removes every entry for
    /// `texture`. The texture itself is not destroyed.
    pub fn remove_wgpu_texture_from_cache(&mut self, device: &D::Device, texture: &D::Texture) {
        if let Some(texture_cache) = self.texture_cache_mut(device) {
            texture_cache.retain(|_, cached| cached != texture);
        }
    }

    /// `MaybeCacheWGPUTexture`: caches `texture` for `device` under the key, unless
    /// that key is already cached. Does nothing for `None`, or when `device` has
    /// no entry.
    ///
    /// # Panics
    ///
    /// Panics if a different texture is cached under the key (`CHECK_EQ`).
    pub fn maybe_cache_wgpu_texture(
        &mut self,
        device: &D::Device,
        texture: Option<&D::Texture>,
        usage: D::TextureUsage,
        internal_usage: D::TextureUsage,
        view_formats: &[D::TextureFormat],
    ) {
        let Some(texture) = texture else {
            return;
        };
        let Some(texture_cache) = self.texture_cache_mut(device) else {
            return;
        };
        let key = TextureMetadata {
            usage,
            internal_usage,
            view_formats: view_formats.to_vec(),
        };
        let cached = texture_cache.entry(key).or_insert_with(|| texture.clone());
        assert!(
            *cached == *texture,
            "a different texture is cached under this key"
        );
    }

    /// `DestroyWGPUTextureIfNotCached(device, texture)`: destroys `texture`, unless
    /// it is in the cache of `device`. Does nothing for `None`.
    pub fn destroy_wgpu_texture_if_not_cached(
        &mut self,
        device: &D::Device,
        texture: Option<&D::Texture>,
    ) {
        let Some(texture) = texture else {
            return;
        };
        let cached = self
            .texture_cache(device)
            .is_some_and(|texture_cache| texture_cache.values().any(|cached| cached == texture));
        if !cached {
            D::destroy_texture(texture);
        }
    }

    /// `EraseDataIfDeviceLost()`: erases the entries whose shared texture memory
    /// belongs to a lost device. This saves memory, and makes sure that a new
    /// memory is made if a new device has the address of a lost one.
    pub fn erase_data_if_device_lost(&mut self) {
        let devices_to_erase: Vec<usize> = self
            .shared_texture_data_cache
            .iter()
            .filter(|(_, data)| D::is_device_lost(&data.shared_texture_memory))
            .map(|(device, _)| *device)
            .collect();
        for device in devices_to_erase {
            self.shared_texture_data_cache.remove(&device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    thread_local! {
        /// The ids of the textures that the fake backend has destroyed, in order.
        static DESTROYED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    /// A device of the fake backend, identified by its key.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeDevice(usize);

    /// Shared texture memory of the fake backend. Equal when the ids are equal.
    #[derive(Clone)]
    struct FakeSharedTextureMemory {
        id: u32,
        device_lost: Rc<Cell<bool>>,
    }

    impl PartialEq for FakeSharedTextureMemory {
        fn eq(&self, other: &Self) -> bool {
            self.id == other.id
        }
    }

    /// A texture of the fake backend. Equal when the ids are equal.
    #[derive(Clone, Debug)]
    struct FakeTexture {
        id: u32,
    }

    impl PartialEq for FakeTexture {
        fn eq(&self, other: &Self) -> bool {
            self.id == other.id
        }
    }

    struct FakeDawn;

    impl DawnObjects for FakeDawn {
        type Device = FakeDevice;
        type SharedTextureMemory = FakeSharedTextureMemory;
        type Texture = FakeTexture;
        type TextureUsage = u32;
        type TextureFormat = u32;

        fn device_key(device: &FakeDevice) -> usize {
            device.0
        }

        fn is_device_lost(shared_texture_memory: &FakeSharedTextureMemory) -> bool {
            shared_texture_memory.device_lost.get()
        }

        fn destroy_texture(texture: &FakeTexture) {
            DESTROYED.with(|destroyed| destroyed.borrow_mut().push(texture.id));
        }
    }

    fn destroyed() -> Vec<u32> {
        DESTROYED.with(|destroyed| destroyed.borrow().clone())
    }

    fn clear_destroyed() {
        DESTROYED.with(|destroyed| destroyed.borrow_mut().clear());
    }

    fn memory(id: u32, device_lost: &Rc<Cell<bool>>) -> FakeSharedTextureMemory {
        FakeSharedTextureMemory {
            id,
            device_lost: device_lost.clone(),
        }
    }

    #[test]
    fn no_entries_for_an_unknown_device() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let device = FakeDevice(1);
        assert!(cache.get_shared_texture_memory(&device).is_none());
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[3]).is_none());
        // Nothing is cached for an unknown device, so the texture is destroyed.
        cache.destroy_wgpu_texture_if_not_cached(&device, Some(&FakeTexture { id: 7 }));
        assert_eq!(destroyed(), [7]);
    }

    #[test]
    fn shared_texture_memory_is_cached_once_per_device() {
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, None);
        assert!(cache.get_shared_texture_memory(&device).is_none());

        let stm = memory(10, &lost);
        cache.maybe_cache_shared_texture_memory(&device, Some(&stm));
        assert!(cache.get_shared_texture_memory(&device) == Some(stm.clone()));
        // Caching the same memory again does nothing.
        cache.maybe_cache_shared_texture_memory(&device, Some(&stm));
        assert!(cache.get_shared_texture_memory(&device) == Some(stm));
    }

    #[test]
    #[should_panic]
    fn a_different_shared_texture_memory_for_the_same_device_is_rejected() {
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(11, &lost)));
    }

    #[test]
    fn textures_are_found_by_usage_formats_and_device() {
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));

        let texture = FakeTexture { id: 20 };
        cache.maybe_cache_wgpu_texture(&device, Some(&texture), 1, 2, &[3, 4]);
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[3, 4]) == Some(texture.clone()));
        // Each part of the key matters.
        assert!(cache
            .get_cached_wgpu_texture(&device, 9, 2, &[3, 4])
            .is_none());
        assert!(cache
            .get_cached_wgpu_texture(&device, 1, 9, &[3, 4])
            .is_none());
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[3]).is_none());
        assert!(cache
            .get_cached_wgpu_texture(&FakeDevice(2), 1, 2, &[3, 4])
            .is_none());
    }

    #[test]
    fn maybe_cache_wgpu_texture_needs_a_device_entry_and_a_texture() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let device = FakeDevice(1);
        // No entry for the device: nothing is cached.
        cache.maybe_cache_wgpu_texture(&device, Some(&FakeTexture { id: 20 }), 1, 2, &[]);
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[]).is_none());

        let lost = Rc::new(Cell::new(false));
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        cache.maybe_cache_wgpu_texture(&device, None, 1, 2, &[]);
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[]).is_none());
    }

    #[test]
    fn caching_the_same_key_twice_with_the_same_texture_is_allowed() {
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        let texture = FakeTexture { id: 20 };
        cache.maybe_cache_wgpu_texture(&device, Some(&texture), 1, 2, &[]);
        cache.maybe_cache_wgpu_texture(&device, Some(&texture), 1, 2, &[]);
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[]) == Some(texture));
    }

    #[test]
    #[should_panic]
    fn a_different_texture_under_the_same_key_is_rejected() {
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        cache.maybe_cache_wgpu_texture(&device, Some(&FakeTexture { id: 20 }), 1, 2, &[]);
        cache.maybe_cache_wgpu_texture(&device, Some(&FakeTexture { id: 21 }), 1, 2, &[]);
    }

    #[test]
    fn remove_wgpu_texture_from_cache_removes_its_entries_without_destroying_it() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        let texture = FakeTexture { id: 20 };
        let other = FakeTexture { id: 21 };
        cache.maybe_cache_wgpu_texture(&device, Some(&texture), 1, 2, &[]);
        cache.maybe_cache_wgpu_texture(&device, Some(&texture), 3, 4, &[]);
        cache.maybe_cache_wgpu_texture(&device, Some(&other), 5, 6, &[]);

        cache.remove_wgpu_texture_from_cache(&device, &texture);
        assert!(cache.get_cached_wgpu_texture(&device, 1, 2, &[]).is_none());
        assert!(cache.get_cached_wgpu_texture(&device, 3, 4, &[]).is_none());
        assert!(cache.get_cached_wgpu_texture(&device, 5, 6, &[]) == Some(other));
        assert!(destroyed().is_empty());
    }

    #[test]
    fn destroy_wgpu_texture_if_not_cached_keeps_cached_textures() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        let cached = FakeTexture { id: 20 };
        cache.maybe_cache_wgpu_texture(&device, Some(&cached), 1, 2, &[]);

        cache.destroy_wgpu_texture_if_not_cached(&device, Some(&cached));
        cache.destroy_wgpu_texture_if_not_cached(&device, None);
        assert!(destroyed().is_empty());

        let uncached = FakeTexture { id: 21 };
        cache.destroy_wgpu_texture_if_not_cached(&device, Some(&uncached));
        assert_eq!(destroyed(), [21]);
    }

    #[test]
    fn erase_dawn_shared_texture_cache_destroys_the_cached_textures() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost = Rc::new(Cell::new(false));
        let device = FakeDevice(1);
        cache.maybe_cache_shared_texture_memory(&device, Some(&memory(10, &lost)));
        cache.maybe_cache_wgpu_texture(&device, Some(&FakeTexture { id: 20 }), 1, 2, &[]);
        cache.maybe_cache_wgpu_texture(&device, Some(&FakeTexture { id: 21 }), 3, 4, &[]);
        assert!(destroyed().is_empty());

        cache.erase_dawn_shared_texture_cache(&device);
        assert!(cache.get_shared_texture_memory(&device).is_none());
        assert_eq!(destroyed(), [20, 21]);
        // Erasing an unknown device does nothing.
        cache.erase_dawn_shared_texture_cache(&device);
        assert_eq!(destroyed(), [20, 21]);
    }

    #[test]
    fn erase_data_if_device_lost_keeps_live_devices() {
        clear_destroyed();
        let mut cache = DawnSharedTextureCache::<FakeDawn>::new();
        let lost_device = Rc::new(Cell::new(false));
        let live_device = Rc::new(Cell::new(false));
        cache.maybe_cache_shared_texture_memory(&FakeDevice(1), Some(&memory(10, &lost_device)));
        cache.maybe_cache_shared_texture_memory(&FakeDevice(2), Some(&memory(11, &live_device)));
        cache.maybe_cache_wgpu_texture(&FakeDevice(1), Some(&FakeTexture { id: 20 }), 1, 2, &[]);
        cache.maybe_cache_wgpu_texture(&FakeDevice(2), Some(&FakeTexture { id: 21 }), 1, 2, &[]);

        cache.erase_data_if_device_lost();
        assert!(cache.get_shared_texture_memory(&FakeDevice(1)).is_some());
        assert!(cache.get_shared_texture_memory(&FakeDevice(2)).is_some());

        lost_device.set(true);
        cache.erase_data_if_device_lost();
        assert!(cache.get_shared_texture_memory(&FakeDevice(1)).is_none());
        assert!(cache.get_shared_texture_memory(&FakeDevice(2)).is_some());
        assert_eq!(destroyed(), [20]);
    }
}
