// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;

use chromium_base::task::TaskQueue;

/// `chrome/test/data/devtools/indexer/hello_world.c`, which is in the source tree.
const HELLO_WORLD_C: &[u8] = b"// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <stdio.h>

int main(int argc, char* argv[]) {
  printf(\"Hello, World!\\n\");
  return 0;
}
";

fn modified() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(1000)
}

/// A file system in memory: the files, and the folders above them.
struct MemoryFs {
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl MemoryFs {
    fn new(files: &[(&str, &[u8])]) -> Arc<Self> {
        Arc::new(Self {
            files: files
                .iter()
                .map(|(path, data)| (PathBuf::from(path), data.to_vec()))
                .collect(),
        })
    }
}

struct ListEnumerator {
    items: std::vec::IntoIter<(PathBuf, DirEntryInfo)>,
    current: Option<DirEntryInfo>,
}

impl FileEnumerator for ListEnumerator {
    fn next_path(&mut self) -> Option<PathBuf> {
        let (path, info) = self.items.next()?;
        self.current = Some(info);
        Some(path)
    }

    fn info(&self) -> DirEntryInfo {
        self.current.unwrap_or_default()
    }
}

struct MemoryFile(Vec<u8>);

impl ReadableFile for MemoryFile {
    fn read(&mut self, offset: i64, buffer: &mut [u8]) -> Option<usize> {
        let start = usize::try_from(offset).ok()?;
        let rest = self.0.get(start..)?;
        let size = rest.len().min(buffer.len());
        buffer.get_mut(..size)?.copy_from_slice(rest.get(..size)?);
        Some(size)
    }
}

impl IndexFileSystem for MemoryFs {
    fn enumerate(&self, folder: &Path) -> Box<dyn FileEnumerator> {
        let mut children: BTreeMap<PathBuf, DirEntryInfo> = BTreeMap::new();
        for path in self.files.keys() {
            if path.parent() == Some(folder) {
                children.insert(
                    path.clone(),
                    DirEntryInfo {
                        is_directory: false,
                        last_modified: modified(),
                    },
                );
            }
            for ancestor in path.ancestors().skip(1) {
                if ancestor.parent() == Some(folder) {
                    children
                        .entry(ancestor.to_path_buf())
                        .or_insert(DirEntryInfo {
                            is_directory: true,
                            last_modified: modified(),
                        });
                }
            }
        }
        Box::new(ListEnumerator {
            items: children.into_iter().collect::<Vec<_>>().into_iter(),
            current: None,
        })
    }

    fn open_for_read(&self, path: &Path) -> Option<Box<dyn ReadableFile>> {
        let data = self.files.get(path)?.clone();
        Some(Box::new(MemoryFile(data)))
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_secs(1))
    }
}

/// Runs the UI queue until `slot` is filled, or gives up after about ten seconds.
fn wait_for<T>(ui: &TaskQueue, slot: &Mutex<Option<T>>) -> Option<T> {
    for _ in 0..200 {
        let value = slot.lock().unwrap().take();
        if value.is_some() {
            return value;
        }
        ui.run_until_remote_task(Duration::from_millis(50));
    }
    None
}

fn index_and_wait(
    ui: &TaskQueue,
    indexer: &DevToolsFileSystemIndexer,
    root: &str,
    excluded: &[String],
) {
    let done = Arc::new(Mutex::new(None::<()>));
    let done_for_callback = Arc::clone(&done);
    let _job = indexer.index_path(
        root,
        excluded,
        Box::new(|_| {}),
        Arc::new(|_| {}),
        Box::new(move || {
            *done_for_callback.lock().unwrap() = Some(());
        }),
    );
    assert!(wait_for(ui, &done).is_some(), "indexing did not finish");
}

fn search(
    ui: &TaskQueue,
    indexer: &DevToolsFileSystemIndexer,
    root: &str,
    query: &str,
) -> Vec<Vec<u8>> {
    let result = Arc::new(Mutex::new(None::<Vec<Vec<u8>>>));
    let result_for_callback = Arc::clone(&result);
    indexer.search_in_path(
        root,
        query,
        Box::new(move |found| {
            *result_for_callback.lock().unwrap() = Some(found);
        }),
    );
    wait_for(ui, &result).expect("the search did not finish")
}

fn bytes(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// The part of `BasicUsage` that the source tree allows: the test data has
/// `hello_world.c` only, so the searches are checked on that file. The C++ test
/// also indexes `hello_world.html` and `hello_world.js`, which are not here.
#[test]
fn basic_usage_on_the_test_data_that_is_here() {
    let ui = TaskQueue::default();
    let fs = MemoryFs::new(&[("/devtools/indexer/hello_world.c", HELLO_WORLD_C)]);
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), fs);
    index_and_wait(&ui, &indexer, "/devtools/indexer", &[]);

    let hello = search(&ui, &indexer, "/devtools/indexer", "Hello");
    assert_eq!(vec![bytes("/devtools/indexer/hello_world.c")], hello);
    let function = search(&ui, &indexer, "/devtools/indexer", "FUNCTION");
    assert!(function.is_empty());
}

/// The C++ checks only folders against the excluded ones, with `IsParent`, which
/// is strict. So a subfolder of an excluded folder is skipped, but the files of
/// the excluded folder itself are indexed.
#[test]
fn subfolders_of_excluded_folders_are_skipped() {
    let ui = TaskQueue::default();
    let fs = MemoryFs::new(&[
        ("/root/a/x.txt", b"alpha"),
        ("/root/skip/y.txt", b"beta"),
        ("/root/skip/deep/z.txt", b"delta"),
        ("/root/top.txt", b"gamma"),
    ]);
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), fs);
    index_and_wait(&ui, &indexer, "/root", &["/root/skip".to_owned()]);

    let all = search(&ui, &indexer, "/root", "");
    assert_eq!(
        vec![
            bytes("/root/a/x.txt"),
            bytes("/root/skip/y.txt"),
            bytes("/root/top.txt"),
        ],
        all
    );
}

#[test]
fn search_is_limited_to_the_folder_given() {
    let ui = TaskQueue::default();
    let fs = MemoryFs::new(&[
        ("/root/a/x.txt", b"hello there"),
        ("/other/z.txt", b"hello there"),
    ]);
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), fs);
    index_and_wait(&ui, &indexer, "/root", &[]);
    index_and_wait(&ui, &indexer, "/other", &[]);

    assert_eq!(
        vec![bytes("/root/a/x.txt")],
        search(&ui, &indexer, "/root", "hello")
    );
    assert_eq!(
        vec![bytes("/other/z.txt")],
        search(&ui, &indexer, "/other", "hello")
    );
}

#[test]
fn binary_file_is_indexed_without_trigrams() {
    let ui = TaskQueue::default();
    let fs = MemoryFs::new(&[("/root/bin.dat", b"abc\x01d"), ("/root/text.txt", b"abcd")]);
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), fs);
    index_and_wait(&ui, &indexer, "/root", &[]);

    assert_eq!(
        vec![bytes("/root/text.txt")],
        search(&ui, &indexer, "/root", "abc")
    );
    assert_eq!(
        vec![bytes("/root/bin.dat"), bytes("/root/text.txt")],
        search(&ui, &indexer, "/root", "")
    );
}

#[test]
fn trigram_crosses_the_block_boundary() {
    // The first read is 10240 bytes. The next read starts two bytes before its
    // end, so the trigram "abc" is only seen in the second read.
    let mut data = vec![b'x'; 10_238];
    data.extend_from_slice(b"abcyyy");
    let ui = TaskQueue::default();
    let fs = MemoryFs::new(&[("/root/long.txt", &data)]);
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), fs);
    index_and_wait(&ui, &indexer, "/root", &[]);

    assert_eq!(
        vec![bytes("/root/long.txt")],
        search(&ui, &indexer, "/root", "abc")
    );
}

#[test]
fn trigram_characters_follow_the_cpp_rules() {
    // Upper case letters are folded onto lower case ones.
    assert_eq!(trigram_char_for_char(b'a'), trigram_char_for_char(b'A'));
    assert_eq!(39, trigram_char_for_char(b'a'));
    // A tab is a space.
    assert_eq!(trigram_char_for_char(b' '), trigram_char_for_char(b'\t'));
    assert_eq!(0, trigram_char_for_char(b' '));
    assert_eq!(68, trigram_char_for_char(b'~'));
    // Control characters are binary, except the ones that are undefined.
    assert_eq!(BINARY_TRIGRAM_CHAR, trigram_char_for_char(0x01));
    assert_eq!(BINARY_TRIGRAM_CHAR, trigram_char_for_char(0x7f));
    assert_eq!(UNDEFINED_TRIGRAM_CHAR, trigram_char_for_char(b'\n'));
    assert_eq!(UNDEFINED_TRIGRAM_CHAR, trigram_char_for_char(0x80));
}

#[test]
fn trigram_value_is_a_number_of_three_characters() {
    // 69 * 69 * 39 + 69 * 40 + 41
    assert_eq!(188_480, trigram_at_index(&[39, 40, 41], 0));
    assert_eq!(UNDEFINED_TRIGRAM, trigram_at_index(&[39, -1, 41], 0));
    assert_eq!(UNDEFINED_TRIGRAM, trigram_at_index(&[39, 40], 0));
    assert_eq!(TRIGRAM_COUNT, TRIGRAM_CHARACTER_COUNT.pow(3));
}

#[test]
fn set_intersection_of_sorted_lists() {
    let set: BTreeSet<FileId> = [1, 3, 5, 7].into_iter().collect();
    let result = set_intersection(&set, &[3, 4, 7, 9]);
    assert_eq!(vec![3, 7], result.into_iter().collect::<Vec<_>>());
}

#[test]
fn file_ids_wrap_around_as_in_cpp() {
    let mut index = TrigramIndex::new();
    index.last_file_id = FileId::MAX;
    assert_eq!(0, index.get_file_id(Path::new("/a")));
    assert_eq!(1, index.get_file_id(Path::new("/b")));
    assert_eq!(0, index.get_file_id(Path::new("/a")));
}

#[test]
fn the_real_file_system_is_indexed() {
    let ui = TaskQueue::default();
    let indexer = DevToolsFileSystemIndexer::new(ui.remote_poster(), Arc::new(RealFileSystem));
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    index_and_wait(&ui, &indexer, root, &[]);

    let found = search(&ui, &indexer, root, "Copyright");
    assert!(found.iter().any(|path| path.ends_with(b"/src/lib.rs")));
}
