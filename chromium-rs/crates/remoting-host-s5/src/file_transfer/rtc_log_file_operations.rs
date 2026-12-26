// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/rtc_log_file_operations.{h,cc}`.
//!
//! The reader posts its work to a task queue, as the C++ reader posts to the
//! current sequence. The queue is passed to [`RtcLogFileOperations::new`],
//! since Rust has no "current sequence" to look up. The connection is held
//! weakly, and is read where the C++ reads it.
//!
//! Differences from the C++:
//! - The name of the log file uses UTC. The C++ uses local time, and this crate
//!   has no time zone support.
//! - `ReadChunk` takes the size as `usize`. The C++ casts it to `int`, which
//!   wraps for sizes above `INT_MAX`; the wrapped value is read as zero or less
//!   bytes here, which stops the read.
//! - A second `Open` keeps the file name of the first, since the name is set
//!   once. The log data is taken again, as in the C++.

use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};
use remoting_base_s2::protocol::file_transfer_helpers::make_file_transfer_error;
use remoting_base_s2::protocol::file_transfer_helpers::FileTransferResult;
use remoting_base_s2::source_location_here;
use remoting_host_s2::file_transfer::file_operations::{
    FileOperations, OpenCallback, ReadCallback, Reader, State, Writer,
};
use remoting_protocol_s2::webrtc_event_log_data::{LogSection, WebrtcEventLogData};

/// The part of a connection that the RTC log needs: `rtc_event_log()`.
pub trait RtcEventLogSource {
    /// The RTC event log of the connection, if it is a WebRTC connection.
    fn rtc_event_log(&self) -> Option<&WebrtcEventLogData>;
}

/// `RtcLogFileOperations`: sends the RTC event log to the client. The log is
/// held in memory, so no blocking IO is needed.
pub struct RtcLogFileOperations<C: RtcEventLogSource + 'static> {
    connection: Weak<C>,
    task_queue: TaskQueue,
}

impl<C: RtcEventLogSource + 'static> RtcLogFileOperations<C> {
    /// `RtcLogFileOperations(WeakPtr<ConnectionToClient>)`. `task_queue` is the
    /// queue of the sequence that the readers run on.
    pub fn new(connection: Weak<C>, task_queue: TaskQueue) -> Self {
        Self {
            connection,
            task_queue,
        }
    }
}

impl<C: RtcEventLogSource + 'static> FileOperations for RtcLogFileOperations<C> {
    fn create_reader(&mut self) -> Option<Box<dyn Reader>> {
        Some(Box::new(RtcLogFileReader::new(
            self.connection.clone(),
            self.task_queue.clone(),
        )))
    }

    /// RTC event log transfer is download-only.
    fn create_writer(&mut self) -> Option<Box<dyn Writer>> {
        None
    }
}

/// The state that the posted tasks share with the reader.
struct ReaderInner<C: RtcEventLogSource> {
    connection: Weak<C>,
    /// The name of the file. Set once, by `open`, when it succeeds.
    filename: Rc<OnceCell<PathBuf>>,
    data: VecDeque<LogSection>,
    state: State,
    /// The index of the section being read, or `data.len()` when reading is
    /// finished.
    current_section: usize,
    /// The read position inside `current_section`.
    current_position: usize,
}

/// `RtcLogFileReader`.
struct RtcLogFileReader<C: RtcEventLogSource> {
    inner: Rc<RefCell<ReaderInner<C>>>,
    filename: Rc<OnceCell<PathBuf>>,
    task_queue: TaskQueue,
}

impl<C: RtcEventLogSource + 'static> RtcLogFileReader<C> {
    fn new(connection: Weak<C>, task_queue: TaskQueue) -> Self {
        let filename = Rc::new(OnceCell::new());
        Self {
            inner: Rc::new(RefCell::new(ReaderInner {
                connection,
                filename: filename.clone(),
                data: VecDeque::new(),
                state: State::Created,
                current_section: 0,
                current_position: 0,
            })),
            filename,
            task_queue,
        }
    }
}

impl<C: RtcEventLogSource + 'static> Reader for RtcLogFileReader<C> {
    fn open(&mut self, callback: OpenCallback) {
        self.inner.borrow_mut().state = State::Busy;
        let weak = Rc::downgrade(&self.inner);
        self.task_queue.post(move || {
            // The task does nothing if the reader was destroyed, and so does
            // not run the callback, as the C++ WeakPtr does.
            if let Some(inner) = weak.upgrade() {
                let result = inner.borrow_mut().do_open();
                callback(result);
            }
        });
    }

    fn read_chunk(&mut self, size: usize, callback: ReadCallback) {
        self.inner.borrow_mut().state = State::Busy;
        let weak = Rc::downgrade(&self.inner);
        self.task_queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                let result = inner.borrow_mut().do_read_chunk(size);
                callback(FileTransferResult::from_success(result));
            }
        });
    }

    fn filename(&self) -> &Path {
        self.filename
            .get()
            .map(PathBuf::as_path)
            .unwrap_or(Path::new(""))
    }

    fn size(&self) -> u64 {
        self.inner
            .borrow()
            .data
            .iter()
            .map(|section| section.len() as u64)
            .sum()
    }

    fn state(&self) -> State {
        self.inner.borrow().state
    }
}

impl<C: RtcEventLogSource> ReaderInner<C> {
    fn protocol_error(&mut self) -> FileTransfer_Error {
        self.state = State::Failed;
        make_file_transfer_error(
            source_location_here!(),
            FileTransfer_Error_Type::PROTOCOL_ERROR,
            None,
        )
    }

    /// `RtcLogFileReader::DoOpen`.
    fn do_open(&mut self) -> FileTransferResult<()> {
        let Some(connection) = self.connection.upgrade() else {
            return FileTransferResult::from_error(self.protocol_error());
        };
        // This is a protocol error because the RTC log is only supported for
        // WebRTC connections.
        let Some(rtc_log) = connection.rtc_event_log() else {
            return FileTransferResult::from_error(self.protocol_error());
        };
        let _ = self.filename.set(log_file_name(now_seconds()));
        self.data = rtc_log.take_log_data();
        self.current_section = 0;
        self.current_position = 0;
        self.state = State::Ready;
        FileTransferResult::from_success(())
    }

    /// `RtcLogFileReader::DoReadChunk`. Returns the bytes read, which are empty
    /// at the end of the log.
    fn do_read_chunk(&mut self, size: usize) -> Vec<u8> {
        let mut result = Vec::new();
        // The C++ casts `size` to `int`; see the module documentation.
        let mut bytes_remaining = size as i32;
        while bytes_remaining != 0 {
            let bytes_read = self.read_partially(bytes_remaining, &mut result);
            if bytes_read <= 0 {
                break;
            }
            bytes_remaining -= bytes_read;
        }
        self.state = if result.is_empty() {
            State::Complete
        } else {
            State::Ready
        };
        result
    }

    /// `RtcLogFileReader::ReadPartially`. Reads up to `maximum_to_read` bytes
    /// from the current section, appends them to `output`, and returns how many
    /// were read. Returns 0 at the end of the log. Only one section is read at
    /// a time, and the reader moves on to the next one at its end.
    fn read_partially(&mut self, maximum_to_read: i32, output: &mut Vec<u8>) -> i32 {
        // The C++ takes a negative maximum as a size, which makes no sense; it
        // reads nothing here.
        let Ok(maximum_to_read) = usize::try_from(maximum_to_read) else {
            return 0;
        };
        let Some(section) = self.data.get(self.current_section) else {
            return 0;
        };
        let start = self.current_position;
        let remaining_in_section = section.len().saturating_sub(start);
        let read_amount = remaining_in_section.min(maximum_to_read);
        let Some(bytes) = section.get(start..start.saturating_add(read_amount)) else {
            return 0;
        };
        output.extend_from_slice(bytes);
        let section_len = section.len();
        self.current_position += read_amount;
        if self.current_position == section_len {
            // Advance to the beginning of the next section.
            self.current_section += 1;
            if self.current_section != self.data.len() {
                self.current_position = 0;
            }
        }
        i32::try_from(read_amount).unwrap_or(i32::MAX)
    }
}

/// The seconds since the Unix epoch, now.
fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The name of the log file: `host-rtc-log-<y>-<m>-<d>_<h>-<min>-<s>`, as the
/// C++ `StringPrintf` gives it, in UTC.
fn log_file_name(unix_seconds: i64) -> PathBuf {
    let days = unix_seconds.div_euclid(86_400);
    let seconds_of_day = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    PathBuf::from(format!(
        "host-rtc-log-{year}-{month}-{day}_{hour}-{minute}-{second}"
    ))
}

/// The proleptic Gregorian date of `days` since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// `FakeConnectionWithRtcLog`.
    struct FakeConnection {
        event_log: Option<WebrtcEventLogData>,
    }

    impl RtcEventLogSource for FakeConnection {
        fn rtc_event_log(&self) -> Option<&WebrtcEventLogData> {
            self.event_log.as_ref()
        }
    }

    struct Fixture {
        queue: TaskQueue,
        _connection: Rc<FakeConnection>,
        file_operations: RtcLogFileOperations<FakeConnection>,
        reader: Box<dyn Reader>,
        open_result: Rc<RefCell<Option<FileTransferResult<()>>>>,
        read_result: Rc<RefCell<Option<FileTransferResult<Vec<u8>>>>>,
    }

    impl Fixture {
        fn new(event_log: Option<WebrtcEventLogData>) -> Self {
            let queue = TaskQueue::default();
            let connection = Rc::new(FakeConnection { event_log });
            let mut file_operations =
                RtcLogFileOperations::new(Rc::downgrade(&connection), queue.clone());
            let reader = file_operations.create_reader().expect("a reader");
            Self {
                queue,
                _connection: connection,
                file_operations,
                reader,
                open_result: Rc::new(RefCell::new(None)),
                read_result: Rc::new(RefCell::new(None)),
            }
        }

        fn open_callback(&self) -> OpenCallback {
            let slot = self.open_result.clone();
            Box::new(move |result| *slot.borrow_mut() = Some(result))
        }

        fn read_callback(&self) -> ReadCallback {
            let slot = self.read_result.clone();
            Box::new(move |result| *slot.borrow_mut() = Some(result))
        }
    }

    fn log_with(writes: &[&[u8]], max_section_size: Option<i32>) -> WebrtcEventLogData {
        let log = WebrtcEventLogData::new();
        if let Some(size) = max_section_size {
            log.set_max_section_size_for_test(size);
        }
        for write in writes {
            log.write(write);
        }
        log
    }

    /// Takes the last read result, which must be successful, as text.
    fn take_data(slot: &RefCell<Option<FileTransferResult<Vec<u8>>>>) -> String {
        match slot.borrow_mut().take() {
            Some(result) if result.is_success() => {
                String::from_utf8_lossy(result.success()).into_owned()
            }
            _ => panic!("expected data"),
        }
    }

    #[test]
    fn initial_state_is_created() {
        let f = Fixture::new(Some(WebrtcEventLogData::new()));
        assert_eq!(f.reader.state(), State::Created);
    }

    #[test]
    fn create_writer_returns_none() {
        let mut f = Fixture::new(Some(WebrtcEventLogData::new()));
        assert!(f.file_operations.create_writer().is_none());
    }

    #[test]
    fn non_webrtc_connection_raises_protocol_error() {
        let mut f = Fixture::new(None);
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        let result = f.open_result.borrow_mut().take();
        let Some(result) = result.filter(|r| !r.is_success()) else {
            panic!("expected a protocol error");
        };
        assert_eq!(
            result.error().r#type,
            Some(FileTransfer_Error_Type::PROTOCOL_ERROR)
        );
    }

    #[test]
    fn empty_log_zero_bytes_sent() {
        let mut f = Fixture::new(Some(WebrtcEventLogData::new()));
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        f.reader.read_chunk(1, f.read_callback());
        f.queue.run_until_idle();
        assert!(f
            .open_result
            .borrow()
            .as_ref()
            .is_some_and(|r| r.is_success()));
        let read = f.read_result.borrow_mut().take();
        let Some(data) = read.filter(|r| r.is_success()).map(|r| r.success().clone()) else {
            panic!("expected data");
        };
        assert!(data.is_empty());
        assert_eq!(f.reader.state(), State::Complete);
    }

    #[test]
    fn file_size_of_multiple_log_sections_is_correct() {
        let mut f = Fixture::new(Some(log_with(&[b"aaa", b"bb", b"cc"], Some(3))));
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        assert_eq!(f.reader.size(), 7);
    }

    #[test]
    fn partial_transfer_is_ready() {
        let mut f = Fixture::new(Some(log_with(&[b"aaa"], None)));
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        f.reader.read_chunk(2, f.read_callback());
        f.queue.run_until_idle();
        assert_eq!(f.reader.state(), State::Ready);
    }

    #[test]
    fn complete_transfer_is_complete() {
        let mut f = Fixture::new(Some(log_with(&[b"aaa"], None)));
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        f.reader.read_chunk(3, f.read_callback());
        f.queue.run_until_idle();
        // The state becomes Complete only after a final read returns 0 bytes.
        f.reader.read_chunk(3, f.read_callback());
        f.queue.run_until_idle();
        let read = f.read_result.borrow_mut().take();
        let Some(data) = read.filter(|r| r.is_success()).map(|r| r.success().clone()) else {
            panic!("expected data");
        };
        assert!(data.is_empty());
        assert_eq!(f.reader.state(), State::Complete);
    }

    #[test]
    fn multiple_reads_over_multiple_sections_correct_data_is_sent() {
        let mut f = Fixture::new(Some(log_with(&[b"aaa", b"bbb", b"ccc"], Some(3))));
        f.reader.open(f.open_callback());
        f.queue.run_until_idle();
        f.reader.read_chunk(2, f.read_callback());
        f.queue.run_until_idle();
        assert_eq!(take_data(&f.read_result), "aa");
        f.reader.read_chunk(5, f.read_callback());
        f.queue.run_until_idle();
        assert_eq!(take_data(&f.read_result), "abbbc");
        f.reader.read_chunk(100, f.read_callback());
        f.queue.run_until_idle();
        assert_eq!(take_data(&f.read_result), "cc");
    }

    #[test]
    fn connection_destroyed_before_open_raises_protocol_error() {
        let queue = TaskQueue::default();
        let connection = Rc::new(FakeConnection {
            event_log: Some(WebrtcEventLogData::new()),
        });
        let mut file_operations =
            RtcLogFileOperations::new(Rc::downgrade(&connection), queue.clone());
        let mut reader = file_operations.create_reader().expect("a reader");
        let result: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let slot = result.clone();
        let error_type: Rc<RefCell<Option<FileTransfer_Error_Type>>> = Rc::new(RefCell::new(None));
        let error_slot = error_type.clone();
        reader.open(Box::new(move |outcome| {
            slot.set(Some(outcome.is_success()));
            if !outcome.is_success() {
                *error_slot.borrow_mut() = outcome.error().r#type;
            }
        }));
        drop(connection);
        queue.run_until_idle();
        assert_eq!(result.get(), Some(false));
        assert_eq!(
            *error_type.borrow(),
            Some(FileTransfer_Error_Type::PROTOCOL_ERROR)
        );
        assert_eq!(reader.state(), State::Failed);
    }

    #[test]
    fn log_file_name_is_formatted_like_the_cpp() {
        assert_eq!(
            log_file_name(0),
            PathBuf::from("host-rtc-log-1970-1-1_0-0-0")
        );
        // 2000-02-29 13:05:09 UTC.
        assert_eq!(
            log_file_name(951_829_509),
            PathBuf::from("host-rtc-log-2000-2-29_13-5-9")
        );
    }
}
