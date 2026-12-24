//! What the tests share: the measurements taken on `blackcube/ssr` with PHP (`php-ssr.json`, the one of `@blackcube/ssr`,
//! copied as it is, never edited to make a test pass), and the site of the measure on the test database (`DB_URL` of
//! `.env`), its tables under a prefix of their own. No mock.

#![allow(dead_code)]

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use blackcube_dcore::fileprovider::{
    CacheFile, CacheFileOptions, FileConfig, FileProvider, FileProviderOptions, Filesystem, FilesystemConfig,
};
use blackcube_dcore::{Dcore, DcoreConfiguration, set_table_prefix};
use blackcube_ssr::RequestUri;
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::{Mutex, MutexGuard};

pub const TABLE_PREFIX: &str = "rustCms_";

/// The prefix the tables were measured with.
const MEASURED_PREFIX: &str = "nodeDcore_";

/// The tests of one file share the tables: one at a time.
static DATABASE_LOCK: Mutex<()> = Mutex::const_new(());

/// A measurement of the PHP.
pub fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support").join(name);
    let json = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));

    serde_json::from_slice(&json).expect("a measurement in JSON")
}

pub async fn connect() -> DatabaseConnection {
    dotenvy::dotenv().ok();
    let url = std::env::var("DB_URL").expect("DB_URL in .env");
    let mut options = ConnectOptions::new(url);

    options.max_connections(2).sqlx_logging(false);

    Database::connect(options).await.expect("the test database")
}

pub async fn execute(database: &DatabaseConnection, sql: &str) {
    database
        .execute_unprepared(sql)
        .await
        .unwrap_or_else(|error| panic!("{error}\n{sql}"));
}

/// The CMS on its tables, dropped and created again with the rows the migrations write, and the lock that keeps the
/// other tests of the file away from them.
pub async fn dcore() -> (Dcore, MutexGuard<'static, ()>) {
    let guard = DATABASE_LOCK.lock().await;

    assert!(set_table_prefix(TABLE_PREFIX));
    let database = connect().await;

    reset_tables(&database).await;

    (Dcore::new(DcoreConfiguration::new(database)), guard)
}

pub async fn reset_tables(database: &DatabaseConnection) {
    let measured: Value = fixture("php-tables.json");
    let mut script = vec!["SET FOREIGN_KEY_CHECKS = 0".to_owned()];

    for table in measured["tables"].as_array().expect("the tables") {
        let name = prefixed(table["name"].as_str().expect("a name"));
        let create = table["create"].as_str().expect("a statement");

        script.push(format!("DROP TABLE IF EXISTS `{name}`"));
        script.push(prefixed(create));
        for row in table["rows"].as_array().expect("the rows") {
            script.push(insertion(&name, create, row));
        }
    }
    script.push("SET FOREIGN_KEY_CHECKS = 1".to_owned());

    execute(database, &script.join(";\n")).await;
}

/// Writes rows into a table of the CMS, given without its prefix, the foreign keys left unchecked.
pub async fn insert_rows(database: &DatabaseConnection, name: &str, rows: &[Value]) {
    let measured: Value = fixture("php-tables.json");
    let measured_name = format!("{MEASURED_PREFIX}{name}");
    let tables = measured["tables"].as_array().expect("the tables");
    let table = tables
        .iter()
        .find(|table| table["name"] == *measured_name)
        .expect("a table of the CMS");
    let create = table["create"].as_str().expect("a statement");
    let mut script = vec!["SET FOREIGN_KEY_CHECKS = 0".to_owned()];

    script.extend(
        rows.iter()
            .map(|row| insertion(&format!("{TABLE_PREFIX}{name}"), create, row)),
    );
    script.push("SET FOREIGN_KEY_CHECKS = 1".to_owned());

    execute(database, &script.join(";\n")).await;
}

/// The stored files of the measure — the same image under each of its paths — on two local filesystems (`@blfs` in
/// `fs`, `@bltmp` in `tmp`), and a cache of files (`cache`, served under `/cache`), in a temporary folder gone with the
/// value.
pub struct MeasuredFiles {
    pub root: TempDir,
    pub file_provider: FileProvider,
    pub cache_file: CacheFile,
}

impl MeasuredFiles {
    async fn new(measured: &Value) -> Self {
        let root = tempfile::tempdir().expect("a temporary folder");
        let folder = |name: &str| {
            let folder = root.path().join(name);

            std::fs::create_dir(&folder).expect("a folder");

            folder.to_str().expect("a path").to_owned()
        };
        let file_provider = FileProvider::new(FileProviderOptions {
            filesystems: vec![
                ("@blfs".to_owned(), FilesystemConfig::Local { path: folder("fs") }),
                ("@bltmp".to_owned(), FilesystemConfig::Local { path: folder("tmp") }),
            ],
            ..FileProviderOptions::default()
        })
        .expect("a file provider");
        let cache_file = CacheFile::new(CacheFileOptions {
            file_provider: file_provider.clone(),
            cache_path: Some(folder("cache")),
            cache_url: Some("/cache".to_owned()),
        });
        let png = STANDARD
            .decode(measured["png"].as_str().expect("an image"))
            .expect("an image");

        for path in measured["files"].as_array().expect("the files") {
            file_provider
                .write(path.as_str().expect("a path"), &png, FileConfig::default())
                .await
                .expect("a stored file");
        }

        Self {
            root,
            file_provider,
            cache_file,
        }
    }
}

/// The site of the measure of `blackcube/ssr`.
pub struct MeasuredSite {
    pub dcore: Dcore,
    pub files: MeasuredFiles,
    pub rows: Value,
    pub measured: Value,
    _guard: MutexGuard<'static, ()>,
}

impl MeasuredSite {
    /// The site of the measure of the SEO (`node-seo-site.json`), each element given a type whose handler is `page`, the
    /// paths without their leading slash, and two redirections.
    pub async fn write() -> Self {
        let (dcore, guard) = dcore().await;
        let database = dcore.database();
        let rows: Value = fixture("node-seo-site.json");

        for (table, rows) in rows["tables"].as_object().expect("the tables") {
            let sql =
                format!("SET FOREIGN_KEY_CHECKS = 0; DELETE FROM `{TABLE_PREFIX}{table}`; SET FOREIGN_KEY_CHECKS = 1");

            execute(database, &sql).await;
            insert_rows(database, table, rows.as_array().expect("the rows")).await;
        }
        let created = "2026-01-01 00:00:00";
        let redirection = |path: &str, target_url: &str, http_code: i64| json!({"hostId": 1, "path": path, "targetUrl": target_url, "httpCode": http_code, "active": 1, "dateCreate": created});

        insert_rows(
            database,
            "types",
            &[json!({"id": 900, "name": "Page", "handler": "page", "dateCreate": created})],
        )
        .await;
        execute(database, &format!("UPDATE `{TABLE_PREFIX}contents` SET `typeId` = 900")).await;
        execute(database, &format!("UPDATE `{TABLE_PREFIX}tags` SET `typeId` = 900")).await;
        execute(
            database,
            &format!("UPDATE `{TABLE_PREFIX}slugs` SET `path` = TRIM(LEADING '/' FROM `path`)"),
        )
        .await;
        insert_rows(
            database,
            "slugs",
            &[
                redirection("old-page", "https://example.org/new-page", 301),
                redirection("moved", "/a-propos", 302),
            ],
        )
        .await;

        let measured: Value = fixture("php-ssr.json");
        let files = MeasuredFiles::new(&measured).await;
        let configuration = DcoreConfiguration::new(database.clone())
            .with_file_provider(files.file_provider.clone())
            .with_cache_file(files.cache_file.clone());

        Self {
            dcore: Dcore::new(configuration),
            files,
            rows,
            measured,
            _guard: guard,
        }
    }

    pub fn id(&self, kind: &str, name: &str) -> i64 {
        self.rows[kind][name].as_i64().expect("a row of the site")
    }
}

/// What a binding reads of the URL of a request: the host without its port, the path without the query.
pub fn request_uri(url: &str) -> RequestUri {
    let (scheme, rest) = url.split_once("://").expect("a URL");
    let (host, path) = rest.split_once('/').expect("a path");
    let host = host.split(':').next().unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();

    RequestUri::new(scheme, host, format!("/{path}"))
}

fn prefixed(sql: &str) -> String {
    sql.replace(MEASURED_PREFIX, TABLE_PREFIX)
}

/// The statement that writes a row. A column of bits takes a number.
fn insertion(name: &str, create: &str, row: &Value) -> String {
    let row = row.as_object().expect("a row");
    let columns: Vec<String> = row.keys().map(|column| format!("`{column}`")).collect();
    let values: Vec<String> = row
        .iter()
        .map(|(column, value)| {
            let is_bit = create.contains(&format!("`{column}` bit(1)"));

            match value {
                Value::Null => "NULL".to_owned(),
                Value::Bool(value) => u8::from(*value).to_string(),
                Value::Number(value) => value.to_string(),
                Value::String(value) if is_bit => value.clone(),
                Value::String(value) => format!("'{}'", value.replace('\\', "\\\\").replace('\'', "''")),
                other => format!("'{}'", other.to_string().replace('\\', "\\\\").replace('\'', "''")),
            }
        })
        .collect();

    format!(
        "INSERT INTO `{name}` ({}) VALUES ({})",
        columns.join(", "),
        values.join(", ")
    )
}
