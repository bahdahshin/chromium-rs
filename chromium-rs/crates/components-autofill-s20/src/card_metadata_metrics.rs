// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/card_metadata_metrics.h`
//! and `.cc`.
//!
//! The UMA histograms of the C++ file are recorded to a per-thread
//! [`Histograms`] recorder, read with [`uma_histograms`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_autofill_s10::constants::{
    AMEX_CARD_BENEFIT_SOURCE, AMEX_CARD_ISSUER_ID, ANZ_CARD_ISSUER_ID, BMO_CARD_BENEFIT_SOURCE,
    BMO_CARD_ISSUER_ID, CAPITAL_ONE_CARD_ISSUER_ID, CHASE_CARD_ISSUER_ID, CITI_CARD_ISSUER_ID,
    CURINOS_CARD_BENEFIT_SOURCE, DISCOVER_CARD_ISSUER_ID, LLOYDS_CARD_ISSUER_ID,
    MARQETA_CARD_ISSUER_ID, NAB_CARD_ISSUER_ID, NATWEST_CARD_ISSUER_ID,
};
use components_autofill_s10::credit_card::{CreditCard, RecordType};
use components_autofill_s2::payments::credit_card_benefit::CreditCardBenefitType;
use components_autofill_s4::credit_card_network_identifiers::{MASTER_CARD, VISA_CARD};

// The below issuer, network, and benefit source names are used for logging
// purposes. The issuers, networks, and benefit sources must be consistent with
// the Autofill.CreditCardIssuerId, Autofill.CreditCardNetwork, and
// Autofill.CreditCardBenefitSource respectively, in the
// tools/metrics/histograms/metadata/autofill/histograms.xml file.
pub const AMERICAN_EXPRESS: &str = "Amex";
pub const ANZ: &str = "Anz";
pub const BMO: &str = "Bmo";
pub const CAPITAL_ONE: &str = "CapitalOne";
pub const CHASE: &str = "Chase";
pub const CITI: &str = "Citi";
pub const CURINOS: &str = "Curinos";
pub const DISCOVER: &str = "Discover";
pub const LLOYDS: &str = "Lloyds";
pub const MARQETA: &str = "Marqeta";
pub const NAB: &str = "Nab";
pub const NATWEST: &str = "Natwest";
pub const MASTERCARD: &str = "Mastercard";
pub const VISA: &str = "Visa";

pub const PRODUCT_NAME_AND_ART_IMAGE_BOTH_SHOWN_SUFFIX: &str = "ProductDescriptionAndArtImageShown";
pub const PRODUCT_NAME_SHOWN_ONLY_SUFFIX: &str = "ProductDescriptionShown";
pub const ART_IMAGE_SHOWN_ONLY_SUFFIX: &str = "ArtImageShown";
pub const PRODUCT_NAME_AND_ART_IMAGE_NOT_SHOWN_SUFFIX: &str = "MetadataNotShown";

/// `CardMetadataLoggingEvent`. These values are persisted to logs. Entries
/// should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardMetadataLoggingEvent {
    /// Suggestions were shown.
    Shown = 0,
    /// Suggestion was selected.
    Selected = 1,
    /// Suggestion was filled into the form.
    Filled = 2,
    /// Form was about to be submitted, after being filled with a suggestion.
    WillSubmit = 3,
    /// Form was submitted, after being filled with a suggestion.
    Submitted = 4,
}

impl CardMetadataLoggingEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Submitted;
}

/// `CardBenefitFormEvent`. All server cards with card benefit available Form
/// Events are logged once per page load. These values are persisted to logs.
/// Entries should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardBenefitFormEvent {
    /// Suggestions containing cards with a benefit available were shown.
    SuggestionWithBenefitShown = 0,
    /// Suggestions containing cards with a benefit available were shown when the
    /// user had two or more server cards.
    SuggestionWithBenefitShownWithMultipleServerCards = 1,
    /// A suggestion of a masked server card with a benefit available was
    /// selected.
    SuggestionWithBenefitSelected = 2,
    // The value 3 is not used. See the C++ header.
    /// A suggestion of a masked server card with a benefit available was
    /// selected when the user had two or more server cards.
    SuggestionWithBenefitSelectedWithMultipleServerCards = 4,
    /// A suggestion of a masked server card without a benefit available was
    /// selected when the user had two or more server cards, and at least one had
    /// a benefit available.
    SuggestionWithoutBenefitSelectedWithMultipleServerCards = 5,
    /// A suggestion of a masked server card with a benefit available was filled.
    SuggestionWithBenefitFilled = 6,
    // The value 7 is not used. See the C++ header.
    /// A suggestion of a masked server card with a benefit available was filled
    /// when the user had two or more server cards.
    SuggestionWithBenefitFilledWithMultipleServerCards = 8,
    /// A suggestion of a masked server card without a benefit available was
    /// filled when the user had two or more server cards, and at least one had a
    /// benefit available.
    SuggestionWithoutBenefitFilledWithMultipleServerCards = 9,
    /// A suggestion of a masked server card with a benefit available was
    /// submitted.
    SuggestionWithBenefitSubmitted = 10,
    // The value 11 is not used. See the C++ header.
    /// A suggestion of a masked server card with a benefit available was
    /// submitted when the user had two or more server cards.
    SuggestionWithBenefitSubmittedWithMultipleServerCards = 12,
    /// A suggestion of a masked server card without a benefit available was
    /// submitted when the user had two or more server cards, and at least one had
    /// a benefit available.
    SuggestionWithoutBenefitSubmittedWithMultipleServerCards = 13,
}

impl CardBenefitFormEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SuggestionWithoutBenefitSubmittedWithMultipleServerCards;
}

/// `HasBeenLogged`: a `base::StrongAlias<bool>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HasBeenLogged(bool);

impl HasBeenLogged {
    /// Wraps `value`.
    pub const fn new(value: bool) -> Self {
        Self(value)
    }

    /// `value()`.
    pub const fn value(self) -> bool {
        self.0
    }
}

/// `CardMetadataLoggingContext::CardBenefitLoggingContext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardBenefitLoggingContext {
    pub benefit_source: String,
    pub benefit_type: CreditCardBenefitType,
}

/// `CardMetadataLoggingContext`: groups the metadata-related information of
/// some set of credit cards. Used for metrics logging whether metadata is
/// available and/or shown with credit card suggestions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardMetadataLoggingContext {
    /// Whether a shown suggestion had a product description.
    pub card_product_description_shown: bool,
    /// Whether a shown suggestion had a card art image.
    pub card_art_image_shown: bool,
    /// The issuers and networks with metadata that were not selected. Only
    /// available when logging the selected form event.
    pub not_selected_issuer_ids_and_networks: BTreeSet<String>,
    /// Whether suggestions from each issuer or network had metadata.
    pub issuer_or_network_to_metadata_availability: BTreeMap<String, bool>,
    /// The instrument ids of the cards shown to the user that had metadata.
    pub instruments_with_metadata_available: BTreeSet<i64>,
    /// The selected card's issuer and network, and whether the card had
    /// metadata. `None` if there is no selected card.
    pub selected_issuer_or_network_to_metadata_availability: Option<BTreeMap<String, bool>>,
    /// The instrument ids to benefit sources and types for the credit card
    /// suggestions shown with a card benefit.
    pub instrument_ids_to_available_benefit_context: BTreeMap<i64, CardBenefitLoggingContext>,
    /// The selected card benefit source.
    pub selected_benefit_source: String,
    /// The selected card benefit type.
    pub selected_benefit_type: CreditCardBenefitType,
    /// The selected card instrument id.
    pub selected_card_instrument_id: i64,
    /// The number of masked server card suggestions. Wraps like the C++
    /// `uint8_t`.
    pub masked_server_card_count: u8,
}

impl CardMetadataLoggingContext {
    /// `DidShowCardWithBenefitAvailable()`: whether any shown suggestion's card
    /// has a benefit available.
    pub fn did_show_card_with_benefit_available(&self) -> bool {
        !self.instrument_ids_to_available_benefit_context.is_empty()
    }

    /// `SelectedCardHasBenefitAvailable()`.
    pub fn selected_card_has_benefit_available(&self) -> bool {
        self.instrument_ids_to_available_benefit_context
            .contains_key(&self.selected_card_instrument_id)
    }

    /// `SelectedCardHasMetadataAvailable()`.
    pub fn selected_card_has_metadata_available(&self) -> bool {
        self.instruments_with_metadata_available
            .contains(&self.selected_card_instrument_id)
    }

    /// `SetSelectedCardInfo(credit_card)`: updates the selected card fields and
    /// `selected_issuer_or_network_to_metadata_availability` from `credit_card`.
    pub fn set_selected_card_info(&mut self, credit_card: &CreditCard) {
        self.selected_card_instrument_id = credit_card.instrument_id();
        self.selected_benefit_source = credit_card.benefit_source().to_string();
        if let Some(context) = self
            .instrument_ids_to_available_benefit_context
            .get(&self.selected_card_instrument_id)
        {
            self.selected_benefit_type = context.benefit_type;
        }

        let has_metadata = self.selected_card_has_metadata_available();
        let mut availability = BTreeMap::new();
        availability.insert(credit_card.issuer_id().to_string(), has_metadata);
        availability.insert(credit_card.network().to_string(), has_metadata);
        self.selected_issuer_or_network_to_metadata_availability = Some(availability);
    }
}

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms that this thread's card metadata logging has recorded.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Forgets the histograms that this thread has recorded.
pub fn clear_uma_histograms() {
    UMA_HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}

/// `base::UmaHistogramBoolean`.
fn uma_histogram_boolean(name: &str, sample: bool) {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().record(name, i64::from(sample)));
}

/// `base::UmaHistogramEnumeration`.
fn uma_histogram_enumeration(name: &str, sample: i64) {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `base::UmaHistogramMediumTimes`: records the latency in milliseconds.
fn uma_histogram_medium_times(name: &str, latency: TimeDelta) {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().record(name, latency.in_millis()));
}

fn get_metadata_availability_suffix(context: &CardMetadataLoggingContext) -> &'static str {
    if context.card_product_description_shown && context.card_art_image_shown {
        return PRODUCT_NAME_AND_ART_IMAGE_BOTH_SHOWN_SUFFIX;
    }
    if context.card_product_description_shown {
        return PRODUCT_NAME_SHOWN_ONLY_SUFFIX;
    }
    if context.card_art_image_shown {
        return ART_IMAGE_SHOWN_ONLY_SUFFIX;
    }
    PRODUCT_NAME_AND_ART_IMAGE_NOT_SHOWN_SUFFIX
}

fn log_benefit_form_event_to_main_benefit_histogram(event: CardBenefitFormEvent) {
    uma_histogram_enumeration("Autofill.FormEvents.CreditCard.Benefits", event as i64);
}

fn log_benefit_form_event_to_benefit_source_histogram(
    benefit_source: &str,
    event: CardBenefitFormEvent,
) {
    uma_histogram_enumeration(
        &format!("Autofill.FormEvents.CreditCard.Benefits.{benefit_source}"),
        event as i64,
    );
}

fn log_benefit_form_event_to_benefit_source_and_type_histogram(
    benefit_source: &str,
    benefit_type: &str,
    event: CardBenefitFormEvent,
) {
    uma_histogram_enumeration(
        &format!("Autofill.FormEvents.CreditCard.Benefits.{benefit_source}.{benefit_type}"),
        event as i64,
    );
}

/// `GetCardIssuerIdOrNetworkSuffix`: the histogram suffix of an issuer id or a
/// network. Empty if there is none.
pub fn get_card_issuer_id_or_network_suffix(card_issuer_id_or_network: &str) -> &'static str {
    match card_issuer_id_or_network {
        AMEX_CARD_ISSUER_ID => AMERICAN_EXPRESS,
        ANZ_CARD_ISSUER_ID => ANZ,
        BMO_CARD_ISSUER_ID => BMO,
        CAPITAL_ONE_CARD_ISSUER_ID => CAPITAL_ONE,
        CHASE_CARD_ISSUER_ID => CHASE,
        CITI_CARD_ISSUER_ID => CITI,
        DISCOVER_CARD_ISSUER_ID => DISCOVER,
        LLOYDS_CARD_ISSUER_ID => LLOYDS,
        MARQETA_CARD_ISSUER_ID => MARQETA,
        NAB_CARD_ISSUER_ID => NAB,
        NATWEST_CARD_ISSUER_ID => NATWEST,
        MASTER_CARD => MASTERCARD,
        VISA_CARD => VISA,
        _ => "",
    }
}

/// `GetCardBenefitSourceSuffix`: the histogram suffix of a benefit source.
/// Empty if there is none.
pub fn get_card_benefit_source_suffix(card_benefit_source: &str) -> &'static str {
    match card_benefit_source {
        AMEX_CARD_BENEFIT_SOURCE => AMERICAN_EXPRESS,
        BMO_CARD_BENEFIT_SOURCE => BMO,
        CURINOS_CARD_BENEFIT_SOURCE => CURINOS,
        _ => "",
    }
}

/// `GetCardBenefitTypeSuffix`: the histogram suffix of a benefit type.
///
/// # Panics
///
/// Panics for `CreditCardBenefitType::Unknown`, as the C++ `NOTREACHED()` does.
pub fn get_card_benefit_type_suffix(card_benefit_type: CreditCardBenefitType) -> &'static str {
    match card_benefit_type {
        CreditCardBenefitType::FlatRate => "FlatRate",
        CreditCardBenefitType::Category => "Category",
        CreditCardBenefitType::Merchant => "Merchant",
        CreditCardBenefitType::Unknown => panic!("NOTREACHED: unknown card benefit type"),
    }
}

/// `GetMetadataLoggingContext(cards)`: the logging context of `cards`.
pub fn get_metadata_logging_context(cards: &[CreditCard]) -> CardMetadataLoggingContext {
    let logged_networks = [MASTER_CARD, VISA_CARD];
    let mut metadata_logging_context = CardMetadataLoggingContext::default();
    for card in cards {
        // If there is a product description, denote in the context that we have
        // shown at least one product description so we can log it later.
        if !card.product_description().is_empty() {
            metadata_logging_context.card_product_description_shown = true;
        }

        // If there is rich card art we received from the metadata for this card,
        // denote in the context that we have shown an enriched card art.
        if card.has_rich_card_art_image_from_metadata() {
            metadata_logging_context.card_art_image_shown = true;
        }

        let card_has_metadata =
            !card.product_description().is_empty() || card.has_rich_card_art_image_from_metadata();

        if !card.issuer_id().is_empty() {
            let entry = metadata_logging_context
                .issuer_or_network_to_metadata_availability
                .entry(card.issuer_id().to_string())
                .or_insert(false);
            *entry |= card_has_metadata;
        }
        if logged_networks.contains(&card.network()) {
            let entry = metadata_logging_context
                .issuer_or_network_to_metadata_availability
                .entry(card.network().to_string())
                .or_insert(false);
            *entry |= card_has_metadata;
        }

        if card_has_metadata {
            metadata_logging_context
                .instruments_with_metadata_available
                .insert(card.instrument_id());
        }

        if card.record_type() == RecordType::MaskedServerCard {
            metadata_logging_context.masked_server_card_count = metadata_logging_context
                .masked_server_card_count
                .wrapping_add(1);
        }
    }

    metadata_logging_context
}

/// `LogCardWithMetadataFormEventMetric`: logs the suggestion event regarding
/// card metadata. `has_been_logged` tells whether the event has already been
/// logged since the last page load.
pub fn log_card_with_metadata_form_event_metric(
    event: CardMetadataLoggingEvent,
    context: &CardMetadataLoggingContext,
    has_been_logged: HasBeenLogged,
) {
    let has_been_logged = has_been_logged.value();
    let mut selected_with_metadata_logged = false;
    let availability = context
        .selected_issuer_or_network_to_metadata_availability
        .as_ref()
        .unwrap_or(&context.issuer_or_network_to_metadata_availability);
    for (issuer_or_network, &has_metadata) in availability {
        let histogram_issuer_or_network = get_card_issuer_id_or_network_suffix(issuer_or_network);
        if histogram_issuer_or_network.is_empty() {
            continue;
        }
        let prefix = "Autofill.CreditCard.";
        match event {
            CardMetadataLoggingEvent::Shown => {
                uma_histogram_boolean(
                    &format!("{prefix}{histogram_issuer_or_network}.ShownWithMetadata"),
                    has_metadata,
                );
                if !has_been_logged {
                    uma_histogram_boolean(
                        &format!("{prefix}{histogram_issuer_or_network}.ShownWithMetadataOnce"),
                        has_metadata,
                    );
                }
            }
            CardMetadataLoggingEvent::Selected => {
                uma_histogram_boolean(
                    &format!("{prefix}{histogram_issuer_or_network}.SelectedWithMetadata"),
                    has_metadata,
                );
                if !has_been_logged {
                    uma_histogram_boolean(
                        &format!("{prefix}{histogram_issuer_or_network}.SelectedWithMetadataOnce"),
                        has_metadata,
                    );
                    if has_metadata {
                        uma_histogram_boolean(
                            &format!(
                                "{prefix}{histogram_issuer_or_network}.SelectedWithIssuerMetadataPresentOnce"
                            ),
                            true,
                        );
                    }
                    if !selected_with_metadata_logged {
                        // Only log not selected cards once per selected event.
                        selected_with_metadata_logged = true;

                        // Log which issuers and networks with metadata were not selected.
                        for not_selected in &context.not_selected_issuer_ids_and_networks {
                            uma_histogram_boolean(
                                &format!(
                                    "{prefix}{}.SelectedWithIssuerMetadataPresentOnce",
                                    get_card_issuer_id_or_network_suffix(not_selected)
                                ),
                                false,
                            );
                        }
                    }
                }
            }
            CardMetadataLoggingEvent::Filled => {
                uma_histogram_boolean(
                    &format!("{prefix}{histogram_issuer_or_network}.FilledWithMetadata"),
                    has_metadata,
                );
                if !has_been_logged {
                    uma_histogram_boolean(
                        &format!("{prefix}{histogram_issuer_or_network}.FilledWithMetadataOnce"),
                        has_metadata,
                    );
                }
            }
            CardMetadataLoggingEvent::WillSubmit => {
                uma_histogram_boolean(
                    &format!("{prefix}{histogram_issuer_or_network}.WillSubmitWithMetadataOnce"),
                    has_metadata,
                );
            }
            CardMetadataLoggingEvent::Submitted => {
                uma_histogram_boolean(
                    &format!("{prefix}{histogram_issuer_or_network}.SubmittedWithMetadataOnce"),
                    has_metadata,
                );
            }
        }
    }
}

/// `LogCardBenefitFormEventMetrics`: logs the suggestion event for card
/// benefits on a credit card level and benefit or issuer level.
pub fn log_card_benefit_form_event_metrics(
    event: CardMetadataLoggingEvent,
    context: &CardMetadataLoggingContext,
) {
    match event {
        CardMetadataLoggingEvent::Shown => {
            log_benefit_form_event_to_all_benefit_histograms(
                &context.instrument_ids_to_available_benefit_context,
                CardBenefitFormEvent::SuggestionWithBenefitShown,
            );
            if context.masked_server_card_count >= 2 {
                log_benefit_form_event_to_all_benefit_histograms(
                    &context.instrument_ids_to_available_benefit_context,
                    CardBenefitFormEvent::SuggestionWithBenefitShownWithMultipleServerCards,
                );
            }
        }
        CardMetadataLoggingEvent::Selected => {
            if context.selected_card_has_benefit_available() {
                log_benefit_form_event_to_all_benefit_histograms_for_source(
                    &context.selected_benefit_source,
                    context.selected_benefit_type,
                    CardBenefitFormEvent::SuggestionWithBenefitSelected,
                );
                if context.masked_server_card_count >= 2 {
                    log_benefit_form_event_to_all_benefit_histograms_for_source(
                        &context.selected_benefit_source,
                        context.selected_benefit_type,
                        CardBenefitFormEvent::SuggestionWithBenefitSelectedWithMultipleServerCards,
                    );
                }
            } else if context.masked_server_card_count >= 2 {
                log_benefit_form_event_to_main_benefit_histogram(
                    CardBenefitFormEvent::SuggestionWithoutBenefitSelectedWithMultipleServerCards,
                );
            }
        }
        CardMetadataLoggingEvent::Filled => {
            if context.selected_card_has_benefit_available() {
                log_benefit_form_event_to_all_benefit_histograms_for_source(
                    &context.selected_benefit_source,
                    context.selected_benefit_type,
                    CardBenefitFormEvent::SuggestionWithBenefitFilled,
                );
                if context.masked_server_card_count >= 2 {
                    log_benefit_form_event_to_all_benefit_histograms_for_source(
                        &context.selected_benefit_source,
                        context.selected_benefit_type,
                        CardBenefitFormEvent::SuggestionWithBenefitFilledWithMultipleServerCards,
                    );
                }
            } else if context.masked_server_card_count >= 2 {
                log_benefit_form_event_to_main_benefit_histogram(
                    CardBenefitFormEvent::SuggestionWithoutBenefitFilledWithMultipleServerCards,
                );
            }
        }
        CardMetadataLoggingEvent::Submitted => {
            if context.selected_card_has_benefit_available() {
                log_benefit_form_event_to_all_benefit_histograms_for_source(
                    &context.selected_benefit_source,
                    context.selected_benefit_type,
                    CardBenefitFormEvent::SuggestionWithBenefitSubmitted,
                );
                if context.masked_server_card_count >= 2 {
                    log_benefit_form_event_to_all_benefit_histograms_for_source(
                        &context.selected_benefit_source,
                        context.selected_benefit_type,
                        CardBenefitFormEvent::SuggestionWithBenefitSubmittedWithMultipleServerCards,
                    );
                }
            } else if context.masked_server_card_count >= 2 {
                log_benefit_form_event_to_main_benefit_histogram(
                    CardBenefitFormEvent::SuggestionWithoutBenefitSubmittedWithMultipleServerCards,
                );
            }
        }
        CardMetadataLoggingEvent::WillSubmit => {
            // Currently do not log kWillSubmit events for benefits.
        }
    }
}

/// `LogAcceptanceLatency`: logs the latency between the suggestions being shown
/// and a suggestion being selected, broken down by the metadata availability of
/// `suggestion_context`.
pub fn log_acceptance_latency(
    latency: TimeDelta,
    suggestion_context: &CardMetadataLoggingContext,
    selected_card: &CreditCard,
) {
    let histogram_name_prefix = "Autofill.CreditCard.SelectionLatencySinceShown.";
    uma_histogram_medium_times(
        &format!(
            "{histogram_name_prefix}{}",
            get_metadata_availability_suffix(suggestion_context)
        ),
        latency,
    );

    for issuer_or_network in [selected_card.issuer_id(), selected_card.network()] {
        let issuer_or_network_suffix = get_card_issuer_id_or_network_suffix(issuer_or_network);
        if issuer_or_network_suffix.is_empty() {
            continue;
        }
        let card_context = get_metadata_logging_context(std::slice::from_ref(selected_card));
        uma_histogram_medium_times(
            &format!(
                "{histogram_name_prefix}CardWithIssuerId.{}.{issuer_or_network_suffix}",
                get_metadata_availability_suffix(&card_context)
            ),
            latency,
        );
    }
}

/// `LogIsCreditCardBenefitsEnabledAtStartup`.
pub fn log_is_credit_card_benefits_enabled_at_startup(enabled: bool) {
    uma_histogram_boolean(
        "Autofill.PaymentMethods.CardBenefitsIsEnabled.Startup",
        enabled,
    );
}

/// `LogBenefitFormEventToAllBenefitHistograms(instrument_ids_to_available_benefit_context,
/// event)`: logs `event` to the general benefit histogram, and to the
/// benefit-source and benefit-type subhistograms of every benefit that was
/// shown.
pub fn log_benefit_form_event_to_all_benefit_histograms(
    instrument_ids_to_available_benefit_context: &BTreeMap<i64, CardBenefitLoggingContext>,
    event: CardBenefitFormEvent,
) {
    // The benefit sources that were shown with benefits available and logged
    // for `event`.
    let mut benefit_sources_logged: HashSet<&'static str> = HashSet::new();
    // The benefit source and type combinations logged for `event`.
    let mut benefit_source_and_types_logged: HashSet<String> = HashSet::new();
    for benefit_logging_context in instrument_ids_to_available_benefit_context.values() {
        let benefit_source_suffix =
            get_card_benefit_source_suffix(&benefit_logging_context.benefit_source);
        if benefit_source_suffix.is_empty() {
            continue;
        }
        let benefit_type_suffix =
            get_card_benefit_type_suffix(benefit_logging_context.benefit_type);
        if benefit_sources_logged.insert(benefit_source_suffix) {
            log_benefit_form_event_to_benefit_source_histogram(benefit_source_suffix, event);
        }
        let source_and_type = format!("{benefit_source_suffix}.{benefit_type_suffix}");
        if benefit_source_and_types_logged.insert(source_and_type) {
            log_benefit_form_event_to_benefit_source_and_type_histogram(
                benefit_source_suffix,
                benefit_type_suffix,
                event,
            );
        }
    }

    // Only log to the main benefit histogram if a valid benefit source and type
    // was logged to the benefit subhistograms.
    if !benefit_sources_logged.is_empty() && !benefit_source_and_types_logged.is_empty() {
        log_benefit_form_event_to_main_benefit_histogram(event);
    }
}

/// `LogBenefitFormEventToAllBenefitHistograms(benefit_source, benefit_type,
/// event)`: logs `event` to the general benefit histogram, and to the
/// `benefit_source`'s and `benefit_type`'s subhistograms.
///
/// # Panics
///
/// Panics if `benefit_source` is valid and `benefit_type` is
/// `CreditCardBenefitType::Unknown`, as [`get_card_benefit_type_suffix`] does.
pub fn log_benefit_form_event_to_all_benefit_histograms_for_source(
    benefit_source: &str,
    benefit_type: CreditCardBenefitType,
    event: CardBenefitFormEvent,
) {
    let benefit_source_suffix = get_card_benefit_source_suffix(benefit_source);
    if benefit_source_suffix.is_empty() {
        return;
    }
    let benefit_type_suffix = get_card_benefit_type_suffix(benefit_type);
    log_benefit_form_event_to_main_benefit_histogram(event);
    log_benefit_form_event_to_benefit_source_histogram(benefit_source_suffix, event);
    log_benefit_form_event_to_benefit_source_and_type_histogram(
        benefit_source_suffix,
        benefit_type_suffix,
        event,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // The suffix helpers are the ones the C++ tests call through
    // `GetCardIssuerIdOrNetworkSuffix`, `GetCardBenefitSourceSuffix` and the
    // histogram name helper. The C++ tests of the logging themselves drive the
    // AutofillManager, see the crate documentation.

    #[test]
    fn issuer_id_or_network_suffix() {
        assert_eq!(
            get_card_issuer_id_or_network_suffix(AMEX_CARD_ISSUER_ID),
            "Amex"
        );
        assert_eq!(
            get_card_issuer_id_or_network_suffix(CAPITAL_ONE_CARD_ISSUER_ID),
            "CapitalOne"
        );
        assert_eq!(
            get_card_issuer_id_or_network_suffix(MASTER_CARD),
            "Mastercard"
        );
        assert_eq!(get_card_issuer_id_or_network_suffix(VISA_CARD), "Visa");
        // An unregistered issuer has no suffix, so the histogram name uses the
        // issuer id itself.
        assert_eq!(get_card_issuer_id_or_network_suffix("Dummy"), "");
    }

    #[test]
    fn benefit_source_suffix() {
        assert_eq!(
            get_card_benefit_source_suffix(AMEX_CARD_BENEFIT_SOURCE),
            "Amex"
        );
        assert_eq!(get_card_benefit_source_suffix("UnknownSource"), "");
    }

    #[test]
    fn benefit_type_suffix() {
        assert_eq!(
            get_card_benefit_type_suffix(CreditCardBenefitType::FlatRate),
            "FlatRate"
        );
        assert_eq!(
            get_card_benefit_type_suffix(CreditCardBenefitType::Category),
            "Category"
        );
        assert_eq!(
            get_card_benefit_type_suffix(CreditCardBenefitType::Merchant),
            "Merchant"
        );
    }

    #[test]
    fn has_been_logged() {
        assert!(HasBeenLogged::new(true).value());
        assert!(!HasBeenLogged::new(false).value());
    }
}
