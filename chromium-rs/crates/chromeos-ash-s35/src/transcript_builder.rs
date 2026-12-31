// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/transcript_builder.h` and
//! `transcript_builder.cc`.
//!
//! [`TranscriptBuilder`] builds transcripts incrementally, from the parts that
//! arrive in each message.

use chromium_mojom::chromeos::ash::services::boca::babelorca::mojom::tachyon_parsing_service::{
    BabelOrcaMessage, TranscriptPart,
};
use google_apis_gaia_s1::gaia_auth_util::are_emails_same;

/// `TranscriptBuilder::Result`: one transcript that was built, or one that is
/// complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result {
    /// The text of the transcript.
    pub text: String,
    /// Whether the transcript is final.
    pub is_final: bool,
    /// The language of the transcript.
    pub language: String,
}

impl Result {
    /// `Result(text_param, is_final_param, language_param)`.
    pub fn new(text: impl Into<String>, is_final: bool, language: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_final,
            language: language.into(),
        }
    }
}

/// `TranscriptBuilder`: builds the transcripts of one session from the messages
/// of one sender.
#[derive(Debug)]
pub struct TranscriptBuilder {
    session_id: String,
    sender_email: String,
    init_timestamp_ms: i64,
    transcript_id: i64,
    order: i64,
    language: String,
    text: String,
    text_index: i64,
    is_final: bool,
}

impl TranscriptBuilder {
    /// `TranscriptBuilder(session_id, sender_email)`.
    pub fn new(session_id: &str, sender_email: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            sender_email: sender_email.to_string(),
            init_timestamp_ms: -1,
            transcript_id: -1,
            order: -1,
            language: String::new(),
            text: String::new(),
            text_index: 0,
            is_final: true,
        }
    }

    /// `GetTranscripts`: merges the newly received `message` with the ones that
    /// were received already, and returns the updated transcripts.
    ///
    /// A message of another session, of another sender, or an old one is
    /// discarded, and gives an empty vector.
    pub fn get_transcripts(&mut self, message: BabelOrcaMessage) -> Vec<Result> {
        // Discard message if not a valid session, not a valid sender, or it is an old
        // message.
        let valid_email = are_emails_same(
            &self.sender_email,
            message.sender_email.as_deref().unwrap_or(""),
        );
        if message.session_id != self.session_id
            || !valid_email
            || message.init_timestamp_ms < self.init_timestamp_ms
            || (message.init_timestamp_ms == self.init_timestamp_ms && message.order <= self.order)
        {
            // The C++ logs the reason with VLOG_IF, which is not ported.
            return Vec::new();
        }
        self.order = message.order;
        let mut results = Vec::new();

        // Discard previously received transcripts if the sender is a newer
        // sender instance.
        if message.init_timestamp_ms > self.init_timestamp_ms {
            if self.init_timestamp_ms > -1 && !self.is_final {
                results.push(Result::new(self.text.clone(), true, self.language.clone()));
            }
            results.push(Result::new(
                message.current_transcript.text.clone(),
                message.current_transcript.is_final,
                message.current_transcript.language.clone(),
            ));
            self.init_timestamp_ms = message.init_timestamp_ms;
            self.update(message.current_transcript);
            return results;
        }

        // If transcript length decreased and it is final, it is possible that the
        // removed part belongs to the next transcript, so discard the message and
        // rely on the upcoming message's `previous_transcript` for update.
        if message.current_transcript.is_final
            && message.current_transcript.transcript_id == self.transcript_id
            && message.current_transcript.text.len() < self.text.len()
        {
            return Vec::new();
        }

        if let Some(previous) = message.previous_transcript {
            if !self.is_final && previous.transcript_id == self.transcript_id {
                results = self.maybe_merge_transcript(previous, true);
            }
        }

        let current_results = self.maybe_merge_transcript(message.current_transcript, false);
        results.extend(current_results);
        results
    }

    /// `MaybeMergeTranscript`: merges one part into the transcript that is being
    /// built. `is_previous` is set for the previous part of a message, which
    /// does not update the state.
    fn maybe_merge_transcript(
        &mut self,
        transcript_part: TranscriptPart,
        is_previous: bool,
    ) -> Vec<Result> {
        let mut results = Vec::new();
        if transcript_part.transcript_id == self.transcript_id && !self.is_final {
            let previous_size = self
                .text_index
                .saturating_add(i64::try_from(self.text.len()).unwrap_or(i64::MAX));
            if transcript_part.text_index > self.text_index
                && transcript_part.text_index <= previous_size
            {
                let keep =
                    usize::try_from(transcript_part.text_index.saturating_sub(self.text_index))
                        .unwrap_or(0);
                let mut new_text = prefix_of(&self.text, keep);
                new_text.push_str(&transcript_part.text);
                results.push(Result::new(
                    new_text.clone(),
                    transcript_part.is_final,
                    transcript_part.language.clone(),
                ));
                if !is_previous {
                    self.is_final = transcript_part.is_final;
                    self.text = new_text;
                }
                return results;
            }
            // If there is a gap between the previous transcript part built and the new
            // part, commit the previously part built and start building a new one.
            if transcript_part.text_index > previous_size {
                results.push(Result::new(
                    self.text.clone(),
                    true,
                    transcript_part.language.clone(),
                ));
            }
        }
        results.push(Result::new(
            transcript_part.text.clone(),
            transcript_part.is_final,
            transcript_part.language.clone(),
        ));
        if !is_previous {
            self.update(transcript_part);
        }
        results
    }

    /// `Update`: the state of the transcript that is being built.
    fn update(&mut self, transcript_part: TranscriptPart) {
        self.transcript_id = transcript_part.transcript_id;
        self.language = transcript_part.language;
        self.text = transcript_part.text;
        self.text_index = transcript_part.text_index;
        self.is_final = transcript_part.is_final;
    }
}

/// The first `len` bytes of `text`. The C++ `substr(0, len)` takes bytes. A
/// cut inside a UTF-8 sequence is moved back to the start of that character,
/// because a `String` cannot hold a part of one.
fn prefix_of(text: &str, len: usize) -> String {
    let mut end = len.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION_ID: &str = "session id";
    const SENDER_EMAIL: &str = "sender@mail.com";
    const LANGUAGE_EN: &str = "en";

    /// `CreateTranscriptPart` with the defaults of the C++ test, which has the
    /// id 12, the index 15 and the text "default".
    fn part(id: i64, index: i64, text: &str, is_final: bool) -> TranscriptPart {
        TranscriptPart {
            transcript_id: id,
            text_index: index,
            text: text.to_string(),
            is_final,
            language: LANGUAGE_EN.to_string(),
        }
    }

    /// `CreateMessage` with the defaults of the C++ test: the session id, the
    /// sender, and the init timestamp 123456789.
    fn message(
        order: i64,
        init_timestamp_ms: i64,
        previous: Option<TranscriptPart>,
        current: TranscriptPart,
    ) -> BabelOrcaMessage {
        BabelOrcaMessage {
            sender_email: Some(SENDER_EMAIL.to_string()),
            session_id: SESSION_ID.to_string(),
            init_timestamp_ms,
            order,
            previous_transcript: previous,
            current_transcript: current,
        }
    }

    fn msg(order: i64, current: TranscriptPart) -> BabelOrcaMessage {
        message(order, 123456789, None, current)
    }

    fn msg_with_prev(
        order: i64,
        previous: TranscriptPart,
        current: TranscriptPart,
    ) -> BabelOrcaMessage {
        message(order, 123456789, Some(previous), current)
    }

    fn r(text: &str, is_final: bool) -> Result {
        Result::new(text, is_final, LANGUAGE_EN)
    }

    fn builder() -> TranscriptBuilder {
        TranscriptBuilder::new(SESSION_ID, SENDER_EMAIL)
    }

    #[test]
    fn discard_invalid_sender_or_session() {
        for (session_id, sender) in [
            (SESSION_ID, "wrong@email.com"),
            ("wrong session id", SENDER_EMAIL),
        ] {
            let mut b = builder();
            let mut m = message(
                1,
                123456789,
                Some(part(12, 15, "default", false)),
                part(12, 15, "current text", false),
            );
            m.session_id = session_id.to_string();
            m.sender_email = Some(sender.to_string());
            assert!(b.get_transcripts(m).is_empty());
        }
    }

    #[test]
    fn discard_next_message_with_older_init_timestamp_or_order() {
        // (init1, order1, init2, order2)
        for (init1, order1, init2, order2) in [
            (5, 1, 4, 1),
            (123456789, 11, 123456789, 11),
            (123456789, 11, 123456789, 10),
        ] {
            let mut b = builder();
            let previous = || Some(part(12, 15, "default", false));
            let m1 = message(order1, init1, previous(), part(12, 15, "default", false));
            let m2 = message(order2, init2, previous(), part(12, 15, "default", false));
            assert_eq!(b.get_transcripts(m1).len(), 1);
            assert!(b.get_transcripts(m2).is_empty());
        }
    }

    fn current_then_current(index1: i64, index2: i64, expected: &str) {
        let text1 = "current... t";
        let text2 = "t text";
        let mut b = builder();
        let m1 = msg(8, part(12, index1, text1, false));
        let m2 = msg(9, part(12, index2, text2, false));
        let results1 = b.get_transcripts(m1);
        let results2 = b.get_transcripts(m2);
        assert_eq!(results1, vec![r(text1, false)]);
        assert_eq!(results2, vec![r(expected, false)]);
    }

    #[test]
    fn update_current_transcript_overlap() {
        current_then_current(0, 6, "current text");
    }

    #[test]
    fn update_current_transcript_overlap_start_missed() {
        current_then_current(5, 11, "current text");
    }

    #[test]
    fn update_current_transcript_append() {
        current_then_current(0, 12, "current... tt text");
    }

    #[test]
    fn update_current_transcript_append_start_missed() {
        current_then_current(5, 17, "current... tt text");
    }

    fn previous_then_current(index1: i64, index2: i64, expected: &str) {
        let text1 = "current... t";
        let text2 = "t text";
        let new_text1 = "Last received";
        let new_text2 = "Last received Updated";
        let mut b = builder();
        let m1 = msg(8, part(33, index1, text1, false));
        let prev = part(33, index2, text2, true);
        let m2 = msg_with_prev(9, prev.clone(), part(34, 0, new_text1, false));
        let m3 = msg_with_prev(10, prev, part(34, 0, new_text2, false));
        let results1 = b.get_transcripts(m1);
        let results2 = b.get_transcripts(m2);
        let results3 = b.get_transcripts(m3);
        assert_eq!(results1, vec![r(text1, false)]);
        assert_eq!(results2, vec![r(expected, true), r(new_text1, false)]);
        assert_eq!(results3, vec![r(new_text2, false)]);
    }

    #[test]
    fn update_previous_transcript_overlap() {
        previous_then_current(0, 6, "current text");
    }

    #[test]
    fn update_previous_transcript_overlap_start_missed() {
        previous_then_current(5, 11, "current text");
    }

    #[test]
    fn update_previous_transcript_append() {
        previous_then_current(0, 12, "current... tt text");
    }

    #[test]
    fn update_previous_transcript_append_start_missed() {
        previous_then_current(5, 17, "current... tt text");
    }

    #[test]
    fn change_init_timestamp_after_final_transcript() {
        let mut b = builder();
        let m1 = message(5, 50, None, part(1, 0, "first", true));
        let m2 = message(4, 100, None, part(2, 6, "second", false));
        assert_eq!(b.get_transcripts(m1), vec![r("first", true)]);
        assert_eq!(b.get_transcripts(m2), vec![r("second", false)]);
    }

    #[test]
    fn change_init_timestamp() {
        let mut b = builder();
        let m1 = message(5, 50, None, part(1, 0, "first", false));
        let m2 = message(4, 100, None, part(2, 6, "second", false));
        assert_eq!(b.get_transcripts(m1), vec![r("first", false)]);
        assert_eq!(
            b.get_transcripts(m2),
            vec![r("first", true), r("second", false)]
        );
    }

    #[test]
    fn missing_text_current() {
        let mut b = builder();
        let m1 = msg(5, part(1, 0, "first", false));
        let m2 = msg(6, part(1, 6, "second", false));
        assert_eq!(b.get_transcripts(m1), vec![r("first", false)]);
        assert_eq!(
            b.get_transcripts(m2),
            vec![r("first", true), r("second", false)]
        );
    }

    #[test]
    fn missing_text_previous() {
        let mut b = builder();
        let m1 = msg(5, part(1, 0, "first", false));
        let m2 = msg_with_prev(6, part(1, 6, "second", true), part(2, 0, "third", false));
        assert_eq!(b.get_transcripts(m1), vec![r("first", false)]);
        assert_eq!(
            b.get_transcripts(m2),
            vec![r("first", true), r("second", true), r("third", false)]
        );
    }

    #[test]
    fn merge() {
        let input1 = "Hello, this is";
        let input2 = "this is a caption";
        let input3 = "a caption test!!";
        let mut b = builder();
        let m1 = msg(5, part(1, 0, input1, false));
        let m2 = msg(6, part(1, 7, input2, false));
        let m3 = msg(7, part(1, 15, input3, false));
        assert_eq!(b.get_transcripts(m1), vec![r("Hello, this is", false)]);
        assert_eq!(
            b.get_transcripts(m2),
            vec![r("Hello, this is a caption", false)]
        );
        assert_eq!(
            b.get_transcripts(m3),
            vec![r("Hello, this is a caption test!!", false)]
        );
    }

    #[test]
    fn transcript_split() {
        let input1 = "Hello, this is";
        let input2 = "Hello.";
        let input3 = "This is a test.";
        let mut b = builder();
        let m1 = msg(5, part(1, 0, input1, false));
        let m2 = msg(6, part(1, 0, input2, true));
        let m3 = msg_with_prev(7, part(1, 0, input2, true), part(2, 0, input3, false));
        assert_eq!(b.get_transcripts(m1), vec![r(input1, false)]);
        assert!(b.get_transcripts(m2).is_empty());
        assert_eq!(
            b.get_transcripts(m3),
            vec![r(input2, true), r(input3, false)]
        );
    }

    #[test]
    fn initial_message_behaves_deterministically() {
        // The C++ test placement-news over garbage memory to show that the
        // constructor initializes the members. Rust has no such uninitialized
        // storage, so the test checks the first message of a new builder.
        let mut b = builder();
        let m = message(0, -1, None, part(1, 0, "first message", false));
        assert_eq!(b.get_transcripts(m), vec![r("first message", false)]);
    }

    #[test]
    fn result_equality_compares_all_fields() {
        assert_eq!(r("a", true), Result::new("a", true, "en"));
        assert_ne!(r("a", true), Result::new("a", false, "en"));
        assert_ne!(r("a", true), Result::new("a", true, "fr"));
    }

    #[test]
    fn prefix_of_keeps_character_boundaries() {
        assert_eq!(prefix_of("héllo", 2), "h");
        assert_eq!(prefix_of("héllo", 3), "hé");
        assert_eq!(prefix_of("abc", 10), "abc");
    }
}
