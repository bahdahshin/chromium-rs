// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Token model and the token-stream trait used by the parsers in this crate.
//!
//! The C++ parsers read from `CSSParserTokenStream`, which tokenizes text
//! lazily. That tokenizer is not part of this slice, so the parsers here take
//! any type that implements [`TokenStream`]. The caller supplies the stream.

/// The token kinds that the parsers in this crate tell apart.
///
/// This follows `CSSParserTokenType` in Blink. Kinds that no parser here
/// checks for are folded into [`TokenType::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenType {
    Ident,
    Function,
    Url,
    BadUrl,
    Delimiter,
    Number,
    Percentage,
    Dimension,
    Whitespace,
    Colon,
    Semicolon,
    Comma,
    LeftParenthesis,
    RightParenthesis,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,
    String,
    BadString,
    Eof,
    Other,
}

impl TokenType {
    /// True for the tokens that open a block: a function, `(`, `[` or `{`.
    pub fn is_block_start(self) -> bool {
        matches!(
            self,
            TokenType::Function
                | TokenType::LeftParenthesis
                | TokenType::LeftBracket
                | TokenType::LeftBrace
        )
    }

    /// True for the tokens that close a block: `)`, `]` or `}`.
    pub fn is_block_end(self) -> bool {
        matches!(
            self,
            TokenType::RightParenthesis | TokenType::RightBracket | TokenType::RightBrace
        )
    }
}

/// Keyword identifiers that the parsers in this crate compare against.
///
/// Each variant is a CSS keyword, matched ASCII case-insensitively, as in
/// `CSSValueID`. Keywords that are not listed here are not represented: a
/// token with such a name has `value_id() == None`, which the parsers treat as
/// an unknown value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueId {
    Normal,
    HistoricalForms,
    Stylistic,
    Styleset,
    CharacterVariant,
    Swash,
    Ornaments,
    Annotation,
    Jis78,
    Jis83,
    Jis90,
    Jis04,
    Simplified,
    Traditional,
    FullWidth,
    ProportionalWidth,
    Ruby,
    NoCommonLigatures,
    CommonLigatures,
    NoDiscretionaryLigatures,
    DiscretionaryLigatures,
    NoHistoricalLigatures,
    HistoricalLigatures,
    NoContextual,
    Contextual,
    LiningNums,
    OldstyleNums,
    ProportionalNums,
    TabularNums,
    DiagonalFractions,
    StackedFractions,
    Ordinal,
    SlashedZero,
    Default,
    Initial,
    Inherit,
    Unset,
    Revert,
    RevertLayer,
    RevertRule,
}

impl ValueId {
    /// Maps a keyword name to its id, ignoring ASCII case.
    pub fn from_name(name: &str) -> Option<ValueId> {
        let lower = name.to_ascii_lowercase();
        Some(match lower.as_str() {
            "normal" => ValueId::Normal,
            "historical-forms" => ValueId::HistoricalForms,
            "stylistic" => ValueId::Stylistic,
            "styleset" => ValueId::Styleset,
            "character-variant" => ValueId::CharacterVariant,
            "swash" => ValueId::Swash,
            "ornaments" => ValueId::Ornaments,
            "annotation" => ValueId::Annotation,
            "jis78" => ValueId::Jis78,
            "jis83" => ValueId::Jis83,
            "jis90" => ValueId::Jis90,
            "jis04" => ValueId::Jis04,
            "simplified" => ValueId::Simplified,
            "traditional" => ValueId::Traditional,
            "full-width" => ValueId::FullWidth,
            "proportional-width" => ValueId::ProportionalWidth,
            "ruby" => ValueId::Ruby,
            "no-common-ligatures" => ValueId::NoCommonLigatures,
            "common-ligatures" => ValueId::CommonLigatures,
            "no-discretionary-ligatures" => ValueId::NoDiscretionaryLigatures,
            "discretionary-ligatures" => ValueId::DiscretionaryLigatures,
            "no-historical-ligatures" => ValueId::NoHistoricalLigatures,
            "historical-ligatures" => ValueId::HistoricalLigatures,
            "no-contextual" => ValueId::NoContextual,
            "contextual" => ValueId::Contextual,
            "lining-nums" => ValueId::LiningNums,
            "oldstyle-nums" => ValueId::OldstyleNums,
            "proportional-nums" => ValueId::ProportionalNums,
            "tabular-nums" => ValueId::TabularNums,
            "diagonal-fractions" => ValueId::DiagonalFractions,
            "stacked-fractions" => ValueId::StackedFractions,
            "ordinal" => ValueId::Ordinal,
            "slashed-zero" => ValueId::SlashedZero,
            "default" => ValueId::Default,
            "initial" => ValueId::Initial,
            "inherit" => ValueId::Inherit,
            "unset" => ValueId::Unset,
            "revert" => ValueId::Revert,
            "revert-layer" => ValueId::RevertLayer,
            "revert-rule" => ValueId::RevertRule,
            _ => return None,
        })
    }
}

/// True for the CSS-wide keywords. `revert-rule` counts only when its feature
/// is enabled. Matches `IsCSSWideKeyword` in css_parsing_utils.cc.
pub fn is_css_wide_keyword(id: ValueId, revert_rule_enabled: bool) -> bool {
    match id {
        ValueId::Inherit
        | ValueId::Initial
        | ValueId::Unset
        | ValueId::Revert
        | ValueId::RevertLayer => true,
        ValueId::RevertRule => revert_rule_enabled,
        _ => false,
    }
}

/// A parsed token. Only the fields that the parsers read are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenType,
    /// The identifier, function name, string contents or url contents.
    pub value: String,
    /// The numeric value for number, percentage and dimension tokens.
    pub number: f64,
    /// The unit of a dimension token. Empty for other tokens.
    pub unit: String,
    /// The character of a delimiter token. `'\0'` for other tokens.
    pub delimiter: char,
    /// Byte offset of the first byte of the token in the source text.
    pub start: usize,
    /// Byte offset just after the last byte of the token.
    pub end: usize,
}

impl Token {
    /// A token with only its kind and position set.
    pub fn simple(kind: TokenType, start: usize, end: usize) -> Token {
        Token {
            kind,
            value: String::new(),
            number: 0.0,
            unit: String::new(),
            delimiter: '\0',
            start,
            end,
        }
    }

    /// The end-of-input token that streams return when nothing is left.
    pub fn eof() -> Token {
        Token::simple(TokenType::Eof, 0, 0)
    }

    /// `CSSParserToken::Id()`: the keyword id of an identifier token.
    pub fn value_id(&self) -> Option<ValueId> {
        if self.kind == TokenType::Ident {
            ValueId::from_name(&self.value)
        } else {
            None
        }
    }

    /// `CSSParserToken::FunctionId()`: the keyword id of a function token's
    /// name.
    pub fn function_id(&self) -> Option<ValueId> {
        if self.kind == TokenType::Function {
            ValueId::from_name(&self.value)
        } else {
            None
        }
    }
}

/// A position-based stream of CSS tokens.
///
/// The methods follow `CSSParserTokenStream`. `peek` and `at_end` may need to
/// tokenize, so they take `&mut self`. Within a block, which is entered with
/// [`TokenStream::enter_block`], `peek` and `consume` report end of input at
/// the block's closing token. The closing token is left for
/// [`TokenStream::exit_block`].
pub trait TokenStream {
    /// An opaque saved position, from [`TokenStream::save`].
    type State: Copy;

    /// Returns the next token without consuming it. Returns an EOF token at
    /// the end of the stream or the current block.
    fn peek(&mut self) -> Token;

    /// Consumes and returns the next token, whitespace included. Returns an
    /// EOF token and consumes nothing at the end.
    fn consume(&mut self) -> Token;

    /// True at the end of the stream or the current block.
    fn at_end(&mut self) -> bool;

    /// Consumes whitespace tokens.
    fn consume_whitespace(&mut self);

    /// Consumes the next token, then any whitespace after it.
    fn consume_including_whitespace(&mut self) -> Token {
        let token = self.consume();
        self.consume_whitespace();
        token
    }

    /// Saves the current position.
    fn save(&mut self) -> Self::State;

    /// Returns to a position saved by [`TokenStream::save`].
    fn restore(&mut self, state: Self::State);

    /// Consumes tokens until the next one has a kind in `kinds`, or until the
    /// end. Blocks are skipped as a whole, so a block's contents never match.
    fn skip_until_peeked_type(&mut self, kinds: &[TokenType]);

    /// Consumes the block-start token at the current position and enters the
    /// block. The caller must check that the next token opens a block.
    fn enter_block(&mut self);

    /// Skips the rest of the current block and consumes its closing token.
    fn exit_block(&mut self);

    /// Byte offset just after the last consumed token.
    fn offset(&mut self) -> usize;

    /// Byte offset of the start of the next token, that is, the token
    /// [`TokenStream::peek`] would return.
    fn look_ahead_offset(&mut self) -> usize;

    /// The source text from `start`, `length` bytes long.
    fn string_range(&mut self, start: usize, length: usize) -> String;
}

/// `AtIdent`: the next token is an identifier equal to `name`, ignoring ASCII
/// case.
pub fn at_ident(token: &Token, name: &str) -> bool {
    token.kind == TokenType::Ident && token.value.eq_ignore_ascii_case(name)
}

/// `AtDelimiter`: the token is the delimiter `c`.
pub fn at_delimiter(token: &Token, c: char) -> bool {
    token.kind == TokenType::Delimiter && token.delimiter == c
}

/// `ConsumeIfIdent`: consumes the identifier `name`, and any whitespace after
/// it, if it is the next token.
pub fn consume_if_ident<S: TokenStream>(stream: &mut S, name: &str) -> bool {
    if !at_ident(&stream.peek(), name) {
        return false;
    }
    stream.consume_including_whitespace();
    true
}

/// `ConsumeIfDelimiter`: consumes the delimiter `c`, and any whitespace after
/// it, if it is the next token.
pub fn consume_if_delimiter<S: TokenStream>(stream: &mut S, c: char) -> bool {
    if !at_delimiter(&stream.peek(), c) {
        return false;
    }
    stream.consume_including_whitespace();
    true
}

/// `ConsumeCommaIncludingWhitespace`: consumes a comma, and any whitespace
/// after it, if it is the next token.
pub fn consume_comma_including_whitespace<S: TokenStream>(stream: &mut S) -> bool {
    if stream.peek().kind != TokenType::Comma {
        return false;
    }
    stream.consume_including_whitespace();
    true
}

/// `ConsumeIdent`: consumes an identifier and any whitespace after it. Returns
/// its keyword id, or `None` if the next token is not an identifier with a
/// known id. The C++ version returns an invalid id in the latter case, and
/// the callers in this crate only call it after checking the id.
pub fn consume_ident<S: TokenStream>(stream: &mut S) -> Option<ValueId> {
    if stream.peek().kind != TokenType::Ident {
        return None;
    }
    stream.consume_including_whitespace().value_id()
}

/// `IsDashedIdent`: an identifier that starts with `--`.
pub fn is_dashed_ident(token: &Token) -> bool {
    token.kind == TokenType::Ident && token.value.starts_with("--")
}

/// `CSSVariableParser::IsValidVariableName` on text: at least three bytes,
/// starting with `--`.
pub fn is_valid_variable_name(name: &str) -> bool {
    name.len() >= 3 && name.starts_with("--")
}

/// The rule of `ConsumeCustomIdent`: an identifier that is not a CSS-wide
/// keyword and not `default`.
pub fn is_valid_custom_ident(token: &Token, revert_rule_enabled: bool) -> bool {
    if token.kind != TokenType::Ident {
        return false;
    }
    match token.value_id() {
        Some(id) => id != ValueId::Default && !is_css_wide_keyword(id, revert_rule_enabled),
        None => true,
    }
}

/// `ConsumeCommaSeparatedList` over `ConsumeCustomIdent`. Consumes one or more
/// custom identifiers separated by commas. Returns `None` if any item is not a
/// valid custom identifier.
pub fn consume_custom_ident_list<S: TokenStream>(
    stream: &mut S,
    revert_rule_enabled: bool,
) -> Option<Vec<String>> {
    let mut list = Vec::new();
    loop {
        let token = stream.peek();
        if !is_valid_custom_ident(&token, revert_rule_enabled) {
            return None;
        }
        list.push(stream.consume_including_whitespace().value);
        if !consume_comma_including_whitespace(stream) {
            return Some(list);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_stream {
    //! A test-only token stream over a small tokenizer. It covers the token
    //! kinds that the tests use, and it does not implement full CSS
    //! tokenization.

    use super::{Token, TokenStream, TokenType};

    /// Splits `text` into tokens. Supports identifiers, functions, numbers,
    /// percentages, dimensions, strings, `url(...)`, delimiters, punctuation
    /// and whitespace.
    pub(crate) fn tokenize(text: &str) -> Vec<Token> {
        let bytes = text.as_bytes();
        let mut tokens = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            let c = bytes.get(i).copied().unwrap_or(0);
            let start = i;
            if c.is_ascii_whitespace() {
                while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
                    i += 1;
                }
                tokens.push(Token::simple(TokenType::Whitespace, start, i));
            } else if c == b'"' || c == b'\'' {
                i += 1;
                let content_start = i;
                while bytes.get(i).is_some_and(|b| *b != c) {
                    i += 1;
                }
                let content = text.get(content_start..i).unwrap_or("").to_string();
                let closed = bytes.get(i) == Some(&c);
                if closed {
                    i += 1;
                }
                let kind = if closed {
                    TokenType::String
                } else {
                    TokenType::BadString
                };
                let mut token = Token::simple(kind, start, i);
                token.value = content;
                tokens.push(token);
            } else if c.is_ascii_digit()
                || (c == b'.' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()))
            {
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
                {
                    i += 1;
                }
                let number: f64 = text.get(start..i).unwrap_or("0").parse().unwrap_or(0.0);
                let unit_start = i;
                while bytes.get(i).is_some_and(|b| b.is_ascii_alphabetic()) {
                    i += 1;
                }
                let kind;
                let mut token;
                if bytes.get(i) == Some(&b'%') {
                    i += 1;
                    kind = TokenType::Percentage;
                    token = Token::simple(kind, start, i);
                } else if i > unit_start {
                    kind = TokenType::Dimension;
                    token = Token::simple(kind, start, i);
                    token.unit = text.get(unit_start..i).unwrap_or("").to_string();
                } else {
                    kind = TokenType::Number;
                    token = Token::simple(kind, start, i);
                }
                token.number = number;
                tokens.push(token);
            } else if c.is_ascii_alphabetic() || c == b'-' || c == b'_' {
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
                {
                    i += 1;
                }
                let name = text.get(start..i).unwrap_or("").to_string();
                if bytes.get(i) == Some(&b'(') {
                    i += 1;
                    if name.eq_ignore_ascii_case("url") {
                        // An unquoted url( token is a single token. A quoted
                        // url( is a function, as in CSS.
                        let mut j = i;
                        while bytes.get(j).is_some_and(|b| b.is_ascii_whitespace()) {
                            j += 1;
                        }
                        let quoted = bytes.get(j).is_some_and(|b| *b == b'"' || *b == b'\'');
                        if !quoted {
                            let content_start = i;
                            while bytes.get(i).is_some_and(|b| *b != b')') {
                                i += 1;
                            }
                            let content =
                                text.get(content_start..i).unwrap_or("").trim().to_string();
                            if bytes.get(i) == Some(&b')') {
                                i += 1;
                            }
                            let mut token = Token::simple(TokenType::Url, start, i);
                            token.value = content;
                            tokens.push(token);
                            continue;
                        }
                    }
                    let mut token = Token::simple(TokenType::Function, start, i);
                    token.value = name;
                    tokens.push(token);
                } else {
                    let mut token = Token::simple(TokenType::Ident, start, i);
                    token.value = name;
                    tokens.push(token);
                }
            } else {
                i += 1;
                let kind = match c {
                    b',' => TokenType::Comma,
                    b':' => TokenType::Colon,
                    b';' => TokenType::Semicolon,
                    b'(' => TokenType::LeftParenthesis,
                    b')' => TokenType::RightParenthesis,
                    b'[' => TokenType::LeftBracket,
                    b']' => TokenType::RightBracket,
                    b'{' => TokenType::LeftBrace,
                    b'}' => TokenType::RightBrace,
                    _ => TokenType::Delimiter,
                };
                let mut token = Token::simple(kind, start, i);
                if kind == TokenType::Delimiter {
                    token.delimiter = char::from(c);
                }
                tokens.push(token);
            }
        }
        tokens
    }

    /// A stream over tokens from [`tokenize`].
    pub(crate) struct FakeStream {
        text: String,
        tokens: Vec<Token>,
        /// Index of the next token.
        pos: usize,
        /// For each entered block, the index of its closing token.
        block_ends: Vec<usize>,
    }

    impl FakeStream {
        pub(crate) fn new(text: &str) -> FakeStream {
            FakeStream {
                text: text.to_string(),
                tokens: tokenize(text),
                pos: 0,
                block_ends: Vec::new(),
            }
        }

        /// Index one past the last token that is visible here.
        fn limit(&self) -> usize {
            self.block_ends.last().copied().unwrap_or(self.tokens.len())
        }

        /// Index of the token that closes the block opened at `index`.
        fn matching_close(&self, index: usize) -> usize {
            let mut depth = 0usize;
            let mut i = index;
            while let Some(token) = self.tokens.get(i) {
                if token.kind.is_block_start() {
                    depth += 1;
                } else if token.kind.is_block_end() {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return i;
                    }
                }
                i += 1;
            }
            self.tokens.len()
        }
    }

    impl TokenStream for FakeStream {
        type State = usize;

        fn peek(&mut self) -> Token {
            if self.pos >= self.limit() {
                return Token::eof();
            }
            self.tokens
                .get(self.pos)
                .cloned()
                .unwrap_or_else(Token::eof)
        }

        fn consume(&mut self) -> Token {
            if self.pos >= self.limit() {
                return Token::eof();
            }
            let token = self
                .tokens
                .get(self.pos)
                .cloned()
                .unwrap_or_else(Token::eof);
            self.pos += 1;
            token
        }

        fn at_end(&mut self) -> bool {
            self.pos >= self.limit()
        }

        fn consume_whitespace(&mut self) {
            while self.pos < self.limit()
                && self
                    .tokens
                    .get(self.pos)
                    .is_some_and(|t| t.kind == TokenType::Whitespace)
            {
                self.pos += 1;
            }
        }

        fn save(&mut self) -> usize {
            self.pos
        }

        fn restore(&mut self, state: usize) {
            self.pos = state;
        }

        fn skip_until_peeked_type(&mut self, kinds: &[TokenType]) {
            while self.pos < self.limit() {
                let Some(token) = self.tokens.get(self.pos) else {
                    return;
                };
                if kinds.contains(&token.kind) {
                    return;
                }
                if token.kind.is_block_start() {
                    self.pos = self.matching_close(self.pos) + 1;
                } else {
                    self.pos += 1;
                }
            }
        }

        fn enter_block(&mut self) {
            let close = self.matching_close(self.pos);
            self.block_ends.push(close);
            self.pos += 1;
        }

        fn exit_block(&mut self) {
            let Some(close) = self.block_ends.pop() else {
                return;
            };
            self.pos = close + 1;
        }

        fn offset(&mut self) -> usize {
            if self.pos == 0 {
                return 0;
            }
            self.tokens.get(self.pos - 1).map_or(0, |token| token.end)
        }

        fn look_ahead_offset(&mut self) -> usize {
            self.tokens
                .get(self.pos)
                .map_or(self.text.len(), |token| token.start)
        }

        fn string_range(&mut self, start: usize, length: usize) -> String {
            self.text
                .get(start..start + length)
                .unwrap_or("")
                .to_string()
        }
    }
}
