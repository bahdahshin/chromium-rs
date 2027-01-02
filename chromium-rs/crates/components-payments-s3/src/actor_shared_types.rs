// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/actor/core/shared_types.h` and `.cc`.

use std::fmt;

use ui_gfx_s1::geometry::point::Point;

/// `actor::DomNode`: a node in a document, named by its id and the
/// identifier of the document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DomNode {
    pub node_id: i32,
    pub document_identifier: String,
}

/// `actor::PageTarget`: either a point on the page or a DOM node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PageTarget {
    Point(Point),
    DomNode(DomNode),
}

/// `actor::DebugString(const PageTarget&)`: the point as "x,y", or the node
/// as "DomNode[id=N doc_id=ID]".
pub fn debug_string(target: &PageTarget) -> String {
    match target {
        PageTarget::Point(point) => point.to_string(),
        PageTarget::DomNode(node) => format!(
            "DomNode[id={} doc_id={}]",
            node.node_id, node.document_identifier
        ),
    }
}

impl fmt::Display for PageTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&debug_string(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_target() {
        let target1 = PageTarget::Point(Point::new(9, 10));
        let target2 = PageTarget::DomNode(DomNode {
            node_id: 222,
            document_identifier: "foo".to_string(),
        });
        assert_eq!(debug_string(&target1), "9,10");
        assert_eq!(debug_string(&target2), "DomNode[id=222 doc_id=foo]");
        assert_eq!(
            format!("{target1} -- {target2}"),
            "9,10 -- DomNode[id=222 doc_id=foo]"
        );
    }
}
