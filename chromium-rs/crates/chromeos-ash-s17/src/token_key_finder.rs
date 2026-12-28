// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/token_key_finder.h` and `.cc`.
//!
//! `scoped_refptr` is `Rc`, and the callbacks are boxed `FnOnce`s. The finder
//! is used on one thread, as the C++ is used on its sequence.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s13::kcer::{Error, Token};

/// The callback of [`TokenKeyFinder::create`]: receives the token that holds
/// the key (or None), or the error of the search.
pub type FinderCallback = Box<dyn FnOnce(Result<Option<Token>, Error>)>;

/// The callback that reports one token's result to a [`TokenKeyFinder`].
pub type FinderResultCallback = Box<dyn FnOnce(Result<bool, Error>)>;

struct State {
    /// Guardrail variable to ensure that the finder is used correctly.
    callbacks_to_create: i32,
    /// Counter for how many results should still be received.
    results_to_receive: i32,
    /// Callback for the end result. None once it has run.
    callback: Option<FinderCallback>,
    /// Errors from failed tokens.
    errors: BTreeMap<Token, Error>,
}

/// `TokenKeyFinder`: collects the results of several tokens, and returns the
/// first token that has the key, or None, or an error.
pub struct TokenKeyFinder {
    state: RefCell<State>,
}

impl TokenKeyFinder {
    /// `Create`. `results_to_receive` is the number of results to collect
    /// before the end result is returned. It must be positive.
    pub fn create(results_to_receive: i32, callback: FinderCallback) -> Rc<TokenKeyFinder> {
        Rc::new(TokenKeyFinder::new(results_to_receive, callback))
    }

    fn new(results_to_receive: i32, callback: FinderCallback) -> TokenKeyFinder {
        assert!(
            results_to_receive > 0,
            "results_to_receive must be positive"
        );
        TokenKeyFinder {
            state: RefCell::new(State {
                callbacks_to_create: results_to_receive,
                results_to_receive,
                callback: Some(callback),
                errors: BTreeMap::new(),
            }),
        }
    }

    /// `GetCallback`: returns a callback that collects one result from `token`.
    /// The callback keeps this finder alive.
    pub fn get_callback(self: &Rc<Self>, token: Token) -> FinderResultCallback {
        {
            let mut state = self.state.borrow_mut();
            state.callbacks_to_create -= 1;
            assert!(state.callbacks_to_create >= 0);
        }
        let finder = Rc::clone(self);
        Box::new(move |result| finder.handle_one_result(token, result))
    }

    /// `HandleOneResult`.
    fn handle_one_result(&self, token: Token, result: Result<bool, Error>) {
        // The callback is taken out of the state, and run after the borrow
        // ends, so that it may use the finder again.
        let taken = self.state.borrow_mut().callback.take();
        let Some(run) = taken else {
            // The key was already found earlier, ignore this result.
            return;
        };

        if let Ok(true) = result {
            run(Ok(Some(token)));
            return;
        }

        let mut state = self.state.borrow_mut();
        if let Err(error) = result {
            assert!(!state.errors.contains_key(&token));
            state.errors.insert(token, error);
        }
        state.results_to_receive -= 1;
        if state.results_to_receive > 0 {
            // Key not found so far, but more results will come. Wait for them.
            state.callback = Some(run);
            return;
        }
        // All results were received, the key was not found.
        // Multiple different errors could be present, return just one of them
        // for simplicity: the one of the first token in order.
        let end_result = match state.errors.values().next() {
            Some(error) => Err(*error),
            None => Ok(None),
        };
        drop(state);
        run(end_result);
    }
}

impl Drop for TokenKeyFinder {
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
    use std::cell::Cell;

    /// Runs the callbacks in the order of their delays, as the timers of the
    /// C++ tests do. The C++ waits for the end result with a `TestFuture`; here
    /// the result is stored in a cell.
    type Slot = Rc<RefCell<Option<Result<Option<Token>, Error>>>>;

    fn slot_callback(slot: &Slot) -> FinderCallback {
        let slot = Rc::clone(slot);
        Box::new(move |result| *slot.borrow_mut() = Some(result))
    }

    fn new_slot() -> Slot {
        Rc::new(RefCell::new(None))
    }

    #[test]
    fn one_key_found_result_sync() {
        let slot = new_slot();
        let finder = TokenKeyFinder::create(1, slot_callback(&slot));
        let finder_callback = finder.get_callback(Token::Device);
        drop(finder); // It should be ok to delete the original ref-pointer now.
        assert!(slot.borrow().is_none());
        finder_callback(Ok(true));
        assert_eq!(slot.borrow().clone(), Some(Ok(Some(Token::Device))));
    }

    #[test]
    fn one_key_found_result_async() {
        // The C++ timer fires after 10 seconds; the callback is run then.
        let slot = new_slot();
        let finder = TokenKeyFinder::create(1, slot_callback(&slot));
        let fake_token = finder.get_callback(Token::Device);
        drop(finder);
        assert!(slot.borrow().is_none());
        fake_token(Ok(true));
        assert_eq!(slot.borrow().clone(), Some(Ok(Some(Token::Device))));
    }

    #[test]
    fn one_key_not_found_result() {
        let slot = new_slot();
        let finder = TokenKeyFinder::create(1, slot_callback(&slot));
        let fake_token = finder.get_callback(Token::Device);
        drop(finder);
        assert!(slot.borrow().is_none());
        fake_token(Ok(false));
        assert_eq!(slot.borrow().clone(), Some(Ok(None)));
    }

    #[test]
    fn one_failure_result() {
        let slot = new_slot();
        let finder = TokenKeyFinder::create(1, slot_callback(&slot));
        let fake_token = finder.get_callback(Token::User);
        drop(finder);
        fake_token(Err(Error::TokenInitializationFailed));
        assert_eq!(
            slot.borrow().clone(),
            Some(Err(Error::TokenInitializationFailed))
        );
    }

    #[test]
    fn two_keys_found() {
        // The User timer fires at 3 seconds and the Device timer at 5 seconds.
        let slot = new_slot();
        let finder = TokenKeyFinder::create(2, slot_callback(&slot));
        let fake_token_1 = finder.get_callback(Token::User);
        let fake_token_2 = finder.get_callback(Token::Device);
        drop(finder);
        assert!(slot.borrow().is_none());
        fake_token_1(Ok(true));
        fake_token_2(Ok(true));
        let result = *slot.borrow();
        assert_eq!(result, Some(Ok(Some(Token::User))));
    }

    #[test]
    fn two_tokens_key_not_found() {
        let slot = new_slot();
        let finder = TokenKeyFinder::create(2, slot_callback(&slot));
        let fake_token_1 = finder.get_callback(Token::User);
        let fake_token_2 = finder.get_callback(Token::Device);
        drop(finder);
        fake_token_1(Ok(false));
        assert!(slot.borrow().is_none());
        fake_token_2(Ok(false));
        assert_eq!(slot.borrow().clone(), Some(Ok(None)));
    }

    #[test]
    fn two_tokens_one_key_found() {
        // The User timer fires at 10 seconds with no key, the Device timer at
        // 20 seconds with the key.
        let slot = new_slot();
        let finder = TokenKeyFinder::create(2, slot_callback(&slot));
        let fake_token_1 = finder.get_callback(Token::User);
        let fake_token_2 = finder.get_callback(Token::Device);
        drop(finder);
        fake_token_1(Ok(false));
        assert!(slot.borrow().is_none());
        fake_token_2(Ok(true));
        assert_eq!(slot.borrow().clone(), Some(Ok(Some(Token::Device))));
    }

    #[test]
    fn one_error_one_not_found() {
        let slot = new_slot();
        let finder = TokenKeyFinder::create(2, slot_callback(&slot));
        let fake_token_1 = finder.get_callback(Token::User);
        let fake_token_2 = finder.get_callback(Token::Device);
        drop(finder);
        fake_token_1(Err(Error::TokenInitializationFailed));
        assert!(slot.borrow().is_none());
        fake_token_2(Ok(false));
        assert_eq!(
            slot.borrow().clone(),
            Some(Err(Error::TokenInitializationFailed))
        );
    }

    #[test]
    fn result_after_found_is_ignored() {
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let finder = TokenKeyFinder::create(2, Box::new(move |_| counter.set(counter.get() + 1)));
        let first = finder.get_callback(Token::User);
        let second = finder.get_callback(Token::Device);
        drop(finder);
        first(Ok(true));
        second(Ok(true));
        assert_eq!(calls.get(), 1);
    }
}
