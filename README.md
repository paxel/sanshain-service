<p align="center">
  <img src="static/images/sonne.png" alt="Sanshain Logo" width="320">
</p>

# [Sanshain Service](https://github.com/paxel/sanshain-service)

[![CI](https://github.com/paxel/sanshain-service/actions/workflows/ci.yml/badge.svg?branch=summer)](https://github.com/paxel/sanshain-service/actions/workflows/ci.yml)
[![Security](https://github.com/paxel/sanshain-service/actions/workflows/security.yml/badge.svg?branch=summer)](https://github.com/paxel/sanshain-service/actions/workflows/security.yml)
[![CodeQL](https://github.com/paxel/sanshain-service/actions/workflows/codeql.yml/badge.svg?branch=summer)](https://github.com/paxel/sanshain-service/actions/workflows/codeql.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/paxel/sanshain-service/badge)](https://scorecard.dev/viewer/?uri=github.com/paxel/sanshain-service)
[![Quality Gate Status](https://sonarcloud.io/api/project_badges/measure?project=paxel_sanshain-service&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=paxel_sanshain-service)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fpaxel%2Fsanshain-service%2Fsummer%2F.github%2Fbadges%2Fcoverage-rust.json)](coverage-floors.toml)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fpaxel%2Fsanshain-service%2Fsummer%2F.github%2Fbadges%2Fcoverage-site.json)](coverage-floors.toml)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fpaxel%2Fsanshain-service%2Fsummer%2F.github%2Fbadges%2Fcoverage-ui.json)](coverage-floors.toml)
[![Fuzz](https://github.com/paxel/sanshain-service/actions/workflows/fuzz.yml/badge.svg?branch=summer)](https://github.com/paxel/sanshain-service/actions/workflows/fuzz.yml)
[![Release](https://img.shields.io/github/v/release/paxel/sanshain-service)](https://github.com/paxel/sanshain-service/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![panic-free](https://img.shields.io/badge/panic--free-linted-success)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](Cargo.toml)

[![Image](https://img.shields.io/badge/image-ghcr.io-blue)](https://github.com/paxel/sanshain-service/pkgs/container/sanshain-service)
[![Signed with cosign](https://img.shields.io/badge/signed-cosign-blue)](https://paxel.github.io/sanshain-service/operator/deployment.html#verifying-a-release)
[![Docs](https://img.shields.io/badge/docs-paxel.github.io-blue)](https://paxel.github.io/sanshain-service/)

Sanshain (Japanese for "Sunshine") is a central repository to manage, split, and distribute API specifications. **Producers** provide their full API definitions; **Consumers** require only the specific snippets (endpoints, channels, or methods) they actually use at build time. A system is usually both.

### TL;DR
- **Centralized Specs**: Unified registry for OpenAPI, AsyncAPI, and gRPC/Proto.
- **Spec Splitting**: Clients download only the YAML snippets they need, avoiding massive dependency bloat.
- **Versioned, Pinned**: Producers publish immutable GA versions (or snapshots only their provider may overwrite); Consumers pin the exact version they build against. No fallback, no surprises.
- **Contract Safety**: A forgotten version bump or a breaking change hiding behind a minor bump is rejected at the door, with the correct next version proposed.
- **Live Graph**: Visualizes microservice dependencies in real-time, highlighting outdated and snapshot-pinned Consumers; density (Normal, Compact, Dense), Domain frames, Rainbow and Topics switches keep large graphs readable.
- **Client-First**: Designed for CI/CD automation with dedicated plugins.

---

## Core Features
- **Multi-Protocol**: Native support for OpenAPI, AsyncAPI, and Protocol Buffers.
- **Version Lines**: Each spec's version comes from the document itself (`info.version`; proto uses a `// sanshain-version:` comment) with a declared stability — `snapshot` or `ga`. GA permanently claims its number; elements marked deprecated may be removed. See [API Lifecycle](https://paxel.github.io/sanshain-service/developer/api-lifecycle.html).
- **Dependency Tracking**: Tracks exactly which Consumer pins which version of which endpoint.
- **Upgrades**: A require names the newest version none of the Consumer's endpoints breaks in (`X-Sanshain-Upgrade`), following a deprecated operation to the replacement its `x-sanshain-replaced-by` names; every client's `upgrade` command moves `sanshain.yaml` there through `POST /upgrade-plan`, as a diff to review.
- **Compatibility report**: `POST /compatibility-report` takes the document a provide was refused for and lists every change that breaks a Consumer of the GA it is compared against, with why the proposal is a minor or a major; the 409 itself names its `rule`.
- **Web Dashboard**: Navigate services, version timelines, diffs and dependencies visually.
- **Structure View**: Read an OpenAPI or AsyncAPI version as a foldable tree — parameters, bodies, responses and messages with every `$ref` opened, each member's type, flags, description and values, the version that last changed every node, and a copyable JSON example per body. See [The structure view](https://paxel.github.io/sanshain-service/developer/web-ui.html#the-structure-view).
- **Release Graphs**: A trunk ("main") stream and named sanshain-branches capture what production actually is — release cuts (retroactive if needed), a timeline over past graph states with an adjustable range, shareable graph links, structured graph diffs, and release-scoped reports (`?scope=main[@instant]` or `<branch>[@instant]`).
- **Periphery from Backstage**: A build can push its Backstage `catalog-info.yaml` (`PUT /catalog/{systemname}`, or `catalogInfo` in `sanshain.yaml`); the databases, buckets and queues its Component lists under `dependsOn` appear in the graph as Peripheral Resources, shared between the systems that use them, and travel into release cuts and diffs. A trunk build's file supplies the owner, description, links and tags shown on each node (a `tag:<name>` focus narrows the graph) and fills an empty domain from `spec.system`; a build on a Sanshain tag keeps its file in that release branch. `component:` refs that name no Sanshain system are drawn as missing components.
- **Products**: named envelopes of systems — what a Helm umbrella chart deploys — kept by Product Maintainers by hand or by pasting the umbrella `Chart.yaml`, shown on a Products page and as a `product:<name>` graph focus; one system can be in many Products, and a Product grants no power over its members (`/admin/products`, see [Roles](https://paxel.github.io/sanshain-service/operator/roles.html)).
- **Annotations**: entries a project declares under `annotations` in `sanshain.yaml` and its build fills in (a requirements link, the CI job), shown with the provided version or on the system's node and page.
- **AsyncAPI payloads as OpenAPI**: An AsyncAPI requirement can ask for `format: openapi` and receive just its message payload schemas as an OpenAPI 3.0.3 document, ready for OpenAPI code generators. See [sanshain.yaml](https://paxel.github.io/sanshain-service/developer/sanshain-yaml.html#payload-schemas-as-openapi-format-openapi).
- **Dashboard**: The landing page shows everyone how many Producers, Consumers and versions there are and how busy the last 30 days were; signed-in users also see the latest provides.
- **People and Producers at scale**: The admin page splits into General, Sign-in and Users tabs; the user list finds accounts by name, kind, status and role; people show with a display name and an initials or Gravatar avatar; one LDAP person keeps one account whichever name they sign in with; a directory team can maintain a Producer; and outside APIs are marked **external** and drawn grey.
- **Free Spec Validator**: The landing page validates any OpenAPI, AsyncAPI or Protobuf spec against the exact rules a publish would face — no login, nothing stored.
- **Why a version changed**: Each provide may carry its origin — build URL, pull or merge request, ticket ids (linked through an admin-set URL template) and a one-line note. The clients fill the URLs from GitHub Actions, GitLab CI and Jenkins on their own; the version row, diff, blame, MCP and webhooks show it.
- **Auditing**: Full history of provides and administrative actions.
- **Backup**: On SQLite, a consistent database snapshot is one authenticated `GET` away — and a Helm CronJob fetches it nightly; PostgreSQL gets a `pg_dump` CronJob. Restore is documented for both. See [Backup and restore](https://paxel.github.io/sanshain-service/operator/backup.html).
- **Flexible Auth**: Local accounts (self-registration behind a switch), LDAP/Active Directory, or OpenID Connect SSO for human login; machine clients always use API tokens, ideally of a service account that admins create and manage. An Off mode closes the API for maintenance while admins stay signed in; a fresh install starts in it unless `INITIAL_AUTH_MODE` names a mode. A refused sign-in is logged and audited with its reason, and an admin can let the login page name that reason for 15 minutes while helping someone in.
- **API Tokens with a Scope**: Each user mints their own tokens on the account page. A token is `full` (everything its owner may do) or `read_only` — for AI / MCP clients, it answers reports and versions but is refused on every route that changes the catalog. See [Using the API](https://paxel.github.io/sanshain-service/reference/api-usage.html#scopes-full-and-read-only).
- **Webhooks**: Signed outbound events — a Version published or deprecated, a Provide rejected, a new Consumer, a Sanshain-branch cut, a catalog push — to any URL on the admin's allow-list, as a JSON envelope or a ready-made Slack/Teams message; written with the fact in an outbox and retried for 24 hours. See [Webhooks](https://paxel.github.io/sanshain-service/operator/webhooks.html).
- **MCP for AI Assistants**: `/mcp` serves the catalog over the Model Context Protocol — list and describe services, find an endpoint, read a spec, walk the graph, diff and blame versions, read an endpoint as a tree, guide a system's setup and draft its `sanshain.yaml`, review a spec before it is provided — behind a read-only API token, rate-limited and size-budgeted. See [MCP](https://paxel.github.io/sanshain-service/developer/mcp.html).

![Dependency Graph](site/assets/images/graph.png)

## Quick Start
1. **Launch**: `docker run -p 3000:3000 -v sanshain-data:/data ghcr.io/paxel/sanshain-service:latest`
2. **Setup**: Access `http://localhost:3000/admin.html` with the random password from `docker exec <container> cat /data/initial-admin-password`.
3. **Demo**: Run `./scripts/demo.sh` to populate the service with sample data.

Detailed instructions: [**Getting Started**](https://paxel.github.io/sanshain-service/start/getting-started.html).

## Documentation
The documentation is the site at **https://paxel.github.io/sanshain-service/**, in four tracks:
- [**Start**](https://paxel.github.io/sanshain-service/start/index.html) — run it in a few minutes, the concepts, the glossary.
- [**Developer**](https://paxel.github.io/sanshain-service/developer/index.html) — the web UI, `sanshain.yaml`, the clients, the API lifecycle, release graphs, CI integration, MCP.
- [**Operator**](https://paxel.github.io/sanshain-service/operator/index.html) — deployment, configuration, authentication, roles, administration, webhooks, backup, observability, troubleshooting.
- [**Reference**](https://paxel.github.io/sanshain-service/reference/index.html) — the REST and Maintenance contracts, the architecture, benchmarks, corporate best practices.

The root describes the latest release; every release since 2.6.1 stays under `/vX.Y.Z/` (for example [v2.7.0](https://paxel.github.io/sanshain-service/v2.7.0/)), and the version chip in the header switches between them.

Architecture decision records stay in the repository: [docs/adr](docs/adr/).

## Clients & Plugins
Integrate Sanshain directly into your build process:
- [**Maven Plugin**](https://github.com/paxel/sanshain-maven-plugin) — Java/Kotlin integration.
- [**Rust (Cargo)**](https://github.com/paxel/sanshain) — Subcommand for Rust microservices.
- [**Go CLI**](https://github.com/paxel/sanshain-go) — CLI and client for Go projects.
- [**JavaScript/TypeScript**](https://github.com/paxel/sanshain-js) — Node.js client, CLI, and GitHub Action.
- [**Conan Plugin**](https://github.com/paxel/sanshain-conan) — C/C++ dependency management for APIs.

## License
Apache-2.0 License. See [LICENSE](LICENSE).

## Changelog
See [CHANGELOG.md](CHANGELOG.md) for the latest updates.
