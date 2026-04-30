use crate::{DataError, Entity, Page, Pageable};
use async_trait::async_trait;

#[async_trait]
pub trait Repository<E, Id>: Send + Sync
where
    E: Entity<Id = Id>,
    Id: Send + Sync + 'static,
{
    async fn save(&self, entity: E) -> Result<E, DataError>;
    async fn find_by_id(&self, id: Id) -> Result<Option<E>, DataError>;
    async fn find_all(&self) -> Result<Vec<E>, DataError>;
    async fn delete_by_id(&self, id: Id) -> Result<(), DataError>;
    async fn count(&self) -> Result<i64, DataError>;
    async fn exists_by_id(&self, id: Id) -> Result<bool, DataError>;
    async fn find_all_paged(&self, page: Pageable) -> Result<Page<E>, DataError>;
}
