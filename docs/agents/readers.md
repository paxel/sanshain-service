# Readers

Who reads the texts of this repository, for the `plain-docs` skill. Its cold readers play these
people; ship-it tests every listed text that changed since the last tag.

## Readers

- The site, apart from the operator chapter and the Benchmarking page: a developer or architect who integrates a build or
  designs a system landscape. Knows HTTP APIs, OpenAPI, semantic versioning, CI pipelines and
  Docker. Has heard of AsyncAPI and gRPC/proto but has not used them. Has never heard of Sanshain.
- The Benchmarking page (`site/reference/benchmarking.html`): the developer of the developer and
  architecture texts below, who changes the service's own code.
- The operator chapter (`site/operator/**`): a platform or ops engineer who runs services for
  other teams. Knows containers, Kubernetes and Helm, reverse proxies, and LDAP and OIDC. Has never
  heard of Sanshain.
- Changelog and What's new (`CHANGELOG.md`, `site/start/whats-new.html`): the developer or
  architect above, after some weeks with Sanshain.
- Developer and architecture texts: a developer who knows Rust (cargo, clippy), JavaScript (npm),
  Docker and GitHub Actions. For the architecture texts also hexagonal (DDD) layering, decision
  records and arc42.

## Outside texts

- `README.md`
- `CHANGELOG.md`
- `site/**/*.html`

## Developer texts

- `docs/developer-guide.md`

## Architecture texts

- `docs/adr/*.md`
- `docs/architecture.yaml`
