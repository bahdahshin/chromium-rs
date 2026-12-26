// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/file_opener_for_upload.h` and
//! `services/network/file_opener_for_upload.cc`.
//!
//! The C++ object gives `WeakPtr`s of itself to the reply callbacks, so here it
//! lives in an `Rc<RefCell<_>>`, and the callbacks hold a `Weak`. Borrows of
//! the object are ended before the client or the final callback is called,
//! since a reply can arrive at once and call back into the object.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::Handle;
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;
use chromium_mojom::services::network::public::mojom::network_context_client::NetworkContextClient;
use chromium_mojom::services::network::public::mojom::originating_process_id::{
    BrowserProcessId, OriginatingProcessId as MojoOriginatingProcessId,
    RendererProcessId as MojoRendererProcessId,
};
use chromium_mojom::url::mojom::url::Url;
use net_base_s2::net_error_list::{Error, ERR_FAILED, OK};
use services_network_s3::originating_process_id::OriginatingProcessId;

/// `base::File`, as the callback of the upload setup gets it. A mojom
/// `ReadOnlyFile` carries the handle and the async flag, and this is the same
/// pair, converted as the C++ typemap does.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    /// The handle of the file.
    pub fd: Handle,
    /// Whether the file is opened for asynchronous use.
    pub r#async: bool,
}

impl From<ReadOnlyFile> for File {
    fn from(file: ReadOnlyFile) -> Self {
        Self {
            fd: file.fd,
            r#async: file.r#async,
        }
    }
}

/// `FileOpenerForUpload::SetUpUploadCallback`.
pub type SetUpUploadCallback = Box<dyn FnOnce(Result<Vec<File>, Error>)>;

/// `FileOpenerForUpload::kMaxFileUploadRequestsPerBatch`: the most file open
/// requests sent to the client in one batch.
pub const MAX_FILE_UPLOAD_REQUESTS_PER_BATCH: usize = 64;

/// `PostCloseFiles`. The C++ posts the files to a sequence that may block,
/// where they are closed. A handle is a number in this port, so closing is
/// dropping, and the files are dropped on the calling thread.
fn post_close_files(opened_files: Vec<File>) {
    drop(opened_files);
}

/// `network::OriginatingProcessId` as the mojom type. The browser process is
/// the legacy value 0, as in `FromUnsafeValue`.
fn to_mojom_process_id(process_id: i32) -> MojoOriginatingProcessId {
    let process = OriginatingProcessId::from_unsafe_value(process_id);
    if process.is_browser() {
        MojoOriginatingProcessId::BrowserProcessId(BrowserProcessId {})
    } else {
        MojoOriginatingProcessId::RendererProcessId(MojoRendererProcessId {
            process_id: process.get_unsafe_value(),
        })
    }
}

/// `network::FileOpenerForUpload`: opens the files of an upload, in batches.
///
/// The files are requested from the `NetworkContextClient`, and the final
/// callback gets them all, or the first error.
pub struct FileOpenerForUpload {
    /// `paths_`: the files requested to be opened.
    paths: Vec<FilePath>,
    /// `url_`: the URL of the upload. The C++ keeps a `raw_ref` to a `GURL`
    /// that outlives this object. A URL is copied here, which is the same value.
    url: Url,
    /// `process_id_`.
    process_id: i32,
    /// `network_context_client_`.
    network_context_client: Rc<dyn NetworkContextClient>,
    /// `set_up_upload_callback_`. Taken when it runs.
    set_up_upload_callback: Option<SetUpUploadCallback>,
    /// `opened_files_`: the files opened so far.
    opened_files: Vec<File>,
}

impl FileOpenerForUpload {
    /// The constructor. It returns the shared object, since the callbacks of
    /// the client need a `Weak` to it.
    pub fn new(
        paths: Vec<FilePath>,
        url: Url,
        process_id: i32,
        network_context_client: Rc<dyn NetworkContextClient>,
        set_up_upload_callback: SetUpUploadCallback,
    ) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            paths,
            url,
            process_id,
            network_context_client,
            set_up_upload_callback: Some(set_up_upload_callback),
            opened_files: Vec::new(),
        }))
    }

    /// `Start()`: starts the file opening operations.
    pub fn start(this: &Rc<RefCell<Self>>) {
        {
            let mut me = this.borrow_mut();
            let count = me.paths.len();
            me.opened_files.reserve(count);
        }
        Self::start_opening_next_batch(this);
    }

    /// `OnFilesForUploadOpened`: the reply for one batch of files.
    fn on_files_for_upload_opened(
        file_opener: Weak<RefCell<Self>>,
        num_files_requested: usize,
        mut error_code: Error,
        opened_files: Vec<File>,
    ) {
        let Some(this) = file_opener.upgrade() else {
            post_close_files(opened_files);
            return;
        };

        if error_code == OK && num_files_requested != opened_files.len() {
            error_code = ERR_FAILED;
        }

        if error_code != OK {
            post_close_files(opened_files);
            Self::files_for_upload_opened_done(&this, error_code);
            return;
        }

        let more_to_open = {
            let mut me = this.borrow_mut();
            me.opened_files.extend(opened_files);
            me.opened_files.len() < me.paths.len()
        };
        if more_to_open {
            Self::start_opening_next_batch(&this);
        } else {
            Self::files_for_upload_opened_done(&this, OK);
        }
    }

    /// `StartOpeningNextBatch`: requests the next batch of files from the client.
    fn start_opening_next_batch(this: &Rc<RefCell<Self>>) {
        let (process, batch, url, client, num_files_to_request) = {
            let me = this.borrow();
            let start = me.opened_files.len();
            let num_files_to_request = me
                .paths
                .len()
                .saturating_sub(start)
                .min(MAX_FILE_UPLOAD_REQUESTS_PER_BATCH);
            let end = start + num_files_to_request;
            let Some(batch) = me.paths.get(start..end).map(<[FilePath]>::to_vec) else {
                // Unreachable, since `end` never passes the end of `paths`.
                drop(me);
                Self::files_for_upload_opened_done(this, ERR_FAILED);
                return;
            };
            (
                to_mojom_process_id(me.process_id),
                batch,
                me.url.clone(),
                Rc::clone(&me.network_context_client),
                num_files_to_request,
            )
        };

        let file_opener = Rc::downgrade(this);
        client.on_file_upload_requested(
            process,
            true,
            batch,
            url,
            Box::new(move |error_code, files: Vec<ReadOnlyFile>| {
                Self::on_files_for_upload_opened(
                    file_opener,
                    num_files_to_request,
                    error_code,
                    files.into_iter().map(File::from).collect(),
                );
            }),
        );
    }

    /// `FilesForUploadOpenedDone`: runs the final callback. On success it gets
    /// the files, which leave the object. On error it gets only the error, and
    /// the files opened so far stay in the object until it is dropped.
    fn files_for_upload_opened_done(this: &Rc<RefCell<Self>>, error_code: Error) {
        let (callback, result) = {
            let mut me = this.borrow_mut();
            let Some(callback) = me.set_up_upload_callback.take() else {
                return;
            };
            let result = if error_code == OK {
                Ok(std::mem::take(&mut me.opened_files))
            } else {
                Err(error_code)
            };
            (callback, result)
        };
        callback(result);
    }
}

impl Drop for FileOpenerForUpload {
    /// `~FileOpenerForUpload`: the files that were opened are closed.
    fn drop(&mut self) {
        if !self.opened_files.is_empty() {
            post_close_files(std::mem::take(&mut self.opened_files));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::originating_process_id::OriginatingProcessId as Mojo;
    use net_base_s2::net_error_list::ERR_ACCESS_DENIED;
    use std::cell::Cell;

    /// The reply callback of one request.
    type ReplyCallback = Box<dyn FnOnce(i32, Vec<ReadOnlyFile>)>;

    /// The calls that the fake client got, and the replies that it sends.
    #[derive(Default)]
    struct FakeClient {
        /// The number of paths in each request, in order.
        batch_sizes: RefCell<Vec<usize>>,
        /// The first path of each request, in order.
        first_paths: RefCell<Vec<String>>,
        /// The process ID of each request.
        processes: RefCell<Vec<Mojo>>,
        /// Whether each request was async.
        asyncs: RefCell<Vec<bool>>,
        /// The error code of each reply.
        reply_error: Cell<i32>,
        /// Whether a reply gives fewer files than were asked for.
        short_reply: Cell<bool>,
        /// The pending reply callbacks, which the test runs.
        pending: RefCell<Vec<ReplyCallback>>,
        /// The URL of the last request.
        url: RefCell<Option<Url>>,
    }

    impl NetworkContextClient for FakeClient {
        fn on_file_upload_requested(
            &self,
            process_id: Mojo,
            r#async: bool,
            file_paths: Vec<FilePath>,
            destination_url: Url,
            callback: Box<dyn FnOnce(i32, Vec<ReadOnlyFile>)>,
        ) {
            self.batch_sizes.borrow_mut().push(file_paths.len());
            self.first_paths.borrow_mut().push(
                file_paths
                    .first()
                    .map(|p| p.path.clone())
                    .unwrap_or_default(),
            );
            self.processes.borrow_mut().push(process_id);
            self.asyncs.borrow_mut().push(r#async);
            *self.url.borrow_mut() = Some(destination_url);
            self.pending.borrow_mut().push(callback);
        }
        fn on_can_send_reporting_reports(
            &self,
            _origins: Vec<chromium_mojom::url::mojom::origin::Origin>,
            _callback: Box<dyn FnOnce(Vec<chromium_mojom::url::mojom::origin::Origin>)>,
        ) {
        }
        fn on_can_send_domain_reliability_upload(
            &self,
            _origin: chromium_mojom::url::mojom::origin::Origin,
            _callback: Box<dyn FnOnce(bool)>,
        ) {
        }
        fn on_can_send_sct_auditing_report(&self, _callback: Box<dyn FnOnce(bool)>) {}
        fn on_new_sct_auditing_report_sent(&self) {}
    }

    /// Answers every pending request with the files that were asked for, or
    /// with the error code of the fake client. Returns the number of replies.
    fn answer_all(client: &FakeClient) -> usize {
        let mut answered = 0;
        loop {
            let next = client.pending.borrow_mut().pop();
            let Some(callback) = next else {
                return answered;
            };
            answered += 1;
            let count = client.batch_sizes.borrow().last().copied().unwrap_or(0);
            let (error, files) = if client.reply_error.get() != 0 {
                (client.reply_error.get(), Vec::new())
            } else {
                let given = if client.short_reply.get() {
                    count.saturating_sub(1)
                } else {
                    count
                };
                let files = (0..given)
                    .map(|i| ReadOnlyFile {
                        fd: Handle(i as u64 + 1),
                        r#async: false,
                    })
                    .collect();
                (OK, files)
            };
            callback(error, files);
        }
    }

    fn paths(count: usize) -> Vec<FilePath> {
        (0..count)
            .map(|i| FilePath {
                path: format!("file{i}"),
            })
            .collect()
    }

    /// A final callback that stores its result.
    type Result_ = Rc<RefCell<Option<Result<Vec<File>, Error>>>>;

    fn callback_into(slot: &Result_) -> SetUpUploadCallback {
        let slot = Rc::clone(slot);
        Box::new(move |result| {
            *slot.borrow_mut() = Some(result);
        })
    }

    #[test]
    fn opens_files_in_batches_of_64() {
        let client = Rc::new(FakeClient::default());
        let slot = Result_::default();
        let opener = FileOpenerForUpload::new(
            paths(70),
            Url::default(),
            7,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        // The first batch is in flight, and it is one of 64.
        assert_eq!(*client.batch_sizes.borrow(), vec![64]);
        assert_eq!(*client.first_paths.borrow(), vec!["file0".to_string()]);
        assert!(slot.borrow().is_none());

        assert_eq!(answer_all(&client), 2);
        assert_eq!(*client.batch_sizes.borrow(), vec![64, 6]);
        assert_eq!(
            *client.first_paths.borrow(),
            vec!["file0".to_string(), "file64".to_string()]
        );
        assert_eq!(*client.asyncs.borrow(), vec![true, true]);
        let result = slot.borrow_mut().take();
        let Some(Ok(files)) = result else {
            panic!("expected files, got {result:?}");
        };
        assert_eq!(files.len(), 70);
        assert_eq!(
            files[0],
            File {
                fd: Handle(1),
                r#async: false
            }
        );
    }

    #[test]
    fn sends_the_process_and_the_url() {
        let client = Rc::new(FakeClient::default());
        let slot = Result_::default();
        let url = Url::default();
        let opener = FileOpenerForUpload::new(
            paths(1),
            url.clone(),
            0,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        assert_eq!(
            *client.processes.borrow(),
            vec![Mojo::BrowserProcessId(BrowserProcessId {})]
        );
        assert_eq!(*client.url.borrow(), Some(url));
        assert_eq!(answer_all(&client), 1);
        assert!(matches!(*slot.borrow(), Some(Ok(_))));
    }

    #[test]
    fn a_renderer_process_id_is_sent() {
        let client = Rc::new(FakeClient::default());
        let slot = Result_::default();
        let opener = FileOpenerForUpload::new(
            paths(1),
            Url::default(),
            42,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        assert_eq!(
            *client.processes.borrow(),
            vec![Mojo::RendererProcessId(MojoRendererProcessId {
                process_id: 42
            })]
        );
    }

    #[test]
    fn a_short_reply_is_an_error_and_the_error_is_reported() {
        let client = Rc::new(FakeClient::default());
        client.short_reply.set(true);
        let slot = Result_::default();
        let opener = FileOpenerForUpload::new(
            paths(3),
            Url::default(),
            1,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        assert_eq!(answer_all(&client), 1);
        assert_eq!(*slot.borrow(), Some(Err(ERR_FAILED)));
    }

    #[test]
    fn an_error_from_the_client_is_passed_on() {
        let client = Rc::new(FakeClient::default());
        client.reply_error.set(ERR_ACCESS_DENIED);
        let slot = Result_::default();
        let opener = FileOpenerForUpload::new(
            paths(2),
            Url::default(),
            1,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        assert_eq!(answer_all(&client), 1);
        assert_eq!(*slot.borrow(), Some(Err(ERR_ACCESS_DENIED)));
        // The callback runs once only.
        assert_eq!(client.batch_sizes.borrow().len(), 1);
    }

    #[test]
    fn a_reply_after_the_opener_is_dropped_closes_the_files() {
        let client = Rc::new(FakeClient::default());
        let slot = Result_::default();
        let opener = FileOpenerForUpload::new(
            paths(2),
            Url::default(),
            1,
            client.clone(),
            callback_into(&slot),
        );
        FileOpenerForUpload::start(&opener);
        drop(opener);
        assert_eq!(answer_all(&client), 1);
        assert!(slot.borrow().is_none());
    }
}
