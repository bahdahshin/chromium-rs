// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/ai/echo_ai_proofreader`: a proofreader without a model.

use crate::blink_ai::{echo_stream, AiProofreader, ModelStreamingResponder};

/// `content::EchoAIProofreader`. Both calls answer with the echo text.
#[derive(Clone, Copy, Debug, Default)]
pub struct EchoAIProofreader;

impl EchoAIProofreader {
    pub fn new() -> Self {
        Self
    }
}

impl AiProofreader for EchoAIProofreader {
    fn proofread(&self, input: &str, responder: Box<dyn ModelStreamingResponder>) {
        echo_stream(input, responder.as_ref());
    }

    fn get_corrections_types(
        &self,
        corrections: &str,
        responder: Box<dyn ModelStreamingResponder>,
    ) {
        echo_stream(corrections, responder.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blink_ai::test_support::{boxed, RecordingResponder};
    use std::rc::Rc;

    #[test]
    fn proofread_echoes_the_input() {
        let log = Rc::new(RecordingResponder::default());
        EchoAIProofreader::new().proofread("text", boxed(&log));
        assert_eq!(
            vec!["Model not available in Chromium\ntext".to_owned()],
            *log.streamed.borrow()
        );
        assert_eq!(1, *log.completions.borrow());
    }

    #[test]
    fn get_corrections_types_echoes_the_corrections() {
        let log = Rc::new(RecordingResponder::default());
        EchoAIProofreader.get_corrections_types("fix", boxed(&log));
        assert_eq!(
            vec!["Model not available in Chromium\nfix".to_owned()],
            *log.streamed.borrow()
        );
        assert_eq!(1, *log.completions.borrow());
    }
}
