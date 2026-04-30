//! springs-data — Spring Data's repository pattern for Rust on top of `sqlx`.

#[cfg(not(any(feature = "sqlite", feature = "postgres", feature = "mysql")))]
compile_error!("springs-data: enable exactly one of `sqlite`, `postgres`, or `mysql`");

#[cfg(any(
    all(feature = "sqlite", feature = "postgres"),
    all(feature = "sqlite", feature = "mysql"),
    all(feature = "postgres", feature = "mysql"),
))]
compile_error!("springs-data: enable exactly one of `sqlite`, `postgres`, `mysql` (not multiple)");

#[cfg(feature = "sqlite")]
pub type Db = sqlx::Sqlite;
#[cfg(feature = "postgres")]
pub type Db = sqlx::Postgres;
#[cfg(feature = "mysql")]
pub type Db = sqlx::MySql;

pub type Pool = sqlx::Pool<Db>;

pub use async_trait::async_trait;
pub use sqlx;
pub use springs_data_macros::{derived_queries, query, Entity, Repository};
pub use transactional;

mod entity;
mod error;
mod page;
mod repository;

pub use entity::Entity;
pub use error::DataError;
pub use page::{Page, Pageable};
pub use repository::Repository;
