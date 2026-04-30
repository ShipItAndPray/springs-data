use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("sqlx: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("entity not found: {0}")]
    NotFound(String),

    #[error("invalid query: {0}")]
    InvalidQuery(String),
}
