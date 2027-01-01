// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/ai/echo_ai_summarizer`: a summarizer without a model.

use crate::blink_ai::{echo_stream, echo_usage, AiSummarizer, ModelStreamingResponder};

/// `content::EchoAISummarizer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EchoAISummarizer {
    context_usage: u32,
}

impl EchoAISummarizer {
    pub fn new(context_usage: u32) -> Self {
        Self { context_usage }
    }
}

impl AiSummarizer for EchoAISummarizer {
    fn summarize(&self, input: &str, _context: &str, responder: Box<dyn ModelStreamingResponder>) {
        echo_stream(input, responder.as_ref());
    }

    fn measure_usage(&self, input: &str, context: &str, callback: Box<dyn FnOnce(u32)>) {
        callback(echo_usage(self.context_usage, input, context));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blink_ai::test_support::{boxed, RecordingResponder};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn summarize_echoes_the_input_and_ignores_the_context() {
        let log = Rc::new(RecordingResponder::default());
        EchoAISummarizer::new(0).summarize("body", "ctx", boxed(&log));
        assert_eq!(
            vec!["Model not available in Chromium\nbody".to_owned()],
            *log.streamed.borrow()
        );
        assert_eq!(1, *log.completions.borrow());
    }

    #[test]
    fn measure_usage_adds_the_context_usage_and_sizes() {
        let got = Rc::new(Cell::new(0));
        let sink = Rc::clone(&got);
        EchoAISummarizer::new(1).measure_usage("ab", "cde", Box::new(move |u| sink.set(u)));
        assert_eq!(6, got.get());
    }
}
