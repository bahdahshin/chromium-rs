// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/dom/rare_data_update.h`.
//!
//! `RareDataUpdate<T>` is a short-lived handle to a field of `NodeRareData` and
//! the `NodeRareData` itself. It is made by `NodeRareData` and consumed by its
//! `RefreshNode` functions. Those call `Node::SetRareData`, which is the one call
//! that the port takes as the trait [`SetRareData`]. The handle is move-only, as
//! in C++, and the copy is not there.
//!
//! The C++ conversion from `RareDataUpdate<U>` with `U` derived from `T` is
//! [`RareDataUpdate::upcast`]. Rust has no inheritance, so the derived type
//! implements `AsMut<T>` for its base, and the conversion uses that.

/// `Node::SetRareData(base::PassKey<...>, NodeRareData*)`: the call that
/// `RefreshNode` and `RefreshNodeAndUnwrap` make on the node. The node keeps the
/// rare data of the update.
pub trait SetRareData<R: ?Sized> {
    fn set_rare_data(&mut self, rare_data: &mut R);
}

/// A handle to `field` of `rare_data`, for the update of the node that owns
/// them. Moving it does not copy anything.
#[derive(Debug)]
pub struct RareDataUpdate<'a, T, R: ?Sized> {
    field: &'a mut T,
    rare_data: &'a mut R,
}

impl<'a, T, R: ?Sized> RareDataUpdate<'a, T, R> {
    /// `RareDataUpdate(base::PassKey<NodeRareData>, T& field, NodeRareData*)`.
    pub fn new(field: &'a mut T, rare_data: &'a mut R) -> Self {
        Self { field, rare_data }
    }

    /// The field that the update holds.
    pub fn field_mut(&mut self) -> &mut T {
        self.field
    }

    /// `RareDataUpdate<T>::RefreshNodeAndUnwrap(Node&) &&`. Consumes the update,
    /// sets the rare data of `node`, and returns the field.
    pub fn refresh_node_and_unwrap<N: SetRareData<R>>(self, node: &mut N) -> &'a mut T {
        let RareDataUpdate { field, rare_data } = self;
        node.set_rare_data(rare_data);
        field
    }

    /// The `NodeRareData` that the update holds.
    pub fn rare_data_mut(&mut self) -> &mut R {
        self.rare_data
    }
}

impl<'a, U, R: ?Sized> RareDataUpdate<'a, U, R> {
    /// `RareDataUpdate<T>::RareDataUpdate(RareDataUpdate<U>&&)`, where `U` derives
    /// from `T`. The field is seen as its base `T`, through `AsMut<T>`. The
    /// handle is moved, and nothing is copied.
    pub fn upcast<T>(self) -> RareDataUpdate<'a, T, R>
    where
        U: AsMut<T>,
    {
        let RareDataUpdate { field, rare_data } = self;
        RareDataUpdate {
            field: field.as_mut(),
            rare_data,
        }
    }
}

/// `RareDataUpdate<void>`: an update with no field, only the `NodeRareData`.
#[derive(Debug)]
pub struct RareDataUpdateVoid<'a, R: ?Sized> {
    rare_data: &'a mut R,
}

impl<'a, R: ?Sized> RareDataUpdateVoid<'a, R> {
    /// `explicit RareDataUpdate(NodeRareData*)`, which `NodeRareData` calls.
    pub fn new(rare_data: &'a mut R) -> Self {
        Self { rare_data }
    }

    /// The `NodeRareData` that the update holds.
    pub fn rare_data_mut(&mut self) -> &mut R {
        self.rare_data
    }

    /// `RareDataUpdate<void>::RefreshNode(Node&) &&`. Consumes the update and
    /// sets the rare data of `node`.
    pub fn refresh_node<N: SetRareData<R>>(self, node: &mut N) {
        node.set_rare_data(self.rare_data);
    }

    /// `RareDataUpdate<void>::RareDataUpdate(RareDataUpdate&&)`, the move
    /// constructor. A Rust move hands over the value itself, so this returns
    /// `other` unchanged, with its `NodeRareData`.
    pub fn move_from(other: Self) -> Self {
        other
    }
}

/// `RareDataUpdate<void>(RareDataUpdate<T>&&)`: the update keeps the
/// `NodeRareData` and drops the field.
impl<'a, T, R: ?Sized> From<RareDataUpdate<'a, T, R>> for RareDataUpdateVoid<'a, R> {
    fn from(other: RareDataUpdate<'a, T, R>) -> Self {
        Self {
            rare_data: other.rare_data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct Rare {
        counter: u32,
    }

    /// A node that records the counter of the rare data it is given.
    #[derive(Default)]
    struct FakeNode {
        counters_set: Vec<u32>,
    }

    impl SetRareData<Rare> for FakeNode {
        fn set_rare_data(&mut self, rare_data: &mut Rare) {
            self.counters_set.push(rare_data.counter);
        }
    }

    #[test]
    fn refresh_node_and_unwrap_sets_the_node_and_returns_the_field() {
        let mut rare = Rare { counter: 7 };
        let mut field: u32 = 5;
        let mut node = FakeNode::default();
        let update = RareDataUpdate::new(&mut field, &mut rare);
        let unwrapped = update.refresh_node_and_unwrap(&mut node);
        *unwrapped += 1;
        assert_eq!(node.counters_set, vec![7]);
        assert_eq!(field, 6);
    }

    #[test]
    fn refresh_node_sets_the_node_for_a_void_update() {
        let mut rare = Rare { counter: 2 };
        let mut node = FakeNode::default();
        RareDataUpdateVoid::new(&mut rare).refresh_node(&mut node);
        assert_eq!(node.counters_set, vec![2]);
    }

    #[test]
    fn update_hands_back_the_field_and_the_rare_data() {
        let mut rare = Rare::default();
        let mut field: u32 = 5;
        {
            let update = RareDataUpdate::new(&mut field, &mut rare);
            *update.field += 1;
            update.rare_data.counter += 10;
        }
        assert_eq!(field, 6);
        assert_eq!(rare.counter, 10);
    }

    /// A derived field type, whose base is `Base`.
    #[derive(Debug, Default)]
    struct Base {
        counter: u32,
    }

    #[derive(Debug, Default)]
    struct Derived {
        base: Base,
        extra: u8,
    }

    impl AsMut<Base> for Derived {
        fn as_mut(&mut self) -> &mut Base {
            &mut self.base
        }
    }

    #[test]
    fn upcast_gives_the_base_field_of_a_derived_update() {
        let mut rare = Rare::default();
        let mut derived = Derived {
            base: Base { counter: 4 },
            extra: 9,
        };
        let update = RareDataUpdate::new(&mut derived, &mut rare);
        let base_update: RareDataUpdate<'_, Base, Rare> = update.upcast();
        base_update.field.counter += 1;
        assert_eq!(derived.base.counter, 5);
        assert_eq!(derived.extra, 9);
        assert_eq!(rare.counter, 0);
    }

    #[test]
    fn void_update_keeps_the_rare_data_from_a_field_update() {
        let mut rare = Rare::default();
        let mut field: u32 = 1;
        let update = RareDataUpdate::new(&mut field, &mut rare);
        let void_update: RareDataUpdateVoid<'_, Rare> = update.into();
        void_update.rare_data.counter = 3;
        let direct = RareDataUpdateVoid::new(&mut rare);
        assert_eq!(direct.rare_data.counter, 3);
    }

    #[test]
    fn move_keeps_the_rare_data_and_the_refresh_reaches_the_node() {
        let mut rare = Rare { counter: 8 };
        let moved = RareDataUpdateVoid::move_from(RareDataUpdateVoid::new(&mut rare));
        let mut node = FakeNode::default();
        moved.refresh_node(&mut node);
        assert_eq!(node.counters_set, vec![8]);
    }
}
