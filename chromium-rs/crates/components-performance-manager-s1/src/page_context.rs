// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/resource_attribution/page_context.h`.
//!
//! The C++ `PageContext` holds a `base::WeakPtr<content::WebContents>` and a
//! `base::WeakPtr<performance_manager::PageNode>`. No crate has the `PageNode`
//! class, and the `WebContents` pointer is only dereferenced on the UI thread.
//! Here both pointers are `std::rc::Weak` pointers to types that the caller
//! names: `W` for the web contents and `N` for the page node. The node type
//! provides its token and its web contents through `PageNodeResourceContext`.
//!
//! `FromWebContents` needs the registry that maps web contents to page nodes.
//! That registry is not in any crate, so the caller passes the lookup.
//!
//! The C++ `ToString()` is the `Display` implementation, which prints the token
//! as `base::Token::ToString` does.

use chromium_base::token::Token;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::{Rc, Weak};

/// The methods of a page node that `PageContext` uses. A `PageNode` implements
/// this; the C++ `PageNode::GetResourceContext()` is `PageContext::from_page_node`.
pub trait PageNodeResourceContext<W: ?Sized> {
    /// The token of the page node. Two page nodes with the same token have the
    /// same `PageContext`.
    fn page_context_token(&self) -> Token;

    /// The weak pointer to the web contents of the page.
    fn weak_web_contents(&self) -> Weak<W>;
}

/// `resource_attribution::PageContext`.
pub struct PageContext<W: ?Sized, N: ?Sized> {
    /// A unique identifier for the PageNode. Used to ensure that PageContexts
    /// for the same PageNode compare equal.
    token: Token,
    /// The web contents, which must be dereferenced on the UI thread.
    weak_web_contents: Weak<W>,
    /// The page node, which must be dereferenced on the PM sequence.
    weak_node: Weak<N>,
}

impl<W: ?Sized, N: ?Sized> PageContext<W, N> {
    fn new(token: Token, weak_web_contents: Weak<W>, weak_node: Weak<N>) -> Self {
        Self {
            token,
            weak_web_contents,
            weak_node,
        }
    }

    /// `FromWebContents`: the PageContext for `contents`. `lookup` finds the
    /// page node of the web contents, as the PerformanceManager registry does.
    /// Returns `None` if `lookup` finds no page node, that is, if the web
    /// contents is not registered with PerformanceManager.
    pub fn from_web_contents<F>(contents: &Rc<W>, lookup: F) -> Option<Self>
    where
        N: PageNodeResourceContext<W>,
        F: FnOnce(&W) -> Option<Rc<N>>,
    {
        lookup(contents).map(|node| Self::from_page_node(&node))
    }

    /// `GetWebContents`: the web contents, or `None` if it no longer exists.
    pub fn get_web_contents(&self) -> Option<Rc<W>> {
        self.weak_web_contents.upgrade()
    }

    /// `GetWeakPageNode`: the weak pointer to the page node.
    pub fn get_weak_page_node(&self) -> Weak<N> {
        self.weak_node.clone()
    }

    /// `FromPageNode`: the PageContext for `node`, equivalent to
    /// `node->GetResourceContext()`.
    pub fn from_page_node(node: &Rc<N>) -> Self
    where
        N: PageNodeResourceContext<W>,
    {
        Self::new(
            node.page_context_token(),
            node.weak_web_contents(),
            Rc::downgrade(node),
        )
    }

    /// `FromWeakPageNode`: the PageContext for `node`, or `None` if the page
    /// node no longer exists.
    pub fn from_weak_page_node(node: &Weak<N>) -> Option<Self>
    where
        N: PageNodeResourceContext<W>,
    {
        node.upgrade().map(|node| Self::from_page_node(&node))
    }

    /// `GetPageNode`: the page node, or `None` if it no longer exists.
    pub fn get_page_node(&self) -> Option<Rc<N>> {
        self.weak_node.upgrade()
    }
}

impl<W: ?Sized, N: ?Sized> Clone for PageContext<W, N> {
    fn clone(&self) -> Self {
        Self::new(
            self.token,
            self.weak_web_contents.clone(),
            self.weak_node.clone(),
        )
    }
}

impl<W: ?Sized, N: ?Sized> fmt::Debug for PageContext<W, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageContext")
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}

/// `ToString()`: the token, as `base::Token` prints it.
impl<W: ?Sized, N: ?Sized> fmt::Display for PageContext<W, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.token.fmt(f)
    }
}

/// `operator==`: PageContexts are equal by PageNode token.
impl<W: ?Sized, N: ?Sized> PartialEq for PageContext<W, N> {
    fn eq(&self, other: &Self) -> bool {
        self.token == other.token
    }
}

impl<W: ?Sized, N: ?Sized> Eq for PageContext<W, N> {}

/// `operator<=>`: PageContexts are ordered by PageNode token.
impl<W: ?Sized, N: ?Sized> PartialOrd for PageContext<W, N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<W: ?Sized, N: ?Sized> Ord for PageContext<W, N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.token.cmp(&other.token)
    }
}

/// `AbslHashValue`: hashes the PageNode token.
impl<W: ?Sized, N: ?Sized> Hash for PageContext<W, N> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.token.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A web contents. Each one is a separate allocation.
    struct FakeWebContents;

    /// A page node with a token and a web contents.
    struct FakeNode {
        token: Token,
        web_contents: Rc<FakeWebContents>,
    }

    impl PageNodeResourceContext<FakeWebContents> for FakeNode {
        fn page_context_token(&self) -> Token {
            self.token
        }

        fn weak_web_contents(&self) -> Weak<FakeWebContents> {
            Rc::downgrade(&self.web_contents)
        }
    }

    type Context = PageContext<FakeWebContents, FakeNode>;

    fn token(high: u64, low: u64) -> Token {
        Token { high, low }
    }

    fn node(high: u64, low: u64) -> (Rc<FakeNode>, Rc<FakeWebContents>) {
        let web_contents = Rc::new(FakeWebContents);
        let node = Rc::new(FakeNode {
            token: token(high, low),
            web_contents: Rc::clone(&web_contents),
        });
        (node, web_contents)
    }

    #[test]
    fn from_page_node_uses_the_token_and_pointers() {
        let (node, web_contents) = node(1, 2);
        let context = Context::from_page_node(&node);
        assert_eq!(context.to_string(), token(1, 2).to_string());
        assert!(Rc::ptr_eq(
            &context.get_web_contents().unwrap(),
            &web_contents
        ));
        assert!(Rc::ptr_eq(&context.get_page_node().unwrap(), &node));
        assert!(Rc::ptr_eq(
            &context.get_weak_page_node().upgrade().unwrap(),
            &node
        ));
    }

    #[test]
    fn contexts_compare_by_token() {
        let (node_a, _a) = node(1, 2);
        let (node_b, _b) = node(1, 2);
        let (node_c, _c) = node(1, 3);
        let a = Context::from_page_node(&node_a);
        let b = Context::from_page_node(&node_b);
        let c = Context::from_page_node(&node_c);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a < c);
        assert_eq!(a.cmp(&b), Ordering::Equal);
    }

    #[test]
    fn contexts_hash_by_token() {
        use std::collections::HashSet;
        let (node_a, _a) = node(5, 6);
        let (node_b, _b) = node(5, 6);
        let mut set = HashSet::new();
        set.insert(Context::from_page_node(&node_a));
        assert!(set.contains(&Context::from_page_node(&node_b)));
    }

    #[test]
    fn contexts_die_with_their_objects() {
        let (node, web_contents) = node(7, 8);
        let context = Context::from_page_node(&node);
        let weak = context.get_weak_page_node();
        // The node holds the web contents, so they live as long as the node.
        drop(web_contents);
        assert!(context.get_web_contents().is_some());
        drop(node);
        assert!(context.get_web_contents().is_none());
        assert!(context.get_page_node().is_none());
        assert!(weak.upgrade().is_none());
        assert!(Context::from_weak_page_node(&weak).is_none());
    }

    #[test]
    fn from_web_contents_uses_the_lookup() {
        let (node, web_contents) = node(9, 10);
        let registry: RefCell<Vec<Rc<FakeNode>>> = RefCell::new(vec![Rc::clone(&node)]);
        let found = Context::from_web_contents(&web_contents, |contents| {
            registry
                .borrow()
                .iter()
                .find(|node| std::ptr::eq(Rc::as_ptr(&node.web_contents), contents))
                .cloned()
        });
        assert_eq!(found, Some(Context::from_page_node(&node)));

        let other = Rc::new(FakeWebContents);
        assert!(Context::from_web_contents(&other, |_| None).is_none());
    }
}
