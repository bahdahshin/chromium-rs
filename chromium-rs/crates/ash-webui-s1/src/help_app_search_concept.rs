// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/help_app_ui/search/search_concept.{h,cc}`, with the
//! persistent proto of `search_concept.proto` and the unit tests of
//! `search_concept_unittest.cc`.
//!
//! The C++ reads and writes the file on a thread pool and replies on the
//! calling sequence. Here the blocking work runs on the [`TaskQueue`] that the
//! caller gives to [`SearchConcept::new`], and the reply is posted to the queue
//! that [`SearchConcept::get_search_concepts`] is given, as
//! `PostTaskAndReplyWithResult` does.
//!
//! The `mojom::SearchConcept` of `search.mojom` has no crate of its own, so it
//! is [`SearchConceptMojom`]. Its `string` fields are kept as bytes, as the C++
//! `std::string` holds them, and its `mojo_base.mojom.String16` fields are
//! `Vec<u16>`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::wire::{self, Message};

/// `ash::help_app::mojom::SearchConcept` (search.mojom).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchConceptMojom {
    /// `string id`: unique identifier for this concept.
    pub id: Vec<u8>,
    /// `String16 title`.
    pub title: Vec<u16>,
    /// `String16 main_category`.
    pub main_category: Vec<u16>,
    /// `array<String16> tags`.
    pub tags: Vec<Vec<u16>>,
    /// `string tag_locale`.
    pub tag_locale: Vec<u8>,
    /// `string url_path_with_parameters`.
    pub url_path_with_parameters: Vec<u8>,
    /// `string locale`.
    pub locale: Vec<u8>,
}

/// `ash::help_app::SearchConceptProto::Concept`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchConceptProtoConcept {
    /// Required `bytes id = 1`.
    pub id: Option<Vec<u8>>,
    /// `bytes title = 2`.
    pub title: Option<Vec<u8>>,
    /// `bytes main_category = 3`.
    pub main_category: Option<Vec<u8>>,
    /// `repeated bytes tags = 4`.
    pub tags: Vec<Vec<u8>>,
    /// `bytes tag_locale = 5`.
    pub tag_locale: Option<Vec<u8>>,
    /// `bytes url_path_with_parameters = 6`.
    pub url_path_with_parameters: Option<Vec<u8>>,
    /// `bytes locale = 7`.
    pub locale: Option<Vec<u8>>,
    unknown_fields: Vec<u8>,
}

impl Message for SearchConceptProtoConcept {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        let unknown = &mut self.unknown_fields;
        match number {
            1 => wire::get_opt::<wire::Bytes>(&mut self.id, 1, wire, r, unknown),
            2 => wire::get_opt::<wire::Bytes>(&mut self.title, 2, wire, r, unknown),
            3 => wire::get_opt::<wire::Bytes>(&mut self.main_category, 3, wire, r, unknown),
            4 => wire::get_rep::<wire::Bytes>(&mut self.tags, 4, wire, r, unknown),
            5 => wire::get_opt::<wire::Bytes>(&mut self.tag_locale, 5, wire, r, unknown),
            6 => wire::get_opt::<wire::Bytes>(
                &mut self.url_path_with_parameters,
                6,
                wire,
                r,
                unknown,
            ),
            7 => wire::get_opt::<wire::Bytes>(&mut self.locale, 7, wire, r, unknown),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Bytes>(w, 1, &self.id);
        wire::put_opt::<wire::Bytes>(w, 2, &self.title);
        wire::put_opt::<wire::Bytes>(w, 3, &self.main_category);
        wire::put_rep::<wire::Bytes>(w, 4, &self.tags);
        wire::put_opt::<wire::Bytes>(w, 5, &self.tag_locale);
        wire::put_opt::<wire::Bytes>(w, 6, &self.url_path_with_parameters);
        wire::put_opt::<wire::Bytes>(w, 7, &self.locale);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.id.is_some()
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<SearchConceptProtoConcept> =
            std::sync::LazyLock::new(SearchConceptProtoConcept::default);
        &DEFAULT
    }
}

/// `ash::help_app::SearchConceptProto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchConceptProto {
    /// `optional int32 version = 1`.
    pub version: Option<i32>,
    /// `repeated Concept concepts = 2`.
    pub concepts: Vec<SearchConceptProtoConcept>,
    unknown_fields: Vec<u8>,
}

impl SearchConceptProto {
    /// `has_version()`.
    pub fn has_version(&self) -> bool {
        self.version.is_some()
    }

    /// `version()`: 0 when the field is not set.
    pub fn version(&self) -> i32 {
        self.version.unwrap_or(0)
    }
}

impl Message for SearchConceptProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        let unknown = &mut self.unknown_fields;
        match number {
            1 => wire::get_opt::<wire::Int32>(&mut self.version, 1, wire, r, unknown),
            2 => wire::get_rep::<wire::Msg<SearchConceptProtoConcept>>(
                &mut self.concepts,
                2,
                wire,
                r,
                unknown,
            ),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Int32>(w, 1, &self.version);
        wire::put_rep::<wire::Msg<SearchConceptProtoConcept>>(w, 2, &self.concepts);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.concepts
            .iter()
            .all(SearchConceptProtoConcept::is_initialized)
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<SearchConceptProto> =
            std::sync::LazyLock::new(SearchConceptProto::default);
        &DEFAULT
    }
}

/// `kReadHistogram`.
const READ_HISTOGRAM: &str = "Discover.SearchConcept.PersistenceReadStatus";
/// `kWriteHistogram`.
const WRITE_HISTOGRAM: &str = "Discover.SearchConcept.PersistenceWriteStatus";

/// `ReadStatus`: these values persist to logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadStatus {
    Ok = 0,
    Missing = 1,
    ReadError = 2,
    ParseError = 3,
}

/// `ReadStatus::kMaxValue`.
const READ_STATUS_MAX_VALUE: i64 = ReadStatus::ParseError as i64;

/// `WriteStatus`: these values persist to logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStatus {
    Ok = 0,
    WriteError = 1,
    SerializationError = 2,
    ReplaceError = 3,
}

/// `WriteStatus::kMaxValue`.
const WRITE_STATUS_MAX_VALUE: i64 = WriteStatus::ReplaceError as i64;

/// `kVersion`: incremented whenever a change is incompatible with on-disk
/// state. A file with another version is deleted when it is read.
const VERSION: i32 = 1;

/// `UmaHistogramEnumeration`: records `value` of `name`.
fn record_read(histograms: &Histograms, status: ReadStatus) {
    debug_assert!(status as i64 <= READ_STATUS_MAX_VALUE);
    histograms.record(READ_HISTOGRAM, status as i64);
}

/// `UmaHistogramEnumeration` for the write histogram.
fn record_write(histograms: &Histograms, status: WriteStatus) {
    debug_assert!(status as i64 <= WRITE_STATUS_MAX_VALUE);
    histograms.record(WRITE_HISTOGRAM, status as i64);
}

/// `ProtoRead`: reads the proto from `file_path`, or returns `None`.
fn proto_read(file_path: &Path, histograms: &Histograms) -> Option<SearchConceptProto> {
    if !file_path.exists() {
        record_read(histograms, ReadStatus::Missing);
        return None;
    }

    let Ok(data) = fs::read(file_path) else {
        record_read(histograms, ReadStatus::ReadError);
        return None;
    };

    let Ok(proto) = SearchConceptProto::decode(&data) else {
        record_read(histograms, ReadStatus::ParseError);
        return None;
    };
    record_read(histograms, ReadStatus::Ok);

    // Discard the proto if the version does not match.
    if !proto.has_version() || proto.version() != VERSION {
        let _ = fs::remove_file(file_path);
        return None;
    }

    Some(proto)
}

/// `ImportantFileWriter::WriteFileAtomically`: writes `content` to a new file
/// in the directory of `path`, then renames it to `path`. The temporary file
/// is created as `mkstemp` creates it, with mode 0600.
fn write_file_atomically(path: &Path, content: &[u8]) -> bool {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let directory = dir_name(path);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = directory.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let written = {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
            .and_then(|mut file| {
                file.write_all(content)?;
                file.sync_all()
            })
            .is_ok()
    };
    if !written {
        let _ = fs::remove_file(&temp);
        return false;
    }
    if fs::rename(&temp, path).is_ok() {
        true
    } else {
        let _ = fs::remove_file(&temp);
        false
    }
}

/// `FilePath::DirName`: the parent directory, or `.` for a bare file name.
fn dir_name(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => PathBuf::from("."),
        Some(parent) => parent.to_path_buf(),
        None => path.to_path_buf(),
    }
}

/// `ProtoWrite`: writes `proto` to `file_path`, through `temp_file_path`.
fn proto_write(
    proto: &SearchConceptProto,
    file_path: &Path,
    temp_file_path: &Path,
    histograms: &Histograms,
) {
    if !proto.is_initialized() {
        record_write(histograms, WriteStatus::SerializationError);
        return;
    }
    let proto_bytes = proto.encode();

    let directory = dir_name(temp_file_path);
    if !directory.is_dir() {
        let _ = fs::create_dir_all(&directory);
    }

    // Write temporary proto to `temp_file_path`.
    if !write_file_atomically(temp_file_path, &proto_bytes) {
        record_write(histograms, WriteStatus::WriteError);
        return;
    }

    // Replace the proto in `file_path` by the temporary proto.
    let replaced = fs::rename(temp_file_path, file_path).is_ok();
    record_write(
        histograms,
        if replaced {
            WriteStatus::Ok
        } else {
            WriteStatus::ReplaceError
        },
    );
}

/// `help_app::SearchConcept`: persistence of the search concepts.
pub struct SearchConcept {
    /// The path to the proto file.
    file_path: PathBuf,
    /// The path to the temporary proto file.
    temp_file_path: PathBuf,
    /// The queue for the file work, which is a sequence in C++.
    task_runner: TaskQueue,
    histograms: Histograms,
    /// Callbacks hold a `Weak` to this, as the C++ `WeakPtr`.
    alive: Rc<()>,
}

impl SearchConcept {
    /// `SearchConcept(const base::FilePath& file_path)`. The C++ chooses its
    /// own thread pool sequence; here `task_runner` runs the file work.
    pub fn new(file_path: PathBuf, task_runner: TaskQueue, histograms: Histograms) -> Self {
        let temp_file_path = dir_name(&file_path).join("tmp.pb");
        Self {
            file_path,
            temp_file_path,
            task_runner,
            histograms,
            alive: Rc::new(()),
        }
    }

    /// `GetSearchConcepts`: reads the concepts, then calls `on_read` on
    /// `reply_queue`. Nothing is called if this object is dropped first.
    pub fn get_search_concepts(
        &self,
        reply_queue: &TaskQueue,
        on_read: impl FnOnce(Vec<SearchConceptMojom>) + 'static,
    ) {
        let file_path = self.file_path.clone();
        let histograms = self.histograms.clone();
        let reply_queue = reply_queue.clone();
        let alive: Weak<()> = Rc::downgrade(&self.alive);
        self.task_runner.post(move || {
            let proto = proto_read(&file_path, &histograms);
            let reply_queue_for_callback = reply_queue.clone();
            reply_queue.post(move || {
                // `OnProtoRead` is bound with the weak pointer.
                if alive.upgrade().is_none() {
                    return;
                }
                let concepts = on_proto_read(proto);
                reply_queue_for_callback.post(move || on_read(concepts));
            });
        });
    }

    /// `UpdateSearchConcepts`: saves `search_concepts`. Does nothing when the
    /// list is empty.
    pub fn update_search_concepts(&self, search_concepts: &[SearchConceptMojom]) {
        if search_concepts.is_empty() {
            return;
        }

        let mut proto = SearchConceptProto {
            version: Some(VERSION),
            ..SearchConceptProto::default()
        };
        for search_concept in search_concepts {
            let tags = search_concept
                .tags
                .iter()
                .map(|tag| utf16_to_utf8(tag))
                .collect();
            proto.concepts.push(SearchConceptProtoConcept {
                id: Some(search_concept.id.clone()),
                title: Some(utf16_to_utf8(&search_concept.title)),
                main_category: Some(utf16_to_utf8(&search_concept.main_category)),
                tags,
                tag_locale: Some(search_concept.tag_locale.clone()),
                url_path_with_parameters: Some(search_concept.url_path_with_parameters.clone()),
                locale: Some(search_concept.locale.clone()),
                unknown_fields: Vec::new(),
            });
        }

        let file_path = self.file_path.clone();
        let temp_file_path = self.temp_file_path.clone();
        let histograms = self.histograms.clone();
        self.task_runner.post(move || {
            proto_write(&proto, &file_path, &temp_file_path, &histograms);
        });
    }
}

/// `base::UTF16ToUTF8`: an unpaired surrogate becomes U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> Vec<u8> {
    String::from_utf16_lossy(text).into_bytes()
}

/// `base::UTF8ToUTF16`: an invalid sequence becomes U+FFFD.
fn utf8_to_utf16(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}

/// `OnProtoRead`: converts the proto into the concepts.
fn on_proto_read(proto: Option<SearchConceptProto>) -> Vec<SearchConceptMojom> {
    let Some(proto) = proto else {
        return Vec::new();
    };
    proto
        .concepts
        .iter()
        .map(|proto_concept| SearchConceptMojom {
            id: proto_concept.id.clone().unwrap_or_default(),
            title: utf8_to_utf16(proto_concept.title.as_deref().unwrap_or_default()),
            main_category: utf8_to_utf16(
                proto_concept.main_category.as_deref().unwrap_or_default(),
            ),
            tags: proto_concept
                .tags
                .iter()
                .map(|tag| utf8_to_utf16(tag))
                .collect(),
            tag_locale: proto_concept.tag_locale.clone().unwrap_or_default(),
            url_path_with_parameters: proto_concept
                .url_path_with_parameters
                .clone()
                .unwrap_or_default(),
            locale: proto_concept.locale.clone().unwrap_or_default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A directory that is removed when it goes out of scope, as
    /// `base::ScopedTempDir`.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "ash-webui-s1-search-concept-{}-{nanos}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            assert!(fs::create_dir_all(&path).is_ok());
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn get_fake_search_concept(id: &str) -> SearchConceptMojom {
        SearchConceptMojom {
            id: id.as_bytes().to_vec(),
            title: format!("title_{id}").encode_utf16().collect(),
            main_category: format!("main_category_{id}").encode_utf16().collect(),
            ..SearchConceptMojom::default()
        }
    }

    /// The `SearchConceptTest` fixture.
    struct Fixture {
        queue: TaskQueue,
        histograms: Histograms,
        temp_dir: TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                histograms: Histograms::default(),
                temp_dir: TempDir::new(),
            }
        }

        fn get_path(&self) -> PathBuf {
            self.temp_dir.0.join("proto")
        }

        fn write_to_disk(&self, proto: &SearchConceptProto) {
            assert!(fs::write(self.get_path(), proto.encode()).is_ok());
        }

        fn search_concept(&self) -> SearchConcept {
            SearchConcept::new(self.get_path(), self.queue.clone(), self.histograms.clone())
        }

        fn wait(&self) {
            self.queue.run_until_idle();
        }
    }

    // A dummy test to ensure that the search concept does not crash on
    // initialization.
    #[test]
    fn initialization() {
        let fixture = Fixture::new();
        let _search_concept = fixture.search_concept();
    }

    // Test that search concepts can be properly save to disk and read from disk.
    #[test]
    fn write_and_read() {
        let fixture = Fixture::new();
        let persistence = fixture.search_concept();

        let search_concepts = vec![get_fake_search_concept("0"), get_fake_search_concept("1")];

        // save to disk.
        assert!(!fixture.get_path().exists());
        persistence.update_search_concepts(&search_concepts);
        fixture.wait();
        assert!(fixture.get_path().exists());

        // read from disk.
        let expected_search_concepts =
            vec![get_fake_search_concept("0"), get_fake_search_concept("1")];
        let calls = Rc::new(Cell::new(0));
        let calls_in_callback = Rc::clone(&calls);
        persistence.get_search_concepts(&fixture.queue, move |search_concepts| {
            calls_in_callback.set(calls_in_callback.get() + 1);
            assert_eq!(search_concepts.len(), expected_search_concepts.len());
            for (got, expected) in search_concepts.iter().zip(&expected_search_concepts) {
                assert_eq!(got.id, expected.id);
            }
        });
        fixture.wait();
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn proto_deleted_on_version_change() {
        let fixture = Fixture::new();
        {
            let proto = SearchConceptProto {
                version: Some(0),
                ..SearchConceptProto::default()
            };
            fixture.write_to_disk(&proto);
        }

        {
            let persistence = fixture.search_concept();
            assert!(fixture.get_path().exists());
            let calls = Rc::new(Cell::new(0));
            let calls_in_callback = Rc::clone(&calls);
            persistence.get_search_concepts(&fixture.queue, move |search_concepts| {
                calls_in_callback.set(calls_in_callback.get() + 1);
                // The returned search concepts should be empty and the persistence should
                // have been wiped.
                assert_eq!(search_concepts.len(), 0);
            });
            fixture.wait();
            assert_eq!(calls.get(), 1);
            assert!(!fixture.get_path().exists());
        }
    }
}
