# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.19.0]

### Added
- The landing page introduces MCP while it is on, with links to create a read-only token and to the MCP documentation ([san-1041](https://github.com/paxel/sanshain-service/issues/159)).
- A new token on the account page comes with ready-to-paste setup for its scope, the instance address and the token filled in: Maven `settings.xml` and the shell variables for a full token, Claude Code and VS Code / GitHub Copilot for a read-only one ([san-1042](https://github.com/paxel/sanshain-service/issues/160)).
- `POST /auth/tokens` answers `instance_url` and `mcp_enabled` beside the token ([san-1042](https://github.com/paxel/sanshain-service/issues/160)).

### Removed
- The unlinked token page at `/dashboard`; tokens are created on `/account.html`, and the old address answers `404` ([san-1043](https://github.com/paxel/sanshain-service/issues/161)).

### Internal
- rmcp 3.9.0 → 3.12.0, now a `3.12` range instead of an exact pin ([san-1038](https://github.com/paxel/sanshain-service/issues/155)).
- sqlx 0.9.0 → 0.9.1, sysinfo 0.40.3 → 0.40.4, serde-saphyr 2.1.1 → 2.2.0, sha2 0.11.1 → 0.11.2, uuid 1.29.2 → 1.29.3, regex 1.13.1 → 1.13.2, rand 0.10.3 → 0.10.4, and 74 indirect Rust crates to their newest compatible releases; the fuzz crate's lockfile likewise ([san-1038](https://github.com/paxel/sanshain-service/issues/155)).
- npm tools: eslint 10.14.0 → 10.16.0, prettier 3.9.10 → 3.10.1, typescript-eslint 8.73.0 → 8.74.0, @types/node 26.6.6 → 26.6.11, @playwright/test 1.65.0 → 1.65.1, eslint-config-prettier 10.1.8 → 10.1.9, monocart-coverage-reports 3.2.0 → 3.3.1; TypeScript stays 6.0.3, since typescript-eslint accepts nothing newer ([san-1038](https://github.com/paxel/sanshain-service/issues/155)).
- Vendored page libraries: mermaid 12.3.0 → 12.4.0, dagre 3.1.3 → 3.1.4, diff2html 3.4.56 → 3.4.66 ([san-1038](https://github.com/paxel/sanshain-service/issues/155)).
- Workflow actions: paxel/gates v1.4.0 → v1.4.1, anchore/sbom-action v0.24.3 → v0.24.4, anchore/scan-action v7.4.2 → v7.4.3, sigstore/cosign-installer v4.1.3 → v4.1.4, ossf/scorecard-action v2.5.0 → v2.6.0, github/codeql-action v4.39.3 → v4.39.5 ([san-1038](https://github.com/paxel/sanshain-service/issues/155)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
