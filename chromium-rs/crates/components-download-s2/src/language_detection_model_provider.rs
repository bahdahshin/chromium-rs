// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/browser/language_detection_model_provider.{h,cc}`.
//!
//! The provider keeps the model file open, and hands out duplicates of it to
//! the requesters. The file is replaced on the background sequence, see
//! [`BackgroundFile`].
//!
//! The C++ records the loading result with `UMA_HISTOGRAM_BOOLEAN` and posts to
//! the current default sequence. Here the histogram is the closure given to
//! [`LanguageDetectionModelProvider::new`], which is called with
//! [`WAS_LOADED_HISTOGRAM`], and the posts go to the [`RemotePoster`] of the
//! owner queue.

use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use chromium_base::task::RemotePoster;

use crate::background_file::{BackgroundFile, WeakBackgroundFile};
use crate::base_file::File;
use crate::download_task_runner::SequencedTaskRunner;

/// `kMaxPendingRequestsAllowed`: the most model requests that wait for the
/// model to be set.
pub const MAX_PENDING_REQUESTS_ALLOWED: usize = 100;

/// The UMA histogram of the loading result.
pub const WAS_LOADED_HISTOGRAM: &str = "TranslateModelService.LanguageDetectionModel.WasLoaded";

/// `LanguageDetectionModelProvider::GetModelCallback`. It runs on the owner
/// queue, with the file that was requested.
pub type GetModelCallback = Box<dyn FnOnce(File) + Send + 'static>;

/// The boolean histogram recorder: the name and the sample.
pub type RecordBooleanHistogram = Arc<dyn Fn(&str, bool) + Send + Sync>;

/// The state that the replies and the requesters share.
struct ProviderState {
    /// Whether the model file was ever explicitly set, including to an invalid
    /// value. Until then, requests are queued.
    has_model_ever_been_set: bool,
    /// The requests that wait for the model to be set.
    pending_model_requests: Vec<GetModelCallback>,
}

/// Manages access to a file containing the language detection model. It keeps
/// that file open and provides new (copied) instances of the file on request.
pub struct LanguageDetectionModelProvider {
    /// The owner queue, where the callbacks run.
    owner: RemotePoster,
    /// The model file, opened and closed on the background sequence.
    language_detection_model_file: BackgroundFile,
    state: Arc<Mutex<ProviderState>>,
    record_boolean_histogram: RecordBooleanHistogram,
}

fn lock(state: &Mutex<ProviderState>) -> MutexGuard<'_, ProviderState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `LoadModelFile`: opens the model file at `model_file_path`. The file is
/// returned only if it is a regular file. A symbolic link in the last component
/// is not followed, since the file is handed to renderer processes and the
/// model directory may be writable by sandboxed processes.
fn load_model_file(model_file_path: &Path) -> File {
    let file = File::open_read_no_follow(model_file_path);
    if !file.is_valid() {
        return file;
    }
    match file.get_info() {
        Some(info) if !info.is_directory && !info.is_symbolic_link => file,
        _ => File::new(),
    }
}

/// `PostGetModelCallback`: runs `callback` with `file` on the owner queue.
fn post_get_model_callback(owner: &RemotePoster, callback: GetModelCallback, file: File) {
    // If the owner queue is gone, the callback is dropped, as a posted task is.
    let _ = owner.post(move || callback(file));
}

/// `OnModelFileChangedInternal`: records that the model file was set, and gives
/// each waiting request a duplicate of the file. The lock is not held while the
/// requests are posted.
fn on_model_file_changed_internal(
    state: &Mutex<ProviderState>,
    model_file: &BackgroundFile,
    owner: &RemotePoster,
) {
    let pending_model_requests = {
        let mut state = lock(state);
        state.has_model_ever_been_set = true;
        mem::take(&mut state.pending_model_requests)
    };
    for pending_request in pending_model_requests {
        post_get_model_callback(owner, pending_request, model_file.duplicate());
    }
}

/// `ModelFileReplacedCallback`. It runs on the owner queue after the model file
/// was replaced. If the provider is gone, it does nothing.
fn model_file_replaced_callback(
    state: Weak<Mutex<ProviderState>>,
    model_file: WeakBackgroundFile,
    owner: RemotePoster,
    record_boolean_histogram: RecordBooleanHistogram,
) {
    let (Some(state), Some(model_file)) = (state.upgrade(), model_file.upgrade()) else {
        return;
    };
    let was_loaded = model_file.is_valid();
    on_model_file_changed_internal(&state, &model_file, &owner);
    // The recorder of the C++ records when it goes out of scope, after the
    // requests are posted.
    record_boolean_histogram(WAS_LOADED_HISTOGRAM, was_loaded);
}

impl LanguageDetectionModelProvider {
    /// Creates a provider with no model set. `background_task_runner` is the
    /// sequence used for blocking IO, `owner` is the queue where the callbacks
    /// run, and `record_boolean_histogram` records the loading result.
    pub fn new(
        background_task_runner: Arc<dyn SequencedTaskRunner>,
        owner: RemotePoster,
        record_boolean_histogram: RecordBooleanHistogram,
    ) -> Self {
        Self {
            language_detection_model_file: BackgroundFile::new(
                background_task_runner,
                owner.clone(),
            ),
            owner,
            state: Arc::new(Mutex::new(ProviderState {
                has_model_ever_been_set: false,
                pending_model_requests: Vec::new(),
            })),
            record_boolean_histogram,
        }
    }

    /// Provides the model file. The callback is always asynchronous, even if the
    /// model is already available. If the model is known to be unavailable, or
    /// if too many requests are pending, the callback gets the invalid file.
    pub fn get_language_detection_model_file(&self, callback: GetModelCallback) {
        let mut state = lock(&self.state);
        if state.has_model_ever_been_set {
            drop(state);
            let file = self.language_detection_model_file.duplicate();
            post_get_model_callback(&self.owner, callback, file);
            return;
        }
        if state.pending_model_requests.len() < MAX_PENDING_REQUESTS_ALLOWED {
            state.pending_model_requests.push(callback);
            return;
        }
        drop(state);
        post_get_model_callback(&self.owner, callback, File::new());
    }

    /// Provides a path to a new model file that is used from now on. The file is
    /// opened on the background sequence.
    pub fn replace_model_file(&self, path: PathBuf) {
        let state = Arc::downgrade(&self.state);
        let model_file = self.language_detection_model_file.downgrade();
        let owner = self.owner.clone();
        let record_boolean_histogram = Arc::clone(&self.record_boolean_histogram);
        self.language_detection_model_file.replace_file(
            Box::new(move || load_model_file(&path)),
            Box::new(move || {
                model_file_replaced_callback(state, model_file, owner, record_boolean_histogram)
            }),
        );
    }

    /// Unloads the model. This does not reset `has_model_ever_been_set`: after
    /// this, requests receive an invalid file until a valid one is set.
    pub fn unload_model_file(&self) {
        self.language_detection_model_file.invalidate_file();
        on_model_file_changed_internal(
            &self.state,
            &self.language_detection_model_file,
            &self.owner,
        );
    }

    /// Whether a valid model is available. False if the model was never set, or
    /// the model file is invalid.
    pub fn has_valid_model_file(&self) -> bool {
        if !lock(&self.state).has_model_ever_been_set {
            return false;
        }
        self.language_detection_model_file.is_valid()
    }

    /// Whether the model file was ever explicitly set, including to an invalid
    /// value or by unloading.
    pub fn has_model_ever_been_set(&self) -> bool {
        lock(&self.state).has_model_ever_been_set
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chromium_base::task::TaskQueue;

    use super::*;
    use crate::download_task_runner::WorkerSequence;

    /// Runs the owner queue until `done` holds, and fails after a long wait.
    fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) {
        for _ in 0..100 {
            if done() {
                return;
            }
            queue.run_until_remote_task(Duration::from_millis(100));
        }
        assert!(done(), "the condition did not hold in time");
    }

    /// A directory that is removed when the test ends.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "language-detection-provider-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// The valid model of the tests. The C++ tests use `valid_model.tflite` from
    /// the test data, which is not in the source tree. The loader only checks
    /// that the file opens and is a regular file, so a file with some bytes
    /// stands in for it.
    fn write_valid_model(dir: &Path) -> PathBuf {
        let path = dir.join("valid_model.tflite");
        std::fs::write(&path, b"valid model").expect("write model");
        path
    }

    fn new_provider(queue: &TaskQueue) -> LanguageDetectionModelProvider {
        let background: Arc<dyn SequencedTaskRunner> = WorkerSequence::new();
        let record: RecordBooleanHistogram = Arc::new(|_name: &str, _sample: bool| {});
        LanguageDetectionModelProvider::new(background, queue.remote_poster(), record)
    }

    /// Asks for the model file, sets the model at `path`, and returns whether
    /// the file handed to the requester is valid.
    fn load_and_get_model_file_validity(
        queue: &TaskQueue,
        provider: &LanguageDetectionModelProvider,
        path: &Path,
    ) -> bool {
        let result: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let result_in_callback = Arc::clone(&result);
        provider.get_language_detection_model_file(Box::new(move |model_file: File| {
            *result_in_callback.lock().expect("lock") = Some(model_file.is_valid());
        }));
        provider.replace_model_file(path.to_path_buf());
        run_until(queue, || result.lock().expect("lock").is_some());
        let is_valid = result.lock().expect("lock").unwrap_or(false);
        is_valid
    }

    #[test]
    fn no_model_set() {
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        assert!(!provider.has_valid_model_file());
    }

    #[test]
    fn set_model_and_unload() {
        let dir = TempDir::new("set_model_and_unload");
        let model_path = write_valid_model(&dir.path);
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        assert!(!provider.has_valid_model_file());

        let result: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let result_in_callback = Arc::clone(&result);
        provider.get_language_detection_model_file(Box::new(move |model_file: File| {
            *result_in_callback.lock().expect("lock") = Some(model_file.is_valid());
        }));
        provider.replace_model_file(model_path);
        run_until(&queue, || result.lock().expect("lock").is_some());
        assert_eq!(*result.lock().expect("lock"), Some(true));

        assert!(provider.has_valid_model_file());
        provider.unload_model_file();
        assert!(!provider.has_valid_model_file());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_model_file_is_rejected() {
        let dir = TempDir::new("symlinked_model_file_is_rejected");
        let secret = dir.path.join("secret");
        std::fs::write(&secret, b"secret").expect("write secret");
        let link = dir.path.join("model.tflite");
        std::os::unix::fs::symlink(&secret, &link).expect("symlink");
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        assert!(!load_and_get_model_file_validity(&queue, &provider, &link));
        assert!(!provider.has_valid_model_file());
    }

    // A symbolic link pointing at a genuine model must be rejected as well.
    #[cfg(unix)]
    #[test]
    fn symlink_to_valid_model_is_rejected() {
        let dir = TempDir::new("symlink_to_valid_model_is_rejected");
        let model_path = write_valid_model(&dir.path);
        let link = dir.path.join("linked.tflite");
        std::os::unix::fs::symlink(&model_path, &link).expect("symlink");
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        assert!(!load_and_get_model_file_validity(&queue, &provider, &link));
        assert!(!provider.has_valid_model_file());
    }

    #[test]
    fn directory_model_path_is_rejected() {
        let dir = TempDir::new("directory_model_path_is_rejected");
        let queue = TaskQueue::default();
        let provider = new_provider(&queue);
        assert!(!load_and_get_model_file_validity(
            &queue, &provider, &dir.path
        ));
        assert!(!provider.has_valid_model_file());
    }
}
