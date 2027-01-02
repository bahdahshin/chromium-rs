// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/ai/echo_ai_semantic_embedder`: an embedder that returns
//! zero vectors.

use crate::blink_ai::{
    AiSemanticEmbedder, ContentEmbedding, SemanticEmbedderEmbedOptions, SemanticEmbedderResult,
};

/// `content::EchoAISemanticEmbedder`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EchoAISemanticEmbedder;

impl EchoAISemanticEmbedder {
    pub fn new() -> Self {
        Self
    }
}

impl AiSemanticEmbedder for EchoAISemanticEmbedder {
    /// Replies at once with one embedding per input: a single 0.0 value each.
    /// The request id and the options are not used.
    fn embed(
        &self,
        _request_id: u64,
        inputs: &[String],
        _options: Option<SemanticEmbedderEmbedOptions>,
        callback: Box<dyn FnOnce(SemanticEmbedderResult)>,
    ) {
        let embeddings = inputs
            .iter()
            .map(|_| ContentEmbedding { values: vec![0.0] })
            .collect();
        callback(SemanticEmbedderResult { embeddings });
    }

    /// `Embed()` replies synchronously, so there is never anything to cancel.
    fn cancel_embed(&self, _request_id: u64) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn embed_returns_one_zero_vector_per_input() {
        let got = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&got);
        let inputs = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        EchoAISemanticEmbedder.embed(
            7,
            &inputs,
            None,
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        let result = got.borrow_mut().take().expect("the callback ran");
        assert_eq!(3, result.embeddings.len());
        for embedding in &result.embeddings {
            assert_eq!(vec![0.0f32], embedding.values);
        }
    }

    #[test]
    fn embed_with_no_inputs_returns_no_embeddings() {
        let got = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&got);
        EchoAISemanticEmbedder.embed(
            1,
            &[],
            None,
            Box::new(move |result| *sink.borrow_mut() = Some(result)),
        );
        let result = got.borrow_mut().take().expect("the callback ran");
        assert!(result.embeddings.is_empty());
    }

    #[test]
    fn cancel_embed_does_nothing() {
        EchoAISemanticEmbedder.cancel_embed(42);
    }
}
