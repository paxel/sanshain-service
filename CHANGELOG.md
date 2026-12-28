# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.2]

### Changed

- Getting started is rewritten for developers and architects: every step says what it gets you, the facts are checked against 2.25.2, and two wrong statements are corrected (the admin page tabs, and what happens when the developer-mode gate is missing) ([san-1090](https://github.com/paxel/sanshain-service/issues/236)).
- Concepts is rewritten for developers and architects: each term is explained where it first stands, each section names the switch, file or page that does the thing, and the claim that nothing in a graph is ever overwritten is corrected (the dev graph forgets after 30 days; the main graph and the branches keep every change with its date) ([san-1091](https://github.com/paxel/sanshain-service/issues/237)).
- The glossary is checked against 2.25.2 and its entries that were out of date are corrected: the MCP tools (eleven, not eight), what a read-only token is refused, who assigns a maintainer, what happens without the developer-mode gate, and that a snapshot is owned by the user who last provided it and checked for breaking changes ([san-1092](https://github.com/paxel/sanshain-service/issues/238)).
- The Start page says what Sanshain is and what each of its four chapters holds, and What's new links the reworked pages ([san-1093](https://github.com/paxel/sanshain-service/issues/239)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
