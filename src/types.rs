use std::sync::LazyLock;

use blackcube_dcore::DcoreError;
use blackcube_dcore::models::r#type;
use fancy_regex::Regex;
use sea_orm::{ActiveModelTrait, ActiveValue, ColumnTrait, TransactionTrait};

use crate::cms::Cms;
use crate::handlers::CmsElements;

/// Where a word starts in a route written in camel case: `serverError`, `HTMLPage`.
static WORD_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?<!\p{Lu})(\p{Lu})|(\p{Lu})(?=\p{Ll})").expect("a pattern"));

/// The name of the type written for a route: the route in words, lower case. `not-found` is `not found`,
/// `serverError` is `server error`, `HTMLPage` is `html page`.
pub fn type_name(route: &str) -> String {
    WORD_START
        .replace_all(route, " $0")
        .replace(['-', '_', '.'], " ")
        .trim()
        .to_lowercase()
}

impl Cms {
    /// WRITES A TYPE FOR EACH ROUTE NO TYPE CARRIES, when the application starts: an editor finds the handlers of the
    /// application in the administration without anyone typing them.
    ///
    /// A type that carries the route is left as it is: no type is changed, no type is deleted. When another type
    /// already has the name, nothing is written and a warning is logged.
    pub async fn register_types(&self) -> Result<(), DcoreError> {
        for (route, elements) in &self.content.served {
            self.register_type(route, *elements).await?;
        }

        Ok(())
    }

    async fn register_type(&self, route: &str, elements: CmsElements) -> Result<(), DcoreError> {
        let name = type_name(route);

        match (self.is_carried(route).await?, self.is_named(&name).await?) {
            (true, _) => Ok(()),
            (false, true) => {
                tracing::warn!(
                    "Route \"{route}\": no type was written, a type named \"{name}\" carries another handler"
                );

                Ok(())
            }
            (false, false) => self.write_type(route, name, elements).await,
        }
    }

    /// One transaction. When the write fails and the route is carried meanwhile — two applications starting together
    /// —, the failure is ignored; otherwise it is logged and answered.
    async fn write_type(&self, route: &str, name: String, elements: CmsElements) -> Result<(), DcoreError> {
        let transaction = self.content.dcore.database().begin().await?;
        let written = r#type::ActiveModel {
            name: ActiveValue::Set(name.clone()),
            handler: ActiveValue::Set(Some(route.to_owned())),
            content_allowed: ActiveValue::Set(elements != CmsElements::Tags),
            tag_allowed: ActiveValue::Set(elements != CmsElements::Contents),
            ..Default::default()
        }
        .insert(&transaction)
        .await;

        match written {
            Ok(_) => {
                transaction.commit().await?;
                tracing::info!("Route \"{route}\": type \"{name}\" written");

                Ok(())
            }
            Err(error) => {
                transaction.rollback().await?;

                match self.is_carried(route).await? {
                    true => Ok(()),
                    false => {
                        tracing::error!("Route \"{route}\": type \"{name}\" not written: {error}");

                        Err(DcoreError::from(error))
                    }
                }
            }
        }
    }

    async fn is_carried(&self, route: &str) -> Result<bool, DcoreError> {
        self.content
            .dcore
            .scope(None)
            .models()
            .query::<r#type::Entity>()
            .filter(r#type::Column::Handler.eq(route))
            .exists()
            .await
    }

    async fn is_named(&self, name: &str) -> Result<bool, DcoreError> {
        self.content
            .dcore
            .scope(None)
            .models()
            .query::<r#type::Entity>()
            .filter(r#type::Column::Name.eq(name))
            .exists()
            .await
    }
}
