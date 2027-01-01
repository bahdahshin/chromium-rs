// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/upload_list/upload_list.{h,cc}`.
//!
//! The C++ `UploadList` is a reference-counted base class. Its subclasses
//! implement the three virtual methods that read or change the upload log, and
//! those run on the thread pool. Here they are the methods of
//! [`UploadListSource`], which the [`UploadList`] calls from a background thread.
//!
//! The C++ replies run on the sequence of the `UploadList`. Here the replies
//! are posted with a [`RemotePoster`] to the queue that is given to
//! [`UploadList::new`]. The owner runs that queue to receive them.
//!
//! The C++ `SEQUENCE_CHECKER` checks are left out. The shared state is behind
//! a `Mutex`, and no callback runs while the lock is held.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use chromium_base::task::RemotePoster;
use chromium_base::time::Time;

/// `UploadList::UploadInfo::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    NotUploaded = 0,
    Pending,
    /// `Pending_UserRequested`.
    PendingUserRequested,
    Uploaded,
}

/// `UploadList::UploadInfo`: one upload, or one locally stored file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadInfo {
    /// Only valid when `state` is [`State::Uploaded`].
    pub upload_id: String,
    /// Only valid when `state` is [`State::Uploaded`].
    pub upload_time: Time,
    /// ID for locally stored data that may or may not be uploaded.
    pub local_id: String,
    /// The time the data was captured. This is useful if the data is stored
    /// locally when captured and uploaded at a later time.
    pub capture_time: Time,
    pub state: State,
    /// Identifies where the crash comes from.
    pub source: String,
    /// The MD5sum of the path of the crash meta file.
    pub path_hash: String,
    /// File size for locally stored data.
    pub file_size: Option<i64>,
}

impl UploadInfo {
    /// `UploadInfo(upload_id, upload_time, local_id, capture_time, state)`.
    pub fn new(
        upload_id: &str,
        upload_time: Time,
        local_id: &str,
        capture_time: Time,
        state: State,
    ) -> Self {
        Self {
            upload_id: upload_id.to_owned(),
            upload_time,
            local_id: local_id.to_owned(),
            capture_time,
            state,
            source: String::new(),
            path_hash: String::new(),
            file_size: None,
        }
    }

    /// `UploadInfo(local_id, capture_time, state, file_size)`: constructor for
    /// locally stored data.
    pub fn local(local_id: &str, capture_time: Time, state: State, file_size: i64) -> Self {
        Self {
            upload_id: String::new(),
            upload_time: Time::default(),
            local_id: local_id.to_owned(),
            capture_time,
            state,
            source: String::new(),
            path_hash: String::new(),
            file_size: Some(file_size),
        }
    }

    /// `UploadInfo(upload_id, upload_time)`: an upload that is done.
    pub fn uploaded(upload_id: &str, upload_time: Time) -> Self {
        Self::new(upload_id, upload_time, "", Time::default(), State::Uploaded)
    }
}

/// The part of `UploadList` that its subclasses implement. These run on a
/// background thread, as the C++ runs them on the thread pool.
pub trait UploadListSource: Send + Sync {
    /// `LoadUploadList`: reads the upload log.
    fn load_upload_list(&self) -> Vec<UploadInfo>;

    /// `ClearUploadList`: clears data whose upload time or capture time falls
    /// within the range.
    fn clear_upload_list(&self, begin: Time, end: Time);

    /// `RequestSingleUpload`: requests a user triggered upload for the crash
    /// report with this ID.
    fn request_single_upload(&self, local_id: &str);
}

/// A callback that runs on the owner's queue.
pub type Callback = Box<dyn FnOnce() + Send>;

/// State that the background threads and the owner share.
#[derive(Default)]
struct Shared {
    load_callback: Option<Callback>,
    clear_callback: Option<Callback>,
    uploads: Vec<Arc<UploadInfo>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `UploadList::OnLoadComplete`: stores the uploads and runs the load callback,
/// if one is set. The callback is taken out before it runs.
fn on_load_complete(shared: &Mutex<Shared>, uploads: Vec<UploadInfo>) {
    let callback = {
        let mut state = lock(shared);
        state.uploads = uploads.into_iter().map(Arc::new).collect();
        state.load_callback.take()
    };
    if let Some(callback) = callback {
        callback();
    }
}

/// `UploadList::OnClearComplete`: runs the clear callback, if one is set.
fn on_clear_complete(shared: &Mutex<Shared>) {
    let callback = lock(shared).clear_callback.take();
    if let Some(callback) = callback {
        callback();
    }
}

/// `UploadList`: an asynchronously loaded list of client-side data files that
/// are uploaded to a server.
pub struct UploadList {
    source: Arc<dyn UploadListSource>,
    owner: RemotePoster,
    shared: Arc<Mutex<Shared>>,
}

impl UploadList {
    /// `UploadList()`. The replies are posted to the queue of `owner`.
    pub fn new(source: Arc<dyn UploadListSource>, owner: RemotePoster) -> Self {
        Self {
            source,
            owner,
            shared: Arc::new(Mutex::new(Shared::default())),
        }
    }

    /// `Load`: starts loading the upload list. `callback` runs on the owner's
    /// queue when loading is complete. If this is called twice, the second
    /// callback replaces the first, and the first is not run. As in the C++, two
    /// loads at the same time are not ordered: the list is the one of the load
    /// that is complete last.
    pub fn load(&self, callback: Option<Callback>) {
        let previous = std::mem::replace(&mut lock(&self.shared).load_callback, callback);
        // Dropped after the lock is released, since dropping a callback can run
        // code.
        drop(previous);

        let source = Arc::clone(&self.source);
        let shared = Arc::clone(&self.shared);
        let owner = self.owner.clone();
        thread::spawn(move || {
            let uploads = source.load_upload_list();
            owner.post(move || on_load_complete(&shared, uploads));
        });
    }

    /// `Clear`: clears the data whose upload time or capture time falls within
    /// `begin` to `end`. `callback` runs on the owner's queue when done.
    pub fn clear(&self, begin: Time, end: Time, callback: Option<Callback>) {
        let previous = std::mem::replace(&mut lock(&self.shared).clear_callback, callback);
        drop(previous);

        let source = Arc::clone(&self.source);
        let shared = Arc::clone(&self.shared);
        let owner = self.owner.clone();
        thread::spawn(move || {
            source.clear_upload_list(begin, end);
            owner.post(move || on_clear_complete(&shared));
        });
    }

    /// `CancelLoadCallback`: drops the callback of [`Self::load`]. The uploads
    /// are still stored when loading is complete.
    pub fn cancel_load_callback(&self) {
        let previous = lock(&self.shared).load_callback.take();
        drop(previous);
    }

    /// `RequestSingleUploadAsync`: asks for a user triggered upload, on a
    /// background thread.
    pub fn request_single_upload_async(&self, local_id: &str) {
        let source = Arc::clone(&self.source);
        let local_id = local_id.to_owned();
        thread::spawn(move || source.request_single_upload(&local_id));
    }

    /// `GetUploads`: the `max_count` most recent uploads, in reverse
    /// chronological order, as they were loaded. Only meaningful after the load
    /// callback has run.
    ///
    /// The C++ returns pointers that the list still owns. Here each entry is a
    /// shared pointer to the stored upload.
    pub fn get_uploads(&self, max_count: usize) -> Vec<Arc<UploadInfo>> {
        lock(&self.shared)
            .uploads
            .iter()
            .take(max_count)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use chromium_base::task::TaskQueue;

    use super::*;

    /// A source with fixed uploads that records what it is asked to do.
    #[derive(Default)]
    struct FakeSource {
        uploads: Vec<UploadInfo>,
        cleared: Mutex<Vec<(Time, Time)>>,
        requested: Mutex<Vec<String>>,
    }

    impl UploadListSource for FakeSource {
        fn load_upload_list(&self) -> Vec<UploadInfo> {
            self.uploads.clone()
        }

        fn clear_upload_list(&self, begin: Time, end: Time) {
            lock_vec(&self.cleared).push((begin, end));
        }

        fn request_single_upload(&self, local_id: &str) {
            lock_vec(&self.requested).push(local_id.to_owned());
        }
    }

    fn lock_vec<T>(vec: &Mutex<Vec<T>>) -> MutexGuard<'_, Vec<T>> {
        vec.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn time(seconds: i64) -> Time {
        Time::from_time_t(seconds)
    }

    fn sample_uploads() -> Vec<UploadInfo> {
        vec![
            UploadInfo::uploaded("up-3", time(300)),
            UploadInfo::uploaded("up-2", time(200)),
            UploadInfo::local("local-1", time(100), State::Pending, 42),
        ]
    }

    /// Runs the queue until `done` is true, waiting at most 10 seconds for
    /// each reply.
    fn run_until(queue: &TaskQueue, mut done: impl FnMut() -> bool) {
        for _ in 0..100 {
            if done() {
                return;
            }
            queue.run_until_remote_task(Duration::from_millis(100));
        }
        assert!(done(), "the reply did not arrive");
    }

    #[test]
    fn upload_info_constructors() {
        let local = UploadInfo::local("local-1", time(100), State::NotUploaded, 42);
        assert_eq!("", local.upload_id);
        assert_eq!(Time::default(), local.upload_time);
        assert_eq!("local-1", local.local_id);
        assert_eq!(time(100), local.capture_time);
        assert_eq!(State::NotUploaded, local.state);
        assert_eq!(Some(42), local.file_size);
        assert_eq!("", local.source);
        assert_eq!("", local.path_hash);

        let uploaded = UploadInfo::uploaded("up-1", time(300));
        assert_eq!("up-1", uploaded.upload_id);
        assert_eq!(time(300), uploaded.upload_time);
        assert_eq!(State::Uploaded, uploaded.state);
        assert_eq!(None, uploaded.file_size);

        let full = UploadInfo::new(
            "up-2",
            time(20),
            "local-2",
            time(10),
            State::PendingUserRequested,
        );
        assert_eq!("up-2", full.upload_id);
        assert_eq!("local-2", full.local_id);
        assert_eq!(time(10), full.capture_time);
        assert_eq!(State::PendingUserRequested, full.state);
        assert_eq!(None, full.file_size);
    }

    #[test]
    fn load_stores_uploads_and_runs_the_callback() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource {
            uploads: sample_uploads(),
            ..FakeSource::default()
        });
        let list = UploadList::new(source, queue.remote_poster());
        let runs = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&runs);
        list.load(Some(Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        run_until(&queue, || runs.load(Ordering::SeqCst) == 1);

        let uploads = list.get_uploads(10);
        let ids: Vec<&str> = uploads
            .iter()
            .map(|upload| upload.upload_id.as_str())
            .collect();
        assert_eq!(vec!["up-3", "up-2", ""], ids);
        assert_eq!(3, uploads.len());
    }

    #[test]
    fn get_uploads_returns_at_most_max_count_in_order() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource {
            uploads: sample_uploads(),
            ..FakeSource::default()
        });
        let list = UploadList::new(source, queue.remote_poster());
        list.load(None);
        run_until(&queue, || list.get_uploads(10).len() == 3);

        let first_two = list.get_uploads(2);
        assert_eq!(2, first_two.len());
        assert_eq!("up-3", first_two[0].upload_id);
        assert_eq!("up-2", first_two[1].upload_id);
        assert!(list.get_uploads(0).is_empty());
    }

    #[test]
    fn load_without_callback_still_stores_uploads() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource {
            uploads: sample_uploads(),
            ..FakeSource::default()
        });
        let list = UploadList::new(source, queue.remote_poster());
        list.load(None);
        run_until(&queue, || !list.get_uploads(10).is_empty());
        assert_eq!(3, list.get_uploads(10).len());
    }

    #[test]
    fn second_load_replaces_the_first_callback() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource {
            uploads: sample_uploads(),
            ..FakeSource::default()
        });
        let list = UploadList::new(source, queue.remote_poster());
        let first = Arc::new(AtomicUsize::new(0));
        let second = Arc::new(AtomicUsize::new(0));
        let first_counter = Arc::clone(&first);
        let second_counter = Arc::clone(&second);
        list.load(Some(Box::new(move || {
            first_counter.fetch_add(1, Ordering::SeqCst);
        })));
        list.load(Some(Box::new(move || {
            second_counter.fetch_add(1, Ordering::SeqCst);
        })));
        // Two loads, so two replies. Each reply is one remote task.
        queue.run_until_remote_task(Duration::from_secs(10));
        queue.run_until_remote_task(Duration::from_secs(10));
        assert_eq!(0, first.load(Ordering::SeqCst));
        assert_eq!(1, second.load(Ordering::SeqCst));
    }

    #[test]
    fn cancel_load_callback_keeps_the_uploads() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource {
            uploads: sample_uploads(),
            ..FakeSource::default()
        });
        let list = UploadList::new(source, queue.remote_poster());
        let runs = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&runs);
        list.load(Some(Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        list.cancel_load_callback();
        run_until(&queue, || !list.get_uploads(10).is_empty());
        assert_eq!(0, runs.load(Ordering::SeqCst));
        assert_eq!(3, list.get_uploads(10).len());
    }

    #[test]
    fn clear_passes_the_range_and_runs_the_callback() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource::default());
        let list = UploadList::new(
            Arc::clone(&source) as Arc<dyn UploadListSource>,
            queue.remote_poster(),
        );
        let runs = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&runs);
        list.clear(
            time(1),
            time(2),
            Some(Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            })),
        );
        run_until(&queue, || runs.load(Ordering::SeqCst) == 1);
        assert_eq!(vec![(time(1), time(2))], *lock_vec(&source.cleared));
    }

    #[test]
    fn clear_without_callback_runs_the_clear() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource::default());
        let list = UploadList::new(
            Arc::clone(&source) as Arc<dyn UploadListSource>,
            queue.remote_poster(),
        );
        list.clear(time(5), time(6), None);
        for _ in 0..100 {
            if !lock_vec(&source.cleared).is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(vec![(time(5), time(6))], *lock_vec(&source.cleared));
    }

    #[test]
    fn request_single_upload_runs_in_the_background() {
        let queue = TaskQueue::default();
        let source = Arc::new(FakeSource::default());
        let list = UploadList::new(
            Arc::clone(&source) as Arc<dyn UploadListSource>,
            queue.remote_poster(),
        );
        list.request_single_upload_async("local-9");
        for _ in 0..500 {
            if !lock_vec(&source.requested).is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(vec!["local-9".to_owned()], *lock_vec(&source.requested));
    }
}
