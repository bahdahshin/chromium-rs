// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/decision/laya_query_adapter.{h,cc}`.
//!
//! SentencePiece is a third-party library. It is taken as the traits
//! [`SentencePieceLoader`] and [`SentencePieceProcessor`], which the caller
//! supplies. All other logic is ported.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;

/// Why a serialized SentencePiece model could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SentencePieceLoadError {
    /// The bytes are not a serialized `sentencepiece::ModelProto`.
    ParseModelProto,
    /// The model was parsed, but the processor could not be loaded. The
    /// string is the status message.
    Load(String),
}

/// Loads a serialized `sentencepiece::ModelProto` into a processor. Stands in
/// for `ModelProto::ParseFromArray` followed by `SentencePieceProcessor::Load`.
pub trait SentencePieceLoader {
    /// Loads the model from `sp_proto_bytes`.
    fn load(
        &self,
        sp_proto_bytes: &[u8],
    ) -> Result<Box<dyn SentencePieceProcessor>, SentencePieceLoadError>;
}

/// The methods of `sentencepiece::SentencePieceProcessor` that the adapter
/// uses.
pub trait SentencePieceProcessor {
    /// `PieceToId`: the ID of `piece`. Unknown pieces map to the unknown ID.
    fn piece_to_id(&self, piece: &str) -> i32;
    /// `IsUnknown`: whether `id` is the unknown piece.
    fn is_unknown(&self, id: i32) -> bool;
    /// `Encode`: the piece IDs of `text`, or the error message.
    fn encode(&self, text: &str) -> Result<Vec<i32>, String>;
}

/// Question type IDs matching the model's `qtype` tensor and `temperature`
/// metadata buffer (note: order differs from `mojom::DecisionQuestionType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum QuestionType {
    Choice = 0,
    Score = 1,
    Boolean = 2,
}

impl QuestionType {
    /// `std::to_underlying`.
    pub fn to_underlying(self) -> i32 {
        self as i32
    }
}

/// Returns Laya's trained prompt prefix ("noul" is its boolean type name).
fn get_question_type_name(question_type: QuestionType) -> &'static str {
    match question_type {
        QuestionType::Choice => "choice",
        QuestionType::Score => "score",
        QuestionType::Boolean => "noul",
    }
}

/// `base::TrimWhitespaceASCII(text, TRIM_ALL).empty()`.
fn is_blank(text: &str) -> bool {
    trim_ascii_whitespace(text).is_empty()
}

fn render_option(opt: &mojom::DecisionOption, index: usize, question_type: QuestionType) -> String {
    if question_type == QuestionType::Score {
        let desc: &str = if is_blank(&opt.description) {
            &opt.label
        } else {
            &opt.description
        };
        return format!("level {index}: {desc}");
    }
    if is_blank(&opt.description) {
        return opt.label.clone();
    }
    format!("{}: {}", opt.label, opt.description)
}

/// Tokenizes input text, constructed from a serialized SentencePiece
/// tokenizer.
pub struct Tokenizer {
    processor: Option<Box<dyn SentencePieceProcessor>>,
    cls_token_id: i32,
    sep_token_id: i32,
    pad_token_id: i32,
    mask_token_id: i32,
}

impl Default for Tokenizer {
    fn default() -> Self {
        Self::new()
    }
}

impl Tokenizer {
    /// A tokenizer that is not initialized.
    pub fn new() -> Self {
        Self {
            processor: None,
            cls_token_id: -1,
            sep_token_id: -1,
            pad_token_id: -1,
            mask_token_id: -1,
        }
    }

    /// Loads the SentencePiece model from `sp_proto_bytes` and resolves the
    /// required special token IDs. On error the tokenizer is unchanged.
    pub fn initialize(
        &mut self,
        loader: &dyn SentencePieceLoader,
        sp_proto_bytes: &[u8],
    ) -> Result<(), String> {
        let sp = loader.load(sp_proto_bytes).map_err(|error| match error {
            SentencePieceLoadError::ParseModelProto => {
                "Failed to parse embedded sentencepiece::ModelProto.".to_string()
            }
            SentencePieceLoadError::Load(message) => {
                format!("Failed to load SentencePieceProcessor: {message}")
            }
        })?;

        // English models use [CLS]/[SEP]/etc.; multilingual models use <bos>/<eos>.
        let resolve_piece = |a: &str, b: &str| -> Result<i32, String> {
            let mut id = sp.piece_to_id(a);
            if id < 0 || sp.is_unknown(id) {
                id = sp.piece_to_id(b);
            }
            if id < 0 || sp.is_unknown(id) {
                return Err(format!(
                    "SentencePiece model missing required token: {a} / {b}"
                ));
            }
            Ok(id)
        };
        let cls_id = resolve_piece("[CLS]", "<bos>")?;
        let sep_id = resolve_piece("[SEP]", "<eos>")?;
        let pad_id = resolve_piece("[PAD]", "<pad>")?;
        let mask_id = resolve_piece("[MASK]", "<mask>")?;

        self.processor = Some(sp);
        self.cls_token_id = cls_id;
        self.sep_token_id = sep_id;
        self.pad_token_id = pad_id;
        self.mask_token_id = mask_id;
        Ok(())
    }

    /// Whether a model has been loaded.
    pub fn is_initialized(&self) -> bool {
        self.processor.is_some()
    }

    /// Encodes `text` into a sequence of SentencePiece token IDs, stripping any
    /// reserved special token IDs (`cls`, `sep`, `pad`, `mask`).
    pub fn tokenize(&self, text: &str) -> Vec<i32> {
        let processor = match &self.processor {
            Some(processor) if !text.is_empty() => processor,
            _ => return Vec::new(),
        };
        let mut sanitized = text.to_string();
        for token in [
            "[CLS]", "<bos>", "[SEP]", "<eos>", "[PAD]", "<pad>", "[MASK]", "<mask>",
        ] {
            sanitized = sanitized.replace(token, " ");
        }
        let Ok(sp_ids) = processor.encode(&sanitized) else {
            return Vec::new();
        };
        sp_ids
            .into_iter()
            .filter(|&id| {
                id != self.cls_token_id
                    && id != self.sep_token_id
                    && id != self.pad_token_id
                    && id != self.mask_token_id
            })
            .collect()
    }

    /// Start-of-sequence classification token (`[CLS]` or `<bos>`).
    pub fn cls_token_id(&self) -> i32 {
        self.cls_token_id
    }

    /// Segment separator and end-of-sequence token (`[SEP]` or `<eos>`).
    pub fn sep_token_id(&self) -> i32 {
        self.sep_token_id
    }

    /// Padding token used to right-pad sequences (`[PAD]` or `<pad>`).
    pub fn pad_token_id(&self) -> i32 {
        self.pad_token_id
    }

    /// Marker token placed before each candidate option (`[MASK]` or `<mask>`).
    pub fn mask_token_id(&self) -> i32 {
        self.mask_token_id
    }
}

/// Metadata for one question: the number of options that fit and the cached
/// token prefix.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct QuestionInfo {
    pub num_options: usize,
    pub prefix_ids: Vec<i32>,
}

impl QuestionInfo {
    /// Creates the metadata for one question.
    pub fn new(num_options: usize, prefix_ids: Vec<i32>) -> Self {
        Self {
            num_options,
            prefix_ids,
        }
    }
}

/// Converts a `mojom::DecisionQuery` and runtime `input` text into the tensor
/// inputs expected by the Laya model. See README.md for the query format.
///
/// Each instance is bound to a single `DecisionQuery` and can be reused to
/// evaluate multiple inputs against that query.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LayaQueryAdapter {
    max_seq_len: usize,
    questions: Vec<QuestionInfo>,
    marker_pos: Vec<i32>,
    marker_mask: Vec<i32>,
    question_type: Vec<i32>,
}

const MAX_QUESTIONS: usize = 16;
// Framing tokens in `[CLS] <head> [SEP] [MASK] <opt>... [SEP] <input> [SEP]`.
const NUM_FRAMING_TOKENS: usize = 4;
// Minimum token budget reserved for runtime `<input>` tokens.
const MIN_INPUT_TOKENS: usize = 4;
// Maximum tokens per rendered option (excluding its leading `[MASK]` token).
const MAX_OPTION_TOKENS: usize = 48;
// Minimum tokens per option (including its leading `[MASK]` token) when
// truncating options to fit the sequence budget.
const MIN_OPTION_TOKENS: usize = 4;
// Preferred minimum token budget for `<head>` before truncating options.
const TARGET_HEAD_TOKENS: usize = 16;
// Minimum token budget reserved for `<head>`.
const MIN_HEAD_TOKENS: usize = 8;

impl LayaQueryAdapter {
    fn new(max_seq_len: usize) -> Self {
        Self {
            max_seq_len,
            ..Self::default()
        }
    }

    /// Preprocesses `query` into cached token prefixes and option marker
    /// metadata.
    ///
    /// # Panics
    ///
    /// Panics if a marker position does not fit in `i32`, as the C++
    /// `base::checked_cast` CHECK does.
    pub fn create(
        query: &mojom::DecisionQuery,
        tokenizer: &Tokenizer,
        max_seq_len: usize,
        max_options: usize,
    ) -> Result<LayaQueryAdapter, String> {
        if !tokenizer.is_initialized() {
            return Err("Tokenizer is not initialized.".to_string());
        }
        if max_seq_len <= NUM_FRAMING_TOKENS + MIN_INPUT_TOKENS {
            return Err("max_seq_len is too small.".to_string());
        }
        if query.questions.is_empty() {
            return Err("DecisionQuery must contain at least one question.".to_string());
        }
        if query.questions.len() > MAX_QUESTIONS {
            return Err("DecisionQuery exceeds maximum question count.".to_string());
        }

        let mut adapter = LayaQueryAdapter::new(max_seq_len);
        let head_max_len = max_seq_len - NUM_FRAMING_TOKENS - MIN_INPUT_TOKENS;
        adapter.questions.reserve(query.questions.len());

        for q in &query.questions {
            if q.options.len() < 2 {
                return Err("DecisionQuestion must have at least two options.".to_string());
            }
            if q.r#type == mojom::DecisionQuestionType::kBoolean && q.options.len() != 2 {
                return Err("Boolean DecisionQuestion must have exactly two options.".to_string());
            }
            // The C++ note (crbug.com/565849508) notes that `DecisionModelSchemaCompiler`
            // and Blink `ValidateQuestions` allow up to `kMaxChoiceOptions` (26, potentially
            // scaling higher) options, while Laya's `max_options` capacity is 16.
            if q.options.len() > max_options {
                return Err("DecisionQuestion exceeds max_options.".to_string());
            }

            let question_type = match q.r#type {
                mojom::DecisionQuestionType::kChoice => QuestionType::Choice,
                mojom::DecisionQuestionType::kScore => QuestionType::Score,
                mojom::DecisionQuestionType::kBoolean => QuestionType::Boolean,
            };

            let head_text = format!(
                "{} question: {}",
                get_question_type_name(question_type),
                q.prompt
            );
            let mut head_ids = tokenizer.tokenize(&head_text);

            let mut all_option_ids: Vec<Vec<i32>> = Vec::with_capacity(q.options.len());
            let mut total_option_tokens: usize = 0;
            for (i, option) in q.options.iter().enumerate() {
                let mut tokenized =
                    tokenizer.tokenize(&format!(" {}", render_option(option, i, question_type)));
                if tokenized.len() > MAX_OPTION_TOKENS {
                    tokenized.truncate(MAX_OPTION_TOKENS);
                }
                let mut option_ids = Vec::with_capacity(1 + tokenized.len());
                option_ids.push(tokenizer.mask_token_id());
                option_ids.extend_from_slice(&tokenized);
                total_option_tokens += option_ids.len();
                all_option_ids.push(option_ids);
            }

            // If the tokenized options leave fewer than `TARGET_HEAD_TOKENS` tokens
            // for `head_ids` within `head_max_len`, uniformly truncate each option
            // (to at least `MIN_OPTION_TOKENS` tokens) so the question prompt still
            // gets at least `TARGET_HEAD_TOKENS` (or `MIN_HEAD_TOKENS` when
            // `head_max_len` is tight) tokens of budget.
            let mut remaining_head_budget = head_max_len.saturating_sub(total_option_tokens);
            if remaining_head_budget < TARGET_HEAD_TOKENS && !all_option_ids.is_empty() {
                let min_option_total = all_option_ids.len().saturating_mul(MIN_OPTION_TOKENS);
                let reserved_head = if head_max_len >= TARGET_HEAD_TOKENS + min_option_total {
                    TARGET_HEAD_TOKENS
                } else {
                    head_max_len.min(MIN_HEAD_TOKENS)
                };
                let avail = head_max_len.saturating_sub(reserved_head);
                let per = MIN_OPTION_TOKENS.max(avail / all_option_ids.len());
                total_option_tokens = 0;
                for o in &mut all_option_ids {
                    if o.len() > per {
                        o.truncate(per);
                    }
                    total_option_tokens += o.len();
                }
                remaining_head_budget = head_max_len.saturating_sub(total_option_tokens);
            }

            let required_head_tokens = head_ids.len().min(MIN_HEAD_TOKENS);
            if remaining_head_budget < required_head_tokens {
                return Err("Candidate options exceed max_seq_len sequence budget.".to_string());
            }
            // The C++ note (crbug.com/565849508) asks whether long prompts or options in
            // `Create()` should also fail with `QuotaExceededError` rather than
            // silently truncating.
            if head_ids.len() > remaining_head_budget {
                head_ids.truncate(remaining_head_budget);
            }

            // Assemble "[CLS] <head> [SEP] [MASK] <opt>... [SEP]" and record markers.
            let mut prefix_ids: Vec<i32> =
                Vec::with_capacity(3 + head_ids.len() + total_option_tokens);
            prefix_ids.push(tokenizer.cls_token_id());
            prefix_ids.extend_from_slice(&head_ids);
            prefix_ids.push(tokenizer.sep_token_id());

            let mut marker_positions = vec![0i32; max_options];
            let mut marker_mask = vec![0i32; max_options];
            let mut num_options: usize = 0;
            for (i, option_ids) in all_option_ids.iter().enumerate() {
                let marker_position = prefix_ids.len();
                if marker_position + 1 < max_seq_len {
                    if let (Some(pos), Some(mask)) =
                        (marker_positions.get_mut(i), marker_mask.get_mut(i))
                    {
                        // `base::checked_cast` CHECKs that the position fits in
                        // int32_t.
                        assert!(
                            i32::try_from(marker_position).is_ok(),
                            "marker position does not fit in int32_t"
                        );
                        *pos = marker_position as i32;
                        *mask = 1;
                    }
                    num_options = i + 1;
                }
                prefix_ids.extend_from_slice(option_ids);
            }

            prefix_ids.push(tokenizer.sep_token_id());
            if num_options != q.options.len() || prefix_ids.len() + 1 > max_seq_len {
                return Err(
                    "DecisionQuestion options exceed max_seq_len sequence budget.".to_string(),
                );
            }

            adapter
                .questions
                .push(QuestionInfo::new(num_options, prefix_ids));
            adapter.marker_pos.extend_from_slice(&marker_positions);
            adapter.marker_mask.extend_from_slice(&marker_mask);
            adapter.question_type.push(question_type.to_underlying());
        }
        Ok(adapter)
    }

    /// Tokenizes `input` and appends it to each question's preprocessed prefix,
    /// returning the unpadded `input_ids` sequence for each question in the
    /// batch.
    pub fn process_input(&self, tokenizer: &Tokenizer, input: &str) -> Vec<Vec<i32>> {
        if self.questions.is_empty() || !tokenizer.is_initialized() {
            return Vec::new();
        }
        // The C++ note (crbug.com/565849508) asks to cap raw `input` size and
        // report token overflow (`QuotaExceededError`) instead of silently
        // truncating.
        let input_ids = tokenizer.tokenize(input);
        let mut results = Vec::with_capacity(self.questions.len());
        for q in &self.questions {
            let prefix_len = q.prefix_ids.len();
            let room = self.max_seq_len.saturating_sub(prefix_len + 1);
            let input_count = input_ids.len().min(room);
            let mut question = Vec::with_capacity(prefix_len + input_count + 1);
            question.extend_from_slice(&q.prefix_ids);
            question.extend_from_slice(&input_ids[..input_count]);
            question.push(tokenizer.sep_token_id());
            results.push(question);
        }
        results
    }

    /// Flattened `[batch_size, max_options]` indices of each option's `[MASK]`
    /// token in `input_ids`.
    pub fn marker_pos(&self) -> &[i32] {
        &self.marker_pos
    }

    /// Flattened `[batch_size, max_options]` mask (`1` for active options, `0`
    /// for unused option slots).
    pub fn marker_mask(&self) -> &[i32] {
        &self.marker_mask
    }

    /// Per-question type IDs (`[batch_size]`) for the `qtype` model input tensor.
    pub fn question_type(&self) -> &[i32] {
        &self.question_type
    }

    /// Metadata (`num_options` and `prefix_ids`) for each question in the batch.
    pub fn questions(&self) -> &[QuestionInfo] {
        &self.questions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
        DecisionOption, DecisionQuery, DecisionQuestion, DecisionQuestionType,
    };

    /// A processor that encodes each byte of the text as `10 + byte`.
    struct FakeProcessor {
        known: bool,
    }

    impl SentencePieceProcessor for FakeProcessor {
        fn piece_to_id(&self, piece: &str) -> i32 {
            match piece {
                "[CLS]" if self.known => 1,
                "[SEP]" if self.known => 2,
                "[PAD]" if self.known => 3,
                "[MASK]" if self.known => 4,
                _ => 0,
            }
        }

        fn is_unknown(&self, id: i32) -> bool {
            id == 0
        }

        fn encode(&self, text: &str) -> Result<Vec<i32>, String> {
            Ok(text.bytes().map(|b| 10 + i32::from(b)).collect())
        }
    }

    struct FakeLoader {
        known: bool,
        error: Option<SentencePieceLoadError>,
    }

    impl SentencePieceLoader for FakeLoader {
        fn load(
            &self,
            _sp_proto_bytes: &[u8],
        ) -> Result<Box<dyn SentencePieceProcessor>, SentencePieceLoadError> {
            if let Some(error) = &self.error {
                return Err(error.clone());
            }
            Ok(Box::new(FakeProcessor { known: self.known }))
        }
    }

    fn initialized() -> Tokenizer {
        let mut tokenizer = Tokenizer::new();
        let loader = FakeLoader {
            known: true,
            error: None,
        };
        assert_eq!(tokenizer.initialize(&loader, b"model"), Ok(()));
        tokenizer
    }

    fn option(label: &str, description: &str) -> DecisionOption {
        DecisionOption {
            label: label.to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn initialize_reports_load_errors() {
        let mut tokenizer = Tokenizer::new();
        let loader = FakeLoader {
            known: true,
            error: Some(SentencePieceLoadError::ParseModelProto),
        };
        assert_eq!(
            tokenizer.initialize(&loader, b"bad"),
            Err("Failed to parse embedded sentencepiece::ModelProto.".to_string())
        );
        let loader = FakeLoader {
            known: true,
            error: Some(SentencePieceLoadError::Load("boom".to_string())),
        };
        assert_eq!(
            tokenizer.initialize(&loader, b"bad"),
            Err("Failed to load SentencePieceProcessor: boom".to_string())
        );
        assert!(!tokenizer.is_initialized());
    }

    #[test]
    fn initialize_reports_missing_tokens() {
        let mut tokenizer = Tokenizer::new();
        let loader = FakeLoader {
            known: false,
            error: None,
        };
        assert_eq!(
            tokenizer.initialize(&loader, b"model"),
            Err("SentencePiece model missing required token: [CLS] / <bos>".to_string())
        );
    }

    #[test]
    fn render_option_forms() {
        assert_eq!(
            render_option(&option("a", "b"), 0, QuestionType::Choice),
            "a: b"
        );
        assert_eq!(
            render_option(&option("a", "  "), 0, QuestionType::Choice),
            "a"
        );
        assert_eq!(
            render_option(&option("a", "b"), 2, QuestionType::Score),
            "level 2: b"
        );
        // A blank description on a score question falls back to the label.
        assert_eq!(
            render_option(&option("a", ""), 1, QuestionType::Score),
            "level 1: a"
        );
    }

    #[test]
    fn tokenize_strips_special_ids() {
        let tokenizer = initialized();
        assert!(tokenizer.is_initialized());
        assert_eq!(tokenizer.cls_token_id(), 1);
        assert_eq!(tokenizer.sep_token_id(), 2);
        assert_eq!(tokenizer.pad_token_id(), 3);
        assert_eq!(tokenizer.mask_token_id(), 4);
        assert_eq!(tokenizer.tokenize(""), Vec::<i32>::new());
        assert_eq!(tokenizer.tokenize("ab"), vec![107, 108]);
        // The special tokens are replaced by spaces before encoding.
        assert_eq!(tokenizer.tokenize("[CLS]a"), vec![42, 107]);
    }

    #[test]
    fn create_lays_out_boolean_question() {
        let tokenizer = initialized();
        let query = DecisionQuery {
            questions: vec![DecisionQuestion {
                id: String::new(),
                prompt: "p".to_string(),
                r#type: DecisionQuestionType::kBoolean,
                options: vec![option("a", ""), option("b", "")],
            }],
        };
        let adapter = LayaQueryAdapter::create(&query, &tokenizer, 100, 4).expect("valid query");
        assert_eq!(adapter.question_type(), &[2]);
        assert_eq!(adapter.marker_pos(), &[18, 21, 0, 0]);
        assert_eq!(adapter.marker_mask(), &[1, 1, 0, 0]);
        let questions = adapter.questions();
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].num_options, 2);
        assert_eq!(questions[0].prefix_ids.len(), 25);
        assert_eq!(questions[0].prefix_ids[0], 1);
        assert_eq!(questions[0].prefix_ids[17], 2);
        assert_eq!(questions[0].prefix_ids[18], 4);

        let inputs = adapter.process_input(&tokenizer, "x");
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].len(), 27);
        assert_eq!(inputs[0][25], 130);
        assert_eq!(inputs[0][26], 2);
    }

    #[test]
    fn create_rejects_bad_queries() {
        let tokenizer = initialized();
        let one_option = DecisionQuery {
            questions: vec![DecisionQuestion {
                id: String::new(),
                prompt: "p".to_string(),
                r#type: DecisionQuestionType::kChoice,
                options: vec![option("a", "")],
            }],
        };
        assert_eq!(
            LayaQueryAdapter::create(&one_option, &tokenizer, 100, 4).err(),
            Some("DecisionQuestion must have at least two options.".to_string())
        );
        assert_eq!(
            LayaQueryAdapter::create(&DecisionQuery::default(), &tokenizer, 100, 4).err(),
            Some("DecisionQuery must contain at least one question.".to_string())
        );
        assert_eq!(
            LayaQueryAdapter::create(&one_option, &Tokenizer::new(), 100, 4).err(),
            Some("Tokenizer is not initialized.".to_string())
        );
        assert_eq!(
            LayaQueryAdapter::create(&one_option, &tokenizer, 8, 4).err(),
            Some("max_seq_len is too small.".to_string())
        );
    }
}
