use crate::Db;

pub trait Entity: for<'r> sqlx::FromRow<'r, <Db as sqlx::Database>::Row> + Send + Sync + Unpin {
    type Id: Send + Sync + Unpin + 'static;

    const TABLE: &'static str;
    const ID_COLUMN: &'static str;
    const COLUMNS: &'static [&'static str];

    const SELECT_ALL: &'static str;
    const SELECT_BY_ID: &'static str;
    const COUNT: &'static str;
    const EXISTS_BY_ID: &'static str;
    const DELETE_BY_ID: &'static str;
    const INSERT: &'static str;
    const UPDATE: &'static str;
    const SELECT_PAGED: &'static str;
}
