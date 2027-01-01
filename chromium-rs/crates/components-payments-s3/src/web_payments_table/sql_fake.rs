// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A test-only stand-in for the SQLite connection under `WebPaymentsTable`.
//!
//! It is not SQLite. It runs the statements that `web_payments_table.rs` issues
//! and the statements that the tests of `web_payments_table_unittest.cc` pass to
//! `ExecuteForTest`. Any other text is refused, so a test cannot pass on SQL
//! that is not modeled. The rules that the tests rely on are these:
//!
//! - `CREATE TABLE` (with `IF NOT EXISTS`), `ALTER TABLE ... ADD COLUMN`,
//!   `ALTER TABLE ... RENAME TO`, `DROP TABLE` (with `IF EXISTS`).
//! - A `PRIMARY KEY`, inline or as a table constraint, is unique. A `NOT NULL`
//!   column rejects NULL. A statement that fails changes nothing.
//! - `DEFAULT` fills a column that an `INSERT` does not name, and the rows that
//!   exist when a column is added.
//! - `PRAGMA table_info` gives `cid`, `name`, `type`, `notnull`, `dflt_value`
//!   and `pk`, and no rows for a table that does not exist.
//! - `sqlite_master` lists the tables with `type = 'table'`.
//! - A comparison with NULL is unknown, and `WHERE` keeps only true rows. Values
//!   of different types are never equal. Numbers compare by value, text and
//!   blobs by bytes.
//! - Transactions nest as `sql::Transaction` does: the outermost begin keeps a
//!   copy of the tables, the outermost commit drops it, and a rollback restores
//!   it.
//! - The number of `?` in a statement must equal the number of parameters.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::path::Path;
use std::rc::Rc;

use components_sync_device_info_s1::web_database::WebSqlConnection;
use third_party_api::sql::{Database, Value};

/// A statement that is refused. It changes nothing.
type Refused = ();

/// A column of a table.
#[derive(Clone, Debug)]
struct Column {
    name: String,
    decl_type: String,
    not_null: bool,
    /// The `DEFAULT` value, if there is one.
    default: Option<Value>,
    /// The 1-based position in the primary key, or 0 when the column is not in it.
    pk: usize,
}

/// A table: its columns, and its rows in insertion order.
#[derive(Clone, Debug)]
struct Table {
    name: String,
    columns: Vec<Column>,
    rows: Vec<Vec<Value>>,
}

/// A token of the SQL text.
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Blob(Vec<u8>),
    Integer(i64),
    Param,
    Op(&'static str),
}

/// The operators, longest first where one is a prefix of another.
const OPERATORS: [&str; 12] = [
    "<=", ">=", "!=", "<>", "=", "<", ">", "(", ")", ",", "*", ";",
];

/// Reads the quoted text that starts at `start`, with `''` for a quote. Returns
/// the text and the index after the closing quote.
fn quoted(bytes: &[u8], start: usize) -> Result<(String, usize), Refused> {
    let mut out = Vec::new();
    let mut pos = start + 1;
    loop {
        match bytes.get(pos) {
            None => return Err(()),
            Some(b'\'') if bytes.get(pos + 1) == Some(&b'\'') => {
                out.push(b'\'');
                pos += 2;
            }
            Some(b'\'') => {
                let text = String::from_utf8(out).map_err(|_| ())?;
                return Ok((text, pos + 1));
            }
            Some(&byte) => {
                out.push(byte);
                pos += 1;
            }
        }
    }
}

/// The bytes of a blob literal `x'...'`. Each pair of digits is one byte.
fn decode_hex(hex: &str) -> Result<Vec<u8>, Refused> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            if pair.len() != 2 || !pair.iter().all(u8::is_ascii_hexdigit) {
                return Err(());
            }
            let digits = std::str::from_utf8(pair).map_err(|_| ())?;
            u8::from_str_radix(digits, 16).map_err(|_| ())
        })
        .collect()
}

fn tokenize(sql: &str) -> Result<Vec<Token>, Refused> {
    let bytes = sql.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_whitespace() {
            pos += 1;
        } else if (byte == b'x' || byte == b'X') && bytes.get(pos + 1) == Some(&b'\'') {
            let (hex, next) = quoted(bytes, pos + 1)?;
            tokens.push(Token::Blob(decode_hex(&hex)?));
            pos = next;
        } else if byte == b'\'' {
            let (text, next) = quoted(bytes, pos)?;
            tokens.push(Token::Text(text));
            pos = next;
        } else if byte.is_ascii_digit() {
            let start = pos;
            while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                pos += 1;
            }
            let digits = sql.get(start..pos).ok_or(())?;
            tokens.push(Token::Integer(digits.parse::<i64>().map_err(|_| ())?));
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let start = pos;
            while bytes
                .get(pos)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                pos += 1;
            }
            tokens.push(Token::Word(sql.get(start..pos).ok_or(())?.to_owned()));
        } else if byte == b'?' {
            tokens.push(Token::Param);
            pos += 1;
        } else {
            let rest = sql.get(pos..).ok_or(())?;
            let op = *OPERATORS
                .iter()
                .find(|op| rest.starts_with(**op))
                .ok_or(())?;
            tokens.push(Token::Op(op));
            pos += op.len();
        }
    }
    Ok(tokens)
}

/// The statements of a text, split at `;`. Empty ones are dropped.
fn split_statements(tokens: &[Token]) -> Vec<&[Token]> {
    tokens
        .split(|token| *token == Token::Op(";"))
        .filter(|group| !group.is_empty())
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A `WHERE` condition or a value.
#[derive(Clone, Debug)]
enum Expr {
    Literal(Value),
    /// The parameter at this 0-based index.
    Param(usize),
    Column(String),
    Compare(CompareOp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

/// A `SELECT`. `columns` is `None` for `*`.
#[derive(Debug)]
struct Select {
    columns: Option<Vec<String>>,
    table: String,
    filter: Option<Expr>,
}

#[derive(Debug)]
enum InsertValues {
    Values(Vec<Expr>),
    Select(Select),
}

#[derive(Debug)]
enum Statement {
    CreateTable {
        name: String,
        columns: Vec<Column>,
        if_not_exists: bool,
    },
    AddColumn {
        table: String,
        column: Column,
    },
    RenameTable {
        table: String,
        new_name: String,
    },
    DropTable {
        table: String,
        if_exists: bool,
    },
    Insert {
        table: String,
        columns: Option<Vec<String>>,
        values: InsertValues,
    },
    Select(Select),
    Delete {
        table: String,
        filter: Option<Expr>,
    },
    Update {
        table: String,
        assignments: Vec<(String, Expr)>,
        filter: Option<Expr>,
    },
    TableInfo {
        table: String,
    },
}

/// A recursive-descent parser over one statement. Parameters are numbered in
/// the order of their `?`.
struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    params: usize,
}

impl Parser<'_> {
    fn next_token(&mut self) -> Result<Token, Refused> {
        let token = self.tokens.get(self.pos).cloned().ok_or(())?;
        self.pos += 1;
        Ok(token)
    }

    /// Consumes the words if they come next, case-insensitively.
    fn eat_words(&mut self, words: &[&str]) -> bool {
        let found = words.iter().enumerate().all(|(offset, word)| {
            matches!(
                self.tokens.get(self.pos + offset),
                Some(Token::Word(w)) if w.eq_ignore_ascii_case(word)
            )
        });
        if found {
            self.pos += words.len();
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        self.eat_words(&[word])
    }

    fn expect_word(&mut self, word: &str) -> Result<(), Refused> {
        if self.eat_word(word) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        let found = matches!(self.tokens.get(self.pos), Some(Token::Op(o)) if *o == op);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect_op(&mut self, op: &str) -> Result<(), Refused> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(())
        }
    }

    fn ident(&mut self) -> Result<String, Refused> {
        match self.next_token()? {
            Token::Word(word) => Ok(word),
            _ => Err(()),
        }
    }

    fn ident_list(&mut self) -> Result<Vec<String>, Refused> {
        let mut names = vec![self.ident()?];
        while self.eat_op(",") {
            names.push(self.ident()?);
        }
        Ok(names)
    }

    fn statement(&mut self) -> Result<Statement, Refused> {
        if self.eat_word("CREATE") {
            self.expect_word("TABLE")?;
            return self.create_table();
        }
        if self.eat_word("ALTER") {
            self.expect_word("TABLE")?;
            let table = self.ident()?;
            if self.eat_word("ADD") {
                self.expect_word("COLUMN")?;
                let column = self.column_def()?;
                return Ok(Statement::AddColumn { table, column });
            }
            self.expect_word("RENAME")?;
            self.expect_word("TO")?;
            let new_name = self.ident()?;
            return Ok(Statement::RenameTable { table, new_name });
        }
        if self.eat_word("DROP") {
            self.expect_word("TABLE")?;
            let if_exists = self.eat_words(&["IF", "EXISTS"]);
            let table = self.ident()?;
            return Ok(Statement::DropTable { table, if_exists });
        }
        if self.eat_word("INSERT") {
            self.expect_word("INTO")?;
            let table = self.ident()?;
            let columns = if self.eat_op("(") {
                let names = self.ident_list()?;
                self.expect_op(")")?;
                Some(names)
            } else {
                None
            };
            let values = if self.eat_word("VALUES") {
                self.expect_op("(")?;
                let mut exprs = vec![self.primary()?];
                while self.eat_op(",") {
                    exprs.push(self.primary()?);
                }
                self.expect_op(")")?;
                InsertValues::Values(exprs)
            } else {
                self.expect_word("SELECT")?;
                InsertValues::Select(self.select_rest()?)
            };
            return Ok(Statement::Insert {
                table,
                columns,
                values,
            });
        }
        if self.eat_word("SELECT") {
            return Ok(Statement::Select(self.select_rest()?));
        }
        if self.eat_word("DELETE") {
            self.expect_word("FROM")?;
            let table = self.ident()?;
            let filter = self.where_clause()?;
            return Ok(Statement::Delete { table, filter });
        }
        if self.eat_word("UPDATE") {
            let table = self.ident()?;
            self.expect_word("SET")?;
            let mut assignments = Vec::new();
            loop {
                let column = self.ident()?;
                self.expect_op("=")?;
                assignments.push((column, self.primary()?));
                if !self.eat_op(",") {
                    break;
                }
            }
            let filter = self.where_clause()?;
            return Ok(Statement::Update {
                table,
                assignments,
                filter,
            });
        }
        if self.eat_word("PRAGMA") {
            self.expect_word("table_info")?;
            self.expect_op("(")?;
            let table = self.ident()?;
            self.expect_op(")")?;
            return Ok(Statement::TableInfo { table });
        }
        Err(())
    }

    fn select_rest(&mut self) -> Result<Select, Refused> {
        let columns = if self.eat_op("*") {
            None
        } else {
            Some(self.ident_list()?)
        };
        self.expect_word("FROM")?;
        let table = self.ident()?;
        let filter = self.where_clause()?;
        Ok(Select {
            columns,
            table,
            filter,
        })
    }

    fn where_clause(&mut self) -> Result<Option<Expr>, Refused> {
        if self.eat_word("WHERE") {
            Ok(Some(self.expr()?))
        } else {
            Ok(None)
        }
    }

    fn create_table(&mut self) -> Result<Statement, Refused> {
        let if_not_exists = self.eat_words(&["IF", "NOT", "EXISTS"]);
        let name = self.ident()?;
        self.expect_op("(")?;
        let mut columns = Vec::new();
        let mut key: Vec<String> = Vec::new();
        loop {
            if self.eat_words(&["PRIMARY", "KEY"]) {
                self.expect_op("(")?;
                key = self.ident_list()?;
                self.expect_op(")")?;
            } else {
                columns.push(self.column_def()?);
            }
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op(")")?;
        for (position, key_name) in key.iter().enumerate() {
            let column = columns
                .iter_mut()
                .find(|c| c.name.eq_ignore_ascii_case(key_name))
                .ok_or(())?;
            column.pk = position + 1;
        }
        Ok(Statement::CreateTable {
            name,
            columns,
            if_not_exists,
        })
    }

    fn column_def(&mut self) -> Result<Column, Refused> {
        let name = self.ident()?;
        let typed = match self.tokens.get(self.pos) {
            Some(Token::Word(word))
                if !["NOT", "PRIMARY", "DEFAULT"]
                    .iter()
                    .any(|keyword| word.eq_ignore_ascii_case(keyword)) =>
            {
                Some(word.clone())
            }
            _ => None,
        };
        let mut column = Column {
            name,
            decl_type: String::new(),
            not_null: false,
            default: None,
            pk: 0,
        };
        if let Some(decl_type) = typed {
            self.pos += 1;
            column.decl_type = decl_type;
        }
        loop {
            if self.eat_words(&["NOT", "NULL"]) {
                column.not_null = true;
            } else if self.eat_words(&["PRIMARY", "KEY"]) {
                column.pk = 1;
            } else if self.eat_word("DEFAULT") {
                column.default = Some(self.literal()?);
            } else {
                break;
            }
        }
        Ok(column)
    }

    fn literal(&mut self) -> Result<Value, Refused> {
        match self.primary()? {
            Expr::Literal(value) => Ok(value),
            _ => Err(()),
        }
    }

    fn expr(&mut self) -> Result<Expr, Refused> {
        let mut left = self.and_expr()?;
        while self.eat_word("OR") {
            let right = self.and_expr()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn and_expr(&mut self) -> Result<Expr, Refused> {
        let mut left = self.comparison()?;
        while self.eat_word("AND") {
            let right = self.comparison()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, Refused> {
        let left = self.operand()?;
        let op = if self.eat_op("=") {
            CompareOp::Eq
        } else if self.eat_op("!=") || self.eat_op("<>") {
            CompareOp::Ne
        } else if self.eat_op("<=") {
            CompareOp::Le
        } else if self.eat_op(">=") {
            CompareOp::Ge
        } else if self.eat_op("<") {
            CompareOp::Lt
        } else if self.eat_op(">") {
            CompareOp::Gt
        } else {
            return Ok(left);
        };
        let right = self.operand()?;
        Ok(Expr::Compare(op, Box::new(left), Box::new(right)))
    }

    fn operand(&mut self) -> Result<Expr, Refused> {
        if self.eat_op("(") {
            let inner = self.expr()?;
            self.expect_op(")")?;
            return Ok(inner);
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, Refused> {
        match self.next_token()? {
            Token::Param => {
                let index = self.params;
                self.params += 1;
                Ok(Expr::Param(index))
            }
            Token::Integer(n) => Ok(Expr::Literal(Value::Integer(n))),
            Token::Text(text) => Ok(Expr::Literal(Value::Text(text))),
            Token::Blob(bytes) => Ok(Expr::Literal(Value::Blob(bytes))),
            Token::Word(word) if word.eq_ignore_ascii_case("NULL") => {
                Ok(Expr::Literal(Value::Null))
            }
            Token::Word(word) => Ok(Expr::Column(word)),
            Token::Op(_) => Err(()),
        }
    }
}

/// Parses one statement. Also returns the number of its parameters.
fn parse_statement(tokens: &[Token]) -> Result<(Statement, usize), Refused> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        params: 0,
    };
    let statement = parser.statement()?;
    if parser.pos != tokens.len() {
        return Err(());
    }
    Ok((statement, parser.params))
}

fn find_table<'a>(tables: &'a [Table], name: &str) -> Option<&'a Table> {
    tables
        .iter()
        .find(|table| table.name.eq_ignore_ascii_case(name))
}

fn table_mut<'a>(tables: &'a mut [Table], name: &str) -> Result<&'a mut Table, Refused> {
    tables
        .iter_mut()
        .find(|table| table.name.eq_ignore_ascii_case(name))
        .ok_or(())
}

fn column_index(table: &Table, name: &str) -> Result<usize, Refused> {
    table
        .columns
        .iter()
        .position(|column| column.name.eq_ignore_ascii_case(name))
        .ok_or(())
}

/// The value of a number, or `None` for other types.
fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

/// Orders two values as SQLite does in a comparison. `None` when one is NULL
/// or a number cannot be ordered, such as NaN. Values of different types are
/// ordered by type: numbers, then text, then blobs.
fn compare_values(left: &Value, right: &Value) -> Option<Ordering> {
    fn class(value: &Value) -> Option<u8> {
        match value {
            Value::Null => None,
            Value::Integer(_) | Value::Float(_) => Some(1),
            Value::Text(_) => Some(2),
            Value::Blob(_) => Some(3),
        }
    }
    let (left_class, right_class) = (class(left)?, class(right)?);
    if left_class != right_class {
        return Some(left_class.cmp(&right_class));
    }
    match (left, right) {
        (Value::Integer(x), Value::Integer(y)) => Some(x.cmp(y)),
        (Value::Text(x), Value::Text(y)) => Some(x.as_bytes().cmp(y.as_bytes())),
        (Value::Blob(x), Value::Blob(y)) => Some(x.cmp(y)),
        _ => numeric(left)?.partial_cmp(&numeric(right)?),
    }
}

/// The result of a comparison. `None` is NULL.
fn compare(op: CompareOp, left: &Value, right: &Value) -> Option<bool> {
    let ordering = compare_values(left, right)?;
    Some(match op {
        CompareOp::Eq => ordering == Ordering::Equal,
        CompareOp::Ne => ordering != Ordering::Equal,
        CompareOp::Lt => ordering == Ordering::Less,
        CompareOp::Le => ordering != Ordering::Greater,
        CompareOp::Gt => ordering == Ordering::Greater,
        CompareOp::Ge => ordering != Ordering::Less,
    })
}

/// The truth of a condition, with NULL as `None`.
fn truth(
    expr: &Expr,
    table: &Table,
    row: &[Value],
    params: &[Value],
) -> Result<Option<bool>, Refused> {
    match expr {
        Expr::And(left, right) => {
            let left = truth(left, table, row, params)?;
            let right = truth(right, table, row, params)?;
            Ok(match (left, right) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            })
        }
        Expr::Or(left, right) => {
            let left = truth(left, table, row, params)?;
            let right = truth(right, table, row, params)?;
            Ok(match (left, right) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            })
        }
        Expr::Compare(op, left, right) => {
            let left = eval(left, table, row, params)?;
            let right = eval(right, table, row, params)?;
            Ok(compare(*op, &left, &right))
        }
        other => match eval(other, table, row, params)? {
            Value::Null => Ok(None),
            Value::Integer(n) => Ok(Some(n != 0)),
            _ => Err(()),
        },
    }
}

/// The value of an expression in a row of `table`.
fn eval(expr: &Expr, table: &Table, row: &[Value], params: &[Value]) -> Result<Value, Refused> {
    match expr {
        Expr::Literal(value) => Ok(value.clone()),
        Expr::Param(index) => params.get(*index).cloned().ok_or(()),
        Expr::Column(name) => {
            let position = column_index(table, name)?;
            row.get(position).cloned().ok_or(())
        }
        Expr::Compare(..) | Expr::And(..) | Expr::Or(..) => {
            Ok(match truth(expr, table, row, params)? {
                Some(true) => Value::Integer(1),
                Some(false) => Value::Integer(0),
                None => Value::Null,
            })
        }
    }
}

/// Whether a row passes the `WHERE` condition. No condition passes every row.
fn matches_filter(
    filter: Option<&Expr>,
    table: &Table,
    row: &[Value],
    params: &[Value],
) -> Result<bool, Refused> {
    match filter {
        None => Ok(true),
        Some(expr) => Ok(truth(expr, table, row, params)? == Some(true)),
    }
}

/// The primary key of a row: the values of the key columns, in key order.
fn key_of(table: &Table, row: &[Value]) -> Vec<Value> {
    let mut positions: Vec<(usize, usize)> = table
        .columns
        .iter()
        .enumerate()
        .filter(|(_, column)| column.pk > 0)
        .map(|(index, column)| (column.pk, index))
        .collect();
    positions.sort_unstable();
    positions
        .iter()
        .map(|&(_, index)| row.get(index).cloned().unwrap_or_default())
        .collect()
}

/// Checks a row against the `NOT NULL` and primary key rules of `table`, and
/// against the rows that stay in it.
fn check_row(table: &Table, existing: &[Vec<Value>], row: &[Value]) -> Result<(), Refused> {
    if row.len() != table.columns.len() {
        return Err(());
    }
    for (column, value) in table.columns.iter().zip(row) {
        if column.not_null && *value == Value::Null {
            return Err(());
        }
    }
    let key = key_of(table, row);
    if !key.is_empty() && existing.iter().any(|other| key_of(table, other) == key) {
        return Err(());
    }
    Ok(())
}

/// Checks every row of `rows` against the rows before it.
fn validate_rows(table: &Table, rows: &[Vec<Value>]) -> Result<(), Refused> {
    for (index, row) in rows.iter().enumerate() {
        let before = rows.get(..index).ok_or(())?;
        check_row(table, before, row)?;
    }
    Ok(())
}

/// The row that an `INSERT` writes: the values in the order of `columns`, or
/// of the table when `columns` is `None`. The other columns take their defaults.
fn build_row(
    target: &Table,
    columns: Option<&[String]>,
    values: Vec<Value>,
) -> Result<Vec<Value>, Refused> {
    match columns {
        None => {
            if values.len() != target.columns.len() {
                return Err(());
            }
            Ok(values)
        }
        Some(names) => {
            if names.len() != values.len() {
                return Err(());
            }
            let mut row: Vec<Value> = target
                .columns
                .iter()
                .map(|column| column.default.clone().unwrap_or_default())
                .collect();
            for (name, value) in names.iter().zip(values) {
                let position = column_index(target, name)?;
                *row.get_mut(position).ok_or(())? = value;
            }
            Ok(row)
        }
    }
}

/// The rows that a `SELECT` gives, with the columns it names.
fn select_rows(
    tables: &[Table],
    select: &Select,
    params: &[Value],
) -> Result<Vec<Vec<Value>>, Refused> {
    let master;
    let source: &Table = if select.table.eq_ignore_ascii_case("sqlite_master") {
        master = sqlite_master(tables);
        &master
    } else {
        find_table(tables, &select.table).ok_or(())?
    };
    let positions: Vec<usize> = match &select.columns {
        Some(names) => names
            .iter()
            .map(|name| column_index(source, name))
            .collect::<Result<_, _>>()?,
        None => (0..source.columns.len()).collect(),
    };
    let mut out: Vec<Vec<Value>> = Vec::new();
    for row in &source.rows {
        if !matches_filter(select.filter.as_ref(), source, row, params)? {
            continue;
        }
        out.push(
            positions
                .iter()
                .map(|&index| row.get(index).cloned().unwrap_or_default())
                .collect(),
        );
    }
    Ok(out)
}

/// The `sqlite_master` table of the tables, with the columns `type`, `name`
/// and `tbl_name`.
fn sqlite_master(tables: &[Table]) -> Table {
    let column = |name: &str| Column {
        name: name.to_owned(),
        decl_type: String::new(),
        not_null: false,
        default: None,
        pk: 0,
    };
    Table {
        name: "sqlite_master".to_owned(),
        columns: vec![column("type"), column("name"), column("tbl_name")],
        rows: tables
            .iter()
            .map(|table| {
                vec![
                    Value::Text("table".to_owned()),
                    Value::Text(table.name.clone()),
                    Value::Text(table.name.clone()),
                ]
            })
            .collect(),
    }
}

/// The state of the connection: its tables, its transactions and its versions.
#[derive(Default)]
struct State {
    open: bool,
    tables: Vec<Table>,
    /// The tables at the outermost `BEGIN`, which a rollback restores.
    saved_tables: Option<Vec<Table>>,
    transaction_depth: u32,
    last_change_count: i64,
    version: i32,
    compatible_version: i32,
}

impl State {
    /// Runs one parsed statement. Returns the rows it produces.
    fn run(&mut self, statement: Statement, params: &[Value]) -> Result<Vec<Vec<Value>>, Refused> {
        match statement {
            Statement::CreateTable {
                name,
                columns,
                if_not_exists,
            } => {
                if find_table(&self.tables, &name).is_some() {
                    return if if_not_exists {
                        Ok(Vec::new())
                    } else {
                        Err(())
                    };
                }
                for (index, column) in columns.iter().enumerate() {
                    if columns
                        .iter()
                        .take(index)
                        .any(|other| other.name.eq_ignore_ascii_case(&column.name))
                    {
                        return Err(());
                    }
                }
                self.tables.push(Table {
                    name,
                    columns,
                    rows: Vec::new(),
                });
                Ok(Vec::new())
            }
            Statement::AddColumn { table, column } => {
                let target = table_mut(&mut self.tables, &table)?;
                if column_index(target, &column.name).is_ok() {
                    return Err(());
                }
                // SQLite refuses a NOT NULL column that has no default.
                if column.not_null && column.default.is_none() {
                    return Err(());
                }
                let fill = column.default.clone().unwrap_or_default();
                for row in &mut target.rows {
                    row.push(fill.clone());
                }
                target.columns.push(column);
                Ok(Vec::new())
            }
            Statement::RenameTable { table, new_name } => {
                if find_table(&self.tables, &new_name).is_some() {
                    return Err(());
                }
                table_mut(&mut self.tables, &table)?.name = new_name;
                Ok(Vec::new())
            }
            Statement::DropTable { table, if_exists } => {
                match self
                    .tables
                    .iter()
                    .position(|candidate| candidate.name.eq_ignore_ascii_case(&table))
                {
                    Some(index) => {
                        self.tables.remove(index);
                        Ok(Vec::new())
                    }
                    None if if_exists => Ok(Vec::new()),
                    None => Err(()),
                }
            }
            Statement::Insert {
                table,
                columns,
                values,
            } => {
                let new_rows = match values {
                    InsertValues::Values(exprs) => {
                        let target = find_table(&self.tables, &table).ok_or(())?;
                        let mut evaluated = Vec::with_capacity(exprs.len());
                        for expr in &exprs {
                            evaluated.push(eval(expr, target, &[], params)?);
                        }
                        vec![build_row(target, columns.as_deref(), evaluated)?]
                    }
                    InsertValues::Select(select) => {
                        let source_rows = select_rows(&self.tables, &select, params)?;
                        let target = find_table(&self.tables, &table).ok_or(())?;
                        let mut built = Vec::with_capacity(source_rows.len());
                        for values in source_rows {
                            built.push(build_row(target, columns.as_deref(), values)?);
                        }
                        built
                    }
                };
                // All rows or none: the checks run on a copy.
                let target = table_mut(&mut self.tables, &table)?;
                let mut rows = target.rows.clone();
                let count = new_rows.len();
                for row in new_rows {
                    check_row(target, &rows, &row)?;
                    rows.push(row);
                }
                target.rows = rows;
                self.last_change_count = i64::try_from(count).unwrap_or(i64::MAX);
                Ok(Vec::new())
            }
            Statement::Select(select) => select_rows(&self.tables, &select, params),
            Statement::Delete { table, filter } => {
                let target = find_table(&self.tables, &table).ok_or(())?;
                let mut kept = Vec::new();
                let mut removed = 0_i64;
                for row in &target.rows {
                    if matches_filter(filter.as_ref(), target, row, params)? {
                        removed += 1;
                    } else {
                        kept.push(row.clone());
                    }
                }
                table_mut(&mut self.tables, &table)?.rows = kept;
                self.last_change_count = removed;
                Ok(Vec::new())
            }
            Statement::Update {
                table,
                assignments,
                filter,
            } => {
                let target = find_table(&self.tables, &table).ok_or(())?;
                let mut rows = target.rows.clone();
                let mut changed = 0_i64;
                for (index, row) in target.rows.iter().enumerate() {
                    if !matches_filter(filter.as_ref(), target, row, params)? {
                        continue;
                    }
                    let mut updated = row.clone();
                    for (column, expr) in &assignments {
                        let value = eval(expr, target, row, params)?;
                        let position = column_index(target, column)?;
                        *updated.get_mut(position).ok_or(())? = value;
                    }
                    *rows.get_mut(index).ok_or(())? = updated;
                    changed += 1;
                }
                validate_rows(target, &rows)?;
                table_mut(&mut self.tables, &table)?.rows = rows;
                self.last_change_count = changed;
                Ok(Vec::new())
            }
            Statement::TableInfo { table } => Ok(match find_table(&self.tables, &table) {
                Some(target) => target
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(cid, column)| {
                        vec![
                            Value::Integer(i64::try_from(cid).unwrap_or(i64::MAX)),
                            Value::Text(column.name.clone()),
                            Value::Text(column.decl_type.clone()),
                            Value::Integer(i64::from(column.not_null)),
                            column.default.clone().unwrap_or_default(),
                            Value::Integer(i64::try_from(column.pk).unwrap_or(i64::MAX)),
                        ]
                    })
                    .collect(),
                None => Vec::new(),
            }),
        }
    }
}

/// The connection. Its state is behind a `RefCell`, because the C++ tables
/// share one connection. The rows of a query are taken before its callback
/// runs, so the callback may use the connection.
#[derive(Default)]
pub struct FakeConnection {
    state: RefCell<State>,
}

impl FakeConnection {
    /// Parses and runs one statement with its parameters.
    fn run_tokens(&self, tokens: &[Token], params: &[Value]) -> Result<Vec<Vec<Value>>, Refused> {
        let (statement, count) = parse_statement(tokens)?;
        if count != params.len() {
            return Err(());
        }
        self.state.borrow_mut().run(statement, params)
    }
}

impl Database for FakeConnection {
    fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    fn execute(&self, sql: &str) -> bool {
        let Ok(tokens) = tokenize(sql) else {
            return false;
        };
        split_statements(&tokens)
            .into_iter()
            .all(|statement| self.run_tokens(statement, &[]).is_ok())
    }

    fn is_valid(&self, sql: &str) -> bool {
        let Ok(tokens) = tokenize(sql) else {
            return false;
        };
        let statements = split_statements(&tokens);
        !statements.is_empty()
            && statements
                .iter()
                .all(|statement| parse_statement(statement).is_ok())
    }

    fn run(&self, sql: &str, parameters: &[Value]) -> bool {
        match tokenize(sql) {
            Ok(tokens) => self.run_tokens(&tokens, parameters).is_ok(),
            Err(()) => false,
        }
    }

    fn query(
        &self,
        sql: &str,
        parameters: &[Value],
        row: &mut dyn FnMut(&[Value]) -> bool,
    ) -> bool {
        let Ok(tokens) = tokenize(sql) else {
            return false;
        };
        let Ok(rows) = self.run_tokens(&tokens, parameters) else {
            return false;
        };
        for values in &rows {
            if !row(values) {
                break;
            }
        }
        true
    }

    fn does_table_exist(&self, name: &str) -> bool {
        find_table(&self.state.borrow().tables, name).is_some()
    }

    fn does_column_exist(&self, table: &str, column: &str) -> bool {
        let state = self.state.borrow();
        find_table(&state.tables, table).is_some_and(|target| column_index(target, column).is_ok())
    }

    fn last_change_count(&self) -> i64 {
        self.state.borrow().last_change_count
    }

    fn begin_transaction(&self) -> bool {
        let mut state = self.state.borrow_mut();
        if state.transaction_depth == 0 {
            let copy = state.tables.clone();
            state.saved_tables = Some(copy);
        }
        state.transaction_depth += 1;
        true
    }

    fn commit_transaction(&self) -> bool {
        let mut state = self.state.borrow_mut();
        if state.transaction_depth == 0 {
            return false;
        }
        state.transaction_depth -= 1;
        if state.transaction_depth == 0 {
            state.saved_tables = None;
        }
        true
    }

    fn rollback_transaction(&self) {
        let mut state = self.state.borrow_mut();
        if state.transaction_depth == 0 {
            return;
        }
        if let Some(saved) = state.saved_tables.take() {
            state.tables = saved;
        }
        state.transaction_depth = 0;
    }

    fn raze_and_poison(&self) -> bool {
        self.state.borrow_mut().tables.clear();
        true
    }

    fn close(&self) {
        self.state.borrow_mut().open = false;
    }

    fn version_number(&self) -> i32 {
        self.state.borrow().version
    }

    fn set_version_number(&self, version: i32) -> bool {
        self.state.borrow_mut().version = version;
        true
    }

    fn compatible_version_number(&self) -> i32 {
        self.state.borrow().compatible_version
    }

    fn set_compatible_version_number(&self, version: i32) -> bool {
        self.state.borrow_mut().compatible_version = version;
        true
    }
}

impl WebSqlConnection for FakeConnection {
    fn set_error_callback(&self, _callback: Rc<dyn Fn(i32)>) {}

    fn open(&self, _path: &Path) -> bool {
        self.state.borrow_mut().open = true;
        true
    }

    fn open_in_memory(&self) -> bool {
        self.state.borrow_mut().open = true;
        true
    }

    fn raze_if_incompatible(&self, lowest_supported_version: i32, current_version: i32) -> bool {
        let mut state = self.state.borrow_mut();
        let has_meta = state.version != 0 || state.compatible_version != 0;
        if has_meta
            && (state.compatible_version > current_version
                || state.version < lowest_supported_version)
        {
            state.tables.clear();
            state.version = 0;
            state.compatible_version = 0;
        }
        true
    }

    fn meta_table_init(&self, version: i32, compatible_version: i32) -> bool {
        let mut state = self.state.borrow_mut();
        if state.version == 0 && state.compatible_version == 0 {
            state.version = version;
            state.compatible_version = compatible_version;
        }
        true
    }

    fn get_diagnostic_info(&self, _extended_error: i32, _statement: Option<&str>) -> String {
        String::new()
    }

    fn has_active_transactions(&self) -> bool {
        self.state.borrow().transaction_depth > 0
    }
}
