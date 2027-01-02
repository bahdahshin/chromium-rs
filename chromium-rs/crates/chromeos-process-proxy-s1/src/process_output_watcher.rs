// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/process_proxy/process_output_watcher.h` and `.cc`.
//!
//! The C++ watches the file descriptor with `base::FileDescriptorWatcher`,
//! which calls the watcher back when the descriptor is readable. Here the
//! owner of the watcher does that job: it arms the descriptor when
//! [`ProcessOutputWatcher::is_watching`] is true, then calls
//! [`ProcessOutputWatcher::on_output_can_read_without_blocking`] once the
//! descriptor is readable. The watch is one-shot, as in C++.

use std::io;

/// `ProcessOutputType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessOutputType {
    /// `PROCESS_OUTPUT_TYPE_OUT`: output of the process.
    Out,
    /// `PROCESS_OUTPUT_TYPE_EXIT`: the slave end of the terminal is closed.
    Exit,
}

/// The read side of the descriptor that the watcher reads from, with the
/// semantics of `read(2)`: `Ok(0)` means end of file.
pub trait OutputSource {
    /// Reads into `buf`.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;

    /// Whether a read would not block. The event loop checks this before it
    /// calls the watcher.
    fn is_readable(&self) -> bool;
}

/// `ProcessOutputCallback`. It gets the type and the output bytes. The output
/// is bytes, not necessarily UTF-8.
pub type ProcessOutputCallback = Box<dyn FnMut(ProcessOutputType, Vec<u8>)>;

/// Number of `unacked_outputs_` we allow before pausing.
const ACK_WINDOW: i32 = 30;

/// `CBU8_MAX_LENGTH`.
const CBU8_MAX_LENGTH: isize = 4;

/// Size of the read buffer in C++: `read_buffer_[4096]`. One byte is kept
/// free for the terminating 0, so the capacity is 4095.
const READ_BUFFER_SIZE: usize = 4096;

/// `CBU8_IS_TRAIL`: a continuation byte, 0x80 to 0xBF.
fn is_trail(byte: u8) -> bool {
    (byte & 0xc0) == 0x80
}

/// `UTF8SizeFromLeadingByte`. Returns the size that the leading byte announces,
/// or 1 for an invalid leading byte.
fn utf8_size_from_leading_byte(leading_byte: u8) -> usize {
    let mut byte_count = 0;
    let mut mask: u8 = 1 << 7;
    let error_mask: u8 = 1 << (7 - CBU8_MAX_LENGTH);
    while leading_byte & mask != 0 {
        if mask & error_mask != 0 {
            return 1;
        }
        mask >>= 1;
        byte_count += 1;
    }
    if byte_count != 0 {
        byte_count
    } else {
        1
    }
}

/// `chromeos::ProcessOutputWatcher`.
pub struct ProcessOutputWatcher {
    read_buffer: [u8; READ_BUFFER_SIZE],
    /// Maximum read buffer content size.
    read_buffer_capacity: usize,
    /// Current read buffer content size.
    read_buffer_size: usize,
    /// The descriptor to which the watched process output is written.
    process_output: Box<dyn OutputSource>,
    /// True while the descriptor should be armed for reading.
    watching: bool,
    /// Callback that will be invoked when some output is detected.
    on_read_callback: ProcessOutputCallback,
    /// Count of unacked outputs sent.
    unacked_outputs: i32,
}

impl ProcessOutputWatcher {
    /// Creates a watcher that reads `process_output` and reports to `callback`.
    pub fn new(process_output: Box<dyn OutputSource>, callback: ProcessOutputCallback) -> Self {
        Self {
            read_buffer: [0; READ_BUFFER_SIZE],
            // We want to be sure we will be able to add 0 at the end of the
            // input, so -1.
            read_buffer_capacity: READ_BUFFER_SIZE - 1,
            read_buffer_size: 0,
            process_output,
            watching: false,
            on_read_callback: callback,
            unacked_outputs: 0,
        }
    }

    /// `Start()`.
    pub fn start(&mut self) {
        self.watch_process_output();
    }

    /// Whether the descriptor has to be armed for reading now. The owner arms
    /// it, then calls [`Self::on_output_can_read_without_blocking`].
    pub fn is_watching(&self) -> bool {
        self.watching
    }

    /// Whether the descriptor has data now, so a read does not block.
    pub fn is_readable(&self) -> bool {
        self.process_output.is_readable()
    }

    /// `OnProcessOutputCanReadWithoutBlocking()`. The watch is used up, and
    /// the output is read.
    pub fn on_output_can_read_without_blocking(&mut self) {
        self.watching = false;
        self.read_from_fd();
    }

    /// `AckOutput()`. Watching starts again when the window of unacked outputs
    /// is no longer full.
    pub fn ack_output(&mut self) {
        self.unacked_outputs -= 1;
        if self.unacked_outputs == ACK_WINDOW {
            self.watch_process_output();
        }
    }

    /// `WatchProcessOutput()`.
    fn watch_process_output(&mut self) {
        self.watching = true;
    }

    /// `ReadFromFd(fd)`. It reads only what fits in the buffer. Another read
    /// happens later for the rest. A read that returns 0, or fails, reports
    /// the exit of the process.
    fn read_from_fd(&mut self) {
        debug_assert!(self.read_buffer_capacity > self.read_buffer_size);
        let result = loop {
            let free = &mut self.read_buffer[self.read_buffer_size..self.read_buffer_capacity];
            match self.process_output.read(free) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                other => break other,
            }
        };
        if let Ok(bytes_read) = result {
            if bytes_read > 0 {
                self.report_output(ProcessOutputType::Out, bytes_read);
                return;
            }
        }
        // A failed read is logged as a warning in C++, then reported as the
        // exit.
        // If there is nothing on the output the watched process has exited
        // (slave end of pty is closed).
        (self.on_read_callback)(ProcessOutputType::Exit, Vec::new());
    }

    /// `OutputSizeWithoutIncompleteUTF8()`. Returns the size of the buffer
    /// without the trailing bytes of an incomplete UTF-8 character.
    fn output_size_without_incomplete_utf8(&self) -> usize {
        let size = self.read_buffer_size as isize;
        // Find the last non-trailing character byte. This byte should be used
        // to infer the last UTF8 character length.
        let mut last_lead_byte = size - 1;
        loop {
            // If the series of trailing bytes is too long, something's not
            // right. Report the whole output, without waiting for further
            // character bytes.
            if size - last_lead_byte > CBU8_MAX_LENGTH {
                return self.read_buffer_size;
            }
            // If there are trailing characters, there must be a leading one in
            // the buffer for a valid UTF8 character. Getting past the buffer
            // beginning signals something's wrong, or the buffer is empty. In
            // both cases return the whole current buffer.
            if last_lead_byte < 0 {
                return self.read_buffer_size;
            }
            // Found the starting character byte; stop searching.
            if !is_trail(self.read_buffer[last_lead_byte as usize]) {
                break;
            }
            last_lead_byte -= 1;
        }
        let last_length =
            utf8_size_from_leading_byte(self.read_buffer[last_lead_byte as usize]) as isize;
        // If |last_length| == 0 or |last_length| + |last_lead_byte| <
        // |read_buffer_size|, the string is invalid UTF8. In that case, send the
        // whole read buffer to the observer immediately, just as if there are
        // no trailing incomplete UTF8 bytes.
        if last_length == 0 || last_length + last_lead_byte <= size {
            return self.read_buffer_size;
        }
        last_lead_byte as usize
    }

    /// `ReportOutput(type, new_bytes_count)`. The output that is complete is
    /// reported, and the rest moves to the start of the buffer.
    fn report_output(&mut self, output_type: ProcessOutputType, new_bytes_count: usize) {
        self.read_buffer_size += new_bytes_count;
        let output_to_report = self.output_size_without_incomplete_utf8();
        let output = self.read_buffer[..output_to_report].to_vec();
        (self.on_read_callback)(output_type, output);
        // Move the bytes that were left behind to the beginning of the buffer
        // and update the buffer size accordingly.
        self.read_buffer
            .copy_within(output_to_report..self.read_buffer_size, 0);
        self.read_buffer_size -= output_to_report;
        // Continue watching immediately if we don't have too many unacked
        // outputs.
        self.unacked_outputs += 1;
        if self.unacked_outputs <= ACK_WINDOW {
            self.watch_process_output();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    /// A descriptor whose data is written by the test.
    struct FakeOutput {
        pending: Rc<RefCell<VecDeque<u8>>>,
    }

    impl OutputSource for FakeOutput {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut pending = self.pending.borrow_mut();
            let count = buf.len().min(pending.len());
            for slot in buf.iter_mut().take(count) {
                *slot = pending.pop_front().unwrap_or(0);
            }
            Ok(count)
        }

        fn is_readable(&self) -> bool {
            !self.pending.borrow().is_empty()
        }
    }

    type Reports = Rc<RefCell<Vec<(ProcessOutputType, Vec<u8>)>>>;

    struct TestCase {
        input: Vec<u8>,
        expected_output: Vec<u8>,
    }

    fn test_case(input: &[u8], expected_output: &[u8]) -> TestCase {
        TestCase {
            input: input.to_vec(),
            expected_output: expected_output.to_vec(),
        }
    }

    /// Writes each input, lets the watcher read and report it, and acks every
    /// report. The outputs must be the expected ones, in order.
    fn run_test(cases: &[TestCase]) {
        let pending = Rc::new(RefCell::new(VecDeque::new()));
        let reports: Reports = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&reports);
        let mut watcher = ProcessOutputWatcher::new(
            Box::new(FakeOutput {
                pending: Rc::clone(&pending),
            }),
            Box::new(move |output_type, output| {
                sink.borrow_mut().push((output_type, output));
            }),
        );
        watcher.start();
        for case in cases {
            pending.borrow_mut().extend(case.input.iter().copied());
            let mut received = Vec::new();
            while watcher.is_watching() && watcher.is_readable() {
                watcher.on_output_can_read_without_blocking();
                for (output_type, output) in reports.borrow_mut().drain(..) {
                    assert_eq!(output_type, ProcessOutputType::Out);
                    received.extend(output);
                    watcher.ack_output();
                }
            }
            assert_eq!(received, case.expected_output);
        }
    }

    #[test]
    fn utf8_size_from_leading_byte_values() {
        assert_eq!(utf8_size_from_leading_byte(b'a'), 1);
        assert_eq!(utf8_size_from_leading_byte(0xc2), 2);
        assert_eq!(utf8_size_from_leading_byte(0xe2), 3);
        assert_eq!(utf8_size_from_leading_byte(0xf0), 4);
        // Five leading bits set is not a valid leading byte.
        assert_eq!(utf8_size_from_leading_byte(0xf8), 1);
        assert_eq!(utf8_size_from_leading_byte(0xff), 1);
        // A trailing byte is its own size.
        assert_eq!(utf8_size_from_leading_byte(0x82), 1);
    }

    /// `VeryLongString()` of the C++ test: "0123456789" doubled eight times.
    fn very_long_string() -> Vec<u8> {
        let mut result = b"0123456789".to_vec();
        for _ in 0..8 {
            result = [result.clone(), result].concat();
        }
        result
    }

    #[test]
    fn output_watcher() {
        let long = very_long_string();
        assert_eq!(long.len(), 2560);
        run_test(&[
            test_case(b"t", b"t"),
            test_case(b"testing output\n", b"testing output\n"),
            test_case(b"testing error\n", b"testing error\n"),
            test_case(b"testing error1\n", b"testing error1\n"),
            test_case(b"testing output1\n", b"testing output1\n"),
            test_case(b"testing output2\n", b"testing output2\n"),
            test_case(b"testing output3\n", b"testing output3\n"),
            test_case(&long, &long),
            test_case(b"testing error2\n", b"testing error2\n"),
        ]);
    }

    #[test]
    fn split_utf8_character() {
        run_test(&[
            test_case(b"test1\xc2", b"test1"),
            test_case(b"\xb5test1", b"\xc2\xb5test1"),
        ]);
    }

    #[test]
    fn split_sole_utf8_character() {
        run_test(&[test_case(b"\xc2", b""), test_case(b"\xb5", b"\xc2\xb5")]);
    }

    #[test]
    fn split_utf8_character_length_3() {
        run_test(&[
            test_case(b"test3\xe2\x82", b"test3"),
            test_case(b"\xac", b"\xe2\x82\xac"),
        ]);
    }

    #[test]
    fn split_sole_utf8_character_three_ways() {
        run_test(&[
            test_case(b"\xe2", b""),
            test_case(b"\x82", b""),
            test_case(b"\xac", b"\xe2\x82\xac"),
        ]);
    }

    #[test]
    fn ends_with_three_byte_utf8_character() {
        run_test(&[test_case(b"test\xe2\x82\xac", b"test\xe2\x82\xac")]);
    }

    #[test]
    fn sole_three_byte_utf8_character() {
        run_test(&[test_case(b"\xe2\x82\xac", b"\xe2\x82\xac")]);
    }

    #[test]
    fn has_three_byte_utf8_character() {
        run_test(&[test_case(b"test\xe2\x82\xac_", b"test\xe2\x82\xac_")]);
    }

    #[test]
    fn multi_byte_utf8_char_null_terminated() {
        // The terminating 0 is sent, and it is reported with the character.
        run_test(&[test_case(b"test\xe2\x82\xac\0", b"test\xe2\x82\xac\0")]);
    }

    #[test]
    fn multiple_multi_byte_utf8_characters() {
        run_test(&[
            test_case(b"test\xe2\x82\xac\xc2", b"test\xe2\x82\xac"),
            test_case(b"\xb5", b"\xc2\xb5"),
        ]);
    }

    #[test]
    fn contains_invalid_utf8() {
        run_test(&[test_case(b"\xc2_", b"\xc2_")]);
    }

    #[test]
    fn invalid_utf8_series_of_trailing_bytes() {
        run_test(&[
            test_case(b"\x82\x82\x82", b"\x82\x82\x82"),
            test_case(b"\x82\x82\x82", b"\x82\x82\x82"),
        ]);
    }

    #[test]
    fn ends_with_invalid_utf8() {
        run_test(&[test_case(b"\xff", b"\xff")]);
    }

    #[test]
    fn four_byte_utf8() {
        run_test(&[
            test_case(b"\xf0\xa4\xad", b""),
            test_case(b"\xa2", b"\xf0\xa4\xad\xa2"),
        ]);
    }

    #[test]
    fn send_null() {
        run_test(&[test_case(b"\0", b"\0"), test_case(b"a\0", b"a\0")]);
    }

    #[test]
    fn exit_reported_at_end_of_file() {
        let pending = Rc::new(RefCell::new(VecDeque::new()));
        let reports: Reports = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&reports);
        let mut watcher = ProcessOutputWatcher::new(
            Box::new(FakeOutput {
                pending: Rc::clone(&pending),
            }),
            Box::new(move |output_type, output| {
                sink.borrow_mut().push((output_type, output));
            }),
        );
        watcher.start();
        // Nothing is left to read, so the read returns 0.
        assert!(!watcher.is_readable());
        watcher.on_output_can_read_without_blocking();
        assert_eq!(
            *reports.borrow(),
            vec![(ProcessOutputType::Exit, Vec::new())]
        );
        assert!(!watcher.is_watching());
    }
}
