# springs-data

Spring Data's repository pattern for Rust, on top of [`sqlx`](https://github.com/launchbadge/sqlx) and [`springs-rs`](https://github.com/ShipItAndPray/springs-rs). Sister project to [`transactional-rs`](https://github.com/ShipItAndPray/transactional-rs).

```rust
use sqlx::sqlite::SqlitePoolOptions;
use springs_data::{derived_queries, query, DataError, Pageable, Pool, Repository};
use transactional::{set_pool, transactional};

#[derive(Debug, Clone, sqlx::FromRow, springs_data::Entity)]
#[table = "users"]
struct User {
    #[id] id: i64,
    email: String,
    name: String,
    active: i64,
}

#[derive(springs_data::Repository)]
#[entity(User)]
struct UserRepository { pool: Pool }

#[derived_queries(entity = User)]
impl UserRepository {
    #[query]
    async fn find_by_email(&self, email: String) -> Result<Option<User>, DataError> {}

    #[query]
    async fn find_by_active_and_email(
        &self, active: i64, email: String,
    ) -> Result<Vec<User>, DataError> {}

    #[query]
    async fn delete_by_email(&self, email: String) -> Result<(), DataError> {}
}

#[transactional]
async fn bulk_insert(repo: &UserRepository, users: Vec<User>) -> Result<usize, DataError> {
    for u in users { repo.save(u).await?; }
    Ok(0)
}
```

`repo.save(u).await?`, `repo.find_by_id(1).await?`, `repo.find_all_paged(Pageable::new(0, 20)).await?` — same surface as Spring Data's `CrudRepository`. Wrap a method in `#[transactional]` and the repo's queries automatically join the active transaction; on `Err`, everything rolls back.

## What you get

| Surface                                  | Where it comes from                     |
|------------------------------------------|------------------------------------------|
| `find_all`, `find_by_id`, `save`, `delete_by_id`, `count`, `exists_by_id`, `find_all_paged` | `Repository<E, Id>` trait, blanket-implemented by `#[derive(Repository)]` |
| Compile-time SQL strings                 | `#[derive(Entity)]`                      |
| `find_by_<f>`, `find_by_<f>_and_<f>`, `delete_by_<f>` | `#[derived_queries(entity = E)]` + `#[query]` |
| Auto-join active transaction             | Repo methods check `transactional::has_active_tx()` and use the task-local tx if present, else the pool |
| Sqlite/Postgres/MySQL switch             | `--features sqlite|postgres|mysql` (sqlite default) |

## How `#[derive(Entity)]` builds the SQL

For a struct
```rust
#[derive(sqlx::FromRow, springs_data::Entity)]
#[table = "users"]
struct User { #[id] id: i64, email: String, name: String, active: i64 }
```
the macro emits `impl Entity for User` with these consts:

| Const           | Value                                                                        |
|-----------------|------------------------------------------------------------------------------|
| `TABLE`         | `"users"` (or snake_case + pluralized struct name if `#[table]` is omitted)  |
| `ID_COLUMN`     | `"id"`                                                                       |
| `COLUMNS`       | `["id", "email", "name", "active"]`                                          |
| `SELECT_ALL`    | `SELECT id, email, name, active FROM users`                                  |
| `SELECT_BY_ID`  | `SELECT id, email, name, active FROM users WHERE id = ?`                     |
| `INSERT`        | `INSERT INTO users (id, email, name, active) VALUES (?, ?, ?, ?)`            |
| `UPDATE`        | `UPDATE users SET email = ?, name = ?, active = ? WHERE id = ?`              |
| `DELETE_BY_ID`  | `DELETE FROM users WHERE id = ?`                                             |
| `COUNT`         | `SELECT COUNT(*) FROM users`                                                 |
| `EXISTS_BY_ID`  | `SELECT EXISTS(SELECT 1 FROM users WHERE id = ?)`                            |
| `SELECT_PAGED`  | `SELECT id, email, name, active FROM users ORDER BY id LIMIT ? OFFSET ?`     |

Postgres-style `$N` placeholders are emitted when `springs-data` is built with `--features postgres` (the macro feature is forwarded automatically).

## Derived-query grammar (v0.1)

Method names are parsed into SQL by a small, deliberately-limited parser:

| Method name pattern                          | Generated WHERE clause                     | Result type                  |
|----------------------------------------------|--------------------------------------------|------------------------------|
| `find_by_<field>`                            | `WHERE <field> = ?`                        | `Result<Option<E>>`          |
| `find_by_<field>_and_<field>` (and so on)    | `WHERE <f1> = ? AND <f2> = ? ...`          | `Result<Vec<E>>` or `Result<Option<E>>` |
| `delete_by_<field>` (and `_and_` chains)     | `DELETE ... WHERE <field> = ?` (chain via `AND`) | `Result<()>`            |

The result-type contract:

- `Result<Option<E>>` → `fetch_optional`
- `Result<Vec<E>>` → `fetch_all`
- `Result<()>` → `execute` (use this for `delete_by_*`)

The parser is intentionally strict. Anything else is a compile error with a message that names the supported patterns. There is no `OrderBy`, no `Like`, no `Top`, no `Containing`, no `IsNull`, no projections, no DTO mapping in v0.1 — see roadmap below.

Field names in the method must match column names in the table exactly (the macro does not pluralize, alias, or convert case for them).

## Pagination

```rust
let page: Page<User> = repo.find_all_paged(Pageable::new(0, 20)).await?;
page.total_elements;   // total row count
page.total_pages();    // ceil(total / size)
page.content;          // Vec<E>
```

Order is `ORDER BY <id_column>`; v0.1 does not let you change the sort. Use a raw query when you need a different order.

## Transactional integration

Every generated method first checks `transactional::has_active_tx()`. If a transaction is active in the current task, the query runs against `&mut **transactional::tx().await?`; otherwise it runs against `&self.pool`. In practice that means:

```rust
#[transactional]
async fn rename(repo: &UserRepository, id: i64, new_name: String) -> Result<(), AppError> {
    let mut u = repo.find_by_id(id).await?.ok_or(AppError::NotFound)?;
    u.name = new_name;
    repo.save(u).await?;            // joins the active tx, not the pool
    Ok(())
}
```

If `rename` returns `Err`, both the read and the (re-)insert roll back together. If you call `repo.save` outside any `#[transactional]` boundary, it auto-commits against the pool, exactly like raw `sqlx`.

## Dropping down to raw `sqlx`

`Repository<E, Id>` is a thin facade. The `pool` field is public, and every entity exposes its compile-time SQL through the `Entity` trait. When you outgrow the macro:

```rust
let rows = sqlx::query_as::<_, User>(
    "SELECT id, email, name, active FROM users WHERE active = ? ORDER BY name LIMIT 10"
)
.bind(1)
.fetch_all(&repo.pool)
.await?;
```

You can also reuse the entity's compile-time SQL:
```rust
let sql = format!("{} ORDER BY name", <User as springs_data::Entity>::SELECT_ALL);
```

## DI integration with `springs-rs`

`UserRepository` is a plain struct with a `pool: Pool` field, so you wire it with the regular `#[component]` macro from [`springs-rs`](https://github.com/ShipItAndPray/springs-rs). v0.1 does not add a separate `#[component]` annotation — annotate the repo struct yourself:

```rust
use std::sync::Arc;
#[springs::component]
#[derive(springs_data::Repository)]
#[entity(User)]
pub struct UserRepository {
    pool: springs_data::Pool,
}
```

A future `springs-data-springs` adapter crate will register the pool as a bean and forward `#[component]` automatically. For now, register the pool manually in `Application::run` (or call `transactional::set_pool` once at startup) and inject it via constructor.

## Workspace

```
springs-data/
├── crates/
│   ├── springs-data/          runtime: Repository<T,Id>, Entity, Page, Pageable, errors
│   └── springs-data-macros/   proc-macros: #[derive(Entity)], #[derive(Repository)], #[derived_queries]/#[query]
└── examples/users/            CRUD + transactional rollback demo
```

## Verification

```
cargo build --workspace
cargo test  --workspace        # 6 integration tests against in-memory sqlite
cargo run -p users-example     # prints inserts, paginates, and shows transactional rollback
```

## Roadmap (v0.2 and beyond)

The following are deliberately **not** in v0.1. They are tracked so you can plan around them:

- `OrderBy` / `OrderByDesc` clauses in derived queries.
- `Like` / `Containing` / `StartingWith` / `EndingWith`.
- `Top<N>` / `First<N>`.
- `IsNull` / `IsNotNull` / `True` / `False`.
- `Or`-joined predicates (only `And` is wired in v0.1).
- Projections / DTO mapping (return `(i64, String)` or a non-entity struct from a derived query).
- `update_by_*` and `count_by_*` derived queries.
- Native `update` returning the affected row.
- Auto-generated keys (treat insert-with-default as upsert).
- A first-class `#[component]` adapter that registers a `Repository` bean and the underlying `sqlx::Pool` in a `springs::ApplicationContext`.
- Dialect-aware paging (Postgres `LIMIT/OFFSET` is fine; MySQL/SQL Server need different SQL).

When you hit one of these, the right move is a plain `sqlx::query`/`query_as` against the entity's compile-time SQL, or against a hand-written string. The macro is designed to get out of the way.

## License

MIT.
