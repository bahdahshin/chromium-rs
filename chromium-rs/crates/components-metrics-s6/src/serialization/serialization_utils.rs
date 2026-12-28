// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/serialization/serialization_utils.{h,cc}`.
//!
//! Messages are stored in a file as a 4-byte length in native byte order,
//! then the sample. The length counts itself. The file is locked with
//! `flock` while it is written or read.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use chromium_base::metrics::Histograms;
use components_leveldb_proto_s3::metric_sample::MetricSample;

/// `SerializationUtils::kMaxMessagesPerRead`: the most samples one read adds.
pub const MAX_MESSAGES_PER_READ: usize = 100_000;

/// `SerializationUtils::kMessageMaxLength`: the longest message, including its
/// 4-byte length field.
pub const MESSAGE_MAX_LENGTH: usize = 1024;

/// `READ_WRITE_ALL_FILE_FLAGS`: `S_IRUSR | S_IWUSR | S_IRGRP | S_IWGRP |
/// S_IROTH | S_IWOTH`.
const READ_WRITE_ALL_FILE_MODE: u32 = 0o666;

/// The length field of a message, `sizeof(uint32_t)`.
const MESSAGE_HEADER_SIZE: usize = 4;

/// Whether `byte` is in `base::kWhitespaceASCII`.
fn is_whitespace_ascii(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// Removes the ASCII whitespace around a part of a message, as
/// `base::TRIM_WHITESPACE` does for a byte string.
fn trim_whitespace(part: &[u8]) -> &[u8] {
    let Some(start) = part.iter().position(|byte| !is_whitespace_ascii(byte)) else {
        return &[];
    };
    let end = part
        .iter()
        .rposition(|byte| !is_whitespace_ascii(byte))
        .map_or(part.len(), |last| last + 1);
    &part[start..end]
}

/// Reads one message from `file`. Returns `false` at the end of the file, and
/// on an error. A message that is too long is skipped, and gives an empty
/// message and `true`.
fn read_message(file: &mut File, message: &mut Vec<u8>) -> bool {
    message.clear();
    let mut header = [0_u8; MESSAGE_HEADER_SIZE];
    // The file containing the metrics does not leave the device, so the writer
    // and the reader have the same byte order.
    let result = match file.read(&mut header) {
        Ok(result) => result,
        Err(_) => return false,
    };
    if result == 0 {
        // A normal end of file.
        return false;
    }
    if result < MESSAGE_HEADER_SIZE {
        return false;
    }
    let encoded_size = u32::from_ne_bytes(header);
    // MESSAGE_MAX_LENGTH applies to the whole message: the length field and the
    // content.
    let mut message_size = encoded_size as usize;
    if message_size > MESSAGE_MAX_LENGTH {
        // Skip the body. A badly formatted message is treated as an empty sample.
        let skip = match i64::try_from(message_size - MESSAGE_HEADER_SIZE) {
            Ok(skip) => skip,
            Err(_) => return false,
        };
        if file.seek(SeekFrom::Current(skip)).is_err() {
            return false;
        }
        return true;
    }
    if message_size < MESSAGE_HEADER_SIZE {
        return false;
    }
    // The message size includes its own length field.
    message_size -= MESSAGE_HEADER_SIZE;
    // `message_size` is at most MESSAGE_MAX_LENGTH - 4 here, so the buffer is
    // bounded by the constant and not by the file.
    message.resize(message_size, 0);
    if file.read_exact(message).is_err() {
        message.clear();
        return false;
    }
    true
}

/// Reads all the messages in a file, then truncates it or deletes it. The
/// file is locked while it is read.
fn read_and_truncate_or_delete_metrics_from_file(
    filename: &Path,
    delete_file: bool,
    metrics: &mut Vec<MetricSample>,
    histograms: &Histograms,
) {
    let metadata = match fs::metadata(filename) {
        Ok(metadata) => metadata,
        Err(error) => {
            // A file that does not exist means that nothing has been written
            // yet. Any other error is reported by the caller as a failure, and
            // the metrics are left as they are.
            if error.kind() != ErrorKind::NotFound {
                // DPLOG(ERROR) "bad metrics file stat".
            }
            return;
        }
    };
    if metadata.len() == 0 {
        // Also nothing to collect.
        return;
    }

    // Only need to read and write if we are truncating.
    let mut options = OpenOptions::new();
    options.read(true).write(!delete_file);
    let mut file = match options.open(filename) {
        Ok(file) => file,
        Err(_) => {
            // DPLOG(ERROR) "cannot open".
            return;
        }
    };
    if file.lock().is_err() {
        // DPLOG(ERROR) "cannot lock".
        return;
    }

    // This processes all messages in the log. When all messages are read and
    // processed, or an error occurs, or we have read so many that the buffer is
    // at risk of overflowing, the file is deleted or truncated to zero size,
    // according to `delete_file`. Once the limit is reached, messages are read
    // but not added, to avoid memory overflow.
    let mut message = Vec::new();
    while metrics.len() < MAX_MESSAGES_PER_READ {
        if !read_message(&mut file, &mut message) {
            break;
        }
        if let Some(sample) = parse_sample(&message) {
            metrics.push(*sample);
        }
    }
    // `base::UmaHistogramCustomCounts("Platform.ExternalMetrics.SamplesRead")`.
    histograms.record("Platform.ExternalMetrics.SamplesRead", metrics.len() as i64);

    if delete_file {
        if fs::remove_file(filename).is_err() {
            // DPLOG(ERROR) "error deleting metrics log".
        }
    } else if file.set_len(0).is_err() {
        // DPLOG(ERROR) "error truncating metrics log".
    }
    if file.unlock().is_err() {
        // DPLOG(ERROR) "error unlocking metrics log".
    }
}

/// `SerializationUtils::ParseSample`: parses one message, which has the form
/// `type\0value\0`. Returns `None` for an empty message, a message with the
/// wrong number of parts, an unknown type, or a value that does not parse.
pub fn parse_sample(sample: &[u8]) -> Option<Box<MetricSample>> {
    if sample.is_empty() {
        return None;
    }
    // Two NUL-terminated strings make three parts, the last one empty.
    // SPLIT_WANT_ALL keeps the empty parts.
    let parts: Vec<&[u8]> = sample.split(|&b| b == 0).map(trim_whitespace).collect();
    let [name, value, _] = parts.as_slice() else {
        return None;
    };
    if name.eq_ignore_ascii_case(b"crash") {
        return MetricSample::parse_crash(value);
    }
    if name.eq_ignore_ascii_case(b"histogram") {
        return MetricSample::parse_histogram(value);
    }
    if name.eq_ignore_ascii_case(b"linearhistogram") {
        return MetricSample::parse_linear_histogram(value);
    }
    if name.eq_ignore_ascii_case(b"sparsehistogram") {
        return MetricSample::parse_sparse_histogram(value);
    }
    if name.eq_ignore_ascii_case(b"useraction") {
        return MetricSample::parse_user_action(value);
    }
    None
}

/// `SerializationUtils::ReadAndTruncateMetricsFromFile`.
pub fn read_and_truncate_metrics_from_file(
    filename: &Path,
    metrics: &mut Vec<MetricSample>,
    histograms: &Histograms,
) {
    read_and_truncate_or_delete_metrics_from_file(filename, false, metrics, histograms);
}

/// `SerializationUtils::ReadAndDeleteMetricsFromFile`.
pub fn read_and_delete_metrics_from_file(
    filename: &Path,
    metrics: &mut Vec<MetricSample>,
    histograms: &Histograms,
) {
    read_and_truncate_or_delete_metrics_from_file(filename, true, metrics, histograms);
}

/// `SerializationUtils::WriteMetricToFile`: appends one sample to the file,
/// creating it with mode 0666 if it does not exist. Returns `false` for an
/// invalid sample, a message that is too long, or an I/O error.
pub fn write_metric_to_file(sample: &MetricSample, filename: &Path) -> bool {
    if !sample.is_valid() {
        return false;
    }
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(READ_WRITE_ALL_FILE_MODE)
        .open(filename);
    let mut file = match file {
        Ok(file) => file,
        Err(_) => {
            // DPLOG(ERROR) "error opening the file".
            return false;
        }
    };
    // The C++ ignores the result of fchmod.
    let _ = file.set_permissions(Permissions::from_mode(READ_WRITE_ALL_FILE_MODE));

    // Lock the file so that no other process truncates it underneath us. The
    // lock is released when the file is closed, which happens after the write.
    if file.lock().is_err() {
        // DPLOG(ERROR) "error locking".
        return false;
    }

    let msg = sample.to_serialized();
    let Some(size) = msg
        .len()
        .checked_add(MESSAGE_HEADER_SIZE)
        .filter(|&size| size <= MESSAGE_MAX_LENGTH)
    else {
        // DPLOG(ERROR) "cannot write message: too long".
        let _ = file.unlock();
        return false;
    };

    // The file is read only by programs on the same device, so the byte order
    // is not checked.
    let Ok(encoded_size) = u32::try_from(size) else {
        let _ = file.unlock();
        return false;
    };
    if file.write_all(&encoded_size.to_ne_bytes()).is_err() {
        // DPLOG(ERROR) "error writing message length".
        let _ = file.unlock();
        return false;
    }
    if file.write_all(&msg).is_err() {
        // DPLOG(ERROR) "error writing message".
        let _ = file.unlock();
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use components_leveldb_proto_s3::metric_sample::MetricSample;

    use super::*;

    /// A file in the temporary directory that is removed when dropped. Each
    /// test has its own name, so that the tests can run in parallel.
    struct TestFile {
        path: PathBuf,
    }

    impl TestFile {
        fn new(test_name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "components-metrics-s6-serialization-{}-{test_name}",
                std::process::id()
            ));
            let _ = fs::remove_file(&path);
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn size(&self) -> Option<u64> {
            fs::metadata(&self.path).ok().map(|m| m.len())
        }

        fn exists(&self) -> bool {
            self.path.exists()
        }
    }

    impl Drop for TestFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn test_serialization(sample: &MetricSample) {
        let serialized = sample.to_serialized();
        assert_eq!(Some(&0), serialized.last());
        let deserialized = parse_sample(&serialized).expect("sample should parse");
        assert!(sample.is_equal(&deserialized));
    }

    #[test]
    fn crash_serialize_test() {
        // Should work with both 1 and non-1 values.
        test_serialization(&MetricSample::crash_sample(b"test", 1));
        test_serialization(&MetricSample::crash_sample(b"test", 10));
    }

    #[test]
    fn histogram_serialize_test() {
        test_serialization(&MetricSample::histogram_sample(
            b"myhist", 13, 1, 100, 10, 1,
        ));
        test_serialization(&MetricSample::histogram_sample(
            b"myhist", 13, 1, 100, 10, 2,
        ));
    }

    #[test]
    fn linear_serialize_test() {
        test_serialization(&MetricSample::linear_histogram_sample(
            b"linearhist",
            12,
            30,
            1,
        ));
        test_serialization(&MetricSample::linear_histogram_sample(
            b"linearhist",
            12,
            30,
            10,
        ));
    }

    #[test]
    fn sparse_serialize_test() {
        test_serialization(&MetricSample::sparse_histogram_sample(b"mysparse", 30, 1));
        test_serialization(&MetricSample::sparse_histogram_sample(b"mysparse", 30, 10));
    }

    #[test]
    fn user_action_serialize_test() {
        test_serialization(&MetricSample::user_action_sample(b"myaction", 1));
        test_serialization(&MetricSample::user_action_sample(b"myaction", 10));
    }

    #[test]
    fn invalid_crash_serialize() {
        // No name.
        assert!(MetricSample::parse_crash(b"").is_none());
        // Empty name.
        assert!(MetricSample::parse_crash(b" ").is_none());
        // num_samples is not a number.
        assert!(MetricSample::parse_crash(b"kernel asdf").is_none());
        // Too many numbers.
        assert!(MetricSample::parse_crash(b"kernel 1 2").is_none());
        // Negative num_samples.
        assert!(MetricSample::parse_crash(b"kernel -1").is_none());
    }

    #[test]
    fn invalid_histogram_sample() {
        // Too few parts.
        assert!(MetricSample::parse_histogram(b"hist 1 2 3").is_none());
        // Too many parts.
        assert!(MetricSample::parse_histogram(b"hist 1 2 3 4 5 6").is_none());
        // Empty hist name.
        assert!(MetricSample::parse_histogram(b" 1 2 3 4 5").is_none());
        // sample is not a number.
        assert!(MetricSample::parse_histogram(b"hist a 2 3 4 5").is_none());
        // min is not a number.
        assert!(MetricSample::parse_histogram(b"hist 1 a 3 4 5").is_none());
        // max is not a number.
        assert!(MetricSample::parse_histogram(b"hist 1 2 a 4 5").is_none());
        // buckets is not a number.
        assert!(MetricSample::parse_histogram(b"hist 1 2 3 a 5").is_none());
        // num_samples is not a number.
        assert!(MetricSample::parse_histogram(b"hist 1 2 3 4 a").is_none());
        // Negative num_samples.
        assert!(MetricSample::parse_histogram(b"hist 1 2 3 4 -1").is_none());
    }

    #[test]
    fn invalid_sparse_histogram_sample() {
        // Too few fields.
        assert!(MetricSample::parse_sparse_histogram(b"name").is_none());
        // Too many fields.
        assert!(MetricSample::parse_sparse_histogram(b"name 1 2 3").is_none());
        // No name.
        assert!(MetricSample::parse_sparse_histogram(b" 1 2").is_none());
        // Invalid sample.
        assert!(MetricSample::parse_sparse_histogram(b"name a 2").is_none());
        // Invalid num_samples.
        assert!(MetricSample::parse_sparse_histogram(b"name 1 a").is_none());
        // Negative num_samples.
        assert!(MetricSample::parse_sparse_histogram(b"name 1 -1").is_none());
    }

    #[test]
    fn invalid_linear_histogram_sample() {
        // Too few fields.
        assert!(MetricSample::parse_linear_histogram(b"name 1").is_none());
        // Too many fields.
        assert!(MetricSample::parse_linear_histogram(b"name 1 2 3 4").is_none());
        // No name.
        assert!(MetricSample::parse_linear_histogram(b" 1 2 3").is_none());
        // Invalid sample.
        assert!(MetricSample::parse_linear_histogram(b"name a 2 3").is_none());
        // Invalid max.
        assert!(MetricSample::parse_linear_histogram(b"name 1 a 3").is_none());
        // Invalid num_samples.
        assert!(MetricSample::parse_linear_histogram(b"name 1 2 a").is_none());
        // Negative num_samples.
        assert!(MetricSample::parse_linear_histogram(b"name 1 2 -1").is_none());
    }

    #[test]
    fn invalid_user_action() {
        // Too few fields.
        assert!(MetricSample::parse_user_action(b"").is_none());
        // Too many fields.
        assert!(MetricSample::parse_user_action(b"name 1 2").is_none());
        // No name.
        assert!(MetricSample::parse_user_action(b" 1").is_none());
        // Invalid num_samples.
        assert!(MetricSample::parse_user_action(b"name a").is_none());
        // Negative num_samples.
        assert!(MetricSample::parse_user_action(b"name -1").is_none());
    }

    #[test]
    fn illegal_name_are_filtered_test() {
        let file = TestFile::new("illegal_names");
        let sample1 = MetricSample::sparse_histogram_sample(b"no space", 10, 1);
        let sample2 = MetricSample::linear_histogram_sample(b"here\0bhe", 1, 3, 2);
        assert!(!write_metric_to_file(&sample1, file.path()));
        assert!(!write_metric_to_file(&sample2, file.path()));
        assert!(!file.exists());
    }

    #[test]
    fn bad_input_is_caught_test() {
        let input = b"sparsehistogram\0name foo\x001";
        assert!(MetricSample::parse_sparse_histogram(input).is_none());
    }

    #[test]
    fn message_separated_by_zero() {
        let file = TestFile::new("separated_by_zero");
        let crash = MetricSample::crash_sample(b"mycrash", 10);
        write_metric_to_file(&crash, file.path());
        // 4 bytes for the size, 5 bytes for crash, 1 byte for \0, 7 bytes for
        // mycrash, 3 bytes for " 10", 1 byte for \0: a total of 21.
        assert_eq!(Some(21), file.size());
    }

    #[test]
    fn messages_too_long_are_discarded_test() {
        let file = TestFile::new("too_long");
        // If the name is MESSAGE_MAX_LENGTH long, the message is too long once
        // the extra characters of the sample are added.
        let name = vec![b'c'; MESSAGE_MAX_LENGTH];
        let crash = MetricSample::crash_sample(&name, 10);
        assert!(!write_metric_to_file(&crash, file.path()));
        assert_eq!(Some(0), file.size());
    }

    #[test]
    fn read_long_message_test() {
        let file = TestFile::new("read_long_message");
        let message = vec![b'c'; MESSAGE_MAX_LENGTH + 1];
        let message_size = (message.len() + 4) as i32;
        {
            let mut out = OpenOptions::new()
                .create(true)
                .append(true)
                .open(file.path())
                .expect("open");
            out.write_all(&message_size.to_ne_bytes()).expect("write");
            out.write_all(&message).expect("write");
        }
        let crash = MetricSample::crash_sample(b"test", 10);
        write_metric_to_file(&crash, file.path());

        let mut samples = Vec::new();
        read_and_truncate_metrics_from_file(file.path(), &mut samples, &Histograms::default());
        assert_eq!(1, samples.len());
        assert!(crash.is_equal(&samples[0]));
    }

    #[test]
    fn negative_length_test() {
        // This input is specifically constructed to yield a single crash sample
        // when parsed by a buggy version of the code, but it fails to parse and
        // yields no samples when parsed by a correct implementation.
        let input: [u8; 24] = [
            // Length indicating that the next length field is the negative one
            // below. This sample is invalid as it contains more than three null
            // bytes.
            0x14, 0x00, 0x00, 0x00, // Encoding of a valid crash sample.
            0x0c, 0x00, 0x00, 0x00, 0x63, 0x72, 0x61, 0x73, 0x68, 0x00, 0x61, 0x00,
            // Invalid sample that jumps past the negative length bytes below.
            0x08, 0x00, 0x00, 0x00,
            // This is -16 in two's complement, pointing to the valid crash
            // sample before.
            0xf0, 0xff, 0xff, 0xff,
        ];
        let file = TestFile::new("negative_length");
        fs::write(file.path(), input).expect("write");
        let mut samples = Vec::new();
        read_and_truncate_metrics_from_file(file.path(), &mut samples, &Histograms::default());
        assert_eq!(0, samples.len());
    }

    #[test]
    fn write_read_test_truncate_file() {
        let file = TestFile::new("truncate");
        let hist = MetricSample::histogram_sample(b"myhist", 1, 2, 3, 4, 5);
        let crash = MetricSample::crash_sample(b"mycrash", 10);
        let lhist = MetricSample::linear_histogram_sample(b"linear", 1, 10, 10);
        let shist = MetricSample::sparse_histogram_sample(b"mysparse", 30, 10);
        let action = MetricSample::user_action_sample(b"myaction", 1);
        for sample in [&hist, &crash, &lhist, &shist, &action] {
            write_metric_to_file(sample, file.path());
        }

        let mut vect = Vec::new();
        read_and_truncate_metrics_from_file(file.path(), &mut vect, &Histograms::default());
        // Should *not* have an entry for each repeated sample.
        assert_eq!(5, vect.len());
        assert!(hist.is_equal(&vect[0]));
        assert!(crash.is_equal(&vect[1]));
        assert!(lhist.is_equal(&vect[2]));
        assert!(shist.is_equal(&vect[3]));
        assert!(action.is_equal(&vect[4]));
        assert_eq!(Some(0), file.size());
    }

    #[test]
    fn write_read_test_delete_file() {
        let file = TestFile::new("delete");
        let hist = MetricSample::histogram_sample(b"myhist", 1, 2, 3, 4, 5);
        let crash = MetricSample::crash_sample(b"mycrash", 10);
        let lhist = MetricSample::linear_histogram_sample(b"linear", 1, 10, 10);
        let shist = MetricSample::sparse_histogram_sample(b"mysparse", 30, 10);
        let action = MetricSample::user_action_sample(b"myaction", 1);
        for sample in [&hist, &crash, &lhist, &shist, &action] {
            write_metric_to_file(sample, file.path());
        }

        let mut vect = Vec::new();
        read_and_delete_metrics_from_file(file.path(), &mut vect, &Histograms::default());
        // Should *not* have an entry for each repeated sample.
        assert_eq!(5, vect.len());
        assert!(hist.is_equal(&vect[0]));
        assert!(crash.is_equal(&vect[1]));
        assert!(lhist.is_equal(&vect[2]));
        assert!(shist.is_equal(&vect[3]));
        assert!(action.is_equal(&vect[4]));
        assert!(!file.exists());
    }

    #[test]
    fn too_many_messages_test() {
        let file = TestFile::new("too_many");
        let hist = MetricSample::histogram_sample(b"myhist", 1, 2, 3, 4, 5);
        let discarded_samples = 50_000;
        for _ in 0..(MAX_MESSAGES_PER_READ + discarded_samples) {
            write_metric_to_file(&hist, file.path());
        }

        let mut vect = Vec::new();
        let histograms = Histograms::default();
        read_and_truncate_metrics_from_file(file.path(), &mut vect, &histograms);
        assert_eq!(MAX_MESSAGES_PER_READ, vect.len());
        for sample in &vect {
            assert!(hist.is_equal(sample));
        }
        assert_eq!(Some(0), file.size());
        assert_eq!(
            vec![MAX_MESSAGES_PER_READ as i64],
            histograms.samples("Platform.ExternalMetrics.SamplesRead")
        );
    }

    #[test]
    fn read_empty_file() {
        let file = TestFile::new("empty");
        fs::write(file.path(), b"").expect("create");
        let mut vect = Vec::new();
        read_and_truncate_metrics_from_file(file.path(), &mut vect, &Histograms::default());
        assert!(vect.is_empty());
    }

    #[test]
    fn read_non_existent_file() {
        let file = TestFile::new("non_existent");
        let histograms = Histograms::default();
        let mut vect = Vec::new();
        read_and_truncate_metrics_from_file(file.path(), &mut vect, &histograms);
        assert!(vect.is_empty());
        assert_eq!(0, histograms.total("Platform.ExternalMetrics.SamplesRead"));
    }

    /// Only the six ASCII whitespace characters are trimmed.
    #[test]
    fn trims_ascii_whitespace_only() {
        assert_eq!(trim_whitespace(b" \t\n\x0b\x0c\rcrash\x0b "), b"crash");
        assert_eq!(trim_whitespace(b" \x0b"), b"");
        let no_break_space = "\u{a0}crash".as_bytes();
        assert_eq!(trim_whitespace(no_break_space), no_break_space);
        assert!(parse_sample(b"\x0bcrash\0value\0").is_some());
        assert!(parse_sample("\u{a0}crash\0value\0".as_bytes()).is_none());
    }

    #[test]
    fn parse_invalid_type() {
        // Parsing of an invalid sample type fails.
        assert!(parse_sample(b"not_a_type\0value\0").is_none());
    }
}
