//! Exit-code regression tests for `sw1nn-pkg-ctl upload`.

mod common;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Output;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Debug)]
enum FailAt {
    None,
    Initiate,
    Chunk,
    Complete,
}

async fn initiate(State(fail_at): State<FailAt>, _body: Bytes) -> Response {
    if matches!(fail_at, FailAt::Initiate) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "initiate rejected" })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "upload_id": "test-upload",
            "expires_at": "2099-01-01T00:00:00Z",
            "chunk_size": 1024,
            "total_chunks": 1,
        })),
    )
        .into_response()
}

async fn chunk(State(fail_at): State<FailAt>, _body: Bytes) -> Response {
    if matches!(fail_at, FailAt::Chunk) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "chunk rejected" })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(json!({
            "chunk_number": 1,
            "checksum": "00",
            "received_size": 1024,
        })),
    )
        .into_response()
}

async fn complete(State(fail_at): State<FailAt>, _body: Bytes) -> Response {
    if matches!(fail_at, FailAt::Complete) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid package" })),
        )
            .into_response();
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "name": "test-pkg",
            "version": "1.0.0-1",
            "arch": "x86_64",
            "repo": "sw1nn",
            "filename": "test-pkg-1.0.0-1-x86_64.pkg.tar.zst",
            "sha256": "00",
            "size": 20,
            "created_at": "2026-12-11T00:00:00Z",
        })),
    )
        .into_response()
}

async fn spawn_mock_server(fail_at: FailAt) -> std::io::Result<(String, JoinHandle<()>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let app = Router::new()
        .route("/api/packages/upload/initiate", post(initiate))
        .route(
            "/api/packages/upload/{upload_id}/chunks/{chunk_number}",
            post(chunk),
        )
        .route("/api/packages/upload/{upload_id}/complete", post(complete))
        .with_state(fail_at);

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    Ok((format!("http://{address}"), handle))
}

fn write_package(dir: &TempDir) -> std::io::Result<PathBuf> {
    let path = dir.path().join("test-pkg-1.0.0-1-x86_64.pkg.tar.zst");
    std::fs::write(
        &path,
        common::create_test_package("test-pkg", "1.0.0-1", "x86_64"),
    )?;
    Ok(path)
}

async fn run_upload(url: &str, home: &Path, package: &Path) -> std::io::Result<Output> {
    tokio::process::Command::new(env!("CARGO_BIN_EXE_sw1nn-pkg-ctl"))
        .arg("upload")
        .arg(package)
        .env("SW1NN_REPO_URL", url)
        .env("NO_COLOR", "1")
        .env("HOME", home.join("home"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .output()
        .await
}

fn describe(output: &Output) -> String {
    format!(
        "status={:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}

#[tokio::test]
async fn upload_failure_stages_exit_non_zero() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let package = write_package(&dir)?;

    for fail_at in [FailAt::Initiate, FailAt::Chunk, FailAt::Complete] {
        let (url, server) = spawn_mock_server(fail_at).await?;
        let output = run_upload(&url, dir.path(), &package).await?;
        server.abort();

        assert_eq!(
            output.status.code(),
            Some(1),
            "{fail_at:?} failure should exit 1\n{}",
            describe(&output)
        );
    }

    Ok(())
}

#[tokio::test]
async fn upload_success_exits_zero() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let package = write_package(&dir)?;
    let (url, server) = spawn_mock_server(FailAt::None).await?;

    let output = run_upload(&url, dir.path(), &package).await?;
    server.abort();

    assert!(
        output.status.success(),
        "successful upload should exit 0\n{}",
        describe(&output)
    );

    Ok(())
}
