// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `project_card_sanitizer.rs`: the TESTs of
//! `project_card_sanitizer_unittest.cc`.

use url_4::url_constants::MAX_URL_CHARS;

use crate::project_card_sanitizer::{
    sanitize_project_cards, CalendarEvent, ChromeHistoryEntry, Date, DriveFile, GmailReference,
    Highlight, Kind, MessageUrls, PendingAction, PendingActionType, PhotosReference, ProjectCard,
    ProjectResumeResponse, Resource, SearchQuery, SourceReference, Status,
};

/// Returns the sanitized form of a response whose only card is `card`.
fn sanitize_card(card: &ProjectCard) -> Vec<ProjectCard> {
    sanitize_project_cards(ProjectResumeResponse {
        cards: vec![card.clone()],
    })
}

#[test]
fn trims_text_and_keeps_valid_values() {
    let mut card = ProjectCard {
        card_id: "launch".to_string(),
        title: "  Project Resume Launch \n".to_string(),
        summary: " Proto change in review. ".to_string(),
        user_focus: " You own the client. ".to_string(),
        kind: Kind::KIND_PROJECT,
        status: Status::STATUS_ACTIVE,
        score: 0.5,
        last_activity_date: Some(Date {
            year: 2026,
            month: 11,
            day: 19,
        }),
        ..ProjectCard::default()
    };
    card.pending_actions.push(PendingAction {
        text: " Reply to the proto review ".to_string(),
        action_type: PendingActionType::TYPE_REPLY,
        source_references: Vec::new(),
        target_url: String::new(),
    });
    card.highlights.push(Highlight {
        text: " Design review scheduled ".to_string(),
        source_references: Vec::new(),
    });

    let cards = sanitize_card(&card);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].card_id, "launch");
    assert_eq!(cards[0].title, "Project Resume Launch");
    assert_eq!(cards[0].summary, "Proto change in review.");
    assert_eq!(cards[0].user_focus, "You own the client.");
    assert_eq!(cards[0].kind, Kind::KIND_PROJECT);
    assert_eq!(cards[0].status, Status::STATUS_ACTIVE);
    assert_eq!(cards[0].score, 0.5);
    assert_eq!(cards[0].last_activity_date.map(|date| date.day), Some(19));
    assert_eq!(cards[0].pending_actions.len(), 1);
    assert_eq!(
        cards[0].pending_actions[0].text,
        "Reply to the proto review"
    );
    assert_eq!(
        cards[0].pending_actions[0].action_type,
        PendingActionType::TYPE_REPLY
    );
    assert_eq!(cards[0].highlights.len(), 1);
    assert_eq!(cards[0].highlights[0].text, "Design review scheduled");
}

#[test]
fn drops_cards_and_items_without_text() {
    let mut response = ProjectResumeResponse::default();
    response.cards.push(ProjectCard {
        title: "   ".to_string(),
        ..ProjectCard::default()
    });
    response.cards.push(ProjectCard {
        title: "Kept".to_string(),
        pending_actions: vec![PendingAction {
            text: "  ".to_string(),
            ..PendingAction::default()
        }],
        highlights: vec![Highlight {
            text: "\n".to_string(),
            ..Highlight::default()
        }],
        ..ProjectCard::default()
    });

    let cards = sanitize_project_cards(response);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].title, "Kept");
    assert!(cards[0].pending_actions.is_empty());
    assert!(cards[0].highlights.is_empty());
}

#[test]
fn keeps_only_references_that_can_be_opened() {
    let mut card = ProjectCard {
        title: "References".to_string(),
        ..ProjectCard::default()
    };
    // Stored in the form in which it was checked.
    card.source_references
        .push(SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
            title: " Spec ".to_string(),
            url: " HTTPS://Example.com/spec ".to_string(),
        }));
    // Also stored in the form in which it was checked.
    card.source_references
        .push(SourceReference::Drive(DriveFile {
            name: " PRD ".to_string(),
            url: " HTTP://Docs.Example.com/prd ".to_string(),
        }));
    // Dropped: not an HTTP(S) URL.
    card.source_references
        .push(SourceReference::Drive(DriveFile {
            url: "javascript:alert(1)".to_string(),
            ..DriveFile::default()
        }));
    // Dropped: an HTTP(S) scheme, but not a valid URL.
    card.source_references
        .push(SourceReference::Drive(DriveFile {
            url: "https://".to_string(),
            ..DriveFile::default()
        }));
    // Dropped: a reference type that is shown, without a URL.
    card.source_references
        .push(SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
            title: "No URL".to_string(),
            ..ChromeHistoryEntry::default()
        }));
    // Dropped: longer than a URL is allowed to be.
    card.source_references
        .push(SourceReference::Drive(DriveFile {
            url: format!("https://docs.google.com/{}", "a".repeat(MAX_URL_CHARS)),
            ..DriveFile::default()
        }));
    // Dropped: reference types that Project Resume does not show.
    card.source_references
        .push(SourceReference::CalendarEvent(CalendarEvent {
            event_url: "https://calendar.google.com/calendar/event?eid=abc".to_string(),
        }));
    card.source_references
        .push(SourceReference::Photos(PhotosReference {
            photos_url: "https://photos.google.com/photo/1".to_string(),
        }));
    card.source_references
        .push(SourceReference::SearchQuery(SearchQuery {
            query: "query".to_string(),
        }));
    // Dropped: no reference set.
    card.source_references.push(SourceReference::NotSet);

    // References of pending actions and highlights are filtered the same way,
    // and the item is kept even when all its references are dropped.
    card.pending_actions.push(PendingAction {
        text: "Reply".to_string(),
        action_type: PendingActionType::default(),
        source_references: vec![
            SourceReference::Drive(DriveFile {
                url: "https://docs.google.com/document/d/1".to_string(),
                ..DriveFile::default()
            }),
            SourceReference::Drive(DriveFile {
                url: "ftp://example/1".to_string(),
                ..DriveFile::default()
            }),
        ],
        target_url: String::new(),
    });
    card.highlights.push(Highlight {
        text: "Review scheduled".to_string(),
        source_references: vec![SourceReference::CalendarEvent(CalendarEvent {
            event_url: "https://calendar.google.com/calendar/event?eid=def".to_string(),
        })],
    });

    let cards = sanitize_card(&card);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].source_references.len(), 2);
    assert_eq!(
        cards[0].source_references[0],
        SourceReference::ChromeHistoryEntry(ChromeHistoryEntry {
            title: "Spec".to_string(),
            url: "https://example.com/spec".to_string(),
        })
    );
    assert_eq!(
        cards[0].source_references[1],
        SourceReference::Drive(DriveFile {
            name: "PRD".to_string(),
            url: "http://docs.example.com/prd".to_string(),
        })
    );
    assert_eq!(cards[0].pending_actions.len(), 1);
    assert_eq!(cards[0].pending_actions[0].source_references.len(), 1);
    assert_eq!(
        cards[0].pending_actions[0].source_references[0],
        SourceReference::Drive(DriveFile {
            name: String::new(),
            url: "https://docs.google.com/document/d/1".to_string(),
        })
    );
    assert_eq!(cards[0].highlights.len(), 1);
    assert!(cards[0].highlights[0].source_references.is_empty());
}

#[test]
fn keeps_only_gmail_desktop_web_url() {
    let mut card = ProjectCard {
        title: "Gmail".to_string(),
        ..ProjectCard::default()
    };
    // Keeps only the checked desktop web URL and drops mobile/deprecated URLs.
    card.source_references
        .push(SourceReference::Gmail(GmailReference {
            subject: " Re: Project Resume protos ".to_string(),
            message_url: "https://mail.google.com/legacy".to_string(),
            message_urls: MessageUrls {
                desktop_web_url: " HTTPS://Mail.Google.com/desktop ".to_string(),
                mobile_web_url: "https://mail.google.com/mobile".to_string(),
            },
        }));
    // Dropped: desktop URL cannot be opened (deprecated `message_url` is not
    // used as a fallback).
    card.source_references
        .push(SourceReference::Gmail(GmailReference {
            message_url: "https://mail.google.com/legacy-only".to_string(),
            message_urls: MessageUrls {
                desktop_web_url: "javascript:void(0)".to_string(),
                mobile_web_url: String::new(),
            },
            subject: String::new(),
        }));

    let cards = sanitize_card(&card);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].source_references.len(), 1);
    let SourceReference::Gmail(desktop) = &cards[0].source_references[0] else {
        panic!("the kept reference is not a Gmail message");
    };
    assert_eq!(desktop.subject, "Re: Project Resume protos");
    assert_eq!(
        desktop.message_urls.desktop_web_url,
        "https://mail.google.com/desktop"
    );
    assert!(desktop.message_urls.mobile_web_url.is_empty());
    assert!(desktop.message_url.is_empty());
}

#[test]
fn keeps_one_resource_per_url() {
    let mut card = ProjectCard {
        title: "Resources".to_string(),
        ..ProjectCard::default()
    };
    card.resources.push(Resource {
        reason: " latest PRD ".to_string(),
        source_reference: SourceReference::Drive(DriveFile {
            url: "https://docs.google.com/document/d/prd".to_string(),
            ..DriveFile::default()
        }),
        target_url: String::new(),
    });
    // Dropped: same URL as the resource above.
    card.resources.push(Resource {
        reason: "again".to_string(),
        source_reference: SourceReference::Drive(DriveFile {
            url: "https://docs.google.com/document/d/prd".to_string(),
            ..DriveFile::default()
        }),
        target_url: String::new(),
    });
    // Dropped: no reference to open.
    card.resources.push(Resource {
        reason: "no link".to_string(),
        source_reference: SourceReference::NotSet,
        target_url: String::new(),
    });
    // Dropped: its reference cannot be opened.
    card.resources.push(Resource {
        reason: String::new(),
        source_reference: SourceReference::Drive(DriveFile {
            url: "javascript:alert(1)".to_string(),
            ..DriveFile::default()
        }),
        target_url: String::new(),
    });

    let cards = sanitize_card(&card);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].resources.len(), 1);
    assert_eq!(cards[0].resources[0].reason, "latest PRD");
    assert_eq!(
        cards[0].resources[0].source_reference,
        SourceReference::Drive(DriveFile {
            name: String::new(),
            url: "https://docs.google.com/document/d/prd".to_string(),
        })
    );
}

#[test]
fn resets_values_out_of_range() {
    let mut card = ProjectCard {
        title: "Out of range".to_string(),
        kind: Kind(99),
        status: Status(99),
        score: 7.5,
        ..ProjectCard::default()
    };
    card.pending_actions.push(PendingAction {
        text: "Reply".to_string(),
        action_type: PendingActionType(99),
        source_references: Vec::new(),
        target_url: String::new(),
    });

    let cards = sanitize_card(&card);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].kind, Kind::KIND_UNSPECIFIED);
    assert_eq!(cards[0].status, Status::STATUS_UNSPECIFIED);
    assert_eq!(cards[0].score, 1.0);
    assert_eq!(cards[0].pending_actions.len(), 1);
    assert_eq!(
        cards[0].pending_actions[0].action_type,
        PendingActionType::TYPE_UNSPECIFIED
    );

    card.score = -1.0;
    assert_eq!(sanitize_card(&card)[0].score, 0.0);
    card.score = f32::NAN;
    assert_eq!(sanitize_card(&card)[0].score, 0.0);
}

#[test]
fn clears_dates_that_are_not_calendar_dates() {
    let mut card = ProjectCard {
        title: "Dates".to_string(),
        last_activity_date: Some(Date {
            year: 2024,
            month: 2,
            day: 29,
        }),
        ..ProjectCard::default()
    };
    assert!(sanitize_card(&card)[0].last_activity_date.is_some());

    card.last_activity_date = Some(Date {
        year: 2026,
        month: 2,
        day: 29,
    });
    assert!(sanitize_card(&card)[0].last_activity_date.is_none());

    card.last_activity_date = Some(Date {
        year: 2026,
        month: 13,
        day: 1,
    });
    assert!(sanitize_card(&card)[0].last_activity_date.is_none());

    card.last_activity_date = Some(Date {
        year: 0,
        month: 1,
        day: 1,
    });
    assert!(sanitize_card(&card)[0].last_activity_date.is_none());
}

#[test]
fn gives_each_card_its_own_id() {
    let mut response = ProjectResumeResponse::default();
    response.cards.push(ProjectCard {
        card_id: "launch".to_string(),
        title: "First".to_string(),
        ..ProjectCard::default()
    });
    // Has no ID once it is trimmed.
    response.cards.push(ProjectCard {
        card_id: "  ".to_string(),
        title: "Blank ID".to_string(),
        ..ProjectCard::default()
    });
    // Repeats the first ID once it is trimmed.
    response.cards.push(ProjectCard {
        card_id: " launch ".to_string(),
        title: "Repeated ID".to_string(),
        ..ProjectCard::default()
    });
    // A server ID that a generated one must not repeat.
    response.cards.push(ProjectCard {
        card_id: "card_3".to_string(),
        title: "Looks generated".to_string(),
        ..ProjectCard::default()
    });
    response.cards.push(ProjectCard {
        title: "Also no ID".to_string(),
        ..ProjectCard::default()
    });

    let cards = sanitize_project_cards(response);

    assert_eq!(cards.len(), 5);
    assert_eq!(cards[0].card_id, "launch");
    assert_eq!(cards[1].card_id, "card_1");
    assert_eq!(cards[2].card_id, "card_2");
    assert_eq!(cards[3].card_id, "card_3");
    assert_eq!(cards[4].card_id, "card_4");
}
