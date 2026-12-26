// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/video_encode_accelerator_factory.h` and
//! `media/gpu/video_encode_accelerator_factory.cc`.
//!
//! The C++ class is an interface with two virtual methods that a backend
//! implements. Here the backend is a trait with the same two methods, and the
//! provided methods `get_supported_profiles` and `create_vea` are the public
//! API. The cache is a `SupportedProfilesCache` that the implementor holds.
//!
//! `gpu::Scheduler` is not ported. The trait takes it as the associated type
//! `GpuScheduler`, so a backend chooses the type, and `None` is the C++ null.

use std::sync::{Mutex, MutexGuard, PoisonError};

use net_url_request_s2::video_encode_accelerator::{SupportedProfile, VideoEncodeAccelerator};

/// The cached result of `ComputeSupportedProfiles`, guarded by a lock.
#[derive(Debug, Default)]
pub struct SupportedProfilesCache {
    supported_profiles: Mutex<Option<Vec<SupportedProfile>>>,
}

impl SupportedProfilesCache {
    /// Locks the cache. A poisoned lock is used as it is, since C++ locks do
    /// not poison.
    fn lock(&self) -> MutexGuard<'_, Option<Vec<SupportedProfile>>> {
        self.supported_profiles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Interface for a factory of one hardware `VideoEncodeAccelerator` backend.
///
/// A factory is the single source of truth for the capabilities of its
/// backend: it determines the supported profiles without instantiating an
/// encoder, and hands them to every encoder it creates.
pub trait VideoEncodeAcceleratorFactory: Sync {
    /// The encoder that `create_vea_internal` returns.
    type Vea: VideoEncodeAccelerator + 'static;
    /// `gpu::Scheduler`, or any type that the backend uses for it.
    type GpuScheduler: ?Sized;

    /// Returns the cache that holds the first successful probe result.
    fn supported_profiles_cache(&self) -> &SupportedProfilesCache;

    /// Queries the platform for the supported profiles. Returning `None`
    /// indicates a transient failure or not-yet-ready backend and causes
    /// `get_supported_profiles` to retry on subsequent calls; any `Some` value
    /// (including an empty vector) is cached definitively.
    ///
    /// Called by `get_supported_profiles` without holding the cache lock until
    /// a result is cached, so implementations must be thread-safe and safe to
    /// call concurrently with both itself and `create_vea_internal`.
    fn compute_supported_profiles(&self) -> Option<Vec<SupportedProfile>>;

    /// Creates a `VideoEncodeAccelerator`, or returns `None` if the backend is
    /// not available. Called by `create_vea`. Implementations must be
    /// thread-safe and safe to call concurrently with both itself and
    /// `compute_supported_profiles`.
    fn create_vea_internal(
        &self,
        gpu_scheduler: Option<&mut Self::GpuScheduler>,
    ) -> Option<Box<Self::Vea>>;

    /// Returns the profiles supported by the encoders created by this factory.
    /// The first successful probe result (including an empty list) is cached,
    /// since querying the platform may be costly. If
    /// `compute_supported_profiles` returns `None`, returns an empty list
    /// without caching, so future calls can retry. Thread-safe.
    fn get_supported_profiles(&self) -> Vec<SupportedProfile> {
        {
            let cached = self.supported_profiles_cache().lock();
            if let Some(profiles) = cached.as_ref() {
                return profiles.clone();
            }
        }

        let Some(profiles) = self.compute_supported_profiles() else {
            return Vec::new();
        };

        let mut cached = self.supported_profiles_cache().lock();
        if cached.is_none() {
            *cached = Some(profiles);
        }
        cached.as_ref().cloned().unwrap_or_default()
    }

    /// Creates a `VideoEncodeAccelerator`, or returns `None` if the backend is
    /// not available. `gpu_scheduler` may be `None` when the caller does not
    /// have one (e.g. in tests or for backends that do not use it).
    /// Thread-safe.
    fn create_vea(&self, gpu_scheduler: Option<&mut Self::GpuScheduler>) -> Option<Box<Self::Vea>> {
        self.create_vea_internal(gpu_scheduler)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use media_base_s3::video_codecs::VideoCodecProfile;
    use media_base_s4::bitrate::Bitrate;
    use media_base_s5::encoder_status::EncoderStatus;
    use media_base_s6::media_log::MediaLog;
    use media_base_s7::video_frame::VideoFrame;
    use net_url_request_s2::video_encode_accelerator::{
        Config, SupportedProfile, VideoEncodeAccelerator, VideoEncodeAcceleratorClient,
    };
    use ui_gfx_s1::geometry::Size;

    use super::*;

    fn make_profiles(profile: VideoCodecProfile) -> Vec<SupportedProfile> {
        vec![SupportedProfile {
            profile,
            ..SupportedProfile::default()
        }]
    }

    /// Test double for the encoder. The factory tests only check whether an
    /// encoder was created, so the methods that the factory never calls are
    /// not implemented.
    struct MockVideoEncodeAccelerator;

    impl VideoEncodeAccelerator for MockVideoEncodeAccelerator {
        type BitstreamBuffer = ();
        type CommandBufferHelper = ();
        type GpuTaskRunner = ();

        fn get_supported_profiles(&mut self) -> Vec<SupportedProfile> {
            Vec::new()
        }

        fn initialize(
            &mut self,
            _config: &Config,
            _client: Rc<dyn VideoEncodeAcceleratorClient>,
            _media_log: Box<MediaLog>,
        ) -> EncoderStatus {
            panic!("not called by the factory tests")
        }

        fn encode(&mut self, _frame: Rc<VideoFrame>, _force_keyframe: bool) {
            panic!("not called by the factory tests")
        }

        fn use_output_bitstream_buffer(&mut self, _buffer: Self::BitstreamBuffer) {
            panic!("not called by the factory tests")
        }

        fn request_encoding_parameters_change(
            &mut self,
            _bitrate: &Bitrate,
            _framerate: u32,
            _size: Option<Size>,
        ) {
            panic!("not called by the factory tests")
        }

        fn destroy(&mut self) {
            panic!("not called by the factory tests")
        }
    }

    #[derive(Default)]
    struct FakeFactory {
        cache: SupportedProfilesCache,
        profiles: Mutex<Option<Vec<SupportedProfile>>>,
        return_encoder: bool,
        compute_count: AtomicI32,
        create_count: AtomicI32,
    }

    impl VideoEncodeAcceleratorFactory for FakeFactory {
        type Vea = MockVideoEncodeAccelerator;
        type GpuScheduler = ();

        fn supported_profiles_cache(&self) -> &SupportedProfilesCache {
            &self.cache
        }

        fn compute_supported_profiles(&self) -> Option<Vec<SupportedProfile>> {
            self.compute_count.fetch_add(1, Ordering::SeqCst);
            self.profiles
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        fn create_vea_internal(
            &self,
            _gpu_scheduler: Option<&mut ()>,
        ) -> Option<Box<MockVideoEncodeAccelerator>> {
            self.create_count.fetch_add(1, Ordering::SeqCst);
            self.return_encoder
                .then(|| Box::new(MockVideoEncodeAccelerator))
        }
    }

    impl FakeFactory {
        fn set_profiles(&self, profiles: Option<Vec<SupportedProfile>>) {
            *self.profiles.lock().unwrap_or_else(PoisonError::into_inner) = profiles;
        }
    }

    #[test]
    fn caches_non_empty_profiles() {
        let factory = FakeFactory::default();
        factory.set_profiles(Some(make_profiles(VideoCodecProfile::H264Baseline)));
        assert_eq!(factory.get_supported_profiles().len(), 1);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 1);

        // Later changes in the platform state are not observed once cached.
        factory.set_profiles(Some(make_profiles(VideoCodecProfile::Vp9Profile0)));
        let profiles = factory.get_supported_profiles();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].profile, VideoCodecProfile::H264Baseline);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn caches_empty_profiles() {
        let factory = FakeFactory::default();
        factory.set_profiles(Some(Vec::new()));
        assert!(factory.get_supported_profiles().is_empty());
        assert!(factory.get_supported_profiles().is_empty());
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 1);

        // Even an empty result is cached once compute returns an engaged value.
        factory.set_profiles(Some(make_profiles(VideoCodecProfile::H264Baseline)));
        assert!(factory.get_supported_profiles().is_empty());
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn does_not_cache_none() {
        let factory = FakeFactory::default();
        assert!(factory.get_supported_profiles().is_empty());
        assert!(factory.get_supported_profiles().is_empty());
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 2);

        // Profiles that only appear later are picked up and then cached.
        factory.set_profiles(Some(make_profiles(VideoCodecProfile::H264Baseline)));
        assert_eq!(factory.get_supported_profiles().len(), 1);
        assert_eq!(factory.get_supported_profiles().len(), 1);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn create_vea_delegates_to_subclass() {
        let mut factory = FakeFactory::default();
        assert!(factory.create_vea(None).is_none());
        assert_eq!(factory.create_count.load(Ordering::SeqCst), 1);

        factory.return_encoder = true;
        assert!(factory.create_vea(None).is_some());
        assert_eq!(factory.create_count.load(Ordering::SeqCst), 2);
    }

    /// Blocks its first probe until released, and answers later probes with
    /// VP9 profile 0.
    struct ConcurrentFactory {
        cache: SupportedProfilesCache,
        slow_probe_started: Mutex<mpsc::Sender<()>>,
        release_slow_probe: Mutex<mpsc::Receiver<()>>,
        compute_count: AtomicI32,
    }

    impl VideoEncodeAcceleratorFactory for ConcurrentFactory {
        type Vea = MockVideoEncodeAccelerator;
        type GpuScheduler = ();

        fn supported_profiles_cache(&self) -> &SupportedProfilesCache {
            &self.cache
        }

        fn compute_supported_profiles(&self) -> Option<Vec<SupportedProfile>> {
            if self.compute_count.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = self
                    .slow_probe_started
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .send(());
                let _ = self
                    .release_slow_probe
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv();
                return Some(make_profiles(VideoCodecProfile::H264Baseline));
            }
            Some(make_profiles(VideoCodecProfile::Vp9Profile0))
        }

        fn create_vea_internal(
            &self,
            _gpu_scheduler: Option<&mut ()>,
        ) -> Option<Box<MockVideoEncodeAccelerator>> {
            None
        }
    }

    #[test]
    fn computes_profiles_outside_lock_and_publishes_first_result() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let factory = Arc::new(ConcurrentFactory {
            cache: SupportedProfilesCache::default(),
            slow_probe_started: Mutex::new(started_tx),
            release_slow_probe: Mutex::new(release_rx),
            compute_count: AtomicI32::new(0),
        });

        let worker_factory = Arc::clone(&factory);
        let worker = thread::spawn(move || worker_factory.get_supported_profiles());

        // Wait until the worker is blocked inside compute_supported_profiles().
        started_rx.recv().ok();

        // The main thread must not block on the slow probe; it computes and
        // publishes VP9 profile 0.
        let main_profiles = factory.get_supported_profiles();
        assert_eq!(main_profiles.len(), 1);
        assert_eq!(main_profiles[0].profile, VideoCodecProfile::Vp9Profile0);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 2);

        // Later calls hit the cache while the worker is still blocked.
        let cached_profiles = factory.get_supported_profiles();
        assert_eq!(cached_profiles.len(), 1);
        assert_eq!(cached_profiles[0].profile, VideoCodecProfile::Vp9Profile0);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 2);

        // Unblock the worker: it returns the already published profiles
        // without overwriting the cache.
        release_tx.send(()).ok();
        let worker_profiles = worker.join().unwrap_or_default();
        assert_eq!(worker_profiles.len(), 1);
        assert_eq!(worker_profiles[0].profile, VideoCodecProfile::Vp9Profile0);
        assert_eq!(factory.compute_count.load(Ordering::SeqCst), 2);
    }
}
