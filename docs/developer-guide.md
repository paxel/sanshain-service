# Developer Guide — Sanshain Service Internals

This document is for developers performing security audits, contributing code, or evaluating the service architecture. It provides a transparent, in-depth look at every major subsystem.

---

## Architecture Overview

Sanshain follows **DDD Hexagonal (Onion) Architecture** with four layers:

```mermaid
graph LR
    subgraph Presentation
        H[Axum Handlers<br>main.rs]
    end
    subgraph Application
        S[Services<br>services.rs]
    end
    subgraph Domain
        M[Models<br>models.rs]
        P[Ports / Traits<br>ports.rs]
    end
    subgraph Infrastructure
        SQL[SQLite / Postgres<br>Adapter]
        LDAP[LDAP Adapter]
    end

    H --> S
    S --> P
    SQL -.implements.-> P
    LDAP -.implements.-> P
```

**Dependency rule**: arrows point inward. Domain has zero external dependencies. Infrastructure implements domain port traits. Application orchestrates domain logic. Presentation is a thin HTTP shell.

### Directory Layout

```
src/
├── main.rs                  # Axum server, routes, thin handlers
├── domain/
│   ├── models.rs            # Value objects, entities, enums
│   └── ports.rs             # Repository & AuthProvider traits
├── application/
│   └── services.rs          # Use-case functions (business logic)
├── infrastructure/
│   ├── mod.rs               # Module declarations
│   ├── sqlite_repository.rs # SQLite adapter (implements Repository)
│   ├── postgres_repository.rs # PostgreSQL adapter
│   └── ldap_provider.rs     # LDAP adapter (implements AuthProvider)
└── openapi.rs               # OpenAPI spec parsing & splitting
```

---

## Feature: Contract Provide & Require

### Purpose

Services **provide** their OpenAPI, AsyncAPI, or Proto specs to Sanshain. Consumers **require** specific endpoints, channels, or methods. This creates a live dependency graph and enables contract compatibility checks across protocols.

### Provide Flow (`POST /provide`, `/provide/asyncapi`, `/provide/grpc`)

```mermaid
sequenceDiagram
    participant Client
    participant Handler as Axum Handler
    participant Service as Application Service
    participant Splitter as openapi.rs
    participant Repo as Repository

    Client->>Handler: POST /provide {producername, stability, yaml, dry_run?}
    Handler->>Service: provide_spec(...)
    Service->>Splitter: split_spec(yaml, api_type) — reads the version from the document
    Splitter-->>Service: version + Vec<EndpointSpec>
    Service->>Repo: Look up the version-line entry
    alt Version exists as GA, different content
        Service-->>Handler: 409 Conflict (proposed_version)
    else Version exists, identical content
        Service-->>Handler: 202 Accepted (no-op, changes all zero)
    else Snapshot overwrite / promotion / new version
        alt dry_run = true
            Service-->>Handler: 202 Accepted (validated, not stored)
        else
            Service->>Repo: upsert version-line entry, replace endpoints
            Service-->>Handler: 202 Accepted
        end
    end
    Handler-->>Client: Response
```

**Key behaviors:**
- **Version from the spec**: `info.version` (OpenAPI/AsyncAPI) or a mandatory `// sanshain-version:` comment (proto); `MAJOR[.MINOR[.PATCH]]` with an optional `v` prefix (normalized, implicit zeroes), rejected `400` otherwise.
- **Idempotency**: Re-providing byte-identical content is a no-op regardless of stability or caller.
- **GA immutability**: A GA version with different content returns `409` with `proposed_version` (breaking → major, additive → minor, shape-identical → patch). A GA whose changes against the highest GA below it are breaking without a major bump is rejected the same way (semver honesty).
- **Snapshots**: Overwritable by the user who last provided them, checked against the highest GA below them in the same major like a GA (2.22.0), never against an earlier state of the same snapshot. Different content from another user returns `409` (`snapshot_owned`) with the next free minor as `proposed_version`; identical bytes from anyone are a no-op. A snapshot Provide for a GA'd number is rejected; a GA Provide for a snapshot number promotes it in place.
- **Origin**: Optional `build_url`, `change_url`, `tickets` and `note` say why; stored with the version-line entry (latest Provide wins, a no-op only fills an empty one, a silent promotion keeps it) and shown on the version row, in the diff, the blame, the MCP and the `version.published` webhook. Out-of-bounds values answer `400` by name.
- **Dry run**: When `dry_run: true`, all validation and version-rule classification runs but nothing is persisted. Returns 202 on success.

### Spec Splitting (`openapi.rs`, `asyncapi.rs`, `proto.rs`)

The `split_spec` function (dispatched by `api_type`) takes a full specification and produces one `EndpointSpec` per operation:

```rust
pub struct EndpointSpec {
    pub path: String,         // e.g., "/users/{id}" (OpenAPI), "topic" (AsyncAPI), "Service" (Proto)
    pub method: String,       // e.g., "GET" (OpenAPI), "PUB" (AsyncAPI), "Method" (Proto)
    pub api_type: ApiType,    // OpenAPI, AsyncApi, Proto
    pub yaml_content: String, // Standalone YAML/Proto with this operation + only referenced components
}
```

**How it works:**
1. Parse YAML into an `openapiv3::OpenAPI` struct.
2. Iterate over `paths` → for each path, iterate over methods (GET, POST, PUT, DELETE, PATCH).
3. For each operation, construct a minimal OpenAPI document containing only that path/method.
4. Extract only the referenced `components` (schemas, responses, parameters, etc.) by scanning `$ref` strings and transitively resolving nested references.
5. Serialize back to YAML.

This ensures each snippet is self-contained and includes only the schemas/components actually used by that specific operation.

### Require Flow (`GET /require`)

```mermaid
sequenceDiagram
    participant Consumer
    participant Handler as Axum Handler
    participant Service as Application Service
    participant Repo as Repository

    Consumer->>Handler: GET /require?consumername=A&producername=X&version=1.2.0&path=/foo&method=GET&dry_run=false
    Handler->>Service: require_endpoint(...)
    Service->>Repo: resolve pinned version (GA preferred, else snapshot)
    alt Version unknown in either stability
        Service-->>Handler: 404 Unknown (config error, immediate)
    else Version exists, endpoint present
        alt dry_run = false
            Service->>Repo: record dependency, touch snapshot use
        end
        Service-->>Handler: EndpointSpec YAML
    else Version exists, endpoint missing
        Service-->>Handler: 410 Absent (deliberate — provided specs are complete)
    end
    Handler-->>Consumer: YAML snippet, 404 or 410
```

**Exact resolution**: Resolution answers the exact Pin — GA preferred, the same-numbered snapshot as the only alternative — anything else is a `404`. Exact pins are written by a human after the version exists.

**Dependency tracking**: Every *successful* `require` (unless `dry_run=true`) is recorded, building a dependency graph (Consumer A → Producer X endpoint at version) and counting as *use* for snapshot expiry. A failed require records nothing — resolution never creates graph entities.

**Descriptive errors**: `404` (Unknown) and `410` (Absent) are distinct on purpose: the first is a Pin configuration error, the second a definitive "this version does not have that endpoint". For `/require-bundle`, all missing endpoints are listed.

---

## Feature: Dependency Reports

### `GET /report` and `GET /report/markdown`

The report aggregates all recorded `require` relationships into a dependency matrix:

- **JSON report**: Machine-readable list of services, their provided endpoints, and which clients consume them.
- **Markdown report**: Human-readable table rendered by the web UI.

### Dependency Graph (Mermaid)

The web UI renders a live dependency graph using Mermaid.js. The graph data is generated server-side:

```mermaid
graph TD
    A[Service A] -->|requires /users GET| B[Service B]
    A -->|requires /orders POST| C[Service C]
    C -->|requires /users GET| B
```

**Cycle detection**: The application layer runs a DFS-based cycle detection on the dependency graph. Cycles are flagged in the report and highlighted in the UI.

---

## Feature: Authentication & Authorization

### Auth Modes

The system supports three authentication modes, stored as a setting in the database:

| Mode    | Behavior                                                                                       |
|---------|------------------------------------------------------------------------------------------------|
| `Dev`   | No authentication required. All requests are allowed. For development only.                     |
| `Local` | Built-in user management. Argon2id password hashing. Admin approval required for new users.     |
| `Ldap`  | Delegates authentication to an external LDAP/AD server. Shadow accounts created locally.          |

### Session-Based Auth

```mermaid
sequenceDiagram
    participant User
    participant Handler
    participant Service
    participant Repo

    User->>Handler: POST /auth/login {username, password}
    Handler->>Service: login(username, password)
    Service->>Service: Verify password (Argon2 or LDAP)
    Service->>Repo: Create session (random token, 24h expiry)
    Service-->>Handler: Session token
    Handler-->>User: Set-Cookie: session=<token>

    User->>Handler: GET /admin/... (Cookie: session=<token>)
    Handler->>Repo: Lookup session by token
    alt Valid & not expired
        Handler->>Handler: Proceed
    else
        Handler-->>User: 401 Unauthorized
    end
```

### Password Hashing (Local Mode)

Passwords are hashed with **Argon2id** (via the `argon2` crate) using:
- Random 16-byte salt per password
- Default Argon2id parameters (19 MiB memory, 2 iterations, 1 parallelism)
- PHC string format storage (e.g., `$argon2id$v=19$m=19456,t=2,p=1$...`)

Verification uses constant-time comparison. No plaintext passwords are ever stored or logged.

### API Tokens

For CI/CD integration, users can create API tokens:

1. A random token (256 bits from the OS CSPRNG, hex-encoded) is generated with the `san_` prefix (e.g., `san_a1b2c3d4...`).
2. The token is **SHA-256 hashed** before storage — the plaintext is shown once and never stored.
3. On API requests, the `Authorization: Bearer san_...` header is SHA-256 hashed and looked up in the database.
4. Tokens are scoped to the user and can be revoked individually.

### LDAP Authentication (Bind-and-Search)

When auth mode is `Ldap`, the login flow delegates to `LdapAuthProvider`:

```mermaid
sequenceDiagram
    participant App as Application Service
    participant LDAP as LdapAuthProvider
    participant Server as LDAP Server

    App->>LDAP: authenticate(username, password)

    Note over LDAP,Server: Step 1: Service Account Bind
    LDAP->>Server: simple_bind(bind_dn, bind_password)
    Server-->>LDAP: Success

    Note over LDAP,Server: Step 2: Search for User
    LDAP->>Server: search(base_dn, "(uid={username})")
    Server-->>LDAP: User DN + attributes (memberOf, cn)

    Note over LDAP,Server: Step 3: User Bind (password check)
    LDAP->>Server: simple_bind(user_dn, user_password)
    Server-->>LDAP: Success/Failure

    Note over LDAP: Step 4: Check admin group membership
    LDAP-->>App: AuthenticatedUser { username, is_admin }
```

**Shadow accounts**: On first LDAP login, a local `User` row is created with `password_hash = "!ldap-managed!"` — a sentinel value that can never match Argon2 verification. This allows the rest of the system (sessions, tokens, permissions) to work identically regardless of auth backend.

**TLS**: The `ldap3` crate uses **rustls** (pure Rust, no OpenSSL dependency):
```toml
ldap3 = { version = "0.12", default-features = false, features = ["tls-rustls-ring"] }
```
This means `ldaps://` URLs work with no OpenSSL system dependency. Sanshain hands ldap3 the
rustls configuration it builds itself (`src/infrastructure/tls.rs`), on the aws-lc-rs provider,
which offers post-quantum key exchange (X25519MLKEM768) first.

**Trust store**: `ldap3`'s rustls integration pulls in `rustls-native-certs`, so it loads
the **host's platform trust store** at startup — Sanshain does *not* ship or manage a trust
store of its own. For an internal directory (e.g. an AD `.local` domain) whose LDAPS
certificate is signed by a private/enterprise CA, that CA must be present in the OS trust
store of whatever runs Sanshain. Sanshain then trusts it automatically — **no code, config,
or image change is required on our side**; it's an operator concern:

- **Debian/Ubuntu hosts or images**: drop the CA into `/usr/local/share/ca-certificates/`
  and run `update-ca-certificates`.
- **RHEL/Fedora**: use `/etc/pki/ca-trust/source/anchors/` + `update-ca-trust`.
- **Containers**: prefer **bind-mounting** the CA over baking it into the image, so it can be
  rotated with a file swap + container restart instead of an image rebuild. Either mount into
  the platform's CA drop-in dir and re-run `update-ca-certificates` in the entrypoint
  (additive — keeps public roots), or point `SSL_CERT_FILE` at the CA (honored by
  `rustls-native-certs`, but it *replaces* the entire root set, so only use it when Sanshain
  makes no other outbound TLS calls that need public roots).

The trust anchor is deliberately kept out of the app (not uploadable via the admin UI):
whoever controls the trusted CA could redirect the LDAPS connection to an impostor directory
and capture the privileged service-account bind password, so it belongs in the reviewed,
immutable infra layer — not in mutable runtime state.

Two operator prerequisites for `ldaps://` to work: (1) the directory's CA is in the host OS
trust store, and (2) the server URL uses the DC's **FQDN** (rustls verifies the hostname
against the certificate SAN — an IP will fail validation).

### CSRF Protection

All state-changing HTML form submissions include a CSRF token:
- Token is generated server-side and embedded in a hidden form field.
- On submission, the token is validated before processing.
- API endpoints using `Authorization` headers are exempt (token-based auth is inherently CSRF-safe).

---

## Feature: Admin API & Version Administration

### Version Rules

The concurrency control of the whole system is **GA immutability** — there is no branch protection and no review queue. A Provide is classified against the version-line entry it targets:

```mermaid
flowchart TD
    A[POST /provide] --> B{Version exists?}
    B -->|No| C[Insert new version-line entry]
    B -->|Yes| D{Stored stability?}
    D -->|Snapshot| E{Provide stability?}
    E -->|snapshot| F{Same provider?}
    F -->|Yes| F1[Overwrite]
    F -->|No| F2[409 snapshot_owned, next free minor]
    E -->|ga| G[Promote in place]
    D -->|GA| H{Content identical?}
    H -->|Yes| I[202 - idempotent no-op]
    H -->|No| J[409 Conflict + proposed_version]
```

The admin escape hatch is **delete-version**: it frees the number, is audited naming the Consumers still pinned, and is held by `manage_producers` holders and by Maintainers for their own Producers.

### Admin Endpoints

Every `/admin/*` route requires an authenticated session; the state-changing ones additionally
require a named permission (read-only listings are open to any authenticated user). The split is
enforced by the `all_admin_routes_have_auth_middleware` test in `src/lib.rs`, and the full surface
with its permissions is contract-checked against `maintenance.yaml`
(`router_matches_maintenance_yaml_contract`).

| Endpoint                                                    | Purpose                                  |
|-------------------------------------------------------------|------------------------------------------|
| `DELETE /admin/producers/{name}/versions/{api_type}/{version}` | Delete a version (frees the number)   |
| `GET /admin/producers/{name}/versions/.../dependents`       | Consumers a delete would break           |
| `GET/POST /admin/settings/snapshot-max-age`                 | Use-based snapshot expiry window         |
| `POST /admin/cleanup/snapshots`                             | Run snapshot expiry now                  |
| `DELETE /admin/producers/{name}`                            | Delete producer (cascade)                |
| `DELETE /admin/consumers/{name}`                            | Delete consumer (cascade)                |
| `GET /admin/users`                                          | List users                               |
| `POST /admin/users/{id}/approve`                            | Approve a user                           |
| `GET/PUT /admin/auth-config`                                | Auth mode & LDAP config                  |
| `POST /admin/auth-config/test`                              | Test LDAP connectivity                   |
| `GET/POST /admin/settings/dev-mode`                         | Dev-mode toggle                          |
| `GET/POST /admin/settings/auto-approve`                     | Auto-approve new users toggle            |

---

## Feature: Database Layer

### Dual Database Support

The `Repository` port trait is implemented by two adapters:

| Adapter             | File                    | Use Case                               |
|---------------------|-------------------------|----------------------------------------|
| `SqliteRepository`   | `sqlite_repository.rs`   | Default, zero-config, single-file DB   |
| `PostgresRepository` | `postgres_repository.rs` | Production, multi-instance deployments |

Selection is via the `DATABASE_URL` environment variable:
- `sqlite://...` or absent → SQLite
- `postgres://...` → PostgreSQL

### Migrations

Both adapters use `sqlx` with auto-applied migrations at startup:

```
src/infrastructure/migrations/
├── sqlite/
│   └── 20240308000000_initial_schema.sql
└── postgres/
    └── 20240308000000_initial_schema.sql
```

The schema includes tables for: `services` (Producers), `clients` (Consumers), `spec_versions` (the version-line entries with stability), `endpoints`, `dependencies`, `channel_message_contracts`, `users`, `sessions`, `api_tokens`, `settings`, `audit_logs`, plus the role/group/maintainer tables. The 2.0 migration (`20260801000000_versions_replace_branches`) dropped the branch-era tables (`branches`, `protected_branches`, `pending_specs`, the per-endpoint version history) — see ADR-0003.

> The `services`/`clients` naming is deliberate: Producer maps to `services`, Consumer maps to
> `clients`, and the translation is confined to the repository layer (see the note on storage in
> `CONTEXT.md`).

### Repository Port Trait

```rust
pub trait Repository: Send + Sync {
    fn upsert_spec_version(&self, ...) -> ...;   // the version-line entry
    fn find_spec_version(&self, ...) -> ...;     // GA preferred, else snapshot
    fn delete_spec_version(&self, ...) -> ...;   // the admin escape hatch
    fn delete_expired_snapshots(&self, ...) -> ...;
    fn list_version_dependents(&self, ...) -> ...;
    fn find_endpoint(&self, ...) -> ...;
    fn record_dependency(&self, ...) -> ...;
    fn get_setting(&self, key: &str) -> ...;
    // ... ~80 methods total, see src/domain/ports.rs
}
```

All database access goes through this trait. The application layer never touches SQL directly.

---

## Feature: Security Headers

Every response includes hardened HTTP headers:

| Header                    | Value                                                                                    | Purpose                           |
|---------------------------|------------------------------------------------------------------------------------------|-----------------------------------|
| `Content-Security-Policy` | `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'` | Prevents XSS via injected scripts |
| `X-Content-Type-Options`  | `nosniff`                                                                                | Prevents MIME-type sniffing       |
| `X-Frame-Options`         | `SAMEORIGIN`                                                                             | Prevents clickjacking (with `frame-ancestors`) |

These are applied as middleware in the Axum router.

`script-src` is `'self'` only: the admin UI carries no inline scripts and no inline `on*=` event
handlers — all behaviour is delegated through the dispatcher in `static/js/common.js`, and every
third-party library is vendored under `static/vendor/`. `style-src` retains `'unsafe-inline'`
because the vendored Mermaid injects `<style>` elements when it renders diagrams. The exact policy
lives in `CONTENT_SECURITY_POLICY` in `src/lib.rs`.

---

## Feature: Observability

### Structured Logging

The service uses `tracing` + `tower-http::TraceLayer`:
- Every HTTP request is logged with method, path, status, and duration.
- Warn/error level for failures (4xx/5xx).
- Configurable via `RUST_LOG` environment variable (e.g., `RUST_LOG=sanshain_service=debug`).

### Health Endpoint

`GET /health` returns `200 OK` with no authentication required. Used by load balancers and container orchestrators.

---

## Testing Strategy

### Unit Tests

Located alongside the code they test (Rust convention):

| Module        | Tests | What's Covered                                                                                |
|---------------|-------|-----------------------------------------------------------------------------------------------|
| `openapi.rs`  | 5     | Splitting single/multiple endpoints, invalid YAML, components inclusion, empty paths          |
| `services.rs` | ~20   | Provide/require logic, auth mode dispatch, LDAP config validation, token hashing, markdown rendering |
| `models.rs`   | ~5    | LdapConfig validation, AuthMode serialization                                                 |

Domain and application tests use a **mock repository** implementing the `Repository` trait in-memory. LDAP tests use a mock `AuthProvider`.

### Integration Tests

Located in `tests/`. These spin up a real Axum server with an in-memory SQLite database:

| Area                                                             | Where                                            |
|------------------------------------------------------------------|--------------------------------------------------|
| Full provide → require round-trip, bundles, ETag/304, dry runs   | `integration_test.rs`                            |
| Version rules: GA immutability, `proposed_version`, promotion    | `spec_version_rules_test.rs`                     |
| Auth modes, roles, per-route permissions                         | `roles_api_test.rs`, `route_permissions_test.rs` |
| Route contract vs `api.yaml` / `maintenance.yaml`                | build-time tests in `src/lib.rs`                 |
| PostgreSQL parity and upgrade paths                              | `postgres_test.rs`, `upgrade_test.rs`            |

### Running Tests

```bash
cargo test              # All tests
cargo test --lib        # Unit tests only
cargo test --test '*'   # Integration tests only
```

---

## Build & Deployment

### Docker

Multi-stage Dockerfile:
1. **Builder stage**: Rust toolchain, compiles release binary.
2. **Runtime stage**: Minimal base image, copies only the binary + static assets.

```bash
docker build -t sanshain-service .
docker run -p 3000:3000 -v data:/data sanshain-service
```

### CI/CD (GitHub Actions)

- **CI workflow**: Runs `cargo test`, `cargo clippy`, `cargo fmt --check` on every PR.
- **Release workflow**: Builds Docker image, pushes to GHCR on tag.

---

## Dependency Choices

| Crate        | Purpose          | Why This One                                         |
|--------------|------------------|------------------------------------------------------|
| `axum`       | HTTP framework   | Tokio-native, tower middleware, ergonomic extractors |
| `sqlx`       | Database         | Compile-time query checking, async, multi-DB         |
| `argon2`     | Password hashing | OWASP recommended, pure Rust                         |
| `ldap3`      | LDAP client      | Only maintained async LDAP crate for Rust            |
| `openapiv3`  | OpenAPI parsing  | Type-safe OpenAPI 3.x model                          |
| `askama`     | Templating       | Compile-time templates, XSS-safe by default          |
| `tower-http` | Middleware       | CORS, tracing, compression — composable              |
| `rustls`     | TLS (for LDAP)   | Pure Rust, no OpenSSL system dependency              |
