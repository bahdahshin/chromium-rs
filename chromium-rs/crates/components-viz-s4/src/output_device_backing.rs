// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/service/display_embedder/output_device_backing.h` and
//! `.cc`.
//!
//! The C++ file calls Direct3D, DXGI and DirectComposition, which exist only on
//! Windows, and it creates the shared memory region with the platform. Those
//! calls are the [`OutputDeviceBackend`] trait. The logic around them is
//! ported here as it is.
//!
//! The clients are held as `Weak` references, and the backing is used through
//! `&self`, with its state in a `RefCell`. The clients are called outside that
//! borrow, so a client may call the backing again while it is being told about
//! a resize.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use components_viz_s1::shared_image_format::SinglePlaneFormat;
use components_viz_s1::shared_image_format_utils::shared_memory_size_for_shared_image_format;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use ui_gfx_s1::geometry::size::Size;

/// `kMaxBitmapSizeBytes`: 4 bytes for each pixel of a 16384 x 8192 bitmap.
const K_MAX_BITMAP_SIZE_BYTES: usize = 4 * (16384 * 8192);

/// An `HRESULT` that failed. The value is the error code, as in C++.
pub type Hresult = i32;

/// `OutputDeviceBacking::Client`.
pub trait Client {
    /// `GetViewportPixelSize`.
    fn get_viewport_pixel_size(&self) -> Size;
    /// `ReleaseCanvas`.
    fn release_canvas(&self);
}

/// The pixel format of the staging texture. Only the swap chain format is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagingTextureFormat {
    /// `DXGI_FORMAT_B8G8R8A8_UNORM`, which is `kDXGISwapChainFormat`.
    B8G8R8A8Unorm,
}

/// The description of the staging texture that `GetOrCreateStagingTexture`
/// asks for. The other fields of the C++ `D3D11_TEXTURE2D_DESC` are fixed: one
/// mip level, one array slice, one sample with quality zero, a staging usage,
/// no bind flags, CPU read and write access, and no misc flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StagingTextureDesc {
    pub width: u32,
    pub height: u32,
    pub format: StagingTextureFormat,
}

/// The platform calls of the backing. Each method returns the `HRESULT` of a
/// failed call in `Err`.
pub trait OutputDeviceBackend {
    /// `ID3D11Device`.
    type Device: Clone;
    /// `IDXGIFactory2`.
    type DxgiFactory: Clone;
    /// `IDCompositionDevice`.
    type DcompDevice: Clone;
    /// `ID3D11Texture2D`.
    type StagingTexture: Clone;

    /// `CreateDXGIFactory1`.
    fn create_dxgi_factory(&mut self) -> Result<Self::DxgiFactory, Hresult>;
    /// `D3D11CreateDevice` with the WARP driver and a single-threaded device.
    fn create_d3d11_device(&mut self) -> Result<Self::Device, Hresult>;
    /// `DCompositionCreateDevice` with no DXGI device.
    fn create_dcomposition_device(&mut self) -> Result<Self::DcompDevice, Hresult>;
    /// `ID3D11Device::CreateTexture2D` for a staging texture with no initial
    /// data.
    fn create_staging_texture(
        &mut self,
        device: &Self::Device,
        desc: &StagingTextureDesc,
    ) -> Result<Self::StagingTexture, Hresult>;
    /// The width and height of a texture, from `ID3D11Texture2D::GetDesc`.
    fn staging_texture_size(&self, texture: &Self::StagingTexture) -> Size;
    /// `base::UnsafeSharedMemoryRegion::Create(size)`. An invalid region means
    /// that the creation failed.
    fn create_shared_memory_region(&mut self, size: usize) -> UnsafeSharedMemoryRegion;
}

/// The objects that `GetOrCreateDXObjects` gives out.
pub struct DxObjects<B: OutputDeviceBackend> {
    pub d3d11_device: B::Device,
    pub dxgi_factory: B::DxgiFactory,
    pub dcomp_device: B::DcompDevice,
}

impl<B: OutputDeviceBackend> Clone for DxObjects<B> {
    fn clone(&self) -> Self {
        Self {
            d3d11_device: self.d3d11_device.clone(),
            dxgi_factory: self.dxgi_factory.clone(),
            dcomp_device: self.dcomp_device.clone(),
        }
    }
}

struct State<B: OutputDeviceBackend> {
    backend: B,
    /// `clients_`. A client that is not alive any more is skipped.
    clients: Vec<Weak<dyn Client>>,
    region: UnsafeSharedMemoryRegion,
    created_shm_bytes: usize,
    // The following are used to cache resources that are common to all
    // software output device backings.
    dx_objects: Option<DxObjects<B>>,
    d3d11_staging_texture: Option<B::StagingTexture>,
}

/// `viz::OutputDeviceBacking`.
pub struct OutputDeviceBacking<B: OutputDeviceBackend> {
    state: RefCell<State<B>>,
}

/// `GetViewportSizeInBytes`: the bytes of an RGBA viewport, or `None` when the
/// size is not allowed or the bytes are more than the largest bitmap.
fn get_viewport_size_in_bytes(viewport_size: Size) -> Option<usize> {
    let bytes =
        shared_memory_size_for_shared_image_format(SinglePlaneFormat::RGBA_8888, viewport_size)?;
    if bytes > K_MAX_BITMAP_SIZE_BYTES {
        return None;
    }
    Some(bytes)
}

impl<B: OutputDeviceBackend> OutputDeviceBacking<B> {
    /// `OutputDeviceBacking()`.
    pub fn new(backend: B) -> Self {
        Self {
            state: RefCell::new(State {
                backend,
                clients: Vec::new(),
                region: UnsafeSharedMemoryRegion::default(),
                created_shm_bytes: 0,
                dx_objects: None,
                d3d11_staging_texture: None,
            }),
        }
    }

    /// The clients that are alive, in the order they were registered. Callers
    /// use this list instead of the borrow of the state, so that a client can
    /// call the backing back.
    fn live_clients(&self) -> Vec<Rc<dyn Client>> {
        self.state
            .borrow()
            .clients
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `RegisterClient`. The backing does not own the client.
    pub fn register_client(&self, client: &Rc<dyn Client>) {
        self.state.borrow_mut().clients.push(Rc::downgrade(client));
    }

    /// `UnregisterClient`. Every entry for the client is removed, and then
    /// `ClientResized` runs.
    pub fn unregister_client(&self, client: &Rc<dyn Client>) {
        let weak = Rc::downgrade(client);
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(state
                .clients
                .iter()
                .any(|registered| Weak::ptr_eq(registered, &weak)));
            state
                .clients
                .retain(|registered| !Weak::ptr_eq(registered, &weak));
        }
        self.client_resized();
    }

    /// `ClientResized`. Called when a client has resized. Clients should call
    /// `get_shared_memory_region` after they are registered, once they have a
    /// valid size. It may invalidate the shared memory and call `release_canvas`
    /// on the clients.
    pub fn client_resized(&self) {
        let clients = self.live_clients();
        let max_viewport_size = max_viewport_size_of(&clients);
        {
            let mut state = self.state.borrow_mut();
            let State {
                backend,
                d3d11_staging_texture,
                ..
            } = &mut *state;
            // Check if we already have a staging texture that matches the max
            // viewport size.
            let needs_new_texture = d3d11_staging_texture
                .as_ref()
                .is_some_and(|texture| max_viewport_size != backend.staging_texture_size(texture));
            if needs_new_texture {
                *d3d11_staging_texture = None;
            }
        }

        // If the max viewport size doesn't change then nothing here changes.
        let max_viewport_bytes = max_viewport_bytes_of(&clients);
        if max_viewport_bytes == self.state.borrow().created_shm_bytes {
            return;
        }

        // Otherwise we need to allocate a new shared memory region and clients
        // should re-request it.
        for client in &clients {
            client.release_canvas();
        }
        let mut state = self.state.borrow_mut();
        state.region = UnsafeSharedMemoryRegion::default();
        state.created_shm_bytes = 0;
    }

    /// `GetSharedMemoryRegion`: a shared memory region large enough for
    /// `viewport_size`. Returns `None` when the viewport is empty or too big
    /// to allocate, or when the allocation fails. The region is a duplicate of
    /// the one the backing keeps.
    pub fn get_shared_memory_region(
        &self,
        viewport_size: Size,
    ) -> Option<UnsafeSharedMemoryRegion> {
        // If |viewport_size| is empty or too big don't try to allocate SharedMemory.
        let viewport_bytes = get_viewport_size_in_bytes(viewport_size)?;

        // Allocate a new SharedMemory segment that can fit the largest viewport.
        let region_is_valid = self.state.borrow().region.is_valid();
        if !region_is_valid {
            let max_viewport_bytes = self.get_max_viewport_bytes();
            debug_assert!(viewport_bytes <= max_viewport_bytes);
            let mut state = self.state.borrow_mut();
            let region = state
                .backend
                .create_shared_memory_region(max_viewport_bytes);
            if !region.is_valid() {
                return None;
            }
            state.region = region;
            state.created_shm_bytes = max_viewport_bytes;
        } else {
            // Clients must call Resize() for new |viewport_size|.
            debug_assert!(viewport_bytes <= self.state.borrow().created_shm_bytes);
        }
        let state = self.state.borrow();
        Some(state.region.duplicate())
    }

    /// `GetMaxViewportBytes`: the bytes of the largest viewport of the clients.
    /// The minimum is 1, because a shared memory region of zero bytes cannot be
    /// created.
    pub fn get_max_viewport_bytes(&self) -> usize {
        max_viewport_bytes_of(&self.live_clients())
    }

    /// `GetMaxViewportSize`: the largest width and the largest height of the
    /// clients' viewports.
    pub fn get_max_viewport_size(&self) -> Size {
        max_viewport_size_of(&self.live_clients())
    }

    /// `GetOrCreateDXObjects`: the Direct3D device, the DXGI factory and the
    /// DirectComposition device, created on first use. On failure the
    /// `HRESULT` of the failed call is returned, and nothing is cached.
    pub fn get_or_create_dx_objects(&self) -> Result<DxObjects<B>, Hresult> {
        let mut state = self.state.borrow_mut();
        if let Some(objects) = state.dx_objects.clone() {
            return Ok(objects);
        }
        let dxgi_factory = state.backend.create_dxgi_factory()?;
        let d3d11_device = state.backend.create_d3d11_device()?;
        let dcomp_device = state.backend.create_dcomposition_device()?;
        // Once all of the resources have been allocated into local variables
        // copy them as a group to member variables so the object is never in a
        // half baked state.
        let objects = DxObjects {
            d3d11_device,
            dxgi_factory,
            dcomp_device,
        };
        state.dx_objects = Some(objects.clone());
        Ok(objects)
    }

    /// `GetOrCreateStagingTexture`: the staging texture of the largest viewport,
    /// created if it does not exist. `None` when it cannot be created, or when
    /// there is no device yet.
    pub fn get_or_create_staging_texture(&self) -> Option<B::StagingTexture> {
        if let Some(texture) = self.state.borrow().d3d11_staging_texture.clone() {
            return Some(texture);
        }
        let max_size = self.get_max_viewport_size();
        let mut state = self.state.borrow_mut();
        let device = state.dx_objects.as_ref()?.d3d11_device.clone();
        let desc = StagingTextureDesc {
            width: max_size.width() as u32,
            height: max_size.height() as u32,
            format: StagingTextureFormat::B8G8R8A8Unorm,
        };
        let texture = state.backend.create_staging_texture(&device, &desc).ok()?;
        state.d3d11_staging_texture = Some(texture.clone());
        Some(texture)
    }
}

/// The largest viewport size among the clients. An empty list gives the empty
/// size.
fn max_viewport_size_of(clients: &[Rc<dyn Client>]) -> Size {
    let mut size = Size::default();
    for client in clients {
        size.set_to_max(&client.get_viewport_pixel_size());
    }
    size
}

/// The largest viewport in bytes among the clients that fit, and at least 1.
fn max_viewport_bytes_of(clients: &[Rc<dyn Client>]) -> usize {
    let mut max_bytes = 1;
    for client in clients {
        if let Some(current_bytes) = get_viewport_size_in_bytes(client.get_viewport_pixel_size()) {
            max_bytes = max_bytes.max(current_bytes);
        }
    }
    max_bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{TestRandom, UnguessableToken};
    use std::cell::Cell;
    use std::fs::File;
    use std::os::fd::OwnedFd;

    /// The viewport bytes of an RGBA viewport, as the C++ test computes them.
    fn get_viewport_size_in_bytes_for_test(size: Size) -> usize {
        shared_memory_size_for_shared_image_format(SinglePlaneFormat::RGBA_8888, size).unwrap_or(0)
    }

    /// A fake of the platform calls. Each call is recorded in `calls`. A call
    /// named in `fail_at` returns an error.
    #[derive(Default)]
    struct FakeBackend {
        calls: Vec<&'static str>,
        fail_at: Option<&'static str>,
        /// The size of the texture that `create_staging_texture` last made.
        texture_size: Option<Size>,
        regions_created: Vec<usize>,
        fail_region: bool,
    }

    impl FakeBackend {
        fn call(&mut self, name: &'static str) -> Result<(), Hresult> {
            self.calls.push(name);
            if self.fail_at == Some(name) {
                Err(-1)
            } else {
                Ok(())
            }
        }
    }

    impl OutputDeviceBackend for FakeBackend {
        type Device = u32;
        type DxgiFactory = u32;
        type DcompDevice = u32;
        type StagingTexture = Size;

        fn create_dxgi_factory(&mut self) -> Result<u32, Hresult> {
            self.call("dxgi")?;
            Ok(1)
        }

        fn create_d3d11_device(&mut self) -> Result<u32, Hresult> {
            self.call("d3d11")?;
            Ok(2)
        }

        fn create_dcomposition_device(&mut self) -> Result<u32, Hresult> {
            self.call("dcomp")?;
            Ok(3)
        }

        fn create_staging_texture(
            &mut self,
            device: &u32,
            desc: &StagingTextureDesc,
        ) -> Result<Size, Hresult> {
            assert_eq!(*device, 2, "the texture is made on the D3D11 device");
            assert_eq!(desc.format, StagingTextureFormat::B8G8R8A8Unorm);
            self.call("staging")?;
            let size = Size::new(desc.width as i32, desc.height as i32);
            self.texture_size = Some(size);
            Ok(size)
        }

        fn staging_texture_size(&self, texture: &Size) -> Size {
            *texture
        }

        fn create_shared_memory_region(&mut self, size: usize) -> UnsafeSharedMemoryRegion {
            self.regions_created.push(size);
            if self.fail_region {
                return UnsafeSharedMemoryRegion::default();
            }
            let Ok(fd) = File::open("/dev/null").map(OwnedFd::from) else {
                return UnsafeSharedMemoryRegion::default();
            };
            let guid = UnguessableToken::create(&TestRandom(Cell::new(1))).token();
            UnsafeSharedMemoryRegion::new(fd, size, guid)
        }
    }

    /// A client with a fixed viewport. It counts the calls to `release_canvas`.
    struct TestBackingClient {
        viewport_size: Size,
        release_canvas_called: Cell<bool>,
    }

    impl TestBackingClient {
        fn new(viewport_size: Size) -> Rc<Self> {
            Rc::new(Self {
                viewport_size,
                release_canvas_called: Cell::new(false),
            })
        }
    }

    impl Client for TestBackingClient {
        fn get_viewport_pixel_size(&self) -> Size {
            self.viewport_size
        }

        fn release_canvas(&self) {
            self.release_canvas_called.set(true);
        }
    }

    /// Registers `client` and runs the steps of the C++ constructor.
    fn register<B: OutputDeviceBackend>(
        backing: &OutputDeviceBacking<B>,
        client: &Rc<TestBackingClient>,
    ) {
        let dyn_client: Rc<dyn Client> = Rc::clone(client) as Rc<dyn Client>;
        backing.register_client(&dyn_client);
        backing.client_resized();
        backing.get_shared_memory_region(client.viewport_size);
    }

    fn as_dyn(client: &Rc<TestBackingClient>) -> Rc<dyn Client> {
        Rc::clone(client) as Rc<dyn Client>
    }

    #[test]
    fn get_max_viewport_bytes() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        let client_a = TestBackingClient::new(Size::new(1024, 768));
        register(&backing, &client_a);
        let client_b = TestBackingClient::new(Size::new(1920, 1080));
        register(&backing, &client_b);
        assert_eq!(
            get_viewport_size_in_bytes_for_test(client_b.viewport_size),
            backing.get_max_viewport_bytes()
        );
        assert_eq!(client_b.viewport_size, backing.get_max_viewport_size());
    }

    #[test]
    fn unregister_client() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        let client_a = TestBackingClient::new(Size::new(1920, 1080));
        register(&backing, &client_a);
        let client_b = TestBackingClient::new(Size::new(1080, 1920));
        register(&backing, &client_b);
        let client_c = TestBackingClient::new(Size::new(1024, 768));
        register(&backing, &client_c);

        // Unregister one of the clients with the 1920x1080 viewport size.
        backing.unregister_client(&as_dyn(&client_a));
        // After removing |client_a| the max viewport didn't change so
        // ReleaseCanvas() shouldn't have been called.
        assert!(!client_b.release_canvas_called.get());
        assert!(!client_c.release_canvas_called.get());

        // Unregister the second client with 1920x1080 viewport.
        backing.unregister_client(&as_dyn(&client_b));
        // After removing |client_b| the max viewport did change so
        // ReleaseCanvas() should have been called.
        assert!(client_c.release_canvas_called.get());
        assert_eq!(
            get_viewport_size_in_bytes_for_test(client_c.viewport_size),
            backing.get_max_viewport_bytes()
        );
    }

    #[test]
    fn viewport_size_bigger_than_max() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        // The viewport is bigger than |kMaxBitmapSizeBytes| and OutputDeviceBacking
        // won't try to create a shared memory region for it.
        let client_a = TestBackingClient::new(Size::new(16385, 8193));
        register(&backing, &client_a);
        assert!(backing
            .get_shared_memory_region(client_a.viewport_size)
            .is_none());

        // This should cause a region to get allocated.
        let client_b = TestBackingClient::new(Size::new(1024, 768));
        register(&backing, &client_b);
        assert!(backing
            .get_shared_memory_region(client_b.viewport_size)
            .is_some());

        // Even though SharedMemory was allocated to fit |client_b|, it will be too
        // small for |client_a| and GetSharedMemoryRegion() should still return null.
        assert!(backing
            .get_shared_memory_region(client_a.viewport_size)
            .is_none());
    }

    #[test]
    fn region_is_created_once_at_the_max_size() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        let client = TestBackingClient::new(Size::new(1024, 768));
        register(&backing, &client);
        assert!(backing
            .get_shared_memory_region(client.viewport_size)
            .is_some());
        assert!(backing
            .get_shared_memory_region(client.viewport_size)
            .is_some());
        let created = backing.state.borrow().backend.regions_created.clone();
        assert_eq!(
            created,
            vec![get_viewport_size_in_bytes_for_test(client.viewport_size)]
        );
    }

    #[test]
    fn failed_region_creation_gives_none() {
        let backend = FakeBackend {
            fail_region: true,
            ..Default::default()
        };
        let backing = OutputDeviceBacking::new(backend);
        let client = TestBackingClient::new(Size::new(1024, 768));
        register(&backing, &client);
        assert!(backing
            .get_shared_memory_region(client.viewport_size)
            .is_none());
    }

    #[test]
    fn empty_viewport_gets_the_smallest_region() {
        // An empty viewport has zero bytes, which is not too big. The region is
        // then made with the minimum size of one byte, as in C++.
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        assert!(backing.get_shared_memory_region(Size::new(0, 0)).is_some());
        assert_eq!(backing.state.borrow().backend.regions_created, vec![1]);
    }

    #[test]
    fn max_viewport_bytes_is_at_least_one_without_clients() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        assert_eq!(backing.get_max_viewport_bytes(), 1);
        assert_eq!(backing.get_max_viewport_size(), Size::default());
    }

    #[test]
    fn dx_objects_are_created_once_in_order() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        let objects = backing.get_or_create_dx_objects().expect("created");
        assert_eq!(objects.d3d11_device, 2);
        assert_eq!(objects.dxgi_factory, 1);
        assert_eq!(objects.dcomp_device, 3);
        let _again = backing.get_or_create_dx_objects().expect("cached");
        assert_eq!(
            backing.state.borrow().backend.calls,
            vec!["dxgi", "d3d11", "dcomp"]
        );
    }

    #[test]
    fn dx_failure_is_returned_and_nothing_is_cached() {
        let backend = FakeBackend {
            fail_at: Some("d3d11"),
            ..Default::default()
        };
        let backing = OutputDeviceBacking::new(backend);
        assert_eq!(backing.get_or_create_dx_objects().err(), Some(-1));
        assert!(backing.state.borrow().dx_objects.is_none());
        // The factory was made, and the later calls were not.
        assert_eq!(backing.state.borrow().backend.calls, vec!["dxgi", "d3d11"]);
    }

    #[test]
    fn staging_texture_needs_a_device() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        assert!(backing.get_or_create_staging_texture().is_none());
    }

    #[test]
    fn staging_texture_is_made_once_and_replaced_on_resize() {
        let backing = OutputDeviceBacking::new(FakeBackend::default());
        backing.get_or_create_dx_objects().expect("created");
        let client = TestBackingClient::new(Size::new(800, 600));
        register(&backing, &client);

        assert_eq!(
            backing.get_or_create_staging_texture(),
            Some(Size::new(800, 600))
        );
        assert_eq!(
            backing.get_or_create_staging_texture(),
            Some(Size::new(800, 600))
        );
        assert_eq!(
            backing
                .state
                .borrow()
                .backend
                .calls
                .iter()
                .filter(|c| **c == "staging")
                .count(),
            1
        );

        // A bigger client changes the max size: the texture is made again at the
        // next resize check.
        let bigger = TestBackingClient::new(Size::new(1000, 700));
        register(&backing, &bigger);
        backing.client_resized();
        assert!(backing.state.borrow().d3d11_staging_texture.is_none());
        assert_eq!(
            backing.get_or_create_staging_texture(),
            Some(Size::new(1000, 700))
        );
    }
}
