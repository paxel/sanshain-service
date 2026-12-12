# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.23.0]

### Added
- A marker on the graph's timeline names what changed then: one line per Consumer and Producer whose pin moved, per Producer whose current version moved and per Peripheral Resource, at most ten lines; `/admin/trunk/timeline` and `/admin/branches/{name}/timeline` answer each instant with its changes ([san-1067](https://github.com/paxel/sanshain-service/issues/197)).

### Changed
- The graph page keeps its controls in a column of labelled buttons beside the graph, in and out of fullscreen; each opens its panel next to the column, and the Layout panel lists direction, density, Rainbow, Topics and Domain frames with a line on what each does ([san-1068](https://github.com/paxel/sanshain-service/issues/198)).
- The domain view of the graph is a regular feature with its own Domains button (still also `z`), and its arrows are curves like those of the service view ([san-1069](https://github.com/paxel/sanshain-service/issues/199)).
- The documentation uses the window's width: text keeps a reading width of about 90 characters, while tables, code and images fill the column, and a table too wide for it scrolls sideways instead of wrapping each row into many lines ([san-1070](https://github.com/paxel/sanshain-service/issues/200)).
- The client pages and the setup guide name the client releases with the compatibility command: sanshain-maven-plugin 2.9.0, cargo-sanshain 4.4.0, sanshain-go 2.10.0, sanshain 2.11.2 and sanshain-conan 2.9.0 ([san-1066](https://github.com/paxel/sanshain-service/issues/196)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
