//! Path A helper: `RepoSelect<E>` extension for tenant-scoped ParadeDB lexical
//! filters mapped directly through `<E as Exposed>::Wire`.

use std::future::Future;

use nest_rs_seaorm::sea_orm::{ColumnTrait, EntityTrait};
use nest_rs_seaorm::{Exposed, RepoSelect, ServiceError, SoftDeletable, live_condition};

use crate::error::SearchError;
use crate::tenant::{SearchTenant, resolve_tenant_value};

/// Extension trait on NestRS [`RepoSelect`] for Path A ParadeDB lexical searches.
///
/// Path A composes bound ParadeDB predicates (e.g. `Column::Description.pdb_match_any(q)`)
/// directly on `Repo::<E>::scoped(Action::Read).filter(...)`. Calling [`all_wire`](Self::all_wire)
/// automatically enforces the tenant partition equality from [`SearchTenant`] (failing
/// closed when no tenant is bound), converts [`RepoError`](nest_rs_seaorm::RepoError) into
/// [`ServiceError`], and maps every row through `<E as Exposed>::Wire::from` so raw
/// `E::Model` values never leave the service.
pub trait RepoParadeDbExt<E: EntityTrait + Exposed>: Sized {
    /// Appends `<tenant_column> = $tenant` from [`SearchTenant`] so ParadeDB
    /// `partition_by` indexes can prune foreign partitions even when Ability is broader.
    fn filter_tenant(self) -> Result<Self, SearchError>
    where
        E: SearchTenant<E>;

    /// Repeats `live_condition::<E>()` (`deleted_at IS NULL`) so a partial
    /// ParadeDB index `WHERE deleted_at IS NULL` stays eligible.
    fn filter_live(self) -> Self
    where
        E: SoftDeletable;

    /// Executes the scoped `RepoSelect` with tenant equality enforced and maps
    /// every returned `E::Model` through `<E as Exposed>::Wire::from`.
    fn all_wire(self) -> impl Future<Output = Result<Vec<E::Wire>, ServiceError>> + Send;
}

impl<E> RepoParadeDbExt<E> for RepoSelect<E>
where
    E: EntityTrait + Exposed + SearchTenant<E>,
    E::Model: Send + Sync,
{
    fn filter_tenant(self) -> Result<Self, SearchError>
    where
        E: SearchTenant<E>,
    {
        let tenant = resolve_tenant_value::<E>()?;
        Ok(self.filter(E::tenant_column().eq(tenant)))
    }

    fn filter_live(self) -> Self
    where
        E: SoftDeletable,
    {
        self.filter(live_condition::<E>())
    }

    async fn all_wire(self) -> Result<Vec<E::Wire>, ServiceError> {
        let tenant = resolve_tenant_value::<E>().map_err(ServiceError::from)?;
        let models = self
            .filter(E::tenant_column().eq(tenant))
            .all()
            .await
            .map_err(ServiceError::from)?;
        Ok(models.iter().map(E::Wire::from).collect())
    }
}
