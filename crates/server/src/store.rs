//! Where `stol` keeps its records across a restart: one SQLite file.
//!
//! The store is the one a Worker has too, [`SqlStore`], over a file in place
//! of a Durable Object's storage (decision 0051). What is written here is
//! what the file needs: [`Sqlite`], which runs a statement, and [`open`].
//!
//! **`STOL-host`.** Each step is one transaction, flushed to the disk before
//! the step is replied to. There is no clean shutdown to run: a process
//! killed at any moment leaves a file that opens again, with every step that
//! was replied to and no part of one that was not.
//!
//! **`STOL-writer`.** The file is locked for as long as it is open, and the
//! system lets the lock go however the process ends, so two stols never
//! write one file.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::types::Value;
use rusqlite::{Connection, ErrorCode, params_from_iter};
use serde::{Serialize, de::DeserializeOwned};
use stol_host::sql::{Sql, SqlValue};
use stol_host::store::{SqlStore, SqlStoreError};

use crate::journal;

/// The store `stol` keeps its records of type `R` in.
pub type Records<R> = SqlStore<Sqlite, R>;

/// A SQLite database in a file, as [`SqlStore`] asks one.
#[derive(Debug, Clone)]
pub struct Sqlite(Arc<Mutex<Connection>>);

impl Sqlite {
    /// The database in the file at `path`, made when there is none, and
    /// locked for as long as this is open.
    pub(crate) fn open(path: &Path) -> rusqlite::Result<Self> {
        let connection = Connection::open(path)?;
        // Another stol holds the lock for as long as it runs: no wait helps.
        connection.busy_timeout(Duration::ZERO)?;
        // `fullfsync`: on macOS a plain flush leaves the disk's own cache.
        connection.execute_batch("PRAGMA locking_mode = EXCLUSIVE; PRAGMA fullfsync = ON;")?;
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Sql for Sqlite {
    type Error = rusqlite::Error;

    fn exec(&self, query: &str, bindings: Vec<SqlValue>) -> rusqlite::Result<Vec<Vec<SqlValue>>> {
        let connection = self.connection();
        let mut statement = connection.prepare_cached(query)?;
        let columns = statement.column_count();
        let bindings = bindings.into_iter().map(|value| match value {
            SqlValue::Null => Value::Null,
            SqlValue::Integer(number) => Value::Integer(number),
            SqlValue::Text(text) => Value::Text(text),
        });
        let rows = statement.query_map(params_from_iter(bindings), |row| {
            (0..columns)
                .map(|column| {
                    Ok(match row.get(column)? {
                        Value::Integer(number) => SqlValue::Integer(number),
                        Value::Text(text) => SqlValue::Text(text),
                        // The store writes no number with a fraction and no
                        // bytes.
                        Value::Null | Value::Real(_) | Value::Blob(_) => SqlValue::Null,
                    })
                })
                .collect()
        })?;
        rows.collect()
    }

    fn transaction<T, E>(
        &self,
        work: impl FnOnce() -> Result<T, E>,
    ) -> rusqlite::Result<Result<T, E>> {
        self.connection().execute_batch("BEGIN IMMEDIATE")?;
        let done = work();
        let kept = match &done {
            Ok(_) => self.connection().execute_batch("COMMIT"),
            Err(_) => Ok(()),
        };
        if done.is_err() || kept.is_err() {
            // A full disk may have undone it already: then there is nothing
            // to roll back, and that is not the error to tell.
            let _ = self.connection().execute_batch("ROLLBACK");
        }
        kept.map(|()| done)
    }
}

/// Open the records kept in the file at `path`, creating the file if there
/// is none. A journal, the file of lines a stol before decision 0051 kept,
/// is carried over first ([`journal::carry_over`]). The directory the file
/// lives in is not created.
///
/// # Errors
///
/// One of kind [`io::ErrorKind::ResourceBusy`] when another stol has the
/// file open; else why the file cannot be opened, is not a database, or is a
/// journal that cannot be read.
pub fn open<R>(path: impl AsRef<Path>) -> io::Result<Records<R>>
where
    R: Serialize + DeserializeOwned,
{
    let path = path.as_ref();
    journal::carry_over::<R>(path)?;
    let records = Sqlite::open(path)
        .and_then(|sql| {
            // One flush a step, where the default takes several.
            sql.connection().execute_batch("PRAGMA journal_mode = WAL")?;
            Ok(sql)
        })
        .map_err(SqlStoreError::Sql)
        .and_then(SqlStore::open);
    records.map_err(|error| match error {
        SqlStoreError::Sql(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => {
            in_use(path)
        }
        error => io::Error::other(format!("{}: {error}", path.display())),
    })
}

/// **`STOL-writer`.** Why a stol does not start over the file at `path`
/// while another runs over it.
pub(crate) fn in_use(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::ResourceBusy,
        format!(
            "another stol is running with its records in {}: stop it, or give this one \
             another file (data, or --data)",
            path.display()
        ),
    )
}
