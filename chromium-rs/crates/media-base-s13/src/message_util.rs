// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/midi/message_util.h` and `.cc`: helpers that classify MIDI
//! status and data bytes, and check the data that a page sends with
//! `MIDIOutput.send`.

use chromium_base::metrics::Histograms;

pub const SYS_EX_BYTE: u8 = 0xf0;
pub const END_OF_SYS_EX_BYTE: u8 = 0xf7;

pub const SYS_MESSAGE_BIT_MASK: u8 = 0xf0;
pub const SYS_MESSAGE_BIT_PATTERN: u8 = 0xf0;
pub const SYS_RT_MESSAGE_BIT_MASK: u8 = 0xf8;
pub const SYS_RT_MESSAGE_BIT_PATTERN: u8 = 0xf8;

/// The histogram of the size of each complete SysEx message, in bytes.
pub const SYS_EX_MESSAGE_SIZE_HISTOGRAM: &str = "Media.Midi.SysExMessageSizeUpTo1MB";

/// Returns the length of a MIDI message in bytes. Never returns 4 or greater.
/// Returns 0 if `status_byte` is:
/// - not a valid status byte, namely data byte.
/// - MIDI System Exclusive message.
/// - End of System Exclusive message.
/// - Reserved System Common Message (0xf4, 0xf5)
pub fn get_message_length(status_byte: u8) -> usize {
    match status_byte {
        0x00..=0x7f => 0,
        0x80..=0xbf => 3,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0 => 0,
        0xf1 => 2,
        0xf2 => 3,
        0xf3 => 2,
        // Reserved.
        0xf4 | 0xf5 => 0,
        0xf6 => 1,
        0xf7 => 0,
        // The system real time messages, 0xf8 to 0xff.
        0xf8..=0xff => 1,
    }
}

/// Checks if the specified byte is a valid data byte.
pub fn is_data_byte(data: u8) -> bool {
    (data & 0x80) == 0
}

/// Checks if the specified byte is a valid system real time message.
pub fn is_system_real_time_message(data: u8) -> bool {
    SYS_RT_MESSAGE_BIT_PATTERN <= data
}

/// Checks if the specified byte is a valid system message.
pub fn is_system_message(data: u8) -> bool {
    SYS_MESSAGE_BIT_PATTERN <= data
}

/// Checks if `data` fulfills the requirements of MidiOutput.send API that is
/// defined in the Web MIDI spec.
/// - `data` must be any number of complete MIDI messages (data abbreviation
///   called "running status" is disallowed).
/// - 1-byte MIDI realtime messages can be placed at any position of `data`.
///
/// A complete SysEx message records its size in
/// [`SYS_EX_MESSAGE_SIZE_HISTOGRAM`], as the C++ does.
pub fn is_valid_web_midi_data(data: &[u8], histograms: &Histograms) -> bool {
    let mut in_sysex = false;
    let mut sysex_start_offset: usize = 0;
    let mut waiting_data_length: usize = 0;
    for (i, &current) in data.iter().enumerate() {
        if is_system_real_time_message(current) {
            // Real time message can be placed at any point.
            continue;
        }
        if waiting_data_length > 0 {
            if !is_data_byte(current) {
                // Error: `current` should have been data byte.
                return false;
            }
            waiting_data_length -= 1;
            // Found data byte as expected.
            continue;
        }
        if in_sysex {
            if current == END_OF_SYS_EX_BYTE {
                in_sysex = false;
                let size = i.saturating_sub(sysex_start_offset) + 1;
                histograms.record(
                    SYS_EX_MESSAGE_SIZE_HISTOGRAM,
                    i64::try_from(size).unwrap_or(i64::MAX),
                );
            } else if !is_data_byte(current) {
                // Error: `current` should have been data byte.
                return false;
            }
            // Found data byte as expected.
            continue;
        }
        if current == SYS_EX_BYTE {
            in_sysex = true;
            sysex_start_offset = i;
            // Found SysEx.
            continue;
        }
        waiting_data_length = get_message_length(current);
        if waiting_data_length == 0 {
            // Error: `current` should have been a valid status byte.
            return false;
        }
        // Found status byte.
        waiting_data_length -= 1;
    }
    waiting_data_length == 0 && !in_sysex
}

#[cfg(test)]
mod tests {
    use super::*;

    const GM_ON: &[u8] = &[0xf0, 0x7e, 0x7f, 0x09, 0x01, 0xf7];
    const GS_ON: &[u8] = &[
        0xf0, 0x41, 0x10, 0x42, 0x12, 0x40, 0x00, 0x7f, 0x00, 0x41, 0xf7,
    ];
    const NOTE_ON: &[u8] = &[0x90, 0x3c, 0x7f];
    const NOTE_ON_WITH_RUNNING_STATUS: &[u8] = &[0x90, 0x3c, 0x7f, 0x3c, 0x7f, 0x3c, 0x7f];
    const NOTE_ON_WITH_REAL_TIME_CLOCK: &[u8] =
        &[0x90, 0xf8, 0x3c, 0x7f, 0x90, 0xf8, 0x3c, 0xf8, 0x7f, 0xf8];
    const GM_ON_WITH_REAL_TIME_CLOCK: &[u8] = &[0xf0, 0xf8, 0x7e, 0x7f, 0x09, 0x01, 0xf8, 0xf7];
    const SYSTEM_COMMON_MESSAGE_RESERVED1: &[u8] = &[0xf4];
    const SYSTEM_COMMON_MESSAGE_RESERVED2: &[u8] = &[0xf5];
    const SYSTEM_COMMON_MESSAGE_TUNE_REQUEST: &[u8] = &[0xf6];
    const CHANNEL_PRESSURE: &[u8] = &[0xd0, 0x01];
    const CHANNEL_PRESSURE_WITH_RUNNING_STATUS: &[u8] = &[0xd0, 0x01, 0x01, 0x01];
    const TIMING_CLOCK: &[u8] = &[0xf8];
    const BROKEN_DATA1: &[u8] = &[0x90];
    const BROKEN_DATA2: &[u8] = &[0xf7];
    const BROKEN_DATA3: &[u8] = &[0xf2, 0x00];
    const DATA_BYTE0: &[u8] = &[0x00];

    fn valid(data: &[u8]) -> bool {
        is_valid_web_midi_data(data, &Histograms::default())
    }

    #[test]
    fn get_message_length_test() {
        // Check basic functionality.
        assert_eq!(NOTE_ON.len(), get_message_length(NOTE_ON[0]));
        assert_eq!(
            CHANNEL_PRESSURE.len(),
            get_message_length(CHANNEL_PRESSURE[0])
        );
        assert_eq!(TIMING_CLOCK.len(), get_message_length(TIMING_CLOCK[0]));
        assert_eq!(
            SYSTEM_COMMON_MESSAGE_TUNE_REQUEST.len(),
            get_message_length(SYSTEM_COMMON_MESSAGE_TUNE_REQUEST[0])
        );

        // SysEx message should be mapped to 0-length.
        assert_eq!(0, get_message_length(GM_ON[0]));

        // Any reserved message should be mapped to 0-length.
        assert_eq!(0, get_message_length(SYSTEM_COMMON_MESSAGE_RESERVED1[0]));
        assert_eq!(0, get_message_length(SYSTEM_COMMON_MESSAGE_RESERVED2[0]));

        // Any data byte should be mapped to 0-length.
        assert_eq!(0, get_message_length(GM_ON[1]));
        assert_eq!(0, get_message_length(NOTE_ON[1]));
        assert_eq!(0, get_message_length(CHANNEL_PRESSURE[1]));
    }

    #[test]
    fn is_valid_web_midi_data_test() {
        // Test single event scenario.
        assert!(valid(GM_ON));
        assert!(valid(GS_ON));
        assert!(valid(NOTE_ON));
        assert!(valid(CHANNEL_PRESSURE));
        assert!(valid(TIMING_CLOCK));
        assert!(!valid(BROKEN_DATA1));
        assert!(!valid(BROKEN_DATA2));
        assert!(!valid(BROKEN_DATA3));
        assert!(!valid(DATA_BYTE0));

        // MIDI running status should be disallowed.
        assert!(!valid(NOTE_ON_WITH_RUNNING_STATUS));
        assert!(!valid(CHANNEL_PRESSURE_WITH_RUNNING_STATUS));

        // Multiple messages are allowed as long as each of them is complete.
        {
            let mut buffer: Vec<u8> = Vec::new();
            buffer.extend_from_slice(GM_ON);
            buffer.extend_from_slice(NOTE_ON);
            buffer.extend_from_slice(GS_ON);
            buffer.extend_from_slice(TIMING_CLOCK);
            buffer.extend_from_slice(NOTE_ON);
            assert!(valid(&buffer));
            buffer.extend_from_slice(BROKEN_DATA1);
            assert!(!valid(&buffer));
        }

        // MIDI realtime message can be placed at any position.
        assert!(valid(NOTE_ON_WITH_REAL_TIME_CLOCK));
        assert!(valid(GM_ON_WITH_REAL_TIME_CLOCK));
    }

    #[test]
    fn sysex_size_is_recorded() {
        let histograms = Histograms::default();
        assert!(is_valid_web_midi_data(GM_ON, &histograms));
        assert_eq!(histograms.samples(SYS_EX_MESSAGE_SIZE_HISTOGRAM), vec![6]);
        assert!(is_valid_web_midi_data(GS_ON, &histograms));
        assert_eq!(
            histograms.samples(SYS_EX_MESSAGE_SIZE_HISTOGRAM),
            vec![6, 11]
        );
        // A message that is not complete records nothing.
        assert!(!is_valid_web_midi_data(&GM_ON[..5], &histograms));
        assert_eq!(histograms.total(SYS_EX_MESSAGE_SIZE_HISTOGRAM), 2);
    }
}
