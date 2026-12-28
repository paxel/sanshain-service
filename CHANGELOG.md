# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.3]

### Changed

- The developer recipes are rewritten for developers and architects and checked against the code: a catalog push happens only when the build runs the `catalog` command, a patch is proposed only to a build the admin's branch rules or a release tag mark as maintenance, the Maven and JavaScript clients name the tag differently, and a Product chart push resets the members only for the highest chart version ([san-1109](https://github.com/paxel/sanshain-service/issues/256)).
- The Maven plugin page is rewritten for developers and architects and checked against plugin 2.9.0: best effort does not soften `upgrade`, a failed require names the route it called, and the warnings against a service too old for origin or annotations are quoted as the plugin prints them ([san-1101](https://github.com/paxel/sanshain-service/issues/248)).
- The web interface page is rewritten for developers and architects and checked against the pages: the validator only reads the version and splits the spec, the graph's View panel holds the cycle switch and the branch picker, and Promote to GA, Clear system information, annotations, favourites and the Picture modes are described ([san-1106](https://github.com/paxel/sanshain-service/issues/253)).
- The AI assistant (MCP) page is rewritten for developers and architects and checked against the code: `/mcp` answers `POST` only, only `list_services`, `describe_service` and `get_graph` take a scope, the call burst follows `MCP_CALLS_PER_MINUTE`, and the answers to a switched-off endpoint, a switched-off sign-in and a non-Bearer header are named ([san-1108](https://github.com/paxel/sanshain-service/issues/255)).
- The `sanshain.yaml` reference is rewritten for developers and architects and checked against the five clients: `sanshainUrl` is required except in Maven, `ga: false` works only in Maven and Go, `grpc` is accepted for `proto`, strict mode refuses unknown keys, and a retire needs no `file` except in the Rust client ([san-1098](https://github.com/paxel/sanshain-service/issues/245)).
- The clients page is rewritten for developers and architects and checked against the five clients: every client has five commands (provide, require, catalog, compatibility and upgrade, the last needing service 2.20.0), the routes they call include the compatibility report and the upgrade plan, and against an older service they also drop the origin and the annotations and send again ([san-1100](https://github.com/paxel/sanshain-service/issues/247)).
- The team walkthrough is rewritten for developers and architects and checked against the code: a catalog push sends the `catalog.recorded` event, a tagged require is recorded in the dev graph too, a snapshot can be overwritten only by the user who last provided it, and the steps that show written examples rather than recordings say so ([san-1095](https://github.com/paxel/sanshain-service/issues/242)).
- The CI integration page is rewritten for developers and architects and checked against the code: two developers' snapshots of one version are refused with `snapshot_owned` instead of converging, the Rust client and the Conan helper keep no ETag, a missing token is answered `403` and an invalid one `401`, and a GA provide needs the releaser role even when nothing changed ([san-1099](https://github.com/paxel/sanshain-service/issues/246)).
- The API lifecycle page is rewritten for developers and architects and checked against the code: it lists the `snapshot_owned` refusal, says that snapshots are checked for breaking changes too, gives the rules for which origin a version keeps, and says that a version can be deleted by a maintainer of its Producer ([san-1096](https://github.com/paxel/sanshain-service/issues/243)).
- The backward compatibility page is rewritten for developers and architects and checked against the code: the proposed version is one minor above the highest version of the major or the next major of the line, the 409 carries the first break in `error`, `review_spec` carries the report in `compatibility`, and the exemptions of path parameters, proto `required` labels and streaming RPCs are named ([san-1097](https://github.com/paxel/sanshain-service/issues/244)).
- The release graphs page is rewritten for developers and architects, and its out-of-date statements are corrected: a catalog push takes a release tag too, only `get_graph` takes `at`, deleting a branch or a Producer or Consumer removes history, and renaming or deleting a branch needs `manage_producers` ([san-1107](https://github.com/paxel/sanshain-service/issues/254)).
- The Renovate page is rewritten for developers and architects: it says what `sanshain.yaml` and the preset are, names the config-file option of every client that has one, and says which endpoints a pull request's build checks ([san-1110](https://github.com/paxel/sanshain-service/issues/257)).
---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
