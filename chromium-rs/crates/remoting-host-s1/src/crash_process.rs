// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Crashes the host process on request. Ports `remoting/host/crash_process.{h,cc}`.

use remoting_base_s1::loggable::Location;

/// The C++ message is formatted into a buffer of 1024 bytes, which keeps 1023.
const MESSAGE_BYTES: usize = 1023;

/// `CrashProcess(const base::Location&)`. A Rust `Location` has no function
/// name, so the caller gives it.
///
/// # Panics
///
/// Always. See [`crash_process`].
pub fn crash_process_location(location: &Location, function_name: &str) -> ! {
    crash_process(
        function_name,
        location.file_name(),
        location.line_number() as i32,
    )
}

/// `CrashProcess(function_name, file_name, line_number)`. The C++ stops the
/// process with `NOTREACHED()`. This port panics with the same message:
/// "Requested by FUNCTION at FILE, line LINE.", cut to 1023 bytes at a
/// character boundary. A cut that would split a UTF-8 sequence moves back to
/// the start of that sequence, so the message can be up to three bytes short.
///
/// # Panics
///
/// Always.
pub fn crash_process(function_name: &str, file_name: &str, line_number: i32) -> ! {
    let message = format!("Requested by {function_name} at {file_name}, line {line_number}.");
    let message = truncate_to_bytes(&message, MESSAGE_BYTES);
    panic!("{message}");
}

/// The longest prefix of `text` that is at most `max_bytes` long and ends on a
/// character boundary.
fn truncate_to_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_keeps_characters_whole() {
        assert_eq!(truncate_to_bytes("abc", 5), "abc");
        assert_eq!(truncate_to_bytes("abc", 2), "ab");
        // "é" takes two bytes, so a cut at byte 1 moves back to 0.
        assert_eq!(truncate_to_bytes("é", 1), "");
        assert_eq!(truncate_to_bytes("aé", 2), "a");
    }

    #[test]
    #[should_panic(expected = "Requested by Func at file.cc, line 12.")]
    fn crash_panics_with_the_message() {
        crash_process("Func", "file.cc", 12);
    }

    #[test]
    #[should_panic(expected = "Requested by F at f.cc, line 3.")]
    fn crash_with_location_panics_with_the_message() {
        crash_process_location(&Location::new("f.cc", 3), "F");
    }
}
