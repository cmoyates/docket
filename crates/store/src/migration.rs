//! Schema migrations: numbered, transactional, and preceded by a backup.

use std::path::Path;

use rusqlite::Connection;

use crate::StoreError;

/// Each entry moves the schema up by one version. Released entries never change.
pub(crate) const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_reviews.sql")];

/// Brings the database at `path` up to date with `migrations`. On any failure the database is
/// as it was.
pub(crate) fn migrate(
    connection: &mut Connection,
    path: &Path,
    migrations: &[&str],
) -> Result<(), StoreError> {
    let version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let current = usize::try_from(version).map_err(|_| StoreError::NewerDatabase)?;
    if current > migrations.len() {
        return Err(StoreError::NewerDatabase);
    }
    if current == migrations.len() {
        return Ok(());
    }
    if current > 0 {
        let mut backup = path.as_os_str().to_owned();
        backup.push(format!(".v{current}.backup"));
        // A backup left by an attempt that failed is of the same version, so it still serves.
        if !Path::new(&backup).exists() {
            connection.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
        }
    }
    let transaction = connection.transaction()?;
    for migration in migrations.iter().skip(current) {
        transaction.execute_batch(migration)?;
    }
    transaction.pragma_update(
        None,
        "user_version",
        u32::try_from(migrations.len()).unwrap_or(u32::MAX),
    )?;
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::migrate;
    use crate::StoreError;

    #[test]
    fn a_failed_migration_changes_nothing_and_leaves_a_backup() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("reviews.sqlite");
        let mut connection = Connection::open(&path).expect("opens");
        let first = "CREATE TABLE a (x); INSERT INTO a VALUES (7);";
        migrate(&mut connection, &path, &[first]).expect("migrates");

        let broken = "DROP TABLE a; this is not SQL;";
        assert!(migrate(&mut connection, &path, &[first, broken]).is_err());
        let kept = |connection: &Connection| -> i64 {
            connection
                .query_row("SELECT x FROM a", [], |row| row.get(0))
                .expect("the table is still there")
        };
        assert_eq!(kept(&connection), 7);
        let backup = Connection::open(directory.path().join("reviews.sqlite.v1.backup"));
        assert_eq!(kept(&backup.expect("opens")), 7);

        migrate(&mut connection, &path, &[first, "ALTER TABLE a ADD y;"]).expect("migrates");
    }

    #[test]
    fn a_database_from_a_newer_docket_is_left_alone() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("reviews.sqlite");
        let mut connection = Connection::open(&path).expect("opens");
        connection
            .pragma_update(None, "user_version", 9)
            .expect("sets the version");
        assert!(matches!(
            migrate(&mut connection, &path, &["CREATE TABLE a (x);"]),
            Err(StoreError::NewerDatabase)
        ));
    }
}
