// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::ToPerfettoScopedFile` and `FromPerfettoScopedFile`: moves a file
//! between Chromium's `base::File` and perfetto's `ScopedFile`.
//!
//! `base::File` is a `std::fs::File`, and `None` when the file is not valid.
//! Perfetto's `ScopedFile` is an `OwnedFd`, and `None` when it is not valid.
//! Both move the descriptor: the move takes it over and does not duplicate it.
//!
//! The Windows branches are not ported. They convert a `HANDLE` to a file
//! descriptor, and duplicate the handle when going back.

use std::fs::File as StdFile;
use std::os::fd::OwnedFd;

/// `base::File`: the open file it holds. `None` if it is not valid.
pub type File = Option<StdFile>;

/// `perfetto::base::ScopedFile`: the open descriptor it holds. `None` if it is
/// not valid.
pub type ScopedFile = Option<OwnedFd>;

/// `tracing::ToPerfettoScopedFile`. The descriptor is taken over, so the
/// returned file closes it, and the original is not valid afterwards.
pub fn to_perfetto_scoped_file(file: File) -> ScopedFile {
    file.map(OwnedFd::from)
}

/// `tracing::FromPerfettoScopedFile`. The descriptor is taken over, as in
/// [`to_perfetto_scoped_file`].
pub fn from_perfetto_scoped_file(file: ScopedFile) -> File {
    file.map(StdFile::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};

    const TRACE_BYTES: &[u8] = b"a\nb\r\nc";

    /// A file name unique to this test run and this test.
    fn trace_path(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "services-tracing-s1-{}-{}-trace",
            std::process::id(),
            test
        ))
    }

    /// Creates the trace file, as the C++ `CreateTraceFile` does, and returns it
    /// as a `base::File`.
    fn create_trace_file(path: &Path) -> File {
        OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(path)
            .ok()
    }

    fn read_trace_file(path: &Path) -> Vec<u8> {
        let mut contents = Vec::new();
        if let Ok(mut file) = StdFile::open(path) {
            let _ = file.read_to_end(&mut contents);
        }
        contents
    }

    #[test]
    fn to_perfetto_scoped_file_writes_bytes_unchanged() {
        let path = trace_path("to_perfetto");
        let Some(fd) = to_perfetto_scoped_file(create_trace_file(&path)) else {
            panic!("the trace file should be valid");
        };
        let mut file = StdFile::from(fd);
        let _ = file.write_all(TRACE_BYTES);
        drop(file);

        assert_eq!(read_trace_file(&path), TRACE_BYTES);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn from_perfetto_scoped_file_outlives_descriptor() {
        let path = trace_path("from_perfetto");
        let file = from_perfetto_scoped_file(to_perfetto_scoped_file(create_trace_file(&path)));
        let Some(mut file) = file else {
            panic!("the file should be valid");
        };
        let _ = file.write_all(TRACE_BYTES);
        drop(file);

        assert_eq!(read_trace_file(&path), TRACE_BYTES);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn invalid_file_gives_invalid_descriptor() {
        assert!(to_perfetto_scoped_file(None).is_none());
    }

    #[test]
    fn invalid_descriptor_gives_invalid_file() {
        assert!(from_perfetto_scoped_file(None).is_none());
    }
}
