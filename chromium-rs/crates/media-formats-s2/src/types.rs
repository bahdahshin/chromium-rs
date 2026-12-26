// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/hls/types.h` and `types.cc`: the value types of the HLS
//! tags and attributes, and their parsers.
//!
//! The C++ class templates `parsing::SubstitutingParser`, `Quoted`,
//! `EnumeratedStringList` and `HexRepr` are generic functions here. Each takes
//! the parser of the inner type as a closure, which is the `T::Parse` of the
//! C++ template argument.
//!
//! `HexRepr` returns its units as a `Vec<u64>`, most significant unit first.
//! The C++ tuple has one type per unit width, which Rust does not give a
//! single type for.

use chromium_base::time::{Time, TimeDelta};
use sql_s2::hls_source_string::{ResolvedSourceString, SourceString};
use sql_s2::variable_dictionary::{SubstitutionBuffer, VariableDictionary};

use crate::parse_status::{ParseStatus, ParseStatusCode};
use crate::source_string::{SkipVariableSubstitution, SourceStringBase};

pub use sql_s2::hls_types::VariableName;

/// `types::DecimalInteger`.
pub type DecimalInteger = u64;
/// `types::DecimalFloatingPoint`.
pub type DecimalFloatingPoint = f64;
/// `types::SignedDecimalFloatingPoint`.
pub type SignedDecimalFloatingPoint = f64;

/// `IsOneOf(c, set)`: whether `c` is one of the bytes of `set`.
fn is_one_of(c: u8, set: &[u8]) -> bool {
    set.contains(&c)
}

/// The error of the parsers: a `ParseStatus` with `code`.
fn fail(code: ParseStatusCode) -> ParseStatus {
    ParseStatus::from_code(code)
}

/// `VariableName::GetName`: the name as bytes. The extension is added here
/// because `VariableName` is in `sql-s2`.
pub trait VariableNameExt {
    /// `GetName()`.
    fn get_name(&self) -> &[u8];
}

impl VariableNameExt for VariableName {
    fn get_name(&self) -> &[u8] {
        self.name()
    }
}

/// `types::DecimalResolution`: a width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecimalResolution {
    /// `width`.
    pub width: DecimalInteger,
    /// `height`.
    pub height: DecimalInteger,
}

impl DecimalResolution {
    /// `DecimalResolution::Parse`: `<width>x<height>`, each a decimal integer.
    pub fn parse(source_str: ResolvedSourceString<'_>) -> Result<Self, ParseStatus> {
        let mut source_str = source_str;
        let Some(x_index) = source_str.str().iter().position(|&b| b == b'x') else {
            return Err(fail(ParseStatusCode::FailedToParseDecimalResolution));
        };
        let width_str = source_str.consume(x_index);
        source_str.consume(1);
        let height_str = source_str;

        let width = parse_decimal_integer(width_str);
        let height = parse_decimal_integer(height_str);
        let width = width.map_err(|cause| {
            fail(ParseStatusCode::FailedToParseDecimalResolution).add_cause(cause)
        })?;
        let height = height.map_err(|cause| {
            fail(ParseStatusCode::FailedToParseDecimalResolution).add_cause(cause)
        })?;
        Ok(Self { width, height })
    }

    /// `Area()`: width times height. Wraps on overflow, as unsigned C++ does.
    pub fn area(&self) -> DecimalInteger {
        self.width.wrapping_mul(self.height)
    }

    /// `Szudzik()`: the Szudzik pairing of the two values. Returns 0 when one
    /// of the values is over 2^16.
    pub fn szudzik(&self) -> DecimalInteger {
        const LIMIT: u64 = 1 << 16;
        if self.width > LIMIT || self.height > LIMIT {
            return 0;
        }
        if self.width >= self.height {
            self.width * self.width + self.width + self.height
        } else {
            self.height * self.height + self.width
        }
    }
}

/// `ParseDecimalInteger`: `\d{1,20}`, and a value that fits in 64 bits.
pub fn parse_decimal_integer(
    source_str: ResolvedSourceString<'_>,
) -> Result<DecimalInteger, ParseStatus> {
    let str = source_str.str();
    let valid = (1..=20).contains(&str.len()) && str.iter().all(u8::is_ascii_digit);
    if !valid {
        return Err(fail(ParseStatusCode::FailedToParseDecimalInteger));
    }
    // The bytes are ASCII digits, so this is valid UTF-8.
    let text =
        std::str::from_utf8(str).map_err(|_| fail(ParseStatusCode::FailedToParseDecimalInteger))?;
    text.parse::<u64>()
        .map_err(|_| fail(ParseStatusCode::FailedToParseDecimalInteger))
}

/// Whether `text` fully matches `-?(\d+|\d+\.|\.\d+|\d+\.\d+)`.
fn is_signed_decimal_floating_point(text: &[u8]) -> bool {
    let body = text.strip_prefix(b"-").unwrap_or(text);
    let int_len = body.iter().take_while(|b| b.is_ascii_digit()).count();
    let rest = &body[int_len..];
    if rest.is_empty() {
        // `\d+`, which needs at least one digit.
        return int_len > 0;
    }
    let Some(frac) = rest.strip_prefix(b".") else {
        return false;
    };
    // `\d+\.`, `\.\d+` and `\d+\.\d+`: a digit on at least one side of the
    // point, and only digits after it.
    frac.iter().all(u8::is_ascii_digit) && (int_len > 0 || !frac.is_empty())
}

/// `ParseSignedDecimalFloatingPoint`: a finite number in the form matched by
/// `-?(\d+|\d+\.|\.\d+|\d+\.\d+)`.
pub fn parse_signed_decimal_floating_point(
    source_str: ResolvedSourceString<'_>,
) -> Result<SignedDecimalFloatingPoint, ParseStatus> {
    let code = ParseStatusCode::FailedToParseSignedDecimalFloatingPoint;
    let str = source_str.str();
    if !is_signed_decimal_floating_point(str) {
        return Err(fail(code));
    }
    let text = std::str::from_utf8(str).map_err(|_| fail(code))?;
    let result: f64 = text.parse().map_err(|_| fail(code))?;
    if !result.is_finite() {
        return Err(fail(code));
    }
    Ok(result)
}

/// `ParseDecimalFloatingPoint`: as the signed form, but not negative. A
/// negative zero is rejected too, as its sign bit is set.
pub fn parse_decimal_floating_point(
    source_str: ResolvedSourceString<'_>,
) -> Result<DecimalFloatingPoint, ParseStatus> {
    let code = ParseStatusCode::FailedToParseDecimalFloatingPoint;
    let value = parse_signed_decimal_floating_point(source_str).map_err(|_| fail(code))?;
    if value.is_sign_negative() {
        return Err(fail(code));
    }
    Ok(value)
}

/// `ByteRange`: a length and an offset, validated so that their end fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    length: DecimalInteger,
    offset: DecimalInteger,
}

impl ByteRange {
    /// `ByteRange::Validate`: `None` when the length is zero or the range would
    /// go past the largest value.
    pub fn validate(length: DecimalInteger, offset: DecimalInteger) -> Option<Self> {
        if length == 0 {
            return None;
        }
        if DecimalInteger::MAX - offset < length {
            return None;
        }
        Some(Self { length, offset })
    }

    /// `GetLength()`.
    pub fn get_length(&self) -> DecimalInteger {
        self.length
    }

    /// `GetOffset()`.
    pub fn get_offset(&self) -> DecimalInteger {
        self.offset
    }

    /// `GetEnd()`: offset plus length. A validated range does not overflow.
    pub fn get_end(&self) -> DecimalInteger {
        self.offset.wrapping_add(self.length)
    }
}

/// `ByteRangeExpression`: `<length>[@<offset>]`, not validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteRangeExpression {
    /// `length`.
    pub length: DecimalInteger,
    /// `offset`.
    pub offset: Option<DecimalInteger>,
}

impl ByteRangeExpression {
    /// `ByteRangeExpression(length, offset)`.
    pub fn new(length: DecimalInteger, offset: Option<DecimalInteger>) -> Self {
        Self { length, offset }
    }

    /// `ByteRangeExpression::Parse`.
    pub fn parse(source_str: ResolvedSourceString<'_>) -> Result<Self, ParseStatus> {
        let mut source_str = source_str;
        let at_index = source_str.str().iter().position(|&b| b == b'@');
        let length_str = source_str.consume(at_index.unwrap_or(usize::MAX));
        let length = parse_decimal_integer(length_str)
            .map_err(|cause| fail(ParseStatusCode::FailedToParseByteRange).add_cause(cause))?;

        let mut offset = None;
        if at_index.is_some() {
            source_str.consume(1);
            let offset_result = parse_decimal_integer(source_str)
                .map_err(|cause| fail(ParseStatusCode::FailedToParseByteRange).add_cause(cause))?;
            offset = Some(offset_result);
        }
        Ok(Self::new(length, offset))
    }
}

/// `ISO8601Date::Parse` uses `base::Time::FromString`, which is
/// `PR_ParseTimeString` of NSPR (`base/third_party/nspr/prtime.cc`). No crate
/// has that file, so the caller supplies it.
pub trait TimeStringParser {
    /// `PR_ParseTimeString(text, !is_local)`: the number of microseconds since
    /// the Unix epoch, or `None` when the text is not a time.
    fn parse_time_string(&self, text: &[u8], is_local: bool) -> Option<i64>;
}

/// `ISO8601Date::Parse`, through `time_parser`. As `base::Time::FromString`, an
/// empty string is not a time, and the parsing stops at a NUL byte.
pub fn iso8601_date_parse(
    str: ResolvedSourceString<'_>,
    time_parser: &dyn TimeStringParser,
) -> Result<Time, ParseStatus> {
    let bytes = str.str();
    // `FromStringInternal` reads a C string. Only the part before a NUL is
    // parsed.
    let text = match bytes.iter().position(|&b| b == 0) {
        Some(end) => &bytes[..end],
        None => bytes,
    };
    if text.is_empty() {
        return Err(fail(ParseStatusCode::MalformedDate));
    }
    match time_parser.parse_time_string(text, true) {
        Some(micros) => Ok(Time::UNIX_EPOCH + TimeDelta::from_micros(micros)),
        None => Err(fail(ParseStatusCode::MalformedDate)),
    }
}

/// `parsing::TimeDelta::Parse`: a decimal number of seconds.
pub fn time_delta_parse(str: ResolvedSourceString<'_>) -> Result<TimeDelta, ParseStatus> {
    let seconds = parse_decimal_floating_point(str)?;
    let duration = TimeDelta::from_secs_f64(seconds);
    if duration == TimeDelta::MAX {
        return Err(fail(ParseStatusCode::ValueOverflowsTimeDelta));
    }
    Ok(duration)
}

/// `parsing::RawStr::Parse`: the string itself.
pub fn raw_str_parse(
    str: ResolvedSourceString<'_>,
) -> Result<ResolvedSourceString<'_>, ParseStatus> {
    Ok(str)
}

/// `parsing::RawInt::Parse`.
pub fn raw_int_parse(str: ResolvedSourceString<'_>) -> Result<DecimalInteger, ParseStatus> {
    parse_decimal_integer(str)
}

/// `parsing::RawFloat::Parse`.
pub fn raw_float_parse(str: ResolvedSourceString<'_>) -> Result<DecimalFloatingPoint, ParseStatus> {
    parse_decimal_floating_point(str)
}

/// `parsing::YesOrNo::Parse`: true for exactly `YES`.
pub fn yes_or_no_parse(str: ResolvedSourceString<'_>) -> Result<bool, ParseStatus> {
    Ok(str.str() == b"YES")
}

/// `parsing::DecimalResolution::Parse`, which is `types::DecimalResolution::Parse`.
pub fn decimal_resolution_parse(
    str: ResolvedSourceString<'_>,
) -> Result<DecimalResolution, ParseStatus> {
    DecimalResolution::parse(str)
}

/// `parsing::ByteRangeExpression::Parse`.
pub fn byte_range_expression_parse(
    str: ResolvedSourceString<'_>,
) -> Result<ByteRangeExpression, ParseStatus> {
    ByteRangeExpression::parse(str)
}

/// `parsing::SubstitutingParser::ParseWithSubstitution`: resolves the variables
/// of `str`, then parses the result with `parse`.
pub fn parse_with_substitution<'a, T>(
    str: SourceString<'a>,
    variable_dict: &'a VariableDictionary,
    sub_buffer: &'a mut SubstitutionBuffer,
    parse: impl FnOnce(ResolvedSourceString<'a>) -> Result<T, ParseStatus>,
) -> Result<T, ParseStatus> {
    let resolved = variable_dict.resolve(str, sub_buffer)?;
    parse(resolved)
}

/// `parsing::SubstitutingParser::ParseWithoutSubstitution`: parses `str` as it
/// is, with no variables to replace.
pub fn parse_without_substitution<'a, T>(
    str: SourceString<'a>,
    parse: impl FnOnce(ResolvedSourceString<'a>) -> Result<T, ParseStatus>,
) -> Result<T, ParseStatus> {
    parse(str.skip_variable_substitution())
}

/// `parsing::Quoted<T>::Parse`: `str` must be a quoted string, which is parsed
/// by `inner` without the quotes. An empty result is an error unless
/// `allow_empty`.
pub fn quoted_parse<'a, T>(
    str: ResolvedSourceString<'a>,
    allow_empty: bool,
    inner: impl FnOnce(ResolvedSourceString<'a>) -> Result<T, ParseStatus>,
) -> Result<T, ParseStatus> {
    let code = ParseStatusCode::FailedToParseQuotedString;
    if str.size() < 2 {
        return Err(fail(code));
    }
    let bytes = str.str();
    if bytes.first() != Some(&b'"') {
        return Err(fail(code));
    }
    if bytes.last() != Some(&b'"') {
        return Err(fail(code));
    }
    let unquoted = str.substr(1, str.size() - 2);
    if !allow_empty && unquoted.is_empty_str() {
        return Err(fail(code));
    }
    inner(unquoted)
}

/// `parsing::EnumeratedStringList<T>::Parse`: a quoted list of values, separated
/// by commas. Each value is parsed by `item`.
pub fn enumerated_string_list_parse<'a, T>(
    str: ResolvedSourceString<'a>,
    item: impl Fn(ResolvedSourceString<'a>) -> Result<T, ParseStatus>,
) -> Result<Vec<T>, ParseStatus> {
    let mut unquoted = quoted_parse(str, false, raw_str_parse)?;
    let mut result = Vec::new();
    while !unquoted.is_empty_str() {
        let value = unquoted.consume_delimiter(b',');
        result.push(item(value)?);
    }
    Ok(result)
}

/// `HexPackInfo<bits>` and `HexRepr<bits>`: a hexadecimal string of `BITS`
/// bits, read as units. The unit is the lowest set bit of `BITS`, at most 64
/// bits.
#[derive(Clone, Copy, Debug, Default)]
pub struct HexRepr<const BITS: u32>;

impl<const BITS: u32> HexRepr<BITS> {
    /// `HexPackInfo::UnitSize`, in bits.
    pub const UNIT_SIZE: u32 = {
        let lowest_bit = BITS & BITS.wrapping_neg();
        if lowest_bit < 64 {
            lowest_bit
        } else {
            64
        }
    };

    /// `static_assert((bits % 0x8) == 0)`.
    const WHOLE_BYTES: () = assert!(
        BITS.is_multiple_of(8),
        "BITS must be a whole number of bytes"
    );

    /// `HexRepr::Parse(str, extrapolate_leading_zeros, has_prefix)`. The
    /// result has `BITS / UNIT_SIZE` units, the most significant first.
    pub fn parse(
        str: ResolvedSourceString<'_>,
        extrapolate_leading_zeros: bool,
        has_prefix: bool,
    ) -> Result<Vec<u64>, ParseStatus> {
        let () = Self::WHOLE_BYTES;
        let code = ParseStatusCode::FailedToParseHexadecimalString;
        let mut str = str;
        if has_prefix && str.consume(2).str() != b"0x" {
            return Err(fail(code));
        }
        if str.size() == 0 {
            return Err(fail(code));
        }
        Self::parse_impl(str, extrapolate_leading_zeros)
    }

    /// `ParserImpl<reps>::Parse`. Reads one unit from the end of the string at a
    /// time, and checks that no digits are left after the last one.
    fn parse_impl(
        str: ResolvedSourceString<'_>,
        extrapolate_leading_zeros: bool,
    ) -> Result<Vec<u64>, ParseStatus> {
        let code = ParseStatusCode::FailedToParseHexadecimalString;
        let unit_bits = Self::UNIT_SIZE;
        let reps = (BITS / unit_bits) as usize;
        let digits_per_unit = (unit_bits / 4) as usize;
        let mut str = str;
        let mut units = Vec::with_capacity(reps);
        for _ in 0..reps {
            let mut chunk: u64 = 0;
            for i in 0..digits_per_unit {
                if !extrapolate_leading_zeros && str.size() == 0 {
                    return Err(fail(code));
                }
                if str.size() == 0 {
                    continue;
                }
                let Some(&last_byte) = str.str().last() else {
                    return Err(fail(code));
                };
                let digit = match last_byte {
                    b @ b'0'..=b'9' => u64::from(b - b'0'),
                    b @ b'A'..=b'F' => u64::from(b - b'A') + 10,
                    b @ b'a'..=b'f' => u64::from(b - b'a') + 10,
                    _ => return Err(fail(code)),
                };
                chunk += digit << (4 * i);
                str = str.substr(0, str.size() - 1);
            }
            units.push(chunk);
        }
        if str.size() != 0 {
            return Err(fail(code));
        }
        units.reverse();
        Ok(units)
    }
}

/// `InstreamId::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstreamIdType {
    /// `kCc`.
    Cc,
    /// `kService`.
    Service,
}

/// `types::InstreamId`: `CC1` to `CC4`, or `SERVICE1` to `SERVICE63`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstreamId {
    r#type: InstreamIdType,
    number: u8,
}

impl InstreamId {
    /// `InstreamId(type, number)`.
    fn new(r#type: InstreamIdType, number: u8) -> Self {
        Self { r#type, number }
    }

    /// `InstreamId::Parse`.
    pub fn parse(str: ResolvedSourceString<'_>) -> Result<Self, ParseStatus> {
        const CC_STR: &[u8] = b"CC";
        const SERVICE_STR: &[u8] = b"SERVICE";
        let code = ParseStatusCode::FailedToParseInstreamId;
        let mut str = str;
        let (r#type, max, consumed) = if str.str().starts_with(CC_STR) {
            (InstreamIdType::Cc, 4, CC_STR.len())
        } else if str.str().starts_with(SERVICE_STR) {
            (InstreamIdType::Service, 63, SERVICE_STR.len())
        } else {
            return Err(fail(code));
        };
        str.consume(consumed);

        let number = parse_decimal_integer(str).map_err(|_| fail(code))?;
        if number < 1 || number > max {
            return Err(fail(code));
        }
        // `max` is at most 63, so the value fits.
        Ok(Self::new(r#type, number as u8))
    }

    /// `GetType()`.
    pub fn get_type(&self) -> InstreamIdType {
        self.r#type
    }

    /// `GetNumber()`.
    pub fn get_number(&self) -> u8 {
        self.number
    }
}

/// `types::StableId`: an identifier of letters, digits and `+/=.-_`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StableId {
    id: String,
}

impl StableId {
    /// `StableId::Parse`.
    pub fn parse(str: ResolvedSourceString<'_>) -> Result<Self, ParseStatus> {
        let code = ParseStatusCode::FailedToParseStableId;
        let is_char_valid = |c: &u8| c.is_ascii_alphanumeric() || is_one_of(*c, b"+/=.-_");
        let bytes = str.str();
        if bytes.is_empty() || !bytes.iter().all(is_char_valid) {
            return Err(fail(code));
        }
        // Every byte is ASCII, so this is valid UTF-8.
        let id = std::str::from_utf8(bytes).map_err(|_| fail(code))?;
        Ok(Self { id: id.to_owned() })
    }

    /// `StableId::CreateForTesting`: the value of `Parse`, which must succeed.
    #[cfg(test)]
    pub fn create_for_testing(str: &str) -> Self {
        let bytes = str.as_bytes();
        let source = ResolvedSourceString::create_without_substitutions(1, 1, bytes);
        Self::parse(source).expect("a valid stable id in a test")
    }

    /// `Str()`.
    pub fn as_str(&self) -> &str {
        &self.id
    }
}

/// `types::AudioChannels`: the maximum channel count, and the audio coding
/// identifiers (such as `AC-3`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioChannels {
    max_channels: DecimalInteger,
    audio_coding_identifiers: Vec<String>,
}

impl AudioChannels {
    /// `AudioChannels(max_channels, audio_coding_identifiers)`.
    fn new(max_channels: DecimalInteger, audio_coding_identifiers: Vec<String>) -> Self {
        Self {
            max_channels,
            audio_coding_identifiers,
        }
    }

    /// `AudioChannels::Parse`: `<channels>[/<identifiers>[/...]]`, where the
    /// identifiers are separated by commas. Any text after a second `/` is not
    /// read.
    pub fn parse(str: ResolvedSourceString<'_>) -> Result<Self, ParseStatus> {
        let code = ParseStatusCode::FailedToParseAudioChannels;
        let mut str = str;
        let max_channels_str = str.consume_delimiter(b'/');
        let max_channels =
            parse_decimal_integer(max_channels_str).map_err(|cause| fail(code).add_cause(cause))?;

        let mut audio_coding_identifiers_str = str.consume_delimiter(b'/');
        let mut audio_coding_identifiers = Vec::new();
        let is_valid = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'-';
        while !audio_coding_identifiers_str.is_empty_str() {
            let identifier = audio_coding_identifiers_str.consume_delimiter(b',');
            let bytes = identifier.str();
            if bytes.is_empty() || !bytes.iter().all(is_valid) {
                return Err(fail(code));
            }
            let text = std::str::from_utf8(bytes).map_err(|_| fail(code))?;
            audio_coding_identifiers.push(text.to_owned());
        }
        Ok(Self::new(max_channels, audio_coding_identifiers))
    }

    /// `GetMaxChannels()`.
    pub fn get_max_channels(&self) -> DecimalInteger {
        self.max_channels
    }

    /// `GetAudioCodingIdentifiers()`.
    pub fn get_audio_coding_identifiers(&self) -> &[String] {
        &self.audio_coding_identifiers
    }
}

/// `ParseQuotedStringWithoutSubstitution`: the text between the quotes of
/// `source_str`, with no variables replaced. An empty result is an error unless
/// `allow_empty`.
pub fn parse_quoted_string_without_substitution(
    source_str: SourceString<'_>,
    allow_empty: bool,
) -> Result<SourceString<'_>, ParseStatus> {
    let code = ParseStatusCode::FailedToParseQuotedString;
    if source_str.size() < 2 {
        return Err(fail(code));
    }
    let bytes = source_str.str();
    if bytes.first() != Some(&b'"') {
        return Err(fail(code));
    }
    if bytes.last() != Some(&b'"') {
        return Err(fail(code));
    }
    let str = source_str.substr(1, source_str.size() - 2);
    if !allow_empty && str.is_empty_str() {
        return Err(fail(code));
    }
    Ok(str)
}

/// `ParseQuotedString`: as [`parse_quoted_string_without_substitution`], and
/// then the variables of the result are replaced. An empty result after the
/// replacement is an error unless `allow_empty`.
pub fn parse_quoted_string<'a>(
    source_str: SourceString<'a>,
    variable_dict: &'a VariableDictionary,
    sub_buffer: &'a mut SubstitutionBuffer,
    allow_empty: bool,
) -> Result<ResolvedSourceString<'a>, ParseStatus> {
    let str = parse_quoted_string_without_substitution(source_str, allow_empty)?;
    let resolved = variable_dict.resolve(str, sub_buffer)?;
    if !allow_empty && resolved.is_empty_str() {
        return Err(fail(ParseStatusCode::FailedToParseQuotedString));
    }
    Ok(resolved)
}

/// `types::AttributeListIterator::Item`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttributeItem<'a> {
    /// `name`.
    pub name: SourceString<'a>,
    /// `value`, quoted or not, as it is in the list.
    pub value: SourceString<'a>,
}

/// `types::AttributeListIterator`: reads `NAME=value` pairs, separated by
/// commas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttributeListIterator<'a> {
    remaining_content: SourceString<'a>,
}

/// `ExtractAttributeName`: the leading run of uppercase letters, digits and
/// dashes. It is consumed from `source_str` only when non-empty.
fn extract_attribute_name<'a>(source_str: &mut SourceString<'a>) -> Option<SourceString<'a>> {
    let mut str = *source_str;
    let end = str
        .str()
        .iter()
        .position(|c| !(c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'-'))
        .unwrap_or(usize::MAX);
    let name = str.consume(end);
    if name.is_empty_str() {
        return None;
    }
    *source_str = str;
    Some(name)
}

/// `ExtractAttributeValue`: a quoted string up to its closing quote, or the
/// text up to a comma, space or tab. Consumed from `source_str` only when a
/// value is found.
fn extract_attribute_value<'a>(source_str: &mut SourceString<'a>) -> Option<SourceString<'a>> {
    let mut str = *source_str;
    if str.is_empty_str() {
        return None;
    }
    if str.str().first() == Some(&b'"') {
        let matching_quote = str.str().iter().skip(1).position(|&b| b == b'"')?;
        // `find('"', 1)` returns an index, and the closing quote is one past
        // the skipped byte.
        let result = str.consume(matching_quote + 2);
        *source_str = str;
        return Some(result);
    }
    let end = str
        .str()
        .iter()
        .position(|&b| b == b',' || b == b' ' || b == b'\t')
        .unwrap_or(usize::MAX);
    let result = str.consume(end);
    if result.is_empty_str() {
        return None;
    }
    *source_str = str;
    Some(result)
}

impl<'a> AttributeListIterator<'a> {
    /// `AttributeListIterator(content)`.
    pub fn new(content: SourceString<'a>) -> Self {
        Self {
            remaining_content: content,
        }
    }

    /// `Next()`: the next attribute. Fails with `kReachedEOF` at the end.
    pub fn next_item(&mut self) -> Result<AttributeItem<'a>, ParseStatus> {
        let code = ParseStatusCode::MalformedAttributeList;
        let mut content = self.remaining_content;
        content.trim_start();
        if content.is_empty_str() {
            return Err(fail(ParseStatusCode::ReachedEOF));
        }

        let Some(name) = extract_attribute_name(&mut content) else {
            return Err(fail(code));
        };
        content.trim_start();
        if content.consume(1).str() != b"=" {
            return Err(fail(code));
        }
        content.trim_start();
        let Some(value) = extract_attribute_value(&mut content) else {
            return Err(fail(code));
        };
        content.trim_start();
        if !content.is_empty_str() && content.consume(1).str() != b"," {
            return Err(fail(code));
        }
        self.remaining_content = content;
        Ok(AttributeItem { name, value })
    }
}

/// `AttributeMap::Item`: a key, and the value found for it.
pub type AttributeEntry<'a> = (&'static str, Option<SourceString<'a>>);

/// `types::AttributeMap`: the attributes that a tag expects, sorted by key.
/// `fill` stores the values of the known keys, and returns the others.
#[derive(Debug)]
pub struct AttributeMap<'m, 'a> {
    items: &'m mut [AttributeEntry<'a>],
}

impl<'m, 'a> AttributeMap<'m, 'a> {
    /// `AttributeMap(sorted_items)`.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `sorted_items` is not sorted by key (the C++
    /// `DCHECK`).
    pub fn new(sorted_items: &'m mut [AttributeEntry<'a>]) -> Self {
        debug_assert!(sorted_items.windows(2).all(|w| w[0].0 <= w[1].0));
        Self {
            items: sorted_items,
        }
    }

    /// `MakeStorage(keys...)`: an entry for each key, with no value.
    pub fn make_storage(keys: &[&'static str]) -> Vec<AttributeEntry<'a>> {
        keys.iter().map(|&key| (key, None)).collect()
    }

    /// `Fill(iter)`: reads attributes until one is not a known key, which is
    /// returned. A known key that is already set is an error, and the iterator
    /// is left before that attribute.
    pub fn fill(
        &mut self,
        iter: &mut AttributeListIterator<'a>,
    ) -> Result<AttributeItem<'a>, ParseStatus> {
        loop {
            let iter_backup = *iter;
            let item = iter.next_item()?;
            let name = item.name.str();
            let index = self.items.partition_point(|(key, _)| key.as_bytes() < name);
            let Some(entry) = self.items.get_mut(index) else {
                return Ok(item);
            };
            if entry.0.as_bytes() != name {
                return Ok(item);
            }
            if entry.1.is_some() {
                *iter = iter_backup;
                return Err(fail(ParseStatusCode::AttributeListHasDuplicateNames));
            }
            entry.1 = Some(item.value);
        }
    }

    /// `FillUntilError(iter)`: fills until `fill` fails, and returns that error.
    pub fn fill_until_error(&mut self, iter: &mut AttributeListIterator<'a>) -> ParseStatus {
        loop {
            if let Err(error) = self.fill(iter) {
                return error;
            }
        }
    }

    /// The value stored for `key`, if one was found.
    pub fn value(&self, key: &str) -> Option<SourceString<'a>> {
        self.items
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, value)| *value)
    }
}
