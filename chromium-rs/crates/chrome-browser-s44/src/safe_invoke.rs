// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/frame/safe_invoke/safe_invoke.h`.
//!
//! The C++ chains member-function calls on a pointer that may be null. A step
//! runs only if the pointer is not null, and the chain carries the null on.
//!
//! The Rust form:
//!
//! - A method is a closure. `SafeInvoke(&leaf).Then(&Leaf::Add, 10)` is
//!   `safe_invoke(Some(&mut leaf)).then(|l| l.add(10))`.
//! - The root is an `Option`: [`safe_invoke`] takes `Option<&mut T>`,
//!   [`safe_invoke_const`] takes `Option<&T>`, and [`safe_invoke_weak`] takes a
//!   [`SafeWeak`], which is a weak handle that may have expired.
//! - A step returns `Option<R>`, where `None` means that the pointer was null.
//!   The C++ `std::optional` that wraps a value result is this `Option`, so a
//!   method that already returns an `Option` gives `Option<Option<T>>` and the
//!   caller flattens it.
//! - A step that returns a pointer chains on with [`SafeChain::then_chain`],
//!   [`SafeChain::then_weak`] or [`SafeChain::then_rc`]. The chain does not
//!   know the type of a pointer result, so each kind of pointer has its own
//!   method.
//!
//! The C++ `static_assert`s that a chain cannot be copied or moved are what
//! the Rust ownership gives: [`SafeChain`] has no `Clone` or `Copy`, and each
//! step takes it by value.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `SafeChain<T>` over a mutable pointer.
pub struct SafeChain<'a, T: ?Sized> {
    ptr: Option<&'a mut T>,
}

impl<'a, T: ?Sized> SafeChain<'a, T> {
    /// `Then(fn, args...)` for a method with a value or void result. `None` if
    /// the pointer was null, and the method did not run. A void method returns
    /// `Some(())`.
    pub fn then<R>(self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.ptr.map(f)
    }

    /// `Then(fn, args...)` for a method that returns a pointer or a reference.
    /// The result is chained on. A null result is a null chain.
    pub fn then_chain<U: ?Sized>(
        self,
        f: impl FnOnce(&'a mut T) -> Option<&'a mut U>,
    ) -> SafeChain<'a, U> {
        SafeChain {
            ptr: self.ptr.and_then(f),
        }
    }

    /// `Then(fn, args...)` for a method that returns a `WeakPtr`. The weak
    /// pointer is upgraded now. The result is chained on, and is null if the
    /// object is gone.
    pub fn then_weak<W, U>(self, f: impl FnOnce(&mut T) -> W) -> SafeWeakChain<U>
    where
        W: SafeWeak<U>,
        U: ?Sized,
    {
        SafeWeakChain {
            target: self.ptr.and_then(|ptr| f(ptr).upgrade_target()),
        }
    }

    /// `Then(fn, args...)` for a method that returns a `scoped_refptr`. A null
    /// result is a null chain.
    pub fn then_rc<U>(self, f: impl FnOnce(&mut T) -> Option<Rc<U>>) -> SafeRcChain<U> {
        SafeRcChain {
            target: self.ptr.and_then(f),
        }
    }

    /// `operator bool`: whether the pointer is not null.
    pub fn is_some(&self) -> bool {
        self.ptr.is_some()
    }

    /// `get()`: the raw pointer, or `None` for a null chain.
    pub fn get(self) -> Option<&'a mut T> {
        self.ptr
    }
}

/// `SafeChain` over a shared pointer, for a const method.
pub struct SafeConstChain<'a, T: ?Sized> {
    ptr: Option<&'a T>,
}

impl<'a, T: ?Sized> SafeConstChain<'a, T> {
    /// `Then(fn, args...)` for a const method.
    pub fn then<R>(self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.ptr.map(f)
    }

    /// `Then(fn, args...)` for a const method that returns a pointer or a
    /// reference. The result is chained on. A null result is a null chain.
    pub fn then_chain<U: ?Sized>(
        self,
        f: impl FnOnce(&'a T) -> Option<&'a U>,
    ) -> SafeConstChain<'a, U> {
        SafeConstChain {
            ptr: self.ptr.and_then(f),
        }
    }

    /// `operator bool`.
    pub fn is_some(&self) -> bool {
        self.ptr.is_some()
    }

    /// `get()`: the raw pointer, or `None` for a null chain.
    pub fn get(self) -> Option<&'a T> {
        self.ptr
    }
}

/// A chain over a `WeakPtr`: the object is held while the chain runs.
pub struct SafeWeakChain<U: ?Sized> {
    target: Option<Rc<RefCell<U>>>,
}

impl<U: ?Sized> SafeWeakChain<U> {
    /// `Then(fn, args...)` for a method of the object. `None` if the object is
    /// gone or the weak pointer was invalidated.
    pub fn then<R>(self, f: impl FnOnce(&mut U) -> R) -> Option<R> {
        self.target.map(|target| f(&mut target.borrow_mut()))
    }

    /// `operator bool`.
    pub fn is_some(&self) -> bool {
        self.target.is_some()
    }

    /// `get()`: the object, or `None`.
    pub fn get(self) -> Option<Rc<RefCell<U>>> {
        self.target
    }
}

/// A chain over a `scoped_refptr`.
pub struct SafeRcChain<U: ?Sized> {
    target: Option<Rc<U>>,
}

impl<U: ?Sized> SafeRcChain<U> {
    /// `Then(fn, args...)` for a const method of the object.
    pub fn then<R>(self, f: impl FnOnce(&U) -> R) -> Option<R> {
        self.target.as_deref().map(f)
    }

    /// `operator bool`.
    pub fn is_some(&self) -> bool {
        self.target.is_some()
    }

    /// `get()`: the object, or `None`.
    pub fn get(self) -> Option<Rc<U>> {
        self.target
    }
}

/// A weak pointer: the object it points to, if it is still there and the
/// pointer was not invalidated.
pub trait SafeWeak<U: ?Sized> {
    /// The object, or `None` if the pointer is null, expired or invalidated.
    fn upgrade_target(&self) -> Option<Rc<RefCell<U>>>;
}

impl<U: ?Sized> SafeWeak<U> for Weak<RefCell<U>> {
    fn upgrade_target(&self) -> Option<Rc<RefCell<U>>> {
        self.upgrade()
    }
}

/// `SafeInvoke(ptr)` for a mutable pointer. `None` is a null pointer.
pub fn safe_invoke<T: ?Sized>(ptr: Option<&mut T>) -> SafeChain<'_, T> {
    SafeChain { ptr }
}

/// `SafeInvoke(ptr)` for a shared pointer. `None` is a null pointer.
pub fn safe_invoke_const<T: ?Sized>(ptr: Option<&T>) -> SafeConstChain<'_, T> {
    SafeConstChain { ptr }
}

/// `SafeInvoke(weak_ptr)`: a weak pointer at the root of a chain.
pub fn safe_invoke_weak<U: ?Sized, W: SafeWeak<U>>(weak: &W) -> SafeWeakChain<U> {
    SafeWeakChain {
        target: weak.upgrade_target(),
    }
}

/// `SafeInvoke(rc)`: a `scoped_refptr` at the root of a chain.
pub fn safe_invoke_rc<U: ?Sized>(rc: Option<Rc<U>>) -> SafeRcChain<U> {
    SafeRcChain { target: rc }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::{Deref, DerefMut};

    #[derive(Default)]
    struct MoveOnlyData {
        value: Option<Box<i32>>,
    }

    #[derive(Default)]
    struct OverloadedAddressOf {
        value: i32,
    }

    #[derive(Debug, PartialEq)]
    struct CustomStatusWithHasValue {
        code: i32,
    }

    impl CustomStatusWithHasValue {
        fn has_value(&self) -> bool {
            self.code != 0
        }
    }

    /// `BaseView`: `bool visible = true;`.
    struct BaseView {
        visible: bool,
    }

    impl Default for BaseView {
        fn default() -> Self {
            Self { visible: true }
        }
    }

    impl BaseView {
        fn set_visible(&mut self, v: bool) {
            self.visible = v;
        }
        fn is_visible(&self) -> bool {
            self.visible
        }
    }

    /// `DerivedView : BaseView`: the base methods are reached through `Deref`.
    #[derive(Default)]
    struct DerivedView {
        base: BaseView,
    }

    impl Deref for DerivedView {
        type Target = BaseView;
        fn deref(&self) -> &BaseView {
            &self.base
        }
    }

    impl DerefMut for DerivedView {
        fn deref_mut(&mut self) -> &mut BaseView {
            &mut self.base
        }
    }

    #[derive(Default)]
    struct Leaf {
        value: i32,
    }

    impl Leaf {
        fn increment(&mut self) {
            self.value += 1;
        }
        fn add(&mut self, delta: i32) {
            self.value += delta;
        }
        fn get_value(&self) -> i32 {
            self.value
        }
        fn get_optional_value(&self, return_val: bool) -> Option<i32> {
            return_val.then_some(self.value)
        }
        // C++ overloads `Compute` on const-qualification.
        fn compute(&mut self, x: i32) -> i32 {
            self.value + x
        }
        fn compute_const(&self, x: i32) -> i32 {
            self.value + x * 2
        }
        // C++ overloads `Process` on arity.
        fn process(&self) -> i32 {
            self.value
        }
        fn process_delta(&self, delta: i32) -> i32 {
            self.value + delta
        }
        fn process_delta_mult(&self, delta: i32, mult: i32) -> i32 {
            (self.value + delta) * mult
        }
    }

    struct RefLeaf {
        value: i32,
    }

    impl RefLeaf {
        fn get_value(&self) -> i32 {
            self.value
        }
    }

    /// `WeakLeaf`. `token` is replaced when the weak pointers are invalidated.
    struct WeakLeaf {
        value: i32,
        token: Rc<()>,
    }

    impl WeakLeaf {
        fn add(&mut self, delta: i32) {
            self.value += delta;
        }
        fn get_value(&self) -> i32 {
            self.value
        }
        fn invalidate_weak_ptrs(&mut self) {
            self.token = Rc::new(());
        }
    }

    /// `base::WeakPtr<WeakLeaf>`: valid while the leaf lives and its token is the
    /// one from when the pointer was made.
    #[derive(Clone, Default)]
    struct WeakPtrTo {
        target: Weak<RefCell<WeakLeaf>>,
        token: Weak<()>,
    }

    impl WeakPtrTo {
        fn of(leaf: &Rc<RefCell<WeakLeaf>>) -> Self {
            Self {
                target: Rc::downgrade(leaf),
                token: Rc::downgrade(&leaf.borrow().token),
            }
        }
    }

    impl SafeWeak<WeakLeaf> for WeakPtrTo {
        fn upgrade_target(&self) -> Option<Rc<RefCell<WeakLeaf>>> {
            // The pointer is valid only while its token is still alive.
            self.token.upgrade()?;
            let target = self.target.upgrade()?;
            let same_token = Rc::ptr_eq(&self.token.upgrade()?, &target.borrow().token);
            same_token.then_some(target)
        }
    }

    struct Branch {
        leaf: Box<Leaf>,
        weak_leaf: Option<Rc<RefCell<WeakLeaf>>>,
        stored_weak_leaf: WeakPtrTo,
        ref_leaf: Rc<RefLeaf>,
        move_only: MoveOnlyData,
        overloaded_addr: OverloadedAddressOf,
        branch_id: i32,
    }

    impl Default for Branch {
        fn default() -> Self {
            Self {
                leaf: Box::default(),
                weak_leaf: Some(Rc::new(RefCell::new(WeakLeaf {
                    value: 0,
                    token: Rc::new(()),
                }))),
                stored_weak_leaf: WeakPtrTo::default(),
                ref_leaf: Rc::new(RefLeaf { value: 100 }),
                move_only: MoveOnlyData::default(),
                overloaded_addr: OverloadedAddressOf { value: 42 },
                branch_id: 10,
            }
        }
    }

    impl Branch {
        fn get_leaf(&mut self) -> Option<&mut Leaf> {
            Some(self.leaf.as_mut())
        }
        fn get_weak_leaf(&self) -> WeakPtrTo {
            match &self.weak_leaf {
                Some(leaf) => WeakPtrTo::of(leaf),
                None => WeakPtrTo::default(),
            }
        }
        fn get_null_weak_leaf(&self) -> WeakPtrTo {
            WeakPtrTo::default()
        }
        fn get_stored_weak_leaf(&self) -> WeakPtrTo {
            self.stored_weak_leaf.clone()
        }
        fn get_ref_leaf(&self) -> Option<Rc<RefLeaf>> {
            Some(Rc::clone(&self.ref_leaf))
        }
        fn get_null_ref_leaf(&self) -> Option<Rc<RefLeaf>> {
            None
        }
        fn get_move_only(&mut self) -> &mut MoveOnlyData {
            &mut self.move_only
        }
        fn get_overloaded_addr(&mut self) -> &mut OverloadedAddressOf {
            &mut self.overloaded_addr
        }
        fn get_const_leaf(&self) -> Option<&Leaf> {
            Some(self.leaf.as_ref())
        }
        fn get_branch_id(&self) -> i32 {
            self.branch_id
        }
        fn multiply_branch_id(&self, factor: i32) -> i32 {
            self.branch_id * factor
        }
    }

    struct Tree {
        branch: Option<Box<Branch>>,
        branch_member: Branch,
    }

    impl Default for Tree {
        fn default() -> Self {
            Self {
                branch: Some(Box::new(Branch::default())),
                branch_member: Branch::default(),
            }
        }
    }

    impl Tree {
        fn get_branch(&mut self) -> Option<&mut Branch> {
            self.branch.as_deref_mut()
        }
        fn get_null_branch(&mut self) -> Option<&mut Branch> {
            None
        }
        fn get_branch_ref(&mut self) -> &mut Branch {
            &mut self.branch_member
        }
    }

    fn free_get_leaf(b: Option<&mut Branch>) -> Option<&mut Leaf> {
        b.and_then(|b| b.get_leaf())
    }

    fn free_compute_score(l: &mut Leaf, multiplier: i32) -> i32 {
        l.value * multiplier
    }

    fn free_compute(b: &Branch) -> i32 {
        b.branch_id + 10
    }

    fn free_compute_offset(b: &Branch, offset: i32) -> i32 {
        b.branch_id + offset
    }

    fn leaf_doubler(l: &mut Leaf) {
        l.value *= 2;
    }

    #[test]
    fn without_args_void_return() {
        let mut leaf = Leaf { value: 10 };
        safe_invoke(Some(&mut leaf)).then(|l| l.increment());
        assert_eq!(leaf.value, 11);
        safe_invoke::<Leaf>(None).then(|l| l.increment());
    }

    #[test]
    fn without_args_pointer_return() {
        let mut branch = Branch::default();
        branch.leaf.value = 42;
        let leaf = safe_invoke(Some(&mut branch))
            .then_chain(|b| b.get_leaf())
            .get();
        let leaf = leaf.expect("the leaf is not null");
        assert_eq!(leaf.value, 42);
        let null_leaf = safe_invoke::<Branch>(None)
            .then_chain(|b| b.get_leaf())
            .get();
        assert!(null_leaf.is_none());
    }

    #[test]
    fn without_args_value_return() {
        let mut leaf = Leaf { value: 99 };
        let val = safe_invoke(Some(&mut leaf)).then(|l| l.get_value());
        assert_eq!(val, Some(99));
        let null_val = safe_invoke::<Leaf>(None).then(|l| l.get_value());
        assert_eq!(null_val, None);
    }

    #[test]
    fn with_args_void_return() {
        let mut leaf = Leaf { value: 5 };
        safe_invoke(Some(&mut leaf)).then(|l| l.add(10));
        assert_eq!(leaf.value, 15);
        safe_invoke::<Leaf>(None).then(|l| l.add(10));
    }

    #[test]
    fn with_args_value_return() {
        let mut branch = Branch {
            branch_id: 7,
            ..Branch::default()
        };
        let multiplied = safe_invoke(Some(&mut branch)).then(|b| b.multiply_branch_id(6));
        assert_eq!(multiplied, Some(42));
        let null_multiplied = safe_invoke::<Branch>(None).then(|b| b.multiply_branch_id(6));
        assert_eq!(null_multiplied, None);
    }

    #[test]
    fn subclass_inheritance_dispatch() {
        let mut derived = DerivedView::default();
        assert!(derived.is_visible());
        safe_invoke(Some(&mut derived)).then(|d| d.set_visible(false));
        assert!(!derived.base.visible);
        let vis = safe_invoke(Some(&mut derived)).then(|d| d.is_visible());
        assert_eq!(vis, Some(false));
        safe_invoke::<DerivedView>(None).then(|d| d.set_visible(true));
        let null_vis = safe_invoke::<DerivedView>(None).then(|d| d.is_visible());
        assert_eq!(null_vis, None);
    }

    #[test]
    fn reference_return_wraps_in_safe_chain_and_allows_chaining() {
        let mut tree = Tree::default();
        tree.branch_member.branch_id = 88;
        let id = safe_invoke(Some(&mut tree))
            .then_chain(|t| Some(t.get_branch_ref()))
            .then(|b| b.get_branch_id())
            .unwrap_or(-1);
        assert_eq!(id, 88);
    }

    #[test]
    fn move_only_type_reference_return() {
        let mut branch = Branch::default();
        branch.move_only.value = Some(Box::new(123));
        let data = safe_invoke(Some(&mut branch))
            .then_chain(|b| Some(b.get_move_only()))
            .get()
            .expect("the data is not null");
        let value = data.value.as_deref().copied();
        assert_eq!(value, Some(123));
    }

    #[test]
    fn overloaded_address_of_operator_safety() {
        let mut branch = Branch::default();
        branch.overloaded_addr.value = 999;
        let addr_obj = safe_invoke(Some(&mut branch))
            .then_chain(|b| Some(b.get_overloaded_addr()))
            .get()
            .expect("the object is not null");
        assert_eq!(addr_obj.value, 999);
    }

    #[test]
    fn free_function_navigation() {
        let mut branch = Branch::default();
        branch.leaf.value = 50;
        let score = safe_invoke(Some(&mut branch))
            .then_chain(|b| free_get_leaf(Some(b)))
            .then(|l| free_compute_score(l, 3))
            .unwrap_or(0);
        assert_eq!(score, 150);
    }

    #[test]
    fn functor_callable() {
        let mut leaf = Leaf { value: 21 };
        safe_invoke(Some(&mut leaf)).then(leaf_doubler);
        assert_eq!(leaf.value, 42);
    }

    #[test]
    fn repeating_callback() {
        let mut leaf = Leaf { value: 100 };
        // `base::BindRepeating`: the callable can run more than once.
        let callback = |l: &mut Leaf, delta: i32| l.add(delta);
        safe_invoke(Some(&mut leaf)).then(|l| callback(l, 25));
        assert_eq!(leaf.value, 125);
    }

    #[test]
    fn once_callback() {
        let mut leaf = Leaf { value: 200 };
        // `base::BindOnce`: the callable runs once.
        let once_callback = move |l: &mut Leaf, delta: i32| l.add(delta);
        safe_invoke(Some(&mut leaf)).then(|l| once_callback(l, 50));
        assert_eq!(leaf.value, 250);
    }

    #[test]
    fn pointer_lambda_callable_dispatch() {
        let mut leaf = Leaf { value: 10 };
        let mut executed = false;
        safe_invoke(Some(&mut leaf)).then(|_| executed = true);
        assert!(executed);
        executed = false;
        safe_invoke::<Leaf>(None).then(|_| executed = true);
        assert!(!executed);
    }

    #[test]
    fn multi_step_chain_pointer_return() {
        let mut tree = Tree::default();
        tree.branch.as_mut().expect("a branch").leaf.value = 77;
        let final_val = safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.get_value())
            .unwrap_or(-1);
        assert_eq!(final_val, 77);
        // Short-circuiting with middle null.
        tree.branch = None;
        let null_val = safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.get_value())
            .unwrap_or(-1);
        assert_eq!(null_val, -1);
    }

    #[test]
    fn multi_step_chain_void_method() {
        let mut tree = Tree::default();
        tree.branch.as_mut().expect("a branch").leaf.value = 10;
        safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.add(5));
        assert_eq!(tree.branch.as_ref().expect("a branch").leaf.value, 15);
        tree.branch = None;
        safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.add(5));
    }

    #[test]
    fn smart_pointers_and_raw_ptr() {
        // `std::unique_ptr<Tree>`: the root is the object that the box owns.
        let mut tree_unique = Box::new(Tree::default());
        tree_unique.branch.as_mut().expect("a branch").leaf.value = 30;
        let val1 = safe_invoke(Some(tree_unique.as_mut()))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.get_value())
            .unwrap_or(0);
        assert_eq!(val1, 30);
        // `raw_ptr<Tree>` to the same object, after the first chain has ended.
        let val2 = safe_invoke(Some(&mut *tree_unique))
            .then_chain(|t| t.get_branch())
            .then_chain(|b| b.get_leaf())
            .then(|l| l.get_value())
            .unwrap_or(0);
        assert_eq!(val2, 30);
    }

    #[test]
    fn intermediate_weak_ptr_chaining() {
        let mut branch = Branch::default();
        let weak_leaf = branch.weak_leaf.clone().expect("a weak leaf");
        weak_leaf.borrow_mut().value = 55;
        let val = safe_invoke(Some(&mut branch))
            .then_weak(|b| b.get_weak_leaf())
            .then(|l| l.get_value());
        assert_eq!(val, Some(55));
        // Calling a modifying void method through a WeakPtr.
        safe_invoke(Some(&mut branch))
            .then_weak(|b| b.get_weak_leaf())
            .then(|l| l.add(10));
        assert_eq!(weak_leaf.borrow().value, 65);
        // Extracting the object with `.get()`.
        let raw_leaf = safe_invoke(Some(&mut branch))
            .then_weak(|b| b.get_weak_leaf())
            .get()
            .expect("the leaf is alive");
        assert!(Rc::ptr_eq(&raw_leaf, &weak_leaf));
    }

    #[test]
    fn intermediate_weak_ptr_invalidated_and_null() {
        let mut branch = Branch::default();
        let weak_leaf = branch.weak_leaf.clone().expect("a weak leaf");
        weak_leaf.borrow_mut().value = 88;
        branch.stored_weak_leaf = WeakPtrTo::of(&weak_leaf);
        // Invalidate the weak pointer.
        weak_leaf.borrow_mut().invalidate_weak_ptrs();
        let val = safe_invoke(Some(&mut branch))
            .then(|b| b.get_stored_weak_leaf())
            .and_then(|w| safe_invoke_weak(&w).then(|l| l.get_value()));
        assert_eq!(val, None);
        // Also when the pointee object is destroyed.
        branch.stored_weak_leaf = WeakPtrTo::of(&weak_leaf);
        drop(weak_leaf);
        branch.weak_leaf = None;
        let destroyed_val = safe_invoke_weak(&branch.stored_weak_leaf).then(|l| l.get_value());
        assert_eq!(destroyed_val, None);
        // A method that returns an explicitly null WeakPtr.
        let null_val = safe_invoke(Some(&mut branch))
            .then_weak(|b| b.get_null_weak_leaf())
            .then(|l| l.get_value());
        assert_eq!(null_val, None);
        // A chain that starts from a null branch.
        let null_branch_val = safe_invoke::<Branch>(None)
            .then_weak(|b| b.get_weak_leaf())
            .then(|l| l.get_value());
        assert_eq!(null_branch_val, None);
    }

    #[test]
    fn safe_invoke_with_invalid_weak_ptr_root() {
        let leaf = Rc::new(RefCell::new(WeakLeaf {
            value: 42,
            token: Rc::new(()),
        }));
        let weak_ptr = WeakPtrTo::of(&leaf);
        leaf.borrow_mut().invalidate_weak_ptrs();
        // An invalidated WeakPtr at the root short-circuits without a crash.
        let val = safe_invoke_weak(&weak_ptr).then(|l| l.get_value());
        assert_eq!(val, None);
    }

    #[test]
    fn intermediate_scoped_refptr_chaining() {
        let mut branch = Branch {
            ref_leaf: Rc::new(RefLeaf { value: 70 }),
            ..Branch::default()
        };
        // Value return.
        let val = safe_invoke(Some(&mut branch))
            .then_rc(|b| b.get_ref_leaf())
            .then(|r| r.get_value());
        assert_eq!(val, Some(70));
        // Reference return, of a `const scoped_refptr<T>&`.
        let const_ref_val = safe_invoke(Some(&mut branch))
            .then_rc(|b| b.get_ref_leaf())
            .then(|r| r.get_value());
        assert_eq!(const_ref_val, Some(70));
        // Extracting the object with `.get()`.
        let raw_ref = safe_invoke(Some(&mut branch))
            .then_rc(|b| b.get_ref_leaf())
            .get()
            .expect("the object is not null");
        assert!(Rc::ptr_eq(&raw_ref, &branch.ref_leaf));
    }

    #[test]
    fn intermediate_scoped_refptr_null() {
        let mut branch = Branch::default();
        // A method that returns a null scoped_refptr.
        let null_val = safe_invoke(Some(&mut branch))
            .then_rc(|b| b.get_null_ref_leaf())
            .then(|r| r.get_value());
        assert_eq!(null_val, None);
        // A chain that starts from a null branch.
        let null_branch_val = safe_invoke::<Branch>(None)
            .then_rc(|b| b.get_ref_leaf())
            .then(|r| r.get_value());
        assert_eq!(null_branch_val, None);
    }

    #[test]
    fn contextual_boolean_conversion() {
        let mut tree = Tree::default();
        assert!(safe_invoke(Some(&mut tree)).is_some());
        assert!(!safe_invoke::<Tree>(None).is_some());
        assert!(safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_branch())
            .is_some());
        assert!(!safe_invoke(Some(&mut tree))
            .then_chain(|t| t.get_null_branch())
            .is_some());
    }

    #[test]
    fn no_double_wrapping_optional() {
        let mut leaf = Leaf { value: 42 };
        let val = safe_invoke(Some(&mut leaf))
            .then(|l| l.get_optional_value(true))
            .flatten();
        assert_eq!(val, Some(42));
        let none = safe_invoke(Some(&mut leaf))
            .then(|l| l.get_optional_value(false))
            .flatten();
        assert_eq!(none, None);
    }

    #[test]
    fn overload_member_function_non_const() {
        let mut leaf = Leaf { value: 100 };
        let result = safe_invoke(Some(&mut leaf)).then(|l| l.compute(5));
        assert_eq!(result, Some(105));
    }

    #[test]
    fn const_overload_member_function() {
        let leaf = Leaf { value: 100 };
        let result = safe_invoke_const(Some(&leaf)).then(|l| l.compute_const(5));
        assert_eq!(result, Some(110));
    }

    #[test]
    fn const_root_chains_pointer_results() {
        let branch = Branch::default();
        let value = safe_invoke_const(Some(&branch))
            .then_chain(|b| b.get_const_leaf())
            .then(|l| l.get_value());
        assert_eq!(value, Some(0));
        let null_value = safe_invoke_const::<Branch>(None)
            .then_chain(|b| b.get_const_leaf())
            .then(|l| l.get_value());
        assert_eq!(null_value, None);
        let leaf = safe_invoke_const(Some(&branch))
            .then_chain(|b| b.get_const_leaf())
            .get();
        assert!(leaf.is_some());
    }

    #[test]
    fn overload_member_function_arity() {
        let mut leaf = Leaf { value: 20 };
        let res0 = safe_invoke(Some(&mut leaf)).then(|l| l.process());
        assert_eq!(res0, Some(20));
        let res1 = safe_invoke(Some(&mut leaf)).then(|l| l.process_delta(10));
        assert_eq!(res1, Some(30));
        let res2 = safe_invoke(Some(&mut leaf)).then(|l| l.process_delta_mult(10, 3));
        assert_eq!(res2, Some(90));
    }

    #[test]
    fn overload_free_function() {
        let mut branch = Branch {
            branch_id: 5,
            ..Branch::default()
        };
        let res1 = safe_invoke(Some(&mut branch)).then(|b| free_compute(b));
        assert_eq!(res1, Some(15));
        let res2 = safe_invoke(Some(&mut branch)).then(|b| free_compute_offset(b, 20));
        assert_eq!(res2, Some(25));
    }

    #[test]
    fn non_optional_type_with_has_value_method() {
        let mut branch = Branch {
            branch_id: 42,
            ..Branch::default()
        };
        let res =
            safe_invoke(Some(&mut branch)).then(|b| CustomStatusWithHasValue { code: b.branch_id });
        assert_eq!(res, Some(CustomStatusWithHasValue { code: 42 }));
        assert_eq!(
            res.as_ref().map(CustomStatusWithHasValue::has_value),
            Some(true)
        );
        let null_res =
            safe_invoke::<Branch>(None).then(|b| CustomStatusWithHasValue { code: b.branch_id });
        assert_eq!(null_res, None);
    }

    /// The C++ `static_assert`s that `SafeChain` is not copyable or movable are
    /// given by the Rust types: a chain has no `Clone` or `Copy`, and `then`
    /// takes it by value, so it can be used once. This test is a chain on a
    /// temporary, which works as in the C++.
    #[test]
    fn rvalue_qualification_safety() {
        let mut leaf = Leaf { value: 10 };
        // Chaining works on a temporary.
        assert_eq!(
            safe_invoke(Some(&mut leaf))
                .then(|l| l.get_value())
                .unwrap_or(-1),
            10
        );
        safe_invoke(Some(&mut leaf)).then(|l| l.increment());
        let same = safe_invoke(Some(&mut leaf)).get().expect("not null");
        assert_eq!(same.value, 11);
        let same_ptr: *const Leaf = same;
        assert!(std::ptr::eq(same_ptr, &leaf));
    }
}
