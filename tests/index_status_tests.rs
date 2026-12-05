//! Index status endpoint: reports when an upload is installable from pacman.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::time::Duration;
use tower::util::ServiceExt;

mod common;
use common::{seed_package, setup_test_app_with_storage};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn status_uri(name: &str, version: &str, repo: &str, arch: &str) -> String {
    format!("/api/packages/{name}/index-status?version={version}&repo={repo}&arch={arch}")
}

async fn get_status(
    app: &Router,
    uri: &str,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let response = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), usize::MAX).await?;
    Ok(serde_json::from_slice(&body)?)
}

async fn rebuild(app: &Router, repo: &str, arch: &str) -> TestResult {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/repos/{repo}/os/{arch}/rebuild"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    Ok(())
}

async fn wait_until_indexed(app: &Router, uri: &str) -> TestResult {
    for _ in 0..100 {
        let status = get_status(app, uri).await?;
        if status["indexed"] == true {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    Err("package was not indexed before the test deadline".into())
}

#[tokio::test]
async fn reports_pending_then_indexed_after_rebuild() -> TestResult {
    let (app, storage) = setup_test_app_with_storage().await;
    seed_package(&storage, "sw1nn", "pending-pkg", "1.0.0-1", "x86_64").await;

    let uri = status_uri("pending-pkg", "1.0.0-1", "sw1nn", "x86_64");

    let before = get_status(&app, &uri).await?;
    assert_eq!(before["will_index"], true);
    assert_eq!(before["indexed"], false);

    rebuild(&app, "sw1nn", "x86_64").await?;
    wait_until_indexed(&app, &uri).await?;

    Ok(())
}

#[tokio::test]
async fn older_version_is_never_indexed() -> TestResult {
    let (app, storage) = setup_test_app_with_storage().await;
    seed_package(&storage, "sw1nn", "multi-version", "1.0.0-1", "x86_64").await;
    seed_package(&storage, "sw1nn", "multi-version", "2.0.0-1", "x86_64").await;

    rebuild(&app, "sw1nn", "x86_64").await?;
    wait_until_indexed(
        &app,
        &status_uri("multi-version", "2.0.0-1", "sw1nn", "x86_64"),
    )
    .await?;

    let older = get_status(
        &app,
        &status_uri("multi-version", "1.0.0-1", "sw1nn", "x86_64"),
    )
    .await?;
    assert_eq!(older["will_index"], false);
    assert_eq!(older["indexed"], false);

    Ok(())
}

#[tokio::test]
async fn any_arch_package_is_indexed_in_default_arch_database() -> TestResult {
    let (app, storage) = setup_test_app_with_storage().await;
    seed_package(&storage, "sw1nn", "arch-neutral", "1.0.0-1", "any").await;

    rebuild(&app, "sw1nn", "x86_64").await?;

    let uri = status_uri("arch-neutral", "1.0.0-1", "sw1nn", "any");
    wait_until_indexed(&app, &uri).await?;

    Ok(())
}
