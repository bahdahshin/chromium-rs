// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/upload_list/text_log_upload_list.h` and `.cc`.
//!
//! The C++ class is an `UploadList` whose three virtual methods read and write
//! the log file. Here those methods are the [`UploadListSource`] of
//! `components-language-detection-s1`, and [`TextLogUploadList`] is the
//! [`UploadList`] that runs them on a background thread. The C++ loads and
//! clears the file on the thread pool, and replies on the sequence of the list.
//! Here the replies are posted to the queue that is given to
//! [`TextLogUploadList::new`].
//!
//! The file is read as bytes. A line that is not UTF-8 is not valid JSON, so it
//! is read as CSV, as in the C++. A CSV line whose upload ID or local ID is not
//! UTF-8 is skipped, since [`UploadInfo`] stores text.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chromium_base::strings::string_to_int;
use chromium_base::task::RemotePoster;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, Value};
use components_language_detection_s1::upload_list::{
    State, UploadInfo, UploadList, UploadListSource,
};

/// `kWhitespaceASCII`: the bytes that separate lines and trim fields.
const WHITESPACE_ASCII: [u8; 6] = [b'\t', 0x0B, 0x0C, b' ', b'\n', b'\r'];

const UPLOAD_TIME_INDEX: usize = 0;
const CAPTURE_TIME_INDEX: usize = 3;

const JSON_LOG_KEY_UPLOAD_ID: &str = "upload_id";
const JSON_LOG_KEY_UPLOAD_TIME: &str = "upload_time";
const JSON_LOG_KEY_LOCAL_ID: &str = "local_id";
const JSON_LOG_KEY_CAPTURE_TIME: &str = "capture_time";
const JSON_LOG_KEY_STATE: &str = "state";
const JSON_LOG_KEY_SOURCE: &str = "source";
const JSON_LOG_KEY_PATH_HASH: &str = "path_hash";

/// `base::StringToDouble`. The whole text must be a decimal number: no leading
/// whitespace, no trailing text, no `inf` or `nan`, and no value that overflows.
pub fn string_to_double(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let digit_at = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_start = i;
    while digit_at(i) {
        i += 1;
    }
    let mut digits = i - int_start;
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        let fraction_start = i;
        while digit_at(i) {
            i += 1;
        }
        digits += i - fraction_start;
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let exponent_start = i;
        while digit_at(i) {
            i += 1;
        }
        if i == exponent_start {
            return None;
        }
    }
    if i != bytes.len() {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

/// `Time::FromSecondsSinceUnixEpoch`: zero and NaN give the null time.
fn from_seconds_since_unix_epoch(seconds: f64) -> Time {
    if seconds == 0.0 || seconds.is_nan() {
        Time::default()
    } else {
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
    }
}

/// `Time::InSecondsFSinceUnixEpoch`: the null time gives zero.
#[cfg(test)]
fn in_seconds_since_unix_epoch(time: Time) -> f64 {
    if time.is_null() {
        0.0
    } else {
        (time - Time::UNIX_EPOCH).in_secs_f64()
    }
}

fn state_from_int(state: i32) -> Option<State> {
    match state {
        0 => Some(State::NotUploaded),
        1 => Some(State::Pending),
        2 => Some(State::PendingUserRequested),
        3 => Some(State::Uploaded),
        _ => None,
    }
}

/// `base::SplitString(line, ",", TRIM_WHITESPACE, SPLIT_WANT_ALL)`.
fn split_into_components(line: &[u8]) -> Vec<&[u8]> {
    line.split(|&b| b == b',').map(trim_bytes).collect()
}

fn trim_bytes(field: &[u8]) -> &[u8] {
    let is_space = |b: &u8| WHITESPACE_ASCII.contains(b);
    let start = field
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(field.len());
    let end = field
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    field.get(start..end).unwrap_or_default()
}

/// A field that holds a number. Text that is not UTF-8 is not a number.
fn parse_double(field: &[u8]) -> Option<f64> {
    std::str::from_utf8(field).ok().and_then(string_to_double)
}

/// A field that holds text, which must be UTF-8 to be stored.
fn text_field(field: Option<&[u8]>) -> Option<&str> {
    std::str::from_utf8(field?).ok()
}

/// `CheckCsvUploadListOutOfRange`: true if neither the upload time nor the
/// capture time of the line is within `begin` to `end`.
fn check_csv_upload_list_out_of_range(line: &[u8], begin: Time, end: Time) -> bool {
    let components = split_into_components(line);
    let in_range = |index: usize| {
        components
            .get(index)
            .filter(|field| !field.is_empty())
            .and_then(|field| parse_double(field))
            .is_some_and(|seconds| {
                let time = from_seconds_since_unix_epoch(seconds);
                begin <= time && time <= end
            })
    };
    !(in_range(UPLOAD_TIME_INDEX) || in_range(CAPTURE_TIME_INDEX))
}

/// `CheckFieldOutOfRange`: true if the time string is not a number within
/// `begin` to `end`, or if it is missing.
fn check_field_out_of_range(time_string: Option<&str>, begin: Time, end: Time) -> bool {
    let in_range = time_string
        .and_then(string_to_double)
        .is_some_and(|seconds| {
            let time = from_seconds_since_unix_epoch(seconds);
            begin <= time && time <= end
        });
    !in_range
}

/// `CheckJsonUploadListOutOfRange`.
fn check_json_upload_list_out_of_range(dict: &Dict, begin: Time, end: Time) -> bool {
    let upload_time = dict.get(JSON_LOG_KEY_UPLOAD_TIME).and_then(Value::as_str);
    let capture_time = dict.get(JSON_LOG_KEY_CAPTURE_TIME).and_then(Value::as_str);
    check_field_out_of_range(upload_time, begin, end)
        && check_field_out_of_range(capture_time, begin, end)
}

/// `TextLogUploadList::SplitIntoLines`: the lines of the file, split at any
/// ASCII whitespace, without the empty ones.
pub fn split_into_lines(file_contents: &[u8]) -> Vec<&[u8]> {
    file_contents
        .split(|b| WHITESPACE_ASCII.contains(b))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Parses a line with the JSON reader of `JSON_PARSE_CHROMIUM_EXTENSIONS`.
fn read_json_line(line: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(line).ok()?;
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
}

/// `TextLogUploadList::TryParseCsvLogEntry`.
pub fn try_parse_csv_log_entry(log_line: &[u8]) -> Option<UploadInfo> {
    let components = split_into_components(log_line);
    // Skip any blank (or corrupted) lines.
    if components.len() < 2 || components.len() > 5 {
        return None;
    }
    let mut upload_time = Time::default();
    let upload_time_field = components
        .get(UPLOAD_TIME_INDEX)
        .copied()
        .unwrap_or_default();
    if !upload_time_field.is_empty() {
        let seconds = parse_double(upload_time_field)?;
        upload_time = from_seconds_since_unix_epoch(seconds);
    }
    let upload_id = text_field(components.get(1).copied())?;
    let mut info = UploadInfo::uploaded(upload_id, upload_time);
    // Add local ID if present.
    if components.len() > 2 {
        info.local_id = text_field(components.get(2).copied())?.to_owned();
    }
    // Add capture time if present.
    if let Some(field) = components
        .get(CAPTURE_TIME_INDEX)
        .filter(|field| !field.is_empty())
    {
        if let Some(seconds) = parse_double(field) {
            info.capture_time = from_seconds_since_unix_epoch(seconds);
        }
    }
    // A state that does not parse is ignored, and the entry is kept.
    if let Some(field) = components.get(4).filter(|field| !field.is_empty()) {
        if let Some(state) = std::str::from_utf8(field)
            .ok()
            .and_then(string_to_int::<i32>)
            .and_then(state_from_int)
        {
            info.state = state;
        }
    }
    Some(info)
}

/// `TextLogUploadList::TryParseJsonLogEntry`.
pub fn try_parse_json_log_entry(dict: &Dict) -> Option<UploadInfo> {
    // Parse upload_id.
    let upload_id_value = dict.get(JSON_LOG_KEY_UPLOAD_ID);
    if upload_id_value.is_some_and(|value| value.as_str().is_none()) {
        return None;
    }
    // Parse upload_time.
    let upload_time_string = dict.get(JSON_LOG_KEY_UPLOAD_TIME).and_then(Value::as_str);
    let mut upload_time_double = 0.0;
    if let Some(text) = upload_time_string {
        upload_time_double = string_to_double(text)?;
    }
    let upload_id = upload_id_value.and_then(Value::as_str).unwrap_or("");
    let mut info =
        UploadInfo::uploaded(upload_id, from_seconds_since_unix_epoch(upload_time_double));
    // Parse local_id.
    if let Some(local_id) = dict.get(JSON_LOG_KEY_LOCAL_ID).and_then(Value::as_str) {
        info.local_id = local_id.to_owned();
    }
    // Parse capture_time.
    let capture_time_string = dict.get(JSON_LOG_KEY_CAPTURE_TIME).and_then(Value::as_str);
    if let Some(seconds) = capture_time_string.and_then(string_to_double) {
        info.capture_time = from_seconds_since_unix_epoch(seconds);
    }
    // Parse state. Only an integer counts, as in FindInt.
    if let Some(state) = dict
        .get(JSON_LOG_KEY_STATE)
        .and_then(Value::as_int)
        .and_then(state_from_int)
    {
        info.state = state;
    }
    // Parse source.
    if let Some(source) = dict.get(JSON_LOG_KEY_SOURCE).and_then(Value::as_str) {
        info.source = source.to_owned();
    }
    // Parse path hash.
    if let Some(path_hash) = dict.get(JSON_LOG_KEY_PATH_HASH).and_then(Value::as_str) {
        info.path_hash = path_hash.to_owned();
    }
    Some(info)
}

/// `TextLogUploadList::ParseLogEntries`. The entries are parsed from the last
/// to the first, so the first entry of `uploads` is the last line of the file.
/// The new entries are added to the end of `uploads`.
pub fn parse_log_entries(log_entries: &[&[u8]], uploads: &mut Vec<UploadInfo>) {
    for line in log_entries.iter().rev() {
        let info = match read_json_line(line) {
            Some(Value::Dict(dict)) => try_parse_json_log_entry(&dict),
            _ => try_parse_csv_log_entry(line),
        };
        if let Some(info) = info {
            uploads.push(info);
        }
    }
}

/// `TextLogUploadList::ClearUploadList` and the other two virtual methods of
/// the list: the work that runs on a background thread.
#[derive(Debug)]
struct TextLogSource {
    upload_log_path: PathBuf,
}

impl UploadListSource for TextLogSource {
    fn load_upload_list(&self) -> Vec<UploadInfo> {
        let mut uploads = Vec::new();
        if self.upload_log_path.exists() {
            let contents = std::fs::read(&self.upload_log_path).unwrap_or_default();
            parse_log_entries(&split_into_lines(&contents), &mut uploads);
        }
        uploads
    }

    fn clear_upload_list(&self, begin: Time, end: Time) {
        if !self.upload_log_path.exists() {
            return;
        }
        let contents = std::fs::read(&self.upload_log_path).unwrap_or_default();
        let mut new_contents = Vec::new();
        for line in split_into_lines(&contents) {
            let should_copy = match read_json_line(line) {
                Some(json) => match json {
                    Value::Dict(dict) => check_json_upload_list_out_of_range(&dict, begin, end),
                    _ => false,
                },
                None => check_csv_upload_list_out_of_range(line, begin, end),
            };
            if should_copy {
                new_contents.extend_from_slice(line);
                new_contents.push(b'\n');
            }
        }
        // The results of these writes are not checked, as in the C++.
        if new_contents.is_empty() {
            let _ = std::fs::remove_file(&self.upload_log_path);
        } else {
            let _ = std::fs::write(&self.upload_log_path, &new_contents);
        }
    }

    fn request_single_upload(&self, _local_id: &str) {
        // Do nothing.
    }
}

/// `TextLogUploadList`: an upload list that reads the log file at
/// `upload_log_path`. It is an [`UploadList`], so `load`, `clear` and
/// `get_uploads` are its methods.
pub struct TextLogUploadList {
    upload_log_path: PathBuf,
    list: UploadList,
}

impl TextLogUploadList {
    /// `TextLogUploadList(upload_log_path)`. The replies are posted to the
    /// queue of `owner`.
    pub fn new(upload_log_path: &Path, owner: RemotePoster) -> Self {
        let source = Arc::new(TextLogSource {
            upload_log_path: upload_log_path.to_path_buf(),
        });
        Self {
            upload_log_path: upload_log_path.to_path_buf(),
            list: UploadList::new(source, owner),
        }
    }

    /// `upload_log_path()`.
    pub fn upload_log_path(&self) -> &Path {
        &self.upload_log_path
    }
}

impl Deref for TextLogUploadList {
    type Target = UploadList;

    fn deref(&self) -> &UploadList {
        &self.list
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use chromium_base::task::TaskQueue;

    use super::*;

    const TEST_UPLOAD_TIME: &str = "1234567890";
    const TEST_UPLOAD_ID: &str = "0123456789abcdef";
    const TEST_LOCAL_ID: &str = "fedcba9876543210";
    const TEST_CAPTURE_TIME: &str = "2345678901";
    const TEST_SOURCE: &str = "test_source";
    const TEST_PATH_HASH: &str = "1a2b3c4d5e6f";
    /// Partly `kWhitespaceASCII`, so the test does not depend on the base
    /// library.
    const TEST_WHITESPACES: [u8; 4] = *b" \x0C\r\t";

    /// The fixture of `TextLogUploadListTest`: a temporary folder with the log
    /// file, and the queue that receives the replies.
    struct Fixture {
        dir: PathBuf,
        queue: TaskQueue,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "visited-url-ranking-upload-list-{}-{name}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self {
                dir,
                queue: TaskQueue::default(),
            }
        }

        fn log_path(&self) -> PathBuf {
            self.dir.join("uploads.log")
        }

        fn write_upload_log(&self, log_data: &str) {
            fs::write(self.log_path(), log_data).unwrap();
        }

        fn read_upload_log(&self) -> String {
            fs::read_to_string(self.log_path()).unwrap()
        }

        fn list(&self) -> TextLogUploadList {
            TextLogUploadList::new(&self.log_path(), self.queue.remote_poster())
        }

        /// Runs the queue until the reply arrives, waiting at most 10 seconds.
        fn run_until(&self, done: impl Fn() -> bool) {
            for _ in 0..100 {
                if done() {
                    return;
                }
                self.queue.run_until_remote_task(Duration::from_millis(100));
            }
            assert!(done(), "the reply did not arrive");
        }

        /// `Load` and `RunLoop::Run`, then `GetUploads(999)`.
        fn load_and_get(&self, list: &TextLogUploadList) -> Vec<Arc<UploadInfo>> {
            let done = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&done);
            list.load(Some(Box::new(move || flag.store(true, Ordering::SeqCst))));
            self.run_until(|| done.load(Ordering::SeqCst));
            list.get_uploads(999)
        }

        /// `Clear` and `RunLoop::Run`.
        fn clear(&self, list: &TextLogUploadList, begin: Time, end: Time) {
            let done = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&done);
            list.clear(
                begin,
                end,
                Some(Box::new(move || flag.store(true, Ordering::SeqCst))),
            );
            self.run_until(|| done.load(Ordering::SeqCst));
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn csv_entry() -> String {
        format!("{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID}")
    }

    fn json_line(fields: &[(&str, &str)]) -> String {
        let body: Vec<String> = fields
            .iter()
            .map(|(key, value)| format!("\"{key}\":\"{value}\""))
            .collect();
        format!("{{{}}}", body.join(","))
    }

    fn assert_time(time: Time, expected: f64) {
        assert_eq!(in_seconds_since_unix_epoch(time), expected);
    }

    #[test]
    fn parse_upload_time_upload_id() {
        let fixture = Fixture::new("parse_upload_time_upload_id");
        fixture.write_upload_log(&csv_entry());
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!("", uploads[0].local_id);
        assert_time(uploads[0].capture_time, 0.0);
    }

    #[test]
    fn parse_upload_time_upload_id_json() {
        let fixture = Fixture::new("parse_upload_time_upload_id_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
            ])
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!("", uploads[0].local_id);
        assert_time(uploads[0].capture_time, 0.0);
    }

    #[test]
    fn parse_upload_time_upload_id_local_id() {
        let fixture = Fixture::new("parse_upload_time_upload_id_local_id");
        fixture.write_upload_log(&format!("{},{TEST_LOCAL_ID}", csv_entry()));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 0.0);
    }

    #[test]
    fn parse_upload_time_upload_id_local_id_json() {
        let fixture = Fixture::new("parse_upload_time_upload_id_local_id_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
                ("local_id", TEST_LOCAL_ID),
            ])
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 0.0);
    }

    #[test]
    fn parse_upload_time_upload_id_capture_time() {
        let fixture = Fixture::new("parse_upload_time_upload_id_capture_time");
        fixture.write_upload_log(&format!("{},,{TEST_CAPTURE_TIME}", csv_entry()));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!("", uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_upload_time_upload_id_capture_time_json() {
        let fixture = Fixture::new("parse_upload_time_upload_id_capture_time_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
                ("capture_time", TEST_CAPTURE_TIME),
            ])
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!("", uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_local_id_capture_time() {
        let fixture = Fixture::new("parse_local_id_capture_time");
        fixture.write_upload_log(&format!(",,{TEST_LOCAL_ID},{TEST_CAPTURE_TIME}"));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 0.0);
        assert_eq!("", uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_local_id_capture_time_json() {
        let fixture = Fixture::new("parse_local_id_capture_time_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("local_id", TEST_LOCAL_ID),
                ("capture_time", TEST_CAPTURE_TIME),
            ])
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 0.0);
        assert_eq!("", uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_upload_time_upload_id_local_id_capture_time() {
        let fixture = Fixture::new("parse_upload_time_upload_id_local_id_capture_time");
        fixture.write_upload_log(&format!(
            "{},{TEST_LOCAL_ID},{TEST_CAPTURE_TIME}",
            csv_entry()
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_upload_time_upload_id_local_id_capture_time_json() {
        let fixture = Fixture::new("parse_upload_time_upload_id_local_id_capture_time_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
                ("local_id", TEST_LOCAL_ID),
                ("capture_time", TEST_CAPTURE_TIME),
            ])
        ));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(1, uploads.len());
        assert_time(uploads[0].upload_time, 1234567890.0);
        assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
        assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
        assert_time(uploads[0].capture_time, 2345678901.0);
    }

    #[test]
    fn parse_multiple_entries() {
        let fixture = Fixture::new("parse_multiple_entries");
        let mut test_entry = String::new();
        for i in 1..=4 {
            test_entry.push_str(&format!(
                "{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},{i},{TEST_CAPTURE_TIME}\n"
            ));
        }
        fixture.write_upload_log(&test_entry);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        // The entries order should be reversed during the parsing.
        for (i, upload) in uploads.iter().enumerate() {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!((uploads.len() - i).to_string(), upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
        }
    }

    #[test]
    fn parse_multiple_entries_json() {
        let fixture = Fixture::new("parse_multiple_entries_json");
        let mut stream = String::new();
        for i in 1..=4 {
            stream.push_str(&format!(
                "{}\n",
                json_line(&[
                    ("upload_time", TEST_UPLOAD_TIME),
                    ("upload_id", TEST_UPLOAD_ID),
                    ("local_id", &i.to_string()),
                    ("capture_time", TEST_CAPTURE_TIME),
                ])
            ));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        // The entries order should be reversed during the parsing.
        for (i, upload) in uploads.iter().enumerate() {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!((uploads.len() - i).to_string(), upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
        }
    }

    #[test]
    fn parse_with_multiple_delimiters() {
        let fixture = Fixture::new("parse_with_multiple_delimiters");
        let mut stream = String::new();
        for delimiter in TEST_WHITESPACES {
            stream.push_str(&format!(
                "{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},{TEST_LOCAL_ID},{TEST_CAPTURE_TIME}"
            ));
            stream.push(char::from(delimiter));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(TEST_WHITESPACES.len(), uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
        }
    }

    #[test]
    fn parse_with_multiple_delimiters_json() {
        let fixture = Fixture::new("parse_with_multiple_delimiters_json");
        let mut stream = String::new();
        for delimiter in TEST_WHITESPACES {
            stream.push_str(&json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
                ("local_id", TEST_LOCAL_ID),
                ("capture_time", TEST_CAPTURE_TIME),
            ]));
            stream.push(char::from(delimiter));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(TEST_WHITESPACES.len(), uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
        }
    }

    #[test]
    fn parse_with_state() {
        let fixture = Fixture::new("parse_with_state");
        let mut test_entry = String::new();
        for _ in 1..=4 {
            test_entry.push_str(&format!(
                "{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},{TEST_LOCAL_ID},{TEST_CAPTURE_TIME},{}\n",
                State::Uploaded as i32
            ));
        }
        fixture.write_upload_log(&test_entry);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
            assert_eq!(State::Uploaded, upload.state);
        }
    }

    #[test]
    fn parse_with_state_json() {
        let fixture = Fixture::new("parse_with_state_json");
        let mut stream = String::new();
        for _ in 1..=4 {
            stream.push_str(&format!(
                "{{\"upload_time\":\"{TEST_UPLOAD_TIME}\",\"upload_id\":\"{TEST_UPLOAD_ID}\",\
                 \"local_id\":\"{TEST_LOCAL_ID}\",\"capture_time\":\"{TEST_CAPTURE_TIME}\",\
                 \"state\":{}}}\n",
                State::Uploaded as i32
            ));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
            assert_eq!(State::Uploaded, upload.state);
        }
    }

    #[test]
    fn parse_with_source_json() {
        let fixture = Fixture::new("parse_with_source_json");
        let mut stream = String::new();
        for _ in 1..=4 {
            stream.push_str(&format!(
                "{{\"upload_time\":\"{TEST_UPLOAD_TIME}\",\"upload_id\":\"{TEST_UPLOAD_ID}\",\
                 \"local_id\":\"{TEST_LOCAL_ID}\",\"capture_time\":\"{TEST_CAPTURE_TIME}\",\
                 \"state\":{},\"source\":\"{TEST_SOURCE}\"}}\n",
                State::Uploaded as i32
            ));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
            assert_eq!(State::Uploaded, upload.state);
            assert_eq!(TEST_SOURCE, upload.source);
        }
    }

    #[test]
    fn parse_with_path_hash_json() {
        let fixture = Fixture::new("parse_with_path_hash_json");
        let mut stream = String::new();
        for _ in 1..=4 {
            stream.push_str(&format!(
                "{{\"upload_time\":\"{TEST_UPLOAD_TIME}\",\"upload_id\":\"{TEST_UPLOAD_ID}\",\
                 \"local_id\":\"{TEST_LOCAL_ID}\",\"capture_time\":\"{TEST_CAPTURE_TIME}\",\
                 \"state\":{},\"source\":\"{TEST_SOURCE}\",\"path_hash\":\"{TEST_PATH_HASH}\"}}\n",
                State::Uploaded as i32
            ));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(4, uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
            assert_eq!(State::Uploaded, upload.state);
            assert_eq!(TEST_SOURCE, upload.source);
            assert_eq!(TEST_PATH_HASH, upload.path_hash);
        }
    }

    #[test]
    fn parse_hybrid_format() {
        let fixture = Fixture::new("parse_hybrid_format");
        let mut stream = String::new();
        for _ in 1..=4 {
            stream.push_str(&format!(
                "{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},{TEST_LOCAL_ID},{TEST_CAPTURE_TIME}\n"
            ));
        }
        for _ in 1..=4 {
            stream.push_str(&format!(
                "{}\n",
                json_line(&[
                    ("upload_time", TEST_UPLOAD_TIME),
                    ("upload_id", TEST_UPLOAD_ID),
                    ("local_id", TEST_LOCAL_ID),
                    ("capture_time", TEST_CAPTURE_TIME),
                ])
            ));
        }
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(8, uploads.len());
        for upload in &uploads {
            assert_time(upload.upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, upload.upload_id);
            assert_eq!(TEST_LOCAL_ID, upload.local_id);
            assert_time(upload.capture_time, 2345678901.0);
        }
    }

    #[test]
    fn skip_invalid_entry_json() {
        let fixture = Fixture::new("skip_invalid_entry_json");
        let mut stream = String::new();
        // the first JSON entry contains the invalid upload_id.
        stream.push_str(&format!(
            "{{\"upload_time\":\"{TEST_CAPTURE_TIME}\",\"upload_id\":0.1234}}\n"
        ));
        // the second JSON entry is valid.
        stream.push_str(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_CAPTURE_TIME),
                ("upload_id", TEST_LOCAL_ID),
            ])
        ));
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        // The invalid JSON entry should be skipped.
        assert_eq!(1, uploads.len());
    }

    #[test]
    fn skip_blank_or_corrupted_entry() {
        let fixture = Fixture::new("skip_blank_or_corrupted_entry");
        // Add an empty line, and a line with only a single column.
        fixture.write_upload_log(&format!("\n{TEST_UPLOAD_TIME}\n"));
        let list = fixture.list();
        let uploads = fixture.load_and_get(&list);
        assert_eq!(0, uploads.len());
    }

    #[test]
    fn clear_using_upload_time() {
        let fixture = Fixture::new("clear_using_upload_time");
        let test_time = Time::from_time_t(1234);
        let other_entry = "4567,def\n";
        fixture.write_upload_log(&format!("1234,abc\n{other_entry}"));
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert_eq!(other_entry, fixture.read_upload_log());
    }

    #[test]
    fn clear_using_upload_time_json() {
        let fixture = Fixture::new("clear_using_upload_time_json");
        let test_time = Time::from_time_t(1234);
        let other_entry = format!(
            "{}\n",
            json_line(&[("upload_time", "4567"), ("upload_id", "def")])
        );
        let stream = format!(
            "{}\n{other_entry}",
            json_line(&[("upload_time", "1234"), ("upload_id", "abc")])
        );
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert_eq!(other_entry, fixture.read_upload_log());
    }

    #[test]
    fn clear_using_capture_time() {
        let fixture = Fixture::new("clear_using_capture_time");
        let test_time = Time::from_time_t(1234);
        let other_entry = "4567,def,def,7890\n";
        fixture.write_upload_log(&format!("{other_entry}4567,abc,abc,1234\n"));
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert_eq!(other_entry, fixture.read_upload_log());
    }

    #[test]
    fn clear_using_capture_time_json() {
        let fixture = Fixture::new("clear_using_capture_time_json");
        let test_time = Time::from_time_t(1234);
        let other_entry = format!(
            "{}\n",
            json_line(&[
                ("upload_time", "4567"),
                ("upload_id", "def"),
                ("local_id", "def"),
                ("capture_time", "7890"),
            ])
        );
        let stream = format!(
            "{}\n{other_entry}",
            json_line(&[
                ("upload_time", "4567"),
                ("upload_id", "abc"),
                ("local_id", "abc"),
                ("capture_time", "1234"),
            ])
        );
        fixture.write_upload_log(&stream);
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert_eq!(other_entry, fixture.read_upload_log());
    }

    #[test]
    fn clearing_all_data_deletes_file() {
        let fixture = Fixture::new("clearing_all_data_deletes_file");
        let test_time = Time::from_time_t(1234);
        fixture.write_upload_log("1234,abc\n");
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert!(!fixture.log_path().exists());
    }

    #[test]
    fn clearing_all_data_deletes_file_json() {
        let fixture = Fixture::new("clearing_all_data_deletes_file_json");
        let test_time = Time::from_time_t(1234);
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[("upload_time", "1234"), ("upload_id", "abc")])
        ));
        let list = fixture.list();
        fixture.clear(&list, test_time, Time::from_time_t(1235));
        assert!(!fixture.log_path().exists());
    }

    #[test]
    fn simultaneous_access() {
        let fixture = Fixture::new("simultaneous_access");
        fixture.write_upload_log(&format!(
            "{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},{TEST_LOCAL_ID},{TEST_CAPTURE_TIME}"
        ));
        let list = fixture.list();
        fixture.load_and_get(&list);
        // Queue up a bunch of loads, waiting only for the first one to complete.
        for _ in 1..=20 {
            list.load(None);
        }
        // Read the list a few times to try and race one of the loads above.
        for _ in 1..=4 {
            let uploads = list.get_uploads(999);
            assert_eq!(1, uploads.len());
            assert_time(uploads[0].upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
            assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
            assert_time(uploads[0].capture_time, 2345678901.0);
        }
        // Allow the remaining loads to complete.
        fixture.queue.run_until_idle();
    }

    #[test]
    fn simultaneous_access_json() {
        let fixture = Fixture::new("simultaneous_access_json");
        fixture.write_upload_log(&format!(
            "{}\n",
            json_line(&[
                ("upload_time", TEST_UPLOAD_TIME),
                ("upload_id", TEST_UPLOAD_ID),
                ("local_id", TEST_LOCAL_ID),
                ("capture_time", TEST_CAPTURE_TIME),
            ])
        ));
        let list = fixture.list();
        fixture.load_and_get(&list);
        // Queue up a bunch of loads, waiting only for the first one to complete.
        for _ in 1..=20 {
            list.load(None);
        }
        // Read the list a few times to try and race one of the loads above.
        for _ in 1..=4 {
            let uploads = list.get_uploads(999);
            assert_eq!(1, uploads.len());
            assert_time(uploads[0].upload_time, 1234567890.0);
            assert_eq!(TEST_UPLOAD_ID, uploads[0].upload_id);
            assert_eq!(TEST_LOCAL_ID, uploads[0].local_id);
            assert_time(uploads[0].capture_time, 2345678901.0);
        }
        // Allow the remaining loads to complete.
        fixture.queue.run_until_idle();
    }

    #[test]
    fn string_to_double_follows_base() {
        assert_eq!(string_to_double("1e3"), Some(1000.0));
        assert_eq!(string_to_double("+2.5"), Some(2.5));
        assert_eq!(string_to_double(".5"), Some(0.5));
        assert_eq!(string_to_double("5."), Some(5.0));
        assert_eq!(string_to_double("inf"), None);
        assert_eq!(string_to_double("nan"), None);
        assert_eq!(string_to_double("1e400"), None);
        assert_eq!(string_to_double("1e"), None);
        assert_eq!(string_to_double("."), None);
        assert_eq!(string_to_double(""), None);
        assert_eq!(string_to_double(" 1"), None);
        assert_eq!(string_to_double("1 "), None);
    }

    #[test]
    fn state_outside_the_enum_is_not_stored() {
        // The C++ stores any integer. The Rust enum has four values, so an
        // integer outside them leaves the state as the constructor set it.
        let line = format!("{TEST_UPLOAD_TIME},{TEST_UPLOAD_ID},,,9");
        let info = try_parse_csv_log_entry(line.as_bytes()).unwrap();
        assert_eq!(State::Uploaded, info.state);
    }

    #[test]
    fn non_utf8_upload_id_is_skipped() {
        let line: &[u8] = b"1234,\xff\xfe";
        assert!(try_parse_csv_log_entry(line).is_none());
    }

    #[test]
    fn non_utf8_state_is_ignored_and_the_entry_is_kept() {
        // The C++ StringToInt fails on this field, the state is left as it is,
        // and the entry is still added.
        let line: &[u8] = b"1234,abc,,,\xff";
        let info = try_parse_csv_log_entry(line).unwrap();
        assert_eq!("abc", info.upload_id);
        assert_eq!(State::Uploaded, info.state);
    }
}
