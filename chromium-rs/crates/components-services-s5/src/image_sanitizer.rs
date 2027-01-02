// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/image_sanitizer.{h,cc}`, which is in
//! `extensions/browser/image_sanitizer.{h,cc}` in this tree.
//!
//! The sanitizer reads each image of an extension, deletes the file, decodes
//! it, encodes it again as PNG and writes it back. The steps run as tasks on
//! two runners: the I/O runner for the file work, and the current runner for
//! the steps that use the decoded image or report.
//!
//! Differences from the C++:
//! - The decoder is the [`Client::decode_image`] method, not a
//!   `data_decoder::DataDecoder` that the client returns. The data decoder is
//!   an out-of-process Mojo service, and this crate does not have one.
//! - The PNG encoder is passed in as `encode_png`, as `gfx::PNGCodec` needs a
//!   Skia backend that the caller has.
//! - The current sequence is passed in as `current_task_runner`, in place of
//!   `SequencedTaskRunner::GetCurrentDefault()`.
//! - `weak_factory_.InvalidateWeakPtrs()` sets a flag: a posted step that
//!   runs after the report checks the flag and does nothing. Destroying the
//!   sanitizer also stops the steps, as the steps hold a `Weak` reference.
//! - `DumpWithoutCrashing` for a bitmap that is not N32 is not ported.
//! - Paths are raw bytes, as `base::FilePath` is. On non-Unix systems they
//!   are converted lossily to text.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chrome_browser_s40::extension_resource_path_normalizer::{
    normalize_extension_resource_path, FilePath,
};
use third_party_api::skia::{Bitmap, N32};

/// `ImageSanitizer::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Success = 0,
    ImagePathError,
    FileReadError,
    FileDeleteError,
    DecodingError,
    EncodingError,
    FileWriteError,
}

/// `ImageSanitizer::Client`.
pub trait Client {
    /// Decodes `contents` with the default codec and the canvas limit
    /// `kMaxImageCanvas` of C++. The callback gets the image, or `None` where
    /// C++ gets a null `SkBitmap`.
    /// The callback is called once, not from within this call.
    fn decode_image(&self, contents: Vec<u8>, on_decoded: Box<dyn FnOnce(Option<Bitmap>)>);

    /// `OnImageSanitizationDone`: called once, with the path of the failure
    /// or an empty path on success.
    fn on_image_sanitization_done(&self, status: Status, path: &FilePath);

    /// `OnImageDecoded`: called for each decoded image.
    fn on_image_decoded(&self, path: &FilePath, image: &Bitmap);
}

/// A sequence of tasks, as `base::SequencedTaskRunner` runs them. The tasks
/// run in the order they are posted.
pub trait TaskRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// The encoder of a decoded image to PNG bytes, as `gfx::PNGCodec`. The second
/// argument is `discard_transparency`, which the sanitizer passes as `false`.
pub type PngEncoder = Rc<dyn Fn(&Bitmap, bool) -> Option<Vec<u8>>>;

/// `ImageSanitizer`. The sanitizer runs until it reports, and can be dropped
/// earlier, in which case no report is made.
pub struct ImageSanitizer {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    image_dir: PathBuf,
    image_paths: BTreeSet<FilePath>,
    /// Taken when the sanitizer reports, as in C++ `client_`.
    client: Option<Rc<dyn Client>>,
    io_task_runner: Rc<dyn TaskRunner>,
    current_task_runner: Rc<dyn TaskRunner>,
    encode_png: PngEncoder,
    weak_pointers_valid: bool,
}

impl ImageSanitizer {
    /// `CreateAndStart`.
    pub fn create_and_start(
        client: Rc<dyn Client>,
        image_dir: &Path,
        image_relative_paths: &BTreeSet<FilePath>,
        io_task_runner: Rc<dyn TaskRunner>,
        current_task_runner: Rc<dyn TaskRunner>,
        encode_png: PngEncoder,
    ) -> Box<Self> {
        let inner = Rc::new(RefCell::new(Inner {
            image_dir: image_dir.to_path_buf(),
            image_paths: image_relative_paths.clone(),
            client: Some(client),
            io_task_runner,
            current_task_runner,
            encode_png,
            weak_pointers_valid: true,
        }));
        start(&inner);
        Box::new(Self { inner })
    }

    /// Whether the sanitizer has reported, so that it has no client any more.
    /// Dropping the sanitizer also stops the steps, which then do nothing.
    pub fn is_finished(&self) -> bool {
        self.inner.borrow().client.is_none()
    }
}

/// `ReadAndDeleteBinaryFile`: returns the contents, whether the read succeeded
/// and whether the delete succeeded. The delete is always tried.
fn read_and_delete_binary_file(path: &Path) -> (Vec<u8>, bool, bool) {
    let mut contents = Vec::new();
    let mut read_success = false;
    if let Ok(metadata) = fs::metadata(path) {
        let size = metadata.len();
        if let Ok(file) = File::open(path) {
            if let Ok(read) = file.take(size).read_to_end(&mut contents) {
                read_success = read as u64 == size;
            }
        }
    }
    let delete_success = fs::remove_file(path).is_ok();
    (contents, read_success, delete_success)
}

/// `WriteFile(path, data)` of the C++ helper.
fn write_file(path: &Path, data: &[u8]) -> bool {
    fs::write(path, data).is_ok()
}

/// The path of `relative` under `dir`.
fn join_file_path(dir: &Path, relative: &FilePath) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        dir.join(std::ffi::OsStr::from_bytes(relative.as_bytes()))
    }
    #[cfg(not(unix))]
    {
        dir.join(String::from_utf8_lossy(relative.as_bytes()).as_ref())
    }
}

/// Posts `task` to `runner`. The task runs only if the sanitizer still
/// exists and its weak pointers are valid when the task runs.
fn post_weak(
    runner: &Rc<dyn TaskRunner>,
    this: &Rc<RefCell<Inner>>,
    task: impl FnOnce(Rc<RefCell<Inner>>) + 'static,
) {
    let weak = Rc::downgrade(this);
    runner.post_task(Box::new(move || run_if_valid(&weak, task)));
}

/// Runs `task` with the sanitizer, if it still exists and its weak pointers
/// are valid.
fn run_if_valid(weak: &Weak<RefCell<Inner>>, task: impl FnOnce(Rc<RefCell<Inner>>)) {
    let Some(this) = weak.upgrade() else {
        return;
    };
    if !this.borrow().weak_pointers_valid {
        return;
    }
    task(this);
}

/// `Start`.
fn start(this: &Rc<RefCell<Inner>>) {
    let (is_empty, current) = {
        let inner = this.borrow();
        (
            inner.image_paths.is_empty(),
            inner.current_task_runner.clone(),
        )
    };
    if is_empty {
        post_weak(&current, this, |this| report_success(&this));
        return;
    }

    let original_paths = this.borrow().image_paths.clone();
    let mut normalized_image_paths = BTreeSet::new();
    for path in original_paths {
        let absolute = path.as_bytes().first() == Some(&b'/');
        let normalized = if absolute || path.references_parent() {
            None
        } else {
            normalize_extension_resource_path(&path)
        };
        match normalized {
            Some(normalized) => {
                normalized_image_paths.insert(normalized);
            }
            None => {
                let failed = path.clone();
                post_weak(&current, this, move |this| {
                    report_error(&this, Status::ImagePathError, failed)
                });
                return;
            }
        }
    }

    let (dir, io) = {
        let mut inner = this.borrow_mut();
        inner.image_paths = normalized_image_paths.clone();
        (inner.image_dir.clone(), inner.io_task_runner.clone())
    };
    for path in normalized_image_paths {
        let full_image_path = join_file_path(&dir, &path);
        let current = current.clone();
        let weak = Rc::downgrade(this);
        io.post_task(Box::new(move || {
            let (contents, read_successful, delete_successful) =
                read_and_delete_binary_file(&full_image_path);
            current.post_task(Box::new(move || {
                run_if_valid(&weak, move |this| {
                    image_file_read(&this, path, contents, read_successful, delete_successful)
                })
            }));
        }));
    }
}

/// `ImageFileRead`.
fn image_file_read(
    this: &Rc<RefCell<Inner>>,
    image_path: FilePath,
    contents: Vec<u8>,
    read_successful: bool,
    delete_successful: bool,
) {
    if !read_successful {
        report_error(this, Status::FileReadError, image_path);
        return;
    }
    if !delete_successful {
        report_error(this, Status::FileDeleteError, image_path);
        return;
    }
    let client = this.borrow().client.clone();
    let Some(client) = client else {
        return;
    };
    let weak = Rc::downgrade(this);
    client.decode_image(
        contents,
        Box::new(move |decoded| {
            run_if_valid(&weak, move |this| image_decoded(&this, image_path, decoded))
        }),
    );
}

/// `ImageDecoded`. `decoded` is `None` for a null bitmap.
fn image_decoded(this: &Rc<RefCell<Inner>>, image_path: FilePath, decoded: Option<Bitmap>) {
    let decoded = match decoded {
        Some(bitmap) if !bitmap.is_null() => bitmap,
        _ => {
            report_error(this, Status::DecodingError, image_path);
            return;
        }
    };
    if decoded.info().color_type != N32 {
        report_error(this, Status::DecodingError, image_path);
        return;
    }

    let (io, current, encode_png, client) = {
        let inner = this.borrow();
        (
            inner.io_task_runner.clone(),
            inner.current_task_runner.clone(),
            inner.encode_png.clone(),
            inner.client.clone(),
        )
    };
    let weak = Rc::downgrade(this);
    let reencode_path = image_path.clone();
    let to_encode = decoded.clone();
    io.post_task(Box::new(move || {
        let result = encode_png(&to_encode, false);
        current.post_task(Box::new(move || {
            run_if_valid(&weak, move |this| {
                image_reencoded(&this, reencode_path, result)
            })
        }));
    }));
    if let Some(client) = client {
        client.on_image_decoded(&image_path, &decoded);
    }
}

/// `ImageReencoded`. `result` is `None` when the encoding failed.
fn image_reencoded(this: &Rc<RefCell<Inner>>, image_path: FilePath, result: Option<Vec<u8>>) {
    let Some(data) = result else {
        report_error(this, Status::EncodingError, image_path);
        return;
    };
    let (dir, io, current) = {
        let inner = this.borrow();
        (
            inner.image_dir.clone(),
            inner.io_task_runner.clone(),
            inner.current_task_runner.clone(),
        )
    };
    let full_path = join_file_path(&dir, &image_path);
    let weak = Rc::downgrade(this);
    io.post_task(Box::new(move || {
        let success = write_file(&full_path, &data);
        current.post_task(Box::new(move || {
            run_if_valid(&weak, move |this| image_written(&this, image_path, success))
        }));
    }));
}

/// `ImageWritten`.
fn image_written(this: &Rc<RefCell<Inner>>, image_path: FilePath, success: bool) {
    if !success {
        report_error(this, Status::FileWriteError, image_path);
        return;
    }
    let done = {
        let mut inner = this.borrow_mut();
        let removed = inner.image_paths.remove(&image_path);
        debug_assert!(removed, "DCHECK_EQ(1U, removed_count) failed");
        inner.image_paths.is_empty()
    };
    if done {
        report_success(this);
    }
}

/// `ReportSuccess`.
fn report_success(this: &Rc<RefCell<Inner>>) {
    let client = this.borrow_mut().client.take();
    if let Some(client) = client {
        client.on_image_sanitization_done(Status::Success, &FilePath::default());
    }
}

/// `ReportError`: invalidates the pending steps, then reports the failure.
fn report_error(this: &Rc<RefCell<Inner>>, status: Status, path: FilePath) {
    let client = {
        let mut inner = this.borrow_mut();
        inner.weak_pointers_valid = false;
        inner.client.take()
    };
    if let Some(client) = client {
        client.on_image_sanitization_done(status, &path);
    }
}
