// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/extension_telemetry/extension_js_callstacks.{h,cc}`.
//!
//! The C++ hashes the text of each call stack with `crypto::obsolete::Sha1`.
//! The hash is a library call, so the SHA-1 primitives are passed in as
//! `ObsoletePrimitives`.

use std::collections::BTreeMap;

use chrome_browser_s40::stack_frame::{StackFrame, StackTrace};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ExtensionTelemetryReportRequest_SignalInfo_JSCallStack as SignalInfoJSCallStack,
    ExtensionTelemetryReportRequest_SignalInfo_JSCallStackFrame as SignalInfoJSCallStackFrame,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

/// The most distinct call stacks that are stored. Further ones are ignored.
const MAX_CALL_STACKS: u32 = 3;

/// `Sha1ForExtensionJSCallStacks()`: the raw SHA-1 digest of `data`.
pub fn sha1_for_extension_js_call_stacks(
    primitives: &dyn ObsoletePrimitives,
    data: &[u8],
) -> Vec<u8> {
    Sha1::hash(primitives, data).to_vec()
}

/// `base::UTF16ToUTF8`: unpaired surrogates become U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// `base::UTF8ToUTF16`.
fn utf8_to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `ExtensionJSCallStacks`. Keeps up to `MAX_CALL_STACKS` distinct call
/// stacks, keyed by their digest. The map is ordered by key, as the C++
/// `base::flat_map` is.
#[derive(Clone, Debug, Default)]
pub struct ExtensionJSCallStacks {
    siginfo_callstack_map: BTreeMap<Vec<u8>, SignalInfoJSCallStack>,
}

impl ExtensionJSCallStacks {
    /// `Add()`: stores `callstack`. Does nothing if the call stack is empty,
    /// the maximum is stored already, or an equal call stack is stored.
    pub fn add(&mut self, primitives: &dyn ObsoletePrimitives, callstack: &StackTrace) {
        if callstack.is_empty() || self.siginfo_callstack_map.len() == MAX_CALL_STACKS as usize {
            return;
        }
        let siginfo_callstack = Self::to_signal_info_js_call_stack(callstack);
        let key = Self::get_unique_id(primitives, &siginfo_callstack);
        // `emplace` does not replace an entry with the same key.
        self.siginfo_callstack_map
            .entry(key)
            .or_insert(siginfo_callstack);
    }

    /// `GetAll()`: returns the stored call stacks in key order. As in C++,
    /// the entries are moved out, so each stored call stack is left empty.
    pub fn get_all(&mut self) -> Vec<SignalInfoJSCallStack> {
        self.siginfo_callstack_map
            .values_mut()
            .map(std::mem::take)
            .collect()
    }

    /// `NumCallStacks()`: the number of call stacks stored.
    pub fn num_call_stacks(&self) -> u32 {
        // The map never holds more than MAX_CALL_STACKS entries.
        u32::try_from(self.siginfo_callstack_map.len()).unwrap_or(u32::MAX)
    }

    /// `MaxCallStacks()`.
    pub fn max_call_stacks() -> u32 {
        MAX_CALL_STACKS
    }

    /// `ToSignalInfoJSCallStack()`.
    pub fn to_signal_info_js_call_stack(callstack: &StackTrace) -> SignalInfoJSCallStack {
        let frames = callstack
            .iter()
            .map(|frame| SignalInfoJSCallStackFrame {
                function_name: Some(utf16_to_utf8(&frame.function)),
                script_name: Some(utf16_to_utf8(&frame.source)),
                line: Some(frame.line_number),
                column: Some(frame.column_number),
                unknown_fields: Vec::new(),
            })
            .collect();
        SignalInfoJSCallStack {
            frames,
            unknown_fields: Vec::new(),
        }
    }

    /// `ToExtensionsStackTrace()`. The function name is copied as it is, so
    /// an empty name stays empty.
    pub fn to_extensions_stack_trace(callstack: &SignalInfoJSCallStack) -> StackTrace {
        callstack
            .frames
            .iter()
            .map(|siginfo_frame| StackFrame {
                line_number: siginfo_frame.line.unwrap_or(0),
                column_number: siginfo_frame.column.unwrap_or(0),
                source: utf8_to_utf16(siginfo_frame.script_name.as_deref().unwrap_or("")),
                function: utf8_to_utf16(siginfo_frame.function_name.as_deref().unwrap_or("")),
            })
            .collect()
    }

    /// `GetUniqueId()`: the digest of the frames, each written as function
    /// name, script name, line and column, with no separators.
    pub fn get_unique_id(
        primitives: &dyn ObsoletePrimitives,
        siginfo_callstack: &SignalInfoJSCallStack,
    ) -> Vec<u8> {
        let mut text = String::new();
        for frame in &siginfo_callstack.frames {
            text.push_str(frame.function_name.as_deref().unwrap_or(""));
            text.push_str(frame.script_name.as_deref().unwrap_or(""));
            text.push_str(&frame.line.unwrap_or(0).to_string());
            text.push_str(&frame.column.unwrap_or(0).to_string());
        }
        sha1_for_extension_js_call_stacks(primitives, text.as_bytes())
    }

    /// `SignalInfoJSCallStackAsString()`: for debug logging only.
    pub fn signal_info_js_call_stack_as_string(js_callstack: &SignalInfoJSCallStack) -> String {
        let mut text = String::new();
        for frame in &js_callstack.frames {
            text.push_str("\n          function: ");
            text.push_str(frame.function_name.as_deref().unwrap_or(""));
            text.push_str("  script: ");
            text.push_str(frame.script_name.as_deref().unwrap_or(""));
            text.push_str("  line: ");
            text.push_str(&frame.line.unwrap_or(0).to_string());
            text.push_str("  col: ");
            text.push_str(&frame.column.unwrap_or(0).to_string());
        }
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    /// A SHA-1 state that collects its input and hashes it at the end.
    #[derive(Clone, Default)]
    struct BufferedSha1(Vec<u8>);

    impl HashState for BufferedSha1 {
        fn update(&mut self, data: &[u8]) {
            self.0.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.0)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// The real SHA-1 from the reference implementation.
    struct ReferenceObsolete;

    impl ObsoletePrimitives for ReferenceObsolete {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(BufferedSha1::default())
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by the call stack tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by the call stack tests")
        }
    }

    fn frame(line: u32, column: u32, source: &str, function: &str) -> StackFrame {
        StackFrame {
            line_number: line,
            column_number: column,
            source: utf8_to_utf16(source),
            function: utf8_to_utf16(function),
        }
    }

    fn create_stack_trace(seed: u32) -> StackTrace {
        vec![
            frame(seed + 1, seed + 1, "foo1.js", "Func1"),
            frame(seed + 2, seed + 2, "foo2.js", "Func2"),
            frame(seed + 3, seed + 3, "foo3.js", "Func3"),
            frame(seed + 4, seed + 4, "foo4.js", "Func4"),
            frame(seed + 5, seed + 5, "foo5.js", "Func5"),
        ]
    }

    #[test]
    fn sha1_matches_reference_digest() {
        let expected = digest(Alg::Sha1, b"abc");
        assert_eq!(
            sha1_for_extension_js_call_stacks(&ReferenceObsolete, b"abc"),
            expected
        );
        assert_eq!(expected.len(), 20);
    }

    #[test]
    fn starts_with_empty_store() {
        let js_callstacks = ExtensionJSCallStacks::default();
        assert_eq!(0, js_callstacks.num_call_stacks());
    }

    #[test]
    fn adds_call_stacks() {
        let primitives = ReferenceObsolete;
        let mut js_callstacks = ExtensionJSCallStacks::default();

        // Ignores empty callstack.
        js_callstacks.add(&primitives, &StackTrace::new());
        assert_eq!(0, js_callstacks.num_call_stacks());

        // Adds valid callstack.
        let stack_trace = create_stack_trace(0);
        js_callstacks.add(&primitives, &stack_trace);
        assert_eq!(1, js_callstacks.num_call_stacks());

        // Adding a duplicate callstack has no effect.
        js_callstacks.add(&primitives, &stack_trace);
        assert_eq!(1, js_callstacks.num_call_stacks());

        // Add up to the max callstacks allowed and verify that they are all
        // added successfully.
        let max_stacks = ExtensionJSCallStacks::max_call_stacks();
        for i in 1..max_stacks {
            js_callstacks.add(&primitives, &create_stack_trace(i));
        }
        assert_eq!(max_stacks, js_callstacks.num_call_stacks());

        // Adding 1 more than max allowed should have no effect.
        js_callstacks.add(&primitives, &create_stack_trace(max_stacks));
        assert_eq!(max_stacks, js_callstacks.num_call_stacks());
    }

    #[test]
    fn gets_call_stacks() {
        let primitives = ReferenceObsolete;
        let mut js_callstacks = ExtensionJSCallStacks::default();

        // Add up to the max callstacks allowed. Save these added stacks for
        // later comparison with the retrieved data.
        let max_stacks = ExtensionJSCallStacks::max_call_stacks();
        let mut expected_stacks: Vec<StackTrace> = Vec::new();
        for i in 0..max_stacks {
            let stack = create_stack_trace(i);
            js_callstacks.add(&primitives, &stack);
            expected_stacks.push(stack);
        }
        assert_eq!(max_stacks, js_callstacks.num_call_stacks());

        let siginfo_callstacks = js_callstacks.get_all();

        // The number of stacks received is the same as that added, and each
        // stack retrieved matches exactly one expected stack.
        assert_eq!(max_stacks as usize, siginfo_callstacks.len());
        for siginfo_callstack in &siginfo_callstacks {
            let stack_trace = ExtensionJSCallStacks::to_extensions_stack_trace(siginfo_callstack);
            let before = expected_stacks.len();
            expected_stacks.retain(|expected| *expected != stack_trace);
            assert_eq!(1, before - expected_stacks.len());
        }
        assert!(expected_stacks.is_empty());
    }

    #[test]
    fn signal_info_round_trip_keeps_frames() {
        let stack = create_stack_trace(7);
        let siginfo = ExtensionJSCallStacks::to_signal_info_js_call_stack(&stack);
        assert_eq!(siginfo.frames.len(), stack.len());
        assert_eq!(
            ExtensionJSCallStacks::to_extensions_stack_trace(&siginfo),
            stack
        );
    }
}
