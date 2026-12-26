// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/persistent_proto.h`: a proto of type `T`
//! that is kept in a file.
//!
//! The C++ template derives from `PersistentProtoInternal` and owns the proto
//! object. Here [`PersistentProtoInternal`] owns it, and this type gives it the
//! typed name. `operator->` and `operator*` are [`PersistentProtoInternal::get`]
//! and [`PersistentProtoInternal::get_mut`], which return `None` until the read
//! has completed.

use std::ops::Deref;
use std::path::PathBuf;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;

use super::persistent_proto_internal::{PersistentProtoInternal, ReadCallback, WriteCallback};

/// Wraps a proto of type `T` and persists it to `path`. See the module
/// documentation.
pub struct PersistentProto<T: Message> {
    internal: PersistentProtoInternal<T>,
}

impl<T: Message> PersistentProto<T> {
    /// Creates the proto, and starts reading `path` on `queue`. `on_read` runs
    /// once the read is done, and `on_write` after each write.
    pub fn new(
        path: PathBuf,
        write_delay: TimeDelta,
        on_read: ReadCallback,
        on_write: WriteCallback,
        queue: TaskQueue,
    ) -> Self {
        Self {
            internal: PersistentProtoInternal::new(path, write_delay, on_read, on_write, queue),
        }
    }
}

impl<T: Message> Deref for PersistentProto<T> {
    type Target = PersistentProtoInternal<T>;

    fn deref(&self) -> &PersistentProtoInternal<T> {
        &self.internal
    }
}

impl<T: Message> Drop for PersistentProto<T> {
    /// `~PersistentProto()`: `DeallocProto()`.
    fn drop(&mut self) {
        self.internal.dealloc_proto();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_proto::components::metrics::structured::lib::proto::key::KeyProto;
    use chromium_proto::wire::Message;

    use super::PersistentProto;
    use crate::structured::arena_persistent_proto::ArenaPersistentProto;
    use crate::structured::persistent_proto_internal::{
        ReadCallback, ReadStatus, WriteCallback, WriteStatus,
    };

    /// A directory for one test, removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "persistent_proto_test_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create the test directory");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Populate `proto` with some test data.
    fn populate_test_proto(proto: &mut KeyProto) {
        proto.key = Some("abcdefghijkl".to_string());
        proto.last_rotation = Some(12345);
        proto.rotation_period = Some(54321);
    }

    /// Make a proto with test data.
    fn make_test_proto() -> KeyProto {
        let mut proto = KeyProto::default();
        populate_test_proto(&mut proto);
        proto
    }

    /// Returns whether `actual` and `expected` are equal.
    fn proto_equals(actual: &KeyProto, expected: &KeyProto) -> bool {
        actual.key() == expected.key()
            && actual.last_rotation() == expected.last_rotation()
            && actual.rotation_period() == expected.rotation_period()
    }

    fn write_delay() -> TimeDelta {
        TimeDelta::from_secs(0)
    }

    /// What the callbacks record.
    #[derive(Default)]
    struct Counts {
        read_status: Option<ReadStatus>,
        read_count: i32,
        write_count: i32,
    }

    /// One test: its directory, its queue and what its callbacks record.
    struct TestCase {
        dir: TempDir,
        queue: TaskQueue,
        counts: Rc<RefCell<Counts>>,
    }

    impl TestCase {
        fn new() -> Self {
            Self {
                dir: TempDir::new(),
                queue: TaskQueue::default(),
                counts: Rc::new(RefCell::new(Counts::default())),
            }
        }

        fn path(&self) -> PathBuf {
            self.dir.0.join("proto")
        }

        fn read_callback(&self) -> ReadCallback {
            let counts = self.counts.clone();
            Box::new(move |status| {
                let mut counts = counts.borrow_mut();
                counts.read_status = Some(status);
                counts.read_count += 1;
            })
        }

        fn write_callback(&self) -> WriteCallback {
            let counts = self.counts.clone();
            Rc::new(move |status| {
                assert_eq!(status, WriteStatus::Ok);
                counts.borrow_mut().write_count += 1;
            })
        }

        /// Reads the file at `path()` and parses it as a `KeyProto`.
        fn read_from_disk(&self) -> KeyProto {
            read_key_proto(&self.path())
        }

        fn write_to_disk(&self, proto: &KeyProto) {
            write_key_proto(&self.path(), proto);
        }

        fn wait(&self) {
            self.queue.run_until_idle();
        }

        fn read_status(&self) -> Option<ReadStatus> {
            self.counts.borrow().read_status
        }

        fn read_count(&self) -> i32 {
            self.counts.borrow().read_count
        }

        fn write_count(&self) -> i32 {
            self.counts.borrow().write_count
        }

        fn reset_write_count(&self) {
            self.counts.borrow_mut().write_count = 0;
        }
    }

    fn read_key_proto(path: &Path) -> KeyProto {
        let bytes = std::fs::read(path).expect("read the proto file");
        KeyProto::decode(&bytes).expect("parse the proto file")
    }

    fn write_key_proto(path: &Path, proto: &KeyProto) {
        std::fs::write(path, proto.encode()).expect("write the proto file");
    }

    macro_rules! persistent_proto_tests {
        ($module:ident, $ty:ident) => {
            mod $module {
                use super::*;

                fn build(test: &TestCase) -> $ty<KeyProto> {
                    $ty::new(
                        test.path(),
                        write_delay(),
                        test.read_callback(),
                        test.write_callback(),
                        test.queue.clone(),
                    )
                }

                /// The proto is null until a read is complete, and is not after.
                #[test]
                fn initialization() {
                    let test = TestCase::new();
                    let pproto = build(&test);

                    assert!(pproto.get().is_none());
                    test.wait();
                    assert!(pproto.get().is_some());
                }

                /// Bool conversion and has_value.
                #[test]
                fn bool_tests() {
                    let test = TestCase::new();
                    let pproto = build(&test);
                    assert!(pproto.get().is_none());
                    assert!(!pproto.has_value());
                    test.wait();
                    assert!(pproto.get().is_some());
                    assert!(pproto.has_value());
                }

                /// The getters. They are only checked not to fail.
                #[test]
                fn getters() {
                    let test = TestCase::new();
                    let pproto = build(&test);
                    test.wait();
                    assert_eq!(pproto.get().expect("the proto is read").last_rotation(), 0);
                    let _val: KeyProto = (*pproto.get().expect("the proto is read")).clone();
                }

                /// The proto is saved to disk, and a missing file is not
                /// written eagerly.
                #[test]
                fn read() {
                    let test = TestCase::new();
                    let pproto = build(&test);

                    assert!(pproto.get().is_none());

                    test.wait();
                    assert_eq!(test.read_status(), Some(ReadStatus::Missing));
                    assert_eq!(test.read_count(), 1);
                    assert_eq!(test.write_count(), 0);
                    assert!(!test.path().exists());

                    populate_test_proto(&mut pproto.get_mut().expect("the proto is read"));
                    pproto.start_write_for_testing();
                    test.wait();
                    assert_eq!(test.write_count(), 1);

                    let written = test.read_from_disk();
                    let expected = pproto.get().expect("the proto is read");
                    assert!(proto_equals(&written, &expected));
                }

                /// A file that does not parse is read as an error, and is
                /// written again.
                #[test]
                fn read_invalid_proto() {
                    let test = TestCase::new();
                    std::fs::write(test.path(), "this isn't a valid proto")
                        .expect("write the invalid file");

                    let pproto = build(&test);

                    test.wait();
                    assert_eq!(test.read_status(), Some(ReadStatus::ParseError));
                    assert_eq!(test.read_count(), 1);
                    assert_eq!(test.write_count(), 1);
                    drop(pproto);
                }

                /// An on-disk proto is loaded into memory.
                #[test]
                fn write() {
                    let test = TestCase::new();
                    let test_proto = make_test_proto();
                    test.write_to_disk(&test_proto);

                    let pproto = build(&test);

                    assert!(pproto.get().is_none());

                    test.wait();
                    assert_eq!(test.read_status(), Some(ReadStatus::Ok));
                    assert_eq!(test.read_count(), 1);
                    assert_eq!(test.write_count(), 0);
                    let loaded = pproto.get().expect("the proto is read");
                    assert!(proto_equals(&loaded, &test_proto));
                }

                /// Several saves all happen correctly.
                #[test]
                fn multiple_writes() {
                    let test = TestCase::new();
                    let pproto = build(&test);

                    assert!(pproto.get().is_none());

                    test.wait();
                    assert_eq!(test.write_count(), 0);

                    for i in 1..=10i32 {
                        pproto.get_mut().expect("the proto is read").last_rotation =
                            Some(i64::from(i * i));
                        pproto.start_write_for_testing();
                        test.wait();
                        assert_eq!(test.write_count(), i);

                        let written = test.read_from_disk();
                        assert_eq!(written.last_rotation(), i64::from(i * i));
                    }
                }

                /// Many calls to queue_write are batched into one write.
                #[test]
                fn queue_writes() {
                    let test = TestCase::new();
                    let pproto = build(&test);

                    test.wait();
                    assert_eq!(test.write_count(), 0);

                    // Three successive start_write calls result in three writes.
                    test.reset_write_count();
                    for _ in 0..3 {
                        pproto.start_write_for_testing();
                    }
                    test.wait();
                    assert_eq!(test.write_count(), 3);

                    // Three successive queue_write calls result in one write.
                    test.reset_write_count();
                    for _ in 0..3 {
                        pproto.queue_write();
                    }
                    test.wait();
                    assert_eq!(test.write_count(), 1);
                }

                #[test]
                fn clear_contents() {
                    let test = TestCase::new();
                    let test_proto = make_test_proto();
                    test.write_to_disk(&test_proto);

                    {
                        let pproto = build(&test);

                        assert!(pproto.get().is_none());

                        test.wait();
                        assert_eq!(test.read_status(), Some(ReadStatus::Ok));
                        assert_eq!(test.read_count(), 1);
                        assert_eq!(test.write_count(), 0);

                        *pproto.get_mut().expect("the proto is read") = KeyProto::default();
                        pproto.queue_write();
                    }

                    test.wait();

                    let empty_proto = KeyProto::default().encode();
                    let size = std::fs::metadata(test.path())
                        .expect("the file exists")
                        .len();
                    assert_eq!(size, empty_proto.len() as u64);
                }

                #[test]
                fn update_path() {
                    let test = TestCase::new();
                    let new_path = test.dir.0.join("new_proto");
                    const NEW_LAST_ROTATION: i64 = 10;

                    let test_proto = make_test_proto();
                    test.write_to_disk(&test_proto);

                    let mut test_proto2 = make_test_proto();
                    test_proto2.last_rotation = Some(NEW_LAST_ROTATION);
                    write_key_proto(&new_path, &test_proto2);

                    let pproto = build(&test);

                    assert!(pproto.get().is_none());

                    test.wait();
                    assert_eq!(test.read_status(), Some(ReadStatus::Ok));
                    assert_eq!(test.read_count(), 1);
                    assert_eq!(test.write_count(), 0);

                    let ptr = {
                        let proto = pproto.get().expect("the proto is read");
                        &*proto as *const KeyProto
                    };

                    pproto.update_path(new_path.clone(), test.read_callback(), true);
                    test.wait();

                    assert_eq!(test.read_status(), Some(ReadStatus::Ok));
                    assert_eq!(test.read_count(), 2);
                    assert_eq!(test.write_count(), 1);

                    // The underlying proto does not change.
                    let now = {
                        let proto = pproto.get().expect("the proto is read");
                        &*proto as *const KeyProto
                    };
                    assert_eq!(ptr, now);

                    // Check the content of the updated proto.
                    let content = pproto.get().expect("the proto is read");
                    assert_eq!(content.key(), test_proto.key());
                    assert_eq!(content.rotation_period(), test_proto.rotation_period());
                    assert_eq!(content.last_rotation(), NEW_LAST_ROTATION);
                    drop(content);

                    // Check the state of the files.
                    assert!(!test.path().exists());
                    assert!(new_path.exists());
                }

                #[test]
                fn update_path_skips_write_when_empty() {
                    let test = TestCase::new();
                    let new_path = test.dir.0.join("new_proto");

                    // Start with a missing file, so the in-memory proto is empty.
                    let pproto = build(&test);
                    test.wait();
                    assert_eq!(test.read_status(), Some(ReadStatus::Missing));
                    assert_eq!(test.write_count(), 0);

                    // Moving an empty proto to a missing path does not write a
                    // 0-byte file.
                    pproto.update_path(new_path.clone(), test.read_callback(), true);
                    test.wait();

                    assert_eq!(test.read_status(), Some(ReadStatus::Missing));
                    assert_eq!(test.read_count(), 2);
                    assert_eq!(test.write_count(), 0);
                    assert!(!new_path.exists());
                }
            }
        };
    }

    persistent_proto_tests!(persistent_proto, PersistentProto);
    persistent_proto_tests!(arena_persistent_proto, ArenaPersistentProto);
}
