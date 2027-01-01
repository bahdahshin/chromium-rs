// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/serialize_host_descriptions.{h,cc}`.
//!
//! The C++ keeps pointers into a list of representations and walks them. Here
//! the representations stay in one `Vec` and the links are indices into it.
//! Each representation is moved out when it is serialized, as in the C++.

use std::collections::{HashMap, HashSet};

use chromium_base::value::{List, Value};

/// A DevTools agent host description to be serialized by
/// [`serialize_host_descriptions`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostDescriptionNode {
    pub name: String,
    pub parent_name: String,
    pub representation: Value,
}

/// A node of the walk: the index of a representation, the next child to visit
/// and the serialized children so far.
struct Frame {
    index: usize,
    next: usize,
    list: List,
}

/// Serializes the representation at `root`, and the ones below it, the same way
/// as the C++ `Serialize`. The walk uses an explicit stack, so the depth of the
/// input does not decide the stack size.
///
/// A node that is its own ancestor is not entered a second time.
fn serialize(
    child_key: &str,
    root: usize,
    children: &HashMap<usize, Vec<usize>>,
    representations: &mut [Value],
) -> Value {
    let mut on_path: HashSet<usize> = HashSet::new();
    on_path.insert(root);
    let mut stack = vec![Frame {
        index: root,
        next: 0,
        list: List::new(),
    }];
    let mut returned: Option<Value> = None;
    while let Some(top) = stack.last_mut() {
        if let Some(value) = returned.take() {
            top.list.push(value);
        }
        let child = children
            .get(&top.index)
            .and_then(|kids| kids.get(top.next))
            .copied();
        if let Some(child) = child {
            top.next += 1;
            if on_path.insert(child) {
                stack.push(Frame {
                    index: child,
                    next: 0,
                    list: List::new(),
                });
            }
            continue;
        }
        let Some(frame) = stack.pop() else {
            break;
        };
        on_path.remove(&frame.index);
        let mut value = match representations.get_mut(frame.index) {
            Some(slot) => std::mem::take(slot),
            None => Value::Null,
        };
        if !frame.list.is_empty() {
            if let Value::Dict(dict) = &mut value {
                dict.insert(child_key.to_owned(), Value::List(frame.list));
            }
        }
        returned = Some(value);
    }
    returned.unwrap_or_default()
}

/// Takes a list of host descriptions and returns one representation for each
/// host that has no parent, with the representations of its descendants put in
/// a list under `child_key` in each parent's dictionary.
///
/// If several hosts have the same name, only the first of them is used. A host
/// whose parent name is not in the list is a root.
///
/// The roots come in the order of the input. The C++ walks them in the order of
/// a set of pointers, which is not defined.
pub fn serialize_host_descriptions(hosts: Vec<HostDescriptionNode>, child_key: &str) -> List {
    let mut names = Vec::with_capacity(hosts.len());
    let mut parent_names = Vec::with_capacity(hosts.len());
    let mut representations = Vec::with_capacity(hosts.len());
    for host in hosts {
        names.push(host.name);
        parent_names.push(host.parent_name);
        representations.push(host.representation);
    }

    // The first node with a given name is the one that the links refer to.
    let mut name_to_index: HashMap<&str, usize> = HashMap::new();
    for (index, name) in names.iter().enumerate() {
        name_to_index.entry(name.as_str()).or_insert(index);
    }

    let mut roots: Vec<usize> = Vec::new();
    let mut root_set: HashSet<usize> = HashSet::new();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, name) in names.iter().enumerate() {
        let Some(&node) = name_to_index.get(name.as_str()) else {
            continue;
        };
        let parent = match parent_names.get(index) {
            Some(parent) if !parent.is_empty() => name_to_index.get(parent.as_str()).copied(),
            _ => None,
        };
        match parent {
            Some(parent) => children.entry(parent).or_default().push(node),
            None => {
                if root_set.insert(node) {
                    roots.push(node);
                }
            }
        }
    }

    let mut result = List::with_capacity(roots.len());
    for root in roots {
        result.push(serialize(child_key, root, &children, &mut representations));
    }
    result
}
