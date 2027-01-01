// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/chromebox_for_meetings/artemis/log_file.{h,cc}`.
//!
//! `std::ifstream` is modelled by [`Stream`]: a buffered file with the
//! `eofbit`, `failbit` and `badbit` flags of the C++ stream, and the byte
//! position that `tellg()` reports. `GetFilePath()` returns the bytes of the
//! path, since the C++ path is a POSIX string.
//!
//! The `ScopedBlockingCall` and the `LOG` and `VLOG` calls are left out.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use storage_browser_s1::file_path::FilePath;

/// The state of a `std::ifstream` as far as `LogFile` looks at it.
#[derive(Debug, Default)]
struct Stream {
    /// The open file. `None` for a stream that is not open.
    reader: Option<BufReader<File>>,
    /// The position of the next byte, as `tellg()` reports it.
    pos: u64,
    /// `eofbit`: a read has reached the end of the file.
    eof: bool,
    /// `failbit`: an operation has failed.
    fail: bool,
    /// `badbit`: a read has failed with an I/O error.
    bad: bool,
}

impl Stream {
    /// `good()`.
    fn good(&self) -> bool {
        !(self.eof || self.fail || self.bad)
    }

    /// `tellg()`: -1 if the stream has failed.
    fn tellg(&self) -> i64 {
        if self.fail || self.bad || self.reader.is_none() {
            return -1;
        }
        i64::try_from(self.pos).unwrap_or(-1)
    }

    /// `seekg(offset)`: clears `eofbit` first, and does nothing when the
    /// stream has failed.
    fn seekg(&mut self, offset: i64) {
        self.eof = false;
        if self.fail || self.bad {
            return;
        }
        let Some(reader) = self.reader.as_mut() else {
            self.fail = true;
            return;
        };
        let Ok(target) = u64::try_from(offset) else {
            self.fail = true;
            return;
        };
        match reader.seek(SeekFrom::Start(target)) {
            Ok(position) => self.pos = position,
            Err(_) => self.fail = true,
        }
    }

    /// `std::getline(stream, line)`: the next line without its `\n`, or
    /// `None` when no line could be read.
    fn getline(&mut self) -> Option<Vec<u8>> {
        if !self.good() {
            self.fail = true;
            return None;
        }
        let Some(reader) = self.reader.as_mut() else {
            self.fail = true;
            return None;
        };
        let mut line = Vec::new();
        loop {
            let (consumed, done) = {
                let available = match reader.fill_buf() {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        self.bad = true;
                        return None;
                    }
                };
                if available.is_empty() {
                    // End of file. Without any character, the read has failed.
                    self.eof = true;
                    if line.is_empty() {
                        self.fail = true;
                        return None;
                    }
                    return Some(line);
                }
                match available.iter().position(|&b| b == b'\n') {
                    Some(index) => {
                        line.extend_from_slice(available.get(..index).unwrap_or_default());
                        (index + 1, true)
                    }
                    None => {
                        line.extend_from_slice(available);
                        (available.len(), false)
                    }
                }
            };
            reader.consume(consumed);
            self.pos = self.pos.saturating_add(consumed as u64);
            if done {
                return Some(line);
            }
        }
    }
}

/// `LogFile`: a log file that an artemis `LogSource` reads line by line.
#[derive(Debug)]
pub struct LogFile {
    is_open: bool,
    filepath: FilePath,
    file_stream: Stream,
    /// `last_read_offset_`. Its C++ default is 0.
    last_read_offset: i64,
}

impl LogFile {
    /// Makes a log file for `filepath`. The file is not opened.
    pub fn new(filepath: impl Into<Vec<u8>>) -> Self {
        LogFile {
            is_open: false,
            filepath: FilePath::from_bytes(filepath.into()),
            file_stream: Stream::default(),
            last_read_offset: 0,
        }
    }

    /// `GetFilePath()`: the path, as bytes.
    pub fn get_file_path(&self) -> &[u8] {
        self.filepath.value()
    }

    fn path(&self) -> &Path {
        Path::new(OsStr::from_bytes(self.filepath.value()))
    }

    /// `OpenAtOffset(offset)`: opens the file and seeks to `offset`. Returns
    /// false if the file does not exist, cannot be read, or the stream has a
    /// bad state after the seek.
    pub fn open_at_offset(&mut self, offset: i64) -> bool {
        // access(F_OK) and access(R_OK): a file that cannot be opened for
        // reading fails both checks.
        if std::fs::metadata(self.path()).is_err() {
            return false;
        }
        // access(R_OK): a file that cannot be opened for reading is refused,
        // before the stream is made, as in the C++.
        let Ok(file) = File::open(self.path()) else {
            return false;
        };
        self.file_stream = Stream {
            reader: Some(BufReader::new(file)),
            ..Stream::default()
        };
        self.file_stream.seekg(offset);
        if self.is_in_fail_state() {
            return false;
        }
        self.is_open = true;
        true
    }

    /// `CloseStream()`.
    pub fn close_stream(&mut self) {
        self.file_stream.reader = None;
        self.is_open = false;
    }

    /// `IsInFailState()`: whether the stream has a bad state.
    pub fn is_in_fail_state(&self) -> bool {
        self.file_stream.bad
    }

    /// `IsAtEOF()`: the end of the file was reached, and the stream is not bad.
    pub fn is_at_eof(&self) -> bool {
        self.file_stream.eof && !self.is_in_fail_state()
    }

    /// `IsOpen()`.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// `GetCurrentOffset()`. At the end of the file this is the offset after
    /// the last line that was read, since `tellg()` reports -1 there.
    pub fn get_current_offset(&mut self) -> i64 {
        if self.is_at_eof() {
            return self.last_read_offset;
        }
        self.file_stream.tellg()
    }

    /// `Refresh()`: reopens the file at the current offset, to see the lines
    /// that were added since.
    pub fn refresh(&mut self) -> bool {
        let current = self.get_current_offset();
        self.close_stream();
        self.open_at_offset(current)
    }

    /// `RetrieveNextLogs(line_count, max_byte_limit)`: reads up to
    /// `line_count` lines, and stops once the lines read have reached
    /// `max_byte_limit` bytes. Lines are not UTF-8 checked, so they are bytes.
    /// If the limit is passed in the last line, that line and the lines after
    /// it are dropped until the total is within the limit.
    pub fn retrieve_next_logs(&mut self, line_count: usize, max_byte_limit: usize) -> Vec<Vec<u8>> {
        let mut logs: Vec<Vec<u8>> = Vec::new();
        let mut num_read_lines: usize = 0;
        let mut num_read_bytes: usize = 0;
        while !self.is_at_eof()
            && !self.is_in_fail_state()
            && num_read_lines < line_count
            && num_read_bytes < max_byte_limit
        {
            let Some(line) = self.file_stream.getline() else {
                break;
            };
            num_read_bytes = num_read_bytes.saturating_add(line.len());
            num_read_lines += 1;
            logs.push(line);
            self.last_read_offset = self.file_stream.tellg();
        }

        if self.is_in_fail_state() {
            // Error reading the file. The lines read so far are returned.
        } else if num_read_lines < line_count
            && num_read_bytes > max_byte_limit
            && !self.is_at_eof()
        {
            // Drop logs until we are within the limit.
            while num_read_bytes > max_byte_limit {
                let Some(last) = logs.pop() else {
                    break;
                };
                num_read_bytes = num_read_bytes.saturating_sub(last.len());
            }
        }
        logs
    }
}

impl Drop for LogFile {
    /// `~LogFile()`: closes the stream.
    fn drop(&mut self) {
        self.close_stream();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file under the temp directory, unique to this test, that is removed
    /// when dropped.
    struct TempFile(std::path::PathBuf);

    impl TempFile {
        fn new(name: &str, contents: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "chrome_browser_s12_log_file_{}_{name}",
                std::process::id()
            ));
            std::fs::write(&path, contents).expect("write the test file");
            TempFile(path)
        }

        fn append(&self, contents: &[u8]) {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.0)
                .expect("open the test file");
            file.write_all(contents).expect("append to the test file");
        }

        fn log_file(&self) -> LogFile {
            LogFile::new(self.0.to_string_lossy().as_bytes().to_vec())
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn reads_lines_and_the_last_line_without_newline() {
        let file = TempFile::new("lines", b"a\nbb\nccc");
        let mut log = file.log_file();
        assert!(!log.is_open());
        assert!(log.open_at_offset(0));
        assert!(log.is_open());
        assert_eq!(
            log.retrieve_next_logs(10, 1000),
            vec![b"a".to_vec(), b"bb".to_vec(), b"ccc".to_vec()]
        );
        assert!(log.is_at_eof());
        assert!(!log.is_in_fail_state());
        // The offset after the last line read, at the end of the file.
        assert_eq!(log.get_current_offset(), 8);
    }

    #[test]
    fn byte_cap_drops_the_last_lines_read() {
        let file = TempFile::new("cap", b"a\nbb\nccc\n");
        let mut log = file.log_file();
        assert!(log.open_at_offset(0));
        // "bb" passes the cap of 2 bytes, and is dropped. It is not read again.
        assert_eq!(log.retrieve_next_logs(10, 2), vec![b"a".to_vec()]);
        // "ccc" alone is over the cap, so it is dropped too, and the next call
        // starts after it.
        assert!(log.retrieve_next_logs(10, 2).is_empty());
        assert!(log.retrieve_next_logs(10, 2).is_empty());
    }

    #[test]
    fn line_count_limits_the_read() {
        let file = TempFile::new("count", b"a\nb\nc\n");
        let mut log = file.log_file();
        assert!(log.open_at_offset(0));
        assert_eq!(
            log.retrieve_next_logs(2, 1000),
            vec![b"a".to_vec(), b"b".to_vec()]
        );
        assert_eq!(log.retrieve_next_logs(2, 1000), vec![b"c".to_vec()]);
        assert!(log.retrieve_next_logs(2, 1000).is_empty());
    }

    #[test]
    fn open_at_offset_skips_the_start() {
        let file = TempFile::new("offset", b"a\nbb\nccc\n");
        let mut log = file.log_file();
        assert!(log.open_at_offset(2));
        assert_eq!(
            log.retrieve_next_logs(10, 1000),
            vec![b"bb".to_vec(), b"ccc".to_vec()]
        );
    }

    #[test]
    fn refresh_reads_the_lines_added_since() {
        let file = TempFile::new("refresh", b"a\nbb\n");
        let mut log = file.log_file();
        assert!(log.open_at_offset(0));
        assert_eq!(
            log.retrieve_next_logs(10, 1000),
            vec![b"a".to_vec(), b"bb".to_vec()]
        );
        assert!(log.is_at_eof());
        file.append(b"cc\n");
        assert!(log.refresh());
        assert_eq!(log.retrieve_next_logs(10, 1000), vec![b"cc".to_vec()]);
    }

    #[test]
    fn missing_file_does_not_open() {
        let mut log = LogFile::new(
            std::env::temp_dir()
                .join("chrome_browser_s12_log_file_missing_file")
                .to_string_lossy()
                .as_bytes()
                .to_vec(),
        );
        assert!(!log.open_at_offset(0));
        assert!(!log.is_open());
    }

    #[test]
    fn keeps_bytes_that_are_not_utf8() {
        let file = TempFile::new("bytes", b"\xff\xfe\n");
        let mut log = file.log_file();
        assert!(log.open_at_offset(0));
        assert_eq!(log.retrieve_next_logs(10, 1000), vec![vec![0xff, 0xfe]]);
    }
}
