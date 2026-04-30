use sqlx::sqlite::SqlitePoolOptions;
use sqlx::Executor;
#[allow(unused_imports)]
use springs_data::{derived_queries, query, DataError, Pageable, Pool, Repository};
use transactional::{set_pool, transactional};

#[derive(Debug, Clone, sqlx::FromRow, springs_data::Entity)]
#[table = "users"]
struct User {
    #[id]
    id: i64,
    email: String,
    name: String,
    active: i64,
}

#[derive(springs_data::Repository)]
#[entity(User)]
struct UserRepository {
    pool: Pool,
}

#[derived_queries(entity = User)]
impl UserRepository {
    #[query]
    async fn find_by_email(&self, email: String) -> Result<Option<User>, DataError> {}
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error(transparent)]
    Data(#[from] DataError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

#[transactional]
async fn bulk_insert(repo: &UserRepository, users: Vec<User>) -> Result<usize, AppError> {
    let mut count = 0;
    for u in users {
        repo.save(u).await?;
        count += 1;
    }
    Ok(count)
}

#[tokio::main]
async fn main() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("connect");
    pool.execute(
        "CREATE TABLE users (
            id    INTEGER PRIMARY KEY,
            email TEXT NOT NULL UNIQUE,
            name  TEXT NOT NULL,
            active INTEGER NOT NULL
         )",
    )
    .await
    .expect("schema");

    set_pool(pool.clone()).expect("transactional pool already set");

    let repo = UserRepository { pool };

    repo.save(User {
        id: 1,
        email: "alice/local".into(),
        name: "Alice".into(),
        active: 1,
    })
    .await
    .expect("save alice");
    repo.save(User {
        id: 2,
        email: "bob/local".into(),
        name: "Bob".into(),
        active: 1,
    })
    .await
    .expect("save bob");

    println!("--- after initial inserts ---");
    for u in repo.find_all().await.unwrap() {
        println!("{:?}", u);
    }

    let one = repo
        .find_by_email("alice/local".into())
        .await
        .unwrap()
        .expect("alice");
    println!("derived find_by_email -> {}", one.name);

    let page = repo.find_all_paged(Pageable::new(0, 1)).await.unwrap();
    println!(
        "page 0 size 1 -> {} of {} total",
        page.content.len(),
        page.total_elements
    );

    println!("\n--- bulk_insert succeeds ---");
    let added = bulk_insert(
        &repo,
        vec![
            User {
                id: 3,
                email: "carol/local".into(),
                name: "Carol".into(),
                active: 1,
            },
            User {
                id: 4,
                email: "dave/local".into(),
                name: "Dave".into(),
                active: 1,
            },
        ],
    )
    .await
    .expect("bulk ok");
    println!("inserted {} users transactionally", added);
    println!("count after success: {}", repo.count().await.unwrap());

    println!("\n--- bulk_insert with duplicate -> rolls back ---");
    let before = repo.count().await.unwrap();
    let result = bulk_insert(
        &repo,
        vec![
            User {
                id: 5,
                email: "erin/local".into(),
                name: "Erin".into(),
                active: 1,
            },
            User {
                id: 6,
                email: "alice/local".into(),
                name: "Alice2".into(),
                active: 1,
            },
        ],
    )
    .await;
    match result {
        Ok(n) => println!("unexpected success: {n}"),
        Err(e) => println!("rolled back as expected: {e}"),
    }
    let after = repo.count().await.unwrap();
    println!(
        "count before: {before}, count after: {after} (rollback preserved invariant: {})",
        before == after
    );

    println!("\n--- final state ---");
    for u in repo.find_all().await.unwrap() {
        println!("{:?}", u);
    }
}
