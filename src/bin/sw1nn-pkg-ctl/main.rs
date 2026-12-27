mod authelia;
mod client;
mod token_store;

use crate::client::ApiClient;
use byte_unit::{Byte, UnitType};
use clap::{Arg, CommandFactory, Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::Shell;
use colored::Colorize;
use glob::Pattern;
use indicatif::{ProgressBar, ProgressStyle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, Instant};
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

// Re-use types and helpers from the lib
use sw1nn_pkg_repo::metadata::{calculate_sha256, extract_pkginfo};
use sw1nn_pkg_repo::models::{Package, PkgInfo};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BIN_NAME: &str = env!("CARGO_BIN_NAME");
const DEFAULT_CHUNK_SIZE: usize = 1024 * 1024; // 1 MiB
const DEFAULT_INDEX_WAIT_SECS: u64 = 300;
const INDEX_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Parser, Debug)]
#[command(name = BIN_NAME)]
#[command(about = "Upload and manage packages in sw1nn package repository", long_about = None)]
#[command(version = VERSION)]
struct Args {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Color output mode (also respects NO_COLOR and FORCE_COLOR env vars)
    #[arg(
        long,
        visible_alias = "colour",
        value_enum,
        default_value = "auto",
        global = true
    )]
    color: ColorMode,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ColorMode {
    /// Auto-detect based on terminal
    Auto,
    /// Always use colors
    Always,
    /// Never use colors
    Never,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Upload package(s) to the repository
    Upload {
        /// Path(s) to package file(s) (.pkg.tar.zst)
        #[arg(value_hint = ValueHint::FilePath)]
        package_files: Vec<String>,
        /// Wait until the server has indexed the upload and it is installable
        #[arg(long)]
        wait_for_indexed: bool,
        /// Maximum seconds to wait for indexing (requires --wait-for-indexed)
        #[arg(
            long,
            requires = "wait_for_indexed",
            default_value_t = DEFAULT_INDEX_WAIT_SECS
        )]
        wait_timeout: u64,
    },
    /// Delete package version(s) from the repository
    Delete {
        /// Package name
        #[arg(short, long, value_hint = ValueHint::Other)]
        name: String,
        /// Version(s) to delete - can be exact (1.0.0-1) or semver ranges (^1.0.0)
        #[arg(short = 'v', long = "pkg-version", required = true, value_hint = ValueHint::Other)]
        pkg_version: Vec<String>,
        /// Repository name (optional)
        #[arg(short, long, value_hint = ValueHint::Other)]
        repo: Option<String>,
        /// Architecture (optional)
        #[arg(short, long, value_hint = ValueHint::Other)]
        arch: Option<String>,
    },
    /// Replace an erroneously uploaded package (interactive confirmation required)
    Replace {
        /// Path to the replacement package file (.pkg.tar.zst)
        #[arg(value_hint = ValueHint::FilePath)]
        package_file: String,
        /// Repository name (required if package exists in multiple repos)
        #[arg(short, long, value_hint = ValueHint::Other)]
        repo: Option<String>,
    },
    /// List packages in the repository
    List {
        /// Filter packages by name (substring match)
        #[arg(short = 'n', long, value_hint = ValueHint::Other)]
        name: Option<String>,
        /// Filter by repository name
        #[arg(short = 'R', long, value_hint = ValueHint::Other)]
        repo: Option<String>,
        /// Filter by architecture
        #[arg(short = 'a', long, value_hint = ValueHint::Other)]
        arch: Option<String>,
        /// Output as JSON instead of table
        #[arg(short = 'j', long)]
        json: bool,
        /// Size unit format
        #[arg(short = 'u', long, value_enum, default_value = "binary")]
        unit: SizeUnit,
        /// Sort by field
        #[arg(short = 's', long, value_enum, default_value = "name")]
        sort: SortField,
        /// Reverse sort order
        #[arg(short = 'r', long)]
        reverse: bool,
        /// Comma-separated list of columns to display, in order
        #[arg(
            short = 'c',
            long,
            value_enum,
            value_delimiter = ',',
            default_value = "sig,name,version,created"
        )]
        columns: Vec<Column>,
        /// Append the signature details column (deprecated: use --columns signature)
        #[arg(long)]
        full_signature: bool,
    },
    /// Log in via the Authelia device flow
    Login,
    /// Log out (remove stored credentials)
    Logout,
    /// Show authentication status
    Status,
    /// Generate shell completions
    Completions { shell: Shell },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SizeUnit {
    /// Binary units (KiB, MiB, GiB) - base 1024
    Binary,
    /// Decimal units (KB, MB, GB) - base 1000
    Decimal,
    /// Raw bytes
    Bytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Column {
    /// Signed/unsigned status glyph
    Sig,
    /// Package name
    Name,
    /// Package version
    Version,
    /// Architecture
    Arch,
    /// Repository name
    Repo,
    /// Package size
    Size,
    /// Creation timestamp
    Created,
    /// Signature key ID, signer and validity
    Signature,
}

impl Column {
    fn header(self) -> &'static str {
        match self {
            Column::Sig => "SIG",
            Column::Name => "NAME",
            Column::Version => "VERSION",
            Column::Arch => "ARCH",
            Column::Repo => "REPO",
            Column::Size => "SIZE",
            Column::Created => "CREATED",
            Column::Signature => "SIGNATURE",
        }
    }

    fn right_aligned(self) -> bool {
        matches!(self, Column::Size)
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SortField {
    /// Sort by package name
    Name,
    /// Sort by version
    Version,
    /// Sort by size
    Size,
    /// Sort by creation time
    Created,
    /// Sort by architecture
    Arch,
    /// Sort by repository
    Repo,
}

#[derive(Debug, Serialize)]
struct InitiateUploadRequest {
    filename: String,
    size: u64,
    sha256: Option<String>,
    repo: Option<String>,
    arch: Option<String>,
    chunk_size: Option<usize>,
    has_signature: bool,
}

#[derive(Debug, Deserialize)]
struct InitiateUploadResponse {
    upload_id: String,
    #[allow(dead_code)]
    expires_at: String,
    chunk_size: usize,
    total_chunks: u32,
}

#[derive(Debug, Deserialize)]
struct UploadChunkResponse {
    chunk_number: u32,
    checksum: String,
    #[allow(dead_code)]
    received_size: usize,
}

/// Local package metadata read before the upload starts.
struct PreparedUpload {
    path: PathBuf,
    filename: String,
    file_size: u64,
    sha256: String,
    signature_path: Option<PathBuf>,
    pkginfo: PkgInfo,
}

#[derive(Debug, Serialize)]
struct CompleteUploadRequest {
    chunks: Vec<ChunkInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ChunkInfo {
    chunk_number: u32,
    checksum: String,
}

#[derive(Debug, Deserialize)]
struct IndexStatusResponse {
    indexed: bool,
    will_index: bool,
}

#[derive(Debug, Serialize)]
struct DeleteVersionsRequest {
    versions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    arch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeleteVersionsResponse {
    deleted_count: usize,
    deleted_versions: Vec<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{BIN_NAME}=info").into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("{BIN_NAME} version {VERSION}");

    let args = Args::parse();

    // Configure color output
    configure_colors(args.color);

    let base_url =
        std::env::var("SW1NN_REPO_URL").unwrap_or_else(|_| "https://repo.sw1nn.net".to_string());

    let client = ApiClient::new().unwrap_or_else(|e| {
        tracing::error!(error = %e, "Failed to build HTTP client");
        process::exit(1);
    });

    // Handle subcommands or backwards-compatible positional args
    match args.command {
        Some(Commands::Upload {
            package_files,
            wait_for_indexed,
            wait_timeout,
        }) => {
            run_upload(
                &client,
                &base_url,
                package_files,
                wait_for_indexed,
                Duration::from_secs(wait_timeout),
            )
            .await;
        }
        Some(Commands::Replace { package_file, repo }) => {
            run_replace(&client, &base_url, &package_file, repo).await;
        }
        Some(Commands::Delete {
            name,
            pkg_version,
            repo,
            arch,
        }) => {
            run_delete(&client, &base_url, name, pkg_version, repo, arch).await;
        }
        Some(Commands::List {
            name,
            repo,
            arch,
            json,
            unit,
            sort,
            reverse,
            mut columns,
            full_signature,
        }) => {
            if full_signature && !columns.contains(&Column::Signature) {
                columns.push(Column::Signature);
            }
            run_list(
                &client, &base_url, name, repo, arch, json, unit, sort, reverse, &columns,
            )
            .await;
        }
        Some(Commands::Login) => {
            run_login().await;
        }
        Some(Commands::Logout) => {
            run_logout();
        }
        Some(Commands::Status) => {
            run_status();
        }
        Some(Commands::Completions { shell }) => {
            print!("{}", completion_script(shell));
        }
        None => {
            tracing::error!(
                "No command specified. Use 'upload', 'delete', 'replace', 'list', 'login', 'logout', or 'status' subcommand."
            );
            process::exit(1);
        }
    }
}

async fn run_upload(
    client: &ApiClient,
    base_url: &str,
    package_files: Vec<String>,
    wait_for_indexed: bool,
    wait_timeout: Duration,
) {
    if package_files.is_empty() {
        tracing::error!("No package files specified");
        process::exit(1);
    }

    let total_files = package_files.len();
    let mut successful_uploads = 0;
    let mut failed_uploads = 0;
    let mut indexed_uploads = 0;
    let mut index_failures = 0;
    let mut uploaded: Vec<(usize, Package)> = Vec::new();

    tracing::info!("Uploading {total_files} package(s) to {base_url}");

    for (index, pkg_file) in package_files.iter().enumerate() {
        let path = Path::new(pkg_file);

        if !path.exists() {
            tracing::error!(
                "[{}/{}] File '{}' does not exist",
                index + 1,
                total_files,
                pkg_file
            );
            failed_uploads += 1;
            continue;
        }

        if !pkg_file.ends_with(".pkg.tar.zst") {
            tracing::error!(
                "[{}/{}] File '{}' must be a .pkg.tar.zst package",
                index + 1,
                total_files,
                pkg_file
            );
            failed_uploads += 1;
            continue;
        }

        tracing::info!("[{}/{}] Uploading {}", index + 1, total_files, pkg_file);

        let prepared = match prepare_upload(path, index + 1, total_files).await {
            Ok(prepared) => prepared,
            Err(e) => {
                tracing::error!(
                    "[{}/{}] Failed to read package metadata: {}",
                    index + 1,
                    total_files,
                    e
                );
                failed_uploads += 1;
                continue;
            }
        };
        print_upload_metadata(&prepared, index + 1, total_files);

        // Always use chunked upload
        let result = upload_chunked(client, base_url, &prepared, index + 1, total_files).await;

        match result {
            Ok(package) => {
                print_upload_success(index + 1, total_files);
                successful_uploads += 1;

                if wait_for_indexed {
                    uploaded.push((index + 1, package));
                }
            }
            Err(e) => {
                tracing::error!("[{}/{}] Upload failed: {}", index + 1, total_files, e);
                failed_uploads += 1;
            }
        }
    }

    // Wait after every upload so uploads are not serialised behind index polling.
    for (index, package) in &uploaded {
        tracing::info!(
            "[{}/{}] Waiting up to {}s for {} to be indexed...",
            index,
            total_files,
            wait_timeout.as_secs(),
            package.filename
        );

        let spinner = ProgressBar::new_spinner();
        spinner.set_style(
            ProgressStyle::default_spinner()
                .template("{spinner:.green} [{elapsed_precise}] {msg}")
                .unwrap_or_else(|e| {
                    tracing::error!(error = %e, "Invalid spinner style");
                    process::exit(1);
                }),
        );
        spinner.set_message(format!(
            "[{index}/{total_files}] Waiting for {} to be indexed...",
            package.filename
        ));
        spinner.enable_steady_tick(Duration::from_millis(100));

        let result = wait_until_indexed(client, base_url, package, wait_timeout).await;
        spinner.finish_and_clear();

        match result {
            Ok(()) => {
                print_indexed_success(package, *index, total_files);
                indexed_uploads += 1;
            }
            Err(e) => {
                tracing::error!("[{}/{}] Index wait failed: {}", index, total_files, e);
                index_failures += 1;
            }
        }
    }

    println!("\n{}", "=".repeat(50));
    println!("{}", "Upload Summary".bold());
    println!("{}", "=".repeat(50));
    println!("  Total files:       {total_files}");
    println!(
        "  Successful:        {}",
        successful_uploads.to_string().green()
    );
    if wait_for_indexed {
        println!(
            "  Indexed:           {}",
            indexed_uploads.to_string().green()
        );
        if index_failures > 0 {
            println!("  Index failures:    {}", index_failures.to_string().red());
        }
    }
    println!("  Failed:            {}", failed_uploads.to_string().red());
    println!("{}", "=".repeat(50));
    println!();

    if failed_uploads > 0 || index_failures > 0 {
        process::exit(1);
    }
}

fn contains_wildcard(s: &str) -> bool {
    s.contains('*') || s.contains('?')
}

async fn run_delete(
    client: &ApiClient,
    base_url: &str,
    name: String,
    versions: Vec<String>,
    repo: Option<String>,
    arch: Option<String>,
) {
    if contains_wildcard(&name) {
        run_delete_wildcard(client, base_url, &name, versions, repo, arch).await;
    } else {
        run_delete_exact(client, base_url, &name, versions, repo, arch).await;
    }
}

async fn run_delete_exact(
    client: &ApiClient,
    base_url: &str,
    name: &str,
    versions: Vec<String>,
    repo: Option<String>,
    arch: Option<String>,
) {
    tracing::info!(
        package = %name,
        versions = ?versions,
        "Deleting package version(s) from {base_url}"
    );

    let result = delete_versions(client, base_url, name, versions, repo, arch).await;

    match result {
        Ok(response) => {
            print_delete_success(name, &response);
        }
        Err(e) => {
            tracing::error!(error = %e, "Delete failed");
            process::exit(1);
        }
    }
}

async fn run_delete_wildcard(
    client: &ApiClient,
    base_url: &str,
    name_pattern: &str,
    versions: Vec<String>,
    repo: Option<String>,
    arch: Option<String>,
) {
    let pattern = Pattern::new(name_pattern).unwrap_or_else(|e| {
        tracing::error!(pattern = name_pattern, error = %e, "Invalid wildcard pattern");
        process::exit(1);
    });

    let packages = list_packages(client, base_url).await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "Failed to list packages");
        process::exit(1);
    });

    let matched_names: BTreeSet<&str> = packages
        .iter()
        .filter(|p| pattern.matches(&p.name))
        .map(|p| p.name.as_str())
        .collect();

    if matched_names.is_empty() {
        tracing::error!(
            pattern = name_pattern,
            "No packages matched wildcard pattern"
        );
        process::exit(1);
    }

    println!();
    println!(
        "Wildcard '{}' matched {} package(s):",
        format!("--name {name_pattern}").yellow().bold(),
        matched_names.len().to_string().yellow()
    );
    for name in &matched_names {
        println!("  - {}", name.green());
    }
    println!();

    let confirmation = read_confirmation("Type 'yes' to confirm deletion: ");
    if confirmation != "yes" {
        println!("{}", "Aborted.".red().bold());
        process::exit(1);
    }

    let mut total_deleted = 0usize;
    let mut total_failed = 0usize;

    for name in &matched_names {
        tracing::info!(
            package = %name,
            versions = ?versions,
            "Deleting package version(s)"
        );

        let result = delete_versions(
            client,
            base_url,
            name,
            versions.clone(),
            repo.clone(),
            arch.clone(),
        )
        .await;

        match result {
            Ok(response) => {
                print_delete_success(name, &response);
                total_deleted += response.deleted_count;
            }
            Err(e) => {
                tracing::error!(package = %name, error = %e, "Delete failed");
                total_failed += 1;
            }
        }
    }

    println!("{}", "=".repeat(50));
    println!("{}", "Delete Summary".bold());
    println!("{}", "=".repeat(50));
    println!(
        "  Packages matched:  {}",
        matched_names.len().to_string().yellow()
    );
    println!("  Versions deleted:  {}", total_deleted.to_string().green());
    if total_failed > 0 {
        println!("  Packages failed:   {}", total_failed.to_string().red());
    }
    println!("{}", "=".repeat(50));
    println!();

    if total_failed > 0 {
        process::exit(1);
    }
}

async fn run_replace(
    client: &ApiClient,
    base_url: &str,
    package_file: &str,
    repo_filter: Option<String>,
) {
    let path = Path::new(package_file);

    // Validate file exists
    if !path.exists() {
        tracing::error!(path = package_file, "File does not exist");
        process::exit(1);
    }

    // Validate extension
    if !package_file.ends_with(".pkg.tar.zst") {
        tracing::error!(path = package_file, "File must be a .pkg.tar.zst package");
        process::exit(1);
    }

    let filename = path.file_name().unwrap().to_string_lossy().into_owned();

    let prepared = prepare_upload(path, 1, 1).await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "Failed to read replacement package metadata");
        process::exit(1);
    });
    let new_sha256 = prepared.sha256.clone();
    let new_size = prepared.file_size;

    // Query existing packages
    let packages = list_packages(client, base_url).await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "Failed to query packages");
        process::exit(1);
    });

    // Find matching packages by filename
    let mut matches: Vec<&Package> = packages.iter().filter(|p| p.filename == filename).collect();

    // Apply repo filter if provided
    if let Some(ref repo) = repo_filter {
        matches.retain(|p| &p.repo == repo);
    }

    if matches.is_empty() {
        tracing::error!(
            filename,
            "No existing package found with this filename on the server"
        );
        process::exit(1);
    }

    if matches.len() > 1 {
        tracing::error!(
            filename,
            repos = ?matches.iter().map(|p| &p.repo).collect::<Vec<_>>(),
            "Package exists in multiple repos — use --repo to specify which one"
        );
        process::exit(1);
    }

    let existing = matches[0];

    // Check if files are identical
    if existing.sha256 == new_sha256 {
        println!(
            "\n{}",
            "⚠ Replacement file is identical to the existing package (same SHA256). Aborting."
                .yellow()
                .bold()
        );
        process::exit(1);
    }

    // Display comparison
    let existing_size_str = format_size(existing.size, SizeUnit::Binary);
    let new_size_str = format_size(new_size, SizeUnit::Binary);

    println!();
    println!("{}", "⚠ Package Replacement".yellow().bold());
    println!("{}", "=".repeat(50));
    println!("  {:>11}  {}", "Package:".cyan().bold(), existing.name);
    println!("  {:>11}  {}", "Version:".cyan().bold(), existing.version);
    println!("  {:>11}  {}", "Arch:".cyan().bold(), existing.arch);
    println!("  {:>11}  {}", "Repo:".cyan().bold(), existing.repo);
    println!("  {:>11}  {}", "Filename:".cyan().bold(), existing.filename);
    println!();
    println!("  {}", "Existing package:".bold());
    println!(
        "    {:>9}  {}",
        "SHA256:".cyan(),
        existing.sha256.bright_black()
    );
    println!(
        "    {:>9}  {}",
        "Size:".cyan(),
        existing_size_str.bright_black()
    );
    println!(
        "    {:>9}  {}",
        "Uploaded:".cyan(),
        existing
            .created_at
            .format("%Y-%m-%d %H:%M:%S UTC")
            .to_string()
            .bright_black()
    );
    println!();
    println!("  {}", "Replacement file:".bold());
    println!("    {:>9}  {}", "Name:".cyan(), prepared.pkginfo.pkgname);
    println!("    {:>9}  {}", "Version:".cyan(), prepared.pkginfo.pkgver);
    println!("    {:>9}  {}", "Arch:".cyan(), prepared.pkginfo.arch);
    println!("    {:>9}  {}", "Filename:".cyan(), prepared.filename);
    println!("    {:>9}  {}", "SHA256:".cyan(), new_sha256.bright_black());
    println!("    {:>9}  {}", "Size:".cyan(), new_size_str.bright_black());
    println!("{}", "=".repeat(50));
    println!();

    // Interactive confirmation
    let confirmation = read_confirmation(&format!(
        "Type the package name ({}) to confirm replacement: ",
        existing.name.red().bold()
    ));

    if confirmation != existing.name {
        println!("{}", "Aborted — package name did not match.".red().bold());
        process::exit(1);
    }

    // Delete existing version
    tracing::info!(
        name = %existing.name,
        version = %existing.version,
        "Deleting existing package version"
    );
    let delete_result = delete_versions(
        client,
        base_url,
        &existing.name,
        vec![existing.version.clone()],
        Some(existing.repo.clone()),
        Some(existing.arch.clone()),
    )
    .await;

    if let Err(e) = delete_result {
        tracing::error!(error = %e, "Failed to delete existing package");
        process::exit(1);
    }

    // Upload replacement
    tracing::info!("Uploading replacement package...");
    let upload_result = upload_chunked(client, base_url, &prepared, 1, 1).await;

    match upload_result {
        Ok(_package) => {
            println!("\n{}", "✓ Package replaced successfully".green().bold());
            println!();
        }
        Err(e) => {
            tracing::error!(
                error = %e,
                "Failed to upload replacement — the original package has been deleted!"
            );
            process::exit(1);
        }
    }
}

fn read_confirmation(prompt: &str) -> String {
    use std::io::Write;
    print!("{prompt}");
    std::io::stdout().flush().expect("failed to flush stdout");
    let mut input = String::new();
    std::io::stdin()
        .read_line(&mut input)
        .expect("failed to read from stdin");
    input.trim().to_string()
}

fn configure_colors(mode: ColorMode) {
    // Check environment variables first (they take precedence)
    if std::env::var("NO_COLOR").is_ok() {
        colored::control::set_override(false);
        return;
    }
    if std::env::var("FORCE_COLOR").is_ok() {
        colored::control::set_override(true);
        return;
    }

    // Apply CLI option
    match mode {
        ColorMode::Auto => {
            // Let colored crate auto-detect (default behavior)
        }
        ColorMode::Always => {
            colored::control::set_override(true);
        }
        ColorMode::Never => {
            colored::control::set_override(false);
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_list(
    client: &ApiClient,
    base_url: &str,
    name_filter: Option<String>,
    repo_filter: Option<String>,
    arch_filter: Option<String>,
    json_output: bool,
    size_unit: SizeUnit,
    sort_field: SortField,
    reverse: bool,
    columns: &[Column],
) {
    let result = list_packages(client, base_url).await;

    match result {
        Ok(mut packages) => {
            // Apply filters
            if let Some(ref name) = name_filter {
                let name_lower = name.to_lowercase();
                packages.retain(|p| p.name.to_lowercase().contains(&name_lower));
            }
            if let Some(ref repo) = repo_filter {
                packages.retain(|p| p.repo == *repo);
            }
            if let Some(ref arch) = arch_filter {
                packages.retain(|p| p.arch == *arch);
            }

            // Sort packages
            packages.sort_by(|a, b| {
                let cmp = match sort_field {
                    SortField::Name => a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)),
                    SortField::Version => {
                        a.version.cmp(&b.version).then_with(|| a.name.cmp(&b.name))
                    }
                    SortField::Size => a.size.cmp(&b.size).then_with(|| a.name.cmp(&b.name)),
                    SortField::Created => a
                        .created_at
                        .cmp(&b.created_at)
                        .then_with(|| a.name.cmp(&b.name)),
                    SortField::Arch => a.arch.cmp(&b.arch).then_with(|| a.name.cmp(&b.name)),
                    SortField::Repo => a.repo.cmp(&b.repo).then_with(|| a.name.cmp(&b.name)),
                };
                if reverse { cmp.reverse() } else { cmp }
            });

            if json_output {
                print_packages_json(&packages);
            } else {
                print_packages_table(&packages, size_unit, columns);
            }
        }
        Err(e) => {
            tracing::error!(error = %e, "Failed to list packages");
            process::exit(1);
        }
    }
}

async fn list_packages(
    client: &ApiClient,
    base_url: &str,
) -> Result<Vec<Package>, Box<dyn std::error::Error>> {
    let url = format!("{base_url}/api/packages");
    let response = client.send(client.get(&url)).await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Failed to list packages - HTTP {status}: {body}").into());
    }

    let packages = response.json::<Vec<Package>>().await?;
    Ok(packages)
}

fn print_packages_json(packages: &[Package]) {
    match serde_json::to_string_pretty(packages) {
        Ok(json) => println!("{json}"),
        Err(e) => {
            tracing::error!(error = %e, "Failed to serialize packages to JSON");
            process::exit(1);
        }
    }
}

/// A rendered table cell: possibly ANSI-coloured text plus its visible
/// width, which the colour codes don't count towards.
struct Cell {
    text: String,
    width: usize,
}

fn pad(cell: &Cell, width: usize, right_aligned: bool) -> String {
    let padding = " ".repeat(width.saturating_sub(cell.width));
    if right_aligned {
        format!("{padding}{}", cell.text)
    } else {
        format!("{}{padding}", cell.text)
    }
}

fn render_cell(pkg: &Package, column: Column, size_unit: SizeUnit) -> Cell {
    match column {
        Column::Sig => Cell {
            text: signature_icon(pkg),
            width: 1,
        },
        Column::Name => Cell {
            text: pkg.name.green().to_string(),
            width: pkg.name.len(),
        },
        Column::Version => Cell {
            text: format_version(&pkg.version),
            width: pkg.version.len(),
        },
        Column::Arch => Cell {
            text: pkg.arch.clone(),
            width: pkg.arch.len(),
        },
        Column::Repo => Cell {
            text: pkg.repo.clone(),
            width: pkg.repo.len(),
        },
        Column::Size => {
            let size = format_size(pkg.size, size_unit);
            Cell {
                width: size.len(),
                text: size.bright_black().to_string(),
            }
        }
        Column::Created => {
            let created = pkg.created_at.format("%Y-%m-%d %H:%M").to_string();
            Cell {
                width: created.len(),
                text: created.bright_black().to_string(),
            }
        }
        Column::Signature => signature_detail(pkg),
    }
}

fn print_packages_table(packages: &[Package], size_unit: SizeUnit, columns: &[Column]) {
    if packages.is_empty() {
        println!("{}", "No packages found.".yellow());
        return;
    }

    let rows: Vec<Vec<Cell>> = packages
        .iter()
        .map(|pkg| {
            columns
                .iter()
                .map(|&col| render_cell(pkg, col, size_unit))
                .collect()
        })
        .collect();

    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(i, col)| {
            rows.iter()
                .map(|row| row[i].width)
                .max()
                .unwrap_or(0)
                .max(col.header().len())
        })
        .collect();

    let header_line = columns
        .iter()
        .zip(&widths)
        .map(|(col, &width)| {
            let cell = Cell {
                text: col.header().cyan().bold().to_string(),
                width: col.header().len(),
            };
            pad(&cell, width, col.right_aligned())
        })
        .collect::<Vec<_>>()
        .join("  ");
    println!("{}", header_line.trim_end());

    let total_width = widths.iter().sum::<usize>() + 2 * widths.len().saturating_sub(1);
    println!("{}", "-".repeat(total_width).bright_black());

    for row in &rows {
        let line = row
            .iter()
            .zip(columns.iter().zip(&widths))
            .map(|(cell, (col, &width))| pad(cell, width, col.right_aligned()))
            .collect::<Vec<_>>()
            .join("  ");
        println!("{}", line.trim_end());
    }

    println!();
    println!(
        "{} {} package(s)",
        "Total:".cyan().bold(),
        packages.len().to_string().yellow()
    );
}

/// A signed/unsigned glyph for the SIG column.
/// ✓ = signed & verified good, ✗ = unsigned, ? = signed but not verified
/// (or verification failed).
fn signature_icon(pkg: &Package) -> String {
    match &pkg.signature {
        None => "✗".red().to_string(),
        Some(sig) => match sig.valid {
            Some(true) => "✓".green().to_string(),
            Some(false) => "✗".red().bold().to_string(),
            None => "?".yellow().to_string(),
        },
    }
}

/// Human-readable signature details for the SIGNATURE column.
fn signature_detail(pkg: &Package) -> Cell {
    match &pkg.signature {
        None => Cell {
            text: "—".bright_black().to_string(),
            width: 1,
        },
        Some(sig) => {
            let signer_plain = sig
                .signer
                .as_deref()
                .map(|s| format!("({s})"))
                .unwrap_or_default();
            let verdict_plain = match sig.valid {
                Some(true) => " (good)",
                Some(false) => " (BAD)",
                None => "",
            };
            let verdict = match sig.valid {
                Some(true) => verdict_plain.green().to_string(),
                Some(false) => verdict_plain.red().bold().to_string(),
                None => String::new(),
            };
            Cell {
                width: sig.key_id.len() + signer_plain.len() + verdict_plain.len(),
                text: format!("{}{}{verdict}", sig.key_id.yellow(), signer_plain.green()),
            }
        }
    }
}

fn format_size(bytes: u64, unit: SizeUnit) -> String {
    let byte = Byte::from_u64(bytes);
    match unit {
        SizeUnit::Binary => format!("{:.1}", byte.get_appropriate_unit(UnitType::Binary)),
        SizeUnit::Decimal => format!("{:.1}", byte.get_appropriate_unit(UnitType::Decimal)),
        SizeUnit::Bytes => format!("{bytes} B"),
    }
}

/// Format version string with pkgver in yellow and pkgrel in grey
fn format_version(version: &str) -> String {
    // Arch package versions are formatted as pkgver-pkgrel
    // e.g., "2.1.0-1" where "2.1.0" is pkgver and "1" is pkgrel
    if let Some(last_dash_pos) = version.rfind('-') {
        let pkgver = &version[..last_dash_pos];
        let pkgrel = &version[last_dash_pos..]; // includes the '-'
        format!("{}{}", pkgver.yellow(), pkgrel.bright_black())
    } else {
        // No pkgrel separator found, just color the whole thing yellow
        version.yellow().to_string()
    }
}

/// Poll the server until the uploaded package is present in the repository
/// database, or until `timeout` expires.
async fn wait_until_indexed(
    client: &ApiClient,
    base_url: &str,
    package: &Package,
    timeout: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = Instant::now() + timeout;

    loop {
        match fetch_index_status(client, base_url, package).await {
            Ok(status) if status.indexed => return Ok(()),
            Ok(status) if !status.will_index => {
                return Err(format!(
                    "{} {} is not the latest version for its architecture, so it will not be indexed",
                    package.name, package.version
                )
                .into());
            }
            Ok(_) => {}
            Err(IndexCheckError::Fatal(message)) => return Err(message.into()),
            Err(IndexCheckError::Retry(e)) => {
                tracing::debug!(error = %e, "Index status check failed; retrying")
            }
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "timed out after {}s waiting for {} to be indexed",
                timeout.as_secs(),
                package.filename
            )
            .into());
        }
        tokio::time::sleep(INDEX_POLL_INTERVAL.min(remaining)).await;
    }
}

/// Why an index-status request did not produce an answer.
enum IndexCheckError {
    /// Worth retrying, for example a network error or a 5xx response.
    Retry(Box<dyn std::error::Error>),
    /// The request will not succeed on a later attempt.
    Fatal(String),
}

async fn fetch_index_status(
    client: &ApiClient,
    base_url: &str,
    package: &Package,
) -> Result<IndexStatusResponse, IndexCheckError> {
    let mut url = reqwest::Url::parse(&format!(
        "{base_url}/api/packages/{}/index-status",
        package.name
    ))
    .map_err(|e| IndexCheckError::Fatal(format!("Invalid repository URL: {e}")))?;
    url.query_pairs_mut()
        .append_pair("version", &package.version)
        .append_pair("repo", &package.repo)
        .append_pair("arch", &package.arch);

    let response = client
        .send(client.get(url))
        .await
        .map_err(|e| IndexCheckError::Retry(Box::new(e)))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let message = format!("Failed to check index status - HTTP {status}: {body}");
        return Err(if status.is_client_error() {
            IndexCheckError::Fatal(message)
        } else {
            IndexCheckError::Retry(Box::new(std::io::Error::other(message)))
        });
    }

    response
        .json::<IndexStatusResponse>()
        .await
        .map_err(|e| IndexCheckError::Retry(Box::new(e)))
}

/// Read local package metadata and checksum before starting the upload.
async fn prepare_upload(
    path: &Path,
    index: usize,
    total: usize,
) -> Result<PreparedUpload, Box<dyn std::error::Error>> {
    let file_size = tokio::fs::metadata(path).await?.len();
    let filename = path
        .file_name()
        .ok_or("Package path has no filename")?
        .to_string_lossy()
        .into_owned();

    let sig_path = PathBuf::from(format!("{}.sig", path.display()));
    let signature_path = sig_path.exists().then_some(sig_path);

    tracing::info!("[{}/{}] Calculating SHA256...", index, total);
    let file_data = tokio::fs::read(path).await?;
    let sha256 = calculate_sha256(&file_data);
    let pkginfo = extract_pkginfo(&file_data)?;

    Ok(PreparedUpload {
        path: path.to_path_buf(),
        filename,
        file_size,
        sha256,
        signature_path,
        pkginfo,
    })
}

/// Print the local package metadata before any bytes are uploaded.
fn print_upload_metadata(info: &PreparedUpload, index: usize, total: usize) {
    println!(
        "\n{}",
        format!("[{}/{}] Uploading package", index, total)
            .cyan()
            .bold()
    );
    println!();
    println!("  {:>9}  {}", "Name:".cyan().bold(), info.pkginfo.pkgname);
    println!("  {:>9}  {}", "Version:".cyan().bold(), info.pkginfo.pkgver);
    println!("  {:>9}  {}", "Arch:".cyan().bold(), info.pkginfo.arch);
    println!("  {:>9}  {}", "Filename:".cyan().bold(), info.filename);
    println!(
        "  {:>9}  {}",
        "Size:".cyan().bold(),
        format_size(info.file_size, SizeUnit::Binary).yellow()
    );
    println!(
        "  {:>9}  {}",
        "SHA256:".cyan().bold(),
        info.sha256.bright_black()
    );
    println!();
}

/// Upload a package using the chunked API
async fn upload_chunked(
    client: &ApiClient,
    base_url: &str,
    package: &PreparedUpload,
    index: usize,
    total: usize,
) -> Result<Package, Box<dyn std::error::Error>> {
    let file_size = package.file_size;
    let filename = package.filename.clone();
    let has_signature = package.signature_path.is_some();

    // Initiate upload
    tracing::info!("[{}/{}] Initiating chunked upload...", index, total);
    // Cap chunk size to file size to avoid server validation errors
    let chunk_size = std::cmp::min(DEFAULT_CHUNK_SIZE, file_size as usize);
    let init_req = InitiateUploadRequest {
        filename,
        size: file_size,
        sha256: Some(package.sha256.clone()),
        repo: None,
        arch: None,
        chunk_size: Some(chunk_size),
        has_signature,
    };

    let init_url = format!("{}/api/packages/upload/initiate", base_url);
    let response = client.send(client.post(&init_url).json(&init_req)).await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Failed to initiate upload - HTTP {}: {}", status, body).into());
    }

    let init_resp: InitiateUploadResponse = response.json().await?;
    let upload_id = init_resp.upload_id;
    let chunk_size = init_resp.chunk_size;
    let total_chunks = init_resp.total_chunks;

    tracing::info!(
        "[{}/{}] Upload ID: {}, {} chunks of {} bytes",
        index,
        total,
        upload_id,
        total_chunks,
        chunk_size
    );

    // Create progress bar
    let progress = ProgressBar::new(file_size);
    progress.set_style(
        ProgressStyle::default_bar()
            .template(
                "{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({eta})"
            )?
            .progress_chars("#>-"),
    );

    // Upload chunks
    let mut file = File::open(&package.path).await?;
    let mut chunk_infos = Vec::new();

    for chunk_num in 1..=total_chunks {
        let mut chunk_data = vec![0u8; chunk_size];
        let bytes_read = file.read(&mut chunk_data).await?;
        chunk_data.truncate(bytes_read);

        // Upload chunk with retry
        let chunk_info =
            upload_chunk_with_retry(client, base_url, &upload_id, chunk_num, &chunk_data, 3)
                .await?;

        chunk_infos.push(chunk_info);
        progress.inc(bytes_read as u64);
    }

    progress.finish_with_message("Upload complete");

    // Upload signature if present
    if let Some(sig_path) = &package.signature_path {
        tracing::info!("[{}/{}] Uploading signature...", index, total);
        let sig_data = tokio::fs::read(sig_path).await?;
        let sig_url = format!("{}/api/packages/upload/{}/signature", base_url, upload_id);

        let response = client
            .send(
                client
                    .post(&sig_url)
                    .header("Content-Type", "application/octet-stream")
                    .body(sig_data),
            )
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            tracing::warn!("Failed to upload signature - HTTP {}: {}", status, body);
        }
    }

    // Complete upload
    tracing::info!("[{}/{}] Completing upload...", index, total);
    let complete_req = CompleteUploadRequest {
        chunks: chunk_infos,
    };

    let complete_url = format!("{}/api/packages/upload/{}/complete", base_url, upload_id);
    let response = client
        .send(client.post(&complete_url).json(&complete_req))
        .await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Failed to complete upload - HTTP {}: {}", status, body).into());
    }

    let package = response.json::<Package>().await?;
    Ok(package)
}

/// Upload a chunk with retry logic
async fn upload_chunk_with_retry(
    client: &ApiClient,
    base_url: &str,
    upload_id: &str,
    chunk_number: u32,
    data: &[u8],
    max_retries: u32,
) -> Result<ChunkInfo, Box<dyn std::error::Error>> {
    let mut retries = 0;

    loop {
        let url = format!(
            "{}/api/packages/upload/{}/chunks/{}",
            base_url, upload_id, chunk_number
        );

        let response = client
            .send(
                client
                    .post(&url)
                    .header("Content-Type", "application/octet-stream")
                    .body(data.to_vec()),
            )
            .await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                let chunk_resp: UploadChunkResponse = resp.json().await?;
                return Ok(ChunkInfo {
                    chunk_number: chunk_resp.chunk_number,
                    checksum: chunk_resp.checksum,
                });
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();

                if retries < max_retries {
                    retries += 1;
                    let delay = std::time::Duration::from_millis(1000 * retries as u64);
                    tracing::warn!(
                        "Chunk {} upload failed (HTTP {}), retrying in {:?}... ({}/{})",
                        chunk_number,
                        status,
                        delay,
                        retries,
                        max_retries
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                } else {
                    return Err(format!(
                        "Chunk {} upload failed after {} retries: HTTP {}: {}",
                        chunk_number, max_retries, status, body
                    )
                    .into());
                }
            }
            Err(e) => {
                if retries < max_retries {
                    retries += 1;
                    let delay = std::time::Duration::from_millis(1000 * retries as u64);
                    tracing::warn!(
                        "Chunk {} upload error: {}, retrying in {:?}... ({}/{})",
                        chunk_number,
                        e,
                        delay,
                        retries,
                        max_retries
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                } else {
                    return Err(format!(
                        "Chunk {} upload failed after {} retries: {}",
                        chunk_number, max_retries, e
                    )
                    .into());
                }
            }
        }
    }
}

/// Delete package versions from the repository
async fn delete_versions(
    client: &ApiClient,
    base_url: &str,
    name: &str,
    versions: Vec<String>,
    repo: Option<String>,
    arch: Option<String>,
) -> Result<DeleteVersionsResponse, Box<dyn std::error::Error>> {
    let url = format!("{base_url}/api/packages/{name}/versions/delete");

    let request = DeleteVersionsRequest {
        versions,
        repo,
        arch,
    };

    let response = client.send(client.post(&url).json(&request)).await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Failed to delete versions - HTTP {status}: {body}").into());
    }

    let delete_response = response.json::<DeleteVersionsResponse>().await?;
    Ok(delete_response)
}

/// Print success message for deleted versions
fn print_delete_success(name: &str, response: &DeleteVersionsResponse) {
    println!(
        "\n{}",
        format!(
            "✓ Successfully deleted {} version(s)",
            response.deleted_count
        )
        .green()
        .bold()
    );
    println!();
    println!("  {:>9}  {}", "Package:".cyan().bold(), name);
    println!(
        "  {:>9}  {}",
        "Deleted:".cyan().bold(),
        response.deleted_count.to_string().yellow()
    );

    if !response.deleted_versions.is_empty() {
        println!("  {:>9}", "Versions:".cyan().bold());
        for version in &response.deleted_versions {
            println!("    - {}", version);
        }
    }
    println!();
}

// -- Login/Logout/Status commands --

/// Run the OIDC device authorization grant and store the resulting tokens.
async fn run_login() {
    let http = reqwest::Client::new();
    let provider = authelia::Provider::default();

    let device = authelia::start_device_authorization(&http, &provider)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "Failed to start login");
            process::exit(1);
        });

    // `verification_uri_complete` embeds the user code, so approving is one
    // click. The bare URI plus the code is the fallback the RFC guarantees.
    let url = device
        .verification_uri_complete
        .as_deref()
        .unwrap_or(&device.verification_uri);

    println!();
    println!("{}", "Authelia Device Authorization".cyan().bold());
    println!("{}", "=".repeat(40));
    println!("  Open:  {}", url.yellow().bold());
    println!("  Code:  {}", device.user_code.green().bold());
    println!("{}", "=".repeat(40));
    println!();

    open_in_browser(url);

    println!("Waiting for authorization...");

    let tokens = authelia::poll_for_tokens(&http, &provider, &device)
        .await
        .unwrap_or_else(|e| {
            println!();
            tracing::error!(error = %e, "Login failed");
            process::exit(1);
        });

    let username = tokens.username.clone().unwrap_or_else(|| "?".to_owned());
    let expires = format_expiry(tokens.expires_at);

    token_store::save(&tokens).unwrap_or_else(|e| {
        tracing::error!(error = %e, "Failed to store credentials");
        process::exit(1);
    });

    println!();
    println!("{}", format!("Logged in as {username}").green().bold());
    println!("  Access token expires: {expires}");
    println!();
}

/// Best-effort browser launch. The URL is printed either way, so a failure
/// here is not worth interrupting the login for.
fn open_in_browser(url: &str) {
    let opened = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok();

    if !opened {
        tracing::debug!("Could not launch a browser; open the URL above manually");
    }
}

fn run_logout() {
    if token_store::clear() {
        println!("{}", "Logged out successfully.".green().bold());
    } else {
        println!("{}", "No stored credentials — already logged out.".yellow());
    }
}

fn run_status() {
    let Some(tokens) = token_store::load() else {
        println!("{}", "Not authenticated".yellow().bold());
        println!("  Run '{}' to log in", "sw1nn-pkg-ctl login".cyan());
        return;
    };

    let username = tokens.username.as_deref().unwrap_or("?");
    println!("{}", format!("Authenticated as {username}").green().bold());
    println!(
        "  Access token expires: {}",
        format_expiry(tokens.expires_at)
    );

    if tokens.is_stale(0) {
        let renewable = tokens.refresh_token.is_some();
        println!(
            "  {}",
            if renewable {
                "Access token expired; it will be renewed on the next request.".yellow()
            } else {
                "Access token expired and cannot be renewed — log in again.".red()
            }
        );
    }
}

fn format_expiry(unix_ts: i64) -> String {
    chrono::DateTime::from_timestamp(unix_ts, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// Print success message once an uploaded package is indexed.
fn print_indexed_success(package: &Package, index: usize, total: usize) {
    println!(
        "{}",
        format!(
            "[{}/{}] ✓ {} is indexed and available for installation",
            index, total, package.name
        )
        .green()
        .bold()
    );
}

/// Print success message for uploaded package
fn print_upload_success(index: usize, total: usize) {
    println!(
        "\n{}",
        format!("[{}/{}] ✓ Package uploaded successfully", index, total)
            .green()
            .bold()
    );
    println!();
}

/// Render the completion script for `shell`.
fn completion_script(shell: Shell) -> String {
    let mut command = Args::command();
    let mut buf = Vec::new();
    clap_complete::generate(shell, &mut command, BIN_NAME, &mut buf);
    let script = String::from_utf8(buf).expect("clap_complete emits UTF-8");

    match shell {
        Shell::Bash => patch_bash(script, &command),
        _ => script,
    }
}

/// Repair two defects in the script that clap_complete 4.6 renders for bash.
///
/// The dispatch variable is built from `bin_name.replace('-', "__")` while the
/// matching `case` labels use `bin_name.replace('-', "__subcmd__")`. A binary
/// name that contains a hyphen therefore reaches no branch at all, and bash
/// falls back to bare filename completion for every word. The generator also
/// ignores `ValueHint` on positional arguments, which leaves the package file
/// arguments with no file completion once the branches are reachable again.
fn patch_bash(script: String, command: &clap::Command) -> String {
    let script = script.replace(&dispatch_prefix("__subcmd__"), &dispatch_prefix("__"));
    restore_positional_paths(&script, command)
}

/// The binary name as the bash script spells it, with `separator` for hyphens.
fn dispatch_prefix(separator: &str) -> String {
    BIN_NAME.replace('-', separator)
}

/// Complete paths in the branches of subcommands that take a path positional.
fn restore_positional_paths(script: &str, command: &clap::Command) -> String {
    let branches: BTreeMap<String, &str> = command
        .get_subcommands()
        .filter_map(|sub| {
            let hint = sub
                .get_positionals()
                .map(Arg::get_value_hint)
                .find(is_path)?;
            let label = format!(
                "{prefix}__subcmd__{name})",
                prefix = dispatch_prefix("__"),
                name = sub.get_name().replace('-', "__subcmd__")
            );
            let flag = if hint == ValueHint::DirPath {
                "-d"
            } else {
                "-f"
            };
            Some((label, flag))
        })
        .collect();

    let mut out = String::with_capacity(script.len());
    let mut branch = Vec::new();
    let mut flag = None;
    // The `case "${prev}"` inside a branch ends its own arms with `;;`, so the
    // end of the branch is the `;;` one level in from its label.
    let mut end = String::new();

    for line in script.lines() {
        if flag.is_none()
            && let Some(compgen) = branches.get(line.trim()).copied()
        {
            end = format!("{indent}    ;;", indent = indent_of(line));
            flag = Some(compgen);
        }

        match flag {
            None => {
                out.push_str(line);
                out.push('\n');
            }
            Some(compgen) => {
                branch.push(line);
                if line == end {
                    out.push_str(&patch_branch(&branch, compgen));
                    branch.clear();
                    flag = None;
                }
            }
        }
    }

    out
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

fn is_path(hint: &ValueHint) -> bool {
    matches!(
        hint,
        ValueHint::AnyPath | ValueHint::FilePath | ValueHint::DirPath | ValueHint::ExecutablePath
    )
}

/// Offer paths where the branch would otherwise fall back to the option list.
///
/// The word-position guard goes with it: a path can follow any number of
/// options, so `COMP_CWORD` says nothing useful about where it appears.
fn patch_branch(branch: &[&str], compgen: &str) -> String {
    const OPTIONS: &str = r#"COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )"#;

    let fallback = branch.iter().rposition(|line| line.trim() == OPTIONS);
    let mut out = String::new();

    for (position, line) in branch.iter().enumerate() {
        let indent = indent_of(line);

        if line.contains("|| ${COMP_CWORD} -eq") {
            out.push_str(&format!("{indent}if [[ ${{cur}} == -* ]] ; then\n"));
        } else if Some(position) == fallback {
            out.push_str(&format!(
                "{indent}COMPREPLY=( $(compgen {compgen} -- \"${{cur}}\") )\n"
            ));
            out.push_str(&format!(
                "{indent}if [[ \"${{BASH_VERSINFO[0]}}\" -ge 4 ]]; then\n"
            ));
            out.push_str(&format!("{indent}    compopt -o filenames\n"));
            out.push_str(&format!("{indent}fi\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;
    use std::path::Path;
    use std::process::Command;

    type TestResult = std::result::Result<(), Box<dyn Error>>;

    /// Call the completion function the way bash calls it, for a part-typed
    /// command line whose last word is the one being completed.
    const DRIVER: &str = r#"
        source "$1"
        compopt() { return 0; }
        shift
        words=("$@")
        COMP_WORDS=("${words[@]}")
        COMP_CWORD=$(( ${#words[@]} - 1 ))
        COMP_LINE="${words[*]}"
        COMP_POINT=${#COMP_LINE}
        COMPREPLY=()
        "$COMPLETION_FN" "${words[0]}" "${words[COMP_CWORD]}" "${words[COMP_CWORD - 1]}"
        printf '%s\n' ${COMPREPLY[@]+"${COMPREPLY[@]}"}
    "#;

    /// What the generated bash script offers for `words`, typed in `cwd`.
    fn candidates(cwd: &Path, words: &[&str]) -> std::result::Result<Vec<String>, Box<dyn Error>> {
        let script_dir = tempfile::tempdir()?;
        let script = script_dir.path().join("completions.bash");
        std::fs::write(&script, completion_script(Shell::Bash))?;

        let output = Command::new("bash")
            .args(["-c", DRIVER, "driver"])
            .arg(&script)
            .args(words)
            .env("COMPLETION_FN", format!("_{}", dispatch_prefix("__")))
            .current_dir(cwd)
            .output()?;

        assert!(
            output.status.success(),
            "driver failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        Ok(String::from_utf8(output.stdout)?
            .lines()
            .filter(|candidate| !candidate.is_empty())
            .map(str::to_owned)
            .collect())
    }

    #[test]
    fn every_bash_dispatch_state_has_a_case_label() {
        let script = completion_script(Shell::Bash);

        let states: BTreeSet<&str> = script
            .lines()
            .filter_map(|line| line.trim().strip_prefix("cmd=\""))
            .filter_map(|state| state.strip_suffix('"'))
            .filter(|state| !state.is_empty())
            .collect();
        assert!(!states.is_empty(), "script sets no dispatch states");

        let labels: BTreeSet<&str> = script
            .lines()
            .filter_map(|line| line.trim().strip_suffix(')'))
            .collect();

        for state in states {
            assert!(labels.contains(state), "no case label for state `{state}`");
        }
    }

    #[test]
    fn completes_subcommands() -> TestResult {
        let cwd = tempfile::tempdir()?;

        let offered = candidates(cwd.path(), &[BIN_NAME, ""])?;

        assert!(
            offered.contains(&"upload".to_owned()),
            "offered {offered:?}"
        );
        Ok(())
    }

    #[test]
    fn completes_package_files_for_upload() -> TestResult {
        let cwd = tempfile::tempdir()?;
        std::fs::write(cwd.path().join("hello-1.0.0-1-x86_64.pkg.tar.zst"), "")?;

        let offered = candidates(cwd.path(), &[BIN_NAME, "upload", ""])?;

        assert_eq!(offered, ["hello-1.0.0-1-x86_64.pkg.tar.zst"]);
        Ok(())
    }

    #[test]
    fn completes_package_files_for_replace() -> TestResult {
        let cwd = tempfile::tempdir()?;
        std::fs::write(cwd.path().join("hello-1.0.0-1-x86_64.pkg.tar.zst"), "")?;

        let offered = candidates(cwd.path(), &[BIN_NAME, "replace", ""])?;

        assert_eq!(offered, ["hello-1.0.0-1-x86_64.pkg.tar.zst"]);
        Ok(())
    }

    #[test]
    fn completes_options_after_a_leading_dash() -> TestResult {
        let cwd = tempfile::tempdir()?;
        std::fs::write(cwd.path().join("hello-1.0.0-1-x86_64.pkg.tar.zst"), "")?;

        let offered = candidates(cwd.path(), &[BIN_NAME, "upload", "-"])?;

        assert!(
            offered.contains(&"--help".to_owned()),
            "offered {offered:?}"
        );
        Ok(())
    }

    #[test]
    fn offers_no_files_for_a_package_name() -> TestResult {
        let cwd = tempfile::tempdir()?;
        std::fs::write(cwd.path().join("hello-1.0.0-1-x86_64.pkg.tar.zst"), "")?;

        let offered = candidates(cwd.path(), &[BIN_NAME, "delete", "--name", ""])?;

        assert!(offered.is_empty(), "offered {offered:?}");
        Ok(())
    }

    #[test]
    fn formats_sizes_without_raw_byte_counts() {
        assert_eq!(format_size(4_418_871, SizeUnit::Binary), "4.2 MiB");
        assert_eq!(format_size(48_539_413, SizeUnit::Binary), "46.3 MiB");
        assert_eq!(format_size(4_418_871, SizeUnit::Decimal), "4.4 MB");
        assert_eq!(format_size(4_418_871, SizeUnit::Bytes), "4418871 B");
    }
}
