use blackcube_dcore::set_table_prefix;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sea_orm::{ConnectOptions, Database, DatabaseConnection, DbErr};
use thiserror::Error;

/// What a login and a password keep as they are in the address of a database: what `encodeURIComponent` keeps.
const ADDRESS_PART: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// What stops the application from reading its settings or from reaching its database.
#[derive(Debug, Error)]
pub enum CmsSettingsError {
    /// A variable the environment must name, when no setting stands for it.
    #[error("The environment does not name {0}")]
    Missing(&'static str),
    /// The prefix of the tables of a process is given once.
    #[error("Another table prefix was already given to this process")]
    TablePrefix,
    #[error(transparent)]
    Database(#[from] DbErr),
}

/// THE SETTINGS OF THE CMS. One that is not given is read from the environment, under the names of a PHP Blackcube
/// application: `DB_USER`, `DB_PASSWORD`, `DB_HOST`, `DB_PORT`, `DB_DATABASE`, `DB_TABLE_PREFIX`, `APP_TIMEZONE`.
///
/// The environment is the one of the process: an application that keeps it in a `.env` file loads it first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CmsSettings {
    /// Without it: `mysql://<DB_USER>:<DB_PASSWORD>@<DB_HOST>:<DB_PORT>/<DB_DATABASE>`.
    pub database_url: Option<String>,
    /// Without it: `DB_TABLE_PREFIX`, else no prefix.
    pub table_prefix: Option<String>,
    /// Without it: `APP_TIMEZONE`.
    pub timezone: Option<String>,
}

impl CmsSettings {
    /// The address of the database. The login and the password are percent-encoded; `DB_PASSWORD` is empty by
    /// default, `DB_HOST` is `127.0.0.1`, `DB_PORT` is `3306`. Without `DB_USER` or `DB_DATABASE`, and without the
    /// setting that stands for them, it is an error: the application does not start.
    pub fn database_url(&self) -> Result<String, CmsSettingsError> {
        self.database_url_in(&|name| std::env::var(name).ok())
    }

    /// The prefix of the tables of the site.
    pub fn table_prefix(&self) -> String {
        self.table_prefix
            .clone()
            .or(std::env::var("DB_TABLE_PREFIX").ok())
            .unwrap_or_default()
    }

    /// The time zone of the MySQL session, so of `NOW()`, which the publication dates are compared with. Absent or
    /// empty, nothing is set: the zone of the server is kept.
    pub fn timezone(&self) -> Option<String> {
        self.timezone
            .clone()
            .or(std::env::var("APP_TIMEZONE").ok())
            .filter(|timezone| timezone.is_empty() == false)
    }

    /// `true` when the variable is `true`, `1` or `yes`, in any case; a variable the environment does not name is
    /// off.
    pub fn is_enabled(name: &str) -> bool {
        let value = std::env::var(name).unwrap_or_default().to_lowercase();

        ["true", "1", "yes"].contains(&value.as_str())
    }

    /// `APP_DEBUG`.
    pub fn is_debug() -> bool {
        CmsSettings::is_enabled("APP_DEBUG")
    }

    /// Opens the connection of the CMS: its address, the time zone of its sessions, and the prefix of its tables given
    /// to dcore.
    pub async fn connect(&self) -> Result<DatabaseConnection, CmsSettingsError> {
        let timezone = self.timezone();
        let mut options = ConnectOptions::new(self.database_url()?);

        options.map_sqlx_mysql_opts(move |options| options.timezone(timezone.clone()));

        match set_table_prefix(&self.table_prefix()) {
            true => Ok(Database::connect(options).await?),
            false => Err(CmsSettingsError::TablePrefix),
        }
    }

    fn database_url_in(&self, environment: &dyn Fn(&str) -> Option<String>) -> Result<String, CmsSettingsError> {
        match &self.database_url {
            Some(database_url) => Ok(database_url.clone()),
            None => {
                let user = environment("DB_USER").ok_or(CmsSettingsError::Missing("DB_USER"))?;
                let password = environment("DB_PASSWORD").unwrap_or_default();
                let host = environment("DB_HOST").unwrap_or("127.0.0.1".to_owned());
                let port = environment("DB_PORT").unwrap_or("3306".to_owned());
                let database = environment("DB_DATABASE").ok_or(CmsSettingsError::Missing("DB_DATABASE"))?;

                Ok(format!(
                    "mysql://{}:{}@{host}:{port}/{database}",
                    utf8_percent_encode(&user, ADDRESS_PART),
                    utf8_percent_encode(&password, ADDRESS_PART),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CmsSettings, CmsSettingsError};

    #[test]
    fn builds_the_address_of_the_database_as_a_php_application_names_it() {
        let settings = CmsSettings::default();
        let named = |name: &str| match name {
            "DB_USER" => Some("cms user".to_owned()),
            "DB_PASSWORD" => Some("p@ss:w/rd!*'()~é".to_owned()),
            "DB_DATABASE" => Some("blackcube".to_owned()),
            _ => None,
        };
        let complete = |name: &str| match name {
            "DB_HOST" => Some("db.local".to_owned()),
            "DB_PORT" => Some("3307".to_owned()),
            "DB_PASSWORD" => None,
            other => named(other),
        };
        let given = CmsSettings {
            database_url: Some("mysql://given".to_owned()),
            ..CmsSettings::default()
        };

        assert_eq!(
            settings.database_url_in(&named).expect("an address"),
            "mysql://cms%20user:p%40ss%3Aw%2Frd!*'()~%C3%A9@127.0.0.1:3306/blackcube"
        );
        assert_eq!(
            settings.database_url_in(&complete).expect("an address"),
            "mysql://cms%20user:@db.local:3307/blackcube"
        );
        assert_eq!(given.database_url_in(&|_| None).expect("an address"), "mysql://given");
        assert!(matches!(
            settings.database_url_in(&|_| None),
            Err(CmsSettingsError::Missing("DB_USER"))
        ));
        assert!(matches!(
            settings.database_url_in(&|name| (name == "DB_USER").then(|| "cms".to_owned())),
            Err(CmsSettingsError::Missing("DB_DATABASE"))
        ));
    }
}
