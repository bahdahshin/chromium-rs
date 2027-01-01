// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ntp_tiles/custom_links_util.h`: reordering and undoing
//! the custom links of the new tab page.
//!
//! The C++ templates take any element type `T` with a `url` member. Here the
//! element type implements [`CustomLink`].

use url_s2::gurl::GURL;

/// A custom link, which has a URL. The C++ uses the member `T::url`.
pub trait CustomLink {
    /// The URL of the link.
    fn url(&self) -> &GURL;
}

/// `ntp_tiles::custom_links_util::ReorderLink`: moves the link with `url` to
/// `new_pos`. The links before the move are saved in `previous_links`, so that
/// [`undo_action`] can restore them. Returns `false` and changes nothing when
/// the URL is invalid, the position is out of range, the link is not found or
/// it is already at `new_pos`.
pub fn reorder_link<T: CustomLink + Clone>(
    current_links: &mut [T],
    previous_links: &mut Option<Vec<T>>,
    url: &GURL,
    new_pos: usize,
) -> bool {
    if !url.is_valid() || new_pos >= current_links.len() {
        return false;
    }
    let Some(curr_pos) = find_link_with_url(current_links, url) else {
        return false;
    };
    if new_pos == curr_pos {
        return false;
    }
    *previous_links = Some(current_links.to_vec());
    // If the new position is to the left of the current position, rotate the
    // range [new_pos, curr_pos] right, so that the link is first in it.
    if new_pos < curr_pos {
        current_links[new_pos..=curr_pos].rotate_right(1);
    } else {
        // If the new position is to the right, rotate the range
        // [curr_pos, new_pos] left once, so that the link is last in it.
        current_links[curr_pos..=new_pos].rotate_left(1);
    }
    true
}

/// `ntp_tiles::custom_links_util::UndoAction`: restores the links saved by
/// [`reorder_link`]. Returns `false` when there is nothing to undo.
#[allow(clippy::ptr_arg)]
pub fn undo_action<T: Clone>(
    current_links: &mut Vec<T>,
    previous_links: &mut Option<Vec<T>>,
) -> bool {
    let Some(previous) = previous_links.take() else {
        return false;
    };
    // Replace the current links with the previous state.
    *current_links = previous;
    true
}

/// `ntp_tiles::custom_links_util::FindLinkWithUrl`. Returns the index of the
/// first link with `url`, which is the C++ iterator.
pub fn find_link_with_url<T: CustomLink>(current_links: &[T], url: &GURL) -> Option<usize> {
    current_links.iter().position(|link| link.url() == url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[derive(Clone, Debug, PartialEq)]
    struct Link {
        url: GURL,
    }

    impl CustomLink for Link {
        fn url(&self) -> &GURL {
            &self.url
        }
    }

    fn link(spec: &str) -> Link {
        Link { url: gurl(spec) }
    }

    fn specs(links: &[Link]) -> Vec<String> {
        links
            .iter()
            .map(|l| String::from_utf8_lossy(l.url.spec()).into_owned())
            .collect()
    }

    fn three_links() -> Vec<Link> {
        vec![
            link("https://a.com/"),
            link("https://b.com/"),
            link("https://c.com/"),
        ]
    }

    #[test]
    fn reorder_moves_a_link_to_the_left() {
        let mut links = three_links();
        let mut previous = None;
        assert!(reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://c.com/"),
            0
        ));
        assert_eq!(
            specs(&links),
            ["https://c.com/", "https://a.com/", "https://b.com/"]
        );
        assert!(previous.is_some());
    }

    #[test]
    fn reorder_moves_a_link_to_the_right() {
        let mut links = three_links();
        let mut previous = None;
        assert!(reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://a.com/"),
            2
        ));
        assert_eq!(
            specs(&links),
            ["https://b.com/", "https://c.com/", "https://a.com/"]
        );
    }

    #[test]
    fn reorder_does_nothing_when_refused() {
        let mut links = three_links();
        let mut previous = None;
        // Already at the position.
        assert!(!reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://b.com/"),
            1
        ));
        // Out of range.
        assert!(!reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://b.com/"),
            3
        ));
        // Not found.
        assert!(!reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://d.com/"),
            0
        ));
        // Invalid URL.
        assert!(!reorder_link(
            &mut links,
            &mut previous,
            &gurl("not a url"),
            0
        ));
        assert!(previous.is_none());
        assert_eq!(
            specs(&links),
            ["https://a.com/", "https://b.com/", "https://c.com/"]
        );
    }

    #[test]
    fn undo_restores_the_previous_links() {
        let mut links = three_links();
        let mut previous = None;
        assert!(!undo_action(&mut links, &mut previous));
        assert!(reorder_link(
            &mut links,
            &mut previous,
            &gurl("https://c.com/"),
            0
        ));
        assert!(undo_action(&mut links, &mut previous));
        assert_eq!(
            specs(&links),
            ["https://a.com/", "https://b.com/", "https://c.com/"]
        );
        assert!(previous.is_none());
        assert!(!undo_action(&mut links, &mut previous));
    }

    #[test]
    fn find_returns_the_first_match() {
        let links = vec![
            link("https://a.com/"),
            link("https://a.com/"),
            link("https://b.com/"),
        ];
        assert_eq!(find_link_with_url(&links, &gurl("https://a.com/")), Some(0));
        assert_eq!(find_link_with_url(&links, &gurl("https://b.com/")), Some(2));
        assert_eq!(find_link_with_url(&links, &gurl("https://c.com/")), None);
    }
}
