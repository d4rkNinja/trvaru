//! Storage adapters: protected file-container store, MongoDB and
//! PostgreSQL-family stores, and connection probing. Structurally
//! zero-knowledge: only ciphertext envelopes and routing metadata pass
//! through this layer.

pub(crate) mod postgres;

use std::sync::{Arc, Mutex};

use crate::infrastructure::locking::LocalLocking;
use crate::modules::database::documents::{
    DatabaseDocument, FileContainer, VaultDocument, container_from_bytes, container_to_bytes,
    database_document_from_json, database_document_to_json, vault_document_from_json,
    vault_document_to_json,
};
use crate::modules::database::remote::{PostgresFlavor, RemoteTarget, is_valid_postgres_schema};
use crate::modules::database::store::{
    DatabaseStoreFactoryPort, DatabaseStorePort, DatabaseVaultRead, STORE_INSPECTION_SCAN_LIMIT,
    StoreError, StoreInspection, StoreProbe,
};
use crate::security::protection::{
    LockGuard, LockPort, ProtectedFileSystemPort, ProtectionErrorKind,
};
use crate::shared::paths::ProtectedPathBuf;

/// File-container store: one database per file, atomic whole-container
/// publication through the protected filesystem port.
pub struct FileDatabaseStore<'a> {
    fs: &'a dyn ProtectedFileSystemPort,
    path: ProtectedPathBuf,
}

impl<'a> FileDatabaseStore<'a> {
    pub fn new(fs: &'a dyn ProtectedFileSystemPort, path: ProtectedPathBuf) -> Self {
        Self { fs, path }
    }

    fn read_container(&mut self) -> Result<Option<FileContainer>, StoreError> {
        let bytes = match self.fs.read_owner_only_file(
            &self.path,
            crate::modules::database::documents::CONTAINER_MAX_BYTES,
        ) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ProtectionErrorKind::NotFound => return Ok(None),
            // A peer mid-publication (atomic replace window, Windows sharing
            // violation, interrupted/blocked open) is transient contention,
            // classified `Busy` by the filesystem adapter: surface it as the
            // retryable conflict so bounded retry loops re-read once the
            // writer commits. Stable failures (Unsafe from a genuinely
            // exposed, linked, or wrong-owner file; OperationFailed from a
            // non-transient OS error) stay hard datastore failures.
            Err(error) if error.kind() == ProtectionErrorKind::Busy => {
                return Err(StoreError::Conflict);
            }
            Err(_) => return Err(StoreError::Operation),
        };
        container_from_bytes(&bytes)
            .map(Some)
            .ok_or(StoreError::Invalid)
    }

    fn mutation_lock_path(&self) -> Result<ProtectedPathBuf, StoreError> {
        let mut name = self.path.as_path().as_os_str().to_os_string();
        name.push(".lock");
        ProtectedPathBuf::new(std::path::PathBuf::from(name)).map_err(|_| StoreError::Invalid)
    }

    /// Serializes the read/check/publish sequence across cooperating Trvaru
    /// processes. The lock is held by the returned guard for the entire
    /// mutation; without it two processes could both pass the revision check
    /// and silently overwrite each other's encrypted container.
    fn acquire_mutation_lock(&self) -> Result<Box<dyn LockGuard>, StoreError> {
        let path = self.mutation_lock_path()?;
        let metadata = format!(
            "{{\"ownerPid\":{},\"purpose\":\"kavrix-database-container\"}}",
            std::process::id()
        );
        LocalLocking::new()
            .try_acquire(&path, metadata.as_bytes())
            .map_err(|error| match error.kind() {
                // Lock rendezvous failures (held lock or transient OS
                // contention under parallel load) are retryable for the
                // caller's bounded contention loop; the budget still
                // fails closed on exhaustion. Unsafe and stable operation
                // failures keep their hard classifications instead of
                // consuming that budget.
                ProtectionErrorKind::Busy | ProtectionErrorKind::Exists => StoreError::Conflict,
                ProtectionErrorKind::Unsafe => StoreError::Unsupported,
                _ => StoreError::Operation,
            })
    }

    fn write_container(
        &mut self,
        container: &FileContainer,
        create: bool,
    ) -> Result<(), StoreError> {
        let bytes = container_to_bytes(container);
        let result = if create {
            self.fs.create_owner_only_file(&self.path, bytes.as_bytes())
        } else {
            self.fs
                .replace_owner_only_file(&self.path, bytes.as_bytes())
        };
        match result {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ProtectionErrorKind::Exists => Err(StoreError::Conflict),
            // A peer mid-publication holds the target open (Windows sharing
            // violation) or the staged rename races a peer's replace; the
            // filesystem adapter classifies both `Busy`. That is transient
            // contention for the caller's bounded retry loop, exactly like
            // the `Busy` container reads above, not a hard datastore
            // failure. Stable failures (unsafe target, non-transient OS
            // error) stay `Operation`.
            Err(error) if error.kind() == ProtectionErrorKind::Busy => Err(StoreError::Conflict),
            Err(_) => Err(StoreError::Operation),
        }
    }
}

impl DatabaseStorePort for FileDatabaseStore<'_> {
    fn create_database(&mut self, database: &DatabaseDocument) -> Result<(), StoreError> {
        let container = FileContainer {
            database: database.clone(),
            vaults: vec![],
        };
        self.write_container(&container, true)
    }

    fn import_snapshot(
        &mut self,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
    ) -> Result<(), StoreError> {
        crate::modules::database::store::validate_snapshot_routing(database, vaults)?;
        let _mutation_lock = self.acquire_mutation_lock()?;
        // A file container holds exactly one database: any existing
        // container (this database or another) conflicts, and the create-only
        // publication below also fails on any other occupied destination.
        if self.read_container()?.is_some() {
            return Err(StoreError::Conflict);
        }
        let container = FileContainer {
            database: database.clone(),
            vaults: vaults.to_vec(),
        };
        self.write_container(&container, true)
    }

    fn create_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
        vault: &VaultDocument,
    ) -> Result<(), StoreError> {
        let _mutation_lock = self.acquire_mutation_lock()?;
        let mut container = self.read_container()?.ok_or(StoreError::Invalid)?;
        // The container is authoritative for which database it holds: never
        // splice a caller's database over a different identity merely because
        // its revision happens to match.
        if container.database.id != database.id
            || vault.database_id != database.id
            || container.database.revision != expected_revision
            || database.revision != expected_revision + 1
        {
            return Err(StoreError::Conflict);
        }
        if container
            .vaults
            .iter()
            .any(|existing| existing.id == vault.id)
        {
            return Err(StoreError::Conflict);
        }
        container.database = database.clone();
        container.vaults.push(vault.clone());
        self.write_container(&container, false)
    }

    fn update_database(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        let _mutation_lock = self.acquire_mutation_lock()?;
        let mut container = self.read_container()?.ok_or(StoreError::Invalid)?;
        if container.database.id != database.id
            || container.database.revision != expected_revision
            || database.revision != expected_revision + 1
        {
            return Err(StoreError::Conflict);
        }
        container.database = database.clone();
        self.write_container(&container, false)
    }

    fn read_database(&mut self, database_id: &str) -> Result<Option<DatabaseDocument>, StoreError> {
        let container = self.read_container()?;
        Ok(container
            .filter(|container| container.database.id == database_id)
            .map(|container| container.database))
    }

    fn read_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<Option<VaultDocument>, StoreError> {
        let Some(container) = self.read_container()? else {
            return Ok(None);
        };
        if container.database.id != database_id {
            return Ok(None);
        }
        Ok(container
            .vaults
            .into_iter()
            .find(|vault| vault.database_id == database_id && vault.id == vault_id))
    }

    fn read_database_with_vaults(
        &mut self,
        database_id: &str,
    ) -> Result<Option<(DatabaseDocument, Vec<VaultDocument>)>, StoreError> {
        let Some(container) = self.read_container()? else {
            return Ok(None);
        };
        if container.database.id != database_id {
            return Ok(None);
        }
        Ok(Some((container.database, container.vaults)))
    }

    fn read_database_and_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<DatabaseVaultRead, StoreError> {
        let Some(container) = self.read_container()? else {
            return Ok(DatabaseVaultRead::DatabaseMissing);
        };
        if container.database.id != database_id {
            return Ok(DatabaseVaultRead::DatabaseMissing);
        }
        let Some(vault) = container
            .vaults
            .into_iter()
            .find(|vault| vault.database_id == database_id && vault.id == vault_id)
        else {
            return Ok(DatabaseVaultRead::VaultMissing);
        };
        Ok(DatabaseVaultRead::Found {
            database: Box::new(container.database),
            vault: Box::new(vault),
        })
    }

    fn update_vault(
        &mut self,
        vault: &VaultDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        let _mutation_lock = self.acquire_mutation_lock()?;
        let mut container = self.read_container()?.ok_or(StoreError::Invalid)?;
        if container.database.id != vault.database_id
            || vault.revision != expected_revision.saturating_add(1)
        {
            return Err(StoreError::Conflict);
        }
        let Some(existing) = container
            .vaults
            .iter_mut()
            .find(|existing| existing.id == vault.id && existing.database_id == vault.database_id)
        else {
            return Err(StoreError::Conflict);
        };
        if existing.revision != expected_revision {
            return Err(StoreError::Conflict);
        }
        *existing = vault.clone();
        self.write_container(&container, false)
    }

    fn delete_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_database_revision: u64,
        vault_id: &str,
        expected_vault_revision: u64,
    ) -> Result<(), StoreError> {
        let _mutation_lock = self.acquire_mutation_lock()?;
        let mut container = self.read_container()?.ok_or(StoreError::Invalid)?;
        if container.database.id != database.id
            || container.database.revision != expected_database_revision
            || database.revision != expected_database_revision + 1
        {
            return Err(StoreError::Conflict);
        }
        let position = container
            .vaults
            .iter()
            .position(|vault| vault.database_id == database.id && vault.id == vault_id)
            .ok_or(StoreError::Conflict)?;
        if container.vaults[position].revision != expected_vault_revision {
            return Err(StoreError::Conflict);
        }
        container.vaults.remove(position);
        container.database = database.clone();
        self.write_container(&container, false)
    }

    fn list_vaults(&mut self, database_id: &str) -> Result<Vec<VaultDocument>, StoreError> {
        let container = self.read_container()?;
        container.map_or_else(
            || Ok(vec![]),
            |container| {
                if container.database.id == database_id {
                    Ok(container.vaults)
                } else {
                    Ok(vec![])
                }
            },
        )
    }

    fn inspect_contents(&mut self) -> Result<StoreInspection, StoreError> {
        let Some(container) = self.read_container()? else {
            return Ok(StoreInspection::empty());
        };
        Ok(StoreInspection {
            database_records: vec![container.database],
            malformed_database_records: 0,
            vault_records: container.vaults,
            malformed_vault_records: 0,
        })
    }
}

/// MongoDB store over the official synchronous driver. Documents are stored
/// in `databaseCollection` keyed by `_id = databaseId` and in
/// `vaultCollection` keyed by `_id = "<databaseId>:<vaultId>"`. Vault
/// creation runs inside a multi-document transaction with snapshot read
/// concern and majority write concern.
pub struct MongoDatabaseStore {
    client: mongodb::sync::Client,
    database: mongodb::sync::Database,
    database_collection: String,
    vault_collection: String,
}

fn bson_document(value: &serde_json::Value) -> Result<mongodb::bson::Document, StoreError> {
    match mongodb::bson::to_bson(value).map_err(|_| StoreError::Operation)? {
        mongodb::bson::Bson::Document(document) => Ok(document),
        _ => Err(StoreError::Operation),
    }
}

fn keyed_json_document(
    document: mongodb::bson::Document,
) -> Result<(String, serde_json::Value), StoreError> {
    let mut document = document;
    let Some(mongodb::bson::Bson::String(key)) = document.remove("_id") else {
        return Err(StoreError::Invalid);
    };
    let json =
        mongodb::bson::from_bson::<serde_json::Value>(mongodb::bson::Bson::Document(document))
            .map_err(|_| StoreError::Invalid)?;
    Ok((key, json))
}

fn database_record_from_bson(
    document: mongodb::bson::Document,
) -> Result<DatabaseDocument, StoreError> {
    let (key, json) = keyed_json_document(document)?;
    let database = database_document_from_json(&json).ok_or(StoreError::Invalid)?;
    if key != database.id {
        return Err(StoreError::Invalid);
    }
    Ok(database)
}

fn vault_record_from_bson(document: mongodb::bson::Document) -> Result<VaultDocument, StoreError> {
    let (key, json) = keyed_json_document(document)?;
    let vault = vault_document_from_json(&json).ok_or(StoreError::Invalid)?;
    if key != format!("{}:{}", vault.database_id, vault.id) {
        return Err(StoreError::Invalid);
    }
    Ok(vault)
}

fn scan_records<T>(
    collection: &mongodb::sync::Collection<mongodb::bson::Document>,
    parse: fn(mongodb::bson::Document) -> Result<T, StoreError>,
) -> Result<(Vec<T>, usize), StoreError> {
    use mongodb::bson::doc;

    let limit = i64::try_from(STORE_INSPECTION_SCAN_LIMIT).map_err(|_| StoreError::Operation)?;
    let mut cursor = collection
        .find(doc! {})
        .limit(limit)
        .run()
        .map_err(|error| map_error(&error))?;
    let mut valid = Vec::new();
    let mut malformed = 0usize;
    for document in cursor.by_ref() {
        let document = document.map_err(|error| map_error(&error))?;
        match parse(document) {
            Ok(record) => valid.push(record),
            Err(StoreError::Invalid) => malformed += 1,
            Err(error) => return Err(error),
        }
    }
    Ok((valid, malformed))
}

fn map_error(error: &mongodb::error::Error) -> StoreError {
    use mongodb::error::ErrorKind;
    match *error.kind {
        ErrorKind::Authentication { .. } => StoreError::Authentication,
        ErrorKind::ServerSelection { .. } | ErrorKind::Io(_) => StoreError::Connection,
        ErrorKind::Write(mongodb::error::WriteFailure::WriteError(ref write_error))
            if write_error.code == 11000 =>
        {
            StoreError::Conflict
        }
        _ => StoreError::Operation,
    }
}

fn durable_write_concern() -> mongodb::options::WriteConcern {
    mongodb::options::WriteConcern::builder()
        .w(mongodb::options::Acknowledgment::Majority)
        .journal(true)
        .build()
}

/// Classifies a mutation failure conservatively. Connectivity and write-concern
/// failures can occur after the server applied the write, so they are ambiguous
/// rather than safely retryable connection/operation failures.
fn map_mutation_error(error: &mongodb::error::Error) -> StoreError {
    use mongodb::error::ErrorKind;
    match *error.kind {
        ErrorKind::Authentication { .. } => StoreError::Authentication,
        ErrorKind::ServerSelection { .. } | ErrorKind::Io(_) => StoreError::Ambiguous,
        ErrorKind::Write(mongodb::error::WriteFailure::WriteError(ref write_error))
            if write_error.code == 11000 =>
        {
            StoreError::Conflict
        }
        ErrorKind::Write(mongodb::error::WriteFailure::WriteConcernError(_)) => {
            StoreError::Ambiguous
        }
        _ => StoreError::Operation,
    }
}

impl MongoDatabaseStore {
    #[must_use]
    pub fn new(
        client: mongodb::sync::Client,
        database: &str,
        database_collection: &str,
        vault_collection: &str,
    ) -> Self {
        Self {
            database: client.database(database),
            client,
            database_collection: database_collection.to_string(),
            vault_collection: vault_collection.to_string(),
        }
    }

    fn databases(&self) -> mongodb::sync::Collection<mongodb::bson::Document> {
        self.database
            .collection::<mongodb::bson::Document>(&self.database_collection)
    }

    fn vaults(&self) -> mongodb::sync::Collection<mongodb::bson::Document> {
        self.database
            .collection::<mongodb::bson::Document>(&self.vault_collection)
    }
}

impl DatabaseStorePort for MongoDatabaseStore {
    fn create_database(&mut self, database: &DatabaseDocument) -> Result<(), StoreError> {
        let mut document = bson_document(&database_document_to_json(database))?;
        document.insert("_id", database.id.clone());
        self.databases()
            .insert_one(document)
            .write_concern(durable_write_concern())
            .run()
            .map_err(|error| map_mutation_error(&error))?;
        Ok(())
    }

    fn import_snapshot(
        &mut self,
        database: &DatabaseDocument,
        vaults: &[VaultDocument],
    ) -> Result<(), StoreError> {
        use mongodb::bson::doc;
        use mongodb::options::{ReadConcern, WriteConcern};
        crate::modules::database::store::validate_snapshot_routing(database, vaults)?;
        let mut session = self
            .client
            .start_session()
            .run()
            .map_err(|error| map_error(&error))?;
        session
            .start_transaction()
            .read_concern(ReadConcern::snapshot())
            .write_concern(
                WriteConcern::builder()
                    .w(mongodb::options::Acknowledgment::Majority)
                    .journal(true)
                    .build(),
            )
            .run()
            .map_err(|_| StoreError::Unsupported)?;
        let result = (|| -> Result<(), StoreError> {
            let occupied = self
                .databases()
                .count_documents(doc! { "_id": database.id.clone() })
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            if occupied != 0 {
                return Err(StoreError::Conflict);
            }
            // Any vault row already routed to this database id — imported key
            // or not — claims the database's vault namespace and must abort
            // the import rather than merge with foreign records.
            let stray_vaults = self
                .vaults()
                .count_documents(doc! {
                    "_id": doc! { "$regex": format!("^{}:", regex_escape(&database.id)) }
                })
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            if stray_vaults != 0 {
                return Err(StoreError::Conflict);
            }
            let mut db_document = bson_document(&database_document_to_json(database))?;
            db_document.insert("_id", database.id.clone());
            self.databases()
                .insert_one(db_document)
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            for vault in vaults {
                let mut vault_document = bson_document(&vault_document_to_json(vault))?;
                vault_document.insert("_id", format!("{}:{}", vault.database_id, vault.id));
                self.vaults()
                    .insert_one(vault_document)
                    .session(&mut session)
                    .run()
                    .map_err(|error| map_error(&error))?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => session
                .commit_transaction()
                .run()
                .map_err(|_| StoreError::Ambiguous),
            Err(error) => {
                let _ = session.abort_transaction().run();
                Err(error)
            }
        }
    }

    fn create_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
        vault: &VaultDocument,
    ) -> Result<(), StoreError> {
        use mongodb::bson::doc;
        use mongodb::options::{ReadConcern, WriteConcern};
        let mut session = self
            .client
            .start_session()
            .run()
            .map_err(|error| map_error(&error))?;
        session
            .start_transaction()
            .read_concern(ReadConcern::snapshot())
            .write_concern(
                WriteConcern::builder()
                    .w(mongodb::options::Acknowledgment::Majority)
                    .journal(true)
                    .build(),
            )
            .run()
            .map_err(|_| StoreError::Unsupported)?;
        let result = (|| -> Result<(), StoreError> {
            let mut db_document = bson_document(&database_document_to_json(database))?;
            db_document.insert("_id", database.id.clone());
            let updated = self
                .databases()
                .update_one(
                    doc! { "_id": database.id.clone(), "revision": i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)? },
                    doc! { "$set": db_document },
                )
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            if updated.matched_count != 1 {
                return Err(StoreError::Conflict);
            }
            let mut vault_document = bson_document(&vault_document_to_json(vault))?;
            vault_document.insert("_id", format!("{}:{}", vault.database_id, vault.id));
            self.vaults()
                .insert_one(vault_document)
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            Ok(())
        })();
        match result {
            Ok(()) => session
                .commit_transaction()
                .run()
                .map_err(|_| StoreError::Ambiguous),
            Err(error) => {
                let _ = session.abort_transaction().run();
                Err(error)
            }
        }
    }

    fn update_database(
        &mut self,
        database: &DatabaseDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        use mongodb::bson::doc;
        let mut document = bson_document(&database_document_to_json(database))?;
        document.insert("_id", database.id.clone());
        let updated = self
            .databases()
            .update_one(
                doc! {
                    "_id": database.id.clone(),
                    "revision": i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)?,
                },
                doc! { "$set": document },
            )
            .write_concern(durable_write_concern())
            .run()
            .map_err(|error| map_mutation_error(&error))?;
        if updated.matched_count != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    fn read_database(&mut self, database_id: &str) -> Result<Option<DatabaseDocument>, StoreError> {
        use mongodb::bson::doc;
        let found = self
            .databases()
            .find_one(doc! { "_id": database_id })
            .run()
            .map_err(|error| map_error(&error))?;
        match found {
            Some(document) => database_record_from_bson(document).map(Some),
            None => Ok(None),
        }
    }

    fn read_vault(
        &mut self,
        database_id: &str,
        vault_id: &str,
    ) -> Result<Option<VaultDocument>, StoreError> {
        use mongodb::bson::doc;
        let found = self
            .vaults()
            .find_one(doc! { "_id": format!("{database_id}:{vault_id}") })
            .run()
            .map_err(|error| map_error(&error))?;
        match found {
            Some(document) => vault_record_from_bson(document).map(Some),
            None => Ok(None),
        }
    }

    fn update_vault(
        &mut self,
        vault: &VaultDocument,
        expected_revision: u64,
    ) -> Result<(), StoreError> {
        use mongodb::bson::doc;
        if vault.revision != expected_revision.saturating_add(1) {
            return Err(StoreError::Conflict);
        }
        let mut document = bson_document(&vault_document_to_json(vault))?;
        let key = format!("{}:{}", vault.database_id, vault.id);
        document.insert("_id", key.clone());
        let updated = self
            .vaults()
            .update_one(
                doc! {
                    "_id": key,
                    "databaseId": vault.database_id.clone(),
                    "revision": i64::try_from(expected_revision).map_err(|_| StoreError::Invalid)?,
                },
                doc! { "$set": document },
            )
            .write_concern(durable_write_concern())
            .run()
            .map_err(|error| map_mutation_error(&error))?;
        if updated.matched_count != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    fn delete_vault_transactional(
        &mut self,
        database: &DatabaseDocument,
        expected_database_revision: u64,
        vault_id: &str,
        expected_vault_revision: u64,
    ) -> Result<(), StoreError> {
        use mongodb::bson::doc;
        use mongodb::options::{ReadConcern, WriteConcern};
        let mut session = self
            .client
            .start_session()
            .run()
            .map_err(|error| map_error(&error))?;
        session
            .start_transaction()
            .read_concern(ReadConcern::snapshot())
            .write_concern(
                WriteConcern::builder()
                    .w(mongodb::options::Acknowledgment::Majority)
                    .journal(true)
                    .build(),
            )
            .run()
            .map_err(|_| StoreError::Unsupported)?;
        let result = (|| -> Result<(), StoreError> {
            let mut db_document = bson_document(&database_document_to_json(database))?;
            db_document.insert("_id", database.id.clone());
            let updated = self
                .databases()
                .update_one(
                    doc! { "_id": database.id.clone(), "revision": i64::try_from(expected_database_revision).map_err(|_| StoreError::Invalid)? },
                    doc! { "$set": db_document },
                )
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            if updated.matched_count != 1 {
                return Err(StoreError::Conflict);
            }
            let deleted = self
                .vaults()
                .delete_one(doc! {
                    "_id": format!("{}:{}", database.id, vault_id),
                    "databaseId": database.id.clone(),
                    "revision": i64::try_from(expected_vault_revision).map_err(|_| StoreError::Invalid)?,
                })
                .session(&mut session)
                .run()
                .map_err(|error| map_error(&error))?;
            if deleted.deleted_count != 1 {
                return Err(StoreError::Conflict);
            }
            Ok(())
        })();
        match result {
            Ok(()) => session
                .commit_transaction()
                .run()
                .map_err(|_| StoreError::Ambiguous),
            Err(error) => {
                let _ = session.abort_transaction().run();
                Err(error)
            }
        }
    }

    fn list_vaults(&mut self, database_id: &str) -> Result<Vec<VaultDocument>, StoreError> {
        use mongodb::bson::doc;
        let prefix = format!("{database_id}:");
        let mut cursor = self
            .vaults()
            .find(doc! { "_id": { "$regex": format!("^{}", regex_escape(&prefix)) } })
            .run()
            .map_err(|error| map_error(&error))?;
        let mut out = Vec::new();
        for document in cursor.by_ref() {
            let document = document.map_err(|error| map_error(&error))?;
            let vault = vault_record_from_bson(document)?;
            if vault.database_id == database_id {
                out.push(vault);
            }
        }
        Ok(out)
    }

    fn inspect_contents(&mut self) -> Result<StoreInspection, StoreError> {
        let (database_records, malformed_database_records) =
            scan_records(&self.databases(), database_record_from_bson)?;
        let (vault_records, malformed_vault_records) =
            scan_records(&self.vaults(), vault_record_from_bson)?;
        Ok(StoreInspection {
            database_records,
            malformed_database_records,
            vault_records,
            malformed_vault_records,
        })
    }
}

fn regex_escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if matches!(
                c,
                '.' | '^' | '$' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}' | '\\'
            ) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}

/// Outcome of a MongoDB connection probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MongoProbeOutcome {
    pub ok: bool,
    pub transaction_capable: bool,
    pub state: crate::modules::database::store::ProbeState,
    pub detail: String,
}

/// Classifies a failed `ping` from the driver's error facts. Authentication
/// failures surface either as the driver's authentication error kind or as a
/// command error (18 `AuthenticationFailed` / 13 `Unauthorized`); everything
/// else (server selection timeout, I/O, DNS) means the server never answered
/// and no authorization conclusion is possible. Factored over plain facts so
/// the decision is unit-testable without constructing driver errors.
fn classify_ping_failure(
    authentication_kind: bool,
    command_code: Option<i32>,
) -> crate::modules::database::store::ProbeState {
    use crate::modules::database::store::ProbeState;
    if authentication_kind || matches!(command_code, Some(18 | 13)) {
        ProbeState::NotAuthorized
    } else {
        ProbeState::Disconnected
    }
}

fn ping_failure_state(
    error: &mongodb::error::Error,
) -> crate::modules::database::store::ProbeState {
    use mongodb::error::ErrorKind;
    let (authentication_kind, command_code) = match &*error.kind {
        ErrorKind::Authentication { .. } => (true, None),
        ErrorKind::Command(command) => (false, Some(command.code)),
        _ => (false, None),
    };
    classify_ping_failure(authentication_kind, command_code)
}

fn loopback_host(host: &str) -> bool {
    let normalized = host
        .trim()
        .trim_matches('[')
        .trim_matches(']')
        .to_ascii_lowercase();
    if normalized == "localhost" || normalized == "localhost.localdomain" {
        return true;
    }
    normalized
        .parse::<std::net::IpAddr>()
        .is_ok_and(|address| address.is_loopback())
}

fn transport_policy_failure() -> mongodb::error::Error {
    mongodb::error::Error::from(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "insecure remote transport is not enabled",
    ))
}

#[cfg(unix)]
fn unix_socket_is_owner_only(path: &std::path::Path) -> bool {
    use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    metadata.file_type().is_socket()
        && metadata.uid() == rustix::process::geteuid().as_raw()
        && metadata.mode().trailing_zeros() >= 6
}

fn validate_transport_options(
    options: &mongodb::options::ClientOptions,
    allow_insecure_transport: bool,
) -> Result<(), mongodb::error::Error> {
    use mongodb::options::Tls;
    if let Some(Tls::Enabled(tls_options)) = &options.tls
        && tls_options.allow_invalid_certificates == Some(true)
    {
        return Err(transport_policy_failure());
    }
    let tls_enabled = matches!(options.tls, Some(Tls::Enabled(_)));
    if tls_enabled {
        return Ok(());
    }
    let all_loopback = options.hosts.iter().all(|address| match address {
        mongodb::options::ServerAddress::Tcp { host, .. } => loopback_host(host),
        #[cfg(unix)]
        mongodb::options::ServerAddress::Unix { path } => unix_socket_is_owner_only(path),
        _ => false,
    });
    if all_loopback || allow_insecure_transport {
        Ok(())
    } else {
        Err(transport_policy_failure())
    }
}

fn uri_query_bool_true(uri: &str, wanted_key: &str) -> bool {
    let Some((_, query)) = uri.split_once('?') else {
        return false;
    };
    query.split('&').any(|pair| {
        let Some((key, value)) = pair.split_once('=') else {
            return false;
        };
        key.eq_ignore_ascii_case(wanted_key) && value.eq_ignore_ascii_case("true")
    })
}

fn validate_transport_uri(
    uri: &str,
    allow_insecure_transport: bool,
) -> Result<mongodb::options::ClientOptions, StoreError> {
    // rustls does not implement hostname-verification bypass and the driver
    // rejects this option in this build, but reject it explicitly before
    // driver parsing so the policy remains closed if TLS backends/features
    // change. It is never an acceptable transport-security downgrade.
    if uri_query_bool_true(uri, "tlsAllowInvalidHostnames")
        || uri_query_bool_true(uri, "tlsInsecure")
    {
        return Err(StoreError::Connection);
    }
    let options = mongodb::options::ClientOptions::parse(uri)
        .run()
        .map_err(|_| StoreError::Connection)?;
    validate_transport_options(&options, allow_insecure_transport)
        .map_err(|_| StoreError::Connection)?;
    Ok(options)
}

/// Proves transaction capability with a real write-free transaction. The
/// probe starts a snapshot/majority transaction, performs a read in a dedicated
/// non-existent probe namespace, and commits the transaction. It intentionally
/// performs no insert/update/delete, so a successful probe does not persist
/// user-visible state or mutate the target collections.
fn write_free_transaction_probe(client: &mongodb::sync::Client) -> bool {
    use mongodb::bson::doc;
    use mongodb::options::{ReadConcern, WriteConcern};

    let Ok(mut session) = client.start_session().run() else {
        return false;
    };
    if session
        .start_transaction()
        .read_concern(ReadConcern::snapshot())
        .write_concern(
            WriteConcern::builder()
                .w(mongodb::options::Acknowledgment::Majority)
                .journal(true)
                .build(),
        )
        .run()
        .is_err()
    {
        return false;
    }
    let probe_database = client
        .default_database()
        .unwrap_or_else(|| client.database("admin"));
    let probe_read = probe_database
        .collection::<mongodb::bson::Document>("trvaru_transaction_capability_probe")
        .find_one(doc! { "_id": "write-free-transaction-probe" })
        .session(&mut session)
        .run();
    if probe_read.is_err() {
        let _ = session.abort_transaction().run();
        return false;
    }
    if session.commit_transaction().run().is_ok() {
        true
    } else {
        let _ = session.abort_transaction().run();
        false
    }
}

/// Probes a MongoDB deployment: ping, `hello` topology inspection for truthful
/// diagnostics, and a real write-free transaction probe as capability evidence.
/// The URI is consumed in memory only and never logged, persisted, or
/// returned. Errors are classified without echoing the URI.
#[must_use]
pub fn probe_mongo(uri: &str, allow_insecure_transport: bool) -> MongoProbeOutcome {
    use mongodb::bson::doc;

    use crate::modules::database::store::ProbeState;
    let Ok(mut options) = validate_transport_uri(uri, allow_insecure_transport) else {
        return MongoProbeOutcome {
            ok: false,
            transaction_capable: false,
            state: ProbeState::Invalid,
            detail: "connection string is invalid or its transport is not permitted".into(),
        };
    };
    options.server_selection_timeout = Some(std::time::Duration::from_secs(5));
    let Ok(client) = mongodb::sync::Client::with_options(options) else {
        return MongoProbeOutcome {
            ok: false,
            transaction_capable: false,
            state: ProbeState::Invalid,
            detail: "client construction failed".into(),
        };
    };
    let admin = client.database("admin");
    if let Err(error) = admin.run_command(doc! { "ping": 1 }).run() {
        return MongoProbeOutcome {
            ok: false,
            transaction_capable: false,
            state: ping_failure_state(&error),
            // The detail text stays coarse for display compatibility; the
            // typed state above carries the disconnected vs not-authorized
            // distinction for machine consumers.
            detail: "server unreachable or authentication failed".into(),
        };
    }
    let hello = admin.run_command(doc! { "hello": 1 }).run();
    let topology_indicates_transactions = match hello {
        Ok(response) => {
            response.get_str("setName").is_ok()
                || response.get_str("msg").is_ok_and(|m| m == "isdbgrid")
        }
        Err(_) => false,
    };
    let transaction_capable = write_free_transaction_probe(&client);
    MongoProbeOutcome {
        ok: true,
        transaction_capable,
        state: ProbeState::Available,
        detail: if transaction_capable {
            "server reachable; transaction capability proven by a write-free transaction probe"
                .into()
        } else if topology_indicates_transactions {
            "server reachable; transaction capability could not be proven by the write-free transaction probe".into()
        } else {
            "server reachable; transactions not supported by the write-free transaction probe (standalone deployment; a single-member replica set is different and is supported)".into()
        },
    }
}

/// Maximum number of remote connection pools retained by one factory per
/// provider. A process normally serves one profile, so this bound only
/// guards against unbounded growth when callers alternate URIs.
const MAX_MONGO_CLIENTS: usize = 4;
const MAX_POSTGRES_CLIENTS: usize = 4;

/// Connection identity for one MongoDB client. The URI itself is digested
/// rather than retained so a cached entry cannot extend the lifetime of
/// embedded credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MongoClientKey {
    uri_digest: [u8; 32],
    database: String,
    database_collection: String,
    vault_collection: String,
    allow_insecure_transport: bool,
}

fn mongo_client_key(
    uri: &str,
    database: &str,
    database_collection: &str,
    vault_collection: &str,
    allow_insecure_transport: bool,
) -> MongoClientKey {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(uri.as_bytes());
    MongoClientKey {
        uri_digest: hasher.finalize().into(),
        database: database.to_owned(),
        database_collection: database_collection.to_owned(),
        vault_collection: vault_collection.to_owned(),
        allow_insecure_transport,
    }
}

/// Bounded, thread-safe cache for expensive-to-create infrastructure clients.
///
/// Entries are evicted wholesale when the bound is exceeded, which drops the
/// old connection pools instead of accumulating them for the life of the
/// process. A poisoned lock degrades to creating a fresh value; the cache
/// never holds a correctness invariant.
#[derive(Debug)]
struct ClientCache<K, V> {
    entries: Mutex<Vec<(K, V)>>,
    max_entries: usize,
}

impl<K: PartialEq, V: Clone> ClientCache<K, V> {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
            max_entries: max_entries.max(1),
        }
    }

    fn get(&self, key: &K) -> Option<V> {
        self.entries
            .lock()
            .ok()?
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, value)| value.clone())
    }

    fn invalidate(&self, key: &K) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|(candidate, _)| candidate != key);
        }
    }

    fn insert(&self, key: K, value: V) {
        if let Ok(mut entries) = self.entries.lock() {
            if entries.len() >= self.max_entries {
                entries.clear();
            }
            entries.push((key, value));
        }
    }

    fn get_or_create<E>(&self, key: K, create: impl FnOnce() -> Result<V, E>) -> Result<V, E> {
        if let Ok(entries) = self.entries.lock()
            && let Some((_, value)) = entries.iter().find(|(candidate, _)| *candidate == key)
        {
            return Ok(value.clone());
        }
        let value = create()?;
        if let Ok(mut entries) = self.entries.lock() {
            if entries.len() >= self.max_entries {
                entries.clear();
            }
            entries.push((key, value.clone()));
        }
        Ok(value)
    }
}

/// Production store factory implementing the inward feature port.
pub struct LocalDatabaseStoreFactory {
    mongo_clients: ClientCache<MongoClientKey, mongodb::sync::Client>,
    postgres_clients: ClientCache<postgres::PostgresClientKey, postgres::SharedClient>,
}

impl std::fmt::Debug for LocalDatabaseStoreFactory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LocalDatabaseStoreFactory")
            .finish_non_exhaustive()
    }
}

impl Default for LocalDatabaseStoreFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalDatabaseStoreFactory {
    /// Constructs the factory with an empty client cache.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mongo_clients: ClientCache::new(MAX_MONGO_CLIENTS),
            postgres_clients: ClientCache::new(MAX_POSTGRES_CLIENTS),
        }
    }

    fn mongo_store(
        &self,
        uri: &str,
        database: &str,
        database_collection: &str,
        vault_collection: &str,
        allow_insecure_transport: bool,
    ) -> Result<Box<dyn DatabaseStorePort>, StoreError> {
        let options = validate_transport_uri(uri, allow_insecure_transport)?;
        // Reuse the connection pool for repeated operations against the same
        // storage; a fresh client per vault read would reconnect and re-spawn
        // topology monitoring every time.
        let key = mongo_client_key(
            uri,
            database,
            database_collection,
            vault_collection,
            allow_insecure_transport,
        );
        let client = self.mongo_clients.get_or_create(key, || {
            mongodb::sync::Client::with_options(options).map_err(|_| StoreError::Connection)
        })?;
        Ok(Box::new(MongoDatabaseStore::new(
            client,
            database,
            database_collection,
            vault_collection,
        )))
    }

    /// Opens (or reconnects) a shared PostgreSQL client. A cached client
    /// whose connection has been closed is evicted and reconnected so server
    /// restarts do not require a process restart.
    fn postgres_client(
        &self,
        url: &str,
        flavor: PostgresFlavor,
        schema: &str,
        allow_insecure_transport: bool,
    ) -> Result<postgres::SharedClient, StoreError> {
        let key = postgres::postgres_client_key(url, flavor, schema, allow_insecure_transport);
        if let Some(client) = self.postgres_clients.get(&key) {
            let closed = client.lock().map_or(true, |guard| guard.is_closed());
            if !closed {
                return Ok(client);
            }
            self.postgres_clients.invalidate(&key);
        }
        let client = postgres::connect_postgres(url, flavor, allow_insecure_transport)?;
        let shared: postgres::SharedClient = Arc::new(Mutex::new(client));
        self.postgres_clients.insert(key, shared.clone());
        Ok(shared)
    }
}

impl DatabaseStoreFactoryPort for LocalDatabaseStoreFactory {
    fn file_store<'a>(
        &'a self,
        fs: &'a dyn ProtectedFileSystemPort,
        path: ProtectedPathBuf,
    ) -> Box<dyn DatabaseStorePort + 'a> {
        Box::new(FileDatabaseStore::new(fs, path))
    }

    fn remote_store(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> Result<Box<dyn DatabaseStorePort>, StoreError> {
        match target {
            RemoteTarget::MongoDb {
                database,
                database_collection,
                vault_collection,
            } => self.mongo_store(
                database_url,
                database,
                database_collection,
                vault_collection,
                allow_insecure_transport,
            ),
            RemoteTarget::Postgres { flavor, schema } => {
                if !is_valid_postgres_schema(schema) {
                    return Err(StoreError::Invalid);
                }
                let client =
                    self.postgres_client(database_url, *flavor, schema, allow_insecure_transport)?;
                // A recorded layout newer than this build fails closed on
                // every connect, before any operation runs.
                postgres::check_schema_version(&client, schema)?;
                let reconnect_url = database_url.to_owned();
                let flavor = *flavor;
                Ok(Box::new(postgres::PostgresDatabaseStore::new(
                    client,
                    Box::new(move || {
                        postgres::connect_postgres(&reconnect_url, flavor, allow_insecure_transport)
                    }),
                    schema,
                )))
            }
        }
    }

    fn validate_remote_transport(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> Result<(), StoreError> {
        match target {
            RemoteTarget::MongoDb { .. } => {
                validate_transport_uri(database_url, allow_insecure_transport).map(|_| ())
            }
            RemoteTarget::Postgres { flavor, schema } => {
                if !is_valid_postgres_schema(schema) {
                    return Err(StoreError::Invalid);
                }
                postgres::validate_postgres_transport(
                    database_url,
                    *flavor,
                    allow_insecure_transport,
                )
            }
        }
    }

    fn probe_remote(
        &self,
        target: &RemoteTarget,
        database_url: &str,
        allow_insecure_transport: bool,
    ) -> StoreProbe {
        match target {
            RemoteTarget::MongoDb { .. } => {
                let outcome = probe_mongo(database_url, allow_insecure_transport);
                StoreProbe {
                    ok: outcome.ok,
                    transaction_capable: outcome.transaction_capable,
                    state: outcome.state,
                    detail: outcome.detail,
                }
            }
            RemoteTarget::Postgres { flavor, schema } => {
                postgres::probe_postgres(*flavor, schema, database_url, allow_insecure_transport)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{classify_ping_failure, loopback_host, probe_mongo, validate_transport_uri};
    use crate::modules::database::store::ProbeState;

    #[test]
    fn ping_failure_classification_distinguishes_authorization_from_reachability() {
        // Driver authentication error kind: the server answered and rejected
        // the credentials.
        assert_eq!(classify_ping_failure(true, None), ProbeState::NotAuthorized);
        // Command errors 18 (AuthenticationFailed) and 13 (Unauthorized).
        assert_eq!(
            classify_ping_failure(false, Some(18)),
            ProbeState::NotAuthorized
        );
        assert_eq!(
            classify_ping_failure(false, Some(13)),
            ProbeState::NotAuthorized
        );
        // Any other command error, and transport/selection failures with no
        // command error at all, mean the server never answered.
        assert_eq!(
            classify_ping_failure(false, Some(101)),
            ProbeState::Disconnected
        );
        assert_eq!(classify_ping_failure(false, None), ProbeState::Disconnected);
        // Stable JSON labels consumers switch on.
        assert_eq!(ProbeState::Available.as_str(), "available");
        assert_eq!(ProbeState::Disconnected.as_str(), "disconnected");
        assert_eq!(ProbeState::NotAuthorized.as_str(), "not-authorized");
        assert_eq!(ProbeState::Invalid.as_str(), "invalid");
    }

    #[test]
    fn loopback_recognition_uses_ip_parsing_not_text_prefixes() {
        assert!(loopback_host("localhost"));
        assert!(loopback_host("127.0.0.1"));
        assert!(loopback_host("::1"));
        assert!(!loopback_host("127.000.1"));
        assert!(!loopback_host("127.1.evil.example"));
        assert!(!loopback_host("203.0.113.10"));
    }

    #[test]
    fn transport_policy_accepts_loopback_and_tls_but_rejects_remote_plaintext() {
        assert!(validate_transport_uri("mongodb://127.0.0.1:27017/trvaru", false).is_ok());
        assert!(validate_transport_uri("mongodb://localhost:27017/trvaru", false).is_ok());
        assert!(validate_transport_uri("mongodb://example.com/trvaru?tls=true", false).is_ok());
        assert!(validate_transport_uri("mongodb://203.0.113.10:27017/trvaru", false).is_err());
        assert!(validate_transport_uri("mongodb://203.0.113.10:27017/trvaru", true).is_ok());
    }

    #[test]
    fn transport_policy_rejects_tls_validation_bypasses() {
        for uri in [
            "mongodb://example.com/trvaru?tls=true&tlsAllowInvalidCertificates=true",
            "mongodb://example.com/trvaru?tls=true&tlsInsecure=true",
            "mongodb://example.com/trvaru?tls=true&tlsAllowInvalidHostnames=true",
        ] {
            assert!(
                validate_transport_uri(uri, true).is_err(),
                "{uri} must be rejected"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn unix_socket_transport_requires_owner_only_socket() {
        use std::os::unix::fs::PermissionsExt as _;

        // Unix socket paths have a short platform length limit, so this test
        // uses a deliberately short repository-local path under `target`.
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("ms");
        std::fs::create_dir_all(&directory).expect("directory");
        let socket = directory.join(format!("s{}.sock", std::process::id()));
        let listener = std::os::unix::net::UnixListener::bind(&socket).expect("bind socket");
        let uri = format!("mongodb://{}", urlencoded_socket_path(&socket));
        // A freshly bound listener inherits the process umask. Make the two
        // safety states explicit rather than depending on the host umask.
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))
            .expect("chmod socket");
        assert!(validate_transport_uri(&uri, false).is_ok());
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o666))
            .expect("chmod exposed socket");
        assert!(validate_transport_uri(&uri, false).is_err());
        drop(listener);
        std::fs::remove_file(&socket).expect("remove socket");
        let _ = std::fs::remove_dir(&directory);
    }

    #[cfg(unix)]
    fn urlencoded_socket_path(path: &std::path::Path) -> String {
        // MongoDB URI Unix socket hosts are percent-encoded path strings.
        // Test paths are ASCII, so byte-wise percent encoding of separators is
        // sufficient and avoids adding a dependency.
        path.to_string_lossy()
            .bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (byte as char).to_string()
                }
                _ => format!("%{byte:02X}"),
            })
            .collect()
    }

    #[test]
    fn client_cache_reuses_by_key_and_evicts_at_the_bound() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let cache = super::ClientCache::<String, Arc<AtomicUsize>>::new(2);
        let creations = Arc::new(AtomicUsize::new(0));
        let make = |key: &str| {
            let creations = creations.clone();
            cache
                .get_or_create(key.to_owned(), move || {
                    creations.fetch_add(1, Ordering::Relaxed);
                    Ok::<_, ()>(Arc::new(AtomicUsize::new(0)))
                })
                .expect("infallible creation")
        };

        let first = make("a");
        let second = make("a");
        assert!(
            Arc::ptr_eq(&first, &second),
            "same key must reuse the value"
        );
        assert_eq!(creations.load(Ordering::Relaxed), 1);
        let _ = make("b");
        assert_eq!(creations.load(Ordering::Relaxed), 2);
        // The bound is 2, so a third distinct key clears the cache.
        let _ = make("c");
        assert_eq!(creations.load(Ordering::Relaxed), 3);
        let _ = make("a");
        assert_eq!(creations.load(Ordering::Relaxed), 4);
    }

    pub(crate) const DIGEST: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    pub(crate) const TIMESTAMP: &str = "2024-01-01T00:00:00.000Z";

    pub(crate) fn sample_envelope(
        database_id: &str,
        vault_id: Option<&str>,
        entity_type: &str,
        entity_id: &str,
        purpose: &str,
        revision: u64,
    ) -> crate::modules::database::crypto::DatabaseEnvelope {
        use crate::modules::database::crypto::{DatabaseAad, DatabaseEnvelope};
        use crate::security::crypto::{AEAD_NONCE_BYTES, AEAD_TAG_BYTES};

        DatabaseEnvelope {
            nonce: [1u8; AEAD_NONCE_BYTES],
            ciphertext: vec![1, 2, 3],
            tag: [2u8; AEAD_TAG_BYTES],
            aad: DatabaseAad {
                version: 1,
                database_id: database_id.into(),
                vault_id: vault_id.map(str::to_owned),
                entity_type: entity_type.into(),
                entity_id: entity_id.into(),
                purpose: purpose.into(),
                schema_version: 1,
                key_version: 1,
                revision,
                metadata_digest: DIGEST.into(),
            },
            key_version: 1,
        }
    }

    pub(crate) fn sample_database(
        id: &str,
        revision: u64,
    ) -> crate::modules::database::documents::DatabaseDocument {
        use crate::modules::database::crypto::ROOT_WRAP_CONTEXT;
        use crate::modules::database::documents::{DatabaseDocument, KeySlot, SlotDerivation};

        let slot_id = format!("slot_{id}");
        DatabaseDocument {
            id: id.into(),
            schema_version: 1,
            cryptographic_version: 1,
            current_key_version: 1,
            key_slot: KeySlot {
                slot_version: 1,
                id: slot_id.clone(),
                slot_type: "portable-key".into(),
                state: "active".into(),
                key_version: 1,
                derivation: SlotDerivation {
                    salt: vec![1u8; 32],
                    context: ROOT_WRAP_CONTEXT.into(),
                },
                wrapped_database_root: sample_envelope(
                    id,
                    None,
                    "wrapped-database-root",
                    &slot_id,
                    "database-root",
                    0,
                ),
                created_at: TIMESTAMP.into(),
                revoked_at: None,
            },
            recovery_slots: vec![],
            revision,
            encrypted_catalog: sample_envelope(
                id,
                None,
                "database-catalog",
                id,
                "catalog",
                revision,
            ),
            catalog_metadata_digest: DIGEST.into(),
            created_at: TIMESTAMP.into(),
            updated_at: TIMESTAMP.into(),
        }
    }

    pub(crate) fn sample_vault(
        database_id: &str,
        id: &str,
    ) -> crate::modules::database::documents::VaultDocument {
        use crate::modules::database::documents::VaultDocument;
        use crate::modules::vault::payload::{VaultAad, VaultEnvelope};
        use crate::security::crypto::{AEAD_NONCE_BYTES, AEAD_TAG_BYTES};

        VaultDocument {
            database_id: database_id.into(),
            id: id.into(),
            schema_version: 1,
            cryptographic_version: 1,
            current_key_version: 1,
            database_revision: 1,
            revision: 0,
            wrapped_vault_root: sample_envelope(
                database_id,
                Some(id),
                "wrapped-vault-root",
                id,
                "vault-root",
                1,
            ),
            encrypted_payload: VaultEnvelope {
                nonce: [3u8; AEAD_NONCE_BYTES],
                ciphertext: vec![4, 5, 6],
                tag: [4u8; AEAD_TAG_BYTES],
                aad: VaultAad {
                    version: 1,
                    vault_id: id.into(),
                    entity_type: "vault-preferences".into(),
                    entity_id: id.into(),
                    group_id: None,
                    parent_id: None,
                    purpose: "vault-preferences".into(),
                    schema_version: 1,
                    key_version: 1,
                },
                revision: 0,
                metadata_digest: DIGEST.into(),
                key_version: 1,
            },
            payload_metadata_digest: DIGEST.into(),
            created_at: TIMESTAMP.into(),
            updated_at: TIMESTAMP.into(),
        }
    }

    #[test]
    fn transactional_vault_creation_rejects_a_foreign_database_identity() {
        use super::{DatabaseStorePort, FileDatabaseStore, StoreError};
        use crate::infrastructure::filesystem::LocalProtectedFileSystem;
        use crate::shared::paths::ProtectedPathBuf;

        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!(
                "storage-identity-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
        std::fs::create_dir_all(&directory).expect("create test directory");
        let path = ProtectedPathBuf::new(directory.join("trvaru.vault")).expect("protected path");
        let fs = LocalProtectedFileSystem;
        let mut store = FileDatabaseStore::new(&fs, path);

        store
            .create_database(&sample_database("db_first", 0))
            .expect("seed container");
        // Same revision, different database identity: a revision-only check
        // would splice the second database over the first.
        let error = store
            .create_vault_transactional(
                &sample_database("db_second", 1),
                0,
                &sample_vault("db_second", "vault_second"),
            )
            .expect_err("foreign database identity must be rejected");
        assert_eq!(error, StoreError::Conflict);
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// Delegates every operation to the real local filesystem except
    /// `replace_owner_only_file`, which always fails with the configured kind.
    struct FlakyReplaceFs {
        inner: crate::infrastructure::filesystem::LocalProtectedFileSystem,
        replace_kind: crate::security::protection::ProtectionErrorKind,
        replace_calls: std::sync::atomic::AtomicUsize,
    }

    impl crate::security::protection::ProtectedFileSystemPort for FlakyReplaceFs {
        fn validate_new_file_destination(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.validate_new_file_destination(path)
        }

        fn validate_file_path_shape(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.validate_file_path_shape(path)
        }

        fn validate_new_file_destination_with_creatable_parent(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner
                .validate_new_file_destination_with_creatable_parent(path)
        }

        fn validate_creatable_directory_chain(
            &self,
            directory: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.validate_creatable_directory_chain(directory)
        }

        fn inspect_path(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<
            crate::security::protection::PathOccupant,
            crate::security::protection::ProtectionError,
        > {
            self.inner.inspect_path(path)
        }

        fn create_owner_only_file(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
            bytes: &[u8],
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.create_owner_only_file(path, bytes)
        }

        fn replace_owner_only_file(
            &self,
            _path: &crate::shared::paths::ProtectedPathBuf,
            _bytes: &[u8],
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.replace_calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(crate::security::protection::ProtectionError::new(
                self.replace_kind,
                "injected publication failure",
            ))
        }

        fn read_owner_only_file(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
            maximum_bytes: u64,
        ) -> Result<Vec<u8>, crate::security::protection::ProtectionError> {
            self.inner.read_owner_only_file(path, maximum_bytes)
        }

        fn ensure_owner_only_directory(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.ensure_owner_only_directory(path)
        }

        fn delete_regular_file(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.delete_regular_file(path)
        }

        fn remove_empty_directory(
            &self,
            path: &crate::shared::paths::ProtectedPathBuf,
        ) -> Result<(), crate::security::protection::ProtectionError> {
            self.inner.remove_empty_directory(path)
        }

        fn canonicalize_for_comparison(
            &self,
            path: &std::path::Path,
        ) -> Result<std::path::PathBuf, crate::security::protection::ProtectionError> {
            self.inner.canonicalize_for_comparison(path)
        }

        fn canonicalize_operational(
            &self,
            path: &std::path::Path,
        ) -> Result<std::path::PathBuf, crate::security::protection::ProtectionError> {
            self.inner.canonicalize_operational(path)
        }
    }

    /// Regression pin for the beta.9 macOS release-gate failures: a `Busy`
    /// publication failure (peer mid-publication, sharing violation) must
    /// surface as retryable `Conflict`, never `Operation` — the latter
    /// escapes every bounded contention loop and reaches users as
    /// `DATASTORE_FAILURE`. Stable failures stay `Operation`.
    #[test]
    fn busy_publication_failure_is_conflict_not_operation() {
        use super::{DatabaseStorePort, FileDatabaseStore, StoreError};
        use crate::infrastructure::filesystem::LocalProtectedFileSystem;
        use crate::security::protection::ProtectionErrorKind;
        use crate::shared::paths::ProtectedPathBuf;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!(
                "storage-busy-write-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
        std::fs::create_dir_all(&directory).expect("create test directory");
        let path = ProtectedPathBuf::new(directory.join("trvaru.vault")).expect("protected path");
        let real_fs = LocalProtectedFileSystem;
        {
            let mut store = FileDatabaseStore::new(&real_fs, path.clone());
            store
                .create_database(&sample_database("db_busy", 0))
                .expect("seed container");
        }

        // `Busy` on replace: retryable contention, not a datastore failure.
        let busy_fs = FlakyReplaceFs {
            inner: LocalProtectedFileSystem,
            replace_kind: ProtectionErrorKind::Busy,
            replace_calls: AtomicUsize::new(0),
        };
        let mut busy_store = FileDatabaseStore::new(&busy_fs, path.clone());
        let probed = busy_store.read_database_with_vaults("db_busy");
        assert!(
            matches!(&probed, Ok(Some(_))),
            "seeded container must read through the wrapper FS: {probed:?}"
        );
        let busy_error = busy_store
            .update_database(&sample_database("db_busy", 1), 0)
            .expect_err("busy publication must fail");
        assert_eq!(
            busy_error,
            StoreError::Conflict,
            "Busy publication is transient contention and must stay retryable"
        );
        assert_eq!(busy_fs.replace_calls.load(Ordering::Relaxed), 1);

        // Stable `Unsafe` on replace: still a hard operation failure.
        let unsafe_fs = FlakyReplaceFs {
            inner: LocalProtectedFileSystem,
            replace_kind: ProtectionErrorKind::Unsafe,
            replace_calls: AtomicUsize::new(0),
        };
        let mut unsafe_store = FileDatabaseStore::new(&unsafe_fs, path);
        let unsafe_error = unsafe_store
            .update_database(&sample_database("db_busy", 1), 0)
            .expect_err("unsafe publication must fail");
        assert_eq!(unsafe_error, StoreError::Operation);

        let _ = std::fs::remove_dir_all(&directory);
    }

    struct ProbeMongod(std::process::Child);

    #[cfg(any(unix, windows))]
    impl Drop for ProbeMongod {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Real-server evidence for the probe state classification: a wrong
    /// password against an auth-enabled mongod is `NotAuthorized`, correct
    /// credentials are `Available`, and a dead port is `Disconnected`.
    /// Ignored by default; requires `TRVARU_MONGOD`.
    #[test]
    #[ignore = "requires TRVARU_MONGOD and starts a repository-local mongod"]
    #[allow(clippy::too_many_lines)]
    fn probe_states_distinguish_available_disconnected_and_not_authorized() {
        use mongodb::bson::doc;

        let mongod_bin = std::env::var("TRVARU_MONGOD").expect("TRVARU_MONGOD must name mongod");
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("trvaru-test-tmp")
            .join(format!("probe-auth-{}", std::process::id()));
        let dbpath = dir.join("db");
        std::fs::create_dir_all(&dbpath).expect("dbpath");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve port");
        let port = listener.local_addr().expect("port").port();
        drop(listener);
        let child = std::process::Command::new(mongod_bin)
            .args([
                "--dbpath",
                dbpath.to_str().expect("dbpath utf8"),
                "--bind_ip",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--auth",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn mongod");
        let _mongod = ProbeMongod(child);

        // Create the first user through the localhost exception, then verify
        // the server only accepts authenticated connections.
        let admin_uri = format!("mongodb://127.0.0.1:{port}/admin?directConnection=true");
        let mut options = mongodb::options::ClientOptions::parse(&admin_uri)
            .run()
            .expect("parse admin uri");
        options.server_selection_timeout = Some(std::time::Duration::from_secs(10));
        let client = mongodb::sync::Client::with_options(options).expect("client");
        let admin = client.database("admin");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut created = false;
        while std::time::Instant::now() < deadline && !created {
            let create = admin
                .run_command(doc! {
                    "createUser": "probe-user",
                    "pwd": "probe-correct-password-16+",
                    "roles": [{ "role": "readWrite", "db": "admin" }],
                })
                .run();
            created = create.is_ok()
                || create
                    .err()
                    .is_some_and(|error| error.to_string().contains("already exists"));
            if !created {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
        assert!(created, "localhost-exception user creation timed out");

        let good_uri = format!(
            "mongodb://probe-user:probe-correct-password-16%2B@127.0.0.1:{port}/admin?directConnection=true"
        );
        let good = probe_mongo(&good_uri, false);
        assert_eq!(good.state, ProbeState::Available);
        assert!(good.ok);
        assert!(!good.detail.contains("probe-correct-password"));

        let bad_uri = format!(
            "mongodb://probe-user:probe-wrong-password-16%2B@127.0.0.1:{port}/admin?directConnection=true"
        );
        let bad = probe_mongo(&bad_uri, false);
        assert_eq!(bad.state, ProbeState::NotAuthorized);
        assert!(!bad.ok);
        assert!(!bad.detail.contains("probe-wrong-password"));

        let dead = probe_mongo(
            "mongodb://127.0.0.1:59997/admin?directConnection=true",
            false,
        );
        assert_eq!(dead.state, ProbeState::Disconnected);
        assert!(!dead.ok);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
