// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/codegen.h` and `codegen.cc`: a small
//! assembler that turns a graph of BPF instructions into a linear program.
//!
//! Callers build a DAG of nodes with [`CodeGen::make_instruction`] and then
//! call [`CodeGen::compile`] to get the instructions for the kernel. Jumps are
//! always forward, and the branch fields are 8 bits wide, so the code
//! generator adds unconditional jumps where a target is too far away.
//!
//! The C++ default arguments of `MakeInstruction` (`jt` and `jf` set to
//! `kNullNode`) are not in Rust: callers pass [`CodeGen::NULL_NODE`].

use std::collections::HashMap;

use sandbox_linux_s5::linux_filter::{
    bpf_class, bpf_op, SockFilter, BPF_JA, BPF_JMP, BPF_MAXINSNS, BPF_RET,
};

/// The largest value that the 8-bit `jt` and `jf` fields of a [`SockFilter`]
/// can hold (`kBranchRange` in the C++).
const BRANCH_RANGE: usize = u8::MAX as usize;

/// A vector of BPF instructions that are installed as a filter program in
/// the kernel.
pub type Program = Vec<SockFilter>;

/// A node of the instruction DAG being compiled. The value is an index into
/// the instructions that were appended, in reverse order.
pub type Node = usize;

/// The code generator. See the module documentation.
///
/// In C++ the class is not copyable. This port is not `Clone` either.
#[derive(Debug, Default)]
pub struct CodeGen {
    /// The compiled program in *reverse*, so that indices stay stable as
    /// instructions are added.
    program: Vec<SockFilter>,
    /// The most recent semantically-equivalent node for each instruction in
    /// `program`. Same length as `program`.
    equivalent: Vec<Node>,
    /// Instructions that were already appended, by their key.
    memos: HashMap<(u16, u32, Node, Node), Node>,
}

impl CodeGen {
    /// The reserved node that is equal to no actual node (`kNullNode`).
    pub const NULL_NODE: Node = usize::MAX;

    /// Creates an empty code generator (`CodeGen::CodeGen`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a node for the instruction `code` with the constant `k`, or
    /// returns an existing equivalent node if one exists (`MakeInstruction`).
    ///
    /// `jt` and `jf` are the successors of a branch. A non-branch instruction
    /// must give `jt` and no `jf`. A return must give neither.
    ///
    /// # Panics
    ///
    /// Panics where the C++ checks fail: a `JA` instruction is passed in, a
    /// node that is not valid is used, or the program gets too long.
    pub fn make_instruction(&mut self, code: u16, k: u32, jt: Node, jf: Node) -> Node {
        // To avoid generating redundant code sequences, the results of
        // `append_instruction` are memoized.
        let key = (code, k, jt, jf);
        if let Some(&node) = self.memos.get(&key) {
            return node;
        }
        let node = self.append_instruction(code, k, jt, jf);
        self.memos.insert(key, node);
        node
    }

    /// Converts the instruction DAG rooted at `head` into a program that the
    /// BPF virtual machine can run (`Compile`).
    ///
    /// # Panics
    ///
    /// Panics if `head` is not a node of this code generator.
    pub fn compile(&self, head: Node) -> Program {
        // The C++ iterates from `rbegin() + Offset(head)` to `rend()`, which
        // is the instructions from index `head` down to index 0.
        let end = self.program.len() - self.offset(head);
        self.program
            .get(..end)
            .unwrap_or_default()
            .iter()
            .rev()
            .copied()
            .collect()
    }

    /// Adds an instruction whose successors are `jt` and `jf`, making sure
    /// that they are within range (`AppendInstruction`).
    fn append_instruction(&mut self, code: u16, k: u32, jt: Node, jf: Node) -> Node {
        if bpf_class(code) == BPF_JMP {
            assert_ne!(BPF_JA, bpf_op(code), "CodeGen inserts JAs as needed");
            // By artificially reducing the range of `jt`, `jt` stays within
            // its true range even if a jump is added for `jf`.
            let jt = self.within_range(jt, BRANCH_RANGE - 1);
            let jf = self.within_range(jf, BRANCH_RANGE);
            let jt_offset = self.offset(jt);
            let jf_offset = self.offset(jf);
            return self.append(code, k, jt_offset, jf_offset);
        }

        assert_eq!(
            Self::NULL_NODE,
            jf,
            "Non-branch instructions shouldn't provide jf"
        );
        if bpf_class(code) == BPF_RET {
            assert_eq!(
                Self::NULL_NODE,
                jt,
                "Return instructions shouldn't provide jt"
            );
        } else {
            // For non-branch, non-return instructions, execution always
            // proceeds to the next instruction, so that has to be `jt`.
            let jt = self.within_range(jt, 0);
            assert_eq!(0, self.offset(jt), "ICE: Failed to setup next instruction");
        }
        self.append(code, k, 0, 0)
    }

    /// Returns a node equivalent to `target` that is at most `range`
    /// instructions away from the logical beginning of the program
    /// (`WithinRange`).
    fn within_range(&mut self, target: Node, range: usize) -> Node {
        // Use `target` itself if it is already within range.
        if self.offset(target) <= range {
            return target;
        }
        // Otherwise look for an equivalent instruction within range.
        let equivalent = self.equivalent_of(target);
        if self.offset(equivalent) <= range {
            return equivalent;
        }
        // Otherwise fall back to emitting a jump instruction.
        let target_offset = self.offset(target);
        let jump = self.append(BPF_JMP | BPF_JA, target_offset as u32, 0, 0);
        match self.equivalent.get_mut(target) {
            Some(slot) => *slot = jump,
            None => panic!("equivalent_.at: index out of range"),
        }
        jump
    }

    /// Appends an instruction to the physical end (the logical beginning) of
    /// `program` (`Append`). The branch offsets must be in range.
    fn append(&mut self, code: u16, k: u32, jt: usize, jf: usize) -> Node {
        if bpf_class(code) == BPF_JMP && bpf_op(code) != BPF_JA {
            assert!(jt <= BRANCH_RANGE, "jt out of range");
            assert!(jf <= BRANCH_RANGE, "jf out of range");
        } else {
            assert_eq!(0, jt);
            assert_eq!(0, jf);
        }
        assert!(
            self.program.len() < BPF_MAXINSNS,
            "program has too many instructions"
        );
        assert_eq!(self.program.len(), self.equivalent.len());
        let res = self.program.len();
        self.program.push(SockFilter {
            code,
            // The range was checked above, so the truncation is exact.
            jt: jt as u8,
            jf: jf as u8,
            k,
        });
        self.equivalent.push(res);
        res
    }

    /// Returns how many instructions of `program` come after `target`
    /// (`Offset`).
    ///
    /// # Panics
    ///
    /// Panics if `target` is not a node of this code generator.
    fn offset(&self, target: Node) -> usize {
        assert!(target < self.program.len(), "Bogus offset target node");
        (self.program.len() - 1) - target
    }

    /// Returns the most recent equivalent node of `target`. The caller has
    /// checked that `target` is a node.
    fn equivalent_of(&self, target: Node) -> Node {
        match self.equivalent.get(target) {
            Some(&node) => node,
            None => panic!("equivalent_.at: index out of range"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::hash::sha256;
    use crypto_s1::reference::ReferencePrimitives;
    use sandbox_linux_s5::linux_filter::{
        BPF_ABS, BPF_ADD, BPF_ALU, BPF_JEQ, BPF_JSET, BPF_K, BPF_LD, BPF_W,
    };

    /// Hash provides an abstraction for building "hash trees" from BPF
    /// control flow graphs, and efficiently identifying equivalent graphs.
    /// It is SHA-256 of the instruction, followed by the digests of the two
    /// successors.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct Hash {
        digest: [u8; 32],
    }

    impl Hash {
        /// The zero hash. It stands for "no successor", like `kZero`.
        fn zero() -> Self {
            Self::default()
        }

        fn new(code: u16, k: u32, jt: Hash, jf: Hash) -> Self {
            let mut input = Vec::with_capacity(2 + 4 + 64);
            input.extend_from_slice(&code.to_ne_bytes());
            input.extend_from_slice(&k.to_ne_bytes());
            input.extend_from_slice(&jt.digest);
            input.extend_from_slice(&jf.digest);
            Hash {
                digest: sha256(&ReferencePrimitives, &input),
            }
        }
    }

    #[test]
    fn hash_sanity() {
        // Check that equality and inequality work on `Hash` as required.
        let mut hashes = Vec::new();
        // Push a bunch of logically distinct hashes.
        hashes.push(Hash::zero());
        for i in 0u32..4 {
            hashes.push(Hash::new((i & 1) as u16, i & 2, Hash::zero(), Hash::zero()));
        }
        for i in 0u32..16 {
            hashes.push(Hash::new(
                (i & 1) as u16,
                i & 2,
                Hash::new((i & 4) as u16, i & 8, Hash::zero(), Hash::zero()),
                Hash::zero(),
            ));
        }
        for i in 0u32..64 {
            hashes.push(Hash::new(
                (i & 1) as u16,
                i & 2,
                Hash::new((i & 4) as u16, i & 8, Hash::zero(), Hash::zero()),
                Hash::new((i & 16) as u16, i & 32, Hash::zero(), Hash::zero()),
            ));
        }
        for (ia, a) in hashes.iter().enumerate() {
            for (ib, b) in hashes.iter().enumerate() {
                // Hashes should equal themselves, but not equal all others.
                if ia == ib {
                    assert_eq!(a, b);
                } else {
                    assert_ne!(a, b);
                }
            }
        }
    }

    /// The fixture of `ProgramTest`. It builds programs with `CodeGen`, and
    /// checks that the compiled output matches the input DAG.
    struct ProgramTest {
        gen: CodeGen,
        node_hashes: HashMap<Node, Hash>,
    }

    impl ProgramTest {
        fn new() -> Self {
            Self {
                gen: CodeGen::new(),
                node_hashes: HashMap::new(),
            }
        }

        /// Calls `CodeGen::make_instruction` and associates the returned node
        /// with the hash of the instruction.
        fn make(&mut self, code: u16, k: u32, jt: Node, jf: Node) -> Node {
            let res = self.gen.make_instruction(code, k, jt, jf);
            assert_ne!(CodeGen::NULL_NODE, res);
            let digest = Hash::new(code, k, self.lookup(jt), self.lookup(jf));
            let stored = self.node_hashes.entry(res).or_insert(digest);
            assert_eq!(digest, *stored);
            res
        }

        /// Compiles the program and checks that its output matches the
        /// expected hash. It is called at the end of each program test case.
        fn run_test(&self, head: Node) {
            let program = self.gen.compile(head);
            // Walk the program backwards, and compute the hash of each
            // instruction.
            let mut prog_hashes = vec![Hash::zero(); program.len()];
            for idx in (0..program.len()).rev() {
                let insn = program[idx];
                // The successor of the instruction at `idx` is the next one.
                let next = idx + 1;
                let hash = if bpf_class(insn.code) == BPF_JMP {
                    if bpf_op(insn.code) == BPF_JA {
                        // The compiler adds JA instructions as needed, so
                        // skip them.
                        prog_hashes[next + insn.k as usize]
                    } else {
                        Hash::new(
                            insn.code,
                            insn.k,
                            prog_hashes[next + insn.jt as usize],
                            prog_hashes[next + insn.jf as usize],
                        )
                    }
                } else if bpf_class(insn.code) == BPF_RET {
                    Hash::new(insn.code, insn.k, Hash::zero(), Hash::zero())
                } else {
                    Hash::new(insn.code, insn.k, prog_hashes[next], Hash::zero())
                };
                prog_hashes[idx] = hash;
            }
            assert_eq!(self.lookup(head), prog_hashes[0]);
        }

        fn lookup(&self, next: Node) -> Hash {
            if next == CodeGen::NULL_NODE {
                return Hash::zero();
            }
            match self.node_hashes.get(&next) {
                Some(hash) => *hash,
                None => panic!("No hash found for node {next}"),
            }
        }
    }

    #[test]
    fn program_one_instruction() {
        // Create the most basic valid BPF program:
        //    RET 0
        let mut t = ProgramTest::new();
        let head = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        t.run_test(head);
    }

    #[test]
    fn program_simple_branch() {
        // Create a program with a single branch:
        //    JUMP if eq 42 then $0 else $1
        // 0: RET 1
        // 1: RET 0
        let mut t = ProgramTest::new();
        let ret1 = t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let ret0 = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let head = t.make(BPF_JMP + BPF_JEQ + BPF_K, 42, ret1, ret0);
        t.run_test(head);
    }

    #[test]
    fn program_atypical_branch() {
        // Create a program with a single branch:
        //    JUMP if eq 42 then $0 else $0
        // 0: RET 0
        let mut t = ProgramTest::new();
        let ret = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        // As the instructions in both sides of the branch are already the same
        // object, there are no "mergeable" branches.
        let head = t.make(BPF_JMP + BPF_JEQ + BPF_K, 42, ret, ret);
        t.run_test(head);
    }

    #[test]
    fn program_complex() {
        // Creates a basic BPF program that is used to test some of the code:
        //    JUMP if eq 42 the $0 else $1     (insn6)
        // 0: LD 23                            (insn5)
        // 1: JUMP if eq 42 then $2 else $4    (insn4)
        // 2: JUMP to $3                       (insn2)
        // 3: LD 42                            (insn1)
        //    RET 42                           (insn0)
        // 4: LD 42                            (insn3)
        //    RET 42                           (insn3+)
        let mut t = ProgramTest::new();
        let insn0 = t.make(BPF_RET + BPF_K, 42, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let insn1 = t.make(BPF_LD + BPF_W + BPF_ABS, 42, insn0, CodeGen::NULL_NODE);
        let insn2 = insn1; // Implicit JUMP.
                           // The instructions are duplicated explicitly to test that they are
                           // merged.
        let ret42 = t.make(BPF_RET + BPF_K, 42, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let insn3 = t.make(BPF_LD + BPF_W + BPF_ABS, 42, ret42, CodeGen::NULL_NODE);
        assert_eq!(insn2, insn3);
        let insn4 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 42, insn2, insn3);
        let insn5 = t.make(BPF_LD + BPF_W + BPF_ABS, 23, insn4, CodeGen::NULL_NODE);
        // This gives a diamond-shaped pattern in the graph, which stresses the
        // counting of incoming branches for subtrees that are not disjunct.
        let insn6 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 42, insn5, insn4);
        t.run_test(insn6);
    }

    #[test]
    fn program_confusing_tails() {
        // This simple program demonstrates https://crbug.com/351103/ The two
        // "LOAD 0" instructions are blocks of their own. They are not
        // mergeable, since they fall through to blocks that are not
        // semantically equivalent.
        //
        //  0) LOAD 1  // ???
        //  1) if A == 0x1; then JMP 2 else JMP 3
        //  2) LOAD 0  // System call number
        //  3) if A == 0x2; then JMP 4 else JMP 5
        //  4) LOAD 0  // System call number
        //  5) if A == 0x1; then JMP 6 else JMP 7
        //  6) RET 0
        //  7) RET 1
        let mut t = ProgramTest::new();
        let i7 = t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i6 = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i5 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, i6, i7);
        let i4 = t.make(BPF_LD + BPF_W + BPF_ABS, 0, i5, CodeGen::NULL_NODE);
        let i3 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 2, i4, i5);
        let i2 = t.make(BPF_LD + BPF_W + BPF_ABS, 0, i3, CodeGen::NULL_NODE);
        let i1 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, i2, i3);
        let i0 = t.make(BPF_LD + BPF_W + BPF_ABS, 1, i1, CodeGen::NULL_NODE);
        t.run_test(i0);
    }

    #[test]
    fn program_confusing_tails_basic() {
        // Without the fix for https://crbug.com/351103/ this would generate a
        // cyclic graph and crash, as the two "LOAD 0" instructions would get
        // merged.
        //
        // 0) LOAD 1  // ???
        // 1) if A == 0x1; then JMP 2 else JMP 3
        // 2) LOAD 0  // System call number
        // 3) if A == 0x2; then JMP 4 else JMP 5
        // 4) LOAD 0  // System call number
        // 5) RET 1
        let mut t = ProgramTest::new();
        let i5 = t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i4 = t.make(BPF_LD + BPF_W + BPF_ABS, 0, i5, CodeGen::NULL_NODE);
        let i3 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 2, i4, i5);
        let i2 = t.make(BPF_LD + BPF_W + BPF_ABS, 0, i3, CodeGen::NULL_NODE);
        let i1 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, i2, i3);
        let i0 = t.make(BPF_LD + BPF_W + BPF_ABS, 1, i1, CodeGen::NULL_NODE);
        t.run_test(i0);
    }

    #[test]
    fn program_confusing_tails_mergeable() {
        // This is similar to program_confusing_tails, except that
        // instructions 2 and 4 are now RET instructions.
        //
        // 0) LOAD 1  // ???
        // 1) if A == 0x1; then JMP 2 else JMP 3
        // 2) RET 42
        // 3) if A == 0x2; then JMP 4 else JMP 5
        // 4) RET 42
        // 5) if A == 0x1; then JMP 6 else JMP 7
        // 6) RET 0
        // 7) RET 1
        let mut t = ProgramTest::new();
        let i7 = t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i6 = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i5 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, i6, i7);
        let i4 = t.make(BPF_RET + BPF_K, 42, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i3 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 2, i4, i5);
        let i2 = t.make(BPF_RET + BPF_K, 42, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        let i1 = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, i2, i3);
        let i0 = t.make(BPF_LD + BPF_W + BPF_ABS, 1, i1, CodeGen::NULL_NODE);
        t.run_test(i0);
    }

    #[test]
    fn program_instruction_folding() {
        // Check that simple instructions are folded as expected.
        let mut t = ProgramTest::new();
        let a = t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        assert_eq!(
            a,
            t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE)
        );
        let b = t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        assert_eq!(
            a,
            t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE)
        );
        assert_eq!(
            b,
            t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE)
        );
        assert_eq!(
            b,
            t.make(BPF_RET + BPF_K, 1, CodeGen::NULL_NODE, CodeGen::NULL_NODE)
        );

        // Check that complex sequences are folded too.
        let jset = t.make(BPF_JMP + BPF_JSET + BPF_K, 0x100, a, b);
        let c = t.make(BPF_LD + BPF_W + BPF_ABS, 0, jset, CodeGen::NULL_NODE);
        let jset_again = t.make(BPF_JMP + BPF_JSET + BPF_K, 0x100, a, b);
        assert_eq!(
            c,
            t.make(BPF_LD + BPF_W + BPF_ABS, 0, jset_again, CodeGen::NULL_NODE)
        );
        t.run_test(c);
    }

    #[test]
    fn program_far_branches() {
        // BPF instructions use 8-bit fields for branch offsets, which means
        // branch targets must be within 255 instructions of the branch
        // instruction. CodeGen hides this by inserting jump instructions as
        // needed, which this test checks at the boundaries of the limits.
        // Populate with 260 initial instruction nodes.
        let mut t = ProgramTest::new();
        let mut nodes = Vec::new();
        nodes.push(t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE));
        for i in 1u32..260 {
            let prev = *nodes.last().expect("nodes is not empty");
            nodes.push(t.make(BPF_ALU + BPF_ADD + BPF_K, i, prev, CodeGen::NULL_NODE));
        }
        // Exhaustively test branch offsets near BPF's limits.
        for jt in 250usize..260 {
            for jf in 250usize..260 {
                let len = nodes.len();
                let node = t.make(
                    BPF_JMP + BPF_JEQ + BPF_K,
                    0,
                    nodes[len - 1 - jt],
                    nodes[len - 1 - jf],
                );
                nodes.push(node);
                t.run_test(node);
            }
        }
    }

    #[test]
    fn program_jump_reuse() {
        // As a code size optimization, jumps are reused when possible instead
        // of emitting new ones. This checks that the optimization works.
        //
        // NOTE: The test relies on the values of `Node`, which are indices of
        // the program. Users of CodeGen should treat them as opaque.
        // Populate with 260 initial instruction nodes.
        let mut t = ProgramTest::new();
        let mut nodes = Vec::new();
        nodes.push(t.make(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE));
        for i in 1u32..260 {
            let prev = *nodes.last().expect("nodes is not empty");
            nodes.push(t.make(BPF_ALU + BPF_ADD + BPF_K, i, prev, CodeGen::NULL_NODE));
        }

        // Branching to nodes[0] and nodes[1] should require 3 new
        // instructions: two far jumps plus the branch itself.
        let one = t.make(BPF_JMP + BPF_JEQ + BPF_K, 0, nodes[0], nodes[1]);
        assert_eq!(*nodes.last().expect("nodes is not empty") + 3, one);
        t.run_test(one);

        // Branching again to the same targets should require only one new
        // instruction, since the previous branch's jumps can be reused.
        let two = t.make(BPF_JMP + BPF_JEQ + BPF_K, 1, nodes[0], nodes[1]);
        assert_eq!(one + 1, two);
        t.run_test(two);
    }

    #[test]
    #[should_panic(expected = "CodeGen inserts JAs as needed")]
    fn explicit_ja_is_rejected() {
        let mut gen = CodeGen::new();
        let ret = gen.make_instruction(BPF_RET + BPF_K, 0, CodeGen::NULL_NODE, CodeGen::NULL_NODE);
        gen.make_instruction(BPF_JMP + BPF_JA, 0, ret, CodeGen::NULL_NODE);
    }

    #[test]
    #[should_panic(expected = "Bogus offset target node")]
    fn compile_rejects_unknown_node() {
        let gen = CodeGen::new();
        gen.compile(CodeGen::NULL_NODE);
    }
}
