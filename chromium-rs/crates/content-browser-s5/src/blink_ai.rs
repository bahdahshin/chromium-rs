// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The blink mojom interfaces of the AI services, as traits. No crate of the
//! workspace has them, so each trait has exactly the calls that the ported
//! echo implementations make. A mojo pending remote is passed as a boxed
//! trait object: the caller binds it.

/// `blink::mojom::ModelStreamingResponder`: receives a streamed answer.
pub trait ModelStreamingResponder {
    /// `OnStreaming(text)`.
    fn on_streaming(&self, text: &str);
    /// `OnCompletion(context_info)`. The ported code always passes null for
    /// `context_info`, so the argument is not part of this trait.
    fn on_completion(&self);
}

/// `blink::mojom::AIProofreader`.
pub trait AiProofreader {
    /// `Proofread(input, pending_responder)`.
    fn proofread(&self, input: &str, responder: Box<dyn ModelStreamingResponder>);
    /// `GetCorrectionsTypes(corrections, pending_responder)`.
    fn get_corrections_types(&self, corrections: &str, responder: Box<dyn ModelStreamingResponder>);
}

/// `blink::mojom::AIRewriter`.
pub trait AiRewriter {
    /// `Rewrite(input, context, pending_responder)`.
    fn rewrite(
        &self,
        input: &str,
        context: Option<&str>,
        responder: Box<dyn ModelStreamingResponder>,
    );
    /// `MeasureUsage(input, context, callback)`.
    fn measure_usage(&self, input: &str, context: &str, callback: Box<dyn FnOnce(u32)>);
}

/// `blink::mojom::AIWriter`.
pub trait AiWriter {
    /// `Write(input, context, pending_responder)`.
    fn write(
        &self,
        input: &str,
        context: Option<&str>,
        responder: Box<dyn ModelStreamingResponder>,
    );
    /// `MeasureUsage(input, context, callback)`.
    fn measure_usage(&self, input: &str, context: &str, callback: Box<dyn FnOnce(u32)>);
}

/// `blink::mojom::AISummarizer`.
pub trait AiSummarizer {
    /// `Summarize(input, context, pending_responder)`.
    fn summarize(&self, input: &str, context: &str, responder: Box<dyn ModelStreamingResponder>);
    /// `MeasureUsage(input, context, callback)`.
    fn measure_usage(&self, input: &str, context: &str, callback: Box<dyn FnOnce(u32)>);
}

/// `blink::mojom::AISemanticEmbedderTaskType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemanticEmbedderTaskType {
    SemanticSimilarity,
    Clustering,
    Classification,
    RetrievalQuery,
    RetrievalDocument,
}

/// `blink::mojom::AISemanticEmbedderEmbedOptions`. The echo embedder never reads
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SemanticEmbedderEmbedOptions {
    /// `task_type`: `None` when the page gives no task type.
    pub task_type: Option<SemanticEmbedderTaskType>,
}

/// `blink::mojom::ContentEmbedding`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentEmbedding {
    pub values: Vec<f32>,
}

/// `blink::mojom::SemanticEmbedderResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SemanticEmbedderResult {
    pub embeddings: Vec<ContentEmbedding>,
}

/// `blink::mojom::AISemanticEmbedder`.
pub trait AiSemanticEmbedder {
    /// `Embed(request_id, inputs, options, callback)`. The result is passed to
    /// `callback`; the trait does not promise that it is called synchronously.
    fn embed(
        &self,
        request_id: u64,
        inputs: &[String],
        options: Option<SemanticEmbedderEmbedOptions>,
        callback: Box<dyn FnOnce(SemanticEmbedderResult)>,
    );
    /// `CancelEmbed(request_id)`.
    fn cancel_embed(&self, request_id: u64);
}

/// The text that the echo implementations stream: the model is not available.
fn echo_text(input: &str) -> String {
    format!("Model not available in Chromium\n{input}")
}

/// Streams the echo text for `input` to `responder`, then completes. The same
/// for every echo implementation that answers with a stream.
pub(crate) fn echo_stream(input: &str, responder: &dyn ModelStreamingResponder) {
    responder.on_streaming(&echo_text(input));
    responder.on_completion();
}

/// The usage that the echo implementations report: `context_usage + input size +
/// context size`. The sum is computed as in C++ (64 bits) and then truncated to
/// 32 bits, the way the implicit conversion to `uint32_t` of the callback does.
pub(crate) fn echo_usage(context_usage: u32, input: &str, context: &str) -> u32 {
    let sum = u64::from(context_usage)
        .wrapping_add(input.len() as u64)
        .wrapping_add(context.len() as u64);
    sum as u32
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::ModelStreamingResponder;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A responder that records what it receives, for the tests.
    #[derive(Debug, Default)]
    pub(crate) struct RecordingResponder {
        pub(crate) streamed: RefCell<Vec<String>>,
        pub(crate) completions: RefCell<u32>,
    }

    /// Hands out a boxed responder that writes to `log`.
    pub(crate) struct Handle(pub(crate) Rc<RecordingResponder>);

    impl ModelStreamingResponder for Handle {
        fn on_streaming(&self, text: &str) {
            self.0.streamed.borrow_mut().push(text.to_owned());
        }
        fn on_completion(&self) {
            *self.0.completions.borrow_mut() += 1;
        }
    }

    pub(crate) fn boxed(log: &Rc<RecordingResponder>) -> Box<dyn ModelStreamingResponder> {
        Box::new(Handle(Rc::clone(log)))
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{boxed, RecordingResponder};
    use super::*;
    use std::rc::Rc;

    #[test]
    fn echo_stream_streams_the_echo_text_then_completes() {
        let log = Rc::new(RecordingResponder::default());
        echo_stream("hi", boxed(&log).as_ref());
        assert_eq!(
            vec!["Model not available in Chromium\nhi".to_owned()],
            *log.streamed.borrow()
        );
        assert_eq!(1, *log.completions.borrow());
    }

    #[test]
    fn echo_usage_adds_the_sizes() {
        assert_eq!(11, echo_usage(4, "abc", "defg"));
        assert_eq!(4, echo_usage(4, "", ""));
    }

    #[test]
    fn echo_usage_truncates_to_32_bits() {
        // 0xFFFF_FFFF + 2 = 0x1_0000_0001 in 64 bits, which is 1 in 32 bits.
        assert_eq!(1, echo_usage(u32::MAX, "ab", ""));
    }
}
