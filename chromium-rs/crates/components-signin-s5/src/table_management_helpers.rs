// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/table_management_helpers.{h,cc}`: functions that build the SQL
//! for creating, changing and deleting tables, and for the insert, update,
//! delete and select statements of a table.
//!
//! The C++ `sql::Database` is the [`DatabaseHost`] trait of `sql-s2`. The C++
//! `Statement` is [`Statement`], and the statement ID is [`StatementId`].

use sql_s1::statement_id::StatementId;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;

/// `sql::kPlaceholder`: the placeholder that is put in place of each bound
/// value.
pub const PLACEHOLDER: &str = "?";

/// `sql::InsertBuilderInternal`. `optional_id` selects a cached statement.
fn insert_builder_internal(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    or_replace: bool,
    optional_id: Option<StatementId>,
) {
    debug_assert!(!column_names.is_empty());
    let insert_or_replace = if or_replace { "OR REPLACE " } else { "" };
    let placeholders = vec![PLACEHOLDER; column_names.len()].join(", ");
    let statement_string = format!(
        "INSERT {insert_or_replace}INTO {table_name} ({}) VALUES ({placeholders})",
        column_names.join(", ")
    );
    assign_statement(db, statement, &statement_string, optional_id);
}

/// `sql::DeleteBuilderInternal`.
fn delete_builder_internal(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    where_clause: &str,
    optional_id: Option<StatementId>,
) {
    let where_part = if where_clause.is_empty() {
        String::new()
    } else {
        format!(" WHERE {where_clause}")
    };
    let statement_string = format!("DELETE FROM {table_name}{where_part}");
    assign_statement(db, statement, &statement_string, optional_id);
}

/// `sql::UpdateBuilderInternal`.
fn update_builder_internal(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    where_clause: &str,
    optional_id: Option<StatementId>,
) {
    debug_assert!(!column_names.is_empty());
    // Same text as the C++: the last column gets " = ?" and the others get
    // " = ?, ".
    let columns_with_placeholders = format!("{} = ?", column_names.join(" = ?, "));
    let where_part = if where_clause.is_empty() {
        String::new()
    } else {
        format!(" WHERE {where_clause}")
    };
    let statement_string =
        format!("UPDATE {table_name} SET {columns_with_placeholders}{where_part}");
    assign_statement(db, statement, &statement_string, optional_id);
}

/// `sql::SelectBuilderInternal`.
fn select_builder_internal(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    columns: &[&str],
    modifiers: &str,
    optional_id: Option<StatementId>,
) {
    debug_assert!(!columns.is_empty());
    let statement_string = format!(
        "SELECT {} FROM {table_name} {modifiers}",
        columns.join(", ")
    );
    assign_statement(db, statement, &statement_string, optional_id);
}

/// Assigns a cached statement when `optional_id` is set, else a unique one.
fn assign_statement(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    statement_string: &str,
    optional_id: Option<StatementId>,
) {
    match optional_id {
        Some(id) => statement.assign(db.get_cached_statement(id, statement_string)),
        None => statement.assign(db.get_unique_statement(statement_string)),
    }
}

/// `sql::CreateTable`. Each entry of `column_names_and_types` is a column name
/// and its type. `composite_primary_key` is empty or has at least two columns.
pub fn create_table(
    db: &dyn DatabaseHost,
    table_name: &str,
    column_names_and_types: &[(&str, &str)],
    composite_primary_key: &[&str],
) -> bool {
    debug_assert!(composite_primary_key.is_empty() || composite_primary_key.len() >= 2);
    let combined_names_and_types: Vec<String> = column_names_and_types
        .iter()
        .map(|(name, ty)| format!("{name} {ty}"))
        .collect();
    let primary_key_clause = if composite_primary_key.is_empty() {
        String::new()
    } else {
        format!(", PRIMARY KEY ({})", composite_primary_key.join(", "))
    };
    db.execute(&format!(
        "CREATE TABLE {table_name} ({}{primary_key_clause})",
        combined_names_and_types.join(", ")
    ))
}

/// `sql::CreateIndex`. The index is named after the table and its columns.
pub fn create_index(db: &dyn DatabaseHost, table_name: &str, columns: &[&str]) -> bool {
    let index_name = format!("{table_name}_{}", columns.join("_"));
    db.execute(&format!(
        "CREATE INDEX {index_name} ON {table_name}({})",
        columns.join(", ")
    ))
}

/// `sql::InsertBuilder`.
pub fn insert_builder(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    or_replace: bool,
) {
    insert_builder_internal(db, statement, table_name, column_names, or_replace, None);
}

/// `sql::CachedInsertBuilder`.
pub fn cached_insert_builder(
    id: StatementId,
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    or_replace: bool,
) {
    insert_builder_internal(
        db,
        statement,
        table_name,
        column_names,
        or_replace,
        Some(id),
    );
}

/// `sql::RenameTable`.
pub fn rename_table(db: &dyn DatabaseHost, from: &str, to: &str) -> bool {
    db.execute(&format!("ALTER TABLE {from} RENAME TO {to}"))
}

/// `sql::AddColumn`.
pub fn add_column(db: &dyn DatabaseHost, table_name: &str, column_name: &str, ty: &str) -> bool {
    db.execute(&format!(
        "ALTER TABLE {table_name} ADD COLUMN {column_name} {ty}"
    ))
}

/// `sql::DropColumn`.
pub fn drop_column(db: &dyn DatabaseHost, table_name: &str, column_name: &str) -> bool {
    db.execute(&format!(
        "ALTER TABLE {table_name} DROP COLUMN {column_name}"
    ))
}

/// `sql::DeleteBuilder`. An empty `where_clause` deletes every row.
pub fn delete_builder(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    where_clause: &str,
) {
    delete_builder_internal(db, statement, table_name, where_clause, None);
}

/// `sql::CachedDeleteBuilder`.
pub fn cached_delete_builder(
    id: StatementId,
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    where_clause: &str,
) {
    delete_builder_internal(db, statement, table_name, where_clause, Some(id));
}

/// `sql::DeleteAllRows`.
pub fn delete_all_rows(db: &dyn DatabaseHost, table_name: &str) -> bool {
    delete_from_table(db, table_name, "")
}

/// `sql::DeleteFromTable`.
pub fn delete_from_table(db: &dyn DatabaseHost, table_name: &str, where_clause: &str) -> bool {
    let mut statement = Statement::new();
    delete_builder(db, &mut statement, table_name, where_clause);
    if !statement.is_valid() {
        return false;
    }
    statement.run()
}

/// `sql::DeleteWhereColumnEq` for a string value.
pub fn delete_where_column_eq_str(
    db: &dyn DatabaseHost,
    table_name: &str,
    column: &str,
    value: &str,
) -> bool {
    let mut statement = Statement::new();
    delete_builder(db, &mut statement, table_name, &format!("{column} = ?"));
    statement.bind_string(0, value.as_bytes());
    if !statement.is_valid() {
        return false;
    }
    statement.run()
}

/// `sql::DeleteWhereColumnEq` for an integer value.
pub fn delete_where_column_eq_i64(
    db: &dyn DatabaseHost,
    table_name: &str,
    column: &str,
    value: i64,
) -> bool {
    let mut statement = Statement::new();
    delete_builder(db, &mut statement, table_name, &format!("{column} = ?"));
    statement.bind_int64(0, value);
    if !statement.is_valid() {
        return false;
    }
    statement.run()
}

/// `sql::UpdateBuilder`.
pub fn update_builder(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    where_clause: &str,
) {
    update_builder_internal(db, statement, table_name, column_names, where_clause, None);
}

/// `sql::CachedUpdateBuilder`.
pub fn cached_update_builder(
    id: StatementId,
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    column_names: &[&str],
    where_clause: &str,
) {
    update_builder_internal(
        db,
        statement,
        table_name,
        column_names,
        where_clause,
        Some(id),
    );
}

/// `sql::SelectBuilder`.
pub fn select_builder(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    columns: &[&str],
    modifiers: &str,
) {
    select_builder_internal(db, statement, table_name, columns, modifiers, None);
}

/// `sql::CachedSelectBuilder`.
pub fn cached_select_builder(
    id: StatementId,
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    columns: &[&str],
    modifiers: &str,
) {
    select_builder_internal(db, statement, table_name, columns, modifiers, Some(id));
}

#[cfg(test)]
mod tests {
    //! The C++ tests of `sql/table_management_helpers_unittest.cc`.
    //!
    //! The tests need a database that keeps its tables and rows. [`ModelDb`] is
    //! a small model of the statements that these tests run: `CREATE TABLE`,
    //! `CREATE INDEX`, `ALTER TABLE` (rename, add and drop a column), `INSERT`
    //! (also `OR REPLACE`, which adds the row like a plain insert), `DELETE`, and
    //! `SELECT` of one column or `COUNT(*)` without modifiers. It is not SQLite.
    //! `UPDATE` and `SELECT` with modifiers such as `WHERE` are prepared only:
    //! the statement keeps its text, so that the text can be compared, and its
    //! `step` fails, so that it cannot succeed. Columns have no type checks, and
    //! `PRIMARY KEY` is recorded but not enforced.

    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;
    use sql_s1::sql_from_here;
    use sql_s1::sqlite_result_code_values::SqliteErrorCode;
    use sql_s2::database::{
        SqliteStatement, StatementRef, SQLITE_INTEGER, SQLITE_NULL, SQLITE_TEXT,
    };

    const SQLITE_OK: i32 = 0;
    const SQLITE_ERROR: i32 = 1;
    const SQLITE_MISUSE: i32 = 21;
    const SQLITE_RANGE: i32 = 25;
    const SQLITE_ROW: i32 = 100;
    const SQLITE_DONE: i32 = 101;

    /// A stored SQLite value, for the kinds the model stores.
    #[derive(Clone, Debug, PartialEq)]
    enum Value {
        Null,
        Int(i64),
        Text(Vec<u8>),
    }

    #[derive(Clone, Debug)]
    struct Column {
        name: String,
        ty: String,
        primary_key: bool,
    }

    #[derive(Clone, Debug, Default)]
    struct Table {
        columns: Vec<Column>,
        rows: Vec<Vec<Value>>,
    }

    #[derive(Clone, Debug)]
    struct Index {
        name: String,
        table: String,
        columns: Vec<String>,
    }

    #[derive(Default)]
    struct State {
        tables: BTreeMap<String, Table>,
        indexes: Vec<Index>,
    }

    /// A value of a statement: a parameter (0-based) or a literal.
    #[derive(Clone, Debug)]
    enum Operand {
        Param(usize),
        Literal(Value),
    }

    /// What a prepared statement does.
    #[derive(Clone, Debug)]
    enum Plan {
        CreateTable {
            table: String,
            columns: Vec<(String, String)>,
            primary_key: Vec<String>,
        },
        CreateIndex {
            name: String,
            table: String,
            columns: Vec<String>,
        },
        RenameTable {
            from: String,
            to: String,
        },
        AddColumn {
            table: String,
            column: String,
            ty: String,
        },
        DropColumn {
            table: String,
            column: String,
        },
        Insert {
            table: String,
            columns: Vec<String>,
            values: Vec<Operand>,
        },
        Delete {
            table: String,
            filter: Option<(String, Operand)>,
        },
        CountRows {
            table: String,
        },
        SelectColumns {
            table: String,
            columns: Vec<String>,
        },
        /// Prepared for its text only. It cannot be run.
        PrepareOnly {
            param_count: i32,
        },
    }

    impl Plan {
        fn param_count(&self) -> i32 {
            let count = match self {
                Plan::Insert { values, .. } => values
                    .iter()
                    .filter(|value| matches!(value, Operand::Param(_)))
                    .count(),
                Plan::Delete { filter, .. } => {
                    usize::from(matches!(filter, Some((_, Operand::Param(_)))))
                }
                Plan::PrepareOnly { param_count } => usize::try_from(*param_count).unwrap_or(0),
                _ => 0,
            };
            i32::try_from(count).unwrap_or(i32::MAX)
        }
    }

    fn column_index(table: &Table, name: &str) -> Option<usize> {
        table.columns.iter().position(|column| column.name == name)
    }

    /// Parses `values` of `INSERT` or the `WHERE` operand of `DELETE`.
    fn parse_operand(text: &str, next_param: &mut usize) -> Option<Operand> {
        if text == "?" {
            let index = *next_param;
            *next_param += 1;
            return Some(Operand::Param(index));
        }
        if let Some(quoted) = text.strip_prefix('\'') {
            let inner = quoted.strip_suffix('\'')?;
            return Some(Operand::Literal(Value::Text(inner.as_bytes().to_vec())));
        }
        let number: i64 = text.parse().ok()?;
        Some(Operand::Literal(Value::Int(number)))
    }

    /// Parses the statement text. `None` when the model cannot prepare it, so
    /// that the statement is invalid, as a syntax error or an unknown table is.
    fn prepare_plan(state: &State, sql: &str) -> Option<Plan> {
        let sql = sql.trim();
        if let Some(rest) = sql.strip_prefix("CREATE TABLE ") {
            return parse_create_table(rest);
        }
        if let Some(rest) = sql.strip_prefix("CREATE INDEX ") {
            return parse_create_index(rest);
        }
        if let Some(rest) = sql.strip_prefix("ALTER TABLE ") {
            return parse_alter_table(rest);
        }
        if let Some(rest) = sql.strip_prefix("INSERT ") {
            return parse_insert(state, rest);
        }
        if let Some(rest) = sql.strip_prefix("DELETE FROM ") {
            return parse_delete(state, rest);
        }
        if let Some(rest) = sql.strip_prefix("SELECT ") {
            return parse_select(state, rest);
        }
        if sql.starts_with("UPDATE ") {
            let param_count = sql.matches('?').count();
            return Some(Plan::PrepareOnly {
                param_count: i32::try_from(param_count).ok()?,
            });
        }
        None
    }

    fn parse_create_table(rest: &str) -> Option<Plan> {
        let open = rest.find(" (")?;
        let table = rest[..open].to_string();
        let body = rest[open + 2..].strip_suffix(')')?;
        let (definitions, primary_key) = match body.find(", PRIMARY KEY (") {
            Some(index) => {
                let key_part = &body[index + ", PRIMARY KEY (".len()..];
                let key_part = key_part.strip_suffix(')')?;
                let key: Vec<String> = key_part.split(", ").map(str::to_string).collect();
                (&body[..index], key)
            }
            None => (body, Vec::new()),
        };
        let mut columns = Vec::new();
        for definition in definitions.split(", ") {
            let mut words = definition.split_whitespace();
            let name = words.next()?.to_string();
            let ty = words.collect::<Vec<_>>().join(" ");
            columns.push((name, ty));
        }
        Some(Plan::CreateTable {
            table,
            columns,
            primary_key,
        })
    }

    fn parse_create_index(rest: &str) -> Option<Plan> {
        let (name, on_table) = rest.split_once(" ON ")?;
        let open = on_table.find('(')?;
        let table = on_table[..open].trim().to_string();
        let column_text = on_table[open + 1..].strip_suffix(')')?;
        let columns = column_text.split(", ").map(str::to_string).collect();
        Some(Plan::CreateIndex {
            name: name.to_string(),
            table,
            columns,
        })
    }

    fn parse_alter_table(rest: &str) -> Option<Plan> {
        let words: Vec<&str> = rest.split_whitespace().collect();
        match words.as_slice() {
            [from, "RENAME", "TO", to] => Some(Plan::RenameTable {
                from: from.to_string(),
                to: to.to_string(),
            }),
            [table, "ADD", "COLUMN", column, ty] => Some(Plan::AddColumn {
                table: table.to_string(),
                column: column.to_string(),
                ty: ty.to_string(),
            }),
            [table, "DROP", "COLUMN", column] => Some(Plan::DropColumn {
                table: table.to_string(),
                column: column.to_string(),
            }),
            _ => None,
        }
    }

    fn parse_insert(state: &State, rest: &str) -> Option<Plan> {
        // `OR REPLACE` is accepted. This model has no unique constraint, so a
        // replacing insert adds the row like a plain insert.
        let rest = rest.strip_prefix("OR REPLACE ").unwrap_or(rest);
        let rest = rest.strip_prefix("INTO ")?;
        let open = rest.find(" (")?;
        let table = rest[..open].to_string();
        let after = &rest[open + 2..];
        let close = after.find(") VALUES (")?;
        let columns: Vec<String> = after[..close].split(", ").map(str::to_string).collect();
        let values_text = after[close + ") VALUES (".len()..].strip_suffix(')')?;
        let mut next_param = 0;
        let values = values_text
            .split(", ")
            .map(|text| parse_operand(text, &mut next_param))
            .collect::<Option<Vec<Operand>>>()?;
        let stored = state.tables.get(&table)?;
        if columns.len() != values.len()
            || columns
                .iter()
                .any(|column| column_index(stored, column).is_none())
        {
            return None;
        }
        Some(Plan::Insert {
            table,
            columns,
            values,
        })
    }

    fn parse_delete(state: &State, rest: &str) -> Option<Plan> {
        let (table, filter) = match rest.split_once(" WHERE ") {
            None => (rest.trim().to_string(), None),
            Some((table, condition)) => {
                let (column, operand) = condition.split_once(" = ")?;
                let mut next_param = 0;
                let operand = parse_operand(operand, &mut next_param)?;
                (
                    table.trim().to_string(),
                    Some((column.to_string(), operand)),
                )
            }
        };
        let stored = state.tables.get(&table)?;
        if let Some((column, _)) = &filter {
            column_index(stored, column)?;
        }
        Some(Plan::Delete { table, filter })
    }

    fn parse_select(state: &State, rest: &str) -> Option<Plan> {
        let (columns_text, after_from) = rest.split_once(" FROM ")?;
        let mut words = after_from.split_whitespace();
        let table = words.next()?.to_string();
        if words.next().is_some() {
            // Modifiers such as WHERE are prepared for the text only.
            let param_count = rest.matches('?').count();
            return Some(Plan::PrepareOnly {
                param_count: i32::try_from(param_count).ok()?,
            });
        }
        let stored = state.tables.get(&table)?;
        if columns_text == "COUNT(*)" {
            return Some(Plan::CountRows { table });
        }
        let columns: Vec<String> = columns_text.split(", ").map(str::to_string).collect();
        if columns
            .iter()
            .any(|column| column_index(stored, column).is_none())
        {
            return None;
        }
        Some(Plan::SelectColumns { table, columns })
    }

    /// Runs a statement that changes the database. `false` on failure, with no
    /// change to `state`.
    fn execute_plan(state: &mut State, plan: &Plan, params: &[Value]) -> bool {
        let resolve = |operand: &Operand| match operand {
            Operand::Param(index) => params.get(*index).cloned().unwrap_or(Value::Null),
            Operand::Literal(value) => value.clone(),
        };
        match plan {
            Plan::CreateTable {
                table,
                columns,
                primary_key,
            } => {
                if state.tables.contains_key(table) {
                    return false;
                }
                for (index, (name, _)) in columns.iter().enumerate() {
                    if columns[..index].iter().any(|(other, _)| other == name) {
                        return false;
                    }
                }
                if primary_key
                    .iter()
                    .any(|key| !columns.iter().any(|(name, _)| name == key))
                {
                    return false;
                }
                let stored = columns
                    .iter()
                    .map(|(name, ty)| Column {
                        name: name.clone(),
                        ty: ty.clone(),
                        primary_key: primary_key.contains(name),
                    })
                    .collect();
                state.tables.insert(
                    table.clone(),
                    Table {
                        columns: stored,
                        rows: Vec::new(),
                    },
                );
                true
            }
            Plan::CreateIndex {
                name,
                table,
                columns,
            } => {
                let Some(stored) = state.tables.get(table) else {
                    return false;
                };
                if state.indexes.iter().any(|index| &index.name == name)
                    || columns
                        .iter()
                        .any(|column| column_index(stored, column).is_none())
                {
                    return false;
                }
                state.indexes.push(Index {
                    name: name.clone(),
                    table: table.clone(),
                    columns: columns.clone(),
                });
                true
            }
            Plan::RenameTable { from, to } => {
                if !state.tables.contains_key(from) || state.tables.contains_key(to) {
                    return false;
                }
                let Some(stored) = state.tables.remove(from) else {
                    return false;
                };
                state.tables.insert(to.clone(), stored);
                for index in &mut state.indexes {
                    if &index.table == from {
                        index.table = to.clone();
                    }
                }
                true
            }
            Plan::AddColumn { table, column, ty } => {
                let Some(stored) = state.tables.get_mut(table) else {
                    return false;
                };
                if column_index(stored, column).is_some() {
                    return false;
                }
                stored.columns.push(Column {
                    name: column.clone(),
                    ty: ty.clone(),
                    primary_key: false,
                });
                for row in &mut stored.rows {
                    row.push(Value::Null);
                }
                true
            }
            Plan::DropColumn { table, column } => {
                let Some(stored) = state.tables.get(table) else {
                    return false;
                };
                let Some(index) = column_index(stored, column) else {
                    return false;
                };
                // SQLite refuses to drop a key column or an indexed column.
                if stored.columns[index].primary_key
                    || state
                        .indexes
                        .iter()
                        .any(|idx| &idx.table == table && idx.columns.contains(column))
                {
                    return false;
                }
                let Some(stored) = state.tables.get_mut(table) else {
                    return false;
                };
                stored.columns.remove(index);
                for row in &mut stored.rows {
                    row.remove(index);
                }
                true
            }
            Plan::Insert {
                table,
                columns,
                values,
            } => {
                let Some(stored) = state.tables.get_mut(table) else {
                    return false;
                };
                let mut row = vec![Value::Null; stored.columns.len()];
                for (column, operand) in columns.iter().zip(values) {
                    let Some(index) = column_index(stored, column) else {
                        return false;
                    };
                    row[index] = resolve(operand);
                }
                stored.rows.push(row);
                true
            }
            Plan::Delete { table, filter } => {
                let Some(stored) = state.tables.get_mut(table) else {
                    return false;
                };
                match filter {
                    None => stored.rows.clear(),
                    Some((column, operand)) => {
                        let Some(index) = column_index(stored, column) else {
                            return false;
                        };
                        let wanted = resolve(operand);
                        stored.rows.retain(|row| row[index] != wanted);
                    }
                }
                true
            }
            Plan::CountRows { .. } | Plan::SelectColumns { .. } | Plan::PrepareOnly { .. } => false,
        }
    }

    /// The statement of the model. It keeps the text and the bound values.
    struct ModelStatement {
        state: Rc<RefCell<State>>,
        sql: String,
        plan: Plan,
        params: Vec<Value>,
        executed: bool,
        /// The rows of a `SELECT`, read on the first step.
        rows: Option<Vec<Vec<Value>>>,
        next_row: usize,
        current: Option<Vec<Value>>,
    }

    impl ModelStatement {
        /// The rows that the statement reads, from the state at the first step.
        fn read_rows(&self) -> Option<Vec<Vec<Value>>> {
            let state = self.state.borrow();
            match &self.plan {
                Plan::CountRows { table } => {
                    let stored = state.tables.get(table)?;
                    let count = i64::try_from(stored.rows.len()).ok()?;
                    Some(vec![vec![Value::Int(count)]])
                }
                Plan::SelectColumns { table, columns } => {
                    let stored = state.tables.get(table)?;
                    let indexes: Vec<usize> = columns
                        .iter()
                        .map(|column| column_index(stored, column))
                        .collect::<Option<Vec<usize>>>()?;
                    Some(
                        stored
                            .rows
                            .iter()
                            .map(|row| indexes.iter().map(|&i| row[i].clone()).collect())
                            .collect(),
                    )
                }
                _ => None,
            }
        }

        fn value(&self, column: i32) -> Option<&Value> {
            let index = usize::try_from(column).ok()?;
            self.current.as_ref()?.get(index)
        }
    }

    impl SqliteStatement for ModelStatement {
        fn sql(&self) -> String {
            self.sql.clone()
        }

        fn expanded_sql(&self) -> String {
            self.sql.clone()
        }

        fn bind_parameter_count(&self) -> i32 {
            self.plan.param_count()
        }

        fn column_count(&self) -> i32 {
            match &self.plan {
                Plan::CountRows { .. } => 1,
                Plan::SelectColumns { columns, .. } => {
                    i32::try_from(columns.len()).unwrap_or(i32::MAX)
                }
                _ => 0,
            }
        }

        fn data_count(&self) -> i32 {
            self.current
                .as_ref()
                .map_or(0, |row| i32::try_from(row.len()).unwrap_or(i32::MAX))
        }

        fn bind_null(&mut self, index: i32) -> i32 {
            self.bind(index, Value::Null)
        }

        fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
            self.bind(index, Value::Int(value))
        }

        fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
            // Not used by these tests: the model stores no REAL values.
            SQLITE_ERROR
        }

        fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
            self.bind(index, Value::Text(value.to_vec()))
        }

        fn bind_blob(&mut self, _index: i32, _value: &[u8]) -> i32 {
            // Not used by these tests: the model stores no BLOB values.
            SQLITE_ERROR
        }

        fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
            SQLITE_ERROR
        }

        fn step(&mut self) -> i32 {
            match &self.plan {
                Plan::CountRows { .. } | Plan::SelectColumns { .. } => {
                    if self.rows.is_none() {
                        match self.read_rows() {
                            Some(rows) => self.rows = Some(rows),
                            None => return SQLITE_ERROR,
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
                Plan::PrepareOnly { .. } => SQLITE_ERROR,
                plan => {
                    if self.executed {
                        return SQLITE_MISUSE;
                    }
                    self.executed = true;
                    let mut state = self.state.borrow_mut();
                    if execute_plan(&mut state, plan, &self.params) {
                        SQLITE_DONE
                    } else {
                        SQLITE_ERROR
                    }
                }
            }
        }

        fn reset(&mut self) -> i32 {
            self.executed = false;
            self.rows = None;
            self.next_row = 0;
            self.current = None;
            SQLITE_OK
        }

        fn clear_bindings(&mut self) -> i32 {
            for param in &mut self.params {
                *param = Value::Null;
            }
            SQLITE_OK
        }

        fn column_type(&self, column: i32) -> i32 {
            match self.value(column) {
                Some(Value::Int(_)) => SQLITE_INTEGER,
                Some(Value::Text(_)) => SQLITE_TEXT,
                _ => SQLITE_NULL,
            }
        }

        fn column_int64(&self, column: i32) -> i64 {
            match self.value(column) {
                Some(Value::Int(value)) => *value,
                _ => 0,
            }
        }

        fn column_double(&self, column: i32) -> f64 {
            self.column_int64(column) as f64
        }

        fn column_text(&self, column: i32) -> Vec<u8> {
            match self.value(column) {
                Some(Value::Text(text)) => text.clone(),
                _ => Vec::new(),
            }
        }

        fn column_blob(&self, column: i32) -> Vec<u8> {
            self.column_text(column)
        }

        fn vm_steps(&mut self, _reset: bool) -> i32 {
            0
        }
    }

    impl ModelStatement {
        fn bind(&mut self, index: i32, value: Value) -> i32 {
            let Ok(position) = usize::try_from(index - 1) else {
                return SQLITE_RANGE;
            };
            match self.params.get_mut(position) {
                Some(slot) => {
                    *slot = value;
                    SQLITE_OK
                }
                None => SQLITE_RANGE,
            }
        }
    }

    /// The database model: the `DatabaseHost` of these tests.
    struct ModelDb {
        state: Rc<RefCell<State>>,
    }

    impl ModelDb {
        /// `OpenInMemory`.
        fn open_in_memory() -> Self {
            Self {
                state: Rc::new(RefCell::new(State::default())),
            }
        }

        fn prepare(&self, sql: &str) -> StatementRef {
            let plan = prepare_plan(&self.state.borrow(), sql);
            match plan {
                Some(plan) => {
                    let params =
                        vec![Value::Null; usize::try_from(plan.param_count()).unwrap_or(0)];
                    let statement = ModelStatement {
                        state: Rc::clone(&self.state),
                        sql: sql.to_string(),
                        plan,
                        params,
                        executed: false,
                        rows: None,
                        next_row: 0,
                        current: None,
                    };
                    StatementRef::new(
                        None,
                        Some(Box::new(statement) as Box<dyn SqliteStatement>),
                        true,
                    )
                }
                None => StatementRef::new(None, None, false),
            }
        }

        /// `ExecuteScriptForTesting`: runs each `;`-separated statement in
        /// order, and stops at the first failure.
        fn execute_script_for_testing(&self, script: &str) -> bool {
            script
                .split(';')
                .filter(|sql| !sql.trim().is_empty())
                .all(|sql| self.execute(sql))
        }

        /// `DoesColumnExist`.
        fn does_column_exist(&self, table: &str, column: &str) -> bool {
            self.column_info(table, column).is_some()
        }

        /// `DoesIndexExist`.
        fn does_index_exist(&self, index: &str) -> bool {
            self.state
                .borrow()
                .indexes
                .iter()
                .any(|stored| stored.name == index)
        }

        /// `test::ColumnInfo::Create`: the declared type and whether the column
        /// is in the primary key.
        fn column_info(&self, table: &str, column: &str) -> Option<(String, bool)> {
            let state = self.state.borrow();
            let stored = state.tables.get(table)?;
            let found = stored.columns.iter().find(|col| col.name == column)?;
            Some((found.ty.clone(), found.primary_key))
        }
    }

    impl DatabaseHost for ModelDb {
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
            let plan = prepare_plan(&self.state.borrow(), sql);
            match plan {
                Some(plan) => execute_plan(&mut self.state.borrow_mut(), &plan, &[]),
                None => false,
            }
        }

        fn does_table_exist(&self, name: &str) -> bool {
            self.state.borrow().tables.contains_key(name)
        }

        fn raze(&self) -> bool {
            *self.state.borrow_mut() = State::default();
            true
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
            ""
        }

        fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

        fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
    }

    /// Creates the database that each C++ test opens in `SetUp`.
    fn new_db() -> ModelDb {
        ModelDb::open_in_memory()
    }

    /// Returns the text of a statement that `statement` was assigned.
    fn statement_text(statement: &Statement) -> String {
        statement.get_sql_statement()
    }

    /// Reads the first column of each row of a `SELECT`, as text.
    fn select_text_column(db: &ModelDb, sql: &str) -> Vec<Vec<u8>> {
        let mut statement = Statement::new();
        statement.assign(db.get_unique_statement(sql));
        let mut values = Vec::new();
        while statement.step() {
            values.push(statement.column_string(0));
        }
        values
    }

    #[test]
    fn create_table_returns_true_on_success() {
        let db = new_db();
        assert!(create_table(
            &db,
            "test_table",
            &[
                ("integer_column", "INTEGER"),
                ("text_column", "TEXT"),
                ("blob_column", "BLOB"),
            ],
            &[],
        ));

        assert!(db.does_table_exist("test_table"));

        assert!(db.does_column_exist("test_table", "integer_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "integer_column")
            .unwrap_or_default();
        assert_eq!(ty, "INTEGER");
        assert!(!in_primary_key);

        assert!(db.does_column_exist("test_table", "text_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "text_column")
            .unwrap_or_default();
        assert_eq!(ty, "TEXT");
        assert!(!in_primary_key);

        assert!(db.does_column_exist("test_table", "blob_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "blob_column")
            .unwrap_or_default();
        assert_eq!(ty, "BLOB");
        assert!(!in_primary_key);
    }

    #[test]
    fn create_table_with_composite_primary_key_returns_true_on_success() {
        let db = new_db();
        assert!(create_table(
            &db,
            "test_table",
            &[
                ("integer_column", "INTEGER"),
                ("text_column", "TEXT"),
                ("blob_column", "BLOB"),
            ],
            &["integer_column", "text_column"],
        ));

        assert!(db.does_table_exist("test_table"));

        assert!(db.does_column_exist("test_table", "integer_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "integer_column")
            .unwrap_or_default();
        assert_eq!(ty, "INTEGER");
        assert!(in_primary_key);

        assert!(db.does_column_exist("test_table", "text_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "text_column")
            .unwrap_or_default();
        assert_eq!(ty, "TEXT");
        assert!(in_primary_key);

        assert!(db.does_column_exist("test_table", "blob_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "blob_column")
            .unwrap_or_default();
        assert_eq!(ty, "BLOB");
        assert!(!in_primary_key);
    }

    #[test]
    fn create_table_returns_false_on_duplicate_table_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        assert!(db.does_table_exist("test_table"));

        assert!(!create_table(
            &db,
            "test_table",
            &[("integer_column", "INTEGER")],
            &[],
        ));
    }

    #[test]
    fn create_table_returns_false_on_duplicate_column_failure() {
        let db = new_db();
        assert!(!create_table(
            &db,
            "test_table",
            &[
                ("repeated_column_name", "INTEGER"),
                ("repeated_column_name", "TEXT"),
            ],
            &[],
        ));
    }

    #[test]
    fn create_index_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table \
             (integer_column INTEGER, text_column TEXT, blob_column BLOB);"
        ));

        assert!(create_index(
            &db,
            "test_table",
            &["integer_column", "text_column"],
        ));

        assert!(db.does_index_exist("test_table_integer_column_text_column"));
    }

    #[test]
    fn create_index_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!db.does_table_exist("nonexistent_table"));

        assert!(!create_index(&db, "nonexistent_table", &["integer_column"]));
    }

    #[test]
    fn create_index_returns_false_on_missing_column_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        assert!(!db.does_column_exist("test_table", "nonexistent_column"));

        assert!(!create_index(&db, "test_table", &["nonexistent_column"]));
    }

    #[test]
    fn create_index_returns_false_on_duplicate_index_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER); \
             CREATE INDEX test_table_integer_column ON test_table \
             (integer_column);"
        ));
        assert!(db.does_index_exist("test_table_integer_column"));

        assert!(!create_index(&db, "test_table", &["integer_column"]));
    }

    #[test]
    fn insert_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        insert_builder(
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            false,
        );

        assert_eq!(
            statement_text(&statement),
            "INSERT INTO test_table (integer_column, text_column) VALUES (?, ?)"
        );
    }

    #[test]
    fn insert_builder_with_or_replace_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        insert_builder(
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            true,
        );

        assert_eq!(
            statement_text(&statement),
            "INSERT OR REPLACE INTO test_table (integer_column, text_column) VALUES (?, ?)"
        );
    }

    #[test]
    fn cached_insert_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        cached_insert_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            false,
        );

        assert_eq!(
            statement_text(&statement),
            "INSERT INTO test_table (integer_column, text_column) VALUES (?, ?)"
        );
    }

    #[test]
    fn cached_insert_builder_with_or_replace_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        cached_insert_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            true,
        );

        assert_eq!(
            statement_text(&statement),
            "INSERT OR REPLACE INTO test_table (integer_column, text_column) VALUES (?, ?)"
        );
    }

    #[test]
    fn rename_table_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        assert!(db.does_table_exist("test_table"));
        assert!(!db.does_table_exist("renamed_table"));

        assert!(rename_table(&db, "test_table", "renamed_table"));
        assert!(!db.does_table_exist("test_table"));
        assert!(db.does_table_exist("renamed_table"));
    }

    #[test]
    fn rename_table_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!db.does_table_exist("nonexistent_table"));

        assert!(!rename_table(&db, "nonexistent_table", "renamed_table"));
    }

    #[test]
    fn rename_table_returns_false_on_existing_table_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER); \
             CREATE TABLE existing_table (integer_column INTEGER);"
        ));
        assert!(db.does_table_exist("test_table"));
        assert!(db.does_table_exist("existing_table"));

        assert!(!rename_table(&db, "test_table", "existing_table"));
    }

    #[test]
    fn add_column_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        assert!(!db.does_column_exist("test_table", "new_column"));

        assert!(add_column(&db, "test_table", "new_column", "TEXT"));

        assert!(db.does_column_exist("test_table", "new_column"));
        let (ty, in_primary_key) = db
            .column_info("test_table", "new_column")
            .unwrap_or_default();
        assert_eq!(ty, "TEXT");
        assert!(!in_primary_key);
    }

    #[test]
    fn add_column_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!db.does_table_exist("nonexistent_table"));

        assert!(!add_column(&db, "nonexistent_table", "new_column", "TEXT"));
    }

    #[test]
    fn add_column_returns_false_on_duplicate_column_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (existing_column INTEGER);"));
        assert!(db.does_column_exist("test_table", "existing_column"));

        assert!(!add_column(&db, "test_table", "existing_column", "TEXT"));
    }

    #[test]
    fn drop_column_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, column_to_drop TEXT);"
        ));
        assert!(db.does_table_exist("test_table"));
        assert!(db.does_column_exist("test_table", "integer_column"));
        assert!(db.does_column_exist("test_table", "column_to_drop"));

        assert!(drop_column(&db, "test_table", "column_to_drop"));

        assert!(db.does_table_exist("test_table"));
        assert!(db.does_column_exist("test_table", "integer_column"));
        assert!(!db.does_column_exist("test_table", "column_to_drop"));
    }

    #[test]
    fn drop_column_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!db.does_table_exist("nonexistent_table"));

        assert!(!drop_column(&db, "nonexistent_table", "integer_column"));
    }

    #[test]
    fn drop_column_returns_false_on_missing_column_failure() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        assert!(db.does_table_exist("test_table"));
        assert!(!db.does_column_exist("test_table", "nonexistent_column"));

        assert!(!drop_column(&db, "test_table", "nonexistent_column"));
    }

    #[test]
    fn delete_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        let mut statement = Statement::new();
        delete_builder(&db, &mut statement, "test_table", "");

        assert_eq!(statement_text(&statement), "DELETE FROM test_table");
    }

    #[test]
    fn delete_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));

        let mut statement = Statement::new();
        delete_builder(&db, &mut statement, "test_table", "integer_column = ?");

        assert_eq!(
            statement_text(&statement),
            "DELETE FROM test_table WHERE integer_column = ?"
        );
    }

    #[test]
    fn cached_delete_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));
        let mut statement = Statement::new();
        cached_delete_builder(sql_from_here!(), &db, &mut statement, "test_table", "");

        assert_eq!(statement_text(&statement), "DELETE FROM test_table");
    }

    #[test]
    fn cached_delete_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing("CREATE TABLE test_table (integer_column INTEGER);"));

        let mut statement = Statement::new();
        cached_delete_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            "integer_column = ?",
        );

        assert_eq!(
            statement_text(&statement),
            "DELETE FROM test_table WHERE integer_column = ?"
        );
    }

    #[test]
    fn delete_all_rows_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER); \
             INSERT INTO test_table (integer_column) VALUES (1); \
             INSERT INTO test_table (integer_column) VALUES (2);"
        ));

        assert!(delete_all_rows(&db, "test_table"));

        let mut count_remaining_rows = Statement::new();
        count_remaining_rows.assign(db.get_unique_statement("SELECT COUNT(*) FROM test_table"));
        assert!(count_remaining_rows.step());
        assert_eq!(count_remaining_rows.column_int(0), 0);
    }

    #[test]
    fn delete_all_rows_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!delete_all_rows(&db, "nonexistent_table"));
    }

    #[test]
    fn delete_from_table_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (text_column TEXT); \
             INSERT INTO test_table (text_column) VALUES ('value_to_delete'); \
             INSERT INTO test_table (text_column) VALUES ('value_to_delete'); \
             INSERT INTO test_table (text_column) VALUES ('other_value');"
        ));

        assert!(delete_from_table(
            &db,
            "test_table",
            "text_column = 'value_to_delete'",
        ));

        assert_eq!(
            select_text_column(&db, "SELECT text_column FROM test_table"),
            vec![b"other_value".to_vec()]
        );
    }

    #[test]
    fn delete_from_table_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!delete_from_table(
            &db,
            "nonexistent_table",
            "text_column = 'value_to_delete'",
        ));
    }

    #[test]
    fn delete_where_column_eq_string_value_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (text_column TEXT); \
             INSERT INTO test_table (text_column) VALUES ('value_to_delete'); \
             INSERT INTO test_table (text_column) VALUES ('value_to_delete'); \
             INSERT INTO test_table (text_column) VALUES ('other_value');"
        ));

        assert!(delete_where_column_eq_str(
            &db,
            "test_table",
            "text_column",
            "value_to_delete",
        ));

        assert_eq!(
            select_text_column(&db, "SELECT text_column FROM test_table"),
            vec![b"other_value".to_vec()]
        );
    }

    #[test]
    fn delete_where_column_eq_string_value_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!delete_where_column_eq_str(
            &db,
            "nonexistent_table",
            "text_column",
            "value_to_delete",
        ));
    }

    #[test]
    fn delete_where_column_eq_int_value_returns_true_on_success() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER); \
             INSERT INTO test_table (integer_column) VALUES (2); \
             INSERT INTO test_table (integer_column) VALUES (1); \
             INSERT INTO test_table (integer_column) VALUES (2);"
        ));

        assert!(delete_where_column_eq_i64(
            &db,
            "test_table",
            "integer_column",
            2
        ));

        let mut remaining_rows = Statement::new();
        remaining_rows.assign(db.get_unique_statement("SELECT integer_column FROM test_table"));
        assert!(remaining_rows.step());
        assert_eq!(remaining_rows.column_int(0), 1);
        assert!(!remaining_rows.step());
    }

    #[test]
    fn delete_where_column_eq_int_value_returns_false_on_missing_table_failure() {
        let db = new_db();
        assert!(!delete_where_column_eq_i64(
            &db,
            "nonexistent_table",
            "integer_column",
            2,
        ));
    }

    #[test]
    fn update_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        update_builder(
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            "",
        );

        assert_eq!(
            statement_text(&statement),
            "UPDATE test_table SET integer_column = ?, text_column = ?"
        );
    }

    #[test]
    fn update_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table \
             (integer_column INTEGER, text_column TEXT, blob_column BLOB);"
        ));

        let mut statement = Statement::new();
        update_builder(
            &db,
            &mut statement,
            "test_table",
            &["text_column", "blob_column"],
            "integer_column = 1",
        );

        assert_eq!(
            statement_text(&statement),
            "UPDATE test_table SET text_column = ?, blob_column = ? WHERE \
             integer_column = 1"
        );
    }

    #[test]
    fn cached_update_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        cached_update_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            "",
        );

        assert_eq!(
            statement_text(&statement),
            "UPDATE test_table SET integer_column = ?, text_column = ?"
        );
    }

    #[test]
    fn cached_update_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table \
             (integer_column INTEGER, text_column TEXT, blob_column BLOB);"
        ));

        let mut statement = Statement::new();
        cached_update_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["text_column", "blob_column"],
            "integer_column = 1",
        );

        assert_eq!(
            statement_text(&statement),
            "UPDATE test_table SET text_column = ?, blob_column = ? WHERE \
             integer_column = 1"
        );
    }

    #[test]
    fn select_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        select_builder(
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            "",
        );

        assert_eq!(
            statement_text(&statement),
            "SELECT integer_column, text_column FROM test_table "
        );
    }

    #[test]
    fn select_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table \
             (integer_column INTEGER, text_column TEXT, blob_column BLOB);"
        ));

        let mut statement = Statement::new();
        select_builder(
            &db,
            &mut statement,
            "test_table",
            &["text_column", "blob_column"],
            "WHERE integer_column = 1",
        );

        assert_eq!(
            statement_text(&statement),
            "SELECT text_column, blob_column FROM test_table WHERE integer_column = 1"
        );
    }

    #[test]
    fn cached_select_builder_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table (integer_column INTEGER, text_column TEXT);"
        ));

        let mut statement = Statement::new();
        cached_select_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["integer_column", "text_column"],
            "",
        );

        assert_eq!(
            statement_text(&statement),
            "SELECT integer_column, text_column FROM test_table "
        );
    }

    #[test]
    fn cached_select_builder_with_where_clause_creates_correct_statement() {
        let db = new_db();
        assert!(db.execute_script_for_testing(
            "CREATE TABLE test_table \
             (integer_column INTEGER, text_column TEXT, blob_column BLOB);"
        ));

        let mut statement = Statement::new();
        cached_select_builder(
            sql_from_here!(),
            &db,
            &mut statement,
            "test_table",
            &["text_column", "blob_column"],
            "WHERE integer_column = 1",
        );

        assert_eq!(
            statement_text(&statement),
            "SELECT text_column, blob_column FROM test_table WHERE integer_column = 1"
        );
    }
}
