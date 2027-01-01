// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/content/browser/
//! content_language_detection_driver.h` and `.cc`.
//!
//! The C++ class implements the mojo interface
//! `language_detection::mojom::ContentLanguageDetectionDriver`, which is
//! defined in `components/language_detection/content/common/
//! language_detection.mojom`. chromium-mojom does not generate that module, so
//! the interface is the trait [`ContentLanguageDetectionDriverMojom`] here, and
//! [`LanguageDetectionModelStatus`] has the values of the mojom enum.
//!
//! The provider is not owned by the driver, as in C++. The driver holds a
//! `Weak` to it: once the provider is dropped, the driver behaves as if the
//! provider were null.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use components_download_s2::base_file::File;
use components_download_s2::language_detection_model_provider::{
    GetModelCallback, LanguageDetectionModelProvider,
};

/// `mojom::LanguageDetectionModelStatus`. The values are those of the mojom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LanguageDetectionModelStatus {
    /// The model file is currently available. However the model may be reset
    /// due to future updates.
    Readily = 0,
    /// The model file is currently not available but may be downloaded.
    AfterDownload = 1,
    /// The model file is not available because of errors and cannot be
    /// downloaded.
    NotAvailable = 2,
}

/// `mojom::ContentLanguageDetectionDriver`: the mojo interface that the driver
/// implements. The callbacks are the replies of the mojom methods.
pub trait ContentLanguageDetectionDriverMojom {
    /// `GetLanguageDetectionModel`: replies with the model file.
    fn get_language_detection_model(&self, callback: GetModelCallback);

    /// `GetLanguageDetectionModelStatus`: replies with the status.
    fn get_language_detection_model_status(
        &self,
        callback: Box<dyn FnOnce(LanguageDetectionModelStatus)>,
    );
}

/// The queries that the driver makes of the model provider.
pub trait LanguageDetectionModelSource {
    /// `GetLanguageDetectionModelFile`: gives the model file to `callback`.
    fn get_language_detection_model_file(&self, callback: GetModelCallback);
    /// `HasValidModelFile`.
    fn has_valid_model_file(&self) -> bool;
    /// `HasModelEverBeenSet`.
    fn has_model_ever_been_set(&self) -> bool;
}

impl LanguageDetectionModelSource for LanguageDetectionModelProvider {
    fn get_language_detection_model_file(&self, callback: GetModelCallback) {
        LanguageDetectionModelProvider::get_language_detection_model_file(self, callback);
    }

    fn has_valid_model_file(&self) -> bool {
        LanguageDetectionModelProvider::has_valid_model_file(self)
    }

    fn has_model_ever_been_set(&self) -> bool {
        LanguageDetectionModelProvider::has_model_ever_been_set(self)
    }
}

/// `ContentLanguageDetectionDriver`.
pub struct ContentLanguageDetectionDriver {
    /// `language_detection_model_provider_`: not owned. `None` is the null
    /// pointer of the C++.
    language_detection_model_provider: Option<Weak<dyn LanguageDetectionModelSource>>,
    /// `receivers_`: the mojo receivers of the driver.
    receivers: ReceiverSet<dyn ContentLanguageDetectionDriverMojom>,
}

impl ContentLanguageDetectionDriver {
    /// Creates a driver for `language_detection_model_provider`, which may be
    /// `None`.
    pub fn new(
        language_detection_model_provider: Option<Weak<dyn LanguageDetectionModelSource>>,
    ) -> Self {
        Self {
            language_detection_model_provider,
            receivers: ReceiverSet::default(),
        }
    }

    /// The provider, if there is one and it is still alive.
    fn provider(&self) -> Option<Rc<dyn LanguageDetectionModelSource>> {
        self.language_detection_model_provider
            .as_ref()
            .and_then(|provider| provider.upgrade())
    }

    /// `AddReceiver`: adds a receiver for `this`. The receiver holds only a
    /// `Weak` to the driver, because the driver owns the receivers.
    pub fn add_receiver(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn ContentLanguageDetectionDriverMojom>,
    ) {
        let target: Rc<dyn ContentLanguageDetectionDriverMojom> = Rc::new(ReceiverTarget {
            driver: Rc::downgrade(self),
        });
        self.receivers.add(target, receiver);
    }

    /// The number of receivers that are open.
    pub fn receiver_count(&self) -> usize {
        self.receivers.len()
    }

    /// `GetLanguageDetectionModel`: gives the model file to `callback`. With no
    /// provider, the callback gets an empty file.
    pub fn get_language_detection_model(&self, callback: GetModelCallback) {
        match self.provider() {
            None => callback(File::new()),
            Some(provider) => provider.get_language_detection_model_file(callback),
        }
    }

    /// `GetLanguageDetectionModelStatus`: the status of the model.
    pub fn get_language_detection_model_status(&self) -> LanguageDetectionModelStatus {
        let Some(provider) = self.provider() else {
            return LanguageDetectionModelStatus::NotAvailable;
        };
        if provider.has_valid_model_file() {
            return LanguageDetectionModelStatus::Readily;
        }
        if provider.has_model_ever_been_set() {
            return LanguageDetectionModelStatus::NotAvailable;
        }
        LanguageDetectionModelStatus::AfterDownload
    }
}

/// The target of a receiver of the driver: it passes the calls on to the
/// driver, and does nothing once the driver is gone.
struct ReceiverTarget {
    driver: Weak<ContentLanguageDetectionDriver>,
}

impl ContentLanguageDetectionDriverMojom for ReceiverTarget {
    fn get_language_detection_model(&self, callback: GetModelCallback) {
        if let Some(driver) = self.driver.upgrade() {
            driver.get_language_detection_model(callback);
        }
    }

    fn get_language_detection_model_status(
        &self,
        callback: Box<dyn FnOnce(LanguageDetectionModelStatus)>,
    ) {
        if let Some(driver) = self.driver.upgrade() {
            callback(driver.get_language_detection_model_status());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use chromium_base::task::TaskQueue;
    use components_download_s2::download_task_runner::{SequencedTaskRunner, WorkerSequence};
    use components_download_s2::language_detection_model_provider::RecordBooleanHistogram;

    /// A directory that is removed when the test ends.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "content-language-detection-driver-test-{}-{}-{}",
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).expect("create the temporary directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// The model file of the valid-model tests. The C++ tests use
    /// `valid_model.tflite` from the test data, which is not in the source
    /// tree. The provider only checks that the file opens and is a regular
    /// file, so a file with some bytes stands in for it.
    fn write_valid_model(dir: &Path) -> PathBuf {
        let path = dir.join("valid_model.tflite");
        std::fs::write(&path, b"valid model").expect("write model");
        path
    }

    /// Runs the queue until `done` holds, and fails after a long wait.
    fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) {
        for _ in 0..100 {
            if done() {
                return;
            }
            queue.run_until_remote_task(Duration::from_millis(100));
        }
        assert!(done(), "the condition did not hold in time");
    }

    /// A real provider, as the C++ tests create one with the main thread task
    /// runner. Its callbacks run on `queue`.
    fn new_provider(queue: &TaskQueue) -> Rc<LanguageDetectionModelProvider> {
        let background: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        let record: RecordBooleanHistogram = Arc::new(|_name: &str, _sample: bool| {});
        Rc::new(LanguageDetectionModelProvider::new(
            background,
            queue.remote_poster(),
            record,
        ))
    }

    fn weak_provider(
        provider: &Rc<LanguageDetectionModelProvider>,
    ) -> Option<Weak<dyn LanguageDetectionModelSource>> {
        let weak: Weak<LanguageDetectionModelProvider> = Rc::downgrade(provider);
        let weak: Weak<dyn LanguageDetectionModelSource> = weak;
        Some(weak)
    }

    fn status(driver: &ContentLanguageDetectionDriver) -> LanguageDetectionModelStatus {
        driver.get_language_detection_model_status()
    }

    /// Asks `provider` for the model file, sets the model at `path`, and
    /// returns whether the file handed to the requester is valid.
    fn load_model(
        queue: &TaskQueue,
        provider: &LanguageDetectionModelProvider,
        path: PathBuf,
    ) -> bool {
        let result: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let result_in_callback = Arc::clone(&result);
        provider.get_language_detection_model_file(Box::new(move |model_file: File| {
            *result_in_callback.lock().expect("lock") = Some(model_file.is_valid());
        }));
        provider.replace_model_file(path);
        run_until(queue, || result.lock().expect("lock").is_some());
        let is_valid = result.lock().expect("lock").unwrap_or(false);
        is_valid
    }

    /// `NullProviderIsNotAvailable`.
    #[test]
    fn null_provider_is_not_available() {
        let driver = ContentLanguageDetectionDriver::new(None);
        assert_eq!(status(&driver), LanguageDetectionModelStatus::NotAvailable);
    }

    /// `UnsetProviderIsAfterDownload`.
    #[test]
    fn unset_provider_is_after_download() {
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        let driver = ContentLanguageDetectionDriver::new(weak_provider(&provider));
        assert_eq!(status(&driver), LanguageDetectionModelStatus::AfterDownload);
    }

    /// `UnloadedProviderIsNotAvailable_WebViewAndContentShellFallback`.
    #[test]
    fn unloaded_provider_is_not_available() {
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        // CreateLanguageDetectionModelProvider() in content_browser_client.cc
        // calls UnloadModelFile() immediately when OptimizationGuide is absent
        // (e.g. content_shell, Android WebView).
        provider.unload_model_file();
        assert!(provider.has_model_ever_been_set());
        assert!(!provider.has_valid_model_file());

        let driver = ContentLanguageDetectionDriver::new(weak_provider(&provider));
        assert_eq!(status(&driver), LanguageDetectionModelStatus::NotAvailable);
    }

    /// `InvalidModelFileTransitionsToNotAvailable`.
    #[test]
    fn invalid_model_file_transitions_to_not_available() {
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        let dir = TempDir::new();
        let is_valid = load_model(
            &queue,
            &provider,
            dir.path().join("nonexistent_invalid_model.tflite"),
        );
        assert!(!is_valid);

        let driver = ContentLanguageDetectionDriver::new(weak_provider(&provider));
        assert!(provider.has_model_ever_been_set());
        assert!(!provider.has_valid_model_file());
        assert_eq!(status(&driver), LanguageDetectionModelStatus::NotAvailable);
    }

    /// `ValidModelAndSubsequentUnload`.
    #[test]
    fn valid_model_and_subsequent_unload() {
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        let dir = TempDir::new();
        let is_valid = load_model(&queue, &provider, write_valid_model(dir.path()));
        assert!(is_valid);

        let driver = ContentLanguageDetectionDriver::new(weak_provider(&provider));
        assert_eq!(status(&driver), LanguageDetectionModelStatus::Readily);

        provider.unload_model_file();
        assert_eq!(status(&driver), LanguageDetectionModelStatus::NotAvailable);
    }

    /// The driver answers the mojo interface on a receiver that `add_receiver`
    /// binds. The receiver holds only a `Weak` to the driver.
    #[test]
    fn receiver_answers_the_status() {
        let queue = TaskQueue::default();
        let driver = Rc::new(ContentLanguageDetectionDriver::new(None));
        let (pending_remote, pending_receiver) =
            chromium_mojom::bindings::pipe::<dyn ContentLanguageDetectionDriverMojom>(&queue);
        driver.add_receiver(pending_receiver);
        assert_eq!(driver.receiver_count(), 1);

        let remote = pending_remote.bind();
        let slot: Rc<RefCell<Option<LanguageDetectionModelStatus>>> = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        remote.call(move |interface| {
            interface.get_language_detection_model_status(Box::new(move |status| {
                *writer.borrow_mut() = Some(status);
            }));
        });
        queue.run_until_idle();
        assert_eq!(
            *slot.borrow(),
            Some(LanguageDetectionModelStatus::NotAvailable)
        );
    }
}
