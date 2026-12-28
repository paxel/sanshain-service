# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.3]

### Changed

- The release graphs page is rewritten for developers and architects, and its out-of-date statements are corrected: a catalog push takes a release tag too, only `get_graph` takes `at`, deleting a branch or a Producer or Consumer removes history, and renaming or deleting a branch needs `manage_producers` ([san-1107](https://github.com/paxel/sanshain-service/issues/254)).
- The Renovate page is rewritten for developers and architects: it says what `sanshain.yaml` and the preset are, names the config-file option of every client that has one, and says which endpoints a pull request's build checks ([san-1110](https://github.com/paxel/sanshain-service/issues/257)).
---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
