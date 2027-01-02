// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/bpf_dsl_impl.h`: the two interfaces of the
//! expressions of the BPF policy language, which a policy compiler turns into
//! a BPF program.
//!
//! The C++ class `PolicyCompiler` is not in any crate. It is a type parameter
//! `PC` of the two traits, and the methods take `&mut PC` where the C++ takes a
//! `PolicyCompiler*`. The C++ protected constructors and destructors have no
//! counterpart: the traits are implemented by the expression types.
//!
//! The default bodies of [`ResultExprImpl`] are the ones that
//! `sandbox/linux/bpf_dsl/bpf_dsl.cc` gives to the three virtual methods.

use crate::codegen::Node;

/// `internal::BoolExprImpl`: a boolean expression of a policy.
pub trait BoolExprImpl<PC: ?Sized> {
    /// `Compile`: uses `pc` to emit a node that continues to `then_node` when
    /// the expression is true, and to `else_node` when it is false.
    fn compile(&self, pc: &mut PC, then_node: Node, else_node: Node) -> Node;
}

/// `internal::ResultExprImpl`: a result expression of a policy, such as
/// "allow" or "trap".
pub trait ResultExprImpl<PC: ?Sized> {
    /// `Compile`: uses `pc` to emit a node that executes the result.
    fn compile(&self, pc: &mut PC) -> Node;

    /// `HasUnsafeTraps`: whether the result is, or contains, an unsafe trap.
    /// The default is `false`.
    fn has_unsafe_traps(&self) -> bool {
        false
    }

    /// `IsAllow`: whether the result is an "allow" result. The default is
    /// `false`.
    fn is_allow(&self) -> bool {
        false
    }

    /// `IsDeny`: whether the result is a "deny" result. The default is `false`.
    fn is_deny(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A policy compiler that records the nodes that it is asked to emit. It
    /// returns the number of nodes emitted so far, as the node id.
    #[derive(Default)]
    struct FakeCompiler {
        emitted: Vec<&'static str>,
    }

    impl FakeCompiler {
        fn emit(&mut self, what: &'static str) -> Node {
            self.emitted.push(what);
            self.emitted.len() - 1
        }
    }

    /// A boolean expression that always emits a `test` node.
    struct TestBool;

    impl BoolExprImpl<FakeCompiler> for TestBool {
        fn compile(&self, pc: &mut FakeCompiler, then_node: Node, else_node: Node) -> Node {
            assert_ne!(then_node, Node::MAX);
            assert_ne!(else_node, Node::MAX);
            pc.emit("test")
        }
    }

    /// A result that only overrides `compile`: every other method is the
    /// default.
    struct PlainResult;

    impl ResultExprImpl<FakeCompiler> for PlainResult {
        fn compile(&self, pc: &mut FakeCompiler) -> Node {
            pc.emit("result")
        }
    }

    /// A result that reports itself as an allow result.
    struct AllowResult;

    impl ResultExprImpl<FakeCompiler> for AllowResult {
        fn compile(&self, pc: &mut FakeCompiler) -> Node {
            pc.emit("allow")
        }

        fn is_allow(&self) -> bool {
            true
        }
    }

    #[test]
    fn bool_expression_emits_a_node_between_its_targets() {
        let mut pc = FakeCompiler::default();
        let node = TestBool.compile(&mut pc, 1, 2);
        assert_eq!(node, 0);
        assert_eq!(pc.emitted, ["test"]);
    }

    #[test]
    fn result_defaults_are_false() {
        let result = PlainResult;
        assert!(!result.has_unsafe_traps());
        assert!(!result.is_allow());
        assert!(!result.is_deny());

        let mut pc = FakeCompiler::default();
        assert_eq!(result.compile(&mut pc), 0);
        assert_eq!(pc.emitted, ["result"]);
    }

    #[test]
    fn result_can_override_a_default() {
        let result = AllowResult;
        assert!(result.is_allow());
        assert!(!result.is_deny());
        assert!(!result.has_unsafe_traps());
    }
}
