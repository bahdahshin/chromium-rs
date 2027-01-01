// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `distilled_content_store_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_payments_s3::article_entry::ArticleEntry;
use url_parse_s1::gurl;

use super::{
    DistilledArticle, DistilledContentStore, InMemoryContentStore, DEFAULT_MAX_NUM_CACHED_ENTRIES,
};

/// The article of the tests: `DistilledArticleProto` with its title and pages.
#[derive(Clone, Debug, Default, PartialEq)]
struct FakeArticle {
    title: String,
    pages: Vec<FakePage>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct FakePage {
    url: Option<String>,
    html: String,
}

impl DistilledArticle for FakeArticle {
    fn page_urls(&self) -> Vec<Option<&str>> {
        self.pages.iter().map(|page| page.url.as_deref()).collect()
    }
}

/// `CreateEntry`: an entry with the given pages. Empty URLs are left out.
fn create_entry(entry_id: &str, page_urls: &[&str]) -> ArticleEntry {
    let pages = page_urls
        .iter()
        .map(|url| gurl(url))
        .filter(|url| !url.is_empty())
        .collect();
    ArticleEntry {
        entry_id: entry_id.to_string(),
        title: String::new(),
        pages,
    }
}

/// `CreateDistilledArticleForEntry`: one page per URL of the entry.
fn create_distilled_article_for_entry(entry: &ArticleEntry) -> FakeArticle {
    let pages = entry
        .pages
        .iter()
        .map(|url| {
            let spec = String::from_utf8_lossy(url.spec()).into_owned();
            FakePage {
                html: format!("<div>{spec}</div>"),
                url: Some(spec),
            }
        })
        .collect();
    FakeArticle {
        title: String::new(),
        pages,
    }
}

/// The store of a test, with its task queue, which runs the callbacks.
struct Fixture {
    queue: TaskQueue,
    store: InMemoryContentStore<FakeArticle>,
}

impl Fixture {
    fn new(max_num_entries: usize) -> Self {
        let queue = TaskQueue::default();
        let store = InMemoryContentStore::new(max_num_entries, queue.clone());
        Self { queue, store }
    }

    /// `SaveContent` with a callback, and then the run of the queue. Returns
    /// the success that the callback got.
    fn save(&mut self, entry: &ArticleEntry, proto: &FakeArticle) -> bool {
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        self.store.save_content(
            entry,
            proto,
            Some(Box::new(move |success| sink.set(Some(success)))),
        );
        self.queue.run_until_idle();
        result.get().expect("save callback ran")
    }

    /// `LoadContent` with a callback, and then the run of the queue. Returns
    /// the success and the article that the callback got.
    fn load(&mut self, entry: &ArticleEntry) -> (bool, FakeArticle) {
        let result: Rc<RefCell<Option<(bool, FakeArticle)>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        self.store.load_content(
            entry,
            Some(Box::new(move |success, article| {
                *sink.borrow_mut() = Some((success, *article));
            })),
        );
        self.queue.run_until_idle();
        result.take().expect("load callback ran")
    }
}

#[test]
fn save_and_load_single_article() {
    let mut fixture = Fixture::new(DEFAULT_MAX_NUM_CACHED_ENTRIES);
    let entry = create_entry("test-id", &["https://url1", "https://url2", "https://url3"]);
    let stored_proto = create_distilled_article_for_entry(&entry);

    assert!(fixture.save(&entry, &stored_proto));

    let (load_success, loaded_proto) = fixture.load(&entry);
    assert!(load_success);
    assert_eq!(stored_proto, loaded_proto);
}

#[test]
fn load_non_existent_article() {
    let mut fixture = Fixture::new(DEFAULT_MAX_NUM_CACHED_ENTRIES);
    let entry = create_entry(
        "bogus-id",
        &["https://url1", "https://url2", "https://url3"],
    );

    let (load_success, loaded_proto) = fixture.load(&entry);
    assert!(!load_success);
    assert_eq!(loaded_proto, FakeArticle::default());
}

#[test]
fn save_and_load_multiple_articles() {
    let mut fixture = Fixture::new(DEFAULT_MAX_NUM_CACHED_ENTRIES);

    // Store the first article.
    let first_entry = create_entry("first", &["https://url1", "https://url2", "https://url3"]);
    let first_stored_proto = create_distilled_article_for_entry(&first_entry);
    assert!(fixture.save(&first_entry, &first_stored_proto));

    // Store the second article.
    let second_entry = create_entry("second", &["https://url4", "https://url5", "https://url6"]);
    let second_stored_proto = create_distilled_article_for_entry(&second_entry);
    assert!(fixture.save(&second_entry, &second_stored_proto));

    // Load the second article.
    let (load_success, loaded_proto) = fixture.load(&second_entry);
    assert!(load_success);
    assert_eq!(second_stored_proto, loaded_proto);

    // Load the first article.
    let (load_success, loaded_proto) = fixture.load(&first_entry);
    assert!(load_success);
    assert_eq!(first_stored_proto, loaded_proto);
}

#[test]
fn save_and_load_more_than_max_articles() {
    // A store with only three articles as the limit.
    const MAX_NUM_ARTICLES: usize = 3;
    let mut fixture = Fixture::new(MAX_NUM_ARTICLES);

    // Store the first article.
    let first_entry = create_entry("first", &["https://url1", "https://url2", "https://url3"]);
    let first_stored_proto = create_distilled_article_for_entry(&first_entry);
    assert!(fixture.save(&first_entry, &first_stored_proto));

    // Store the second article.
    let second_entry = create_entry("second", &["https://url4", "https://url5", "https://url6"]);
    let second_stored_proto = create_distilled_article_for_entry(&second_entry);
    assert!(fixture.save(&second_entry, &second_stored_proto));

    // Store the third article.
    let third_entry = create_entry("third", &["https://url7", "https://url8", "https://url9"]);
    let third_stored_proto = create_distilled_article_for_entry(&third_entry);
    assert!(fixture.save(&third_entry, &third_stored_proto));

    // Load the first article. It becomes the most recently accessed article.
    let (load_success, loaded_proto) = fixture.load(&first_entry);
    assert!(load_success);
    assert_eq!(first_stored_proto, loaded_proto);

    // Store the fourth article.
    let fourth_entry = create_entry(
        "fourth",
        &["https://url10", "https://url11", "https://url12"],
    );
    let fourth_stored_proto = create_distilled_article_for_entry(&fourth_entry);
    assert!(fixture.save(&fourth_entry, &fourth_stored_proto));

    // The second article is now the oldest accessed article, so its load fails.
    let (load_success, _) = fixture.load(&second_entry);
    assert!(!load_success);
}

#[test]
fn lookup_article_by_url() {
    let mut fixture = Fixture::new(DEFAULT_MAX_NUM_CACHED_ENTRIES);
    let entry = create_entry("test-id", &["https://url1", "https://url2", "https://url3"]);
    let stored_proto = create_distilled_article_for_entry(&entry);
    assert!(fixture.save(&entry, &stored_proto));

    // An entry whose ID does not match, but whose first URL does.
    let lookup_entry1 = create_entry("lookup-id", &["https://url1"]);
    let (load_success, loaded_proto) = fixture.load(&lookup_entry1);
    assert!(load_success);
    assert_eq!(stored_proto, loaded_proto);

    // An entry whose ID does not match, but whose second URL does.
    let lookup_entry2 = create_entry("lookup-id", &["bogus", "https://url2"]);
    let (load_success, loaded_proto) = fixture.load(&lookup_entry2);
    assert!(load_success);
    assert_eq!(stored_proto, loaded_proto);
}

#[test]
fn load_article_by_url_after_expunged_from_cache() {
    // A store with only one article as the limit.
    const MAX_NUM_ARTICLES: usize = 1;
    let mut fixture = Fixture::new(MAX_NUM_ARTICLES);

    // Store an article.
    let first_entry = create_entry("first", &["https://url1", "https://url2", "https://url3"]);
    let first_stored_proto = create_distilled_article_for_entry(&first_entry);
    assert!(fixture.save(&first_entry, &first_stored_proto));

    // Looking up the first entry by URL succeeds while it is in the cache.
    let first_entry_lookup = create_entry("lookup-id", &["https://url1"]);
    let (load_success, loaded_proto) = fixture.load(&first_entry_lookup);
    assert!(load_success);
    assert_eq!(first_stored_proto, loaded_proto);

    // Store a second article. This removes the first article from the cache.
    let second_entry = create_entry("second", &["https://url4", "https://url5", "https://url6"]);
    let second_stored_proto = create_distilled_article_for_entry(&second_entry);
    assert!(fixture.save(&second_entry, &second_stored_proto));

    // Looking up the first entry by URL fails once it is not in the cache.
    let (load_success, _) = fixture.load(&first_entry_lookup);
    assert!(!load_success);
}

#[test]
fn evicting_stale_entry_preserves_newer_url_to_id_mapping() {
    const MAX_NUM_ARTICLES: usize = 2;
    let mut fixture = Fixture::new(MAX_NUM_ARTICLES);

    let shared_url = "https://example.com/article";
    let first_entry = create_entry("entry-1", &[shared_url]);
    let mut first_proto = create_distilled_article_for_entry(&first_entry);
    first_proto.title = "older title".to_string();
    assert!(fixture.save(&first_entry, &first_proto));

    // Re-save the same URL under a new entry ID, which updates the URL map.
    let second_entry = create_entry("entry-2", &[shared_url]);
    let mut second_proto = create_distilled_article_for_entry(&second_entry);
    second_proto.title = "newer title".to_string();
    assert!(fixture.save(&second_entry, &second_proto));

    // Save a third entry for another URL. This evicts `entry-1`, while
    // `entry-2` remains in the cache.
    let third_entry = create_entry("entry-3", &["https://example.com/other"]);
    let third_proto = create_distilled_article_for_entry(&third_entry);
    assert!(fixture.save(&third_entry, &third_proto));

    // Looking up the shared URL with a fresh entry ID still resolves to
    // `entry-2`, which also becomes the most recently used entry.
    let lookup_entry = create_entry("lookup-id", &[shared_url]);
    let (load_success, loaded_proto) = fixture.load(&lookup_entry);
    assert!(load_success);
    assert_eq!(second_proto, loaded_proto);

    // Saving `MAX_NUM_ARTICLES` more entries evicts `entry-2` as well, which
    // removes the shared URL from the cache.
    for entry_id in ["entry-4", "entry-5"] {
        let url = format!("https://example.com/{entry_id}");
        let extra_entry = create_entry(entry_id, &[url.as_str()]);
        let extra_proto = create_distilled_article_for_entry(&extra_entry);
        assert!(fixture.save(&extra_entry, &extra_proto));
    }

    let (load_success, _) = fixture.load(&lookup_entry);
    assert!(!load_success);
}
