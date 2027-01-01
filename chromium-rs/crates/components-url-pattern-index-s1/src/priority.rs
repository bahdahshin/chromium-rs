// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/public/priority/priority.h, with
// `ReasonCompare`, the comparison operators of `PriorityAndReason` and
// `SetPageIsClosing` from components/performance_manager/priority/priority.cc.

use std::cmp::Ordering;

use components_domain_reliability_s2::voting;

/// `base::Process::Priority`. `BestEffort` is the lowest priority (`kMinValue`)
/// and `UserBlocking` the highest (`kMaxValue`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// The process does not contribute to content that is currently important
    /// to the user. Lowest priority.
    #[default]
    BestEffort = 0,
    /// The process contributes to content that is visible to the user. Moderate
    /// priority.
    UserVisible = 1,
    /// The process contributes to content that is of the utmost importance to
    /// the user. High priority.
    UserBlocking = 2,
}

impl Priority {
    /// `base::Process::Priority::kMinValue`.
    pub const MIN_VALUE: Self = Self::BestEffort;
    /// `base::Process::Priority::kMaxValue`.
    pub const MAX_VALUE: Self = Self::UserBlocking;
}

impl voting::VoteType for Priority {
    /// The default vote of `priority::Vote` is `kMinValue`.
    const DEFAULT_VOTE: Self = Self::MIN_VALUE;
}

/// The graph nodes that a priority vote can target: a frame, a worker, a page
/// or a process. A vote on a page applies to every frame of that page, and a
/// vote on a process is aggregated with the priority of the frames and workers
/// it hosts. Nodes are identified by handles of the caller's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VoteContext<Frame, Worker, Page, Process> {
    /// A `FrameNode`.
    Frame(Frame),
    /// A `WorkerNode`.
    Worker(Worker),
    /// A `PageNode`.
    Page(Page),
    /// A `ProcessNode`.
    Process(Process),
}

/// A vote context is never null: the node handles of the caller are not
/// pointers, so `internal::IsNullContext` of the C++ code never applies.
impl<Frame, Worker, Page, Process> voting::NullableContext
    for VoteContext<Frame, Worker, Page, Process>
{
}

/// `priority::Vote`.
pub type Vote<Frame, Worker, Page, Process> =
    voting::Vote<VoteContext<Frame, Worker, Page, Process>, Priority>;

/// `priority::VoterId`.
pub type VoterId = voting::VoterId;

/// `priority::VoteObserver`.
pub type VoteObserver<Frame, Worker, Page, Process> =
    dyn voting::VoteObserver<VoteContext<Frame, Worker, Page, Process>, Priority>;

/// `priority::VotingChannel`.
pub type VotingChannel<Frame, Worker, Page, Process> =
    voting::VotingChannel<VoteContext<Frame, Worker, Page, Process>, Priority>;

/// `priority::VotingChannelFactory`.
pub type VotingChannelFactory<Frame, Worker, Page, Process> =
    voting::VotingChannelFactory<VoteContext<Frame, Worker, Page, Process>, Priority>;

/// `ReasonCompare`: orders two reasons, where a missing reason sorts first.
/// The texts are compared byte by byte, as `strcmp` does.
pub fn reason_compare(reason1: Option<&str>, reason2: Option<&str>) -> Ordering {
    match (reason1, reason2) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(reason1), Some(reason2)) => reason1.as_bytes().cmp(reason2.as_bytes()),
    }
}

/// `PriorityAndReason`: a priority with the static reason for it.
#[derive(Clone, Copy, Debug)]
pub struct PriorityAndReason {
    priority: Priority,
    reason: Option<&'static str>,
}

impl Default for PriorityAndReason {
    /// The lowest priority, with no reason.
    fn default() -> Self {
        Self::new(Priority::MIN_VALUE, None)
    }
}

impl PriorityAndReason {
    /// Creates a priority with its reason.
    pub const fn new(priority: Priority, reason: Option<&'static str>) -> Self {
        Self { priority, reason }
    }

    /// Returns the priority.
    pub fn priority(&self) -> Priority {
        self.priority
    }

    /// Returns the reason.
    pub fn reason(&self) -> Option<&'static str> {
        self.reason
    }
}

impl PartialEq for PriorityAndReason {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority
            && reason_compare(self.reason, other.reason) == Ordering::Equal
    }
}

impl Eq for PriorityAndReason {}

impl PartialOrd for PriorityAndReason {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PriorityAndReason {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.priority != other.priority {
            return self.priority.cmp(&other.priority);
        }
        reason_compare(self.reason, other.reason)
    }
}

/// `ClosingPageVoter`: the voter that boosts the priority of closing pages.
/// `Page` is the handle of a page node.
pub trait ClosingPageVoter<Page> {
    /// `SetPageIsClosing`.
    fn set_page_is_closing(&self, page: &Page, is_closing: bool);
}

/// The graph that `set_page_is_closing` needs: the registered closing page
/// voter, and the primary page node of a web contents.
pub trait ClosingPageGraph {
    /// The type of a web contents (`content::WebContents`).
    type WebContents: ?Sized;
    /// The handle of a page node.
    type Page;

    /// Returns the `ClosingPageVoter` registered in the graph, or `None` if it
    /// is not active (the BoostClosingTabs feature is disabled).
    fn closing_page_voter(&self) -> Option<&dyn ClosingPageVoter<Self::Page>>;

    /// Returns the primary page node of `contents`, if it has one.
    fn primary_page_node_for_web_contents(
        &self,
        contents: &Self::WebContents,
    ) -> Option<Self::Page>;
}

/// Sets whether the given `contents` is closing. Does nothing if no closing
/// page voter is registered.
///
/// # Panics
///
/// Panics if `contents` has no primary page node, as `CHECK(page_node)` does.
pub fn set_page_is_closing<G: ClosingPageGraph>(
    graph: &G,
    contents: &G::WebContents,
    is_closing: bool,
) {
    let Some(voter) = graph.closing_page_voter() else {
        // No-op if the `ClosingPageVoter` is not active.
        return;
    };
    let page_node = graph.primary_page_node_for_web_contents(contents);
    assert!(page_node.is_some(), "the web contents has no page node");
    if let Some(page_node) = page_node {
        voter.set_page_is_closing(&page_node, is_closing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_compare_orders_missing_reasons_first() {
        assert_eq!(reason_compare(None, None), Ordering::Equal);
        assert_eq!(reason_compare(None, Some("a")), Ordering::Less);
        assert_eq!(reason_compare(Some("a"), None), Ordering::Greater);
        assert_eq!(reason_compare(Some("a"), Some("a")), Ordering::Equal);
        assert_eq!(reason_compare(Some("a"), Some("b")), Ordering::Less);
        assert_eq!(reason_compare(Some("b"), Some("ab")), Ordering::Greater);
    }

    #[test]
    fn priority_and_reason_default_is_lowest() {
        let default = PriorityAndReason::default();
        assert_eq!(default.priority(), Priority::BestEffort);
        assert_eq!(default.reason(), None);
    }

    #[test]
    fn priority_and_reason_compares_priority_then_reason() {
        let low = PriorityAndReason::new(Priority::BestEffort, Some("z"));
        let high = PriorityAndReason::new(Priority::UserBlocking, Some("a"));
        assert!(low < high);
        let a = PriorityAndReason::new(Priority::UserVisible, Some("a"));
        let b = PriorityAndReason::new(Priority::UserVisible, Some("b"));
        assert!(a < b);
        assert!(a != b);
        assert_eq!(a, PriorityAndReason::new(Priority::UserVisible, Some("a")));
        assert!(PriorityAndReason::default() < a);
    }

    #[test]
    fn priority_has_the_cpp_limits() {
        assert_eq!(Priority::MIN_VALUE, Priority::BestEffort);
        assert_eq!(Priority::MAX_VALUE, Priority::UserBlocking);
        assert_eq!(
            <Priority as voting::VoteType>::DEFAULT_VOTE,
            Priority::BestEffort
        );
    }

    struct FakePage(u32);

    #[derive(Default)]
    struct FakeVoter {
        calls: std::cell::RefCell<Vec<(u32, bool)>>,
    }

    impl ClosingPageVoter<FakePage> for FakeVoter {
        fn set_page_is_closing(&self, page: &FakePage, is_closing: bool) {
            self.calls.borrow_mut().push((page.0, is_closing));
        }
    }

    struct FakeGraph {
        voter: Option<FakeVoter>,
        page_for_contents: Option<u32>,
    }

    impl ClosingPageGraph for FakeGraph {
        type WebContents = u32;
        type Page = FakePage;

        fn closing_page_voter(&self) -> Option<&dyn ClosingPageVoter<FakePage>> {
            self.voter
                .as_ref()
                .map(|voter| voter as &dyn ClosingPageVoter<FakePage>)
        }

        fn primary_page_node_for_web_contents(&self, _contents: &u32) -> Option<FakePage> {
            self.page_for_contents.map(FakePage)
        }
    }

    #[test]
    fn set_page_is_closing_forwards_to_the_voter() {
        let graph = FakeGraph {
            voter: Some(FakeVoter::default()),
            page_for_contents: Some(7),
        };
        set_page_is_closing(&graph, &1, true);
        set_page_is_closing(&graph, &1, false);
        let calls = graph.voter.as_ref().map(|v| v.calls.borrow().clone());
        assert_eq!(calls, Some(vec![(7, true), (7, false)]));
    }

    #[test]
    fn set_page_is_closing_without_a_voter_does_nothing() {
        let graph = FakeGraph {
            voter: None,
            page_for_contents: None,
        };
        set_page_is_closing(&graph, &1, true);
    }

    #[test]
    #[should_panic]
    fn set_page_is_closing_without_a_page_node_panics() {
        let graph = FakeGraph {
            voter: Some(FakeVoter::default()),
            page_for_contents: None,
        };
        set_page_is_closing(&graph, &1, true);
    }
}
