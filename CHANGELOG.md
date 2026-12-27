# Changelog

- - -
## v4.4.1 - 2026-12-27
#### Bug Fixes
- (**ctl**) rename package metadata heading to Uploading package - (68a04f0) - Neale Swinnerton
#### Tests
- (**ctl**) cover upload failure exit codes - (6d2d8b8) - Neale Swinnerton

- - -

## v4.4.0 - 2026-12-27
#### Features
- (**ctl**) show upload metadata before uploading and trim indexed output spacing - (5ce1153) - Neale Swinnerton
#### Bug Fixes
- (**just**) pass --wait-for-indexed to sw1nn-pkg-ctl upload - (a34913a) - Neale Swinnerton

- - -

## v4.3.0 - 2026-12-26
#### Features
- (**config**) raise default max payload size to 2GiB - (977f9b1) - Neale Swinnerton
- (**ctl**) show spinner while waiting for indexing - (cfdffde) - Neale Swinnerton

- - -

## v4.2.1 - 2026-12-11
#### Bug Fixes
- (**ctl**) wait for indexing after all uploads complete - (f7ef073) - Neale Swinnerton

- - -

## v4.2.0 - 2026-12-05
#### Features
- (**ctl**) wait for uploads to be indexed - (485df7f) - Neale Swinnerton
#### Miscellaneous Chores
- (**just**) require good commit signatures before a release - (5cecca5) - Neale Swinnerton

- - -

## v4.1.0 - 2026-10-29
#### Features
- (**ctl**) show upload sizes in binary units - (d9670e9) - Neale Swinnerton
#### Miscellaneous Chores
- add .gitattributes - (55ed3c3) - Neale Swinnerton

- - -

## v4.0.0 - 2026-09-02
#### Features
- <span style="background-color: #d73a49; color: white; padding: 2px 6px; border-radius: 3px; font-weight: bold; font-size: 0.85em;">BREAKING</span>(**auth**) verify Authelia OIDC tokens instead of self-signed JWTs - (f2b6823) - Neale Swinnerton

- - -

## v3.0.0 - 2026-08-28
#### Bug Fixes
- (**config**) redact jwt_secret in Debug output - (cf6d832) - Neale Swinnerton
- (**metadata**) cap .PKGINFO read to prevent decompression bomb - (3118c62) - Neale Swinnerton
- (**repo**) validate db filename to prevent path traversal - (4809949) - Neale Swinnerton
- <span style="background-color: #d73a49; color: white; padding: 2px 6px; border-radius: 3px; font-weight: bold; font-size: 0.85em;">BREAKING</span>(**upload**) require sha256 to verify upload integrity - (588db97) - Neale Swinnerton

- - -

## v2.13.0 - 2026-08-26
#### Features
- (**ctl**) configurable columns for list output - (d3515b3) - Neale Swinnerton
- (**release**) assert releases run from main - (4f562eb) - Neale Swinnerton
#### Bug Fixes
- (**completion**) make bash completion reach its own case branches - (d6426a0) - Neale Swinnerton
- (**completion**) correct value hints for shell completions - (f5a9ace) - Neale Swinnerton
- (**completion**) drop top-level package-files positional shadowing subcommands - (1a57bf6) - Neale Swinnerton

- - -

## v2.12.0 - 2026-07-23
#### Features
- (**ctl**) improve list signature display and version column - (e99a8ac) - Neale Swinnerton
#### Miscellaneous Chores
- (**arch**) add clang build dependency and bump pkgrel - (7c03af0) - Neale Swinnerton
#### Style
- (**ctl**) color signer uid green in signature column - (154a57e) - Neale Swinnerton

- - -

## v2.11.0 - 2026-07-22
#### Features
- (**list**) report package signature status in list API and CLI - (df5efd7) - Neale Swinnerton
#### Bug Fixes
- (**completion**) add FilePath value hint so package-file args complete - (57dff2c) - Neale Swinnerton
- (**direnv**) remove .envrc - (890ae5b) - Neale Swinnerton
#### Documentation
- (**readme**) recommend enforced package signature verification - (1252d49) - Neale Swinnerton
#### Refactoring
- (**release**) move packaging into just package recipe - (fe1b441) - Neale Swinnerton
#### Miscellaneous Chores
- (**env**) add direnv .envrc and .env.example - (fc3c000) - Neale Swinnerton

- - -

## v2.10.0 - 2026-06-09
#### Features
- (**repo**) support HTTP byte ranges for package downloads - (3644906) - Neale Swinnerton
#### Miscellaneous Chores
- (**packaging**) drop stale nginx config, deployment uses Caddy - (c2286fe) - Neale Swinnerton

- - -

## v2.9.0 - 2026-06-08
#### Features
- (**cli**) add shell completions for sw1nn-pkg-ctl - (f36dd9f) - Neale Swinnerton
#### Miscellaneous Chores
- (**deps**) bump versions to latest major.minor - (f311e3d) - Neale Swinnerton
- (**packaging**) remove hand-maintained zsh completion - (0224989) - Neale Swinnerton
- add Justfile with release recipe - (20ce9cb) - Neale Swinnerton

- - -

## v2.8.2 - 2026-04-20
#### Bug Fixes
- (**db**) use pacman vercmp for selecting latest package versions - (33d28f1) - Neale Swinnerton
#### Miscellaneous Chores
- (**packaging**) remove sudo from makepkg hook - (7a17a1d) - Neale Swinnerton

- - -

## v2.8.1 - 2026-03-06
#### Bug Fixes
- (**deps**) update jsonwebtoken and utoipa-axum breaking changes - (c8e36b2) - Neale Swinnerton

- - -

## v2.8.0 - 2026-03-05
#### Bug Fixes
- (**deps**) update dependencies and fix reqwest/axum breaking changes - (eb6d13b) - Neale Swinnerton

- - -

## v2.7.1 - 2026-03-05
#### Bug Fixes
- (**link**) disable lto in the PKGBUILD - (e483e68) - Neale Swinnerton

- - -

## v2.7.0 - 2026-03-05
#### Features
- (**auth**) add GitHub OAuth + JWT authentication for write endpoints - (6573c30) - Neale Swinnerton
- (**metrics**) add Prometheus metrics endpoint and instrumentation - (b426469) - Neale Swinnerton
#### Miscellaneous Chores
- (**direnv**) add .envrc - (2044b80) - Neale Swinnerton

- - -

## v2.6.0 - 2026-02-12
#### Features
- (**ctl**) add wildcard name support to delete subcommand - (5ef167d) - Neale Swinnerton
#### Bug Fixes
- (**ctl**) rename delete --version to --pkg-version to avoid clash with global --version flag - (32b2eed) - Neale Swinnerton

- - -

## v2.5.0 - 2026-02-07
#### Features
- (**ctl**) add replace subcommand for erroneously uploaded packages - (db396c1) - Neale Swinnerton

- - -

## v2.4.1 - 2026-01-28
#### Bug Fixes
- (**upload**) add cleanup for stale upload sessions - (e0dd483) - Neale Swinnerton

- - -

## v2.4.0 - 2026-01-28
#### Refactoring
- (**storage**) use flat directory structure for packages - (79b0f76) - Neale Swinnerton

- - -

## v2.3.1 - 2026-01-21
#### Bug Fixes
- (**db**) include only latest version of each package in database - (cc26cef) - Neale Swinnerton
#### Style
- format mod.rs - (fab743d) - Neale Swinnerton

- - -

## v2.3.0 - 2026-01-16
#### Features
- (**db**) rebuild all repository databases on server startup - (8ec4f45) - Neale Swinnerton
#### Style
- format storage/mod.rs - (88a0da3) - Neale Swinnerton

- - -

## v2.2.1 - 2026-01-16
#### Bug Fixes
- (**db**) serialize and coalesce repository database updates - (e1c9101) - Neale Swinnerton
#### Style
- format db_actor.rs - (e8fd230) - Neale Swinnerton

- - -

## v2.2.0 - 2026-01-15
#### Features
- (**cli**) color pkgrel grey and use fixed-width version column - (169c479) - Neale Swinnerton

- - -

## v2.1.0 - 2026-01-15
#### Features
- (**cli**) add list command with filtering, sorting and color options - (ce76994) - Neale Swinnerton

- - -

## v2.0.1 - 2026-01-15
#### Bug Fixes
- (**packaging**) add replaces/conflicts for sw1nn-pkg-upload - (fad8e80) - Neale Swinnerton

- - -

## v2.0.0 - 2026-01-15
#### Refactoring
- <span style="background-color: #d73a49; color: white; padding: 2px 6px; border-radius: 3px; font-weight: bold; font-size: 0.85em;">BREAKING</span>(**bin**) rename sw1nn-pkg-upload to sw1nn-pkg-ctl - (555610b) - Neale Swinnerton
- (**upload**) implement typestate builder pattern for UploadSession - (5081f73) - Neale Swinnerton
- improve code quality with type aliases and idiomatic patterns - (ab92f23) - Neale Swinnerton

- - -

## v1.7.0 - 2026-01-15
#### Features
- (**api**) refactor delete versions to POST with JSON body - (0248152) - Neale Swinnerton
- (**api**) add cleanup policy trigger to delete versions endpoint - (32ba7b9) - Neale Swinnerton
#### Miscellaneous Chores
- (**lint**) apply cargo fmt fixes - (0624131) - Neale Swinnerton

- - -

## v1.6.0 - 2026-01-15
#### Features
- (**api**) add endpoint to delete package versions - (87224b1) - Neale Swinnerton
- (**storage**) add automatic package version cleanup - (8d8dc59) - Neale Swinnerton

- - -

## v1.5.1 - 2025-12-15
#### Bug Fixes
- (**error**) add path context to all IO error conversions - (f2f17b0) - Neale Swinnerton
#### Miscellaneous Chores
- (**pkg**) Update packaging to sw1nn standard. - (023bfff) - Neale Swinnerton

- - -

## v1.5.0 - 2025-11-17
#### Refactoring
- rename binary from sw1nn-pkg-repo to sw1nn-pkg-repod - (7a4b0d3) - Neale Swinnerton
#### Miscellaneous Chores
- (**logging**) reduce default log verbosity - (aa37c2a) - Neale Swinnerton

- - -

## v1.4.1 - 2025-11-16
#### Bug Fixes
- (**logging**) use fmt layer when running in terminal - (847270e) - Neale Swinnerton

- - -

## v1.4.0 - 2025-11-16
#### Features
- (**logging**) add systemd-journald support for server - (ad9f5cc) - Neale Swinnerton

- - -

## v1.3.0 - 2025-11-12
#### Bug Fixes
- (**pkgbuild**) update source URL to use GitHub - (4e692bf) - Neale Swinnerton
#### Miscellaneous Chores
- (**build**) replace cargo set-version with sed approach - (ee45f4a) - Neale Swinnerton

- - -

## v1.2.0 - 2025-11-12
#### Features
- (**error**) add path logging for all I/O errors - (8f02691) - Neale Swinnerton
#### Refactoring
- (**error**) simplify map_err calls to use map_io_err - (fb9adef) - Neale Swinnerton

- - -

## v1.1.0 - 2025-11-10
#### Miscellaneous Chores
- (**version**) v1.0.2 - (e2ce8cb) - Neale Swinnerton

- - -

## v1.0.2 - 2025-11-10
#### Bug Fixes
- make sure that cog releases upload all the packages - (830eacb) - Neale Swinnerton

- - -

## v1.0.1 - 2025-11-10
#### Bug Fixes
- (**upload**) cap chunk size to file size for small packages - (025acd2) - Neale Swinnerton

- - -

## v1.0.0 - 2025-11-10
#### Features
- <span style="background-color: #d73a49; color: white; padding: 2px 6px; border-radius: 3px; font-weight: bold; font-size: 0.85em;">BREAKING</span>implement chunked upload with streaming assembly and remove legacy API - (16e8d52) - Neale Swinnerton

- - -

## v0.11.0 - 2025-11-08
#### Miscellaneous Chores
- (**cog**) tweak post_bump_hooks - (825cf4e) - Neale Swinnerton

- - -

## v0.10.0 - 2025-11-08
#### Features
- support multiple file uploads in CLI - (78ad573) - Neale Swinnerton
#### Miscellaneous Chores
- ignore package signature files - (76c3f90) - Neale Swinnerton

- - -

## v0.9.0 - 2025-11-08
#### Miscellaneous Chores
- build the arch package after a release - (86b2239) - Neale Swinnerton

- - -

## v0.8.0 - 2025-11-08
#### Features
- list all packages when no query parameters provided - (f2a642c) - Neale Swinnerton
- normalize data_path to absolute path on config load - (bd0ab22) - Neale Swinnerton
- align colored output field values - (b21e805) - Neale Swinnerton
- add colored, structured output to upload client - (8f5322a) - Neale Swinnerton
#### Bug Fixes
- correct path normalization to preserve absolute paths - (52da4da) - Neale Swinnerton
#### Miscellaneous Chores
- add changelog separator for cocogitto - (be916d1) - Neale Swinnerton
- migrate to cocogitto and standardize PKGBUILD - (c7f8898) - Neale Swinnerton

- - -


## [Unreleased]

### Added
- Initial implementation of Arch package repository service
- REST API for package upload, listing, and deletion
- Pacman-compatible repository interface
- Custom pacman database generation (no `repo-add` dependency)
- OpenAPI documentation with RapiDoc UI at `/api-docs`
- File upload support in API documentation UI
- Comprehensive unit and integration tests
- Example scripts for package upload (bash and python)

### Features
- **Package Upload**: Multipart form upload with browser support in API docs
  - File picker for `.pkg.tar.zst` files
  - Optional `repo` and `arch` parameters
- **Package Listing**: Query packages with filters by name, repo, and architecture
- **Package Deletion**: Remove packages and auto-regenerate repository databases
- **Repository Database Generation**:
  - Generates `.db.tar.gz` and `.files.tar.gz` compatible with pacman
  - Works on any OS (not just Arch Linux)
  - Parses `.PKGINFO` from packages

### Technical Details
- **Language**: Rust
- **Web Framework**: axum 0.7
- **OpenAPI**: utoipa 5.x with utoipa-axum integration
- **Storage**: File-based with JSON metadata
- **Error Handling**: Custom error types using derive_more
- **Testing**: Unit tests + integration tests with 100% route coverage

### Fixed
- Route conflict on startup (consolidated file serving handlers)
- OpenAPI path double-nesting issue
- File upload schema in OpenAPI spec for browser compatibility

### Documentation
- README.md with usage examples
- TESTING.md with testing strategy and issue documentation
- CHANGELOG.md tracking changes
- Inline API documentation
