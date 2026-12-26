// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/transaction.{h,cc}`.
//!
//! The C++ `base::WeakPtr<Database>` is a `Weak` here. As in C++, the pointer is
//! empty when the database is not open at the time of the call, and it is
//! empty again once the database is closed, since `Database::Close()`
//! invalidates the weak pointers.

use std::rc::{Rc, Weak};

use crate::database::DatabaseHost;

/// `sql::Transaction`: begins a transaction, and rolls it back when it is
/// dropped unless it was committed.
///
/// Call [`Transaction::begin`] right after creating the transaction.
pub struct Transaction {
    /// `database_`. Empty when the database was not open.
    database: Option<Weak<dyn DatabaseHost>>,
    /// `begin_called_`, `commit_called_` and `rollback_called_`: check the
    /// order of the calls.
    begin_called: bool,
    commit_called: bool,
    rollback_called: bool,
    /// `is_active_`.
    is_active: bool,
}

impl Transaction {
    /// `Transaction(Database*)`. The C++ CHECK that the database is not null is
    /// the type of the argument.
    pub fn new(database: &Rc<dyn DatabaseHost>) -> Self {
        let database = database.is_open().then(|| Rc::downgrade(database));
        Self {
            database,
            begin_called: false,
            commit_called: false,
            rollback_called: false,
            is_active: false,
        }
    }

    /// `IsActiveForTesting`.
    pub fn is_active_for_testing(&self) -> bool {
        self.is_active
    }

    /// The database, if the weak pointer is still valid and the database has not
    /// been dropped. `Database::Close()` invalidates the C++ weak pointers, so a
    /// database that is no longer open gives `None` here too.
    fn database(&self) -> Option<Rc<dyn DatabaseHost>> {
        self.database
            .as_ref()
            .and_then(Weak::upgrade)
            .filter(|database| database.is_open())
    }

    /// `Begin`: starts the transaction. Returns whether it started.
    #[must_use]
    pub fn begin(&mut self) -> bool {
        debug_assert!(!self.begin_called, "Begin already called");
        self.begin_called = true;
        debug_assert!(!self.is_active);

        let Some(database) = self.database() else {
            return false;
        };
        self.is_active = database.begin_transaction();
        self.is_active
    }

    /// `Rollback`: rolls the transaction back.
    pub fn rollback(&mut self) {
        debug_assert!(self.begin_called, "Rollback called before Begin()");
        debug_assert!(!self.commit_called, "Rollback called after Commit()");
        debug_assert!(!self.rollback_called, "Rollback called twice");
        self.rollback_called = true;
        debug_assert!(self.is_active, "Rollback called after Begin() failed");
        self.is_active = false;

        if let Some(database) = self.database() {
            database.rollback_transaction();
        }
    }

    /// `Commit`: commits the transaction. Returns whether the commit succeeded.
    pub fn commit(&mut self) -> bool {
        debug_assert!(self.begin_called, "Commit called before Begin()");
        debug_assert!(!self.rollback_called, "Commit called after Rollback()");
        debug_assert!(!self.commit_called, "Commit called after Commit()");
        self.commit_called = true;
        debug_assert!(self.is_active, "Commit called after Begin() failed");
        self.is_active = false;

        match self.database() {
            Some(database) => database.commit_transaction(),
            None => false,
        }
    }
}

impl Drop for Transaction {
    /// The destructor rolls back an active transaction if the database is open.
    fn drop(&mut self) {
        debug_assert!(
            self.begin_called,
            "Begin() not called immediately after Transaction creation"
        );
        if self.is_active {
            if let Some(database) = self.database() {
                if database.is_open() {
                    database.rollback_transaction();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls that a transaction makes.
    #[derive(Default)]
    struct Calls {
        open: bool,
        begin_result: bool,
        commit_result: bool,
        log: RefCell<Vec<&'static str>>,
    }

    struct Host(Rc<RefCell<Calls>>);

    impl DatabaseHost for Host {
        fn is_open(&self) -> bool {
            self.0.borrow().open
        }
        fn get_cached_statement(
            &self,
            _: sql_s1::statement_id::StatementId,
            _: &str,
        ) -> crate::database::StatementRef {
            unreachable!("not used by transactions")
        }
        fn get_unique_statement(&self, _: &str) -> crate::database::StatementRef {
            unreachable!("not used by transactions")
        }
        fn execute(&self, _: &str) -> bool {
            unreachable!("not used by transactions")
        }
        fn does_table_exist(&self, _: &str) -> bool {
            unreachable!("not used by transactions")
        }
        fn raze(&self) -> bool {
            unreachable!("not used by transactions")
        }
        fn begin_transaction(&self) -> bool {
            let calls = self.0.borrow();
            calls.log.borrow_mut().push("begin");
            calls.begin_result
        }
        fn commit_transaction(&self) -> bool {
            let calls = self.0.borrow();
            calls.log.borrow_mut().push("commit");
            calls.commit_result
        }
        fn rollback_transaction(&self) {
            self.0.borrow().log.borrow_mut().push("rollback");
        }
        fn on_sqlite_error(
            &self,
            _: sql_s1::sqlite_result_code_values::SqliteErrorCode,
            _: Option<&str>,
        ) {
        }
        fn release_cache_memory_if_needed(&self, _: bool) {}
        fn histogram_tag(&self) -> &str {
            ""
        }
        fn record_timing_histogram(&self, _: &str, _: chromium_base::time::TimeDelta) {}
        fn uma_histogram_counts_10000(&self, _: &str, _: i32) {}
    }

    fn make(calls: Calls) -> (Rc<RefCell<Calls>>, Rc<dyn DatabaseHost>) {
        let calls = Rc::new(RefCell::new(calls));
        let host: Rc<dyn DatabaseHost> = Rc::new(Host(calls.clone()));
        (calls, host)
    }

    fn log_of(calls: &Rc<RefCell<Calls>>) -> Vec<&'static str> {
        calls.borrow().log.borrow().clone()
    }

    #[test]
    fn commit_after_begin() {
        let (calls, host) = make(Calls {
            open: true,
            begin_result: true,
            commit_result: true,
            ..Default::default()
        });
        let mut transaction = Transaction::new(&host);
        assert!(transaction.begin());
        assert!(transaction.is_active_for_testing());
        assert!(transaction.commit());
        assert!(!transaction.is_active_for_testing());
        assert_eq!(log_of(&calls), ["begin", "commit"]);
    }

    #[test]
    fn dropping_an_active_transaction_rolls_it_back() {
        let (calls, host) = make(Calls {
            open: true,
            begin_result: true,
            ..Default::default()
        });
        {
            let mut transaction = Transaction::new(&host);
            assert!(transaction.begin());
        }
        assert_eq!(log_of(&calls), ["begin", "rollback"]);
    }

    #[test]
    fn begin_on_closed_database_does_nothing() {
        let (calls, host) = make(Calls::default());
        let mut transaction = Transaction::new(&host);
        assert!(!transaction.begin());
        drop(transaction);
        assert_eq!(log_of(&calls), Vec::<&str>::new());
    }

    #[test]
    fn rollback_after_close_does_nothing() {
        let (calls, host) = make(Calls {
            open: true,
            begin_result: true,
            ..Default::default()
        });
        let mut transaction = Transaction::new(&host);
        assert!(transaction.begin());
        calls.borrow_mut().open = false;
        transaction.rollback();
        drop(transaction);
        assert_eq!(log_of(&calls), ["begin"]);
    }

    #[test]
    fn explicit_rollback_is_not_repeated_on_drop() {
        let (calls, host) = make(Calls {
            open: true,
            begin_result: true,
            ..Default::default()
        });
        let mut transaction = Transaction::new(&host);
        assert!(transaction.begin());
        transaction.rollback();
        drop(transaction);
        assert_eq!(log_of(&calls), ["begin", "rollback"]);
    }
}
