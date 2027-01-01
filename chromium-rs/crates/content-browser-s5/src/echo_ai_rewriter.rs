// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/ai/echo_ai_rewriter`: a rewriter without a model.

use crate::blink_ai::{echo_stream, echo_usage, AiRewriter, ModelStreamingResponder};

/// `content::EchoAIRewriter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EchoAIRewriter {
    context_usage: u32,
}

impl EchoAIRewriter {
    pub fn new(context_usage: u32) -> Self {
        Self { context_usage }
    }
}

impl AiRewriter for EchoAIRewriter {
    fn rewrite(
        &self,
        input: &str,
        _context: Option<&str>,
        responder: Box<dyn ModelStreamingResponder>,
    ) {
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
    fn rewrite_echoes_the_input_and_ignores_the_context() {
        let log = Rc::new(RecordingResponder::default());
        EchoAIRewriter::new(0).rewrite("in", Some("ctx"), boxed(&log));
        assert_eq!(
            vec!["Model not available in Chromium\nin".to_owned()],
            *log.streamed.borrow()
        );
        assert_eq!(1, *log.completions.borrow());
    }

    #[test]
    fn measure_usage_adds_the_context_usage_and_sizes() {
        let got = Rc::new(Cell::new(0));
        let sink = Rc::clone(&got);
        EchoAIRewriter::new(100).measure_usage("abc", "de", Box::new(move |u| sink.set(u)));
        assert_eq!(105, got.get());
    }
}
