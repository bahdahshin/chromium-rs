// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/bookmarks/browser` (the node tree, its
//! iterator and indexes) and of the crx downloader chain and metrics of
//! `components/update_client`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/bookmarks/browser/bookmark_node.h`, `bookmark_node.cc`:
//!   [`bookmark_node`].
//! - `components/bookmarks/browser/bookmark_node_iterator.h`,
//!   `bookmark_node_iterator.cc`: [`bookmark_node_iterator`].
//! - `components/bookmarks/browser/history_bookmark_model.h`:
//!   [`history_bookmark_model`].
//! - `components/bookmarks/browser/id_index.h`: [`id_index`].
//! - `components/bookmarks/browser/uuid_index.h`: [`uuid_index`].
//! - `components/bookmarks/browser/url_index.h`, `url_index.cc`: [`url_index`].
//! - `components/update_client/crx_downloader.h`, `crx_downloader.cc`:
//!   [`crx_downloader`].
//! - `components/update_client/update_client_metrics.h`,
//!   `update_client_metrics.cc`: [`update_client_metrics`].
//! - `components/update_client/crx_update_item.h`: [`crx_update_item`]. The
//!   header has no functions.
//!
//! The stand-in for `base::Uuid` is in [`base_uuid`]; no crate has that class.
//!
//! ## Not ported
//!
//! - `BookmarkNode` and its subclass `BookmarkPermanentNode` are one struct,
//!   [`bookmark_node::BookmarkNode`]. The permanent-node factories are its
//!   associated functions, and the permanent fields are set only for permanent
//!   nodes.
//! - The subclasses of `CrxDownloader`: `UrlFetcherDownloader` (its header is
//!   `url_fetcher_downloader.h`, which no crate has), and the Windows and macOS
//!   background downloaders and the Delivery Optimization downloader. The
//!   attempts they make are the trait [`crx_downloader::CrxDownloaderBackend`],
//!   which they implement.
//! - `base::Uuid` (`base/uuid.h`) has no crate. [`base_uuid`] is a stand-in with
//!   the parts that the bookmark code uses.
//! - `base::Uuid::GenerateRandomV4()` takes its 16 random bytes from the caller,
//!   because no crate has `base::RandomBytes`.
//! - The permanent folder names are the `IDS_BOOKMARK_BAR_*` strings of the
//!   generated `components_strings.h`, which no crate has. They come from
//!   [`bookmark_node::PermanentFolderNames`].
//! - `CrxComponent` and `CrxInstaller::Result` are in `update_client.h`, which
//!   no crate has. [`crx_update_item`] uses the stand-in `CrxComponent` of
//!   `components-zucchini-s2`, which has only `app_id` and `pk_hash`, and ports
//!   `CrxInstaller::Result` as `InstallerResult`.
//! - `BookmarkNode::GetTitledUrlNodeTitle`, `GetTitledUrlNodeUrl` and
//!   `GetTitledUrlNodeAncestorTitles` return copies. The `TitledUrlNode` trait
//!   returns references, which a `RefCell` cannot give, so the node does not
//!   implement that trait.
//! - Thread safety: the nodes are `Rc` and `RefCell`, and `UrlIndex` is not
//!   thread-safe. The C++ `base::Lock`, `RemotePoster` and `ThreadPool` are not
//!   used. The hash check runs as a task on the main queue.
//!
//! ## Tests not ported
//!
//! - `bookmark_node_iterator_unittest.cc`: all four tests are ported.
//! - `crx_downloader_unittest.cc`, `OneUrl`, `OneUrlBadHash`, `TwoUrls`,
//!   `TwoUrls_FirstInvalid`, `TwoUrls_SecondInvalid`, `TwoUrls_BothInvalid`,
//!   `TwoUrlsHttpErrorThenNetError`, `CancelDoesNotFallBackToSuccessor` and
//!   `FallbackToSuccessor`: they run `UrlFetcherDownloader` against the test
//!   URL loader of the network service. `UrlFetcherDownloader` has no crate,
//!   and its implementation file, `components/update_client/url_fetcher_downloader.cc`,
//!   is in no slice. Its header is named in the slice as missing.
//! - `crx_downloader_unittest.cc`, `CancelDuringHashVerificationCompletesSuccessfully`:
//!   the port writes its own file, and computes its hash with
//!   `crypto_s1::reference`, in place of `jebgalgnebhfojomionfpkfelancnnkf.crx`,
//!   which is not in the source tree. The bytes differ from the C++ test, so
//!   this is the same behaviour with other inputs.
//! - `crx_downloader_unittest.cc`, `NoUrl` and `NoHash` are ported with a fake
//!   backend in place of the fixture's downloader. The checks are in the base
//!   class, which the fake uses. The `CancelInterruptsUrlRetry`,
//!   `CancelInterruptsSuccessor`, `CancelPreventsRetryAfterUninterruptibleFailure`,
//!   `CancelAfterFailureDoesNotCancelCompletedAttempt`,
//!   `CancelUninterruptibleSuccessorPreventsFallback`,
//!   `ForwardsExpectedSizeToSuccessor` and `NormalizesNonPositiveExpectedSize`
//!   tests are ported the same way. Their `ControlledDownloader` is a fake
//!   backend, and their `RunLoop` waits are `TaskQueue::run_until_idle`.
//!   `FailingSuccessorDownloader` counts the attempts instead of calling
//!   `ADD_FAILURE`, and the tests check the count.
//!
//! ## Differences from the C++
//!
//! - The tree links are `Rc` for the children and `Weak` for the parent. Nodes
//!   are made with `BookmarkNode::new`, which returns an `Rc`, and
//!   `BookmarkNode::add` and `add_at` take the parent as `&Rc`.
//! - `children()` returns a `Ref` guard over the children, not a
//!   `BookmarkNodeChildrenView`, because the children are `Rc`s.
//! - `type()` is `node_type()`, because `type` is a keyword in Rust.
//! - The clock is passed in where C++ calls `base::Time::Now()`.
//! - `UrlIndex` keeps the URLs in a sorted `Vec`, not a `multiset`. The order
//!   among equal URLs is the insertion order, as in C++.
//! - `IdIndex` and `UuidIndex` are `HashMap`s over the set of nodes. The
//!   iteration order is not the C++ one, and `GetNodesWithIconUrl` appends in
//!   URL order rather than pointer order.
//! - `CrxDownloader` callbacks are posted to a `chromium_base::task::TaskQueue`.
//!   The result struct keeps the C++ name `Result`, so that module does not use
//!   the standard `Result` type.
//! - The cancellation callback that `start_download` returns holds an `Rc` to
//!   the downloader, so the download stays alive while the caller holds that
//!   callback. The downloader does not keep the callback.
//! - Histograms are recorded to a `chromium_base::metrics::Histograms` that the
//!   caller passes in, in place of the global UMA functions.

pub mod base_uuid;
pub mod bookmark_node;
pub mod bookmark_node_iterator;
pub mod crx_downloader;
pub mod crx_update_item;
pub mod history_bookmark_model;
pub mod id_index;
pub mod update_client_metrics;
pub mod url_index;
pub mod uuid_index;
