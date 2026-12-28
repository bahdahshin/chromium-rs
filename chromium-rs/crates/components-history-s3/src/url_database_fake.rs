// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A scripted stand-in for `sql::Database` and `sqlite3_stmt`, used only by
//! the tests of [`crate::url_database`].
//!
//! It is not SQLite. It understands exactly the SQL forms that the URL
//! database and its tests use, and any other text is invalid, so that a test
//! cannot pass on text that is not modeled. The forms are `CREATE TABLE`,
//! `CREATE INDEX IF NOT EXISTS`, `DROP TABLE`, `ALTER TABLE ... RENAME TO`,
//! `INSERT [OR REPLACE] INTO ... VALUES` and `INSERT ... SELECT`, `UPDATE`,
//! `DELETE`, and `SELECT` with joins, `WHERE`, `GROUP BY`, `ORDER BY`, `LIMIT`,
//! `IN` lists and subqueries, `COUNT`, `SUM`, `MAX`, `substr` and `length`.
//!
//! The model keeps these rules of SQLite that the tests rely on:
//!
//! - A column declared `INTEGER PRIMARY KEY` is the rowid alias. NULL gets the
//!   next rowid, an integer is the rowid, and any other value fails. Without
//!   `AUTOINCREMENT` the next rowid is one more than the largest one in the
//!   table, so the rowid of a deleted last row is reused. With
//!   `AUTOINCREMENT` the next rowid is one more than the largest rowid ever
//!   stored in the table.
//! - `NOT NULL` fails with a constraint error. `DEFAULT` gives the value of a
//!   missing column.
//! - Rows come back in rowid order, and a join is a nested loop over the
//!   tables in the order of the `FROM` clause.
//! - An aggregate query without `GROUP BY` returns one row, even over no rows.
//!   `COUNT` gives 0 then, and `SUM` and `MAX` give NULL.
//! - Values compare in SQLite's order: NULL, then integers, then text. Text is
//!   compared byte by byte, as in the BINARY collation. A comparison with NULL
//!   is unknown.
//! - Text is stored as bytes. `length` and `substr` count bytes, which equals
//!   the count of characters for the ASCII that the tests use.
//! - Transactions are not modeled: `BEGIN` and `COMMIT` succeed and do nothing.
//!
//! Parameters are numbered as SQLite numbers them: `?` takes the next number,
//! and a named parameter such as `:end` takes the number of its first use.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_INTEGER, SQLITE_NULL, SQLITE_OK,
    SQLITE_TEXT,
};

use crate::url_database::UrlDatabaseHost;

/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_CONSTRAINT`.
const SQLITE_CONSTRAINT: i32 = 19;
/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;

/// A stored SQLite value, for the kinds that the model stores. The derived
/// order is SQLite's order of the types, and the text order is the BINARY one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    /// NULL.
    Null,
    /// INTEGER.
    Int(i64),
    /// TEXT, as bytes.
    Text(Vec<u8>),
}

impl Value {
    /// The value as an integer: NULL and text that is not a number are 0.
    fn as_int(&self) -> i64 {
        match self {
            Value::Int(i) => *i,
            Value::Text(t) => std::str::from_utf8(t)
                .ok()
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(0),
            Value::Null => 0,
        }
    }

    /// SQLite's truth value: `Some(false)` and `Some(true)`, or `None` for NULL.
    fn truth(&self) -> Option<bool> {
        match self {
            Value::Null => None,
            other => Some(other.as_int() != 0),
        }
    }
}

/// The result of an error in the model, as the SQLite result code.
type Res<T> = Result<T, i32>;

/// `SQLITE_MISMATCH` and the other failures of the model use `SQLITE_ERROR`,
/// except for constraint violations.
fn fail<T>() -> Res<T> {
    Err(SQLITE_ERROR)
}

/// A column of a table.
#[derive(Clone, Debug)]
struct ColumnDef {
    name: String,
    is_integer: bool,
    primary_key: bool,
    autoincrement: bool,
    not_null: bool,
    default: Value,
}

/// A table of the database.
#[derive(Clone, Debug)]
struct Table {
    /// The statement that created the table, as the `sql` column of
    /// `sqlite_schema` shows it.
    sql: String,
    columns: Vec<ColumnDef>,
    /// The rows by rowid. Each row has a value for every column.
    rows: BTreeMap<i64, Vec<Value>>,
    /// The largest rowid ever stored, for `AUTOINCREMENT`.
    seq: i64,
}

impl Table {
    /// The index of the column named `name`, compared without case.
    fn column_index(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// The rowid alias column, if the table has one.
    fn rowid_alias(&self) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.is_integer && c.primary_key)
    }

    fn has_autoincrement(&self) -> bool {
        self.columns.iter().any(|c| c.autoincrement)
    }
}

/// The state that all statements of one database share.
#[derive(Debug, Default)]
pub struct DbState {
    tables: BTreeMap<String, Table>,
    /// Index name, and the table and statement of the index.
    indexes: BTreeMap<String, (String, String)>,
    last_insert_rowid: i64,
    last_change_count: i64,
    /// The message of the last failed statement, as `GetErrorMessage` gives it.
    /// The model has no SQLite error text, so the message names the result code.
    last_error_message: Option<String>,
}

// ---------------------------------------------------------------------------
// Tokens and parsing.

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    Int(i64),
    Str(Vec<u8>),
    /// `?`.
    Param,
    /// `:name`.
    Named(String),
    Sym(&'static str),
}

fn tokenize(sql: &str) -> Option<Vec<Tok>> {
    let bytes = sql.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(Tok::Word(sql[start..i].to_owned()));
        } else if c.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            toks.push(Tok::Int(sql[start..i].parse().ok()?));
        } else if c == b'\'' {
            i += 1;
            let mut text = Vec::new();
            loop {
                let &b = bytes.get(i)?;
                i += 1;
                if b == b'\'' {
                    if bytes.get(i) == Some(&b'\'') {
                        text.push(b'\'');
                        i += 1;
                        continue;
                    }
                    break;
                }
                text.push(b);
            }
            toks.push(Tok::Str(text));
        } else if c == b'?' {
            toks.push(Tok::Param);
            i += 1;
        } else if c == b':' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_alphabetic()) {
            let start = i + 1;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(Tok::Named(sql[start..i].to_owned()));
        } else {
            let two = sql.get(i..i + 2);
            let (sym, len) = match two {
                Some("<>") => ("<>", 2),
                Some("!=") => ("!=", 2),
                Some("<=") => ("<=", 2),
                Some(">=") => (">=", 2),
                _ => match c {
                    b'(' => ("(", 1),
                    b')' => (")", 1),
                    b',' => (",", 1),
                    b'=' => ("=", 1),
                    b'<' => ("<", 1),
                    b'>' => (">", 1),
                    b'.' => (".", 1),
                    b'*' => ("*", 1),
                    b';' => (";", 1),
                    b'-' => ("-", 1),
                    _ => return None,
                },
            };
            toks.push(Tok::Sym(sym));
            i += len;
        }
    }
    Some(toks)
}

/// The words that end a table reference or an expression.
const CLAUSE_WORDS: [&str; 9] = [
    "WHERE", "GROUP", "ORDER", "LIMIT", "JOIN", "ON", "AND", "OR", "SET",
];

#[derive(Clone, Debug)]
enum Expr {
    Lit(Value),
    /// A parameter, numbered from 1.
    Param(usize),
    Column {
        qualifier: Option<String>,
        name: String,
    },
    Cmp(CmpOp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    In(Box<Expr>, InList),
    /// `substr` or `length`, in lower case.
    Func(String, Vec<Expr>),
    /// `COUNT`, `SUM` or `MAX`. `arg` is `None` for `COUNT(*)`.
    Agg(AggKind, Option<Box<Expr>>),
}

#[derive(Clone, Copy, Debug)]
enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AggKind {
    Count,
    Sum,
    Max,
}

#[derive(Clone, Debug)]
enum InList {
    Values(Vec<Expr>),
    Select(Box<Select>),
}

#[derive(Clone, Debug)]
struct TableRef {
    name: String,
    alias: Option<String>,
}

#[derive(Clone, Debug)]
struct Select {
    items: Vec<Expr>,
    from: TableRef,
    /// Each join with its `ON` condition.
    joins: Vec<(TableRef, Expr)>,
    where_clause: Option<Expr>,
    group_by: Vec<Expr>,
    order_by: Vec<(Expr, bool)>,
    limit: Option<Expr>,
}

#[derive(Clone, Debug)]
enum InsertSource {
    Values(Vec<Expr>),
    Select(Box<Select>),
}

#[derive(Clone, Debug)]
enum Stmt {
    CreateTable {
        name: String,
        sql: String,
        columns: Vec<ColumnDef>,
        if_not_exists: bool,
    },
    CreateIndex {
        name: String,
        table: String,
        sql: String,
        if_not_exists: bool,
    },
    DropTable(String),
    AlterRename {
        from: String,
        to: String,
    },
    Insert {
        table: String,
        replace: bool,
        columns: Option<Vec<String>>,
        source: InsertSource,
    },
    Update {
        table: String,
        sets: Vec<(String, Expr)>,
        pred: Option<Expr>,
    },
    Delete {
        table: String,
        pred: Option<Expr>,
    },
    Select(Box<Select>),
}

/// A parsed statement with the number of its parameters.
#[derive(Clone, Debug)]
struct Parsed {
    stmt: Stmt,
    param_count: usize,
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    next_param: usize,
    named_params: Vec<(String, usize)>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    /// True if the next token is the word `kw`, compared without case.
    fn at_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(w)) if w.eq_ignore_ascii_case(kw))
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.at_kw(kw) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_kw(&mut self, kw: &str) -> Option<()> {
        self.eat_kw(kw).then_some(())
    }

    fn eat_sym(&mut self, sym: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Sym(s)) if *s == sym) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_sym(&mut self, sym: &str) -> Option<()> {
        self.eat_sym(sym).then_some(())
    }

    fn word(&mut self) -> Option<String> {
        match self.next()? {
            Tok::Word(w) => Some(w),
            _ => None,
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn statement(&mut self) -> Option<Stmt> {
        if self.eat_kw("CREATE") {
            if self.eat_kw("TABLE") {
                return self.create_table();
            }
            self.expect_kw("INDEX")?;
            return self.create_index();
        }
        if self.eat_kw("DROP") {
            self.expect_kw("TABLE")?;
            return Some(Stmt::DropTable(self.word()?));
        }
        if self.eat_kw("ALTER") {
            self.expect_kw("TABLE")?;
            let from = self.word()?;
            self.expect_kw("RENAME")?;
            self.expect_kw("TO")?;
            return Some(Stmt::AlterRename {
                from,
                to: self.word()?,
            });
        }
        if self.eat_kw("INSERT") {
            let replace = if self.eat_kw("OR") {
                self.expect_kw("REPLACE")?;
                true
            } else {
                false
            };
            self.expect_kw("INTO")?;
            let table = self.word()?;
            let columns = if self.eat_sym("(") {
                Some(self.name_list()?)
            } else {
                None
            };
            let source = if self.eat_kw("VALUES") {
                self.expect_sym("(")?;
                let values = self.expr_list()?;
                self.expect_sym(")")?;
                InsertSource::Values(values)
            } else {
                InsertSource::Select(Box::new(self.select()?))
            };
            return Some(Stmt::Insert {
                table,
                replace,
                columns,
                source,
            });
        }
        if self.eat_kw("UPDATE") {
            let table = self.word()?;
            self.expect_kw("SET")?;
            let mut sets = Vec::new();
            loop {
                let column = self.word()?;
                self.expect_sym("=")?;
                sets.push((column, self.expr()?));
                if !self.eat_sym(",") {
                    break;
                }
            }
            let pred = if self.eat_kw("WHERE") {
                Some(self.expr()?)
            } else {
                None
            };
            return Some(Stmt::Update { table, sets, pred });
        }
        if self.eat_kw("DELETE") {
            self.expect_kw("FROM")?;
            let table = self.word()?;
            let pred = if self.eat_kw("WHERE") {
                Some(self.expr()?)
            } else {
                None
            };
            return Some(Stmt::Delete { table, pred });
        }
        if self.at_kw("SELECT") {
            return Some(Stmt::Select(Box::new(self.select()?)));
        }
        None
    }

    fn create_table(&mut self) -> Option<Stmt> {
        let if_not_exists = self.eat_if_not_exists()?;
        let name = self.word()?;
        self.expect_sym("(")?;
        let mut columns = Vec::new();
        loop {
            columns.push(self.column_def()?);
            if !self.eat_sym(",") {
                break;
            }
        }
        self.expect_sym(")")?;
        Some(Stmt::CreateTable {
            name,
            sql: String::new(),
            columns,
            if_not_exists,
        })
    }

    /// `name type [PRIMARY KEY [AUTOINCREMENT]] [NOT NULL] [DEFAULT literal]`.
    fn column_def(&mut self) -> Option<ColumnDef> {
        let name = self.word()?;
        let mut def = ColumnDef {
            name,
            is_integer: false,
            primary_key: false,
            autoincrement: false,
            not_null: false,
            default: Value::Null,
        };
        let type_name = self.word()?;
        def.is_integer = type_name.eq_ignore_ascii_case("INTEGER");
        loop {
            if self.eat_kw("PRIMARY") {
                self.expect_kw("KEY")?;
                def.primary_key = true;
                def.autoincrement = self.eat_kw("AUTOINCREMENT");
            } else if self.eat_kw("NOT") {
                self.expect_kw("NULL")?;
                def.not_null = true;
            } else if self.eat_kw("DEFAULT") {
                def.default = self.literal()?;
            } else {
                break;
            }
        }
        Some(def)
    }

    fn literal(&mut self) -> Option<Value> {
        let negative = self.eat_sym("-");
        match self.next()? {
            Tok::Int(i) => Some(Value::Int(if negative { -i } else { i })),
            Tok::Str(s) if !negative => Some(Value::Text(s)),
            Tok::Word(w) if w.eq_ignore_ascii_case("NULL") && !negative => Some(Value::Null),
            _ => None,
        }
    }

    /// `IF NOT EXISTS`, if it is there.
    fn eat_if_not_exists(&mut self) -> Option<bool> {
        if self.eat_kw("IF") {
            self.expect_kw("NOT")?;
            self.expect_kw("EXISTS")?;
            return Some(true);
        }
        Some(false)
    }

    fn create_index(&mut self) -> Option<Stmt> {
        let if_not_exists = self.eat_if_not_exists()?;
        let name = self.word()?;
        self.expect_kw("ON")?;
        let table = self.word()?;
        self.expect_sym("(")?;
        self.name_list()?;
        Some(Stmt::CreateIndex {
            name,
            table,
            sql: String::new(),
            if_not_exists,
        })
    }

    /// Names separated by commas, up to and including the closing parenthesis.
    fn name_list(&mut self) -> Option<Vec<String>> {
        let mut names = vec![self.word()?];
        while self.eat_sym(",") {
            names.push(self.word()?);
        }
        self.expect_sym(")")?;
        Some(names)
    }

    fn expr_list(&mut self) -> Option<Vec<Expr>> {
        let mut exprs = vec![self.expr()?];
        while self.eat_sym(",") {
            exprs.push(self.expr()?);
        }
        Some(exprs)
    }

    fn select(&mut self) -> Option<Select> {
        self.expect_kw("SELECT")?;
        let mut items = vec![self.expr()?];
        while self.eat_sym(",") {
            items.push(self.expr()?);
        }
        self.expect_kw("FROM")?;
        let from = self.table_ref()?;
        let mut joins = Vec::new();
        while self.eat_kw("JOIN") {
            let table = self.table_ref()?;
            self.expect_kw("ON")?;
            joins.push((table, self.expr()?));
        }
        let where_clause = if self.eat_kw("WHERE") {
            Some(self.expr()?)
        } else {
            None
        };
        let mut group_by = Vec::new();
        if self.eat_kw("GROUP") {
            self.expect_kw("BY")?;
            group_by = self.expr_list()?;
        }
        let mut order_by = Vec::new();
        if self.eat_kw("ORDER") {
            self.expect_kw("BY")?;
            loop {
                let e = self.expr()?;
                let desc = if self.eat_kw("DESC") {
                    true
                } else {
                    self.eat_kw("ASC");
                    false
                };
                order_by.push((e, desc));
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        let limit = if self.eat_kw("LIMIT") {
            Some(self.expr()?)
        } else {
            None
        };
        Some(Select {
            items,
            from,
            joins,
            where_clause,
            group_by,
            order_by,
            limit,
        })
    }

    /// A table name, with an optional alias.
    fn table_ref(&mut self) -> Option<TableRef> {
        let name = self.word()?;
        let candidate = match self.peek() {
            Some(Tok::Word(w)) if !CLAUSE_WORDS.iter().any(|k| w.eq_ignore_ascii_case(k)) => {
                Some(w.clone())
            }
            _ => None,
        };
        let alias = candidate.inspect(|_| self.pos += 1);
        Some(TableRef { name, alias })
    }

    fn expr(&mut self) -> Option<Expr> {
        let mut left = self.and_expr()?;
        while self.eat_kw("OR") {
            left = Expr::Or(Box::new(left), Box::new(self.and_expr()?));
        }
        Some(left)
    }

    fn and_expr(&mut self) -> Option<Expr> {
        let mut left = self.cmp_expr()?;
        while self.eat_kw("AND") {
            left = Expr::And(Box::new(left), Box::new(self.cmp_expr()?));
        }
        Some(left)
    }

    fn cmp_expr(&mut self) -> Option<Expr> {
        let left = self.primary()?;
        if self.eat_kw("IN") {
            self.expect_sym("(")?;
            let list = if self.at_kw("SELECT") {
                let select = self.select()?;
                self.expect_sym(")")?;
                InList::Select(Box::new(select))
            } else {
                let values = self.expr_list()?;
                self.expect_sym(")")?;
                InList::Values(values)
            };
            return Some(Expr::In(Box::new(left), list));
        }
        // No operator (the end of the input or a `,`) leaves the left side alone.
        let op = match self.peek() {
            Some(Tok::Sym("=")) => CmpOp::Eq,
            Some(Tok::Sym("<>")) | Some(Tok::Sym("!=")) => CmpOp::Ne,
            Some(Tok::Sym("<")) => CmpOp::Lt,
            Some(Tok::Sym("<=")) => CmpOp::Le,
            Some(Tok::Sym(">")) => CmpOp::Gt,
            Some(Tok::Sym(">=")) => CmpOp::Ge,
            _ => return Some(left),
        };
        self.pos += 1;
        Some(Expr::Cmp(op, Box::new(left), Box::new(self.primary()?)))
    }

    fn primary(&mut self) -> Option<Expr> {
        match self.next()? {
            Tok::Int(i) => Some(Expr::Lit(Value::Int(i))),
            Tok::Str(s) => Some(Expr::Lit(Value::Text(s))),
            Tok::Sym("-") => match self.next()? {
                Tok::Int(i) => Some(Expr::Lit(Value::Int(-i))),
                _ => None,
            },
            Tok::Sym("(") => {
                let e = self.expr()?;
                self.expect_sym(")")?;
                Some(e)
            }
            Tok::Param => {
                self.next_param += 1;
                Some(Expr::Param(self.next_param))
            }
            Tok::Named(name) => {
                if let Some((_, index)) = self.named_params.iter().find(|(n, _)| *n == name) {
                    return Some(Expr::Param(*index));
                }
                self.next_param += 1;
                self.named_params.push((name, self.next_param));
                Some(Expr::Param(self.next_param))
            }
            Tok::Word(w) => {
                if w.eq_ignore_ascii_case("NULL") {
                    return Some(Expr::Lit(Value::Null));
                }
                let agg = if w.eq_ignore_ascii_case("COUNT") {
                    Some(AggKind::Count)
                } else if w.eq_ignore_ascii_case("SUM") {
                    Some(AggKind::Sum)
                } else if w.eq_ignore_ascii_case("MAX") {
                    Some(AggKind::Max)
                } else {
                    None
                };
                if let Some(kind) = agg {
                    self.expect_sym("(")?;
                    let arg = if self.eat_sym("*") {
                        None
                    } else {
                        Some(Box::new(self.expr()?))
                    };
                    self.expect_sym(")")?;
                    return Some(Expr::Agg(kind, arg));
                }
                if self.eat_sym("(") {
                    let lower = w.to_ascii_lowercase();
                    if lower != "substr" && lower != "length" {
                        return None;
                    }
                    let mut args = Vec::new();
                    if !self.eat_sym(")") {
                        args = self.expr_list()?;
                        self.expect_sym(")")?;
                    }
                    return Some(Expr::Func(lower, args));
                }
                if self.eat_sym(".") {
                    let name = self.word()?;
                    return Some(Expr::Column {
                        qualifier: Some(w),
                        name,
                    });
                }
                Some(Expr::Column {
                    qualifier: None,
                    name: w,
                })
            }
            Tok::Sym(_) => None,
        }
    }
}

/// Parses the statement `sql`. Returns `None` for any text that the model does
/// not understand.
fn parse(sql: &str) -> Option<Parsed> {
    let toks = tokenize(sql)?;
    let mut parser = Parser {
        toks,
        pos: 0,
        next_param: 0,
        named_params: Vec::new(),
    };
    let mut stmt = parser.statement()?;
    parser.eat_sym(";");
    if !parser.at_end() {
        return None;
    }
    // The text of a CREATE statement is kept as the schema shows it.
    match &mut stmt {
        Stmt::CreateTable { sql: text, .. } | Stmt::CreateIndex { sql: text, .. } => {
            *text = sql.trim().to_owned();
        }
        _ => {}
    }
    Some(Parsed {
        stmt,
        param_count: parser.next_param,
    })
}

// ---------------------------------------------------------------------------
// Evaluation.

/// One table of the current row of a query: its alias, its columns and values.
#[derive(Clone, Debug)]
struct Bound {
    alias: String,
    table: String,
    columns: Vec<String>,
    values: Vec<Value>,
}

/// The tables of the current row of a query.
type Env = Vec<Bound>;

/// What an expression is evaluated against.
struct Ctx<'a> {
    state: &'a DbState,
    params: &'a [Value],
}

impl Ctx<'_> {
    fn param(&self, index: usize) -> Value {
        index
            .checked_sub(1)
            .and_then(|i| self.params.get(i))
            .cloned()
            .unwrap_or(Value::Null)
    }
}

/// The columns and rows of a table, or of the `sqlite_schema` table.
fn table_rows(state: &DbState, name: &str) -> Res<(Vec<String>, Vec<Vec<Value>>)> {
    if name.eq_ignore_ascii_case("sqlite_schema") {
        let columns = ["type", "name", "tbl_name", "rootpage", "sql"]
            .map(str::to_owned)
            .to_vec();
        let mut rows = Vec::new();
        for (table_name, table) in &state.tables {
            rows.push(vec![
                Value::Text(b"table".to_vec()),
                Value::Text(table_name.clone().into_bytes()),
                Value::Text(table_name.clone().into_bytes()),
                Value::Int(0),
                Value::Text(table.sql.clone().into_bytes()),
            ]);
        }
        for (index_name, (table_name, sql)) in &state.indexes {
            rows.push(vec![
                Value::Text(b"index".to_vec()),
                Value::Text(index_name.clone().into_bytes()),
                Value::Text(table_name.clone().into_bytes()),
                Value::Int(0),
                Value::Text(sql.clone().into_bytes()),
            ]);
        }
        return Ok((columns, rows));
    }
    let table = state.tables.get(name).ok_or(SQLITE_ERROR)?;
    let columns = table.columns.iter().map(|c| c.name.clone()).collect();
    let rows = table.rows.values().cloned().collect();
    Ok((columns, rows))
}

/// Evaluates `expr` in `env`. In an aggregate context, `group` holds the rows
/// of the group, and an aggregate runs over them.
fn eval(ctx: &Ctx, expr: &Expr, env: Option<&Env>, group: Option<&[Env]>) -> Res<Value> {
    Ok(match expr {
        Expr::Lit(v) => v.clone(),
        Expr::Param(i) => ctx.param(*i),
        Expr::Column { qualifier, name } => {
            let Some(env) = env else {
                return Ok(Value::Null);
            };
            let mut found = None;
            for bound in env {
                let matches_table = match qualifier {
                    None => true,
                    Some(q) => {
                        bound.alias.eq_ignore_ascii_case(q) || bound.table.eq_ignore_ascii_case(q)
                    }
                };
                if !matches_table {
                    continue;
                }
                if let Some(i) = bound
                    .columns
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(name))
                {
                    if found.is_some() && qualifier.is_none() {
                        return fail(); // Ambiguous column name.
                    }
                    found = Some(bound.values[i].clone());
                    if qualifier.is_some() {
                        break;
                    }
                }
            }
            found.ok_or(SQLITE_ERROR)?
        }
        Expr::Cmp(op, l, r) => {
            let l = eval(ctx, l, env, group)?;
            let r = eval(ctx, r, env, group)?;
            if l == Value::Null || r == Value::Null {
                return Ok(Value::Null);
            }
            let holds = match op {
                CmpOp::Eq => l == r,
                CmpOp::Ne => l != r,
                CmpOp::Lt => l < r,
                CmpOp::Le => l <= r,
                CmpOp::Gt => l > r,
                CmpOp::Ge => l >= r,
            };
            Value::Int(i64::from(holds))
        }
        Expr::And(l, r) => {
            let l = eval(ctx, l, env, group)?.truth();
            let r = eval(ctx, r, env, group)?.truth();
            match (l, r) {
                (Some(false), _) | (_, Some(false)) => Value::Int(0),
                (Some(true), Some(true)) => Value::Int(1),
                _ => Value::Null,
            }
        }
        Expr::Or(l, r) => {
            let l = eval(ctx, l, env, group)?.truth();
            let r = eval(ctx, r, env, group)?.truth();
            match (l, r) {
                (Some(true), _) | (_, Some(true)) => Value::Int(1),
                (Some(false), Some(false)) => Value::Int(0),
                _ => Value::Null,
            }
        }
        Expr::In(value, list) => {
            let v = eval(ctx, value, env, group)?;
            if v == Value::Null {
                return Ok(Value::Null);
            }
            let candidates = match list {
                InList::Values(values) => values
                    .iter()
                    .map(|e| eval(ctx, e, env, group))
                    .collect::<Res<Vec<_>>>()?,
                InList::Select(select) => run_select(ctx.state, ctx.params, select)?
                    .into_iter()
                    .map(|row| row.into_iter().next().unwrap_or(Value::Null))
                    .collect(),
            };
            if candidates.contains(&v) {
                Value::Int(1)
            } else {
                Value::Int(0)
            }
        }
        Expr::Func(name, args) => {
            let values = args
                .iter()
                .map(|e| eval(ctx, e, env, group))
                .collect::<Res<Vec<_>>>()?;
            match (name.as_str(), values.as_slice()) {
                ("length", [Value::Null]) => Value::Null,
                ("length", [Value::Text(t)]) => {
                    let len = std::str::from_utf8(t)
                        .map(|s| s.chars().count())
                        .unwrap_or(t.len());
                    Value::Int(i64::try_from(len).unwrap_or(i64::MAX))
                }
                ("length", [Value::Int(i)]) => {
                    Value::Int(i64::try_from(i.to_string().len()).unwrap_or(0))
                }
                ("substr", [Value::Null, ..]) => Value::Null,
                ("substr", [Value::Text(t), Value::Int(start), Value::Int(len)]) => {
                    // 1-based start, counted in bytes. Negative starts and
                    // lengths are not modeled.
                    if *start < 1 || *len < 0 {
                        return fail();
                    }
                    let begin = usize::try_from(*start - 1)
                        .unwrap_or(usize::MAX)
                        .min(t.len());
                    let count = usize::try_from(*len).unwrap_or(usize::MAX);
                    let end = begin.saturating_add(count).min(t.len());
                    Value::Text(t[begin..end].to_vec())
                }
                _ => return fail(),
            }
        }
        Expr::Agg(kind, arg) => {
            let Some(group) = group else {
                return fail(); // An aggregate outside a grouped query is not modeled.
            };
            match (kind, arg) {
                (AggKind::Count, None) => Value::Int(i64::try_from(group.len()).unwrap_or(0)),
                (AggKind::Count, Some(arg)) => {
                    let mut n = 0i64;
                    for row in group {
                        if eval(ctx, arg, Some(row), None)? != Value::Null {
                            n += 1;
                        }
                    }
                    Value::Int(n)
                }
                (AggKind::Sum, Some(arg)) => {
                    let mut sum: Option<i64> = None;
                    for row in group {
                        match eval(ctx, arg, Some(row), None)? {
                            Value::Null => {}
                            v => {
                                sum = Some(sum.unwrap_or(0).wrapping_add(v.as_int()));
                            }
                        }
                    }
                    sum.map_or(Value::Null, Value::Int)
                }
                (AggKind::Max, Some(arg)) => {
                    let mut best = Value::Null;
                    for row in group {
                        let v = eval(ctx, arg, Some(row), None)?;
                        if v != Value::Null && (best == Value::Null || v > best) {
                            best = v;
                        }
                    }
                    best
                }
                _ => return fail(),
            }
        }
    })
}

/// True if `expr` holds an aggregate function.
fn has_aggregate(expr: &Expr) -> bool {
    match expr {
        Expr::Agg(..) => true,
        Expr::Cmp(_, l, r) | Expr::And(l, r) | Expr::Or(l, r) => {
            has_aggregate(l) || has_aggregate(r)
        }
        Expr::In(v, _) => has_aggregate(v),
        Expr::Func(_, args) => args.iter().any(has_aggregate),
        _ => false,
    }
}

/// Runs a SELECT and returns its rows.
fn run_select(state: &DbState, params: &[Value], select: &Select) -> Res<Vec<Vec<Value>>> {
    let ctx = Ctx { state, params };
    // The rows of the FROM table, then the joins as nested loops.
    let (columns, rows) = table_rows(state, &select.from.name)?;
    let alias = select
        .from
        .alias
        .clone()
        .unwrap_or_else(|| select.from.name.clone());
    let mut envs: Vec<Env> = rows
        .into_iter()
        .map(|values| {
            vec![Bound {
                alias: alias.clone(),
                table: select.from.name.clone(),
                columns: columns.clone(),
                values,
            }]
        })
        .collect();
    for (table, on) in &select.joins {
        let (columns, rows) = table_rows(state, &table.name)?;
        let alias = table.alias.clone().unwrap_or_else(|| table.name.clone());
        let mut joined = Vec::new();
        for env in &envs {
            for values in &rows {
                let mut next = env.clone();
                next.push(Bound {
                    alias: alias.clone(),
                    table: table.name.clone(),
                    columns: columns.clone(),
                    values: values.clone(),
                });
                if eval(&ctx, on, Some(&next), None)?.truth() == Some(true) {
                    joined.push(next);
                }
            }
        }
        envs = joined;
    }
    if let Some(pred) = &select.where_clause {
        let mut kept = Vec::new();
        for env in envs {
            if eval(&ctx, pred, Some(&env), None)?.truth() == Some(true) {
                kept.push(env);
            }
        }
        envs = kept;
    }
    let grouped = !select.group_by.is_empty() || select.items.iter().any(has_aggregate);
    let mut out: Vec<Vec<Value>> = Vec::new();
    if grouped {
        if !select.order_by.is_empty() {
            return fail(); // Ordering of grouped rows is not modeled.
        }
        // Groups in the order of their keys.
        let mut groups: BTreeMap<Vec<Value>, Vec<Env>> = BTreeMap::new();
        if select.group_by.is_empty() {
            groups.insert(Vec::new(), envs);
        } else {
            for env in envs {
                let key = select
                    .group_by
                    .iter()
                    .map(|e| eval(&ctx, e, Some(&env), None))
                    .collect::<Res<Vec<_>>>()?;
                groups.entry(key).or_default().push(env);
            }
        }
        for group in groups.values() {
            let first = group.first();
            let mut row = Vec::new();
            for item in &select.items {
                row.push(eval(&ctx, item, first, Some(group.as_slice()))?);
            }
            out.push(row);
        }
    } else {
        if !select.order_by.is_empty() {
            let mut keyed = Vec::new();
            for env in envs {
                let mut keys = Vec::new();
                for (e, _) in &select.order_by {
                    keys.push(eval(&ctx, e, Some(&env), None)?);
                }
                keyed.push((keys, env));
            }
            // Stable, so that rows with equal keys stay in their order.
            keyed.sort_by(|(a, _), (b, _)| {
                for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                    let desc = select.order_by.get(i).is_some_and(|(_, d)| *d);
                    let ord = if desc { y.cmp(x) } else { x.cmp(y) };
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                }
                std::cmp::Ordering::Equal
            });
            envs = keyed.into_iter().map(|(_, env)| env).collect();
        }
        for env in &envs {
            let mut row = Vec::new();
            for item in &select.items {
                row.push(eval(&ctx, item, Some(env), None)?);
            }
            out.push(row);
        }
    }
    if let Some(limit) = &select.limit {
        let n = eval(&ctx, limit, None, None)?.as_int();
        if let Ok(n) = usize::try_from(n) {
            out.truncate(n);
        }
    }
    Ok(out)
}

/// Turns the value of a column of `table` into the stored form, applying the
/// rules of the column: the rowid alias, `NOT NULL` and the type of the value.
fn check_value(column: &ColumnDef, value: Value) -> Res<Value> {
    if value == Value::Null && column.not_null {
        return Err(SQLITE_CONSTRAINT);
    }
    if column.is_integer && !matches!(value, Value::Int(_) | Value::Null) {
        return Err(SQLITE_ERROR);
    }
    Ok(value)
}

/// Inserts `values` (already in the order of `columns`, or of the table when
/// `columns` is `None`) into `table_name`.
fn insert_row(
    state: &mut DbState,
    table_name: &str,
    columns: Option<&[String]>,
    values: Vec<Value>,
    replace: bool,
) -> Res<i64> {
    let table = state.tables.get_mut(table_name).ok_or(SQLITE_ERROR)?;
    let mut row: Vec<Value> = table.columns.iter().map(|c| c.default.clone()).collect();
    match columns {
        None => {
            if values.len() != table.columns.len() {
                return fail();
            }
            row = values;
        }
        Some(names) => {
            if names.len() != values.len() {
                return fail();
            }
            for (name, value) in names.iter().zip(values) {
                let index = table.column_index(name).ok_or(SQLITE_ERROR)?;
                row[index] = value;
            }
        }
    }
    let alias = table.rowid_alias();
    let explicit_rowid = match alias {
        Some(i) => match &row[i] {
            Value::Int(r) => Some(*r),
            Value::Null => None,
            _ => return fail(),
        },
        None => None,
    };
    let rowid = match explicit_rowid {
        Some(r) => r,
        None => {
            let max_row = table.rows.keys().next_back().copied().unwrap_or(0);
            let base = if table.has_autoincrement() {
                max_row.max(table.seq)
            } else {
                max_row
            };
            base.checked_add(1).ok_or(SQLITE_ERROR)?
        }
    };
    if let Some(i) = alias {
        row[i] = Value::Int(rowid);
    }
    for (column, value) in table.columns.iter().zip(row.iter_mut()) {
        let taken = std::mem::replace(value, Value::Null);
        *value = check_value(column, taken)?;
    }
    if table.rows.contains_key(&rowid) && !replace {
        return Err(SQLITE_CONSTRAINT);
    }
    table.rows.insert(rowid, row);
    table.seq = table.seq.max(rowid);
    state.last_insert_rowid = rowid;
    state.last_change_count = 1;
    Ok(rowid)
}

/// Executes a parsed statement. `params` holds the bound values, numbered from
/// 1 at index 0.
fn execute_write(state: &mut DbState, stmt: &Stmt, params: &[Value]) -> Res<()> {
    state.last_change_count = 0;
    match stmt {
        Stmt::CreateTable {
            name,
            sql,
            columns,
            if_not_exists,
        } => {
            if state.tables.contains_key(name) {
                // `IF NOT EXISTS` leaves an existing table alone.
                return if *if_not_exists { Ok(()) } else { fail() };
            }
            state.tables.insert(
                name.clone(),
                Table {
                    sql: sql.clone(),
                    columns: columns.clone(),
                    rows: BTreeMap::new(),
                    seq: 0,
                },
            );
        }
        Stmt::CreateIndex {
            name,
            table,
            sql,
            if_not_exists,
        } => {
            if !state.tables.contains_key(table) {
                return fail();
            }
            if state.indexes.contains_key(name) {
                // `IF NOT EXISTS` leaves an existing index alone.
                return if *if_not_exists { Ok(()) } else { fail() };
            }
            state
                .indexes
                .insert(name.clone(), (table.clone(), sql.clone()));
        }
        Stmt::DropTable(name) => {
            if state.tables.remove(name).is_none() {
                return fail();
            }
            state.indexes.retain(|_, (table, _)| table != name);
        }
        Stmt::AlterRename { from, to } => {
            if state.tables.contains_key(to) {
                return fail();
            }
            let mut table = state.tables.remove(from).ok_or(SQLITE_ERROR)?;
            // The schema text names the table after the rename.
            table.sql = table.sql.replacen(from.as_str(), to, 1);
            state.tables.insert(to.clone(), table);
            for (table_name, _) in state.indexes.values_mut() {
                if table_name == from {
                    *table_name = to.clone();
                }
            }
        }
        Stmt::Insert {
            table,
            replace,
            columns,
            source,
        } => {
            let ctx_params = params.to_vec();
            let names: Option<Vec<String>> = columns.clone();
            let rows: Vec<Vec<Value>> = match source {
                InsertSource::Values(exprs) => {
                    let ctx = Ctx {
                        state,
                        params: &ctx_params,
                    };
                    let values = exprs
                        .iter()
                        .map(|e| eval(&ctx, e, None, None))
                        .collect::<Res<Vec<_>>>()?;
                    vec![values]
                }
                InsertSource::Select(select) => run_select(state, params, select)?,
            };
            for values in rows {
                insert_row(state, table, names.as_deref(), values, *replace)?;
            }
        }
        Stmt::Update { table, sets, pred } => {
            let (columns, rows) = {
                let t = state.tables.get(table).ok_or(SQLITE_ERROR)?;
                (
                    t.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                    t.rows.clone(),
                )
            };
            let ctx = Ctx { state, params };
            let mut updates: Vec<(i64, Vec<Value>)> = Vec::new();
            for (rowid, values) in rows {
                let env = vec![Bound {
                    alias: table.clone(),
                    table: table.clone(),
                    columns: columns.clone(),
                    values: values.clone(),
                }];
                let matched = match pred {
                    Some(p) => eval(&ctx, p, Some(&env), None)?.truth() == Some(true),
                    None => true,
                };
                if !matched {
                    continue;
                }
                let mut new_values = values.clone();
                for (column, expr) in sets {
                    let index = columns
                        .iter()
                        .position(|c| c.eq_ignore_ascii_case(column))
                        .ok_or(SQLITE_ERROR)?;
                    new_values[index] = eval(&ctx, expr, Some(&env), None)?;
                }
                updates.push((rowid, new_values));
            }
            let t = state.tables.get_mut(table).ok_or(SQLITE_ERROR)?;
            let mut changed = 0i64;
            for (rowid, values) in updates {
                let mut checked = Vec::with_capacity(values.len());
                for (column, value) in t.columns.iter().zip(values) {
                    checked.push(check_value(column, value)?);
                }
                t.rows.insert(rowid, checked);
                changed += 1;
            }
            state.last_change_count = changed;
        }
        Stmt::Delete { table, pred } => {
            let (columns, rows) = {
                let t = state.tables.get(table).ok_or(SQLITE_ERROR)?;
                (
                    t.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                    t.rows.clone(),
                )
            };
            let ctx = Ctx { state, params };
            let mut doomed = Vec::new();
            for (rowid, values) in rows {
                let env = vec![Bound {
                    alias: table.clone(),
                    table: table.clone(),
                    columns: columns.clone(),
                    values,
                }];
                let matched = match pred {
                    Some(p) => eval(&ctx, p, Some(&env), None)?.truth() == Some(true),
                    None => true,
                };
                if matched {
                    doomed.push(rowid);
                }
            }
            let t = state.tables.get_mut(table).ok_or(SQLITE_ERROR)?;
            for rowid in &doomed {
                t.rows.remove(rowid);
            }
            state.last_change_count = i64::try_from(doomed.len()).unwrap_or(i64::MAX);
        }
        Stmt::Select(_) => return fail(),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The statement and the database.

/// A prepared statement of the model.
struct FakeStatement {
    db: Rc<RefCell<DbState>>,
    sql: String,
    parsed: Parsed,
    /// The bound values, numbered from 1 at index 0.
    params: Vec<Value>,
    /// The rows of a SELECT, once it has been stepped.
    rows: Option<Vec<Vec<Value>>>,
    next_row: usize,
    current: Option<Vec<Value>>,
    /// True once a write statement has run.
    executed: bool,
}

impl FakeStatement {
    fn set_param(&mut self, index: i32, value: Value) -> i32 {
        let Ok(index) = usize::try_from(index) else {
            return SQLITE_RANGE;
        };
        if index == 0 || index > self.parsed.param_count {
            return SQLITE_RANGE;
        }
        if self.params.len() < self.parsed.param_count {
            self.params.resize(self.parsed.param_count, Value::Null);
        }
        self.params[index - 1] = value;
        SQLITE_OK
    }

    fn bound_params(&self) -> Vec<Value> {
        let mut params = self.params.clone();
        params.resize(self.parsed.param_count, Value::Null);
        params
    }

    fn select(&self) -> Option<&Select> {
        match &self.parsed.stmt {
            Stmt::Select(select) => Some(select),
            _ => None,
        }
    }

    fn column(&self, column: i32) -> Option<&Value> {
        let row = self.current.as_ref()?;
        usize::try_from(column).ok().and_then(|c| row.get(c))
    }
}

impl SqliteStatement for FakeStatement {
    fn sql(&self) -> String {
        self.sql.clone()
    }

    fn expanded_sql(&self) -> String {
        self.sql.clone()
    }

    fn bind_parameter_count(&self) -> i32 {
        i32::try_from(self.parsed.param_count).unwrap_or(i32::MAX)
    }

    fn column_count(&self) -> i32 {
        self.select()
            .map_or(0, |s| i32::try_from(s.items.len()).unwrap_or(i32::MAX))
    }

    fn data_count(&self) -> i32 {
        self.current
            .as_ref()
            .map_or(0, |row| i32::try_from(row.len()).unwrap_or(i32::MAX))
    }

    fn bind_null(&mut self, index: i32) -> i32 {
        self.set_param(index, Value::Null)
    }

    fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
        self.set_param(index, Value::Int(value))
    }

    fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
        // Reals are not stored by the model.
        SQLITE_ERROR
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        self.set_param(index, Value::Text(value.to_vec()))
    }

    fn bind_blob(&mut self, _index: i32, _value: &[u8]) -> i32 {
        // Blobs are not stored by the model.
        SQLITE_ERROR
    }

    fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
        SQLITE_ERROR
    }

    fn step(&mut self) -> i32 {
        if self.select().is_none() {
            if self.executed {
                return SQLITE_DONE;
            }
            self.executed = true;
            let params = self.bound_params();
            let mut state = self.db.borrow_mut();
            return match execute_write(&mut state, &self.parsed.stmt, &params) {
                Ok(()) => SQLITE_DONE,
                Err(code) => code,
            };
        }
        if self.rows.is_none() {
            let params = self.bound_params();
            let state = self.db.borrow();
            let Some(select) = self.select() else {
                return SQLITE_ERROR;
            };
            match run_select(&state, &params, select) {
                Ok(rows) => self.rows = Some(rows),
                Err(code) => return code,
            }
        }
        let Some(rows) = &self.rows else {
            return SQLITE_ERROR;
        };
        match rows.get(self.next_row) {
            Some(row) => {
                self.current = Some(row.clone());
                self.next_row += 1;
                SQLITE_ROW
            }
            None => {
                self.current = None;
                SQLITE_DONE
            }
        }
    }

    fn reset(&mut self) -> i32 {
        self.rows = None;
        self.next_row = 0;
        self.current = None;
        self.executed = false;
        SQLITE_OK
    }

    fn clear_bindings(&mut self) -> i32 {
        self.params.clear();
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        match self.column(column) {
            Some(Value::Int(_)) => SQLITE_INTEGER,
            Some(Value::Text(_)) => SQLITE_TEXT,
            Some(Value::Null) | None => SQLITE_NULL,
        }
    }

    fn column_int64(&self, column: i32) -> i64 {
        self.column(column).map_or(0, Value::as_int)
    }

    fn column_double(&self, column: i32) -> f64 {
        self.column_int64(column) as f64
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        match self.column(column) {
            Some(Value::Text(t)) => t.clone(),
            Some(Value::Int(i)) => i.to_string().into_bytes(),
            Some(Value::Null) | None => Vec::new(),
        }
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_text(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

/// A database of the model. It is shared by its statements through `Rc`.
pub struct FakeDatabase {
    me: Weak<FakeDatabase>,
    state: Rc<RefCell<DbState>>,
}

impl FakeDatabase {
    /// Creates an empty database.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            me: me.clone(),
            state: Rc::new(RefCell::new(DbState::default())),
        })
    }

    fn prepare(&self, sql: &str) -> StatementRef {
        let me: Weak<dyn DatabaseHost> = self.me.clone();
        match parse(sql) {
            Some(parsed) => {
                let statement = FakeStatement {
                    db: Rc::clone(&self.state),
                    sql: sql.to_owned(),
                    parsed,
                    params: Vec::new(),
                    rows: None,
                    next_row: 0,
                    current: None,
                    executed: false,
                };
                StatementRef::new(Some(me), Some(Box::new(statement)), true)
            }
            None => StatementRef::new(Some(me), None, false),
        }
    }
}

impl DatabaseHost for FakeDatabase {
    fn is_open(&self) -> bool {
        true
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn execute(&self, sql: &str) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(parsed) = parse(sql) else {
            state.last_error_message = Some("unsupported statement".to_owned());
            return false;
        };
        match execute_write(&mut state, &parsed.stmt, &[]) {
            Ok(()) => true,
            Err(code) => {
                state.last_error_message = Some(format!("error code {code}"));
                false
            }
        }
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.state.borrow().tables.contains_key(name)
    }

    fn raze(&self) -> bool {
        false
    }

    fn begin_transaction(&self) -> bool {
        true
    }

    fn commit_transaction(&self) -> bool {
        true
    }

    fn rollback_transaction(&self) {}

    fn on_sqlite_error(&self, _error_code: SqliteErrorCode, _statement: Option<&str>) {}

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        "UrlDatabaseTest"
    }

    fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
}

impl UrlDatabaseHost for FakeDatabase {
    fn last_insert_row_id(&self) -> i64 {
        self.state.borrow().last_insert_rowid
    }

    fn last_change_count(&self) -> i64 {
        self.state.borrow().last_change_count
    }

    fn does_column_exist(&self, table_name: &str, column_name: &str) -> bool {
        let state = self.state.borrow();
        state
            .tables
            .get(table_name)
            .is_some_and(|t| t.column_index(column_name).is_some())
    }

    fn get_error_message(&self) -> Option<String> {
        self.state.borrow().last_error_message.clone()
    }
}
