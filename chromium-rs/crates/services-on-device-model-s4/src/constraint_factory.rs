// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/constraint_factory.h` and `.cc`.
//!
//! The C++ `ENABLE_ON_DEVICE_CONSTRAINTS` branches are the ones ported: the
//! flag is set in builds of the on-device model service.
//!
//! The llguidance library is the trait [`LlgApi`], and the ChromeML library's
//! `GetTokenizerParams` is the trait [`TokenizerParamsSource`], which
//! [`ChromeML`] implements.
//!
//! Differences from the C++:
//!
//! - The tokenizer is created on a thread of its own, as the C++ creates it on
//!   the thread pool. The waiters of the C++ `WaitableEvent` are a `Condvar`.
//!   If that thread panics, the waiters get a null tokenizer, where the C++
//!   process would have crashed.
//! - The C++ `DCHECK(task_runner_->RunsTasksInCurrentSequence())` is not
//!   checked, because the factory is not bound to a task runner here.
//! - `LOG(ERROR)` lines are written to standard error.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use chromium_base::value::{Dict, Value};
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint;
use services_device_s1::chrome_ml_api::{
    ChromeMLConstraint, ChromeMLGetTokenizerParamsV3Fn, ChromeMLModel, ChromeMLSession,
    ChromeMLTokenizeFn, ChromeMLTokenizerParamsV3,
};
use services_on_device_model_s3::chrome_ml::ChromeML;

/// `LlgTokenizer*`: an opaque handle of the llguidance library. Zero is null.
pub type LlgTokenizer = usize;
/// `LlgConstraint*`: an opaque handle of the llguidance library. Zero is null.
pub type LlgConstraint = usize;

/// `LlgTokenizerInitV2`, with the byte and string buffers of the C++ as slices.
#[derive(Clone, Copy, Debug)]
pub struct LlgTokenizerInit<'a> {
    pub vocab_size: u32,
    pub tok_eos: u32,
    pub token_lens: Option<&'a [u32]>,
    pub token_bytes: Option<&'a [u8]>,
    pub tokenizer_json: Option<&'a str>,
    pub tokenize_fn: Option<ChromeMLTokenizeFn>,
    pub tokenize_user_data: usize,
    pub tok_eos_extra: &'a [u32],
}

/// The llguidance library, as the calls that the constraint factory makes.
///
/// `new_constraint_json` and `new_constraint_regex` do what the C++ does
/// between `llg_constraint_init_set_defaults` and the constructor: the init
/// struct is inside the implementation.
pub trait LlgApi: Send + Sync {
    /// `llg_new_tokenizer_v2`. The error is the text of the library's error.
    fn new_tokenizer_v2(&self, init: &LlgTokenizerInit<'_>) -> Result<LlgTokenizer, String>;
    /// `llg_free_tokenizer`.
    fn free_tokenizer(&self, tokenizer: LlgTokenizer);
    /// `llg_tokenize_bytes`. Writes at most `out.len()` tokens, and returns how
    /// many tokens the bytes make.
    fn tokenize_bytes(&self, tokenizer: LlgTokenizer, bytes: &[u8], out: &mut [u32]) -> usize;
    /// `llg_new_constraint_json`.
    fn new_constraint_json(&self, tokenizer: LlgTokenizer, json_schema: &str) -> LlgConstraint;
    /// `llg_new_constraint_regex`.
    fn new_constraint_regex(&self, tokenizer: LlgTokenizer, regex: &str) -> LlgConstraint;
    /// `llg_get_error`: `None` when there is no error.
    fn constraint_error(&self, constraint: LlgConstraint) -> Option<String>;
    /// `llg_free_constraint`.
    fn free_constraint(&self, constraint: LlgConstraint);
    /// `llg_compute_mask`: the status, which is negative on failure.
    fn compute_mask(&self, constraint: LlgConstraint) -> i32;
    /// `llg_commit_token`: the status, which is negative on failure.
    fn commit_token(&self, constraint: LlgConstraint, token: u32) -> i32;
}

/// `ChromeML::GetTokenizerParams`, which the constraint factory calls.
pub trait TokenizerParamsSource {
    /// Calls `fn_` with the tokenizer parameters, and returns whether it did.
    fn get_tokenizer_params(
        &self,
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool;
}

impl TokenizerParamsSource for ChromeML {
    fn get_tokenizer_params(
        &self,
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool {
        ChromeML::get_tokenizer_params(self, model, session, fn_)
    }
}

/// `LOG(ERROR)`.
fn log_error(message: &str) {
    eprintln!("{message}");
}

/// The JSON whitespace pattern of the constraint: at most 16 horizontal spaces
/// or tabs inline, or up to 16 trailing ones, one newline and up to 32
/// indentation ones. The explicit ASCII classes are used because llguidance
/// compiles JSON regexes in Unicode mode, where `\s` matches more. See
/// crbug.com/578135049.
const DEFAULT_JSON_WHITESPACE_PATTERN: &str = r"[ \t]{1,16}|[ \t]{0,16}\r?\n[ \t]{0,32}";

/// `ApplyDefaultJsonSchemaOptions`: adds the `x-guidance` entry with the
/// whitespace pattern to the root object of `json_schema`. `None` when the
/// schema is not a JSON object, already has `x-guidance`, or cannot be
/// extended.
fn apply_default_json_schema_options(json_schema: &str) -> Option<String> {
    let Some(parsed) = Value::from_json(json_schema) else {
        log_error("JSON schema constraint must be a JSON object.");
        return None;
    };
    let Some(schema_dict) = parsed.as_dict() else {
        log_error("JSON schema constraint must be a JSON object.");
        return None;
    };
    if schema_dict.contains_key("x-guidance") {
        log_error("x-guidance is not supported in JSON schema constraints.");
        return None;
    }

    let mut x_guidance_dict = Dict::new();
    x_guidance_dict.insert(
        "whitespace_pattern".to_owned(),
        Value::from(DEFAULT_JSON_WHITESPACE_PATTERN),
    );
    let x_guidance_json = Value::Dict(x_guidance_dict).to_json();

    // The `x-guidance` entry is spliced onto the raw text of the root object,
    // rather than written from `schema_dict`: the dictionary sorts its keys,
    // and llguidance keeps and enforces the order of `properties`.
    let trimmed = json_schema.trim_end_matches([' ', '\t', '\n', '\r']);
    let body = trimmed.strip_suffix('}')?;
    let separator = if schema_dict.is_empty() { "" } else { "," };
    Some(format!(
        "{body}{separator}\"x-guidance\":{x_guidance_json}}}"
    ))
}

/// The C++ `c_str()` of a `std::string`: the text up to the first NUL.
fn c_str(text: &str) -> &str {
    text.split('\0').next().unwrap_or_default()
}

/// `TokenizerParamsCopy`: the parts of the tokenizer parameters of the library
/// that the factory keeps. They are copied, because the library's buffers are
/// only valid during the callback.
#[derive(Clone, Debug, Default)]
struct TokenizerParamsCopy {
    vocab_size: u32,
    eos_token_ids: Vec<u32>,
    token_lens: Vec<u32>,
    token_bytes: Vec<u8>,
    tokenizer_json_file_content: Option<String>,
    tokenize_fn: Option<ChromeMLTokenizeFn>,
    tokenize_user_data: usize,
}

impl TokenizerParamsCopy {
    /// `TokenizerParamsCopy::Copy`. `None` when a buffer is shorter than the
    /// library's sizes say it is, which the C++ would read past.
    fn copy(params: &ChromeMLTokenizerParamsV3) -> Option<Self> {
        let mut copy = Self {
            vocab_size: params.vocab_size,
            eos_token_ids: params.eos_token_ids.clone(),
            ..Self::default()
        };

        // The C++ reads `vocab_size` entries, and only when the pointer is set.
        // An empty vector is the null pointer here.
        if !params.token_lens.is_empty() {
            let count = usize::try_from(params.vocab_size).ok()?;
            let Some(lens) = params.token_lens.get(..count) else {
                log_error("Tokenizer token_lens is shorter than vocab_size.");
                return None;
            };
            copy.token_lens = lens.to_vec();
        }

        if !params.token_bytes.is_empty() {
            // The byte count is the sum of the token lengths.
            let bytes_len = copy
                .token_lens
                .iter()
                .fold(0usize, |sum, &len| sum.saturating_add(len as usize));
            let Some(bytes) = params.token_bytes.get(..bytes_len) else {
                log_error("Tokenizer token_bytes is shorter than its token lengths.");
                return None;
            };
            copy.token_bytes = bytes.to_vec();
        }

        copy.tokenizer_json_file_content = params.tokenizer_json_file_content.clone();
        copy.tokenize_fn = params.tokenize_fn;
        copy.tokenize_user_data = params.tokenize_user_data;
        Some(copy)
    }

    /// `CreateTokenizer`: a null tokenizer when the library fails.
    fn create_tokenizer(&self, llg: &dyn LlgApi) -> LlgTokenizer {
        assert!(
            !self.eos_token_ids.is_empty(),
            "CHECK_GT(eos_token_ids_.size(), 0u)"
        );
        let extra_eos: &[u32] = if self.eos_token_ids.len() > 1 {
            &self.eos_token_ids[1..]
        } else {
            &[]
        };
        let init = LlgTokenizerInit {
            vocab_size: self.vocab_size,
            tok_eos: self.eos_token_ids[0],
            token_lens: (!self.token_lens.is_empty()).then_some(self.token_lens.as_slice()),
            token_bytes: (!self.token_bytes.is_empty()).then_some(self.token_bytes.as_slice()),
            tokenizer_json: self.tokenizer_json_file_content.as_deref().map(c_str),
            tokenize_fn: self.tokenize_fn,
            tokenize_user_data: self.tokenize_user_data,
            tok_eos_extra: extra_eos,
        };
        match llg.new_tokenizer_v2(&init) {
            Ok(tokenizer) => tokenizer,
            Err(error) => {
                log_error(&format!("Error creating tokenizer: {error}"));
                0
            }
        }
    }
}

/// The tokenizer, and whether its creation has finished (the C++
/// `tokenizer_initialized_` event with a manual reset).
#[derive(Default)]
struct TokenizerSlot {
    state: Mutex<SlotState>,
    initialized: Condvar,
}

#[derive(Default)]
struct SlotState {
    signaled: bool,
    tokenizer: LlgTokenizer,
}

impl TokenizerSlot {
    fn signal(&self, tokenizer: LlgTokenizer) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.tokenizer = tokenizer;
        state.signaled = true;
        self.initialized.notify_all();
    }

    fn wait(&self) -> LlgTokenizer {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while !state.signaled {
            state = self
                .initialized
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.tokenizer
    }
}

/// Signals the slot when dropped, so a thread that stops early still wakes the
/// waiters. The tokenizer is the value at that time.
struct SignalOnDrop {
    slot: Arc<TokenizerSlot>,
    tokenizer: LlgTokenizer,
}

impl Drop for SignalOnDrop {
    fn drop(&mut self) {
        self.slot.signal(self.tokenizer);
    }
}

/// `ml::ConstraintFactory`: creates the decoding constraints of a session.
pub struct ConstraintFactory {
    chrome_ml: &'static dyn TokenizerParamsSource,
    llg: Arc<dyn LlgApi>,
    tokenizer_initialized: Arc<TokenizerSlot>,
    is_initialization_started: bool,
}

impl ConstraintFactory {
    /// `ConstraintFactory::Create`.
    pub fn create(
        chrome_ml: &'static dyn TokenizerParamsSource,
        llg: Arc<dyn LlgApi>,
    ) -> ConstraintFactory {
        ConstraintFactory {
            chrome_ml,
            llg,
            tokenizer_initialized: Arc::new(TokenizerSlot::default()),
            is_initialization_started: false,
        }
    }

    /// `InitializeTokenizer`: reads the tokenizer parameters of the model, and
    /// creates the tokenizer on another thread. Does nothing after the first
    /// call.
    pub fn initialize_tokenizer(&mut self, model: ChromeMLModel, session: ChromeMLSession) {
        if self.is_initialization_started {
            return;
        }
        self.is_initialization_started = true;

        let params_copy: Rc<RefCell<Option<TokenizerParamsCopy>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&params_copy);
        let callback: ChromeMLGetTokenizerParamsV3Fn =
            Rc::new(move |params: &ChromeMLTokenizerParamsV3| {
                *sink.borrow_mut() = TokenizerParamsCopy::copy(params);
            });
        // The result is not used: without parameters there is no copy below.
        let _ = self
            .chrome_ml
            .get_tokenizer_params(model, session, &callback);
        let copy = params_copy.borrow_mut().take();

        let Some(copy) = copy else {
            self.tokenizer_initialized.signal(0);
            return;
        };

        let finish = SignalOnDrop {
            slot: Arc::clone(&self.tokenizer_initialized),
            tokenizer: 0,
        };
        let llg = Arc::clone(&self.llg);
        let spawned = std::thread::Builder::new().spawn(move || {
            // Moves the whole guard in, not only its field, so that it signals
            // when this closure ends.
            let mut finish = finish;
            finish.tokenizer = copy.create_tokenizer(&*llg);
        });
        // If the thread does not start, the closure is dropped, which signals
        // the slot with a null tokenizer.
        drop(spawned);
    }

    /// `GetTokenizer`: waits for the tokenizer. Only valid once
    /// `initialize_tokenizer` has been called.
    fn get_tokenizer(&self) -> LlgTokenizer {
        assert!(
            self.is_initialization_started,
            "CHECK(is_initialization_started_)"
        );
        self.tokenizer_initialized.wait()
    }

    /// `CreateConstraint`: the constraint for `response_constraint`, with the
    /// tokens of `prefix` already applied. Zero when it cannot be made.
    pub fn create_constraint(
        &mut self,
        session: ChromeMLSession,
        model: ChromeMLModel,
        response_constraint: &ResponseConstraint,
        prefix: Option<&str>,
    ) -> ChromeMLConstraint {
        self.initialize_tokenizer(model, session);
        let tokenizer = self.get_tokenizer();
        if tokenizer == 0 {
            return 0;
        }
        make_constraint(self.llg.as_ref(), tokenizer, response_constraint, prefix)
    }
}

impl Drop for ConstraintFactory {
    /// Waits for the tokenizer, if it was started, and frees it.
    fn drop(&mut self) {
        if self.is_initialization_started {
            let tokenizer = self.get_tokenizer();
            if tokenizer != 0 {
                self.llg.free_tokenizer(tokenizer);
            }
        }
    }
}

/// `MakeConstraint`: the constraint for `response_constraint`. Zero on error.
fn make_constraint(
    llg: &dyn LlgApi,
    tokenizer: LlgTokenizer,
    response_constraint: &ResponseConstraint,
    prefix: Option<&str>,
) -> ChromeMLConstraint {
    let constraint: LlgConstraint = match response_constraint {
        ResponseConstraint::JsonSchema(raw_schema) => {
            if raw_schema.contains('\0') {
                log_error("JSON schema constraint contains embedded NUL.");
                return 0;
            }
            let Some(json_schema) = apply_default_json_schema_options(raw_schema) else {
                return 0;
            };
            llg.new_constraint_json(tokenizer, &json_schema)
        }
        ResponseConstraint::Regex(raw_regex) => {
            if raw_regex.contains('\0') {
                log_error("Regex constraint contains embedded NUL.");
                return 0;
            }
            llg.new_constraint_regex(tokenizer, raw_regex)
        }
        ResponseConstraint::UnknownType(_) => {
            log_error("Unknown constraint type.");
            return 0;
        }
    };
    if let Some(error) = llg.constraint_error(constraint) {
        log_error(&format!("Error creating constraint: {error}"));
        llg.free_constraint(constraint);
        return 0;
    }

    // Applies the model prefix, so that the response continues in the right
    // state of the constraint.
    if let Some(prefix) = prefix {
        let bytes = prefix.as_bytes();
        // The first call only counts the tokens.
        let token_count = llg.tokenize_bytes(tokenizer, bytes, &mut []);
        let mut tokens = vec![0u32; token_count];
        llg.tokenize_bytes(tokenizer, bytes, &mut tokens);
        for token in tokens {
            if llg.compute_mask(constraint) < 0 {
                log_error("Error computing mask for prompt prefix.");
                llg.free_constraint(constraint);
                return 0;
            }
            if llg.commit_token(constraint, token) < 0 {
                log_error("Error matching prompt prefix.");
                llg.free_constraint(constraint);
                return 0;
            }
        }
    }
    constraint
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint;

    /// The pattern as it is written in the JSON of the `x-guidance` entry: the
    /// backslashes are escaped.
    const ESCAPED_PATTERN: &str = r"[ \\t]{1,16}|[ \\t]{0,16}\\r?\\n[ \\t]{0,32}";

    #[test]
    fn json_schema_gets_the_whitespace_pattern_after_its_own_keys() {
        let result = apply_default_json_schema_options(r#"{"type":"object"}"#);
        assert_eq!(
            result.as_deref(),
            Some(
                format!(
                    r#"{{"type":"object","x-guidance":{{"whitespace_pattern":"{ESCAPED_PATTERN}"}}}}"#
                )
                .as_str()
            )
        );
    }

    #[test]
    fn empty_object_gets_no_separator() {
        let result = apply_default_json_schema_options("{}");
        assert_eq!(
            result.as_deref(),
            Some(
                format!(r#"{{"x-guidance":{{"whitespace_pattern":"{ESCAPED_PATTERN}"}}}}"#)
                    .as_str()
            )
        );
    }

    #[test]
    fn trailing_whitespace_is_trimmed_before_the_root_brace() {
        let result = apply_default_json_schema_options("{\"a\":1} \t\r\n");
        assert_eq!(
            result.as_deref(),
            Some(
                format!(r#"{{"a":1,"x-guidance":{{"whitespace_pattern":"{ESCAPED_PATTERN}"}}}}"#)
                    .as_str()
            )
        );
    }

    #[test]
    fn schema_that_is_not_an_object_is_rejected() {
        assert_eq!(apply_default_json_schema_options("[1]"), None);
        assert_eq!(apply_default_json_schema_options("\"text\""), None);
        assert_eq!(apply_default_json_schema_options("{\"a\":"), None);
    }

    #[test]
    fn schema_with_x_guidance_is_rejected() {
        assert_eq!(
            apply_default_json_schema_options(r#"{"x-guidance":{}}"#),
            None
        );
    }

    #[test]
    fn c_str_stops_at_the_first_nul() {
        assert_eq!(c_str("ab\0cd"), "ab");
        assert_eq!(c_str("abc"), "abc");
        assert_eq!(c_str(""), "");
    }

    /// An llguidance library that records its calls. A tokenizer is 42. The
    /// constraint is 7, or 0 when `fail_constraint` is set.
    #[derive(Default)]
    struct FakeLlg {
        calls: Mutex<Vec<String>>,
        fail_constraint: bool,
        fail_commit_at: Option<usize>,
    }

    impl FakeLlg {
        fn record(&self, call: String) {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(call);
        }

        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl LlgApi for FakeLlg {
        fn new_tokenizer_v2(&self, init: &LlgTokenizerInit<'_>) -> Result<LlgTokenizer, String> {
            self.record(format!(
                "new_tokenizer vocab={} eos={} extra={:?}",
                init.vocab_size, init.tok_eos, init.tok_eos_extra
            ));
            Ok(42)
        }
        fn free_tokenizer(&self, tokenizer: LlgTokenizer) {
            self.record(format!("free_tokenizer {tokenizer}"));
        }
        fn tokenize_bytes(&self, _tokenizer: LlgTokenizer, bytes: &[u8], out: &mut [u32]) -> usize {
            // One token per byte, with the byte as its value.
            for (slot, &byte) in out.iter_mut().zip(bytes) {
                *slot = u32::from(byte);
            }
            bytes.len()
        }
        fn new_constraint_json(
            &self,
            _tokenizer: LlgTokenizer,
            json_schema: &str,
        ) -> LlgConstraint {
            self.record(format!("new_json {json_schema}"));
            if self.fail_constraint {
                0
            } else {
                7
            }
        }
        fn new_constraint_regex(&self, _tokenizer: LlgTokenizer, regex: &str) -> LlgConstraint {
            self.record(format!("new_regex {regex}"));
            if self.fail_constraint {
                0
            } else {
                7
            }
        }
        fn constraint_error(&self, constraint: LlgConstraint) -> Option<String> {
            (constraint == 0).then(|| "bad schema".to_owned())
        }
        fn free_constraint(&self, constraint: LlgConstraint) {
            self.record(format!("free_constraint {constraint}"));
        }
        fn compute_mask(&self, _constraint: LlgConstraint) -> i32 {
            self.record("compute_mask".to_owned());
            0
        }
        fn commit_token(&self, _constraint: LlgConstraint, token: u32) -> i32 {
            let index = self
                .calls()
                .iter()
                .filter(|call| call.starts_with("commit_token"))
                .count();
            self.record(format!("commit_token {token}"));
            if self.fail_commit_at == Some(index) {
                -1
            } else {
                0
            }
        }
    }

    /// `ChromeML::GetTokenizerParams` for a fixed set of parameters. `None`
    /// means the library gives no parameters.
    struct FakeParams {
        params: Option<ChromeMLTokenizerParamsV3>,
    }

    impl TokenizerParamsSource for FakeParams {
        fn get_tokenizer_params(
            &self,
            _model: ChromeMLModel,
            _session: ChromeMLSession,
            fn_: &ChromeMLGetTokenizerParamsV3Fn,
        ) -> bool {
            match &self.params {
                Some(params) => {
                    fn_(params);
                    true
                }
                None => false,
            }
        }
    }

    fn params() -> ChromeMLTokenizerParamsV3 {
        ChromeMLTokenizerParamsV3 {
            vocab_size: 2,
            eos_token_ids: vec![2, 3, 4],
            token_lens: vec![1, 2],
            token_bytes: b"abc".to_vec(),
            tokenizer_json_file_content: Some("{\"tok\":1}".to_owned()),
            tokenize_fn: None,
            tokenize_user_data: 5,
        }
    }

    fn factory(params: Option<ChromeMLTokenizerParamsV3>, llg: Arc<FakeLlg>) -> ConstraintFactory {
        let source: &'static FakeParams = Box::leak(Box::new(FakeParams { params }));
        ConstraintFactory::create(source, llg)
    }

    #[test]
    fn copy_takes_the_sizes_the_library_gives() {
        let copy = TokenizerParamsCopy::copy(&params()).expect("copies");
        assert_eq!(copy.vocab_size, 2);
        assert_eq!(copy.eos_token_ids, vec![2, 3, 4]);
        assert_eq!(copy.token_lens, vec![1, 2]);
        assert_eq!(copy.token_bytes, b"abc".to_vec());
        assert_eq!(copy.tokenize_user_data, 5);
    }

    #[test]
    fn copy_rejects_buffers_shorter_than_the_library_sizes() {
        let mut short_lens = params();
        short_lens.vocab_size = 3;
        short_lens.token_lens = vec![1];
        assert!(TokenizerParamsCopy::copy(&short_lens).is_none());

        let mut short_bytes = params();
        short_bytes.token_bytes = b"a".to_vec();
        assert!(TokenizerParamsCopy::copy(&short_bytes).is_none());
    }

    #[test]
    fn copy_of_empty_buffers_is_empty() {
        let mut none = params();
        none.token_lens.clear();
        none.token_bytes.clear();
        let copy = TokenizerParamsCopy::copy(&none).expect("copies");
        assert!(copy.token_lens.is_empty());
        assert!(copy.token_bytes.is_empty());
    }

    #[test]
    fn create_constraint_uses_the_tokenizer_and_the_json_schema() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(Some(params()), llg.clone());
        let constraint = factory.create_constraint(
            1,
            2,
            &ResponseConstraint::JsonSchema(r#"{"type":"object"}"#.to_owned()),
            None,
        );
        assert_eq!(constraint, 7);
        let calls = llg.calls();
        assert_eq!(calls[0], "new_tokenizer vocab=2 eos=2 extra=[3, 4]");
        assert!(calls[1].starts_with("new_json {\"type\":\"object\",\"x-guidance\""));
    }

    #[test]
    fn the_tokenizer_is_freed_when_the_factory_goes() {
        let llg = Arc::new(FakeLlg::default());
        {
            let mut factory = factory(Some(params()), llg.clone());
            factory.initialize_tokenizer(1, 2);
        }
        assert_eq!(
            llg.calls().last().map(String::as_str),
            Some("free_tokenizer 42")
        );
    }

    #[test]
    fn no_parameters_means_no_tokenizer_and_no_constraint() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(None, llg.clone());
        let constraint =
            factory.create_constraint(1, 2, &ResponseConstraint::Regex("a+".to_owned()), None);
        assert_eq!(constraint, 0);
        assert!(llg.calls().is_empty());
    }

    #[test]
    fn nul_in_a_schema_gives_no_constraint() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(Some(params()), llg.clone());
        let constraint = factory.create_constraint(
            1,
            2,
            &ResponseConstraint::JsonSchema("{\"a\":\"\0\"}".to_owned()),
            None,
        );
        assert_eq!(constraint, 0);
        // Only the tokenizer was made.
        assert_eq!(llg.calls().len(), 1);
    }

    #[test]
    fn unknown_constraint_type_gives_no_constraint() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(Some(params()), llg.clone());
        let constraint =
            factory.create_constraint(1, 2, &ResponseConstraint::UnknownType(true), None);
        assert_eq!(constraint, 0);
    }

    #[test]
    fn a_constraint_with_an_error_is_freed_and_gives_zero() {
        let llg = Arc::new(FakeLlg {
            fail_constraint: true,
            ..FakeLlg::default()
        });
        let mut factory = factory(Some(params()), llg.clone());
        let constraint =
            factory.create_constraint(1, 2, &ResponseConstraint::Regex("(".to_owned()), None);
        assert_eq!(constraint, 0);
        assert!(llg.calls().contains(&"free_constraint 0".to_owned()));
    }

    #[test]
    fn prefix_tokens_are_committed_in_order() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(Some(params()), llg.clone());
        let constraint = factory.create_constraint(
            1,
            2,
            &ResponseConstraint::Regex("a+".to_owned()),
            Some("hi"),
        );
        assert_eq!(constraint, 7);
        let commits: Vec<String> = llg
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("commit_token"))
            .collect();
        assert_eq!(
            commits,
            vec![
                format!("commit_token {}", u32::from(b'h')),
                format!("commit_token {}", u32::from(b'i')),
            ]
        );
    }

    #[test]
    fn a_failed_prefix_commit_frees_the_constraint_and_gives_zero() {
        let llg = Arc::new(FakeLlg {
            fail_commit_at: Some(1),
            ..FakeLlg::default()
        });
        let mut factory = factory(Some(params()), llg.clone());
        let constraint = factory.create_constraint(
            1,
            2,
            &ResponseConstraint::Regex("a+".to_owned()),
            Some("hi"),
        );
        assert_eq!(constraint, 0);
        assert!(llg.calls().contains(&"free_constraint 7".to_owned()));
    }

    #[test]
    fn a_second_initialization_does_nothing() {
        let llg = Arc::new(FakeLlg::default());
        let mut factory = factory(Some(params()), llg.clone());
        factory.initialize_tokenizer(1, 2);
        factory.initialize_tokenizer(1, 2);
        // Waits for the thread that creates the tokenizer.
        assert_eq!(factory.get_tokenizer(), 42);
        let tokenizers = llg
            .calls()
            .iter()
            .filter(|call| call.starts_with("new_tokenizer"))
            .count();
        assert_eq!(tokenizers, 1);
    }
}
