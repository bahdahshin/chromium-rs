// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/token_results_merger.h`.
//!
//! This is a template in C++. The `static_assert` that limits `T` to
//! `scoped_refptr<const Cert>`, `PublicKey` and the test type is not
//! reproduced: any `T` can be merged, and the callers in this crate and the
//! tests use the types that the C++ allows.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s13::kcer::{Error, Token};

/// The callback of [`TokenResultsMerger::create`]: receives the results of all
/// tokens that succeeded, and the errors of the others by token.
pub type MergerCallback<T> = Box<dyn FnOnce(Vec<T>, BTreeMap<Token, Error>)>;

/// The callback that reports one token's result to a [`TokenResultsMerger`].
pub type MergerResultCallback<T> = Box<dyn FnOnce(Result<Vec<T>, Error>)>;

struct State<T> {
    /// Guardrail variable to ensure that the merger is used correctly.
    callbacks_to_create: i32,
    /// Counter for how many results should still be received.
    results_to_receive: i32,
    /// Callback for the end result.
    callback: Option<MergerCallback<T>>,
    /// Objects from succeeded tokens.
    good_results: Vec<T>,
    /// Errors from failed tokens.
    errors: BTreeMap<Token, Error>,
}

/// `TokenResultsMerger<T>`: collects the lists of results of several tokens,
/// and returns them together when all tokens have reported.
pub struct TokenResultsMerger<T: 'static> {
    state: RefCell<State<T>>,
}

impl<T: 'static> TokenResultsMerger<T> {
    /// `Create`. `results_to_receive` is the amount of results to collect
    /// before aggregating and returning them. It must be positive.
    pub fn create(results_to_receive: i32, callback: MergerCallback<T>) -> Rc<Self> {
        Rc::new(Self::new(results_to_receive, callback))
    }

    fn new(results_to_receive: i32, callback: MergerCallback<T>) -> Self {
        assert!(
            results_to_receive > 0,
            "results_to_receive must be positive"
        );
        Self {
            state: RefCell::new(State {
                callbacks_to_create: results_to_receive,
                results_to_receive,
                callback: Some(callback),
                good_results: Vec::new(),
                errors: BTreeMap::new(),
            }),
        }
    }

    /// `GetCallback`: returns a callback that collects one result from `token`.
    /// The callback keeps this merger alive.
    pub fn get_callback(self: &Rc<Self>, token: Token) -> MergerResultCallback<T> {
        {
            let mut state = self.state.borrow_mut();
            state.callbacks_to_create -= 1;
            assert!(state.callbacks_to_create >= 0);
        }
        let merger = Rc::clone(self);
        Box::new(move |result| merger.handle_one_result(token, result))
    }

    /// `HandleOneResult`.
    fn handle_one_result(&self, token: Token, result: Result<Vec<T>, Error>) {
        let finished = {
            let mut state = self.state.borrow_mut();
            match result {
                Ok(objects) => state.good_results.extend(objects),
                Err(error) => {
                    assert!(!state.errors.contains_key(&token));
                    state.errors.insert(token, error);
                }
            }
            state.results_to_receive -= 1;
            if state.results_to_receive == 0 {
                let callback = state.callback.take();
                let good = std::mem::take(&mut state.good_results);
                let errors = std::mem::take(&mut state.errors);
                callback.map(|callback| (callback, good, errors))
            } else {
                None
            }
        };
        // The callback runs after the borrow ends.
        if let Some((callback, good, errors)) = finished {
            callback(good, errors);
        }
    }
}

impl<T: 'static> Drop for TokenResultsMerger<T> {
    fn drop(&mut self) {
        // If `callbacks_to_create` is positive, then not enough callbacks were
        // created and the result was never returned. If negative, then the
        // result was returned before receiving all sub-results.
        assert_eq!(self.state.get_mut().callbacks_to_create, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell as Cell2;

    /// `MoveOnlyType` of the C++ test.
    #[derive(Debug, PartialEq)]
    struct MoveOnlyType {
        id: usize,
    }

    impl MoveOnlyType {
        /// `CreateVector(size)`: ids 0, ..., `size`-1.
        fn create_vector(size: usize) -> Vec<MoveOnlyType> {
            Self::create_vector_from(size, 0)
        }

        /// `CreateVector(size, start_id)`.
        fn create_vector_from(size: usize, start_id: usize) -> Vec<MoveOnlyType> {
            (0..size)
                .map(|i| MoveOnlyType { id: start_id + i })
                .collect()
        }
    }

    type Result3 = (Vec<MoveOnlyType>, BTreeMap<Token, Error>);
    type Slot = Rc<Cell2<Option<Result3>>>;

    fn slot_callback(slot: &Slot) -> MergerCallback<MoveOnlyType> {
        let slot = Rc::clone(slot);
        Box::new(move |good, errors| *slot.borrow_mut() = Some((good, errors)))
    }

    fn new_slot() -> Slot {
        Rc::new(Cell2::new(None))
    }

    #[test]
    fn one_success_result_sync() {
        let slot = new_slot();
        let merger = TokenResultsMerger::create(1, slot_callback(&slot));
        let merger_callback = merger.get_callback(Token::Device);
        drop(merger); // It should be ok to delete the original ref-pointer now.
        merger_callback(Ok(MoveOnlyType::create_vector(3)));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert_eq!(good, MoveOnlyType::create_vector(3));
        assert!(errors.is_empty());
    }

    #[test]
    fn one_success_result_async() {
        // The C++ timer fires after 10 seconds, and the result is then stored.
        let slot = new_slot();
        let merger = TokenResultsMerger::create(1, slot_callback(&slot));
        let fake_token = merger.get_callback(Token::Device);
        drop(merger);
        assert!(slot.borrow().is_none());
        fake_token(Ok(MoveOnlyType::create_vector(3)));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert_eq!(good, MoveOnlyType::create_vector(3));
        assert!(errors.is_empty());
    }

    #[test]
    fn one_failure_result() {
        let slot = new_slot();
        let merger = TokenResultsMerger::create(1, slot_callback(&slot));
        let fake_token = merger.get_callback(Token::Device);
        drop(merger);
        fake_token(Err(Error::UnknownError));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert!(good.is_empty());
        assert_eq!(errors.get(&Token::Device), Some(&Error::UnknownError));
    }

    #[test]
    fn two_success_results() {
        // The User timer fires at 3 seconds, the Device timer at 5 seconds.
        let slot = new_slot();
        let merger = TokenResultsMerger::create(2, slot_callback(&slot));
        let fake_token_1 = merger.get_callback(Token::User);
        let fake_token_2 = merger.get_callback(Token::Device);
        drop(merger);
        fake_token_1(Ok(MoveOnlyType::create_vector(3)));
        assert!(slot.borrow().is_none());
        fake_token_2(Ok(MoveOnlyType::create_vector_from(4, 3)));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert_eq!(good, MoveOnlyType::create_vector(7));
        assert!(errors.is_empty());
    }

    #[test]
    fn two_failure_results() {
        let slot = new_slot();
        let merger = TokenResultsMerger::create(2, slot_callback(&slot));
        let fake_token_1 = merger.get_callback(Token::User);
        let fake_token_2 = merger.get_callback(Token::Device);
        drop(merger);
        fake_token_1(Err(Error::TokenIsNotAvailable));
        fake_token_2(Err(Error::UnknownError));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert!(good.is_empty());
        assert_eq!(errors.get(&Token::Device), Some(&Error::UnknownError));
        assert_eq!(errors.get(&Token::User), Some(&Error::TokenIsNotAvailable));
    }

    #[test]
    fn one_fail_one_success_results() {
        let slot = new_slot();
        let merger = TokenResultsMerger::create(2, slot_callback(&slot));
        let fake_token_1 = merger.get_callback(Token::User);
        let fake_token_2 = merger.get_callback(Token::Device);
        drop(merger);
        fake_token_1(Ok(MoveOnlyType::create_vector(3)));
        fake_token_2(Err(Error::UnknownError));
        let (good, errors) = slot.borrow_mut().take().expect("result");
        assert_eq!(good, MoveOnlyType::create_vector(3));
        assert_eq!(errors.get(&Token::Device), Some(&Error::UnknownError));
    }
}
