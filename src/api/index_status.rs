use crate::api::{AppState, select_latest_versions};
use crate::auth::AuthenticatedUser;
use crate::error::Result;
use crate::metadata::repo_db_contains;
use axum::{
    Json,
    extract::{Path as AxumPath, Query, State},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use utoipa::ToSchema;

/// Query parameters for a package's index status.
#[derive(Debug, Deserialize, ToSchema)]
pub struct IndexStatusQuery {
    /// Package version
    pub version: String,
    /// Repository name (defaults to the configured repository)
    pub repo: Option<String>,
    /// Package architecture (defaults to the configured architecture).
    /// `any` is looked up in the default architecture's database.
    pub arch: Option<String>,
}

/// Whether a package is available for installation.
#[derive(Debug, Serialize, ToSchema)]
pub struct IndexStatusResponse {
    /// True once the package is listed in the generated repository database
    pub indexed: bool,
    /// False when the package is not the latest version for its architecture,
    /// so it will never be added to the repository database
    pub will_index: bool,
}

/// Report whether a package has been indexed for installation
#[utoipa::path(
    get,
    path = "/packages/{name}/index-status",
    params(
        ("name" = String, Path, description = "Package name"),
        ("version" = String, Query, description = "Package version"),
        ("repo" = Option<String>, Query, description = "Repository name"),
        ("arch" = Option<String>, Query, description = "Package architecture")
    ),
    responses(
        (status = 200, description = "Package index status", body = IndexStatusResponse),
        (status = 500, description = "Internal server error")
    ),
    tag = "packages"
)]
pub async fn package_index_status(
    _user: AuthenticatedUser,
    State(state): State<Arc<AppState>>,
    AxumPath(name): AxumPath<String>,
    Query(query): Query<IndexStatusQuery>,
) -> Result<Json<IndexStatusResponse>> {
    let repo = query
        .repo
        .unwrap_or_else(|| state.config.storage.default_repo.clone());
    let package_arch = query
        .arch
        .unwrap_or_else(|| state.config.storage.default_arch.clone());
    let db_arch = if package_arch == "any" {
        state.config.storage.default_arch.clone()
    } else {
        package_arch.clone()
    };

    // The generated database only holds the latest version of each package, so
    // an older version will never appear no matter how long the caller waits.
    let will_index = select_latest_versions(
        state
            .storage
            .list_packages_for_arch(&repo, &db_arch)
            .await?,
    )
    .iter()
    .any(|package| package.name == name && package.version == query.version);

    let indexed = if will_index {
        let filename = format!("{name}-{}-{package_arch}.pkg.tar.zst", query.version);
        let repo_dir = state.storage.db_dir(&repo, &db_arch)?;

        match tokio::task::spawn_blocking(move || repo_db_contains(&repo_dir, &repo, &filename))
            .await
        {
            Ok(Ok(indexed)) => indexed,
            Ok(Err(e)) => {
                tracing::debug!(error = %e, "Repository database not readable yet");
                false
            }
            Err(e) => {
                tracing::warn!(error = %e, "Index status lookup task failed");
                false
            }
        }
    } else {
        false
    };

    Ok(Json(IndexStatusResponse {
        indexed,
        will_index,
    }))
}
