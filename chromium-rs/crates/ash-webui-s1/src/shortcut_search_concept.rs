// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/shortcut_customization_ui/backend/search/search_concept.{h,cc}`.
//!
//! `mojom::AcceleratorLayoutInfo` and `mojom::AcceleratorInfo` of
//! `ash/public/mojom/accelerator_info.mojom` have no crate yet. The class keeps
//! them as the type parameters `L` and `A`. Only the id needs fields of `L`, so
//! `L` implements [`LayoutInfoKey`].

/// The fields of `mojom::AcceleratorLayoutInfo` that the id is made of.
pub trait LayoutInfoKey {
    /// `static_cast<int>(source)`, the value of `mojom::AcceleratorSource`.
    fn source_number(&self) -> i32;
    /// `action`: the `uint32` action id.
    fn action(&self) -> u32;
}

/// `ash::shortcut_ui::SearchConcept`: a potential search result, 1:1 with a
/// shortcut and all of its accelerators.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchConcept<L, A> {
    /// The unique ID for a SearchConcept, created on construction: the
    /// `AcceleratorLayoutInfo` source, a `-`, and the action id.
    pub id: String,
    /// The shortcut's layout info, which holds the description.
    pub accelerator_layout_info: L,
    /// All accelerator infos of this shortcut.
    pub accelerator_infos: Vec<A>,
}

/// `GetSearchConceptId`: `source-action`.
fn get_search_concept_id(source: i32, action: u32) -> String {
    format!("{source}-{action}")
}

impl<L: LayoutInfoKey, A> SearchConcept<L, A> {
    /// `SearchConcept(accelerator_layout_info, accelerator_infos)`.
    pub fn new(accelerator_layout_info: L, accelerator_infos: Vec<A>) -> Self {
        let id = get_search_concept_id(
            accelerator_layout_info.source_number(),
            accelerator_layout_info.action(),
        );
        Self {
            id,
            accelerator_layout_info,
            accelerator_infos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeLayoutInfo {
        source: i32,
        action: u32,
    }

    impl LayoutInfoKey for FakeLayoutInfo {
        fn source_number(&self) -> i32 {
            self.source
        }
        fn action(&self) -> u32 {
            self.action
        }
    }

    #[test]
    fn id_is_source_and_action() {
        let concept = SearchConcept::new(
            FakeLayoutInfo {
                source: 2,
                action: 17,
            },
            vec!["Ctrl+T"],
        );
        assert_eq!("2-17", concept.id);
        assert_eq!(vec!["Ctrl+T"], concept.accelerator_infos);
        assert_eq!(17, concept.accelerator_layout_info.action);
    }

    #[test]
    fn id_of_zero_source_and_action() {
        let concept: SearchConcept<FakeLayoutInfo, u8> = SearchConcept::new(
            FakeLayoutInfo {
                source: 0,
                action: 0,
            },
            Vec::new(),
        );
        assert_eq!("0-0", concept.id);
        assert!(concept.accelerator_infos.is_empty());
    }
}
