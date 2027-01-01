// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webshare/store_files_task.{h,cc}`.
//!
//! [`StoreFilesTask`] stores shared files one after another, in reverse order,
//! as the C++ task does. It is self-owned: it keeps itself alive until the
//! last file finishes, then runs the callback once.
//!
//! C++ runs the steps on a sequenced task runner and replies on the UI thread.
//! Here the steps run on the calling thread. The callback runs synchronously
//! from the last step. The C++ constructor does not take a pipe watcher: the
//! port takes a factory for them, since the watcher is a Mojo object that the
//! [`StoreFileTask`] of each file uses.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use chrome_browser_s30::store_file_task::{
    PipeWatcher, ShareCallback, ShareError, SharedFile, StoreFileTask,
};

/// Makes the pipe watcher that each [`StoreFileTask`] uses.
pub type PipeWatcherFactory = Box<dyn Fn() -> Rc<dyn PipeWatcher>>;

/// `webshare::StoreFilesTask`.
pub struct StoreFilesTask {
    filenames: Vec<PathBuf>,
    /// `files_`: each file is taken when its store starts.
    files: Vec<Option<SharedFile>>,
    /// `available_space_`: shared with each [`StoreFileTask`].
    available_space: Rc<Cell<u64>>,
    callback: Option<ShareCallback>,
    /// `index_`: the number of files that have not started yet.
    index: usize,
    store_file_task: Option<Rc<RefCell<StoreFileTask>>>,
    new_pipe_watcher: PipeWatcherFactory,
    /// Keeps the task alive until the last file finishes, as `delete this`
    /// does in C++.
    self_keep_alive: Option<Rc<RefCell<StoreFilesTask>>>,
}

impl StoreFilesTask {
    /// `StoreFilesTask(filenames, files, available_space, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if `filenames` and `files` differ in length, or if `files` is
    /// empty, as the C++ `CHECK`s do.
    pub fn new(
        filenames: Vec<PathBuf>,
        files: Vec<SharedFile>,
        available_space: u64,
        callback: ShareCallback,
        new_pipe_watcher: PipeWatcherFactory,
    ) -> Rc<RefCell<Self>> {
        assert_eq!(filenames.len(), files.len());
        assert!(!files.is_empty());
        let index = files.len();
        Rc::new(RefCell::new(Self {
            filenames,
            files: files.into_iter().map(Some).collect(),
            available_space: Rc::new(Cell::new(available_space)),
            callback: Some(callback),
            index,
            store_file_task: None,
            new_pipe_watcher,
            self_keep_alive: None,
        }))
    }

    /// `Start()`: takes ownership of the task, and stores the first file.
    pub fn start(this: &Rc<RefCell<Self>>) {
        this.borrow_mut().self_keep_alive = Some(Rc::clone(this));
        Self::on_store_file(this, ShareError::Ok);
    }

    /// `OnStoreFile(result)`: stores the next file, or finishes the task. No
    /// borrow is held while a file task or the callback runs, since they may
    /// reply to this task.
    fn on_store_file(this: &Rc<RefCell<Self>>, result: ShareError) {
        let next = {
            let mut task = this.borrow_mut();
            task.store_file_task = None;
            if result != ShareError::Ok {
                task.index = 0;
            }
            if task.index == 0 {
                None
            } else {
                task.index -= 1;
                let index = task.index;
                let filename = task.filenames[index].clone();
                let file = task.files[index].take().expect("each file is stored once");
                Some((filename, file, Rc::clone(&task.available_space)))
            }
        };

        let Some((filename, file, available_space)) = next else {
            // Finished: the callback runs once, then the self-owned task is
            // released.
            let callback = {
                let mut task = this.borrow_mut();
                task.self_keep_alive = None;
                task.callback.take()
            };
            if let Some(callback) = callback {
                callback(result);
            }
            return;
        };

        let weak = Rc::downgrade(this);
        let pipe_watcher = (this.borrow().new_pipe_watcher)();
        let store_file_task = StoreFileTask::new(
            filename,
            file,
            available_space,
            Box::new(move |store_result| {
                if let Some(task) = weak.upgrade() {
                    Self::on_store_file(&task, store_result);
                }
            }),
            pipe_watcher,
        );
        this.borrow_mut().store_file_task = Some(Rc::clone(&store_file_task));
        StoreFileTask::start(&store_file_task);
    }
}
