// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/keyed_service/core/dependency_graph.{h,cc}`.
//!
//! The C++ nodes are `DependencyNode*`, which are ordered by address. Here a
//! node is any `Copy + Ord + Hash` value, such as an id, and the caller keeps
//! the nodes. The edges of each node keep the order in which they were added,
//! as the C++ `std::multimap` does for equal keys.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::Hash;

/// Dynamic graph of dependencies between nodes.
#[derive(Clone, Debug)]
pub struct DependencyGraph<N> {
    /// Keeps track of all live nodes (see `add_node`, `remove_node`).
    all_nodes: Vec<N>,
    /// Edges of the dependency graph: depended node to its dependees, in the
    /// order they were added.
    edges: BTreeMap<N, Vec<N>>,
    /// Cached construction order. Empty when it has to be rebuilt.
    construction_order: Vec<N>,
}

impl<N> Default for DependencyGraph<N> {
    fn default() -> Self {
        Self {
            all_nodes: Vec::new(),
            edges: BTreeMap::new(),
            construction_order: Vec::new(),
        }
    }
}

impl<N: Copy + Eq + Ord + Hash> DependencyGraph<N> {
    /// `DependencyGraph()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node to the list of live nodes.
    pub fn add_node(&mut self, node: N) {
        self.all_nodes.push(node);
        self.construction_order.clear();
    }

    /// Removes a node from the list of live nodes. Also removes the dependency
    /// links that involve it.
    pub fn remove_node(&mut self, node: N) {
        self.all_nodes.retain(|&n| n != node);
        self.edges.remove(&node);
        self.edges.retain(|_, dependees| {
            dependees.retain(|&dependee| dependee != node);
            !dependees.is_empty()
        });
        self.construction_order.clear();
    }

    /// Adds a dependency between two nodes: `dependee` depends on `depended`.
    pub fn add_edge(&mut self, depended: N, dependee: N) {
        self.edges.entry(depended).or_default().push(dependee);
        self.construction_order.clear();
    }

    /// Topologically sorts the nodes to get a safe construction order: every
    /// node comes after the nodes it depends on. `None` when the graph has a
    /// cycle.
    pub fn get_construction_order(&mut self) -> Option<Vec<N>> {
        if self.construction_order.is_empty() && !self.build_construction_order() {
            return None;
        }
        Some(self.construction_order.clone())
    }

    /// Topologically sorts the nodes to get a safe destruction order: every
    /// node comes before the nodes it depends on. `None` when the graph has a
    /// cycle.
    pub fn get_destruction_order(&mut self) -> Option<Vec<N>> {
        if self.construction_order.is_empty() && !self.build_construction_order() {
            return None;
        }
        Some(self.construction_order.iter().rev().copied().collect())
    }

    /// Populates `construction_order` with the computed order (Kahn's
    /// algorithm). Returns false when the graph has a cycle.
    fn build_construction_order(&mut self) -> bool {
        // Step 1: Count the incoming edges of every node.
        let mut incoming_edge_count: HashMap<N, usize> =
            HashMap::with_capacity(self.all_nodes.len());
        for dependees in self.edges.values() {
            for &dependee in dependees {
                *incoming_edge_count.entry(dependee).or_insert(0) += 1;
            }
        }

        // The nodes with no incoming edges.
        let mut queue: VecDeque<N> = VecDeque::new();
        for &node in &self.all_nodes {
            if !incoming_edge_count.contains_key(&node) {
                queue.push_back(node);
            }
        }

        // Step 2: Kahn's topological sort.
        let mut output: Vec<N> = Vec::with_capacity(self.all_nodes.len());
        let mut remaining_edges: usize = self.edges.values().map(Vec::len).sum();
        while let Some(node) = queue.pop_front() {
            output.push(node);
            let Some(dependees) = self.edges.get(&node) else {
                continue;
            };
            for &dest in dependees {
                remaining_edges = remaining_edges.wrapping_sub(1);
                let count = incoming_edge_count.entry(dest).or_insert(0);
                *count = count.wrapping_sub(1);
                if *count == 0 {
                    queue.push_back(dest);
                }
            }
        }

        if remaining_edges != 0 {
            // The dependency graph has a cycle.
            return false;
        }
        self.construction_order = output;
        true
    }

    /// Returns the graph in the graphviz (DOT) format. `node_name` gives the
    /// name of each node.
    pub fn dump_as_graphviz(&self, toplevel_name: &str, node_name: impl Fn(N) -> String) -> String {
        let mut result = String::from("digraph {\n");
        let escaped_toplevel_name = escape(toplevel_name);

        // Make a copy of all nodes.
        let mut nodes: VecDeque<N> = self.all_nodes.iter().copied().collect();

        // State all dependencies and remove the dependee, so that no implicit
        // dependency on the top level node is generated.
        result.push_str("  /* Dependencies */\n");
        for (&depended, dependees) in &self.edges {
            for &dependee in dependees {
                result.push_str("  ");
                result.push_str(&escape(&node_name(dependee)));
                result.push_str(" -> ");
                result.push_str(&escape(&node_name(depended)));
                result.push_str(";\n");
                nodes.retain(|&n| n != dependee);
            }
        }

        // Every node that does not depend on anything else implicitly depends
        // on the top level node.
        result.push_str("\n  /* Toplevel attachments */\n");
        for node in nodes {
            result.push_str("  ");
            result.push_str(&escape(&node_name(node)));
            result.push_str(" -> ");
            result.push_str(&escaped_toplevel_name);
            result.push_str(";\n");
        }

        result.push_str("\n  /* Toplevel node */\n");
        result.push_str("  ");
        result.push_str(&escaped_toplevel_name);
        result.push_str(" [shape=box];\n");
        result.push_str("}\n");
        result
    }
}

/// `Escape`: encloses `id` in quotation marks, as the DOT format allows.
///
/// The C++ writes each quotation mark of `id` as a quotation mark, so `id` is
/// copied unchanged between the enclosing marks.
fn escape(id: &str) -> String {
    let mut result = String::with_capacity(id.len() + 2);
    result.push('"');
    result.push_str(id);
    result.push('"');
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A node of the tests. Its id is the node, and it is removed from the
    /// graph when it goes out of scope, as the C++ `DummyNode` does.
    struct DummyNode<'a> {
        graph: &'a RefCell<DependencyGraph<u32>>,
        id: u32,
    }

    impl<'a> DummyNode<'a> {
        fn new(graph: &'a RefCell<DependencyGraph<u32>>, id: u32) -> Self {
            graph.borrow_mut().add_node(id);
            Self { graph, id }
        }
    }

    impl Drop for DummyNode<'_> {
        fn drop(&mut self) {
            self.graph.borrow_mut().remove_node(self.id);
        }
    }

    fn add_edge(graph: &RefCell<DependencyGraph<u32>>, depended: &DummyNode, dependee: &DummyNode) {
        graph.borrow_mut().add_edge(depended.id, dependee.id);
    }

    #[test]
    fn single_case() {
        let graph = RefCell::new(DependencyGraph::new());
        let node = DummyNode::new(&graph, 1);
        assert_eq!(
            graph.borrow_mut().get_construction_order(),
            Some(vec![node.id])
        );
        assert_eq!(
            graph.borrow_mut().get_destruction_order(),
            Some(vec![node.id])
        );
    }

    #[test]
    fn simple_dependency() {
        let graph = RefCell::new(DependencyGraph::new());
        let parent = DummyNode::new(&graph, 1);
        let child = DummyNode::new(&graph, 2);
        add_edge(&graph, &parent, &child);

        assert_eq!(
            graph.borrow_mut().get_construction_order(),
            Some(vec![parent.id, child.id])
        );
        assert_eq!(
            graph.borrow_mut().get_destruction_order(),
            Some(vec![child.id, parent.id])
        );
    }

    #[test]
    fn two_children_one_parent() {
        let graph = RefCell::new(DependencyGraph::new());
        let parent = DummyNode::new(&graph, 1);
        let child1 = DummyNode::new(&graph, 2);
        let child2 = DummyNode::new(&graph, 3);
        add_edge(&graph, &parent, &child1);
        add_edge(&graph, &parent, &child2);

        assert_eq!(
            graph.borrow_mut().get_construction_order(),
            Some(vec![parent.id, child1.id, child2.id])
        );
        assert_eq!(
            graph.borrow_mut().get_destruction_order(),
            Some(vec![child2.id, child1.id, parent.id])
        );
    }

    #[test]
    fn m_configuration() {
        let graph = RefCell::new(DependencyGraph::new());
        let parent1 = DummyNode::new(&graph, 1);
        let parent2 = DummyNode::new(&graph, 2);
        let child_of_1 = DummyNode::new(&graph, 3);
        add_edge(&graph, &parent1, &child_of_1);
        let child_of_12 = DummyNode::new(&graph, 4);
        add_edge(&graph, &parent1, &child_of_12);
        add_edge(&graph, &parent2, &child_of_12);
        let child_of_2 = DummyNode::new(&graph, 5);
        add_edge(&graph, &parent2, &child_of_2);

        assert_eq!(
            graph.borrow_mut().get_construction_order(),
            Some(vec![
                parent1.id,
                parent2.id,
                child_of_1.id,
                child_of_12.id,
                child_of_2.id
            ])
        );
        assert_eq!(
            graph.borrow_mut().get_destruction_order(),
            Some(vec![
                child_of_2.id,
                child_of_12.id,
                child_of_1.id,
                parent2.id,
                parent1.id
            ])
        );
    }

    #[test]
    fn diamond_configuration() {
        let graph = RefCell::new(DependencyGraph::new());
        let parent = DummyNode::new(&graph, 1);
        let middle1 = DummyNode::new(&graph, 2);
        add_edge(&graph, &parent, &middle1);
        let middle2 = DummyNode::new(&graph, 3);
        add_edge(&graph, &parent, &middle2);
        let bottom = DummyNode::new(&graph, 4);
        add_edge(&graph, &middle1, &bottom);
        add_edge(&graph, &middle2, &bottom);

        assert_eq!(
            graph.borrow_mut().get_construction_order(),
            Some(vec![parent.id, middle1.id, middle2.id, bottom.id])
        );
        assert_eq!(
            graph.borrow_mut().get_destruction_order(),
            Some(vec![bottom.id, middle2.id, middle1.id, parent.id])
        );
    }

    #[test]
    fn cycle_has_no_order() {
        let mut graph = DependencyGraph::new();
        graph.add_node(1u32);
        graph.add_node(2u32);
        graph.add_edge(1, 2);
        graph.add_edge(2, 1);
        assert_eq!(graph.get_construction_order(), None);
        assert_eq!(graph.get_destruction_order(), None);
    }

    #[test]
    fn remove_node_removes_its_links() {
        let mut graph = DependencyGraph::new();
        graph.add_node(1u32);
        graph.add_node(2u32);
        graph.add_node(3u32);
        graph.add_edge(1, 2);
        graph.add_edge(2, 3);
        graph.remove_node(2);
        assert_eq!(graph.get_construction_order(), Some(vec![1, 3]));
    }

    /// The name of every node is the one given to the test, as in the C++.
    fn node_name_provider(name: &str) -> impl Fn(u32) -> String + '_ {
        move |_node| name.to_owned()
    }

    /// Whether `name` is a valid DOT identifier: an identifier, a numeral, or a
    /// quoted string. The quoted string may hold anything.
    fn is_valid_dot_id(name: &str) -> bool {
        let bytes = name.as_bytes();
        let is_identifier = |bytes: &[u8]| {
            let Some((&first, rest)) = bytes.split_first() else {
                return false;
            };
            (first.is_ascii_alphabetic() || first == b'_' || first >= 0x80)
                && rest
                    .iter()
                    .all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80)
        };
        let is_numeral = |bytes: &[u8]| {
            let digits = bytes.strip_prefix(b"-").unwrap_or(bytes);
            let all_digits = |d: &[u8]| !d.is_empty() && d.iter().all(u8::is_ascii_digit);
            if let Some(fraction) = digits.strip_prefix(b".") {
                return all_digits(fraction);
            }
            match digits.iter().position(|&c| c == b'.') {
                None => all_digits(digits),
                Some(dot) => {
                    all_digits(&digits[..dot]) && digits[dot + 1..].iter().all(u8::is_ascii_digit)
                }
            }
        };
        let is_quoted = bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"';
        is_identifier(bytes) || is_numeral(bytes) || is_quoted
    }

    /// The name of the node in the graph text: the last line with `->`, before
    /// the arrow.
    fn locate_node_name_in_graph(graphstr: &str) -> &str {
        let mut name = None;
        for line in graphstr.split('\n') {
            let line = line.trim_start_matches([' ', '\t']);
            if let Some(arrow) = line.find("->") {
                name = Some(line[..arrow].trim_end_matches([' ', '\t']));
            }
        }
        name.unwrap_or_default()
    }

    #[test]
    fn dump_as_graphviz_escaping() {
        let names = [
            "namespace::Service",
            "justAlphabeticService",
            "Service_with_underscores",
            "AlphaNumeric123Service",
            "123ServiceStartingWithDigits",
            "service with spaces",
            "ServiceWith\"Quotes",
        ];

        let graph = RefCell::new(DependencyGraph::new());
        let parent = DummyNode::new(&graph, 1);
        let child = DummyNode::new(&graph, 2);
        add_edge(&graph, &parent, &child);

        for name in names {
            let graph_str = graph
                .borrow()
                .dump_as_graphviz("Test", node_name_provider(name));
            let dumped_name = locate_node_name_in_graph(&graph_str);
            assert!(
                is_valid_dot_id(dumped_name),
                "name={name} dumped_name={dumped_name}"
            );
        }
    }

    #[test]
    fn dump_as_graphviz_layout() {
        let mut graph = DependencyGraph::new();
        graph.add_node(1u32);
        graph.add_node(2u32);
        graph.add_edge(1, 2);
        let text = graph.dump_as_graphviz("Top", |node| format!("n{node}"));
        let expected = "digraph {\n  /* Dependencies */\n  \"n2\" -> \"n1\";\n\n  /* Toplevel attachments */\n  \"n1\" -> \"Top\";\n\n  /* Toplevel node */\n  \"Top\" [shape=box];\n}\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn escape_wraps_in_quotes() {
        assert_eq!(escape("a"), "\"a\"");
        assert_eq!(escape(""), "\"\"");
        assert_eq!(escape("a\"b"), "\"a\"b\"");
    }
}
