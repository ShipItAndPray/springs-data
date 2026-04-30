use sqlx::sqlite::SqlitePoolOptions;
use sqlx::Executor;
#[allow(unused_imports)]
use springs_data::{derived_queries, query, DataError, Page, Pageable, Pool, Repository};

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

    #[query]
    async fn find_by_active_and_email(
        &self,
        active: i64,
        email: String,
    ) -> Result<Vec<User>, DataError> {
    }

    #[query]
    async fn delete_by_email(&self, email: String) -> Result<(), DataError> {}
}

async fn setup() -> Pool {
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
    pool
}

#[tokio::test]
async fn save_and_find_by_id() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    let saved = repo
        .save(User {
            id: 1,
            email: "alice/x".into(),
            name: "Alice".into(),
            active: 1,
        })
        .await
        .unwrap();
    assert_eq!(saved.email, "alice/x");

    let fetched = repo.find_by_id(1).await.unwrap().expect("present");
    assert_eq!(fetched.name, "Alice");
}

#[tokio::test]
async fn find_all_returns_multiple() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    for (i, e) in [(1, "a/x"), (2, "b/x"), (3, "c/x")] {
        repo.save(User {
            id: i,
            email: e.into(),
            name: "n".into(),
            active: 1,
        })
        .await
        .unwrap();
    }
    let all = repo.find_all().await.unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn delete_by_id_removes() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    repo.save(User {
        id: 1,
        email: "a/x".into(),
        name: "n".into(),
        active: 1,
    })
    .await
    .unwrap();
    assert!(repo.exists_by_id(1).await.unwrap());
    repo.delete_by_id(1).await.unwrap();
    assert!(!repo.exists_by_id(1).await.unwrap());
    assert_eq!(repo.count().await.unwrap(), 0);
}

#[tokio::test]
async fn derived_find_by_email() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    repo.save(User {
        id: 1,
        email: "match/x".into(),
        name: "M".into(),
        active: 1,
    })
    .await
    .unwrap();
    repo.save(User {
        id: 2,
        email: "other/x".into(),
        name: "O".into(),
        active: 1,
    })
    .await
    .unwrap();

    let hit = repo
        .find_by_email("match/x".into())
        .await
        .unwrap()
        .expect("found");
    assert_eq!(hit.id, 1);

    let miss = repo.find_by_email("nope/x".into()).await.unwrap();
    assert!(miss.is_none());
}

#[tokio::test]
async fn derived_find_by_two_fields_and_delete_by() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    repo.save(User {
        id: 1,
        email: "a/x".into(),
        name: "A".into(),
        active: 1,
    })
    .await
    .unwrap();
    let dup = repo
        .save(User {
            id: 2,
            email: "a/x".into(),
            name: "B".into(),
            active: 0,
        })
        .await;
    assert!(dup.is_err(), "expected UNIQUE violation");

    repo.save(User {
        id: 3,
        email: "b/x".into(),
        name: "B".into(),
        active: 1,
    })
    .await
    .unwrap();

    let hits = repo
        .find_by_active_and_email(1, "a/x".into())
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);

    repo.delete_by_email("a/x".into()).await.unwrap();
    assert_eq!(repo.count().await.unwrap(), 1);
}

#[tokio::test]
async fn pagination_returns_first_page() {
    let pool = setup().await;
    let repo = UserRepository { pool };
    for i in 1..=5 {
        repo.save(User {
            id: i,
            email: format!("u{i}/x"),
            name: "n".into(),
            active: 1,
        })
        .await
        .unwrap();
    }

    let page: Page<User> = repo.find_all_paged(Pageable::new(0, 2)).await.unwrap();
    assert_eq!(page.content.len(), 2);
    assert_eq!(page.total_elements, 5);
    assert_eq!(page.total_pages(), 3);
    assert_eq!(page.content[0].id, 1);
    assert_eq!(page.content[1].id, 2);

    let page2 = repo.find_all_paged(Pageable::new(2, 2)).await.unwrap();
    assert_eq!(page2.content.len(), 1);
    assert_eq!(page2.content[0].id, 5);
}

fn _entity_consts_are_compile_time() {
    assert_eq!(<User as springs_data::Entity>::TABLE, "users");
    assert_eq!(<User as springs_data::Entity>::ID_COLUMN, "id");
    assert_eq!(
        <User as springs_data::Entity>::COLUMNS,
        &["id", "email", "name", "active"]
    );
}
