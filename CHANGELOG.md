# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.3]

### Changed

- The API lifecycle page is rewritten for developers and architects and checked against the code: it lists the `snapshot_owned` refusal, says that snapshots are checked for breaking changes too, gives the rules for which origin a version keeps, and says that a version can be deleted by a maintainer of its Producer ([san-1096](https://github.com/paxel/sanshain-service/issues/243)).
- The backward compatibility page is rewritten for developers and architects and checked against the code: the proposed version is one minor above the highest version of the major or the next major of the line, the 409 carries the first break in `error`, `review_spec` carries the report in `compatibility`, and the exemptions of path parameters, proto `required` labels and streaming RPCs are named ([san-1097](https://github.com/paxel/sanshain-service/issues/244)).
- The release graphs page is rewritten for developers and architects, and its out-of-date statements are corrected: a catalog push takes a release tag too, only `get_graph` takes `at`, deleting a branch or a Producer or Consumer removes history, and renaming or deleting a branch needs `manage_producers` ([san-1107](https://github.com/paxel/sanshain-service/issues/254)).
- The Renovate page is rewritten for developers and architects: it says what `sanshain.yaml` and the preset are, names the config-file option of every client that has one, and says which endpoints a pull request's build checks ([san-1110](https://github.com/paxel/sanshain-service/issues/257)).
---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
