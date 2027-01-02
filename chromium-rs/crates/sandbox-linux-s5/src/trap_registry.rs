// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/trap_registry.h`.

use sandbox_linux_s1::linux_seccomp::ArchSeccompData;

/// `TrapRegistry::TrapFnc`: a trap handler. The handler gets the system call
/// and the `aux` value that was registered with it.
///
/// Trap handlers follow the calling convention of native system calls: to
/// report an error they return a value in the range -1 to -4096. Handlers run
/// in signal context, so they must be async-signal safe.
pub type TrapFnc = fn(&ArchSeccompData, usize) -> isize;

/// `TrapRegistry::Handler`: a trap handler with its auxiliary value.
///
/// The fields are ordered as the C++ `operator<` compares them: first the
/// function, then `aux`, then `safe`. A `None` function is the null handler of
/// the C++ default constructor, which is less than any function.
#[derive(Clone, Copy, Debug, Default)]
pub struct Handler {
    pub fnc: Option<TrapFnc>,
    /// Usually a pointer, but may be a smuggled integer.
    pub aux: usize,
    pub safe: bool,
}

impl Handler {
    /// The fields in the order of the C++ `std::tie`. The function is compared
    /// by its address, and the null function has the address 0.
    fn key(&self) -> (usize, usize, bool) {
        let fnc = match self.fnc {
            Some(fnc) => fnc as usize,
            None => 0,
        };
        (fnc, self.aux, self.safe)
    }
}

impl PartialEq for Handler {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Handler {}

impl PartialOrd for Handler {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Handler {
    /// `Handler::operator<`, which is the order of the tuples (fnc, aux, safe).
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl std::hash::Hash for Handler {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl Handler {
    /// `Handler(TrapFnc f, const void* a, bool s)`. The function is never
    /// null here: the C++ constructor DCHECKs it.
    pub fn new(fnc: TrapFnc, aux: usize, safe: bool) -> Self {
        Handler {
            fnc: Some(fnc),
            aux,
            safe,
        }
    }
}

/// `TrapRegistry`: the registry of trap handlers of a policy.
///
/// The C++ destructor is protected, so a registry is used only through the
/// implementations of this trait. A trait has no constructor, so the C++
/// protected constructor and destructor have no counterpart.
pub trait TrapRegistry {
    /// Registers the handler and returns a non-zero trap ID that identifies the
    /// tuple for the life time of the registry. The same tuple gets the same ID
    /// each time it is added.
    fn add(&mut self, handler: Handler) -> u16;

    /// Tries to enable unsafe traps and returns whether that succeeded. This is
    /// a one-way operation. Enabling unsafe traps defeats the security
    /// guarantees of the sandbox policy, so implementations should allow it
    /// only while testing.
    fn enable_unsafe_traps(&mut self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handler_a(_args: &ArchSeccompData, _aux: usize) -> isize {
        -1
    }

    fn handler_b(_args: &ArchSeccompData, _aux: usize) -> isize {
        -2
    }

    #[test]
    fn default_handler_is_null() {
        let handler = Handler::default();
        assert!(handler.fnc.is_none());
        assert_eq!(handler.aux, 0);
        assert!(!handler.safe);
    }

    #[test]
    fn null_handler_is_less_than_any_handler() {
        let null = Handler::default();
        let some = Handler::new(handler_a, 0, false);
        assert!(null < some);
    }

    #[test]
    fn handlers_compare_by_function_then_aux_then_safe() {
        let a0 = Handler::new(handler_a, 0, false);
        let a1 = Handler::new(handler_a, 1, false);
        let a1_safe = Handler::new(handler_a, 1, true);
        let b0 = Handler::new(handler_b, 0, false);
        assert!(a0 < a1);
        assert!(a1 < a1_safe);
        // The functions are ordered by their addresses, whichever is lower.
        let fn_order = a0.key().0.cmp(&b0.key().0);
        assert_eq!(a1_safe.cmp(&b0), fn_order);
        let mut handlers = [b0, a1_safe, a1, a0];
        handlers.sort();
        let expected = if fn_order.is_lt() {
            [a0, a1, a1_safe, b0]
        } else {
            [b0, a0, a1, a1_safe]
        };
        assert_eq!(handlers, expected);
    }
}
