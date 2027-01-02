// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::serialize_host_descriptions::*;
use chromium_base::value::{Dict, List, Value};

fn node_with_label(name: &str, label: i32) -> HostDescriptionNode {
    let mut dict = Dict::new();
    dict.insert("label".to_owned(), Value::Int(label));
    HostDescriptionNode {
        name: name.to_owned(),
        parent_name: String::new(),
        representation: Value::Dict(dict),
    }
}

fn label_of(value: &Value) -> Option<i32> {
    value.as_dict()?.get("label").and_then(|v| match v {
        Value::Int(n) => Some(*n),
        _ => None,
    })
}

fn children_of(value: &Value) -> Option<&List> {
    value.as_dict()?.get("children")?.as_list()
}

/// Returns the labels of a list, sorted.
fn sorted_labels(list: &List) -> Vec<i32> {
    let mut labels: Vec<i32> = list.iter().filter_map(label_of).collect();
    labels.sort_unstable();
    labels
}

#[test]
fn empty() {
    let result = serialize_host_descriptions(Vec::new(), "123");
    assert!(result.is_empty());
}

#[test]
fn stubs() {
    let nodes = vec![
        node_with_label("1", 1),
        node_with_label("2", 2),
        node_with_label("3", 3),
    ];
    let result = serialize_host_descriptions(nodes, "children");
    assert_eq!(3, result.len());
    assert_eq!(vec![1, 2, 3], sorted_labels(&result));
    for value in &result {
        assert!(children_of(value).is_none());
    }
}

#[test]
fn same_names() {
    let nodes = vec![
        node_with_label("A", 1),
        node_with_label("A", 2),
        node_with_label("A", 3),
        node_with_label("B", 4),
        node_with_label("C", 5),
    ];
    let result = serialize_host_descriptions(nodes, "children");
    // Only the first node called "A", and both nodes "B" and "C" are returned.
    assert_eq!(vec![1, 4, 5], sorted_labels(&result));
    for value in &result {
        assert!(children_of(value).is_none());
    }
}

/// Test serializing a small forest, of this structure:
/// 5 -- 2 -- 4
/// 0 -- 6
///   \ 1
///   \ 3
#[test]
fn forest() {
    let names = ["0", "1", "2", "3", "4", "5", "6"];
    let mut nodes: Vec<HostDescriptionNode> = names
        .iter()
        .enumerate()
        .map(|(i, name)| node_with_label(name, i as i32))
        .collect();
    nodes[2].parent_name = "5".to_owned();
    nodes[4].parent_name = "2".to_owned();
    nodes[6].parent_name = "0".to_owned();
    nodes[1].parent_name = "0".to_owned();
    nodes[3].parent_name = "0".to_owned();

    let result = serialize_host_descriptions(nodes, "children");
    assert_eq!(2, result.len());
    let node0 = result
        .iter()
        .find(|v| label_of(v) == Some(0))
        .expect("root 0");
    let node5 = result
        .iter()
        .find(|v| label_of(v) == Some(5))
        .expect("root 5");

    let children0 = children_of(node0).expect("children of 0");
    assert_eq!(vec![1, 3, 6], sorted_labels(children0));
    // `EmptyNode(1)`, `EmptyNode(3)` and `EmptyNode(6)`: no children of their own.
    for child in children0 {
        assert!(children_of(child).is_none());
    }
    let children5 = children_of(node5).expect("children of 5");
    assert_eq!(vec![2], sorted_labels(children5));
    let children2 = children_of(&children5[0]).expect("children of 2");
    assert_eq!(vec![4], sorted_labels(children2));
    assert!(children_of(&children2[0]).is_none());
}

#[test]
fn name_that_is_not_in_the_list_makes_a_root() {
    let mut orphan = node_with_label("x", 7);
    orphan.parent_name = "missing".to_owned();
    let result = serialize_host_descriptions(vec![orphan], "children");
    assert_eq!(vec![7], sorted_labels(&result));
}
