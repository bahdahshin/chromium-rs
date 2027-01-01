// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/live_caption/greedy_text_stabilizer.h` and `.cc`.
//!
//! The input is text. Its bytes are split only at ASCII spaces and ASCII
//! punctuation, so every cut is on a character boundary.

use std::collections::HashMap;

/// The bytes that `std::isspace` accepts in the C locale.
fn is_c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// The bytes that `std::ispunct` accepts in the C locale: printable, not a
/// letter, digit or space.
fn is_c_punct(byte: u8) -> bool {
    byte.is_ascii_punctuation()
}

/// `RemoveTrailingSpace()`: drops one trailing whitespace byte.
fn remove_trailing_space(input: &str) -> &str {
    match input.as_bytes().last() {
        Some(&byte) if is_c_space(byte) => &input[..input.len() - 1],
        _ => input,
    }
}

/// `base::StringTokenizer` with the delimiter " " and `RETURN_DELIMS`. Every
/// delimiter is a token of its own, and each run of other bytes is a token.
fn split_with_delimiters(input: &str) -> Vec<&str> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let end = if bytes[start] == b' ' {
            start + 1
        } else {
            bytes[start..]
                .iter()
                .position(|&byte| byte == b' ')
                .map_or(bytes.len(), |offset| start + offset)
        };
        // Both ends are at ASCII bytes, so the slice is on character boundaries.
        if let Some(token) = input.get(start..end) {
            tokens.push(token);
        }
        start = end;
    }
    tokens
}

/// `GreedyTextStabilizer`: finds the leading tokens of partial recognition
/// results that have stayed the same.
#[derive(Debug)]
pub struct GreedyTextStabilizer {
    /// Minimum number of times a token must appear to be counted.
    min_token_frequency: i32,
    /// Token counts at different locations in the sequence.
    tokens_histograms: Vec<HashMap<String, i32>>,
    stable_text: String,
    max_stable_token_count: i32,
    stable_token_count: i32,
}

impl GreedyTextStabilizer {
    /// `GreedyTextStabilizer(min_token_frequency)`. A negative frequency
    /// becomes 0.
    pub fn new(min_token_frequency: i32) -> Self {
        Self {
            min_token_frequency: if min_token_frequency < 0 {
                0
            } else {
                min_token_frequency
            },
            tokens_histograms: Vec::new(),
            stable_text: String::new(),
            max_stable_token_count: 0,
            stable_token_count: 0,
        }
    }

    /// `UpdateText()`: updates the counts and returns the stable text. A
    /// final result resets the stabilizer and is returned as it is.
    pub fn update_text(&mut self, input_text: &str, is_final: bool) -> String {
        // For final recognition results, all tokens are used even if they are
        // unstable. The stabilizer is reset for new partial results.
        if is_final {
            self.reset();
            return input_text.to_owned();
        }

        let tokens = tokenize(input_text);

        // With a minimum frequency of 0, the output is the input.
        if self.min_token_frequency == 0 {
            self.stable_text = input_text.to_owned();
            self.stable_token_count = to_count(tokens.len());
            return input_text.to_owned();
        }

        // Adds each token to the histogram of its position.
        for (i, token) in tokens.iter().enumerate() {
            let token = remove_trailing_space(token);
            if i >= self.tokens_histograms.len() {
                let mut histogram = HashMap::new();
                histogram.insert(token.to_owned(), 1);
                self.tokens_histograms.push(histogram);
            } else if let Some(histogram) = self.tokens_histograms.get_mut(i) {
                *histogram.entry(token.to_owned()).or_insert(0) += 1;
            }
        }

        // A token is stable if it is the mode of its position and its count is
        // high enough. The first unstable token ends the count.
        self.stable_token_count = 0;
        let mut stable_character_count: usize = 0;
        for (i, token) in tokens.iter().enumerate() {
            let stripped = remove_trailing_space(token);
            let histogram = self.tokens_histograms.get(i);
            let is_stable = histogram.is_some_and(|histogram| {
                histogram.get(stripped).copied().unwrap_or(0) >= self.min_token_frequency
                    && is_mode(stripped, histogram)
            });
            if !is_stable {
                break;
            }
            // The size of the unstripped token is used.
            stable_character_count += token.len();
            self.stable_token_count += 1;
        }

        // The new text is used only if it has at least as many stable tokens as
        // before, so that the text does not shrink.
        if self.stable_token_count >= self.max_stable_token_count {
            self.max_stable_token_count = self.stable_token_count;
            if self.stable_token_count <= 0 {
                self.stable_text = String::new();
            } else {
                self.stable_text = input_text
                    .get(..stable_character_count)
                    .unwrap_or(input_text)
                    .to_owned();
            }
        }

        self.stable_text.clone()
    }

    /// `GetStableTokenCount()`, used by the unit tests.
    pub fn get_stable_token_count(&self) -> i32 {
        self.stable_token_count
    }

    fn reset(&mut self) {
        self.max_stable_token_count = 0;
        self.stable_token_count = 0;
        self.stable_text = String::new();
        self.tokens_histograms.clear();
    }
}

/// `Tokenize()`: splits text at spaces, and splits off a trailing punctuation
/// byte as a token of its own. The part before it may be empty.
fn tokenize(input_text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    for token in split_with_delimiters(input_text) {
        match token.as_bytes().last() {
            Some(&byte) if is_c_punct(byte) => {
                let cut = token.len() - 1;
                tokens.push(&token[..cut]);
                tokens.push(&token[cut..]);
            }
            _ => tokens.push(token),
        }
    }
    tokens
}

/// `IsMode()`: whether no other token of the histogram has a higher count.
fn is_mode(token: &str, token_histogram: &HashMap<String, i32>) -> bool {
    let token_count = token_histogram.get(token).copied().unwrap_or(0);
    token_histogram.values().all(|&count| count <= token_count)
}

/// Converts a token count to the `int` of the C++ code.
fn to_count(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_min_token_frequency_set_to_zero() {
        let mut stabilizer = GreedyTextStabilizer::new(-10);
        // With a minimum frequency of 0, the output is the input.
        assert_eq!(stabilizer.update_text("Hello world", false), "Hello world");
    }

    #[test]
    fn empty_sentences_have_zero_stable_tokens() {
        let partials = ["", "", ""];
        let mut stabilizer = GreedyTextStabilizer::new(1);
        for partial in partials {
            stabilizer.update_text(partial, false);
            // The stable count is 0 for all results.
            assert_eq!(stabilizer.get_stable_token_count(), 0);
        }
    }

    #[test]
    fn complete_sentences_output_full_text() {
        let mut stabilizer = GreedyTextStabilizer::new(2);
        // With min_token_frequency=2 the output is empty for the first partial.
        assert_eq!(stabilizer.update_text("Hello world", false), "");
        assert_eq!(stabilizer.get_stable_token_count(), 0);

        // The tokens changed, so the stabilization is still empty.
        assert_eq!(stabilizer.update_text("Once upon a time", false), "");
        assert_eq!(stabilizer.get_stable_token_count(), 0);

        // When the sentence is complete, the output is the input.
        assert_eq!(
            stabilizer.update_text("I don't care if Monday's blue", true),
            "I don't care if Monday's blue"
        );
        // The number of stable tokens is still 0.
        assert_eq!(stabilizer.get_stable_token_count(), 0);
    }

    #[test]
    fn punctuation_flicker_is_stabilized() {
        let min_token_frequency = 2;
        let mut stabilizer = GreedyTextStabilizer::new(min_token_frequency);

        // Partials with flickering punctuation and first letter.
        let partials = [
            "He retired in 2008",
            "He retired in 2008.",
            "He retired in 2008.",
            "he retired in 2008,",
            "he retired in 2008",
            "He retired in 2008.",
            "he retired in 2008",
            "He retired in 2008,",
            "he retired in 2008.",
            "He retired in 2008,",
            "he retired in 2008",
        ];

        // The first letter and punctuation are stabilized. No output is written
        // at first, because the tokens must be seen twice.
        let stable_partials = [
            "",
            "He retired in 2008",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
            "He retired in 2008.",
        ];

        assert_eq!(partials.len(), stable_partials.len());
        for (partial, expected) in partials.iter().zip(stable_partials.iter()) {
            assert_eq!(stabilizer.update_text(partial, false), *expected);
        }
    }

    #[test]
    fn multiple_forms_of_flicker_are_stabilized() {
        // The capitalization of the first token flickers, the punctuation
        // changes from nothing, to periods, to commas, and some tokens change.
        let partials = [
            "After work",
            "After working,",
            "After work,",
            "after work, he",
            "after work. he",
            "After work, he wood",
            "After work. he would run.",
            "After work, he would run.",
            "After work, he would run",
            "After work, he would run. It is",
        ];

        // With min frequency 1, tokens are accepted as soon as they are seen.
        let stable_partials_1 = [
            "After work",
            "After working,",
            "After work,",
            "After work,",
            "After work,",
            "After work, he wood",
            "After work, he wood",
            "After work, he would run.",
            "After work, he would run.",
            "After work, he would run. It is",
        ];

        // With min frequency 2, tokens are accepted after being seen twice.
        let stable_partials_2 = [
            "",
            "After ",
            "After work,",
            "After work,",
            "After work,",
            "After work, he",
            "After work, he",
            "After work, he would run.",
            "After work, he would run.",
            "After work, he would run.",
        ];

        assert_eq!(partials.len(), stable_partials_1.len());
        assert_eq!(partials.len(), stable_partials_2.len());

        let mut stabilizer = GreedyTextStabilizer::new(0);
        for partial in partials {
            assert_eq!(stabilizer.update_text(partial, false), partial);
        }

        let mut stabilizer_1 = GreedyTextStabilizer::new(1);
        for (partial, expected) in partials.iter().zip(stable_partials_1.iter()) {
            assert_eq!(stabilizer_1.update_text(partial, false), *expected);
        }

        let mut stabilizer_2 = GreedyTextStabilizer::new(2);
        for (partial, expected) in partials.iter().zip(stable_partials_2.iter()) {
            assert_eq!(stabilizer_2.update_text(partial, false), *expected);
        }
    }

    #[test]
    fn flicker_in_long_form_text_is_stabilized() {
        let partials = [
            "soy",
            "yo no",
            "no soy vidente",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho es",
            "no soy divisores de cajones videntes con decir es el",
            "no soy vidente divisores de cajones con dicho",
            "no soy un divisor de cajones videntes al decir su defensa yo",
            "no soy vidente divisores de cajones con decir su defensa i",
            "no soy un divisor de cajones videntes al decir su defensa yo simplemente",
            "no soy divisor de cajones videntes con decir su defensa simplemente",
            "no soy un divisor de cajones videntes al decir su defensa yo simplemente",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en el sótano",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en los países del sótano",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en los países del sótano que",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas de los países del sótano que yo",
        ];

        let stable_partials = [
            "",
            "",
            "",
            "no soy vidente",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy vidente divisores de cajones con dicho",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en ",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en los países del sótano",
            "no soy un divisor de cajones videntes al decir su defensa simplemente hago conjeturas en los países del sótano",
        ];

        assert_eq!(partials.len(), stable_partials.len());

        let mut stabilizer = GreedyTextStabilizer::new(2);
        for (partial, expected) in partials.iter().zip(stable_partials.iter()) {
            assert_eq!(stabilizer.update_text(partial, false), *expected);
        }
    }

    #[test]
    fn korean_tokens_are_stabilized() {
        let min_token_frequency = 1;
        let mut stabilizer = GreedyTextStabilizer::new(min_token_frequency);

        let partials = [
            "나는",
            "난 아니야",
            "난 선견자가 아니야",
            "내가 말하는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "내가 말하는 서랍 서랍 분배기가 아니야",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는",
            "나는 그의 방어를 말하는 시어 서랍 칸막이가 아니야",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는 단순히",
            "나는 단순히 자신의 방어를 말하는 시어 서랍 디바이더가 아닙니다",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는 단순히",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는 단순히 추측을한다",
        ];

        // Stable partials when min_token_frequency=1.
        let stable_partials = [
            "나는",
            "난 아니야",
            "난 선견자가 아니야",
            "난 선견자가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 서랍 서랍 분배기가 아니야",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는 단순히",
            "나는 그의 방어를 말하는 씨 서랍 서랍이 아닙니다 나는 단순히 추측을한다",
        ];

        assert_eq!(partials.len(), stable_partials.len());
        for (partial, expected) in partials.iter().zip(stable_partials.iter()) {
            assert_eq!(stabilizer.update_text(partial, false), *expected);
        }
    }

    #[test]
    fn tokenize_splits_trailing_punctuation_and_keeps_delimiters() {
        assert_eq!(tokenize("a b."), vec!["a", " ", "b", "."]);
        assert_eq!(tokenize("."), vec!["", "."]);
        assert_eq!(tokenize("a  b"), vec!["a", " ", " ", "b"]);
        assert_eq!(tokenize(""), Vec::<&str>::new());
    }
}
