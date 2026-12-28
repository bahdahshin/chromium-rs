// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `file_conductor_unittest.cc`, run on an in-memory file system.
//!
//! The fake models the Windows behaviour that the tests depend on. A file that
//! is open without `FILE_SHARE_DELETE` cannot be deleted or renamed, so a move
//! of it copies it and leaves the source behind. A directory that holds such a
//! file cannot be renamed. A move to another volume cannot rename a directory
//! (`ERROR_NOT_SAME_DEVICE`), and a file is copied and then deleted. Each test
//! runs three times, for the variants of the C++ fixture: all directories on
//! one volume, the backup on a second volume, and the destination on a second
//! volume.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crate::file_conductor::FileConductor;
use crate::file_system::{FileSystem, FsError, FILE_ATTRIBUTE_READONLY, INVALID_FILE_ATTRIBUTES};

/// `ERROR_DIR_NOT_EMPTY`.
const ERROR_DIR_NOT_EMPTY: u32 = 145;
/// `FILE_ATTRIBUTE_DIRECTORY`.
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// The root of the second volume in the fake. Every other path is on the first.
const SECOND_VOLUME: &str = "/vol2";

#[derive(Clone, Debug)]
enum Node {
    /// `open` is `Some(share_delete)` while a process has the file open.
    File {
        attributes: u32,
        open: Option<bool>,
        content: Vec<u8>,
    },
    Directory,
}

fn on_second_volume(path: &Path) -> bool {
    path.starts_with(SECOND_VOLUME)
}

/// An in-memory file system with the Windows error codes of the conductor.
#[derive(Default)]
struct MemoryFs {
    nodes: RefCell<BTreeMap<PathBuf, Node>>,
    counter: Cell<u32>,
}

impl MemoryFs {
    fn node(&self, path: &Path) -> Option<Node> {
        self.nodes.borrow().get(path).cloned()
    }

    fn insert(&self, path: PathBuf, node: Node) {
        self.nodes.borrow_mut().insert(path, node);
    }

    fn remove(&self, path: &Path) -> Option<Node> {
        self.nodes.borrow_mut().remove(path)
    }

    fn contains(&self, path: &Path) -> bool {
        self.nodes.borrow().contains_key(path)
    }

    fn is_directory(&self, path: &Path) -> bool {
        matches!(self.node(path), Some(Node::Directory))
    }

    fn parent_is_directory(&self, path: &Path) -> bool {
        path.parent()
            .is_some_and(|parent| self.is_directory(parent))
    }

    fn children(&self, dir: &Path) -> Vec<PathBuf> {
        self.nodes
            .borrow()
            .keys()
            .filter(|p| p.parent() == Some(dir))
            .cloned()
            .collect()
    }

    fn subtree(&self, root: &Path) -> Vec<PathBuf> {
        self.nodes
            .borrow()
            .keys()
            .filter(|p| p.starts_with(root))
            .cloned()
            .collect()
    }

    /// Whether a file under `root` is open without `FILE_SHARE_DELETE`.
    fn has_unshared_open_file(&self, root: &Path) -> bool {
        self.nodes.borrow().iter().any(|(p, node)| {
            p.starts_with(root)
                && matches!(
                    node,
                    Node::File {
                        open: Some(false),
                        ..
                    }
                )
        })
    }

    fn is_unshared_open_file(&self, path: &Path) -> bool {
        matches!(
            self.node(path),
            Some(Node::File {
                open: Some(false),
                ..
            })
        )
    }

    // Helpers for the tests, which act on the file system directly.

    fn mkdir(&self, path: impl AsRef<Path>) {
        self.insert(path.as_ref().to_path_buf(), Node::Directory);
    }

    fn write(&self, path: impl AsRef<Path>, content: &[u8]) {
        self.insert(
            path.as_ref().to_path_buf(),
            Node::File {
                attributes: 0,
                open: None,
                content: content.to_vec(),
            },
        );
    }

    fn exists(&self, path: impl AsRef<Path>) -> bool {
        self.contains(path.as_ref())
    }

    fn lock(&self, path: impl AsRef<Path>, share_delete: bool) {
        if let Some(Node::File { open, .. }) = self.nodes.borrow_mut().get_mut(path.as_ref()) {
            *open = Some(share_delete);
        }
    }

    fn set_read_only(&self, path: impl AsRef<Path>) {
        if let Some(Node::File { attributes, .. }) = self.nodes.borrow_mut().get_mut(path.as_ref())
        {
            *attributes |= FILE_ATTRIBUTE_READONLY;
        }
    }

    fn content(&self, path: impl AsRef<Path>) -> Option<Vec<u8>> {
        match self.node(path.as_ref()) {
            Some(Node::File { content, .. }) => Some(content),
            _ => None,
        }
    }

    /// The names of the entries of `dir`, in order.
    fn names(&self, dir: impl AsRef<Path>) -> Vec<String> {
        self.children(dir.as_ref())
            .iter()
            .filter_map(|p| p.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    /// `base::DeletePathRecursively`, for the tests.
    fn remove_tree(&self, path: impl AsRef<Path>) {
        for p in self.subtree(path.as_ref()) {
            self.remove(&p);
        }
    }
}

impl FileSystem for MemoryFs {
    fn create_directory(&self, path: &Path) -> Result<(), FsError> {
        if self.contains(path) {
            return Err(FsError::AlreadyExists);
        }
        if !self.parent_is_directory(path) {
            return Err(FsError::PathNotFound);
        }
        self.insert(path.to_path_buf(), Node::Directory);
        Ok(())
    }

    fn remove_directory(&self, path: &Path) -> Result<(), FsError> {
        match self.node(path) {
            None => Err(FsError::PathNotFound),
            Some(Node::File { .. }) => Err(FsError::Directory),
            Some(Node::Directory) => {
                if !self.children(path).is_empty() {
                    return Err(FsError::Other(ERROR_DIR_NOT_EMPTY));
                }
                self.remove(path);
                Ok(())
            }
        }
    }

    fn move_file_ex(&self, source: &Path, destination: &Path) -> Result<(), FsError> {
        if !self.contains(source) {
            return Err(FsError::FileNotFound);
        }
        if self.contains(destination) {
            return Err(FsError::AlreadyExists);
        }
        if !self.parent_is_directory(destination) {
            return Err(FsError::PathNotFound);
        }
        if self.is_directory(source) {
            if on_second_volume(source) != on_second_volume(destination) {
                return Err(FsError::NotSameDevice);
            }
            if self.has_unshared_open_file(source) {
                return Err(FsError::AccessDenied);
            }
            for old in self.subtree(source) {
                if let Some(node) = self.remove(&old) {
                    let suffix = old.strip_prefix(source).unwrap_or(Path::new(""));
                    self.insert(destination.join(suffix), node);
                }
            }
            return Ok(());
        }
        let unshared = self.is_unshared_open_file(source);
        if !unshared && on_second_volume(source) == on_second_volume(destination) {
            // A rename keeps the open state of the file.
            if let Some(node) = self.remove(source) {
                self.insert(destination.to_path_buf(), node);
            }
            return Ok(());
        }
        // Otherwise the file is copied, and the source is deleted if it can be.
        let Some(Node::File {
            attributes,
            content,
            ..
        }) = self.node(source)
        else {
            return Err(FsError::FileNotFound);
        };
        self.insert(
            destination.to_path_buf(),
            Node::File {
                attributes,
                open: None,
                content,
            },
        );
        if !unshared {
            self.remove(source);
        }
        Ok(())
    }

    fn copy_file(&self, source: &Path, destination: &Path) -> Result<(), FsError> {
        match self.node(source) {
            None => Err(FsError::FileNotFound),
            Some(Node::Directory) => Err(FsError::AccessDenied),
            Some(Node::File { content, .. }) => {
                if self.contains(destination) {
                    return Err(FsError::AlreadyExists);
                }
                if !self.parent_is_directory(destination) {
                    return Err(FsError::PathNotFound);
                }
                self.insert(
                    destination.to_path_buf(),
                    Node::File {
                        attributes: 0,
                        open: None,
                        content,
                    },
                );
                Ok(())
            }
        }
    }

    fn delete_file(&self, path: &Path) -> Result<(), FsError> {
        match self.node(path) {
            None => Err(FsError::FileNotFound),
            Some(Node::Directory) => Err(FsError::AccessDenied),
            Some(Node::File {
                open: Some(false), ..
            }) => Err(FsError::SharingViolation),
            Some(Node::File { attributes, .. }) if attributes & FILE_ATTRIBUTE_READONLY != 0 => {
                Err(FsError::AccessDenied)
            }
            Some(Node::File { .. }) => {
                self.remove(path);
                Ok(())
            }
        }
    }

    fn get_file_attributes(&self, path: &Path) -> u32 {
        match self.node(path) {
            Some(Node::File { attributes, .. }) => attributes,
            Some(Node::Directory) => FILE_ATTRIBUTE_DIRECTORY,
            None => INVALID_FILE_ATTRIBUTES,
        }
    }

    fn set_file_attributes(&self, path: &Path, attributes: u32) -> Result<(), FsError> {
        match self.nodes.borrow_mut().get_mut(path) {
            Some(Node::File {
                attributes: current,
                ..
            }) => {
                *current = attributes;
                Ok(())
            }
            Some(Node::Directory) => Ok(()),
            None => Err(FsError::FileNotFound),
        }
    }

    fn path_exists(&self, path: &Path) -> bool {
        self.contains(path)
    }

    fn create_temporary_dir_in_dir(&self, parent: &Path) -> Option<PathBuf> {
        if !self.is_directory(parent) {
            return None;
        }
        let number = self.counter.get() + 1;
        self.counter.set(number);
        let path = parent.join(format!("tmp{number}"));
        self.insert(path.clone(), Node::Directory);
        Some(path)
    }

    fn delete_path_recursively(&self, path: &Path) -> bool {
        let doomed = self.subtree(path);
        for p in &doomed {
            self.remove(p);
        }
        !doomed.is_empty()
    }

    fn enumerate(&self, dir: &Path) -> Vec<Result<PathBuf, FsError>> {
        match self.node(dir) {
            None => vec![Err(FsError::PathNotFound)],
            Some(Node::File { .. }) => vec![Err(FsError::Directory)],
            Some(Node::Directory) => self.children(dir).into_iter().map(Ok).collect(),
        }
    }

    fn sleep(&self, _duration: Duration) {}
}

/// Lets a conductor own a shared handle, so that the test can look at the
/// state after the conductor is dropped.
impl<T: FileSystem + ?Sized> FileSystem for Rc<T> {
    fn create_directory(&self, path: &Path) -> Result<(), FsError> {
        (**self).create_directory(path)
    }
    fn remove_directory(&self, path: &Path) -> Result<(), FsError> {
        (**self).remove_directory(path)
    }
    fn move_file_ex(&self, source: &Path, destination: &Path) -> Result<(), FsError> {
        (**self).move_file_ex(source, destination)
    }
    fn copy_file(&self, source: &Path, destination: &Path) -> Result<(), FsError> {
        (**self).copy_file(source, destination)
    }
    fn delete_file(&self, path: &Path) -> Result<(), FsError> {
        (**self).delete_file(path)
    }
    fn get_file_attributes(&self, path: &Path) -> u32 {
        (**self).get_file_attributes(path)
    }
    fn set_file_attributes(&self, path: &Path, attributes: u32) -> Result<(), FsError> {
        (**self).set_file_attributes(path, attributes)
    }
    fn path_exists(&self, path: &Path) -> bool {
        (**self).path_exists(path)
    }
    fn create_temporary_dir_in_dir(&self, parent: &Path) -> Option<PathBuf> {
        (**self).create_temporary_dir_in_dir(parent)
    }
    fn delete_path_recursively(&self, path: &Path) -> bool {
        (**self).delete_path_recursively(path)
    }
    fn enumerate(&self, dir: &Path) -> Vec<Result<PathBuf, FsError>> {
        (**self).enumerate(dir)
    }
    fn sleep(&self, duration: Duration) {
        (**self).sleep(duration);
    }
}

/// The variants of `FileConductorTest`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Source, backup and destination on one volume.
    SingleVolume,
    /// The backup is on the second volume.
    CrossVolumeBackup,
    /// The destination is on the second volume.
    CrossVolumeDestination,
}

/// The state of one test: the fixture of the C++ `FileConductorTest`.
struct Env {
    fs: Rc<MemoryFs>,
    source: PathBuf,
    backup: PathBuf,
    destination: PathBuf,
}

impl Env {
    fn new(variant: Variant) -> Self {
        let fs = Rc::new(MemoryFs::default());
        fs.mkdir("/t");
        fs.mkdir(SECOND_VOLUME);
        let source = PathBuf::from("/t/source");
        fs.mkdir(&source);
        let (backup, destination) = match variant {
            Variant::SingleVolume => (PathBuf::from("/t/backup"), PathBuf::from("/t/destination")),
            Variant::CrossVolumeBackup => (
                PathBuf::from("/vol2/backup"),
                PathBuf::from("/t/destination"),
            ),
            Variant::CrossVolumeDestination => (
                PathBuf::from("/t/backup"),
                PathBuf::from("/vol2/destination"),
            ),
        };
        fs.mkdir(&backup);
        fs.mkdir(&destination);
        Self {
            fs,
            source,
            backup,
            destination,
        }
    }

    fn conductor(&self) -> FileConductor<Rc<MemoryFs>> {
        FileConductor::new(Rc::clone(&self.fs), self.backup.clone())
    }

    fn backup_is_empty(&self) -> bool {
        self.fs.names(&self.backup).is_empty()
    }
}

/// Runs `body` once for each variant, on a fresh file system.
fn for_each_variant(mut body: impl FnMut(&Env)) {
    for variant in [
        Variant::SingleVolume,
        Variant::CrossVolumeBackup,
        Variant::CrossVolumeDestination,
    ] {
        body(&Env::new(variant));
    }
}

// Delete succeeds when there is nothing to delete.
#[test]
fn delete_absent() {
    for_each_variant(|env| {
        let not_exist = env.source.join("not_exist");
        assert!(!env.fs.exists(&not_exist));
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&not_exist));
            assert!(!env.fs.exists(&not_exist));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&not_exist));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo, which should also be a no-op.
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&not_exist));
            conductor.undo();
            assert!(!env.fs.exists(&not_exist));
        }
        // After cleanup following Undo.
        assert!(!env.fs.exists(&not_exist));
        assert!(env.backup_is_empty());
    });
}

// Delete succeeds for a single file.
#[test]
fn delete_file_exists() {
    for_each_variant(|env| {
        let exists = env.source.join("exists");
        env.fs.write(&exists, b"data");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&exists));
            assert!(!env.fs.exists(&exists));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&exists));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo, which should recover the file.
        env.fs.write(&exists, b"data");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&exists));
            conductor.undo();
            assert!(env.fs.exists(&exists));
        }
        // After cleanup following Undo.
        assert!(env.fs.exists(&exists));
        assert!(env.backup_is_empty());
    });
}

// Delete succeeds for an empty directory.
#[test]
fn delete_empty_directory() {
    for_each_variant(|env| {
        let empty_dir = env.source.join("empty_dir");
        env.fs.mkdir(&empty_dir);
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&empty_dir));
            assert!(!env.fs.exists(&empty_dir));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&empty_dir));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.mkdir(&empty_dir);
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&empty_dir));
            conductor.undo();
            assert!(env.fs.is_directory(&empty_dir));
        }
        // After cleanup following Undo.
        assert!(env.fs.is_directory(&empty_dir));
        assert!(env.backup_is_empty());
    });
}

// Delete succeeds for a directory with file(s).
#[test]
fn delete_directory_with_files() {
    for_each_variant(|env| {
        let non_empty_dir = env.source.join("non_empty_dir");
        let file1 = non_empty_dir.join("file1");
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            assert!(!env.fs.exists(&non_empty_dir));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&non_empty_dir));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            conductor.undo();
            assert!(env.fs.is_directory(&non_empty_dir));
            assert!(env.fs.exists(&file1));
        }
        // After cleanup following Undo.
        assert!(env.fs.is_directory(&non_empty_dir));
        assert!(env.fs.exists(&file1));
        assert!(env.backup_is_empty());
    });
}

// Delete succeeds for a directory with directories and files.
#[test]
fn delete_directory_with_directories_and_files() {
    for_each_variant(|env| {
        let non_empty_dir = env.source.join("non_empty_dir");
        let file1 = non_empty_dir.join("file1");
        let other_dir = non_empty_dir.join("other_dir");
        let file2 = other_dir.join("file2");
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        env.fs.mkdir(&other_dir);
        env.fs.write(&file2, b"file2");

        // Delete non_empty_dir and undo it.
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            assert!(!env.fs.exists(&non_empty_dir));
            conductor.undo();
        }
        // After cleanup following Undo.
        assert!(env.fs.is_directory(&non_empty_dir));
        assert!(env.fs.exists(&file1));
        assert!(env.fs.is_directory(&other_dir));
        assert!(env.fs.exists(&file2));
        assert!(env.backup_is_empty());

        // Do it again without undo.
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            assert!(!env.fs.exists(&non_empty_dir));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&non_empty_dir));
        assert!(env.backup_is_empty());
    });
}

// Delete succeeds for a directory with an in-use file.
#[test]
fn delete_directory_with_in_use_file() {
    for_each_variant(|env| {
        let non_empty_dir = env.source.join("non_empty_dir");
        let file1 = non_empty_dir.join("file1");
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        // Open with `FILE_SHARE_DELETE`.
        env.fs.lock(&file1, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            assert!(!env.fs.exists(&non_empty_dir));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&non_empty_dir));

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        env.fs.lock(&file1, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&non_empty_dir));
            conductor.undo();
            assert!(env.fs.is_directory(&non_empty_dir));
            assert!(env.fs.exists(&file1));
        }
        // After cleanup following Undo.
        assert!(env.fs.is_directory(&non_empty_dir));
        assert!(env.fs.exists(&file1));
    });
}

// Delete fails for a directory with an immovable file.
#[test]
fn delete_directory_with_immovable_file() {
    for_each_variant(|env| {
        let non_empty_dir = env.source.join("non_empty_dir");
        let file1 = non_empty_dir.join("file1");
        let file2 = non_empty_dir.join("file2");
        let file3 = non_empty_dir.join("file3");
        env.fs.mkdir(&non_empty_dir);
        env.fs.write(&file1, b"file1");
        env.fs.write(&file2, b"file2");
        env.fs.write(&file3, b"file3");
        // Open without `FILE_SHARE_DELETE`.
        env.fs.lock(&file2, false);
        {
            let mut conductor = env.conductor();
            assert!(!conductor.delete_entry(&non_empty_dir));
            assert!(env.fs.names(&non_empty_dir).contains(&"file2".to_string()));
        }
        // After cleanup without Undo.
        assert!(env.fs.names(&non_empty_dir).contains(&"file2".to_string()));

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.write(&file1, b"file1");
        env.fs.write(&file3, b"file3");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.delete_entry(&non_empty_dir));
            conductor.undo();
            assert_eq!(
                env.fs.names(&non_empty_dir),
                vec!["file1", "file2", "file3"]
            );
        }
        // After cleanup following Undo.
        assert_eq!(
            env.fs.names(&non_empty_dir),
            vec!["file1", "file2", "file3"]
        );
        assert!(env.backup_is_empty());
    });
}

// Delete fails when the backup directory cannot be used.
#[test]
fn delete_backup_unusable() {
    for_each_variant(|env| {
        let file = env.source.join("file");
        env.fs.write(&file, b"file");
        let unusable = env.backup.join("noexist");
        {
            // Use a backup path that does not exist.
            let mut conductor = FileConductor::new(Rc::clone(&env.fs), unusable.clone());
            assert!(!conductor.delete_entry(&file));
            assert!(env.fs.exists(&file));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&file));

        // Do it again, but now with Undo.
        {
            let mut conductor = FileConductor::new(Rc::clone(&env.fs), unusable);
            assert!(!conductor.delete_entry(&file));
            conductor.undo();
            assert!(env.fs.exists(&file));
        }
        // After cleanup following Undo.
        assert!(env.fs.exists(&file));
    });
}

// Move fails on an empty source path.
#[test]
fn move_empty_source() {
    for_each_variant(|env| {
        let destination = env.destination.join("destination");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(Path::new(""), &destination, false));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(Path::new(""), &destination, false));
            conductor.undo();
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert!(!env.fs.exists(&destination));
        // Nothing in the backup directory.
        assert!(env.backup_is_empty());
    });
}

// Move fails on an empty destination path.
#[test]
fn move_empty_destination() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        env.fs.write(&source, b"source");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, Path::new(""), false));
            assert!(env.fs.exists(&source));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, Path::new(""), false));
            conductor.undo();
            assert!(env.fs.exists(&source));
        }
        // After cleanup following Undo.
        assert!(env.fs.exists(&source));
        // Nothing in the backup directory.
        assert!(env.backup_is_empty());
    });
}

// Move fails for a non-existent source.
#[test]
fn move_source_does_not_exist() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(!env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert!(!env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        // Nothing in the backup directory.
        assert!(env.backup_is_empty());
    });
}

// Tests that a single file can be moved and undone when there are no conflicts.
#[test]
fn move_single_file() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo.
        env.fs.remove_tree(&destination);
        env.fs.write(&source, b"source");
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a single read-only file can be moved and undone when there are no
// conflicts.
#[test]
fn move_single_read_only_file() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        env.fs.set_read_only(&source);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Move fails if the destination exists.
#[test]
fn move_destination_exists() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        env.fs.write(&destination, b"source");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, &destination, false));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Delete followed by Move works when a file in the destination is in-use.
#[test]
fn delete_and_move_dir_with_in_use_file() {
    for_each_variant(|env| {
        let destination = env.destination.join("destination");
        env.fs.mkdir(&destination);
        let file1 = destination.join("file1");
        env.fs.write(&file1, b"file1");
        env.fs.lock(&file1, true);

        let source = env.source.join("source");
        env.fs.mkdir(&source);
        let source_file = source.join("file1");
        env.fs.write(&source_file, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&destination));
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert_eq!(env.fs.names(&destination), vec!["file1"]);

        // Do it again, but now with Undo, which should recover the directory.
        // The destination now holds the file that was moved from the source.
        env.fs.lock(&file1, true);
        env.fs.mkdir(&source);
        env.fs.write(&source_file, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.delete_entry(&destination));
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert_eq!(env.fs.names(&source), vec!["file1"]);
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
        }
        // After cleanup following Undo.
        assert_eq!(env.fs.names(&source), vec!["file1"]);
        assert_eq!(env.fs.names(&destination), vec!["file1"]);
        assert!(env.backup_is_empty());
    });
}

// Tests that a single file can be moved and undone when it is open and mapped
// into a process.
#[test]
fn move_single_file_source_in_use_mapped() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        env.fs.lock(&source, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert!(env.fs.exists(&destination));

        // Do it again, but now with Undo, which should recover the file.
        env.fs.remove_tree(&destination);
        env.fs.write(&source, b"source");
        env.fs.lock(&source, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a directory can be moved when there are no conflicts.
#[test]
fn move_directory_no_conflict() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let file1 = source.join("file1");
        let destination = env.destination.join("destination");
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert_eq!(env.fs.names(&destination), vec!["file1"]);

        // Do it again, but now with Undo.
        env.fs.remove_tree(&destination);
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert!(env.fs.is_directory(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert!(env.fs.is_directory(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a source directory with an in-use file can be moved.
#[test]
fn move_directory_source_in_use() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let file1 = source.join("file1");
        let destination = env.destination.join("destination");
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        env.fs.lock(&file1, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            assert!(!env.fs.exists(&source));
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert_eq!(env.fs.names(&destination), vec!["file1"]);

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.remove_tree(&destination);
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        env.fs.lock(&file1, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, false));
            conductor.undo();
            assert_eq!(env.fs.names(&source), vec!["file1"]);
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert_eq!(env.fs.names(&source), vec!["file1"]);
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a single file cannot be moved when it cannot be deleted in strict
// mode.
#[test]
fn move_single_file_cant_delete_source() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        // Open without `FILE_SHARE_DELETE`.
        env.fs.lock(&source, false);
        {
            let mut conductor = env.conductor();
            assert!(!conductor.move_entry(&source, &destination, false));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
            conductor.undo();
        }
        // After cleanup following undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
    });
}

// Tests that a single file can be moved when it cannot be deleted in lenient
// mode.
#[test]
fn move_single_file_cant_delete_source_lenient() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        env.fs.lock(&source, false);
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, true));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
            conductor.undo();
        }
        // After cleanup following Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));

        // Do it again without undo.
        {
            let mut conductor = env.conductor();
            assert!(conductor.move_entry(&source, &destination, true));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
    });
}

// Copy fails on an empty source path.
#[test]
fn copy_entry_empty() {
    for_each_variant(|env| {
        let destination = env.destination.join("destination");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(Path::new(""), &destination));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(Path::new(""), &destination));
            conductor.undo();
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Copy fails on an empty destination path.
#[test]
fn copy_entry_empty_destination() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        env.fs.write(&source, b"source");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, Path::new("")));
            assert!(env.fs.exists(&source));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, Path::new("")));
            conductor.undo();
            assert!(env.fs.exists(&source));
        }
        // After cleanup following Undo.
        assert!(env.fs.exists(&source));
        assert!(env.backup_is_empty());
    });
}

// Copy fails for a non-existent source.
#[test]
fn copy_source_does_not_exist() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, &destination));
            assert!(!env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(!env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert!(!env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert!(!env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a single file can be copied and undone when there are no
// conflicts.
#[test]
fn copy_single_file() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
        assert!(env.backup_is_empty());

        // Do it again, but now with Undo.
        env.fs.remove_tree(&destination);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Copy fails if the destination exists.
#[test]
fn copy_destination_exists() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        env.fs.write(&destination, b"source");
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, &destination));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));

        // Do it again, but now with Undo.
        {
            let mut conductor = env.conductor();
            assert!(!conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Copy succeeds if the source in in use.
#[test]
fn copy_in_use() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let destination = env.destination.join("destination");
        env.fs.write(&source, b"source");
        // Open with `FILE_SHARE_DELETE`.
        env.fs.lock(&source, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            assert!(env.fs.exists(&source));
            assert!(env.fs.exists(&destination));
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert!(env.fs.exists(&destination));

        // Do it again, but now with Undo.
        env.fs.remove_tree(&destination);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup with Undo.
        assert!(env.fs.exists(&source));
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}

// Tests that a directory can be copied when there are no conflicts.
#[test]
fn copy_directory_no_conflict() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let file1 = source.join("file1");
        let destination = env.destination.join("destination");
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            assert!(env.fs.exists(&source));
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
            assert_eq!(
                env.fs.content(&file1),
                env.fs.content(destination.join("file1"))
            );
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert_eq!(env.fs.names(&destination), vec!["file1"]);

        // Do it again, but now with Undo.
        env.fs.remove_tree(&destination);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert!(env.fs.exists(&source));
            assert!(!env.fs.exists(&destination));
        }
        assert!(env.backup_is_empty());
    });
}

// Tests that a source directory with an in-use file can be copied.
#[test]
fn copy_directory_source_in_use() {
    for_each_variant(|env| {
        let source = env.source.join("source");
        let file1 = source.join("file1");
        let destination = env.destination.join("destination");
        env.fs.mkdir(&source);
        env.fs.write(&file1, b"file1");
        // Open with `FILE_SHARE_DELETE`.
        env.fs.lock(&file1, true);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            assert_eq!(env.fs.names(&destination), vec!["file1"]);
            assert_eq!(
                env.fs.content(&file1),
                env.fs.content(destination.join("file1"))
            );
        }
        // After cleanup without Undo.
        assert!(env.fs.exists(&source));
        assert_eq!(env.fs.names(&destination), vec!["file1"]);

        // Do it again, but now with Undo, which should recover the directory.
        env.fs.remove_tree(&destination);
        {
            let mut conductor = env.conductor();
            assert!(conductor.copy_entry(&source, &destination));
            conductor.undo();
            assert_eq!(env.fs.names(&source), vec!["file1"]);
            assert!(!env.fs.exists(&destination));
        }
        // After cleanup following Undo.
        assert_eq!(env.fs.names(&source), vec!["file1"]);
        assert!(!env.fs.exists(&destination));
        assert!(env.backup_is_empty());
    });
}
