// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/project_resume/project_card_sanitizer.h`
//! and `.cc`.
//!
//! The protocol buffers of `components/personal_context/proto/features` are
//! not generated into `chromium-proto`. The structs of this module mirror the
//! messages `ProjectResumeResponse`, `ProjectCard` and `SourceReference` of
//! `project_resume.proto`, and `Date` of `common_data.proto`, with the same
//! field names and enum values. They hold the fields that the sanitizer reads
//! or writes, the fields that the tests set, and `target_url` of the pending
//! actions and resources. The other scalar fields of the reference messages
//! (ids, titles and timestamps) are not held: see the crate documentation. The proto `oneof` of
//! `SourceReference` is a Rust enum. Enums are open in proto3, so the enum
//! types below hold the number, and `is_valid` says whether the number is one
//! of the values of the `.proto` file.
//!
//! Logging (`DVLOG`) is not ported: it does not change the result.

use std::collections::BTreeSet;

use chromium_base::strings::trim_ascii_whitespace;
use url_4::url_constants::MAX_URL_CHARS;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `personal_context::proto::Date`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Date {
    /// `year`.
    pub year: i32,
    /// `month`.
    pub month: i32,
    /// `day`.
    pub day: i32,
}

/// `personal_context::proto::GmailReference`, for the fields the sanitizer uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GmailReference {
    /// `subject`.
    pub subject: String,
    /// `message_url`, the deprecated URL. The sanitizer clears it.
    pub message_url: String,
    /// `message_urls`.
    pub message_urls: MessageUrls,
}

/// `personal_context::proto::MessageUrls`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageUrls {
    /// `desktop_web_url`.
    pub desktop_web_url: String,
    /// `mobile_web_url`.
    pub mobile_web_url: String,
}

/// `personal_context::proto::DriveFile`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveFile {
    /// `name`.
    pub name: String,
    /// `url`.
    pub url: String,
}

/// `personal_context::proto::ChromeHistoryEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeHistoryEntry {
    /// `url`.
    pub url: String,
    /// `title`.
    pub title: String,
}

/// `personal_context::proto::PhotosReference`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhotosReference {
    /// `photos_url`.
    pub photos_url: String,
}

/// `personal_context::proto::CalendarEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarEvent {
    /// `event_url`.
    pub event_url: String,
}

/// `personal_context::proto::SearchQuery`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// `query`.
    pub query: String,
}

/// `personal_context::proto::SourceReference`: the `oneof source_reference`.
/// `NotSet` is `SOURCE_REFERENCE_NOT_SET`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SourceReference {
    /// No reference is set.
    #[default]
    NotSet,
    /// `gmail`.
    Gmail(GmailReference),
    /// `photos`.
    Photos(PhotosReference),
    /// `drive`.
    Drive(DriveFile),
    /// `chrome_history_entry`.
    ChromeHistoryEntry(ChromeHistoryEntry),
    /// `search_query`.
    SearchQuery(SearchQuery),
    /// `calendar_event`.
    CalendarEvent(CalendarEvent),
}

/// `ProjectCard::Kind`, an open enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kind(pub i32);

impl Kind {
    /// `KIND_UNSPECIFIED`.
    pub const KIND_UNSPECIFIED: Kind = Kind(0);
    /// `KIND_PROJECT`.
    pub const KIND_PROJECT: Kind = Kind(1);
    /// `KIND_AREA`.
    pub const KIND_AREA: Kind = Kind(2);

    /// `ProjectCard::Kind_IsValid`.
    pub fn is_valid(self) -> bool {
        (0..=2).contains(&self.0)
    }
}

/// `ProjectCard::Status`, an open enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status(pub i32);

impl Status {
    /// `STATUS_UNSPECIFIED`.
    pub const STATUS_UNSPECIFIED: Status = Status(0);
    /// `STATUS_ACTIVE`.
    pub const STATUS_ACTIVE: Status = Status(1);
    /// `STATUS_WAITING`.
    pub const STATUS_WAITING: Status = Status(2);
    /// `STATUS_WINDING_DOWN`.
    pub const STATUS_WINDING_DOWN: Status = Status(3);

    /// `ProjectCard::Status_IsValid`.
    pub fn is_valid(self) -> bool {
        (0..=3).contains(&self.0)
    }
}

/// `ProjectCard::PendingAction::Type`, an open enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingActionType(pub i32);

impl PendingActionType {
    /// `TYPE_UNSPECIFIED`.
    pub const TYPE_UNSPECIFIED: PendingActionType = PendingActionType(0);
    /// `TYPE_REPLY`.
    pub const TYPE_REPLY: PendingActionType = PendingActionType(1);
    /// `TYPE_REVIEW`.
    pub const TYPE_REVIEW: PendingActionType = PendingActionType(2);
    /// `TYPE_COMMENT`.
    pub const TYPE_COMMENT: PendingActionType = PendingActionType(3);
    /// `TYPE_DECISION`.
    pub const TYPE_DECISION: PendingActionType = PendingActionType(4);
    /// `TYPE_OTHER`.
    pub const TYPE_OTHER: PendingActionType = PendingActionType(5);

    /// `ProjectCard::PendingAction::Type_IsValid`.
    pub fn is_valid(self) -> bool {
        (0..=5).contains(&self.0)
    }
}

/// `ProjectCard::PendingAction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingAction {
    /// `text`.
    pub text: String,
    /// `type`.
    pub action_type: PendingActionType,
    /// `source_references`.
    pub source_references: Vec<SourceReference>,
    /// `target_url`. The sanitizer does not change it.
    pub target_url: String,
}

/// `ProjectCard::Highlight`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Highlight {
    /// `text`.
    pub text: String,
    /// `source_references`.
    pub source_references: Vec<SourceReference>,
}

/// `ProjectCard::Resource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resource {
    /// `reason`.
    pub reason: String,
    /// `source_reference`.
    pub source_reference: SourceReference,
    /// `target_url`. The sanitizer does not change it.
    pub target_url: String,
}

/// `personal_context::proto::ProjectCard`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectCard {
    /// `card_id`.
    pub card_id: String,
    /// `title`.
    pub title: String,
    /// `summary`.
    pub summary: String,
    /// `kind`.
    pub kind: Kind,
    /// `status`.
    pub status: Status,
    /// `score`.
    pub score: f32,
    /// `user_focus`.
    pub user_focus: String,
    /// `pending_actions`.
    pub pending_actions: Vec<PendingAction>,
    /// `highlights`.
    pub highlights: Vec<Highlight>,
    /// `resources`.
    pub resources: Vec<Resource>,
    /// `source_references`.
    pub source_references: Vec<SourceReference>,
    /// `last_activity_date`. `None` when the field is not set.
    pub last_activity_date: Option<Date>,
}

/// `personal_context::proto::ProjectResumeResponse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectResumeResponse {
    /// `cards`.
    pub cards: Vec<ProjectCard>,
}

/// Returns whether `url` can be opened from a Project Resume card.
fn is_openable_url(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is_http_or_https() && url.spec().len() <= MAX_URL_CHARS
}

/// `base::TrimWhitespaceASCII(text, base::TRIM_ALL)` as a new string.
fn trimmed_copy(text: &str) -> String {
    trim_ascii_whitespace(text).to_string()
}

/// The spec of `url` as text. A canonical spec is ASCII, so nothing is lost.
fn spec_text(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// Prepares `reference` for display, leaving in it only the URL that was
/// checked. Returns the URL that `reference` opens, or an empty `GURL` if
/// `reference` must be dropped: its type is not shown, or it has no HTTP(S)
/// URL.
fn sanitize_reference(reference: &mut SourceReference) -> GURL {
    let mut url = GURL::default();
    match reference {
        SourceReference::Gmail(gmail) => {
            gmail.subject = trimmed_copy(&gmail.subject);
            // Keep only the checked desktop web URL so that no unchecked URL
            // stays in the card. The server populates
            // `message_urls.desktop_web_url`, not the deprecated `message_url`.
            url = gurl(&gmail.message_urls.desktop_web_url);
            gmail.message_url.clear();
            gmail.message_urls = MessageUrls::default();
            if is_openable_url(&url) {
                gmail.message_urls.desktop_web_url = spec_text(&url);
            }
        }
        SourceReference::Drive(drive) => {
            drive.name = trimmed_copy(&drive.name);
            url = gurl(&drive.url);
            if is_openable_url(&url) {
                drive.url = spec_text(&url);
            }
        }
        SourceReference::ChromeHistoryEntry(history) => {
            history.title = trimmed_copy(&history.title);
            url = gurl(&history.url);
            if is_openable_url(&url) {
                history.url = spec_text(&url);
            }
        }
        // Project Resume shows only the reference types above. Calendar events
        // will join them once the WebUI has a type for them.
        SourceReference::CalendarEvent(_)
        | SourceReference::Photos(_)
        | SourceReference::SearchQuery(_)
        | SourceReference::NotSet => {}
    }
    if is_openable_url(&url) {
        url
    } else {
        GURL::default()
    }
}

/// Keeps only the references in `references` that can be shown.
fn sanitize_references(references: &mut Vec<SourceReference>) {
    references.retain_mut(|reference| sanitize_reference(reference).is_valid());
}

/// The items that have text, with the text trimmed, and the references that
/// can be shown.
trait TextItem {
    fn text_mut(&mut self) -> &mut String;
    fn source_references_mut(&mut self) -> &mut Vec<SourceReference>;
}

impl TextItem for PendingAction {
    fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }
    fn source_references_mut(&mut self) -> &mut Vec<SourceReference> {
        &mut self.source_references
    }
}

impl TextItem for Highlight {
    fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }
    fn source_references_mut(&mut self) -> &mut Vec<SourceReference> {
        &mut self.source_references
    }
}

/// Trims the text of each item in `items` and keeps only the items that still
/// have text, with the references that can be shown.
fn sanitize_text_items<T: TextItem>(items: &mut Vec<T>) {
    items.retain_mut(|item| {
        let text = trimmed_copy(item.text_mut());
        *item.text_mut() = text;
        if item.text_mut().is_empty() {
            return false;
        }
        sanitize_references(item.source_references_mut());
        true
    });
}

/// Returns whether `date` is a calendar date, as `base::Time::FromUTCExploded`
/// accepts it for the fields that are set.
fn is_valid_date(date: &Date) -> bool {
    if date.year < 1 || date.year > 9999 {
        return false;
    }
    if !(1..=12).contains(&date.month) {
        return false;
    }
    let is_leap = (date.year % 4 == 0 && date.year % 100 != 0) || date.year % 400 == 0;
    let days_in_month = match date.month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=days_in_month).contains(&date.day)
}

/// Prepares `card` for caching and display. Returns false if `card` must be
/// dropped because it has no title.
fn sanitize_card(card: &mut ProjectCard) -> bool {
    card.title = trimmed_copy(&card.title);
    if card.title.is_empty() {
        return false;
    }
    card.card_id = trimmed_copy(&card.card_id);
    card.summary = trimmed_copy(&card.summary);
    card.user_focus = trimmed_copy(&card.user_focus);

    // Enum values added by a newer server are treated as unspecified.
    if !card.kind.is_valid() {
        card.kind = Kind::KIND_UNSPECIFIED;
    }
    if !card.status.is_valid() {
        card.status = Status::STATUS_UNSPECIFIED;
    }
    card.score = if card.score.is_finite() {
        card.score.clamp(0.0, 1.0)
    } else {
        0.0
    };

    sanitize_text_items(&mut card.pending_actions);
    for action in &mut card.pending_actions {
        if !action.action_type.is_valid() {
            action.action_type = PendingActionType::TYPE_UNSPECIFIED;
        }
    }

    sanitize_text_items(&mut card.highlights);

    // A resource is a link, so it is dropped without one. Keep one per URL.
    let mut seen_resource_urls: BTreeSet<Vec<u8>> = BTreeSet::new();
    card.resources.retain_mut(|resource| {
        let url = sanitize_reference(&mut resource.source_reference);
        if !url.is_valid() || !seen_resource_urls.insert(url.spec().to_vec()) {
            return false;
        }
        resource.reason = trimmed_copy(&resource.reason);
        true
    });

    sanitize_references(&mut card.source_references);

    if let Some(date) = card.last_activity_date {
        if !is_valid_date(&date) {
            card.last_activity_date = None;
        }
    }
    true
}

/// Returns the Project Resume cards of `response`, prepared for caching and
/// display:
/// - Text is trimmed of surrounding ASCII whitespace.
/// - Cards without a title, and pending actions and highlights without text,
///   are dropped.
/// - A source reference is kept only if it is a Gmail message, Drive file or
///   Chrome history entry with an HTTP(S) URL. A resource is dropped without
///   its reference, and only the first resource for each URL is kept.
/// - Enum values that this client does not know become unspecified, scores are
///   clamped to [0, 1], and dates that are not calendar dates are cleared.
/// - Each card gets an ID that no other returned card has.
pub fn sanitize_project_cards(response: ProjectResumeResponse) -> Vec<ProjectCard> {
    let mut cards = Vec::with_capacity(response.cards.len());
    let mut seen_card_ids: BTreeSet<String> = BTreeSet::new();
    let mut next_generated_card_number: u64 = 1;
    for mut card in response.cards {
        if !sanitize_card(&mut card) {
            continue;
        }
        // Cards are told apart by ID, so replace a missing or repeated one.
        while card.card_id.is_empty() || !seen_card_ids.insert(card.card_id.clone()) {
            card.card_id = format!("card_{next_generated_card_number}");
            next_generated_card_number += 1;
        }
        cards.push(card);
    }
    cards
}
