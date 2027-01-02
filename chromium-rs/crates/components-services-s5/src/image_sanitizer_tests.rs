// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `image_sanitizer`.
//!
//! The decoder and the encoder are fakes. The C++ tests decode real PNG files
//! with an in-process data decoder. A valid image here is a file that starts
//! with the PNG signature, and it decodes to a 1x1 bitmap. A `Bitmap` of that
//! size is what the fake decoder gives. A crash of the decoder is a decoder that
//! returns no bitmap.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use chrome_browser_s40::extension_resource_path_normalizer::FilePath;
use third_party_api::skia::{Bitmap, ImageInfo};

use crate::image_sanitizer::{Client, ImageSanitizer, PngEncoder, Status, TaskRunner};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const VALID_PNG: &[u8] = b"\x89PNG\r\n\x1a\nvalid image data";
const INVALID_PNG: &[u8] = b"this is not an image";
const ENCODED_PNG: &[u8] = b"\x89PNG\r\n\x1a\nencoded";

fn file_path(text: &str) -> FilePath {
    FilePath::new(text.as_bytes())
}

/// The tasks run in the order they are posted, as a message loop runs them.
#[derive(Default)]
struct Queue {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl Queue {
    /// `RunLoop::Run`: runs the tasks until none is left.
    fn run_until_idle(&self) {
        loop {
            let task = self.tasks.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

impl TaskRunner for Queue {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }
}

/// The `TestClient` of the C++ tests.
struct TestClient {
    decoder_works: Cell<bool>,
    done_callback_called: Cell<bool>,
    last_reported_status: Cell<Option<Status>>,
    last_reported_path: RefCell<FilePath>,
    decoded_image_callback_called: Cell<bool>,
    decoded_images: RefCell<BTreeMap<FilePath, Bitmap>>,
}

impl Default for TestClient {
    fn default() -> Self {
        Self {
            decoder_works: Cell::new(true),
            done_callback_called: Cell::new(false),
            last_reported_status: Cell::new(None),
            last_reported_path: RefCell::new(FilePath::default()),
            decoded_image_callback_called: Cell::new(false),
            decoded_images: RefCell::new(BTreeMap::new()),
        }
    }
}

impl Client for TestClient {
    fn decode_image(&self, contents: Vec<u8>, on_decoded: Box<dyn FnOnce(Option<Bitmap>)>) {
        let decoded = if self.decoder_works.get() && contents.starts_with(PNG_SIGNATURE) {
            Bitmap::new(ImageInfo::n32_premul(1, 1))
        } else {
            None
        };
        on_decoded(decoded);
    }

    fn on_image_sanitization_done(&self, status: Status, path: &FilePath) {
        self.done_callback_called.set(true);
        self.last_reported_status.set(Some(status));
        *self.last_reported_path.borrow_mut() = path.clone();
    }

    fn on_image_decoded(&self, path: &FilePath, image: &Bitmap) {
        self.decoded_image_callback_called.set(true);
        self.decoded_images
            .borrow_mut()
            .insert(path.clone(), image.clone());
    }
}

fn fake_encoder() -> PngEncoder {
    Rc::new(|_bitmap: &Bitmap, _discard_transparency: bool| Some(ENCODED_PNG.to_vec()))
}

/// The fixture: a temporary directory, the queue and the client.
struct Fixture {
    dir: PathBuf,
    queue: Rc<Queue>,
    client: Rc<TestClient>,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let dir =
            std::env::temp_dir().join(format!("image-sanitizer-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create the test directory");
        Fixture {
            dir,
            queue: Rc::new(Queue::default()),
            client: Rc::new(TestClient::default()),
        }
    }

    fn write_file(&self, name: &str, contents: &[u8]) {
        fs::write(self.dir.join(name), contents).expect("write the test image");
    }

    fn create_and_start(&self, paths: &BTreeSet<FilePath>) -> Box<ImageSanitizer> {
        let client: Rc<dyn Client> = self.client.clone();
        let queue: Rc<dyn TaskRunner> = self.queue.clone();
        ImageSanitizer::create_and_start(
            client,
            &self.dir,
            paths,
            queue.clone(),
            queue,
            fake_encoder(),
        )
    }

    /// `WaitForSanitizationDone`.
    fn wait(&self) {
        self.queue.run_until_idle();
    }

    fn last_status(&self) -> Option<Status> {
        self.client.last_reported_status.get()
    }

    fn last_path(&self) -> FilePath {
        self.client.last_reported_path.borrow().clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn set(paths: &[&str]) -> BTreeSet<FilePath> {
    paths.iter().map(|path| file_path(path)).collect()
}

#[test]
fn no_images_provided() {
    let fixture = Fixture::new("no-images");
    let _sanitizer = fixture.create_and_start(&BTreeSet::new());
    fixture.wait();
    assert!(fixture.client.done_callback_called.get());
    assert_eq!(fixture.last_status(), Some(Status::Success));
    assert!(!fixture.client.decoded_image_callback_called.get());
    assert!(fixture.last_path().as_bytes().is_empty());
}

#[test]
fn invalid_path_absolute() {
    let fixture = Fixture::new("absolute");
    let _sanitizer = fixture.create_and_start(&set(&["hello.png", "/usr/bin/root"]));
    fixture.wait();
    assert_eq!(fixture.last_status(), Some(Status::ImagePathError));
    assert_eq!(fixture.last_path(), file_path("/usr/bin/root"));
}

#[test]
fn invalid_path_reference_parent() {
    let fixture = Fixture::new("parent");
    let _sanitizer = fixture.create_and_start(&set(&["hello.png", "hello/../../../usr/bin"]));
    fixture.wait();
    assert_eq!(fixture.last_status(), Some(Status::ImagePathError));
    assert_eq!(fixture.last_path(), file_path("hello/../../../usr/bin"));
}

#[test]
fn valid_case() {
    let fixture = Fixture::new("valid");
    let names: Vec<String> = (0..10).map(|i| format!("image{i}.png")).collect();
    let mut paths = BTreeSet::new();
    for name in &names {
        fixture.write_file(name, VALID_PNG);
        paths.insert(file_path(name));
    }
    let _sanitizer = fixture.create_and_start(&paths);
    fixture.wait();
    assert!(fixture.client.done_callback_called.get());
    assert_eq!(fixture.last_status(), Some(Status::Success));
    assert!(fixture.last_path().as_bytes().is_empty());
    for name in &names {
        let written = fs::metadata(fixture.dir.join(name)).expect("the image is written");
        assert!(written.len() > 0);
        assert!(fixture
            .client
            .decoded_images
            .borrow()
            .contains_key(&file_path(name)));
    }
    for bitmap in fixture.client.decoded_images.borrow().values() {
        assert!(!bitmap.draws_nothing());
    }
    assert_eq!(fixture.client.decoded_images.borrow().len(), 10);
}

#[test]
fn missing_image() {
    let fixture = Fixture::new("missing");
    fixture.write_file("image.png", VALID_PNG);
    let _sanitizer = fixture.create_and_start(&set(&["image.png", "i_don_t_exist.png"]));
    fixture.wait();
    assert_eq!(fixture.last_status(), Some(Status::FileReadError));
    assert_eq!(fixture.last_path(), file_path("i_don_t_exist.png"));
}

#[test]
fn invalid_image() {
    let fixture = Fixture::new("invalid");
    fixture.write_file("good.png", VALID_PNG);
    fixture.write_file("bad.png", INVALID_PNG);
    let _sanitizer = fixture.create_and_start(&set(&["good.png", "bad.png"]));
    fixture.wait();
    assert_eq!(fixture.last_status(), Some(Status::DecodingError));
    assert_eq!(fixture.last_path(), file_path("bad.png"));
}

#[test]
fn no_callback_after_delete() {
    let fixture = Fixture::new("no-callback");
    fixture.write_file("bad.png", INVALID_PNG);
    let sanitizer = fixture.create_and_start(&set(&["bad.png"]));
    drop(sanitizer);
    fixture.wait();
    assert!(!fixture.client.done_callback_called.get());
    assert!(!fixture.client.decoded_image_callback_called.get());
}

#[test]
fn dont_hold_on_to_callbacks_on_failure() {
    let fixture = Fixture::new("hold-failure");
    fixture.write_file("bad.png", INVALID_PNG);
    let _sanitizer = fixture.create_and_start(&set(&["bad.png"]));
    fixture.wait();
    // The test holds the only reference left.
    assert_eq!(Rc::strong_count(&fixture.client), 1);
}

#[test]
fn dont_hold_on_to_callbacks_on_success() {
    let fixture = Fixture::new("hold-success");
    fixture.write_file("good.png", VALID_PNG);
    let _sanitizer = fixture.create_and_start(&set(&["good.png"]));
    fixture.wait();
    assert_eq!(Rc::strong_count(&fixture.client), 1);
}

#[test]
fn data_decoder_service_crashes() {
    let fixture = Fixture::new("decoder-crash");
    fixture.client.decoder_works.set(false);
    fixture.write_file("good.png", VALID_PNG);
    let _sanitizer = fixture.create_and_start(&set(&["good.png"]));
    fixture.wait();
    assert_eq!(fixture.last_status(), Some(Status::DecodingError));
}

#[test]
fn is_finished_after_the_report() {
    let fixture = Fixture::new("finished");
    fixture.write_file("good.png", VALID_PNG);
    let sanitizer = fixture.create_and_start(&set(&["good.png"]));
    assert!(!sanitizer.is_finished());
    fixture.wait();
    assert!(sanitizer.is_finished());
}
