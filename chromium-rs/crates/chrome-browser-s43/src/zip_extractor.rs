// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/image_writer_private/zip_extractor.{h,cc}`.
//!
//! [`is_zip_file`] is `ZipExtractor::IsZipFile`. [`extract`] is
//! `ZipExtractor::Extract`, which extracts the single file of a ZIP archive.
//!
//! `zip::ZipReader` (`third_party/zlib/google/zip_reader.h`) is not in the
//! source tree or in any crate. The calls that the extractor makes on it are the
//! trait [`ZipReader`], which the caller supplies.
//!
//! Differences from the C++:
//! - The C++ object deletes itself in `OnComplete` and `OnError`. Here the
//!   callbacks that the reader holds keep the extraction alive, and the
//!   extraction is released when one of them runs.
//! - The C++ callbacks are bound with weak pointers to the extractor. Here they
//!   hold the extraction, so that it lives until it completes.
//! - `CHECK_GT(num_entries, 0, NotFatalUntil::M161)` does not end the process,
//!   and the next check then reports an invalid archive.
//! - The progress callback is not called when the C++ would bind the null
//!   callback: the progress is then dropped.

use std::cell::RefCell;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chrome_browser_s24::extraction_properties::ExtractionProperties;
use chrome_browser_s4::image_writer_error_constants::{
    TEMP_DIR_ERROR, UNZIP_GENERIC_ERROR, UNZIP_INVALID_ARCHIVE,
};

/// The first four bytes of a ZIP local file header: "PK\x03\x04".
/// See <https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT>.
const EXPECTED_MAGIC: [u8; 4] = [b'P', b'K', 0x03, 0x04];

/// `ZipExtractor::IsZipFile`. True when the file opens and starts with the
/// ZIP magic. A file that cannot be opened or is shorter than the magic is
/// not a ZIP file.
pub fn is_zip_file(image_path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(image_path) else {
        return false;
    };
    let mut magic = [0u8; EXPECTED_MAGIC.len()];
    file.read_exact(&mut magic).is_ok() && magic == EXPECTED_MAGIC
}

/// The fields of `zip::ZipReader::Entry` that the extractor reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// `path`: the name of the entry inside the archive.
    pub path: PathBuf,
    /// `original_size`: the uncompressed size in bytes.
    pub original_size: i64,
}

/// The calls that [`extract`] makes on `zip::ZipReader`.
pub trait ZipReader {
    /// `Open(image_path)`: true on success.
    fn open(&mut self, image_path: &Path) -> bool;

    /// `num_entries()`.
    fn num_entries(&self) -> i32;

    /// `Next()`: moves to the next entry. `None` when there is none.
    fn next(&mut self) -> Option<ZipEntry>;

    /// `ExtractCurrentEntryToFilePathAsync`. Later, or right away, it calls
    /// exactly one of `on_success` and `on_failure`. `progress` gets the number
    /// of bytes extracted so far.
    fn extract_current_entry_to_file_path_async(
        &mut self,
        out_path: &Path,
        on_success: Box<dyn FnOnce()>,
        on_failure: Box<dyn FnOnce()>,
        progress: Box<dyn Fn(i64)>,
    );
}

/// The last component of an archive entry's path, as `FilePath::BaseName`.
#[cfg(unix)]
fn base_name(path: &Path) -> PathBuf {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let bytes = path.as_os_str().as_bytes();
    let start = bytes
        .iter()
        .rposition(|&byte| byte == b'/')
        .map_or(0, |i| i + 1);
    PathBuf::from(std::ffi::OsString::from_vec(bytes[start..].to_vec()))
}

/// The last component of an archive entry's path, as `FilePath::BaseName`.
#[cfg(not(unix))]
fn base_name(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.rsplit(['/', '\\']).next().unwrap_or(""))
}

/// `ZipExtractor`: the state of one extraction.
struct ZipExtractor {
    /// `zip_reader_`. Kept apart from `properties`, so that a callback that
    /// the reader runs right away may read the properties.
    zip_reader: RefCell<Box<dyn ZipReader>>,
    /// `properties_`. Each callback is taken out before it is called.
    properties: RefCell<ExtractionProperties>,
}

/// `ZipExtractor::Extract`: extracts the one file of the archive at
/// `properties.image_path` into `properties.temp_dir_path`. `zip_reader` is
/// the reader of that archive.
pub fn extract(properties: ExtractionProperties, zip_reader: Box<dyn ZipReader>) {
    // The extraction manages its own lifetime, as the C++ object does.
    let extractor = ZipExtractor::new(properties, zip_reader);
    extractor.extract_impl();
}

impl ZipExtractor {
    /// `ZipExtractor(ExtractionProperties)`: the extraction, owned by an `Rc`.
    fn new(properties: ExtractionProperties, zip_reader: Box<dyn ZipReader>) -> Rc<Self> {
        Rc::new(ZipExtractor {
            zip_reader: RefCell::new(zip_reader),
            properties: RefCell::new(properties),
        })
    }

    /// `ExtractImpl`.
    fn extract_impl(self: &Rc<Self>) {
        let image_path = self.properties.borrow().image_path.clone();
        if !self.zip_reader.borrow_mut().open(&image_path) {
            self.on_error(UNZIP_GENERIC_ERROR);
            return;
        }

        // If the ZIP can be opened, it should not be empty. The check is not
        // fatal yet: the next check reports an archive with other than one entry.
        let num_entries = self.zip_reader.borrow().num_entries();
        if num_entries != 1 {
            self.on_error(UNZIP_INVALID_ARCHIVE);
            return;
        }

        // Create a new target to unzip to. The original file is opened by the reader.
        let entry = self.zip_reader.borrow_mut().next();
        let Some(entry) = entry else {
            self.on_error(TEMP_DIR_ERROR);
            return;
        };

        let out_image_path = self
            .properties
            .borrow()
            .temp_dir_path
            .join(base_name(&entry.path));
        let open_callback = self.properties.borrow_mut().open_callback.take();
        if let Some(open_callback) = open_callback {
            open_callback(&out_image_path);
        }

        // Progress is not reported for 0-byte files, so that the progress
        // handler never divides by zero.
        let progress_callback = self.properties.borrow().progress_callback.clone();
        let total = entry.original_size;
        let progress: Box<dyn Fn(i64)> = match progress_callback {
            Some(callback) if total > 0 => Box::new(move |done| callback(total, done)),
            _ => Box::new(|_| {}),
        };

        // The extraction holds itself until `on_complete` or `on_error` runs.
        let on_success: Box<dyn FnOnce()> = {
            let this = Rc::clone(self);
            Box::new(move || this.on_complete())
        };
        let on_failure: Box<dyn FnOnce()> = {
            let this = Rc::clone(self);
            Box::new(move || this.on_error(UNZIP_GENERIC_ERROR))
        };
        self.zip_reader
            .borrow_mut()
            .extract_current_entry_to_file_path_async(
                &out_image_path,
                on_success,
                on_failure,
                progress,
            );
    }

    /// `OnError`: runs the failure callback with `error`.
    fn on_error(&self, error: &str) {
        let failure_callback = self.properties.borrow_mut().failure_callback.take();
        if let Some(failure_callback) = failure_callback {
            failure_callback(error);
        }
    }

    /// `OnComplete`: runs the complete callback.
    fn on_complete(&self) {
        let complete_callback = self.properties.borrow_mut().complete_callback.take();
        if let Some(complete_callback) = complete_callback {
            complete_callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// What the fake reader does with an extraction.
    #[derive(Clone, Copy)]
    enum Outcome {
        Succeed,
        Fail,
    }

    /// A reader with fixed answers. It records the calls it gets.
    struct FakeZipReader {
        opens: bool,
        entries: Vec<ZipEntry>,
        outcome: Outcome,
        progress: Vec<i64>,
        extracted_to: Rc<RefCell<Vec<PathBuf>>>,
        next_calls: Rc<Cell<usize>>,
    }

    impl ZipReader for FakeZipReader {
        fn open(&mut self, _image_path: &Path) -> bool {
            self.opens
        }

        fn num_entries(&self) -> i32 {
            i32::try_from(self.entries.len()).unwrap_or(i32::MAX)
        }

        fn next(&mut self) -> Option<ZipEntry> {
            let index = self.next_calls.get();
            self.next_calls.set(index + 1);
            self.entries.get(index).cloned()
        }

        fn extract_current_entry_to_file_path_async(
            &mut self,
            out_path: &Path,
            on_success: Box<dyn FnOnce()>,
            on_failure: Box<dyn FnOnce()>,
            progress: Box<dyn Fn(i64)>,
        ) {
            self.extracted_to.borrow_mut().push(out_path.to_path_buf());
            for &done in &self.progress {
                progress(done);
            }
            match self.outcome {
                Outcome::Succeed => on_success(),
                Outcome::Fail => on_failure(),
            }
        }
    }

    /// The calls that the callbacks of the extraction received.
    #[derive(Default)]
    struct Seen {
        opened: RefCell<Vec<PathBuf>>,
        completed: Cell<u32>,
        failures: RefCell<Vec<String>>,
        progress: RefCell<Vec<(i64, i64)>>,
    }

    struct Setup {
        opens: bool,
        entries: Vec<ZipEntry>,
        outcome: Outcome,
        progress: Vec<i64>,
        with_progress_callback: bool,
    }

    fn run(setup: Setup) -> (Seen, Rc<RefCell<Vec<PathBuf>>>) {
        let seen = Rc::new(Seen::default());
        let extracted_to = Rc::new(RefCell::new(Vec::new()));
        let reader = FakeZipReader {
            opens: setup.opens,
            entries: setup.entries,
            outcome: setup.outcome,
            progress: setup.progress,
            extracted_to: Rc::clone(&extracted_to),
            next_calls: Rc::new(Cell::new(0)),
        };
        let properties = {
            let open_seen = Rc::clone(&seen);
            let complete_seen = Rc::clone(&seen);
            let failure_seen = Rc::clone(&seen);
            let progress_seen = Rc::clone(&seen);
            ExtractionProperties {
                image_path: PathBuf::from("/images/archive.zip"),
                temp_dir_path: PathBuf::from("/tmp/image_writer"),
                open_callback: Some(Box::new(move |path: &Path| {
                    open_seen.opened.borrow_mut().push(path.to_path_buf());
                })),
                complete_callback: Some(Box::new(move || {
                    complete_seen
                        .completed
                        .set(complete_seen.completed.get() + 1);
                })),
                failure_callback: Some(Box::new(move |error: &str| {
                    failure_seen.failures.borrow_mut().push(error.to_owned());
                })),
                progress_callback: if setup.with_progress_callback {
                    Some(Rc::new(move |total: i64, done: i64| {
                        progress_seen.progress.borrow_mut().push((total, done));
                    }))
                } else {
                    None
                },
            }
        };
        extract(properties, Box::new(reader));
        (
            Rc::try_unwrap(seen).ok().expect("the callbacks are done"),
            extracted_to,
        )
    }

    fn entry(path: &str, original_size: i64) -> ZipEntry {
        ZipEntry {
            path: PathBuf::from(path),
            original_size,
        }
    }

    #[test]
    fn open_failure_reports_unzip_error() {
        let (seen, extracted_to) = run(Setup {
            opens: false,
            entries: vec![entry("disk.img", 10)],
            outcome: Outcome::Succeed,
            progress: Vec::new(),
            with_progress_callback: true,
        });
        assert_eq!(
            *seen.failures.borrow(),
            vec![UNZIP_GENERIC_ERROR.to_owned()]
        );
        assert!(seen.opened.borrow().is_empty());
        assert_eq!(seen.completed.get(), 0);
        assert!(extracted_to.borrow().is_empty());
    }

    #[test]
    fn more_than_one_entry_is_an_invalid_archive() {
        let (seen, _) = run(Setup {
            opens: true,
            entries: vec![entry("a.img", 1), entry("b.img", 1)],
            outcome: Outcome::Succeed,
            progress: Vec::new(),
            with_progress_callback: false,
        });
        assert_eq!(
            *seen.failures.borrow(),
            vec![UNZIP_INVALID_ARCHIVE.to_owned()]
        );
        assert!(seen.opened.borrow().is_empty());
    }

    #[test]
    fn no_entries_is_an_invalid_archive() {
        let (seen, _) = run(Setup {
            opens: true,
            entries: Vec::new(),
            outcome: Outcome::Succeed,
            progress: Vec::new(),
            with_progress_callback: false,
        });
        assert_eq!(
            *seen.failures.borrow(),
            vec![UNZIP_INVALID_ARCHIVE.to_owned()]
        );
    }

    #[test]
    fn extracts_the_base_name_into_the_temp_dir() {
        let (seen, extracted_to) = run(Setup {
            opens: true,
            entries: vec![entry("images/disk.img", 0)],
            outcome: Outcome::Succeed,
            progress: Vec::new(),
            with_progress_callback: false,
        });
        let expected = PathBuf::from("/tmp/image_writer/disk.img");
        assert_eq!(*seen.opened.borrow(), vec![expected.clone()]);
        assert_eq!(*extracted_to.borrow(), vec![expected]);
        assert_eq!(seen.completed.get(), 1);
        assert!(seen.failures.borrow().is_empty());
    }

    #[test]
    fn progress_reports_total_and_bytes_done() {
        let (seen, _) = run(Setup {
            opens: true,
            entries: vec![entry("disk.img", 100)],
            outcome: Outcome::Succeed,
            progress: vec![40, 100],
            with_progress_callback: true,
        });
        assert_eq!(*seen.progress.borrow(), vec![(100, 40), (100, 100)]);
        assert_eq!(seen.completed.get(), 1);
    }

    #[test]
    fn zero_byte_entry_reports_no_progress() {
        let (seen, _) = run(Setup {
            opens: true,
            entries: vec![entry("empty.img", 0)],
            outcome: Outcome::Succeed,
            progress: vec![0],
            with_progress_callback: true,
        });
        assert!(seen.progress.borrow().is_empty());
        assert_eq!(seen.completed.get(), 1);
    }

    #[test]
    fn extraction_error_reports_unzip_error() {
        let (seen, _) = run(Setup {
            opens: true,
            entries: vec![entry("disk.img", 10)],
            outcome: Outcome::Fail,
            progress: Vec::new(),
            with_progress_callback: false,
        });
        assert_eq!(
            *seen.failures.borrow(),
            vec![UNZIP_GENERIC_ERROR.to_owned()]
        );
        assert_eq!(seen.completed.get(), 0);
        assert_eq!(seen.opened.borrow().len(), 1);
    }

    #[test]
    fn a_missing_file_is_not_a_zip_file() {
        assert!(!is_zip_file(Path::new(
            "/nonexistent/image_writer/none.zip"
        )));
    }

    #[test]
    fn a_text_file_is_not_a_zip_file() {
        assert!(!is_zip_file(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("Cargo.toml")
                .as_path()
        ));
    }

    #[test]
    fn a_directory_is_not_a_zip_file() {
        assert!(!is_zip_file(Path::new(env!("CARGO_MANIFEST_DIR"))));
    }

    /// A folder under the system temp directory, removed when the test ends.
    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("zip_extractor_{}_{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create the temp folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Starts with the ZIP magic, and is not a valid archive after it.
    const ZIP_BYTES: &[u8] = b"PK\x03\x04 zip body";
    /// Starts with a tar entry name, not with the ZIP magic.
    const TAR_BYTES: &[u8] = b"test/file.txt\0 tar body";
    /// Starts with the xz magic.
    const XZ_BYTES: &[u8] = b"\xfd7zXZ\x00 xz body";

    /// The C++ `ExtractorTest.IsZipFile`: the answer depends on the contents,
    /// not on the extension, and a file that is copied under another name
    /// keeps its contents.
    #[test]
    fn is_zip_file_looks_at_the_contents_not_the_extension() {
        let folder = TempFolder::new("is_zip_file");
        let write = |name: &str, bytes: &[u8]| {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes).expect("write the fixture");
            path
        };
        let zip = write("test.zip", ZIP_BYTES);
        let tar = write("test.tar", TAR_BYTES);
        let tar_xz = write("test.tar.xz", XZ_BYTES);

        assert!(is_zip_file(&zip));
        assert!(!is_zip_file(&tar));
        assert!(!is_zip_file(&tar_xz));

        // Tests files with incorrect extensions: the ZIP bytes under a .tar
        // name and the tar bytes under a .zip name.
        let swapped = TempFolder::new("is_zip_file_swapped");
        std::fs::write(swapped.path().join("test.tar"), ZIP_BYTES).expect("write");
        std::fs::write(swapped.path().join("test.zip"), TAR_BYTES).expect("write");
        assert!(!is_zip_file(&swapped.path().join("test.zip")));
        assert!(is_zip_file(&swapped.path().join("test.tar")));
    }

    /// Not a C++ test. A file shorter than the four magic bytes is not a ZIP
    /// file, even when its bytes are a prefix of the magic.
    #[test]
    fn a_file_shorter_than_the_magic_is_not_a_zip_file() {
        let folder = TempFolder::new("short_magic");
        let path = folder.path().join("short.zip");
        std::fs::write(&path, b"PK\x03").expect("write the fixture");
        assert!(!is_zip_file(&path));
    }
}
