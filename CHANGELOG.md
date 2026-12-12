# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.22.0]

### Added
- `POST /compatibility-report` lists every change of a document that breaks a Consumer of the GA it is compared against, with the level of the change and why the proposal is a minor or a major; a dry run a read-only token may ask ([san-1061](https://github.com/paxel/sanshain-service/issues/190)).
- For OpenAPI the compatibility report proposes, per broken operation, a YAML snippet that keeps the operation deprecated with `x-sanshain-replaced-by` and puts the change on a new versioned path (`/v1/x` to `/v2/x`), so the change ships without a new major ([san-1062](https://github.com/paxel/sanshain-service/issues/191)).
- The MCP tool `review_spec` carries the compatibility report of the document in `compatibility`: every break and, for OpenAPI, the proposals ([san-1063](https://github.com/paxel/sanshain-service/issues/192)).
- A documentation page on backward compatibility: when the check runs, what it compares against, every kind of break per API type and what is not checked ([san-1064](https://github.com/paxel/sanshain-service/issues/193)).
- The 409 of a refused provide names its rule in `rule` (`immutable_ga`, `snapshot_on_ga`, `snapshot_owned`, `breaking_without_major`) ([san-1061](https://github.com/paxel/sanshain-service/issues/190)).

### Changed
- A snapshot provide that breaks the highest GA below it in the same major without a major bump is refused `409 breaking_without_major` with the next major proposed, as a GA provide is; a snapshot line without a GA below is not checked ([san-1060](https://github.com/paxel/sanshain-service/issues/189)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
