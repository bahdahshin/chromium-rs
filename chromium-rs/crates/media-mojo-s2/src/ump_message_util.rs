// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Universal MIDI Packet (UMP) conversion, `media/midi/ump_message_util.cc`.
//!
//! A UMP is one to four 32-bit words. Word 0 holds the message type in bits
//! 28 to 31 and the group in bits 24 to 27.

use chromium_base::time::TimeTicks;

// UMP message type (MT) constants (4-bit).
const UMP_MSG_TYPE_UTILITY: u8 = 0x0;
const UMP_MSG_TYPE_SYSTEM: u8 = 0x1;
const UMP_MSG_TYPE_MIDI1_CHANNEL_VOICE: u8 = 0x2;
const UMP_MSG_TYPE_SYSEX7: u8 = 0x3;
const UMP_MSG_TYPE_MIDI2_CHANNEL_VOICE: u8 = 0x4;
const UMP_MSG_TYPE_SYSEX8: u8 = 0x5;
const UMP_MSG_TYPE_FLEX_DATA: u8 = 0xD;
const UMP_MSG_TYPE_STREAM: u8 = 0xF;

// UMP SysEx7 status constants (4-bit).
const UMP_SYSEX_STATUS_COMPLETE: u8 = 0x0;
const UMP_SYSEX_STATUS_START: u8 = 0x1;
const UMP_SYSEX_STATUS_CONTINUE: u8 = 0x2;
const UMP_SYSEX_STATUS_END: u8 = 0x3;

// Bit shifts and masks for UMP parsing and construction.
const UMP_MESSAGE_TYPE_SHIFT: u32 = 28;
const UMP_MESSAGE_TYPE_MASK: u32 = 0x0F;
const UMP_GROUP_SHIFT: u32 = 24;
const UMP_GROUP_MASK: u32 = 0x0F;

// MT=1 (System) and MT=2 (MIDI 1.0) shifts and masks.
const UMP_STATUS_SHIFT: u32 = 16;
const UMP_STATUS_MASK: u32 = 0xFF;
const UMP_DATA1_SHIFT: u32 = 8;
const UMP_DATA1_MASK: u32 = 0xFF;
const UMP_DATA2_SHIFT: u32 = 0;
const UMP_DATA2_MASK: u32 = 0xFF;

// MT=3 (SysEx7) shifts and masks.
const UMP_SYSEX_STATUS_SHIFT: u32 = 20;
const UMP_SYSEX_STATUS_MASK: u32 = 0x0F;
const UMP_SYSEX_SIZE_SHIFT: u32 = 16;
const UMP_SYSEX_SIZE_MASK: u32 = 0x0F;

// SysEx7 word 1 byte shifts (all bytes are 8-bit).
const UMP_SYSEX_BYTE3_SHIFT: u32 = 24;
const UMP_SYSEX_BYTE4_SHIFT: u32 = 16;
const UMP_SYSEX_BYTE5_SHIFT: u32 = 8;
const UMP_SYSEX_BYTE6_SHIFT: u32 = 0;

/// `midi::MidiMessage`: a parsed legacy MIDI message.
///
/// `data` points into the buffer that was parsed. `reconstructed_data` holds
/// the bytes of a message that had real-time messages removed from it. It is
/// filled only when the message needed that reconstruction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiMessage<'a> {
    pub is_sysex: bool,
    pub data: &'a [u8],
    pub reconstructed_data: Vec<u8>,
}

impl<'a> MidiMessage<'a> {
    /// A message that is a view of the parsed buffer.
    fn borrowed(is_sysex: bool, data: &'a [u8]) -> Self {
        Self {
            is_sysex,
            data,
            reconstructed_data: Vec::new(),
        }
    }

    /// A message that owns its reconstructed bytes.
    fn reconstructed(is_sysex: bool, reconstructed_data: Vec<u8>) -> Self {
        Self {
            is_sysex,
            data: &[],
            reconstructed_data,
        }
    }

    /// `MidiMessage::GetData`: the reconstructed bytes if there are any,
    /// otherwise the bytes of the buffer.
    pub fn get_data(&self) -> &[u8] {
        if self.reconstructed_data.is_empty() {
            self.data
        } else {
            &self.reconstructed_data
        }
    }
}

/// The bytes `start..end` of `data`, or nothing if that range is not in
/// `data`. Every caller passes a range that lies inside `data`.
fn range(data: &[u8], start: usize, end: usize) -> &[u8] {
    data.get(start..end).unwrap_or(&[])
}

/// Returns the UMP message type (0-15) from the first word of a UMP.
pub fn get_ump_message_type(first_word: u32) -> u8 {
    ((first_word >> UMP_MESSAGE_TYPE_SHIFT) & UMP_MESSAGE_TYPE_MASK) as u8
}

/// Returns the UMP group (0-15) from the first word of a UMP.
pub fn get_ump_group(first_word: u32) -> u8 {
    ((first_word >> UMP_GROUP_SHIFT) & UMP_GROUP_MASK) as u8
}

/// Returns the length of the UMP in 32-bit words, based on its message type.
/// Returns 0 for invalid or unsupported message types.
pub fn get_ump_length_in_words(first_word: u32) -> usize {
    match get_ump_message_type(first_word) {
        UMP_MSG_TYPE_UTILITY | UMP_MSG_TYPE_SYSTEM | UMP_MSG_TYPE_MIDI1_CHANNEL_VOICE => 1,
        UMP_MSG_TYPE_SYSEX7 | UMP_MSG_TYPE_MIDI2_CHANNEL_VOICE => 2,
        UMP_MSG_TYPE_SYSEX8 | UMP_MSG_TYPE_FLEX_DATA | UMP_MSG_TYPE_STREAM => 4,
        // Other types are reserved or undefined.
        _ => 0,
    }
}

/// Parses a legacy MIDI 1.0 byte stream into individual MIDI messages.
///
/// Real-time messages (0xF8 and above) may interleave with any message. They
/// are returned as messages of their own, and are removed from the SysEx or
/// channel message that they interrupted.
pub fn parse_midi_messages(data: &[u8]) -> Vec<MidiMessage<'_>> {
    let mut messages = Vec::new();
    let mut index = 0usize;

    let mut in_sysex_message = false;
    let mut sysex_message_start = 0usize;
    let mut sysex_message_has_realtime_message = false;
    let mut active_sysex_message_reconstructed: Vec<u8> = Vec::new();

    let mut in_channel_message = false;
    let mut channel_message_start = 0usize;
    let mut channel_message_has_realtime_message = false;
    let mut active_channel_message_reconstructed: Vec<u8> = Vec::new();
    let mut expected_channel_message_length = 0usize;

    while let Some(&status) = data.get(index) {
        if status < 0x80 {
            if in_sysex_message {
                if sysex_message_has_realtime_message {
                    active_sysex_message_reconstructed.push(status);
                }
            } else if in_channel_message {
                if channel_message_has_realtime_message {
                    active_channel_message_reconstructed.push(status);
                }
                let current_len = if channel_message_has_realtime_message {
                    active_channel_message_reconstructed.len()
                } else {
                    (index + 1).saturating_sub(channel_message_start)
                };
                if current_len == expected_channel_message_length {
                    if channel_message_has_realtime_message {
                        messages.push(MidiMessage::reconstructed(
                            false,
                            std::mem::take(&mut active_channel_message_reconstructed),
                        ));
                    } else {
                        messages.push(MidiMessage::borrowed(
                            false,
                            range(
                                data,
                                channel_message_start,
                                channel_message_start + expected_channel_message_length,
                            ),
                        ));
                    }
                    in_channel_message = false;
                }
            }
            index += 1;
            continue;
        }

        if status >= 0xF8 {
            // Real-time message (1 byte). It can interleave anywhere.
            messages.push(MidiMessage::borrowed(false, range(data, index, index + 1)));
            if in_sysex_message {
                if !sysex_message_has_realtime_message {
                    sysex_message_has_realtime_message = true;
                    active_sysex_message_reconstructed =
                        range(data, sysex_message_start, index).to_vec();
                }
            } else if in_channel_message && !channel_message_has_realtime_message {
                channel_message_has_realtime_message = true;
                active_channel_message_reconstructed =
                    range(data, channel_message_start, index).to_vec();
            }
            index += 1;
            continue;
        }

        // Non-real-time status byte.
        if status == 0xF0 {
            if in_sysex_message {
                // Unclosed SysEx. Flush the current one (without F0).
                if sysex_message_has_realtime_message {
                    messages.push(MidiMessage::reconstructed(
                        true,
                        std::mem::take(&mut active_sysex_message_reconstructed),
                    ));
                } else {
                    messages.push(MidiMessage::borrowed(
                        true,
                        range(data, sysex_message_start, index),
                    ));
                }
            }
            if in_channel_message {
                active_channel_message_reconstructed.clear();
                in_channel_message = false;
            }
            in_sysex_message = true;
            sysex_message_start = index;
            sysex_message_has_realtime_message = false;
            index += 1;
        } else if status == 0xF7 {
            if in_sysex_message {
                // Normal SysEx termination.
                if sysex_message_has_realtime_message {
                    active_sysex_message_reconstructed.push(status);
                    messages.push(MidiMessage::reconstructed(
                        true,
                        std::mem::take(&mut active_sysex_message_reconstructed),
                    ));
                } else {
                    messages.push(MidiMessage::borrowed(
                        true,
                        range(data, sysex_message_start, index + 1),
                    ));
                }
                in_sysex_message = false;
            }
            if in_channel_message {
                active_channel_message_reconstructed.clear();
                in_channel_message = false;
            }
            index += 1;
        } else {
            // Interrupt or terminate an active SysEx or channel message.
            if in_sysex_message {
                if sysex_message_has_realtime_message {
                    messages.push(MidiMessage::reconstructed(
                        true,
                        std::mem::take(&mut active_sysex_message_reconstructed),
                    ));
                } else {
                    messages.push(MidiMessage::borrowed(
                        true,
                        range(data, sysex_message_start, index),
                    ));
                }
                in_sysex_message = false;
            }
            if in_channel_message {
                active_channel_message_reconstructed.clear();
                in_channel_message = false;
            }
            // Start of a channel voice or system common message.
            let status_type = status & 0xF0;
            let len =
                if status_type == 0xC0 || status_type == 0xD0 || status == 0xF1 || status == 0xF3 {
                    2
                } else if (0x80..=0xEF).contains(&status_type) || status == 0xF2 {
                    3
                } else if status == 0xF6 {
                    1
                } else {
                    0
                };

            if len == 1 {
                messages.push(MidiMessage::borrowed(false, range(data, index, index + 1)));
            } else if len > 1 {
                in_channel_message = true;
                channel_message_start = index;
                channel_message_has_realtime_message = false;
                expected_channel_message_length = len;
            }
            index += 1;
        }
    }

    if in_sysex_message {
        if sysex_message_has_realtime_message {
            if !active_sysex_message_reconstructed.is_empty() {
                messages.push(MidiMessage::reconstructed(
                    true,
                    std::mem::take(&mut active_sysex_message_reconstructed),
                ));
            }
        } else {
            messages.push(MidiMessage::borrowed(
                true,
                range(data, sysex_message_start, data.len()),
            ));
        }
    }

    messages
}

/// Parses UMPs from a slice of 32-bit words and calls `dispatch_helper` with
/// the reconstructed legacy MIDI 1.0 message for each one.
///
/// All UMPs in the slice are assumed to have the same timestamp. The callback
/// is called synchronously for each message. Parsing stops at the first UMP
/// that has an unsupported type or that is cut off by the end of the slice.
pub fn dispatch_midi_from_ump_words(
    ump_words: &[u32],
    timestamp: TimeTicks,
    dispatch_helper: &mut dyn FnMut(&[u8], TimeTicks),
) {
    let mut word_index = 0usize;
    while let Some(&word0) = ump_words.get(word_index) {
        let ump_length = get_ump_length_in_words(word0);
        if ump_length == 0 || word_index + ump_length > ump_words.len() {
            // Malformed or unsupported UMP, or an incomplete UMP in the stream.
            break;
        }

        let message_type = get_ump_message_type(word0);

        if message_type == UMP_MSG_TYPE_SYSTEM {
            // MT=1 (System Common / Real-Time):
            // Word 0: [MT(4) | Group(4) | Status(8) | Data1(8) | Data2(8)]
            let status = ((word0 >> UMP_STATUS_SHIFT) & UMP_STATUS_MASK) as u8;
            let data1 = ((word0 >> UMP_DATA1_SHIFT) & UMP_DATA1_MASK) as u8;
            let data2 = ((word0 >> UMP_DATA2_SHIFT) & UMP_DATA2_MASK) as u8;

            let message = [status, data1, data2];
            let length = if status == 0xF1 || status == 0xF3 {
                2
            } else if status == 0xF2 {
                3
            } else if status == 0xF6 || (0xF8..=0xFF).contains(&status) {
                1
            } else {
                0
            };

            if length > 0 {
                if let Some(bytes) = message.get(..length) {
                    dispatch_helper(bytes, timestamp);
                }
            }
        } else if message_type == UMP_MSG_TYPE_MIDI1_CHANNEL_VOICE {
            // MT=2 (MIDI 1.0 Channel Voice):
            // Word 0: [MT(4) | Group(4) | Status(8) | Data1(8) | Data2(8)]
            let status = ((word0 >> UMP_STATUS_SHIFT) & UMP_STATUS_MASK) as u8;
            let data1 = ((word0 >> UMP_DATA1_SHIFT) & UMP_DATA1_MASK) as u8;
            let data2 = ((word0 >> UMP_DATA2_SHIFT) & UMP_DATA2_MASK) as u8;

            let message = [status, data1, data2];
            let status_type = status & 0xF0;
            let length = if status_type == 0xC0 || status_type == 0xD0 {
                2
            } else if (0x80..=0xEF).contains(&status_type) {
                3
            } else {
                0
            };

            if length > 0 {
                if let Some(bytes) = message.get(..length) {
                    dispatch_helper(bytes, timestamp);
                }
            }
        } else if message_type == UMP_MSG_TYPE_SYSEX7 {
            // MT=3 (SysEx7):
            // Word 0: [MT(4) | Group(4) | Status(4) | NumBytes(4) | Byte1(8) |
            //          Byte2(8)]
            // Word 1: [Byte3(8) | Byte4(8) | Byte5(8) | Byte6(8)]
            //
            // The UMP payload excludes the MIDI 1.0 0xF0 and 0xF7 bracketing
            // bytes. They are rebuilt from the UMP status when the message is
            // converted back to MIDI 1.0.
            let Some(&word1) = ump_words.get(word_index + 1) else {
                break;
            };
            let ump_status = ((word0 >> UMP_SYSEX_STATUS_SHIFT) & UMP_SYSEX_STATUS_MASK) as u8;
            let number_of_bytes = ((word0 >> UMP_SYSEX_SIZE_SHIFT) & UMP_SYSEX_SIZE_MASK) as u8;

            if ump_status <= UMP_SYSEX_STATUS_END && number_of_bytes <= 6 {
                let payload: [u8; 6] = [
                    ((word0 >> UMP_DATA1_SHIFT) & UMP_DATA1_MASK) as u8,
                    ((word0 >> UMP_DATA2_SHIFT) & UMP_DATA2_MASK) as u8,
                    ((word1 >> UMP_SYSEX_BYTE3_SHIFT) & 0xFF) as u8,
                    ((word1 >> UMP_SYSEX_BYTE4_SHIFT) & 0xFF) as u8,
                    ((word1 >> UMP_SYSEX_BYTE5_SHIFT) & 0xFF) as u8,
                    ((word1 >> UMP_SYSEX_BYTE6_SHIFT) & 0xFF) as u8,
                ];

                let mut message: Vec<u8> = Vec::with_capacity(8);
                if ump_status == UMP_SYSEX_STATUS_COMPLETE || ump_status == UMP_SYSEX_STATUS_START {
                    message.push(0xF0);
                }
                message
                    .extend_from_slice(payload.get(..usize::from(number_of_bytes)).unwrap_or(&[]));
                if ump_status == UMP_SYSEX_STATUS_COMPLETE || ump_status == UMP_SYSEX_STATUS_END {
                    message.push(0xF7);
                }

                if !message.is_empty() {
                    dispatch_helper(&message, timestamp);
                }
            }
        }

        word_index += ump_length;
    }
}

/// Translates legacy MIDI messages into UMP words.
///
/// `data` holds the legacy MIDI bytes, `group` is the UMP group (0-15) for the
/// messages, and the generated words are appended to `ump_words`. Incomplete
/// SysEx messages are skipped.
pub fn translate_midi_to_ump_words(data: &[u8], group: u8, ump_words: &mut Vec<u32>) {
    let messages = parse_midi_messages(data);

    for message in &messages {
        let message_data = message.get_data();
        if !message.is_sysex {
            let Some(&status) = message_data.first() else {
                continue;
            };
            let status = u32::from(status);
            let message_type = if status >= 0xF0 {
                u32::from(UMP_MSG_TYPE_SYSTEM)
            } else {
                u32::from(UMP_MSG_TYPE_MIDI1_CHANNEL_VOICE)
            };

            let mut word = (message_type << UMP_MESSAGE_TYPE_SHIFT)
                | ((u32::from(group) & UMP_GROUP_MASK) << UMP_GROUP_SHIFT)
                | (status << UMP_STATUS_SHIFT);

            if let Some(&data1) = message_data.get(1) {
                word |= u32::from(data1) << UMP_DATA1_SHIFT;
            }
            if let Some(&data2) = message_data.get(2) {
                word |= u32::from(data2) << UMP_DATA2_SHIFT;
            }

            ump_words.push(word);
        } else {
            // Outbound Web MIDI data is validated before it reaches this
            // function, so a SysEx message normally has its MIDI 1.0 0xF0 and
            // 0xF7 brackets. The check is kept for callers that skip the
            // validation.
            let (Some(&first), Some(&last)) = (message_data.first(), message_data.last()) else {
                continue;
            };
            if message_data.len() < 2 || first != 0xF0 || last != 0xF7 {
                continue;
            }

            // "UMP Format and MIDI 2.0 Protocol", section 7.7, requires SysEx7
            // UMPs to omit the MIDI 1.0 bracketing bytes and carry only their
            // payload.
            let payload = range(message_data, 1, message_data.len() - 1);
            let mut sysex_offset = 0usize;
            loop {
                let chunk_length = (payload.len() - sysex_offset).min(6);
                let ump_status = if payload.len() <= 6 {
                    UMP_SYSEX_STATUS_COMPLETE
                } else if sysex_offset == 0 {
                    UMP_SYSEX_STATUS_START
                } else if sysex_offset + chunk_length == payload.len() {
                    UMP_SYSEX_STATUS_END
                } else {
                    UMP_SYSEX_STATUS_CONTINUE
                };

                let mut word0 = (u32::from(UMP_MSG_TYPE_SYSEX7) << UMP_MESSAGE_TYPE_SHIFT)
                    | ((u32::from(group) & UMP_GROUP_MASK) << UMP_GROUP_SHIFT)
                    | ((u32::from(ump_status) & UMP_SYSEX_STATUS_MASK) << UMP_SYSEX_STATUS_SHIFT)
                    | ((chunk_length as u32 & UMP_SYSEX_SIZE_MASK) << UMP_SYSEX_SIZE_SHIFT);
                let mut word1 = 0u32;

                let chunk = range(payload, sysex_offset, sysex_offset + chunk_length);
                let mut bytes = [0u8; 6];
                for (slot, &byte) in bytes.iter_mut().zip(chunk) {
                    *slot = byte;
                }

                word0 |= (u32::from(bytes[0]) << UMP_DATA1_SHIFT)
                    | (u32::from(bytes[1]) << UMP_DATA2_SHIFT);
                word1 |= (u32::from(bytes[2]) << UMP_SYSEX_BYTE3_SHIFT)
                    | (u32::from(bytes[3]) << UMP_SYSEX_BYTE4_SHIFT)
                    | (u32::from(bytes[4]) << UMP_SYSEX_BYTE5_SHIFT)
                    | (u32::from(bytes[5]) << UMP_SYSEX_BYTE6_SHIFT);

                ump_words.push(word0);
                ump_words.push(word1);
                sysex_offset += chunk_length;
                if sysex_offset >= payload.len() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::identity_op)]
mod tests {
    use super::*;

    fn ump_mt(mt: u32) -> u32 {
        mt << 28
    }

    #[test]
    fn get_ump_message_type_extracts_bits_28_to_31() {
        assert_eq!(0x0, get_ump_message_type(0x0 << 28));
        assert_eq!(0x1, get_ump_message_type(0x1 << 28));
        assert_eq!(0x2, get_ump_message_type(0x2 << 28));
        assert_eq!(0x3, get_ump_message_type(0x3 << 28));
        assert_eq!(0xF, get_ump_message_type(0xF << 28));
    }

    #[test]
    fn get_ump_group_extracts_bits_24_to_27() {
        assert_eq!(0x0, get_ump_group(0x0 << 24));
        assert_eq!(0x1, get_ump_group(0x1 << 24));
        assert_eq!(0x7, get_ump_group(0x7 << 24));
        assert_eq!(0xF, get_ump_group(0xF << 24));
    }

    #[test]
    fn get_ump_length_in_words_by_message_type() {
        assert_eq!(1, get_ump_length_in_words(0x0 << 28));
        assert_eq!(1, get_ump_length_in_words(0x1 << 28));
        assert_eq!(1, get_ump_length_in_words(0x2 << 28));
        assert_eq!(2, get_ump_length_in_words(0x3 << 28));
        assert_eq!(2, get_ump_length_in_words(0x4 << 28));
        assert_eq!(4, get_ump_length_in_words(0x5 << 28));
        assert_eq!(4, get_ump_length_in_words(0xD << 28));
        assert_eq!(4, get_ump_length_in_words(0xF << 28));
        // MT=6 is reserved.
        assert_eq!(0, get_ump_length_in_words(0x6 << 28));
    }

    #[test]
    fn parse_midi_messages_sequences() {
        // 1. Channel voice: Note On, then Note Off.
        let data1 = [0x90, 0x3C, 0x50, 0x80, 0x3C, 0x00];
        let msgs1 = super::parse_midi_messages(&data1);
        assert_eq!(2, msgs1.len());
        assert!(!msgs1[0].is_sysex);
        assert_eq!(&[0x90, 0x3C, 0x50], msgs1[0].get_data());
        assert!(!msgs1[1].is_sysex);
        assert_eq!(&[0x80, 0x3C, 0x00], msgs1[1].get_data());

        // 2. Complete SysEx.
        let data2 = [0xF0, 0x01, 0x02, 0x03, 0xF7];
        let msgs2 = super::parse_midi_messages(&data2);
        assert_eq!(1, msgs2.len());
        assert!(msgs2[0].is_sysex);
        assert_eq!(&[0xF0, 0x01, 0x02, 0x03, 0xF7], msgs2[0].get_data());

        // 3. SysEx that is not terminated before the end of the buffer.
        let data3 = [0xF0, 0x01, 0x02, 0x03];
        let msgs3 = super::parse_midi_messages(&data3);
        assert_eq!(1, msgs3.len());
        assert!(msgs3[0].is_sysex);
        assert_eq!(&[0xF0, 0x01, 0x02, 0x03], msgs3[0].get_data());

        // 4. Real-time messages interleaved with Note On.
        let data5 = [0xF8, 0x90, 0x3C, 0x50, 0xFE];
        let msgs5 = super::parse_midi_messages(&data5);
        assert_eq!(3, msgs5.len());
        assert!(!msgs5[0].is_sysex);
        assert_eq!(&[0xF8], msgs5[0].get_data());
        assert!(!msgs5[1].is_sysex);
        assert_eq!(&[0x90, 0x3C, 0x50], msgs5[1].get_data());
        assert!(!msgs5[2].is_sysex);
        assert_eq!(&[0xFE], msgs5[2].get_data());

        // 5. Real-time message interleaved in SysEx.
        let data6 = [0xF0, 0x01, 0x02, 0xF8, 0x03, 0xF7];
        let msgs6 = super::parse_midi_messages(&data6);
        assert_eq!(2, msgs6.len());
        assert!(!msgs6[0].is_sysex);
        assert_eq!(&[0xF8], msgs6[0].get_data());
        assert!(msgs6[1].is_sysex);
        assert_eq!(&[0xF0, 0x01, 0x02, 0x03, 0xF7], msgs6[1].get_data());

        // 6. Real-time message interleaved in a channel voice message.
        let data7 = [0x90, 0x3C, 0xFE, 0x50];
        let msgs7 = super::parse_midi_messages(&data7);
        assert_eq!(2, msgs7.len());
        assert!(!msgs7[0].is_sysex);
        assert_eq!(&[0xFE], msgs7[0].get_data());
        assert!(!msgs7[1].is_sysex);
        assert_eq!(&[0x90, 0x3C, 0x50], msgs7[1].get_data());
    }

    #[test]
    fn dispatch_midi_from_ump_words_dispatches_messages() {
        let ump_words = [
            // 1. Note On (3 bytes).
            (2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50,
            // 2. Program Change (2 bytes).
            (2 << 28) | (0 << 24) | (0xC0 << 16) | (0x12 << 8),
            // 3. Complete SysEx, payload 01 02 03.
            (3 << 28) | (0 << 24) | (0 << 20) | (3 << 16) | (0x01 << 8) | 0x02,
            0x03 << 24,
            // 4. SysEx Start, payload 01 .. 06.
            (3 << 28) | (0 << 24) | (1 << 20) | (6 << 16) | (0x01 << 8) | 0x02,
            (0x03 << 24) | (0x04 << 16) | (0x05 << 8) | 0x06,
            // 5. SysEx Continue, payload 07 .. 0C.
            (3 << 28) | (0 << 24) | (2 << 20) | (6 << 16) | (0x07 << 8) | 0x08,
            (0x09 << 24) | (0x0A << 16) | (0x0B << 8) | 0x0C,
            // 6. SysEx End, payload 0D.
            (3 << 28) | (0 << 24) | (3 << 20) | (1 << 16) | (0x0D << 8),
            0,
            // 7. MIDI Time Code Quarter Frame (2 bytes).
            (1 << 28) | (0 << 24) | (0xF1 << 16) | (0x15 << 8),
            // 8. Song Position Pointer (3 bytes).
            (1 << 28) | (0 << 24) | (0xF2 << 16) | (0x24 << 8) | 0x48,
            // 9. Tune Request (1 byte).
            (1 << 28) | (0 << 24) | (0xF6 << 16),
            // 10. Active Sensing (1 byte).
            (1 << 28) | (0 << 24) | (0xFE << 16),
        ];

        let timestamp = TimeTicks::default();
        let mut received_messages: Vec<Vec<u8>> = Vec::new();
        let mut received_timestamps: Vec<TimeTicks> = Vec::new();
        dispatch_midi_from_ump_words(&ump_words, timestamp, &mut |data, ts| {
            received_messages.push(data.to_vec());
            received_timestamps.push(ts);
        });

        assert_eq!(10, received_messages.len());
        assert_eq!(vec![0x90, 0x3C, 0x50], received_messages[0]);
        assert_eq!(vec![0xC0, 0x12], received_messages[1]);
        assert_eq!(vec![0xF0, 0x01, 0x02, 0x03, 0xF7], received_messages[2]);
        assert_eq!(
            vec![0xF0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06],
            received_messages[3]
        );
        assert_eq!(
            vec![0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C],
            received_messages[4]
        );
        assert_eq!(vec![0x0D, 0xF7], received_messages[5]);
        assert_eq!(vec![0xF1, 0x15], received_messages[6]);
        assert_eq!(vec![0xF2, 0x24, 0x48], received_messages[7]);
        assert_eq!(vec![0xF6], received_messages[8]);
        assert_eq!(vec![0xFE], received_messages[9]);

        for ts in received_timestamps {
            assert_eq!(timestamp, ts);
        }
    }

    #[test]
    fn translate_midi_to_ump_words_translates_messages() {
        let legacy_data = [
            0x90, 0x3C, 0x50, // Note On.
            0xC0, 0x12, // Program Change.
            0xF0, 0x01, 0x02, 0x03, 0xF7, // Complete SysEx.
            0xF0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C,
            0xF7, // Long SysEx: Start and End packets.
            0xF1, 0x15, // MIDI Time Code.
            0xF2, 0x24, 0x48, // Song Position Pointer.
            0xF6, // Tune Request.
            0xF0, 0x01, 0x02, 0xF8, 0x03, 0xF7, // Real-time message in SysEx.
            0x90, 0x3C, 0xFE, 0x50, // Real-time message in channel message.
        ];

        let mut ump_words = Vec::new();
        translate_midi_to_ump_words(&legacy_data, 0, &mut ump_words);
        assert_eq!(16, ump_words.len());

        let expected = [
            (2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50,
            (2 << 28) | (0 << 24) | (0xC0 << 16) | (0x12 << 8),
            (3 << 28) | (0 << 24) | (0 << 20) | (3 << 16) | (0x01 << 8) | 0x02,
            0x03 << 24,
            (3 << 28) | (0 << 24) | (1 << 20) | (6 << 16) | (0x01 << 8) | 0x02,
            (0x03 << 24) | (0x04 << 16) | (0x05 << 8) | 0x06,
            (3 << 28) | (0 << 24) | (3 << 20) | (6 << 16) | (0x07 << 8) | 0x08,
            (0x09 << 24) | (0x0A << 16) | (0x0B << 8) | 0x0C,
            (1 << 28) | (0 << 24) | (0xF1 << 16) | (0x15 << 8),
            (1 << 28) | (0 << 24) | (0xF2 << 16) | (0x24 << 8) | 0x48,
            (1 << 28) | (0 << 24) | (0xF6 << 16),
            (1 << 28) | (0 << 24) | (0xF8 << 16),
            (3 << 28) | (0 << 24) | (0 << 20) | (3 << 16) | (0x01 << 8) | 0x02,
            0x03 << 24,
            (1 << 28) | (0 << 24) | (0xFE << 16),
            (2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50,
        ];
        assert_eq!(expected.as_slice(), ump_words.as_slice());
    }

    #[test]
    fn sysex7_payload_boundaries_round_trip() {
        // Section 7.7 permits 0 to 6 payload bytes per SysEx7 UMP.
        let legacy_messages: [Vec<u8>; 3] = [
            vec![0xF0, 0xF7],
            vec![0xF0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0xF7],
            vec![0xF0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0xF7],
        ];
        let expected_ump_words: [Vec<u32>; 3] = [
            vec![(3 << 28) | (0 << 20) | (0 << 16), 0],
            vec![
                (3 << 28) | (0 << 20) | (6 << 16) | (0x01 << 8) | 0x02,
                (0x03 << 24) | (0x04 << 16) | (0x05 << 8) | 0x06,
            ],
            vec![
                (3 << 28) | (1 << 20) | (6 << 16) | (0x01 << 8) | 0x02,
                (0x03 << 24) | (0x04 << 16) | (0x05 << 8) | 0x06,
                (3 << 28) | (3 << 20) | (1 << 16) | (0x07 << 8),
                0,
            ],
        ];

        for (legacy, expected) in legacy_messages.iter().zip(expected_ump_words.iter()) {
            let mut ump_words = Vec::new();
            translate_midi_to_ump_words(legacy, 0, &mut ump_words);
            assert_eq!(expected, &ump_words);

            let mut round_trip_message: Vec<u8> = Vec::new();
            dispatch_midi_from_ump_words(&ump_words, TimeTicks::default(), &mut |data, _| {
                round_trip_message.extend_from_slice(data);
            });
            assert_eq!(legacy, &round_trip_message);
        }
    }

    #[test]
    fn translate_midi_to_ump_words_skips_incomplete() {
        // Incomplete messages at the end are discarded.
        let incomplete_data = [
            0x90, 0x3C, 0x50, // Note On (complete).
            0xC0, // Program Change (incomplete).
            0xF0, 0x01, // SysEx (no 0xF7).
        ];
        let mut ump_words = Vec::new();
        translate_midi_to_ump_words(&incomplete_data, 0, &mut ump_words);
        assert_eq!(
            vec![(2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50],
            ump_words
        );
    }

    #[test]
    fn dispatch_midi_from_ump_words_stops_at_incomplete_or_unknown_words() {
        // A SysEx7 UMP that needs two words, with only one present, is not
        // dispatched. Parsing stops there.
        let words = [
            (2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50,
            (3 << 28),
        ];
        let mut count = 0;
        dispatch_midi_from_ump_words(&words, TimeTicks::default(), &mut |_, _| count += 1);
        assert_eq!(1, count);

        // Reserved message type 6 stops parsing at once.
        let words = [
            ump_mt(6),
            (2 << 28) | (0 << 24) | (0x90 << 16) | (0x3C << 8) | 0x50,
        ];
        let mut count = 0;
        dispatch_midi_from_ump_words(&words, TimeTicks::default(), &mut |_, _| count += 1);
        assert_eq!(0, count);
    }

    // The fuzz tests of the C++ check only that the functions do not crash.
    // These tests run the same functions on a fixed set of inputs.
    #[test]
    fn dispatch_midi_from_ump_words_fixed_inputs() {
        let mut seed: u32 = 0x1234_5678;
        for _ in 0..200 {
            let mut words = Vec::new();
            for _ in 0..16 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                words.push(seed);
            }
            dispatch_midi_from_ump_words(&words, TimeTicks::default(), &mut |_, _| {});
        }
    }

    #[test]
    fn translate_midi_to_ump_words_fixed_inputs() {
        let mut seed: u32 = 0x8765_4321;
        for len in 0..64 {
            let mut data = Vec::new();
            for _ in 0..len {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                data.push((seed >> 16) as u8);
            }
            let mut words = Vec::new();
            translate_midi_to_ump_words(&data, (len % 16) as u8, &mut words);
        }
    }
}
