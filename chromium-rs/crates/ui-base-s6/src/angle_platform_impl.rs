// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `angle::InitializePlatform`, `angle::ResetPlatform` and the platform methods
//! that ANGLE calls back: clocks, logs, histograms and worker tasks. Port of
//! `ui/gl/angle_platform_impl.{h,cc}`.
//!
//! ANGLE is a library that is loaded at run time. It is called through
//! [`AngleLibrary`], which has the three entry points that the C++ looks up with
//! `get_proc_address`. The embedder implements the logging and histograms in
//! [`AngleHost`]. Worker tasks run on a new thread, since the thread pool of
//! the C++ is not in this crate.

use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// `EGLDisplay`: an opaque handle of the display.
pub type EglDisplay = usize;

/// The names of the platform methods that this port sets. ANGLE's own list,
/// `g_PlatformMethodNames`, is not in the source tree.
pub const PLATFORM_METHOD_NAMES: [&str; 10] = [
    "currentTime",
    "histogramBoolean",
    "histogramCustomCounts",
    "histogramEnumeration",
    "histogramSparse",
    "logError",
    "logWarning",
    "monotonicallyIncreasingTime",
    "recordShaderCacheUse",
    "postWorkerTask",
];

/// The functions that the embedder provides to ANGLE for logs and histograms.
pub trait AngleHost: Send + Sync {
    /// `LOG(ERROR)`.
    fn log_error(&self, message: &str);

    /// `LOG(WARNING)`.
    fn log_warning(&self, message: &str);

    /// `base::HistogramBase::FactoryGet` with the given buckets, then `Add`.
    fn histogram_custom_counts(
        &self,
        name: &str,
        sample: i32,
        min: i32,
        max: i32,
        bucket_count: i32,
    );

    /// `base::LinearHistogram::FactoryGet` with `min` 1, then `Add`.
    fn linear_histogram(&self, name: &str, sample: i32, max: i32, bucket_count: i32);

    /// `base::UmaHistogramSparse`.
    fn histogram_sparse(&self, name: &str, sample: i32);
}

/// The entry points of the ANGLE library that the C++ looks up by name.
pub trait AngleLibrary {
    /// Returns true if the library has the entry point `name`, which is a
    /// `get_proc_address` that does not return null.
    fn has_function(&self, name: &str) -> bool;

    /// `ANGLEGetDisplayPlatform`: fills in the platform methods of `display`
    /// for the named methods, and returns them. Returns `None` if ANGLE refuses.
    fn get_display_platform(
        &mut self,
        display: EglDisplay,
        method_names: &[&str],
    ) -> Option<&mut PlatformMethods>;

    /// `ANGLEResetDisplayPlatform`.
    fn reset_display_platform(&mut self, display: EglDisplay);
}

/// A task that ANGLE posts to run on a worker thread.
pub type WorkerTask = Box<dyn FnOnce() + Send>;

/// `PostWorkerTaskCallback`-style entry: runs a task on a worker thread, and
/// returns the handle so that a caller can wait for it.
pub type PostWorkerTask = fn(WorkerTask) -> JoinHandle<()>;

/// The platform methods that ANGLE calls, as set by [`initialize_platform`].
#[derive(Default)]
pub struct PlatformMethods {
    /// The host for logs and histograms. Set by [`initialize_platform`].
    pub host: Option<Arc<dyn AngleHost>>,
    /// Set only if a thread pool is available, as in the C++.
    pub post_worker_task: Option<PostWorkerTask>,
}

/// `ANGLEPlatformImpl_currentTime`: seconds since the Unix epoch.
pub fn angle_platform_impl_current_time() -> f64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => since_epoch.as_secs_f64(),
        Err(before_epoch) => -before_epoch.duration().as_secs_f64(),
    }
}

/// `ANGLEPlatformImpl_monotonicallyIncreasingTime`: seconds since the first
/// call in this process.
pub fn angle_platform_impl_monotonically_increasing_time() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// `ANGLEPlatformImpl_logError`.
pub fn angle_platform_impl_log_error(host: &dyn AngleHost, message: &str) {
    host.log_error(message);
}

/// `ANGLEPlatformImpl_logWarning`.
pub fn angle_platform_impl_log_warning(host: &dyn AngleHost, message: &str) {
    host.log_warning(message);
}

/// `ANGLEPlatformImpl_histogramCustomCounts`.
pub fn angle_platform_impl_histogram_custom_counts(
    host: &dyn AngleHost,
    name: &str,
    sample: i32,
    min: i32,
    max: i32,
    bucket_count: i32,
) {
    host.histogram_custom_counts(name, sample, min, max, bucket_count);
}

/// `ANGLEPlatformImpl_histogramEnumeration`: a linear histogram whose
/// boundary is `boundary_value`.
pub fn angle_platform_impl_histogram_enumeration(
    host: &dyn AngleHost,
    name: &str,
    sample: i32,
    boundary_value: i32,
) {
    host.linear_histogram(name, sample, boundary_value, boundary_value + 1);
}

/// `ANGLEPlatformImpl_histogramSparse`.
pub fn angle_platform_impl_histogram_sparse(host: &dyn AngleHost, name: &str, sample: i32) {
    host.histogram_sparse(name, sample);
}

/// `ANGLEPlatformImpl_histogramBoolean`: an enumeration of two values.
pub fn angle_platform_impl_histogram_boolean(host: &dyn AngleHost, name: &str, sample: bool) {
    angle_platform_impl_histogram_enumeration(host, name, i32::from(sample), 2);
}

/// `ANGLEPlatformImpl_recordShaderCacheUse`. Does nothing: the metric is no
/// longer required.
pub fn angle_platform_impl_record_shader_cache_use(_in_cache: bool) {}

/// `ANGLEPlatformImpl_postWorkerTask`: runs `callback` on a worker thread. The
/// C++ uses the thread pool with `BLOCK_SHUTDOWN`; here a new thread runs the
/// task, and the handle lets the caller wait for it.
pub fn angle_platform_impl_post_worker_task(callback: WorkerTask) -> JoinHandle<()> {
    std::thread::spawn(move || angle_platform_impl_run_worker_task(callback))
}

/// `AnglePlatformImpl_runWorkerTask`: runs the task on the worker thread.
pub fn angle_platform_impl_run_worker_task(callback: WorkerTask) {
    callback();
}

/// `angle::InitializePlatform`. Returns false if the library does not have the
/// entry point, or if it refuses the display.
pub fn initialize_platform(
    library: &mut dyn AngleLibrary,
    display: EglDisplay,
    host: Arc<dyn AngleHost>,
    thread_pool_available: bool,
) -> bool {
    if !library.has_function("ANGLEGetDisplayPlatform") {
        return false;
    }
    let Some(platform_methods) = library.get_display_platform(display, &PLATFORM_METHOD_NAMES)
    else {
        return false;
    };
    platform_methods.host = Some(host);
    // The thread pool is not available in some unit tests.
    if thread_pool_available {
        platform_methods.post_worker_task = Some(angle_platform_impl_post_worker_task);
    }
    true
}

/// `angle::ResetPlatform`. Does nothing if the library does not have the
/// entry point.
pub fn reset_platform(library: &mut dyn AngleLibrary, display: EglDisplay) {
    if !library.has_function("ANGLEResetDisplayPlatform") {
        return;
    }
    library.reset_display_platform(display);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    #[test]
    fn post_worker_task() {
        let ran = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        let handle = angle_platform_impl_post_worker_task(Box::new(move || {
            flag.store(true, Ordering::SeqCst);
        }));
        handle.join().unwrap();
        assert!(ran.load(Ordering::SeqCst));
    }

    #[derive(Default)]
    struct FakeHost {
        calls: Mutex<Vec<String>>,
    }

    impl AngleHost for FakeHost {
        fn log_error(&self, message: &str) {
            self.calls.lock().unwrap().push(format!("error:{message}"));
        }

        fn log_warning(&self, message: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("warning:{message}"));
        }

        fn histogram_custom_counts(
            &self,
            name: &str,
            sample: i32,
            min: i32,
            max: i32,
            bucket_count: i32,
        ) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("custom:{name}:{sample}:{min}:{max}:{bucket_count}"));
        }

        fn linear_histogram(&self, name: &str, sample: i32, max: i32, bucket_count: i32) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("linear:{name}:{sample}:{max}:{bucket_count}"));
        }

        fn histogram_sparse(&self, name: &str, sample: i32) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("sparse:{name}:{sample}"));
        }
    }

    /// A library with the two entry points, which accepts every display.
    struct FakeLibrary {
        has_get: bool,
        accepts: bool,
        methods: PlatformMethods,
        reset_displays: Vec<EglDisplay>,
    }

    impl AngleLibrary for FakeLibrary {
        fn has_function(&self, name: &str) -> bool {
            match name {
                "ANGLEGetDisplayPlatform" => self.has_get,
                "ANGLEResetDisplayPlatform" => true,
                _ => false,
            }
        }

        fn get_display_platform(
            &mut self,
            _display: EglDisplay,
            _method_names: &[&str],
        ) -> Option<&mut PlatformMethods> {
            if self.accepts {
                Some(&mut self.methods)
            } else {
                None
            }
        }

        fn reset_display_platform(&mut self, display: EglDisplay) {
            self.reset_displays.push(display);
        }
    }

    fn fake_library(has_get: bool, accepts: bool) -> FakeLibrary {
        FakeLibrary {
            has_get,
            accepts,
            methods: PlatformMethods::default(),
            reset_displays: Vec::new(),
        }
    }

    #[test]
    fn initialize_platform_sets_the_host_and_the_worker_task() {
        let host = Arc::new(FakeHost::default());
        let mut library = fake_library(true, true);
        assert!(initialize_platform(&mut library, 7, host.clone(), true));
        assert!(library.methods.host.is_some());
        assert!(library.methods.post_worker_task.is_some());
        library.methods.host.as_ref().unwrap().log_error("boom");
        assert_eq!(*host.calls.lock().unwrap(), vec!["error:boom"]);
    }

    #[test]
    fn initialize_platform_without_thread_pool_or_entry_point() {
        let host: Arc<dyn AngleHost> = Arc::new(FakeHost::default());
        let mut library = fake_library(true, true);
        assert!(initialize_platform(
            &mut library,
            7,
            Arc::clone(&host),
            false
        ));
        assert!(library.methods.post_worker_task.is_none());

        let mut missing = fake_library(false, true);
        assert!(!initialize_platform(
            &mut missing,
            7,
            Arc::clone(&host),
            true
        ));
        assert!(missing.methods.host.is_none());

        let mut refusing = fake_library(true, false);
        assert!(!initialize_platform(&mut refusing, 7, host, true));
        assert!(refusing.methods.host.is_none());
    }

    #[test]
    fn reset_platform_calls_the_entry_point_only_when_present() {
        let mut library = fake_library(true, true);
        reset_platform(&mut library, 9);
        assert_eq!(library.reset_displays, vec![9]);
    }

    #[test]
    fn histograms_pass_their_buckets() {
        let host = FakeHost::default();
        angle_platform_impl_histogram_custom_counts(&host, "c", 3, 1, 10, 5);
        angle_platform_impl_histogram_enumeration(&host, "e", 2, 4);
        angle_platform_impl_histogram_boolean(&host, "b", true);
        angle_platform_impl_histogram_sparse(&host, "s", 8);
        angle_platform_impl_log_error(&host, "err");
        angle_platform_impl_log_warning(&host, "warn");
        assert_eq!(
            *host.calls.lock().unwrap(),
            vec![
                "custom:c:3:1:10:5",
                "linear:e:2:4:5",
                "linear:b:1:2:3",
                "sparse:s:8",
                "error:err",
                "warning:warn",
            ]
        );
    }
}
