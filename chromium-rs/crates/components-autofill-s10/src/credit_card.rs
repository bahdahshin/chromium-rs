// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/credit_card.h`
//! and `credit_card.cc`: the [`CreditCard`] class.
//!
//! The class uses other parts of Autofill that are not in any crate: the
//! `FormGroup` base class, the data quality validation, the string resources
//! and the `Suggestion::Icon` enum. The parts it calls are the methods of
//! [`CreditCardDeps`], which the caller implements. The `Icon` enum is ported in
//! [`crate::suggestion_icon`].
//!
//! Text is held as Rust `String`s. The C++ `std::u16string` can hold unpaired
//! surrogates, which a `String` cannot; they become U+FFFD here.
//!
//! The methods are split over the files of the `credit_card` directory:
//! [`labels`] has the display functions, [`form_group`] the `FormGroup`
//! methods, and [`comparison`] the comparisons and the duplicate checks.

pub mod comparison;
pub mod form_group;
pub mod labels;

#[cfg(test)]
mod tests;

use crate::constants::{
    AMEX_CARD_BENEFIT_SOURCE, BMO_CARD_BENEFIT_SOURCE, CURINOS_CARD_BENEFIT_SOURCE,
};
use chromium_base::time::Time;
use chromium_mojom::components::autofill::core::browser::data_model::payments::enum_types::{
    BenefitSource, CardCreationSource, CardInfoRetrievalEnrollmentState, Issuer,
    VirtualCardEnrollmentState, VirtualCardEnrollmentType,
};
use components_autofill_s1::autofill_clock::AutofillClock;
use components_autofill_s2::data_model_util::DataModelUtilDeps;
use components_autofill_s2::payments::payments_metadata::PaymentsMetadata;
use components_autofill_s2::usage_history_information::UsageHistoryInformation;
use components_autofill_s3::autofill_constants::{
    is_autofill_entry_with_use_date_deletable, K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA,
};
use components_autofill_s4::credit_card_network_identifiers::{
    AMERICAN_EXPRESS_CARD, DINERS_CARD, DISCOVER_CARD, ELO_CARD, GENERIC_CARD, JCB_CARD,
    MASTER_CARD, MIR_CARD, TROY_CARD, UNION_PAY, VERVE_CARD, VISA_CARD,
};
use components_autofill_s4::field_types::FieldTypeSet;
use components_autofill_s5::credit_card_number_validation::{
    get_card_network, strip_separators_and_normalize_digits, CardNumberIcu,
};
use url_s2::gurl::GURL;

use crate::constants::{CAPITAL_ONE_CARD_ART_URL, CAPITAL_ONE_LARGE_CARD_ART_URL};
use crate::resources::{ImageResourceId, StringId};
use crate::suggestion_icon::Icon;

/// The `kMidlineEllipsisDot` of `credit_card.h`: a bullet, a word joiner, a six
/// per em space and a word joiner.
pub const MIDLINE_ELLIPSIS_DOT: &str = "\u{2022}\u{2060}\u{2006}\u{2060}";

/// `kMidlineEllipsisPlainDot`: a bullet.
pub const MIDLINE_ELLIPSIS_PLAIN_DOT: char = '\u{2022}';

/// The name parts of `data_util::NameParts` (`autofill_data_util.h`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameParts {
    pub given: String,
    pub middle: String,
    pub family: String,
}

/// The data that the credit card methods need from the rest of Autofill. The
/// caller implements it. Every method returns what the C++ function returns.
pub trait CreditCardDeps: DataModelUtilDeps + CardNumberIcu {
    /// `l10n_util::GetStringUTF16(id)`.
    fn get_string(&self, id: StringId) -> String;

    /// `l10n_util::GetStringFUTF16(id, subs...)`: the string with `$1`, `$2`
    /// and so on replaced by `subs`.
    fn get_string_f(&self, id: StringId, subs: &[String]) -> String;

    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
    fn random_uuid(&self) -> String;

    /// `UMA_HISTOGRAM_COUNTS_1000(name, sample)`.
    fn record_histogram_counts_1000(&self, name: &str, sample: i64);

    /// `data_util::SplitName`.
    fn split_name(&self, name: &str) -> NameParts;

    /// `IsValidCreditCardExpirationDate(year, month, now)`.
    fn is_valid_credit_card_expiration_date(&self, year: i32, month: i32, now: Time) -> bool;

    /// `IsValidCreditCardExpirationYear(year, now)`.
    fn is_valid_credit_card_expiration_year(&self, year: i32, now: Time) -> bool;

    /// `FormGroup::GetMatchingTypes`, the base class method that `CreditCard`
    /// calls first. It adds to `matching_types`.
    fn form_group_get_matching_types(
        &self,
        text: &str,
        app_locale: Option<&str>,
        matching_types: &mut FieldTypeSet,
    );
}

/// `CreditCard::RecordType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordType {
    /// A card with a complete number managed by Chrome (and not representing
    /// something on the server).
    LocalCard,
    /// A card from Wallet with masked information. Such cards only have the
    /// last 4 digits of the card number.
    MaskedServerCard,
    /// A cached form of `MaskedServerCard`, with a full number.
    FullServerCard,
    /// A card generated from a server card by the card issuer. This card is not
    /// persisted in Chrome.
    VirtualCard,
}

/// `CreditCard`: a form group that stores card information.
#[derive(Clone, Debug)]
pub struct CreditCard {
    guid: String,
    is_user_confirmed: bool,
    record_type: RecordType,
    number: String,
    name_on_card: String,
    network: String,
    bank_name: String,
    expiration_month: i32,
    expiration_year: i32,
    server_id: String,
    billing_address_id: String,
    temp_card_first_name: String,
    temp_card_last_name: String,
    nickname: String,
    card_issuer: Issuer,
    issuer_id: String,
    instrument_id: i64,
    virtual_card_enrollment_state: VirtualCardEnrollmentState,
    virtual_card_enrollment_type: VirtualCardEnrollmentType,
    card_art_url: GURL,
    product_description: String,
    product_terms_url: GURL,
    benefit_source: String,
    cvc: String,
    cvc_modification_date: Time,
    card_info_retrieval_enrollment_state: CardInfoRetrievalEnrollmentState,
    card_creation_source: CardCreationSource,
    usage_history_information: UsageHistoryInformation,
    is_bnpl_card: bool,
}

/// The suffix of the GUID of a virtual card, to tell it from its masked server
/// card.
const VIRTUAL_CARD_IDENTIFIER_SUFFIX: &str = "_vcn";

/// The longest valid nickname, in UTF-16 code units.
const MAX_NICKNAME_LENGTH: usize = 25;

/// Converts `text` to UTF-16 code units.
pub(crate) fn to_u16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Converts UTF-16 code units to a `String`. An unpaired surrogate becomes
/// U+FFFD.
pub(crate) fn from_u16(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// `base::i18n::WrapStringWithLTRFormatting`: an LRE mark before `text` and a
/// PDF mark after it, when `text` is not empty.
pub(crate) fn wrap_string_with_ltr_formatting(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    // `kLeftToRightEmbeddingMark` and `kPopDirectionalFormatting` of
    // base/i18n/rtl.h.
    format!("\u{202A}{text}\u{202C}")
}

/// The sign of a comparison of UTF-16 strings, as `std::u16string::compare`
/// orders code units.
pub(crate) fn compare_u16(a: &str, b: &str) -> i32 {
    match a.encode_utf16().cmp(b.encode_utf16()) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// The value that `base::StringToInt` writes to its output for `text`: the digits
/// at the start of `text`, after leading whitespace and an optional sign, clamped
/// to the range of `i32`. The C++ writes this value even when `text` has other
/// characters after the number, and the expiration date code keeps it. Zero when
/// there are no digits.
pub(crate) fn string_to_int_output(text: &str) -> i32 {
    let trimmed = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    // Capped one above `i32::MAX`, so that the sum below cannot overflow.
    let cap = i64::from(i32::MAX) + 1;
    let mut magnitude: i64 = 0;
    for digit in digits.bytes().take_while(u8::is_ascii_digit) {
        magnitude = (magnitude * 10 + i64::from(digit - b'0')).min(cap);
    }
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// `CreditCard::GetObfuscatedStringForCardDigits(obfuscation_length, digits)`:
/// bullets followed by `digits`, wrapped in LTR formatting.
pub fn get_obfuscated_string_for_card_digits(obfuscation_length: usize, digits: &str) -> String {
    if digits.is_empty() {
        return String::new();
    }
    let mut obfuscated = get_midline_ellipsis_dots(obfuscation_length);
    obfuscated.push_str(digits);
    wrap_string_with_ltr_formatting(&obfuscated)
}

/// `CreditCard::GetMidlineEllipsisDots(num_dots)`.
pub fn get_midline_ellipsis_dots(num_dots: usize) -> String {
    let mut dots = String::with_capacity(MIDLINE_ELLIPSIS_DOT.len() * num_dots);
    for _ in 0..num_dots {
        dots.push_str(MIDLINE_ELLIPSIS_DOT);
    }
    dots
}

/// `CreditCard::GetMidlineEllipsisPlainDots(num_dots)`.
pub fn get_midline_ellipsis_plain_dots(num_dots: usize) -> String {
    std::iter::repeat_n(MIDLINE_ELLIPSIS_PLAIN_DOT, num_dots).collect()
}

/// `CreditCard::GetBenefitSourceStringFromEnum`.
pub fn get_benefit_source_string_from_enum(benefit_source: BenefitSource) -> &'static str {
    match benefit_source {
        BenefitSource::kSourceUnknown => "",
        BenefitSource::kSourceAmex => AMEX_CARD_BENEFIT_SOURCE,
        BenefitSource::kSourceBmo => BMO_CARD_BENEFIT_SOURCE,
        BenefitSource::kSourceCurinos => CURINOS_CARD_BENEFIT_SOURCE,
    }
}

/// `CreditCard::GetEnumFromBenefitSourceString`.
pub fn get_enum_from_benefit_source_string(benefit_source: &str) -> BenefitSource {
    if benefit_source == AMEX_CARD_BENEFIT_SOURCE {
        BenefitSource::kSourceAmex
    } else if benefit_source == BMO_CARD_BENEFIT_SOURCE {
        BenefitSource::kSourceBmo
    } else if benefit_source == CURINOS_CARD_BENEFIT_SOURCE {
        BenefitSource::kSourceCurinos
    } else {
        BenefitSource::kSourceUnknown
    }
}

/// `CreditCard::CreateVirtualCard`: a copy of a masked server card, with the
/// record type of a virtual card.
///
/// # Panics
///
/// Panics in a debug build if `card` is not a masked server card, as the C++
/// `DCHECK_EQ` does.
pub fn create_virtual_card(card: &CreditCard) -> CreditCard {
    debug_assert_eq!(card.record_type(), RecordType::MaskedServerCard);
    let mut virtual_card = card.clone();
    virtual_card.set_record_type(RecordType::VirtualCard);
    virtual_card
}

/// `CreditCard::CreateVirtualCardWithGuidSuffix`: as [`create_virtual_card`],
/// and the GUID gets the suffix `_vcn`.
///
/// # Panics
///
/// Panics in a debug build if `card` is not a masked server card.
pub fn create_virtual_card_with_guid_suffix(card: &CreditCard) -> Box<CreditCard> {
    debug_assert_eq!(card.record_type(), RecordType::MaskedServerCard);
    let mut virtual_card = Box::new(card.clone());
    virtual_card.set_record_type(RecordType::VirtualCard);
    let guid = format!("{}{}", card.guid(), VIRTUAL_CARD_IDENTIFIER_SUFFIX);
    virtual_card.set_guid(&guid);
    virtual_card
}

/// `CreditCard::IsNicknameValid`: a nickname is at most 25 code units long,
/// has no newline, carriage return or tab, and no ASCII digit. An empty nickname
/// is valid.
pub fn is_nickname_valid(nickname: &str) -> bool {
    let units = to_u16(nickname);
    if units.len() > MAX_NICKNAME_LENGTH {
        return false;
    }
    if units
        .iter()
        .any(|&c| c == u16::from(b'\n') || c == u16::from(b'\r') || c == u16::from(b'\t'))
    {
        return false;
    }
    if units
        .iter()
        .any(|&c| (u16::from(b'0')..=u16::from(b'9')).contains(&c))
    {
        return false;
    }
    true
}

/// `CreditCard::IsLocalCard`: whether `card` is present and is a local card.
pub fn is_local_card(card: Option<&CreditCard>) -> bool {
    card.is_some_and(|card| card.record_type() == RecordType::LocalCard)
}

/// `CreditCard::IconResourceId(Suggestion::Icon)`. The new FOP display is used
/// on Linux and ChromeOS, which this port covers.
///
/// # Panics
///
/// Panics for an icon that is not a card icon, as the C++ `NOTREACHED` does.
pub fn icon_resource_id(icon: Icon) -> ImageResourceId {
    use ImageResourceId as I;
    match icon {
        Icon::CardAmericanExpress => I::AutofillMetadataCcAmexNew,
        Icon::CardDiners => I::AutofillMetadataCcDiners,
        Icon::CardDiscover => I::AutofillMetadataCcDiscover,
        Icon::CardElo => I::AutofillMetadataCcElo,
        Icon::CardJcb => I::AutofillMetadataCcJcb,
        Icon::CardMasterCard => I::AutofillMetadataCcMastercard,
        Icon::CardMir => I::AutofillMetadataCcMir,
        Icon::CardTroy => I::AutofillMetadataCcTroy,
        Icon::CardUnionPay => I::AutofillMetadataCcUnionpay,
        Icon::CardVerve => I::AutofillMetadataCcVerve,
        Icon::CardVisa => I::AutofillMetadataCcVisa,
        Icon::CardGeneric | Icon::SaveAndFill => I::AutofillMetadataCcGeneric,
        Icon::Account
        | Icon::CardGenericSpark
        | Icon::Close
        | Icon::Code
        | Icon::Delete
        | Icon::Device
        | Icon::Vehicle
        | Icon::VehicleSpark
        | Icon::Work
        | Icon::Edit
        | Icon::Email
        | Icon::Gmail
        | Icon::GooglePhotos
        | Icon::GoogleCalendar
        | Icon::Error
        | Icon::Globe
        | Icon::Google
        | Icon::GoogleMonochrome
        | Icon::GooglePasswordManager
        | Icon::GooglePay
        | Icon::Home
        | Icon::IdCard
        | Icon::IdCard2
        | Icon::IdCard2Spark
        | Icon::IdCardSpark
        | Icon::Iban
        | Icon::Key
        | Icon::Location
        | Icon::LocationSpark
        | Icon::LoyaltyPrograms
        | Icon::LoyaltyProgramsSpark
        | Icon::Magic
        | Icon::MailAsterisk
        | Icon::NoIcon
        | Icon::OfferTag
        | Icon::OpenInNew
        | Icon::Order
        | Icon::OrderSpark
        | Icon::Passport
        | Icon::PassportSpark
        | Icon::PenSpark
        | Icon::PersonCheck
        | Icon::QuestionMark
        | Icon::RecoveryPassword
        | Icon::ScanCreditCard
        | Icon::Settings
        | Icon::Shipment
        | Icon::ShipmentSpark
        | Icon::TextSpark
        | Icon::Undo
        | Icon::BnplGeneric
        | Icon::BnplAffirm
        | Icon::BnplAfterpay
        | Icon::BnplKlarna
        | Icon::BnplZip
        | Icon::GoogleWallet
        | Icon::GoogleWalletMonochrome
        | Icon::AndroidMessages
        | Icon::Flight
        | Icon::FlightSpark
        | Icon::Spark
        | Icon::SadTab => panic!("NOTREACHED: {icon:?} is not a card icon"),
    }
}

/// `CreditCard::IconResourceId(std::string_view)`: converts the network name to
/// its icon, then gets the resource.
///
/// # Panics
///
/// Panics if `network` is not one of the network names, as the C++ `CHECK_EQ`
/// with `kGenericCard` does.
pub fn icon_resource_id_from_str(network: &str) -> ImageResourceId {
    icon_resource_id(convert_card_network_into_icon(network))
}

/// `ConvertCardNetworkIntoIcon`: the icon of a network name.
///
/// # Panics
///
/// Panics if `network` is not a network name and not the generic card, as the
/// C++ `CHECK_EQ` does.
pub fn convert_card_network_into_icon(network: &str) -> Icon {
    if network == AMERICAN_EXPRESS_CARD {
        Icon::CardAmericanExpress
    } else if network == DINERS_CARD {
        Icon::CardDiners
    } else if network == DISCOVER_CARD {
        Icon::CardDiscover
    } else if network == ELO_CARD {
        Icon::CardElo
    } else if network == JCB_CARD {
        Icon::CardJcb
    } else if network == MASTER_CARD {
        Icon::CardMasterCard
    } else if network == MIR_CARD {
        Icon::CardMir
    } else if network == TROY_CARD {
        Icon::CardTroy
    } else if network == UNION_PAY {
        Icon::CardUnionPay
    } else if network == VERVE_CARD {
        Icon::CardVerve
    } else if network == VISA_CARD {
        Icon::CardVisa
    } else {
        assert_eq!(
            network, GENERIC_CARD,
            "the network list needs an entry for a new card"
        );
        Icon::CardGeneric
    }
}

/// `NetworkForFill` of `credit_card.cc`: the name of a network to fill, from the
/// string resources. The generic card has no name, so it gives an empty string.
///
/// # Panics
///
/// Panics in a debug build for a network that is not listed, as the C++
/// `DCHECK_EQ` does.
pub fn network_for_fill(deps: &dyn CreditCardDeps, network: &str) -> String {
    let id = if network == AMERICAN_EXPRESS_CARD {
        StringId::AutofillCcAmex
    } else if network == DINERS_CARD {
        StringId::AutofillCcDiners
    } else if network == DISCOVER_CARD {
        StringId::AutofillCcDiscover
    } else if network == ELO_CARD {
        StringId::AutofillCcElo
    } else if network == JCB_CARD {
        StringId::AutofillCcJcb
    } else if network == MASTER_CARD {
        StringId::AutofillCcMastercard
    } else if network == MIR_CARD {
        StringId::AutofillCcMir
    } else if network == TROY_CARD {
        StringId::AutofillCcTroy
    } else if network == UNION_PAY {
        StringId::AutofillCcUnionPay
    } else if network == VERVE_CARD {
        StringId::AutofillCcVerve
    } else if network == VISA_CARD {
        StringId::AutofillCcVisa
    } else {
        debug_assert_eq!(GENERIC_CARD, network);
        return String::new();
    };
    deps.get_string(id)
}

/// `CreditCard::NetworkForDisplay(network)`: the user-visible name of a network.
pub fn network_for_display(deps: &dyn CreditCardDeps, network: &str) -> String {
    if network == GENERIC_CARD {
        return deps.get_string(StringId::AutofillCcGeneric);
    }
    if network == AMERICAN_EXPRESS_CARD {
        return deps.get_string(StringId::AutofillCcAmexShort);
    }
    network_for_fill(deps, network)
}

/// `GetLastFourDigits` of `credit_card.cc`: the last four digits of `number`,
/// after its separators are stripped. Fewer if there are not enough.
pub(crate) fn get_last_four_digits(deps: &dyn CardNumberIcu, number: &str) -> String {
    const NUM_LAST_DIGITS: usize = 4;
    let stripped = strip_separators_and_normalize_digits(deps, &to_u16(number));
    if stripped.len() <= NUM_LAST_DIGITS {
        return from_u16(&stripped);
    }
    from_u16(&stripped[stripped.len() - NUM_LAST_DIGITS..])
}

impl CreditCard {
    /// `CreditCard(const std::string& guid)`: a local card with `guid`.
    pub fn with_guid(guid: &str) -> Self {
        Self {
            guid: guid.to_string(),
            is_user_confirmed: false,
            record_type: RecordType::LocalCard,
            number: String::new(),
            name_on_card: String::new(),
            network: GENERIC_CARD.to_string(),
            bank_name: String::new(),
            expiration_month: 0,
            expiration_year: 0,
            server_id: String::new(),
            billing_address_id: String::new(),
            temp_card_first_name: String::new(),
            temp_card_last_name: String::new(),
            nickname: String::new(),
            card_issuer: Issuer::kIssuerUnknown,
            issuer_id: String::new(),
            instrument_id: 0,
            virtual_card_enrollment_state: VirtualCardEnrollmentState::kUnspecified,
            virtual_card_enrollment_type: VirtualCardEnrollmentType::kTypeUnspecified,
            card_art_url: GURL::default(),
            product_description: String::new(),
            product_terms_url: GURL::default(),
            benefit_source: String::new(),
            cvc: String::new(),
            cvc_modification_date: Time::default(),
            card_info_retrieval_enrollment_state:
                CardInfoRetrievalEnrollmentState::kRetrievalUnspecified,
            card_creation_source: CardCreationSource::kCreationSourceUnspecified,
            usage_history_information: UsageHistoryInformation::default(),
            is_bnpl_card: false,
        }
    }

    /// `CreditCard()`: a local card with a random GUID.
    pub fn new(deps: &dyn CreditCardDeps) -> Self {
        Self::with_guid(&deps.random_uuid())
    }

    /// `CreditCard(RecordType type, const std::string& server_id)`: a server
    /// card. `record_type` must be `MaskedServerCard` or `FullServerCard`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build for another record type, as the C++ `DCHECK`
    /// does.
    pub fn with_server_id(
        deps: &dyn CreditCardDeps,
        record_type: RecordType,
        server_id: &str,
    ) -> Self {
        debug_assert!(
            record_type == RecordType::MaskedServerCard
                || record_type == RecordType::FullServerCard
        );
        let mut card = Self::new(deps);
        card.record_type = record_type;
        card.server_id = server_id.to_string();
        card
    }

    /// `CreditCard(RecordType type, int64_t instrument_id)`: a server card with
    /// a non-legacy instrument id. `record_type` must be `MaskedServerCard` or
    /// `FullServerCard`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build for another record type.
    pub fn with_instrument_id(
        deps: &dyn CreditCardDeps,
        record_type: RecordType,
        instrument_id: i64,
    ) -> Self {
        debug_assert!(
            record_type == RecordType::MaskedServerCard
                || record_type == RecordType::FullServerCard
        );
        let mut card = Self::new(deps);
        card.record_type = record_type;
        card.instrument_id = instrument_id;
        card
    }

    /// `guid()`.
    pub fn guid(&self) -> &str {
        &self.guid
    }

    /// `set_guid(guid)`.
    pub fn set_guid(&mut self, guid: &str) {
        self.guid = guid.to_string();
    }

    /// `is_user_confirmed()`: whether the user saved the card in settings.
    pub fn is_user_confirmed(&self) -> bool {
        self.is_user_confirmed
    }

    /// `set_is_user_confirmed(value)`.
    pub fn set_is_user_confirmed(&mut self, is_user_confirmed: bool) {
        self.is_user_confirmed = is_user_confirmed;
    }

    /// `network()`: the network issuer, one of the network names.
    pub fn network(&self) -> &str {
        &self.network
    }

    /// `bank_name()`.
    pub fn bank_name(&self) -> &str {
        &self.bank_name
    }

    /// `set_bank_name(bank_name)`.
    pub fn set_bank_name(&mut self, bank_name: &str) {
        self.bank_name = bank_name.to_string();
    }

    /// `expiration_month()`: zero if absent.
    pub fn expiration_month(&self) -> i32 {
        self.expiration_month
    }

    /// `expiration_year()`: zero if absent.
    pub fn expiration_year(&self) -> i32 {
        self.expiration_year
    }

    /// `server_id()`.
    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    /// `set_server_id(server_id)`.
    pub fn set_server_id(&mut self, server_id: &str) {
        self.server_id = server_id.to_string();
    }

    /// `nickname()`.
    pub fn nickname(&self) -> &str {
        &self.nickname
    }

    /// `instrument_id()`.
    pub fn instrument_id(&self) -> i64 {
        self.instrument_id
    }

    /// `set_instrument_id(instrument_id)`.
    pub fn set_instrument_id(&mut self, instrument_id: i64) {
        self.instrument_id = instrument_id;
    }

    /// `card_issuer()`.
    pub fn card_issuer(&self) -> Issuer {
        self.card_issuer
    }

    /// `set_card_issuer(card_issuer)`.
    pub fn set_card_issuer(&mut self, card_issuer: Issuer) {
        self.card_issuer = card_issuer;
    }

    /// `issuer_id()`.
    pub fn issuer_id(&self) -> &str {
        &self.issuer_id
    }

    /// `set_issuer_id(issuer_id)`.
    pub fn set_issuer_id(&mut self, issuer_id: &str) {
        self.issuer_id = issuer_id.to_string();
    }

    /// `record_type()`: how this card is stored.
    pub fn record_type(&self) -> RecordType {
        self.record_type
    }

    /// `set_record_type(rt)`.
    pub fn set_record_type(&mut self, record_type: RecordType) {
        self.record_type = record_type;
    }

    /// `number()`: the card number. For a masked server card, the last four
    /// digits.
    pub fn number(&self) -> &str {
        &self.number
    }

    /// `billing_address_id()`.
    pub fn billing_address_id(&self) -> &str {
        &self.billing_address_id
    }

    /// `set_billing_address_id(id)`.
    pub fn set_billing_address_id(&mut self, id: &str) {
        self.billing_address_id = id.to_string();
    }

    /// `virtual_card_enrollment_state()`.
    pub fn virtual_card_enrollment_state(&self) -> VirtualCardEnrollmentState {
        self.virtual_card_enrollment_state
    }

    /// `set_virtual_card_enrollment_state(state)`.
    pub fn set_virtual_card_enrollment_state(&mut self, state: VirtualCardEnrollmentState) {
        self.virtual_card_enrollment_state = state;
    }

    /// `virtual_card_enrollment_type()`.
    pub fn virtual_card_enrollment_type(&self) -> VirtualCardEnrollmentType {
        self.virtual_card_enrollment_type
    }

    /// `set_virtual_card_enrollment_type(type)`.
    pub fn set_virtual_card_enrollment_type(&mut self, enrollment_type: VirtualCardEnrollmentType) {
        self.virtual_card_enrollment_type = enrollment_type;
    }

    /// `card_art_url()`.
    pub fn card_art_url(&self) -> &GURL {
        &self.card_art_url
    }

    /// `set_card_art_url(card_art_url)`.
    pub fn set_card_art_url(&mut self, card_art_url: GURL) {
        self.card_art_url = card_art_url;
    }

    /// `product_description()`.
    pub fn product_description(&self) -> &str {
        &self.product_description
    }

    /// `set_product_description(product_description)`.
    pub fn set_product_description(&mut self, product_description: &str) {
        self.product_description = product_description.to_string();
    }

    /// `product_terms_url()`.
    pub fn product_terms_url(&self) -> &GURL {
        &self.product_terms_url
    }

    /// `set_product_terms_url(product_terms_url)`.
    pub fn set_product_terms_url(&mut self, product_terms_url: GURL) {
        self.product_terms_url = product_terms_url;
    }

    /// `benefit_source()`.
    pub fn benefit_source(&self) -> &str {
        &self.benefit_source
    }

    /// `set_benefit_source(benefit_source)`.
    pub fn set_benefit_source(&mut self, benefit_source: &str) {
        self.benefit_source = benefit_source.to_string();
    }

    /// `cvc()`: the card verification code. May be empty.
    pub fn cvc(&self) -> &str {
        &self.cvc
    }

    /// `clear_cvc()`.
    pub fn clear_cvc(&mut self) {
        self.cvc.clear();
    }

    /// `set_cvc(cvc)`.
    pub fn set_cvc(&mut self, cvc: &str) {
        self.cvc = cvc.to_string();
    }

    /// `cvc_modification_date()`.
    pub fn cvc_modification_date(&self) -> Time {
        self.cvc_modification_date
    }

    /// `set_cvc_modification_date(date)`.
    pub fn set_cvc_modification_date(&mut self, date: Time) {
        self.cvc_modification_date = date;
    }

    /// `card_info_retrieval_enrollment_state()`.
    pub fn card_info_retrieval_enrollment_state(&self) -> CardInfoRetrievalEnrollmentState {
        self.card_info_retrieval_enrollment_state
    }

    /// `set_card_info_retrieval_enrollment_state(state)`.
    pub fn set_card_info_retrieval_enrollment_state(
        &mut self,
        state: CardInfoRetrievalEnrollmentState,
    ) {
        self.card_info_retrieval_enrollment_state = state;
    }

    /// `card_creation_source()`.
    pub fn card_creation_source(&self) -> CardCreationSource {
        self.card_creation_source
    }

    /// `set_card_creation_source(source)`.
    pub fn set_card_creation_source(&mut self, source: CardCreationSource) {
        self.card_creation_source = source;
    }

    /// `usage_history()`.
    pub fn usage_history(&self) -> &UsageHistoryInformation {
        &self.usage_history_information
    }

    /// `usage_history()` for writing.
    pub fn usage_history_mut(&mut self) -> &mut UsageHistoryInformation {
        &mut self.usage_history_information
    }

    /// `is_bnpl_card()`: whether the card was created during the BNPL flow.
    pub fn is_bnpl_card(&self) -> bool {
        self.is_bnpl_card
    }

    /// `set_is_bnpl_card(value)`.
    pub fn set_is_bnpl_card(&mut self, is_bnpl_card: bool) {
        self.is_bnpl_card = is_bnpl_card;
    }

    /// `SetNetworkForMaskedCard(network)`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if the record type is not a masked server card.
    pub fn set_network_for_masked_card(&mut self, network: &str) {
        debug_assert_eq!(RecordType::MaskedServerCard, self.record_type());
        self.network = network.to_string();
    }

    /// `GetMetadata()`: the usage metadata of the card.
    pub fn get_metadata(&self) -> PaymentsMetadata {
        let mut metadata = PaymentsMetadata::from_model(&self.usage_history_information);
        metadata.id = if self.record_type == RecordType::LocalCard {
            self.guid.clone()
        } else {
            self.server_id.clone()
        };
        metadata.billing_address_id = self.billing_address_id.clone();
        metadata
    }

    /// `GetRankingScore(current_time)`.
    pub fn get_ranking_score(&self, current_time: Time) -> f64 {
        self.usage_history_information
            .get_ranking_score(current_time)
    }

    /// `HasGreaterRankingThan(other, comparison_time)`.
    pub fn has_greater_ranking_than(&self, other: &CreditCard, comparison_time: Time) -> bool {
        self.usage_history_information
            .has_greater_ranking_than(&other.usage_history_information, comparison_time)
    }

    /// `SetMetadata(metadata)`: sets the usage data and the billing address when
    /// the ID matches. Returns whether it matched.
    pub fn set_metadata(&mut self, metadata: &PaymentsMetadata) -> bool {
        let expected_id = if self.record_type == RecordType::LocalCard {
            self.guid.as_str()
        } else {
            self.server_id.as_str()
        };
        if metadata.id != expected_id {
            return false;
        }
        self.usage_history_information
            .set_use_count(metadata.use_count);
        self.usage_history_information
            .set_use_date(Some(metadata.use_date), 1);
        self.billing_address_id = metadata.billing_address_id.clone();
        true
    }

    /// `IsDeletable()`: expired, and not used for longer than
    /// `kDisusedDataModelDeletionTimeDelta`.
    pub fn is_deletable(&self, deps: &dyn CreditCardDeps) -> bool {
        is_autofill_entry_with_use_date_deletable(self.usage_history_information.use_date())
            && self.is_expired(
                deps,
                AutofillClock::now() - K_DISUSED_DATA_MODEL_DELETION_TIME_DELTA,
            )
    }

    /// `RecordAndLogUse()`: logs the days since the last use, then records this
    /// use.
    pub fn record_and_log_use(&mut self, deps: &dyn CreditCardDeps) {
        let days = (AutofillClock::now() - self.usage_history_information.use_date()).in_days();
        deps.record_histogram_counts_1000("Autofill.DaysSinceLastUse.CreditCard", days);
        self.usage_history_information
            .record_use_date(AutofillClock::now());
        self.usage_history_information
            .set_use_count(self.usage_history_information.use_count() + 1);
    }

    /// `IsExpired(current_time)`: whether the expiration date is not valid at
    /// `current_time`.
    pub fn is_expired(&self, deps: &dyn CreditCardDeps, current_time: Time) -> bool {
        !deps.is_valid_credit_card_expiration_date(
            self.expiration_year,
            self.expiration_month,
            current_time,
        )
    }

    /// `masked()`: whether the card is a masked server card or a virtual card.
    pub fn masked(&self) -> bool {
        self.record_type() == RecordType::MaskedServerCard
            || self.record_type() == RecordType::VirtualCard
    }

    /// `ShouldUpdateExpiration()`.
    pub fn should_update_expiration(&self, deps: &dyn CreditCardDeps) -> bool {
        self.is_expired(deps, AutofillClock::now())
    }

    /// `IsCompleteValidCard()`: not expired, with a name, and with a valid
    /// number unless it is masked.
    pub fn is_complete_valid_card(&self, deps: &dyn CreditCardDeps) -> bool {
        !self.is_expired(deps, AutofillClock::now())
            && self.has_name_on_card()
            && (self.masked() || self.has_valid_card_number(deps))
    }

    /// `HasNameOnCard()`.
    pub fn has_name_on_card(&self) -> bool {
        !self.name_on_card.is_empty()
    }

    /// `HasNonEmptyValidNickname()`: a non-empty nickname that passes
    /// [`is_nickname_valid`].
    pub fn has_non_empty_valid_nickname(&self) -> bool {
        if self.nickname.is_empty() {
            return false;
        }
        is_nickname_valid(&self.nickname)
    }

    /// `HasRichCardArtImageFromMetadata()`: the card art URL is valid and is not
    /// one of the Capital One static images.
    pub fn has_rich_card_art_image_from_metadata(&self) -> bool {
        self.card_art_url().is_valid()
            && self.card_art_url().spec() != CAPITAL_ONE_LARGE_CARD_ART_URL.as_bytes()
            && self.card_art_url().spec() != CAPITAL_ONE_CARD_ART_URL.as_bytes()
    }

    /// `IsEnrolledInCardInfoRetrieval()`.
    pub fn is_enrolled_in_card_info_retrieval(&self) -> bool {
        self.card_info_retrieval_enrollment_state()
            == CardInfoRetrievalEnrollmentState::kRetrievalEnrolled
            && self.record_type() == RecordType::MaskedServerCard
    }

    /// `HasValidCardNumber()`.
    pub fn has_valid_card_number(&self, deps: &dyn CreditCardDeps) -> bool {
        components_autofill_s5::credit_card_number_validation::is_valid_credit_card_number(
            deps,
            &to_u16(&self.number),
        )
    }

    /// `HasValidExpirationYear()`.
    pub fn has_valid_expiration_year(&self, deps: &dyn CreditCardDeps) -> bool {
        deps.is_valid_credit_card_expiration_year(self.expiration_year, AutofillClock::now())
    }

    /// `HasValidExpirationDate()`.
    pub fn has_valid_expiration_date(&self, deps: &dyn CreditCardDeps) -> bool {
        deps.is_valid_credit_card_expiration_date(
            self.expiration_year,
            self.expiration_month,
            AutofillClock::now(),
        )
    }

    /// `IsValid()`: a valid card number and a valid expiration date.
    pub fn is_valid(&self, deps: &dyn CreditCardDeps) -> bool {
        self.has_valid_card_number(deps) && self.has_valid_expiration_date(deps)
    }

    /// `SetNumber(number)`: sets the number, and for a full number the network.
    pub fn set_number(&mut self, deps: &dyn CreditCardDeps, number: &str) {
        self.number = number.to_string();
        // Set the type based on the card number, but only for full numbers, not
        // when there are masked cards from the server (last 4 digits).
        if self.record_type != RecordType::MaskedServerCard {
            let stripped = strip_separators_and_normalize_digits(deps, &to_u16(&self.number));
            self.network = get_card_network(deps, &stripped).to_string();
        }
    }

    /// `SetNickname(nickname)`: replaces tabs and newlines with spaces, then
    /// trims the spaces at both ends.
    pub fn set_nickname(&mut self, nickname: &str) {
        let replaced: String = nickname
            .chars()
            .map(|c| {
                if c == '\t' || c == '\r' || c == '\n' {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        self.nickname = replaced.trim_matches(' ').to_string();
    }

    /// `SetNameOnCardFromSeparateParts()`: the full name from the first and last
    /// name parts. Both parts are then cleared.
    ///
    /// # Panics
    ///
    /// Panics in a debug build if either part is empty.
    pub(crate) fn set_name_on_card_from_separate_parts(&mut self) {
        debug_assert!(
            !self.temp_card_first_name.is_empty() && !self.temp_card_last_name.is_empty()
        );
        self.name_on_card = format!("{} {}", self.temp_card_first_name, self.temp_card_last_name);
        self.temp_card_first_name.clear();
        self.temp_card_last_name.clear();
    }

    /// `expiration_month` of the card, for the parts in `form_group`.
    pub(crate) fn set_expiration_month_raw(&mut self, month: i32) {
        self.expiration_month = month;
    }

    /// `expiration_year` of the card, for the parts in `form_group`.
    pub(crate) fn set_expiration_year_raw(&mut self, year: i32) {
        self.expiration_year = year;
    }

    /// The card's name on the card, for the parts in `form_group` and
    /// `comparison`.
    pub(crate) fn name_on_card(&self) -> &str {
        &self.name_on_card
    }

    /// Clears the temporary name parts, for `form_group`.
    pub(crate) fn clear_temp_names(&mut self) {
        self.temp_card_first_name.clear();
        self.temp_card_last_name.clear();
    }

    /// The temporary name parts, as `(first, last)`, for `form_group`.
    pub(crate) fn temp_names(&self) -> (&str, &str) {
        (&self.temp_card_first_name, &self.temp_card_last_name)
    }

    /// Sets the first temporary name part, for `form_group`.
    pub(crate) fn set_temp_first_name(&mut self, value: &str) {
        self.temp_card_first_name = value.to_string();
    }

    /// Sets the last temporary name part, for `form_group`.
    pub(crate) fn set_temp_last_name(&mut self, value: &str) {
        self.temp_card_last_name = value.to_string();
    }

    /// Sets the full name on the card, for `form_group`.
    pub(crate) fn set_name_on_card(&mut self, value: &str) {
        self.name_on_card = value.to_string();
    }
}
