# Older Changes

This file contains historical changelog entries for the Sanshain Service.
For recent changes, see [CHANGELOG.md](CHANGELOG.md).

## [2.25.3] - 2026-12-30

### Added

- Every documentation page explains the glossary terms it uses: the first use of a term in each section has a dotted underline, shows the term's one-sentence definition on hover and opens the glossary entry on click ([san-1111](https://github.com/paxel/sanshain-service/issues/258)).

### Changed

- The Developer chapter's start page lists all eleven chapters, the Renovate page included, says what each is for and who reads it, and gives the MCP endpoint its eleven tools; What's new names the facts the chapter corrected ([san-1094](https://github.com/paxel/sanshain-service/issues/241)).
- Docs only: the Conan client page is rewritten for developers and architects and now describes how sanshain-conan 2.9.0 already behaves, unchanged: a `--tag` of only spaces sends no tag; a missing service URL fails the command, or only warns with `--best-effort` or `SANSHAIN_BEST_EFFORT`; the change URL, the link to the pull or merge request, is sent only from pull and merge request builds; and the page's list of failures now includes an `upgrade` that cannot rewrite `sanshain.yaml` ([san-1105](https://github.com/paxel/sanshain-service/issues/252)).
- Docs only: the JavaScript client page is rewritten for developers and architects and now says what sanshain-js 2.11.2 already does: the library's `require()` takes an optional `requiresHash`, the hash that numbers a Consumer's set of requires; `--force` is accepted and ignored; the upgrade plan and the compatibility report are requested uncompressed; a blank tag counts as none; and every control character the service sends, apart from the tab, is printed as `?` ([san-1104](https://github.com/paxel/sanshain-service/issues/251)).
- Docs only: the Go client page is rewritten for developers and architects and now says what sanshain-go 2.10.0 already does: strict mode (warnings fail the command) does not read the warnings of the upgrade plan, the service's answer that tells `upgrade` which newer versions it may move to; `force` is read only as a top-level key of `sanshain.yaml`; and only a missing `sanshain.yaml` is exempt from strict mode. A new table names the oldest service version each feature needs ([san-1103](https://github.com/paxel/sanshain-service/issues/250)).
- Docs only: the Rust client page is rewritten for developers and architects and now says what sanshain-rs 4.4.0 already does: a call without a token is refused with `403`, `upgrade` ignores `serviceName` and fails even with best effort (failed calls only warn), and a blank `SANSHAIN_URL` counts as unset; it also says the client is built on Rust 1.100.1 and checked against its minimum, Rust 1.89 ([san-1102](https://github.com/paxel/sanshain-service/issues/249)).
- Docs only: the developer recipes are rewritten for developers and architects and now say what the service and clients already do: a catalog push happens only when the build runs the `catalog` command; a patch version is proposed only to a build that the admin's branch rules or a release tag mark as maintenance; Maven takes the tag as `-Dsanshain.tag`, the other clients as `--tag`; and a Product's Helm chart (the `Chart.yaml` that lists the systems in the Product) replaces the Product's members only when it is the highest chart version pushed ([san-1109](https://github.com/paxel/sanshain-service/issues/256)).
- Docs only: the Maven plugin page is rewritten for developers and architects and now says what plugin 2.9.0 already does: best effort (failed calls only warn) does not cover `upgrade`, a failed require names the route it called, and the warnings against a service too old for the origin (the build's links, tickets and note) or for annotations (the project's own labels) are quoted as the plugin prints them ([san-1101](https://github.com/paxel/sanshain-service/issues/248)).
- Docs only: the web interface page is rewritten for developers and architects and now says what the pages already do: the validator only reads the version and splits the spec, and the graph's View panel holds the branch picker and the switch that draws only the services caught in a dependency cycle. It now also describes Promote to GA (turns a snapshot, a version that may still change, into a release), Clear system information (deletes what the builds said about a service), annotations, favourites and the Picture button (draws the graph as a clickable drawing or as a Mermaid diagram, with or without the endpoints) ([san-1106](https://github.com/paxel/sanshain-service/issues/253)).
- Docs only: the AI assistant (MCP) page is rewritten for developers and architects and now says what the service already does: `/mcp` answers `POST` only; only `list_services`, `describe_service` and `get_graph` take a scope (the dev graph, the main graph or a release branch); the number of calls allowed in a burst follows `MCP_CALLS_PER_MINUTE`; and it names the answers when the endpoint is switched off, when sign-in is switched off and when the header is not `Bearer` ([san-1108](https://github.com/paxel/sanshain-service/issues/255)).
- Docs only: the `sanshain.yaml` reference is rewritten for developers and architects and now says what the five clients already do: `sanshainUrl` is required except in Maven, `ga: false` works only in Maven and Go, `grpc` is accepted for `proto`, strict mode (warnings fail the command) refuses unknown keys, and a retire needs no `file` except in the Rust client ([san-1098](https://github.com/paxel/sanshain-service/issues/245)).
- Docs only: the clients page is rewritten for developers and architects and now says what the five clients already do: each has five commands (provide, require, catalog, compatibility and upgrade, the last needing service 2.20.0); the routes they call include the compatibility report and the upgrade plan; and against a service too old for the origin (the build's links, tickets and note) or for annotations (the project's own labels) they drop those, warn and send the call again ([san-1100](https://github.com/paxel/sanshain-service/issues/247)).
- Docs only: the team walkthrough is rewritten for developers and architects and now says what the service already does: a catalog push sends the `catalog.recorded` event, a require with a release tag, the name of a release branch, is also recorded in the dev graph (the one graph that records every build), and a snapshot can be overwritten only by the user who last provided it; the steps that show written examples rather than recordings say so ([san-1095](https://github.com/paxel/sanshain-service/issues/242)).
- Docs only: the CI integration page is rewritten for developers and architects and now says what the service and clients already do: when two developers provide different snapshots of one version, the second is refused with `snapshot_owned`; the Rust client and the Conan `conanfile.py` helper keep no ETag, so they download every require again; a missing token is answered `403` and an invalid one `401`; and a GA provide needs the releaser role even when nothing changed ([san-1099](https://github.com/paxel/sanshain-service/issues/246)).
- Docs only: the API lifecycle page is rewritten for developers and architects and now says what the service already does: it lists the `snapshot_owned` refusal (a snapshot can be overwritten only by the user who last provided it), says that snapshots are checked for breaking changes too, gives the rules for which origin (build and change links, tickets, note) a version keeps, and says that a maintainer of its Producer can delete a version ([san-1096](https://github.com/paxel/sanshain-service/issues/243)).
- Docs only: the backward compatibility page is rewritten for developers and architects and now says what the service already does: the proposed version is one minor above the highest version of the major, or for a breaking change one major above the highest major of the Producer's API; the 409's `error` holds the first break; the MCP tool `review_spec` puts the report in its `compatibility` field; the parameter checks cover query, header and cookie parameters, and a renamed path parameter counts as a removed path; and a proto field that gains or loses `required` and an rpc that gains or loses `stream` are breaks too ([san-1097](https://github.com/paxel/sanshain-service/issues/244)).
- Docs only: the release graphs page is rewritten for developers and architects and now says what the service already does: a catalog push may also carry a release tag, the name of a release branch, to record into that branch; only `get_graph` takes `at` (the graph as it was at a past moment), deleting a release branch, a Producer or a Consumer removes its history, and renaming or deleting a branch needs `manage_producers` ([san-1107](https://github.com/paxel/sanshain-service/issues/254)).
- The Renovate page is rewritten for developers and architects: it says what `sanshain.yaml` and the Renovate preset (shared Renovate settings to extend) are, names the setting each client has for its config file, if it has one, and says which endpoints the build of a pull request checks ([san-1110](https://github.com/paxel/sanshain-service/issues/257)).
- Docs only: the backup page is rewritten for operators and now says what the chart and the service already do: the backup job and the scale command use the name the chart gives the service, the download needs a `full` token of an account allowed to delete data, and a restore needs the same `SANSHAIN_SECRET_KEY`, or LDAP, OIDC and webhooks stop ([san-1119](https://github.com/paxel/sanshain-service/issues/266)).
- Docs only: the deployment page is rewritten for operators and now says what the chart and the image already do: the examples name 2.25.3, the chart names its data claim `<release>-sanshain-data`, an empty `DATABASE_URL` puts the database outside the volume, and `helm uninstall` deletes the data claim ([san-1113](https://github.com/paxel/sanshain-service/issues/260)).
- Docs only: the webhooks page is rewritten for operators and now says what the service already does: `provide.rejected` also reports `snapshot_owned` (a snapshot sent by someone other than the user who last provided it) and `system_retired` (a system that was retired) and is never sent for a Producer Sanshain does not know yet, `version.published` carries the version annotations, the User-Agent names the running version, and changing only a filter or sending a test writes no audit entry ([san-1118](https://github.com/paxel/sanshain-service/issues/265)).
- Docs only: the configuration page is rewritten for operators and now says what the service already does: the CA directory `EXTRA_CA_CERTS_DIR`, extra certificates the service trusts, also serves OIDC and webhooks; a Dev sign-in mode (no token or password needed) saved in the database starts as Local (Sanshain's own accounts) unless `ALLOW_INSECURE_DEV_MODE=true`; the OpenTelemetry protocol, traces endpoint and compression variables have no effect; an `https` OTLP endpoint always stops the start, and one without a scheme stops it unless `OTEL_EXPORTER_OTLP_INSECURE=true`; and the settings table lists every runtime setting, the settings kept in the database and changed on the admin pages ([san-1114](https://github.com/paxel/sanshain-service/issues/261)).
- The Operator chapter's start page says what Sanshain is for someone who runs it, lists all eleven chapters and says what each is for and who needs it ([san-1112](https://github.com/paxel/sanshain-service/issues/259)).
- Docs only: the operator recipes are rewritten for operators and now say what the service already does: a password change ends only the session it was made in, and the other sessions stay valid until they expire; the audit export holds the newest 1000 entries; `/metrics` answers without sign-in; OpenID Connect sign-in is set up on its own form on the admin page; and a redelivery, sending a webhook delivery again, keeps the attempt count ([san-1123](https://github.com/paxel/sanshain-service/issues/270)).
- Docs only: the administration page is rewritten for operators and now says what the service already does: the admin page opens for an account with an administrative permission, or for a maintainer: an account put in charge of one or more services that publish their API spec here; the Webhooks page and the Provide a Spec page, for uploading a spec by hand, are hidden without their permissions; nuke database deletes every service, version, Product, webhook, token and user except the caller, and keeps the settings, the groups and the audit log; and the list of audit actions is complete ([san-1117](https://github.com/paxel/sanshain-service/issues/264)).
- Docs only: the observability page is rewritten for operators and now says what the service already does: an incoming `traceparent` is not continued; the trace exporter has no TLS; the Requests and Failures figures of the observability page always read 0; debug lines reach the log buffer, the live log on the observability page, only while the matching debug switch on the observability page is on; and the rejection reasons include `snapshot_on_ga` (a snapshot for a version number already released), `message_contract_conflict` (an AsyncAPI message whose schema differs from the one its first publisher registered) and `system_retired` (a spec upload for a retired system) ([san-1120](https://github.com/paxel/sanshain-service/issues/267)).
- Docs only: the troubleshooting page is rewritten for operators and now says what the service already does: a stalled LDAP server at sign-in answers "The sign-in service is unavailable"; `BIND_ADDRESS` takes an IP address and port, so `localhost:3000` is refused; an unreadable spec answers `Failed to parse spec YAML`; and emptying the users table also sets the sign-in mode on the next start only, to the mode `INITIAL_AUTH_MODE` names (such as `local`, `ldap` or `oidc`) or else to Off, where only administrators sign in and the API answers every call from builds and tools with 503 ([san-1121](https://github.com/paxel/sanshain-service/issues/268)).
- Docs only: the roles and permissions page is rewritten for operators and now says what the service already does: every admin route is guarded in one of four ways (signed in, a global permission, a permission for one Producer (a service that publishes its API spec here), a permission for one Product (a named group of systems)), the Product guard also covers the chart push, the upload of a Product's Helm chart, and the releases, holders of `manage_users` issue and revoke tokens for service accounts, and each permission lists everything it allows ([san-1116](https://github.com/paxel/sanshain-service/issues/263)).
- Docs only: the operator walkthrough is rewritten for operators and now says what the service already does: the first start never prints the admin password, only the file that holds it or the name of the variable that sets it; a fresh instance starts in the sign-in mode Off, set on the admin page's Sign-in tab, where only administrators sign in and the API answers every call from builds and tools with 503; a password change keeps the other sessions; the audit export holds the newest 1000 entries; and audit entries carry no diff, no before and after values ([san-1122](https://github.com/paxel/sanshain-service/issues/269)).
- Docs only: the authentication page is rewritten for operators and now says what the service already does: a stalled LDAP server at sign-in answers "The sign-in service is unavailable"; every name in `SANSHAIN_ROOT_USERS` is reserved, so registration refuses it; saving the LDAP admin group, the directory group whose members get the admin role, creates that group in Sanshain once, and later saves leave it unchanged; a Dev sign-in mode saved in the database, the mode that lets anyone in without a token or password, starts as Local, sign-in with Sanshain's own accounts, unless `ALLOW_INSECURE_DEV_MODE=true`; and saving the LDAP or OIDC form sets the StartTLS switch `use_tls` back to `false` and the OIDC scopes back to `openid`, `email` and `profile` ([san-1115](https://github.com/paxel/sanshain-service/issues/262)).

## [2.25.2] - 2026-12-27

### Changed

- Getting started is rewritten for developers and architects: every step says what it gets you, the facts are checked against 2.25.2, and two wrong statements are corrected (the admin page tabs, and what happens when the developer-mode gate is missing) ([san-1090](https://github.com/paxel/sanshain-service/issues/236)).
- Concepts is rewritten for developers and architects: each term is explained where it first stands, each section names the switch, file or page that does the thing, and the claim that nothing in a graph is ever overwritten is corrected (the dev graph forgets after 30 days; the main graph and the branches keep every change with its date) ([san-1091](https://github.com/paxel/sanshain-service/issues/237)).
- The glossary is checked against 2.25.2 and its entries that were out of date are corrected: the MCP tools (eleven, not eight), what a read-only token is refused, who assigns a maintainer, what happens without the developer-mode gate, and that a snapshot is owned by the user who last provided it and checked for breaking changes ([san-1092](https://github.com/paxel/sanshain-service/issues/238)).
- The Start page says what Sanshain is and what each of its four chapters holds, and What's new links the reworked pages ([san-1093](https://github.com/paxel/sanshain-service/issues/239)).

## [2.25.1] - 2026-12-26

### Security
- LDAPS connections, webhook deliveries and the OIDC login offer post-quantum key exchange (X25519MLKEM768) first, on the aws-lc-rs crypto provider instead of ring ([san-1087](https://github.com/paxel/sanshain-service/issues/228)).
- Dependencies updated, among them rustls 0.23.49, serde-saphyr 3, openid 0.26 and the Prometheus metrics crates ([san-1087](https://github.com/paxel/sanshain-service/issues/228)).

## [2.25.0] - 2026-12-25

### Added
- The secret key can be changed by restart: with the old key in `SANSHAIN_SECRET_KEY_OLD` (or `SANSHAIN_SECRET_KEY_OLD_FILE`) beside the new one in `SANSHAIN_SECRET_KEY`, the start reseals every stored secret with the new key ([san-1086](https://github.com/paxel/sanshain-service/issues/225)).

### Fixed
- A retired system can no longer change its system annotations: a provide, require or bundle that would is refused with `409` and `rule: system_retired`, a catalog push stores none and answers `recorded: false`, and a retired Producer's changed AsyncAPI provide gets `system_retired` instead of a subscription conflict ([san-1085](https://github.com/paxel/sanshain-service/issues/224)).
- After a wrong or missing secret key, the admin page's banner stays until every stored secret is entered again, a change of the key no longer loses a secret saved while it runs, webhook deliveries waiting during a change of the key are no longer failed, and a key that does not open the stored secrets is reported as wrong also when no check value is stored ([san-1084](https://github.com/paxel/sanshain-service/issues/223)).

## [2.24.0] - 2026-12-15

### Added
- A setting for patch versions that stay in their release branch and are never merged back: with it on, a patch descends from the version below it in its minor and a `.0` from the `.0` below it, and a provide, the compatibility report and `review_spec` compare a version with its nearest GA ancestor, so trunk's next minor is no longer refused for missing what only a patch added ([san-1072](https://github.com/paxel/sanshain-service/issues/205)).
- The Producer page draws lanes beside a version line, like a git graph: with patch lines on, a minor's patches fork off on a lane of their own and the next minor continues from the `.0` ([san-1073](https://github.com/paxel/sanshain-service/issues/206)).
- Retire system: an administrator retires a dead system by name, both roles, when a branch keeps it from being deleted; it answers calls that change nothing, refuses every change with `409` and rule `system_retired`, and its Consumers get a `Sanshain-Warning` ([san-1075](https://github.com/paxel/sanshain-service/issues/208)).
- Retired systems are out of sight: the dev and main graph leave them out except as a Producer a live Consumer still requires (drawn with a skull and warning-coloured edges), the Producer and Consumer lists hide them until "Show retired", pickers show them faded, and their pages retire and un-retire them ([san-1076](https://github.com/paxel/sanshain-service/issues/209)).

### Changed
- The diff picker on the Producer page starts on the newest version and the version it descends from, which with patch lines on is the `.0` a minor continues from rather than the patch listed below it ([san-1074](https://github.com/paxel/sanshain-service/issues/207)).
- Retiring a protocol with `retired: true` is called Retire API type in the docs and the statistics ([san-1075](https://github.com/paxel/sanshain-service/issues/208)).

### Fixed
- The graph's Timeline button is greyed out in the dev view, which has no timeline, and says so instead of doing nothing ([san-1080](https://github.com/paxel/sanshain-service/issues/213)).
- A list that opens inside a panel of the graph's side column, such as the Focus picker, is shown whole instead of being cut off by the panel ([san-1081](https://github.com/paxel/sanshain-service/issues/214)).
- The domain view's arrows run from the side of a box that faces the target to the facing side of the target, in both directions of the layout, and their heads sit on the target's border at one size ([san-1082](https://github.com/paxel/sanshain-service/issues/215)).

### Security
- With `SANSHAIN_SECRET_KEY` (or `SANSHAIN_SECRET_KEY_FILE`) set, the LDAP bind password, the OIDC client secret and the webhook secrets are stored sealed with AES-256-GCM instead of in clear text; a missing or wrong key stops only directory and OIDC sign-in and webhook deliveries, and the admin page says why ([san-1078](https://github.com/paxel/sanshain-service/issues/211)).
- The secret key is changed on the admin page with the old and the new key, without a restart ([san-1079](https://github.com/paxel/sanshain-service/issues/212)).

## [2.23.0] - 2026-12-12

### Added
- A marker on the graph's timeline names what changed then: one line per Consumer and Producer whose pin moved, per Producer whose current version moved and per Peripheral Resource, at most ten lines; `/admin/trunk/timeline` and `/admin/branches/{name}/timeline` answer each instant with its changes ([san-1067](https://github.com/paxel/sanshain-service/issues/197)).

### Changed
- The graph page keeps its controls in a column of labelled buttons beside the graph, in and out of fullscreen; each opens its panel next to the column, and the Layout panel lists direction, density, Rainbow, Topics and Domain frames with a line on what each does ([san-1068](https://github.com/paxel/sanshain-service/issues/198)).
- The domain view of the graph is a regular feature with its own Domains button (still also `z`), and its arrows are curves like those of the service view ([san-1069](https://github.com/paxel/sanshain-service/issues/199)).
- The documentation uses the window's width: text keeps a reading width of about 90 characters, while tables, code and images fill the column, and a table too wide for it scrolls sideways instead of wrapping each row into many lines ([san-1070](https://github.com/paxel/sanshain-service/issues/200)).
- The client pages and the setup guide name the client releases with the compatibility command: sanshain-maven-plugin 2.9.0, cargo-sanshain 4.4.0, sanshain-go 2.10.0, sanshain 2.11.2 and sanshain-conan 2.9.0 ([san-1066](https://github.com/paxel/sanshain-service/issues/196)).

## [2.22.0] - 2026-12-11

### Added
- `POST /compatibility-report` lists every change of a document that breaks a Consumer of the GA it is compared against, with the level of the change and why the proposal is a minor or a major; a dry run a read-only token may ask ([san-1061](https://github.com/paxel/sanshain-service/issues/190)).
- For OpenAPI the compatibility report proposes, per broken operation, a YAML snippet that keeps the operation deprecated with `x-sanshain-replaced-by` and puts the change on a new versioned path (`/v1/x` to `/v2/x`), so the change ships without a new major ([san-1062](https://github.com/paxel/sanshain-service/issues/191)).
- The MCP tool `review_spec` carries the compatibility report of the document in `compatibility`: every break and, for OpenAPI, the proposals ([san-1063](https://github.com/paxel/sanshain-service/issues/192)).
- A documentation page on backward compatibility: when the check runs, what it compares against, every kind of break per API type and what is not checked ([san-1064](https://github.com/paxel/sanshain-service/issues/193)).
- The 409 of a refused provide names its rule in `rule` (`immutable_ga`, `snapshot_on_ga`, `snapshot_owned`, `breaking_without_major`) ([san-1061](https://github.com/paxel/sanshain-service/issues/190)).

### Changed
- A snapshot provide that breaks the highest GA below it in the same major without a major bump is refused `409 breaking_without_major` with the next major proposed, as a GA provide is; a snapshot line without a GA below is not checked ([san-1060](https://github.com/paxel/sanshain-service/issues/189)).

## [2.21.0] - 2026-12-10

### Added
- A Renovate preset, `renovate/sanshain.json`, moves the version of every `requires` entry in a repository's `sanshain.yaml` to newer GA versions of the Producer's line, one pull request per Producer, linking the diff on the Producers page; its argument is the instance's URL ([san-1058](https://github.com/paxel/sanshain-service/issues/186)).

## [2.20.0] - 2026-12-03

### Added
- A chart push names the release's real version with `version=`, which wins over the chart's own; the version of a Product snapshot can be changed on the release sheet, never onto one that is taken ([san-1045](https://github.com/paxel/sanshain-service/issues/166)).
- The release sheet marks a Pin on a service that is not part of the release ("not in this release", `outside_release`) ([san-1049](https://github.com/paxel/sanshain-service/issues/170)).
- The chart push takes the release's values yaml with the chart (`multipart/form-data`, parts `chart` and `values`); the values belong to that snapshot ([san-1046](https://github.com/paxel/sanshain-service/issues/167)).
- A catalog push takes the build's Sanshain tag (`tag`): its periphery and context land in that sanshain-branch, shown in the release graph, never in the present day ([san-1052](https://github.com/paxel/sanshain-service/issues/173)).
- `x-sanshain-replaced-by: {method, path}` on a deprecated OpenAPI operation names its replacement; the provide refuses one this version does not have, and `review_spec` finds one on an operation that is not deprecated (`replacement_not_deprecated`) ([san-1054](https://github.com/paxel/sanshain-service/issues/175)).
- `POST /upgrade-plan` answers, per require of a `sanshain.yaml`, the newest version none of its endpoints breaks in and the replacements to follow, without recording anything; the clients' `upgrade` command asks it ([san-1055](https://github.com/paxel/sanshain-service/issues/176)).
- The chart paste on the Product page takes the values yaml and the Sanshain tag too ([san-1050](https://github.com/paxel/sanshain-service/issues/171)).

### Changed
- The upgrade proposal (`X-Sanshain-Upgrade`, the Consumer's moves) allows additive changes to the endpoints a Consumer requires and moves a deprecated endpoint to the replacement it names; only a breaking change or a removal stops it ([san-1053](https://github.com/paxel/sanshain-service/issues/174)).

### Fixed
- Only a trunk catalog push writes a system's present-day context (owner, description, links, tags, source) and fills its domain; a build of an old release no longer overwrites them with its old `catalog-info.yaml` ([san-1051](https://github.com/paxel/sanshain-service/issues/172)).
- The release sheet shows each member's latest provide per API type and its latest Pin per Producer, not every version ever seen in the scope ([san-1049](https://github.com/paxel/sanshain-service/issues/170)).
- A chart push with `tag=<sanshain-branch>` reads that Sanshain tag live, so the release sheet shows what is provided and required on the tag, also after the push, instead of `main` ([san-1048](https://github.com/paxel/sanshain-service/issues/169)).
- A Product snapshot and the Product's members leave out the dependencies the release's values switch off: a dependency's `condition`, else its `tags`, decide as in Helm ([san-1047](https://github.com/paxel/sanshain-service/issues/168)).
- An OpenAPI snippet keeps the top-level `security` with the schemes it names, the path's `parameters`, `servers`, `summary`, `description` and `x-` fields, the top-level tags its operation uses, `externalDocs`, the top-level `x-` fields and the schemas a `discriminator.mapping` names; an endpoint protected by a global rule no longer looks unauthenticated to a Consumer. Stored snippets are cut again once on the first start ([san-1044](https://github.com/paxel/sanshain-service/issues/163)).

## [2.19.0] - 2026-11-30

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

## [2.18.0] - 2026-11-28

### Added
- A version shows the git branch it was built from, and where it merges to (`feature/master/login → master`): provides take `git_branch` and `git_target_branch` in the origin, a version keeps the branch it was born on, and the new Branch Names setting reads the target and the kind of branch from the company's naming patterns, with a test field ([san-1029](https://github.com/paxel/sanshain-service/issues/143)).
- The Producer page lists, per version, the endpoints it added, changed, removed or newly deprecated against the highest GA below it, and the spec viewer folds each version open to the same list ([san-1031](https://github.com/paxel/sanshain-service/issues/145)).
- The Consumer page shows per Pin the newer versions on only the endpoints that Consumer requires, and proposes the newest one where all of them keep their shape; the require answer names it in the new header `X-Sanshain-Upgrade` ([san-1031](https://github.com/paxel/sanshain-service/issues/145)).
- A Consumer's `requires` section is versioned: requires send `requires_hash`, and each new hash from a trunk or tag require gets the Consumer's next number with the Pins it holds; the Consumer page shows them in a strip on top, and the Producer page a strip of who pins each version, in main, dev or a sanshain-branch ([san-1032](https://github.com/paxel/sanshain-service/issues/146)).
- Product releases: a Helm pipeline pushes the umbrella `Chart.yaml` (`PUT /products/{name}/chart`, or the paste on the Product page) and each chart version becomes a snapshot with its members' chart versions, a sales name from the `sanshain/sales-name` annotation and the graph scope it is read from; the release sheet shows each member's API versions, require-set version and Pins, marks Pins that do not match what the release ships, exports CSV and prints, and two releases can be compared ([san-1033](https://github.com/paxel/sanshain-service/issues/147)).

### Changed
- A pasted chart with a version also creates its release, and only the highest chart version sets the Product's members; the paste answers the snapshot beside the member lists ([san-1033](https://github.com/paxel/sanshain-service/issues/147)).
- A refused provide from a release, bugfix or hotfix branch, or with a stream tag, is proposed a patch in its own minor (`2.6.0` gives `2.6.1`, not `2.24.0`); the maintenance kinds and an extra maintenance pattern are part of the Branch Names setting ([san-1030](https://github.com/paxel/sanshain-service/issues/144)).
- The statistics time charts band every second week when they count per day, and weeks (of a daily chart and of a range counted per week) start on the first day of the week an admin sets on the General tab, Monday until then (`/admin/settings/week-start`) ([san-1035](https://github.com/paxel/sanshain-service/issues/150)).
- The statistics sankey "Dependencies between domains" draws each domain in its graph colour on both sides, its flows in the colour of their source, and the systems without a domain in grey ([san-1036](https://github.com/paxel/sanshain-service/issues/151)).
- The statistics Catalog tab filters by whether a system has a catalog push (catalog: all, yes or no) beside owner, domain, Product and tag ([san-1037](https://github.com/paxel/sanshain-service/issues/152)).

## [2.17.0] - 2026-11-25

### Added
- A statistics page on Reports, with one tab per topic, one time range for the page (30 days, 90 days, 12 months or from–to) carried in the shareable URL, and CSV, SVG, PNG and Print on every panel; it needs the new `view_statistics` permission, held by `admin` and the new role `report_viewer` ([san-1021](https://github.com/paxel/sanshain-service/issues/134)).
- Statistics, Landscape tab: counts and member lists of Producers, Consumers, Products, domains, Backstage tags and Peripheral Resources, systems active in the range against systems on main, the API type mix, a sankey of the dependencies between domains, and the External Producers ([san-1022](https://github.com/paxel/sanshain-service/issues/135)).
- Statistics, Activity tab: provides, requires and catalog pushes over time and per owner (the system's Backstage owner, never a person), the busiest systems, and refused provides over time ([san-1023](https://github.com/paxel/sanshain-service/issues/136)).
- Statistics, Versions and releases tab: versions created over time as GA or snapshot, promotions, versions per Producer, retired API families, Outdated and Snapshot-pinned Consumers, and deprecated endpoints still required ([san-1024](https://github.com/paxel/sanshain-service/issues/137)).
- Statistics, Tags and branches tab: the sanshain-branches with their cut date and member versions, and the builds per stream (dev, trunk, tag) over time and per tag ([san-1025](https://github.com/paxel/sanshain-service/issues/138)).
- Statistics, Users and access tab: users per role, users waiting for approval, groups by source, API tokens by scope and the sign-in mode, as counts without names ([san-1026](https://github.com/paxel/sanshain-service/issues/139)).
- Statistics, Catalog tab: documentation of the data, a sheet per system with what it provides (with the Origin of the latest version), what it consumes, who consumes it, its owner, domain, Products, tags, links and Annotations; filters by owner, domain, Product and tag, Print for one sheet and Print all filtered, one sheet per page ([san-1027](https://github.com/paxel/sanshain-service/issues/140)).

### Changed
- The Reports page and its nav link need `view_statistics`; signed-in users without it no longer see them ([san-1021](https://github.com/paxel/sanshain-service/issues/134)).
- The Producer isolation report and the full dependency report are Landscape panels of the statistics page, sortable, the dependencies filterable and exported as CSV, instead of Markdown tables in a viewer; `/report`, `/report/markdown` and `/report/isolation` are unchanged ([san-1028](https://github.com/paxel/sanshain-service/issues/141)).
- The version a `409` proposes is one minor above the highest version of the same major, or the highest major plus one for a breaking change; a patch is no longer proposed ([san-1020](https://github.com/paxel/sanshain-service/issues/133)).
- Dependencies brought up to date: the graph page loads Mermaid 12.3.0 and dagre 3.1.3, and the service uuid 1.29.2, rustls-pki-types 1.16.0 and flate2 1.1.11 ([san-1019](https://github.com/paxel/sanshain-service/issues/132)).

## [2.16.0] - 2026-11-25

### Added
- A Remove button on a Producer group of the Consumer page removes every dependency of that Consumer on that Producer, in the dev and the main graph ([san-1018](https://github.com/paxel/sanshain-service/issues/129)).

### Changed
- A trunk require or bundle replaces the Consumer's other dependencies on that Producer and API type: an endpoint the Consumer stopped requiring, or an old Pin, leaves the main and the dev graph with the next trunk build instead of after 90 or 30 days ([san-1018](https://github.com/paxel/sanshain-service/issues/129)).
- An AsyncAPI provide with `subscribe` or `receive` operations no longer logs the warning "Skipping N SUB operation(s)"; those operations are harvested and reported in the provide response ([san-1017](https://github.com/paxel/sanshain-service/issues/128)).

## [2.15.0] - 2026-11-23

### Added
- A version diff on the Producers page has its own URL: the address bar names it once it is shown, and a link to a version that no longer exists says so ([san-1014](https://github.com/paxel/sanshain-service/issues/121)).

### Changed
- The complete example on the sanshain.yaml page shows `autoGa: false` and what `true` does ([san-1015](https://github.com/paxel/sanshain-service/issues/122)).
- The client pages list their options as one block per option, with environment variable, sanshain.yaml field, default and version beneath the name, instead of a six-column table ([san-1016](https://github.com/paxel/sanshain-service/issues/123)).

### Security
- Updated `cookie` to 0.18.3 (RUSTSEC-2026-0594, private cookie nonces can repeat in processes that fork) and `url` to 2.5.9 (RUSTSEC-2026-0592, stack overflow in `Url::origin()` on nested `blob:` URLs).

## [2.14.0] - 2026-11-21

### Added
- The release on GitHub carries a signed build provenance attestation for the binaries `sanshain-linux-x86_64` and `sanshain-linux-aarch64` and for the source SBOM, with its Sigstore bundle as `sanshain-service-<tag>-provenance.sigstore.json`; `gh attestation verify sanshain-linux-x86_64 -R paxel/sanshain-service --signer-repo paxel/gates` checks a download. The image holds those attested binaries; its cosign signature and SBOM attestation are as before ([san-1008](https://github.com/paxel/sanshain-service/issues/112)).

### Changed
- The client pages, the client table and the setup answers of the MCP tools name the current client releases: sanshain-maven-plugin 2.5.1, cargo-sanshain 4.0.1, sanshain-go 2.6.1 (Go 1.26 or later), sanshain 2.7.1 (Node 22.12 or later, also for the GitHub Action) and sanshain-conan 2.5.1 ([san-1010](https://github.com/paxel/sanshain-service/issues/114)).
- The graph's Compact density moves each lower rank less far along, so the edges keep Normal's slope; Dense centres every rank instead of moving it along.
- In the main and branch views of the graph, the Periphery switch is greyed out and says why when the view has no peripheral resources (only catalog pushes from trunk builds reach main).

### Fixed
- The Copy Markdown and Download buttons of the report viewer work again ([san-1003](https://github.com/paxel/sanshain-service/issues/107)).

## [2.13.0] - 2026-11-11

### Added
- The graph's timeline shows the last 3 months by default; its start and end are UTC days you can change, and the slider spaces the changes by time.
- Graph links carry the view, the sanshain-branch, the timeline range and instant, the display switches, the direction and the graph mode, so a link shows the same graph to whoever opens it.
- `GET /admin/trunk/timeline` and `GET /admin/branches/{name}/timeline` accept optional `from` and `to`.
- A Domains switch on the graph writes the domain onto each node instead of grouping the services in frames, so the layout can arrange them freely.
- Dense, a third density step after Compact, packs the graph's nodes and domain frames tightly for small monitors.
- Single-key shortcuts on the graph page for its switches, the legend, fitting the view and stepping the timeline; `?` lists them.
- A fullscreen graph (`f`) for small monitors and screen sharing: the graph fills the window or the screen, with its controls in an icon column, the timeline as a bar and the legend as a panel.
- Experimental: `z` on the graph page collapses the graph onto its domains, with pin counts and warning colours between them; the focus field takes `domain:<name>`.
- Clear system information on a Producer's or Consumer's page (`DELETE /admin/systems/{name}/information`, an admin or the Producer's maintainer): removes the catalog context and the system annotations and closes the current periphery; the timeline and sanshain-branch copies keep theirs, and the next build sets everything again.
- Annotations: a build can send project-declared entries from `sanshain.yaml` (`annotations` on provide, require, require-bundle and catalog push), stored with the provided version (`scope: version`) or once per system (`scope: system`), and answered with the version listings, the Producer and Consumer data, the graph report, MCP `describe_service` and the `version.published` webhook. The version row, the graph's node panel and the Producer and Consumer pages show them, a value starting with `http(s)://` as a link labelled by the name.
- MCP `review_spec` checks a spec before it is provided: the provide's validation and version rules against the stored line as a dry run (GA by default, no releaser role needed, nothing stored), and the findings that matter in Sanshain: absolute server URLs, AsyncAPI messages without a name, endpoints removed without a deprecation in the previous GA, endpoints without a summary, a proto without its version marker.
- MCP `setup_guide` answers, for a system's role, build tool and CI, the client with its install line and build-file snippet, the commands, the build's token and where it goes, the variables and a `sanshain.yaml` skeleton, as structured facts.
- MCP `draft_sanshain_yaml` writes a system's `sanshain.yaml` (provides, requires, catalog info, `autoGa`, annotations) from the names and pins an assistant looked up, and answers the instance address and the environment the build needs; it changes nothing.
- Products (ADR-0011): named envelopes of systems on a new Products page, kept by Product Maintainers (users or groups, also directory groups) who pick known systems or paste the Helm umbrella `Chart.yaml` (each dependency's `alias`, else `name`; unknown names skipped and reported, members added by hand kept), each member shown with its roles or as "not in Sanshain", and a `product:<name>` graph focus; a Product grants no power over its members (routes under `/admin/products`, all audited).
- The site documents each of the five clients on a page of its own (Maven, Rust, Go, JavaScript with the GitHub Action, Conan): install, every option with the client version it arrived in, the precedence, caching, strict mode and best effort, the failure modes and CI recipes; the client READMEs now point there.

### Changed
- Each domain frame in the graph has a color of its own, with a solid border and a larger, darker name.
- The Admin link in the navigation shows only to those who may open the admin dashboard, on every page.

### Fixed
- Picking a sanshain-branch whose graph then fails to draw says so, and the branch selector returns to the view shown, instead of failing silently.
- Panning the graph no longer slows down the page after many redraws.
- A trunk provide of a new version now shows as a marker on the main graph's timeline, also without a trunk require.
- An AsyncAPI message given as a local `$ref` (`#/components/messages/…`, also inside `oneOf`) now registers its message contract on a GA provide and is harvested as a subscription; before, only messages written inline counted.
- The GitHub Actions examples of the site name the JavaScript client's Action as `paxel/sanshain-js@summer`; the `@main` they named does not exist, so the step failed to resolve.
- The Developer track's start page counts its nine chapters; it said seven.

### Security
- The graph page shows a failed load's error message as text: a message quoting what the server sent could put markup into the page.
- The graph's edge panel escapes quotes in endpoint paths, so a path from a provided spec can no longer end the tooltip attribute it is placed in and add attributes of its own.
- The first start no longer prints the initial admin's password: one set in `INITIAL_ADMIN_PASSWORD` is never shown, and a generated one is written to `initial-admin-password` next to the SQLite database (`/data` in the image and with PostgreSQL), readable by the service user only, and deleted after the first password change. A file that cannot be written stops the start.
- The image no longer installs Alpine's `sqlite-libs`: the binary carries its own SQLite, so the unused library only added scanner findings.
- Updated `rmcp` to 3.9.0 (RUSTSEC-2026-0462, unbounded response bodies in its Streamable HTTP clients; Sanshain builds only the MCP server, so the affected client transports were never compiled in).
- `cargo audit` ignores RUSTSEC-2026-0459 (CVE-2026-119375 in the SQLite that `libsqlite3-sys` 0.37 bundles: uninitialized memory returned when a database is opened together with a crafted `-wal` file): the fix needs `libsqlite3-sys` 0.39, which no released `sqlx` accepts yet, and the attack needs Sanshain to open database files someone else wrote, while it opens only its own; the ignore goes with the first `sqlx` release that takes the fix.

## [2.12.0] - 2026-11-04

### Breaking Changes
- The Docker image runs as the user `sanshain` (UID and GID 1000, as on Kubernetes) instead of root. A `/data` volume created by an earlier release belongs to root and has to be handed over once: `docker run --rm -v sanshain-data:/data alpine:3.24 chown -R 1000:1000 /data`.
- The OIDC login refuses a provider that serves its key set (`jwks_uri`) over plain http; serve it over https, with `EXTRA_CA_CERTS_DIR` for a private CA.

### Added
- A refused sign-in is logged as a warning and recorded in the audit log as a rejection (`SIGN_IN_REFUSED`), with the typed name masked (`t***m@company.com`) and the reason: wrong password, not approved, administrators only, no directory entry found by the user filter, or the account status Active Directory reports (locked, disabled, password or account expired, outside the allowed hours).
- The login page says when a directory account is locked or the directory is unavailable. **Detailed sign-in errors** on the Sign-in tab (`POST /admin/auth-config/detailed-errors`) make it name every reason for 15 minutes, then turn themselves off.

### Changed
- The Helm chart requests 256Mi and limits the pod's local disk to 1Gi of ephemeral storage by default; an install without persistence keeps its database there and may need a higher `resources.limits.ephemeral-storage`.
- Built with Rust 1.99.1 and the current major versions of its libraries: sqlx 0.9, reqwest 0.13, tower-http 0.7, argon2 0.6, askama 0.16, OpenTelemetry 0.33 with tracing-opentelemetry 0.34, rmcp 3.7, sysinfo 0.39 and base64 0.23, with SQLite 3.51 built in instead of 3.46. The OIDC login moved from `openidconnect` to `openid` 0.25 and YAML from `serde_yaml_ng` to `serde-saphyr` 2; every other dependency is on its newest compatible release. Only `testcontainers`, used by the tests alone, waits for an upstream release.
- The Docker image is based on Alpine 3.24 instead of 3.21, which reaches its end of support in November 2026.
- The SQLite backup CronJob downloads with curl 8.23.0 instead of 8.11.1.
- The release image is signed with cosign 3 in the Sigstore bundle format; verify it with cosign 3, or with cosign 2.6 and `--new-bundle-format`.
- The PostgreSQL backup CronJob runs `pg_dump` 18 instead of 17, so it also backs up a PostgreSQL 18 database; restore its dumps with `pg_restore` 18.
- OpenTelemetry exports retry a failed send up to 3 times with backoff instead of dropping the batch at once.
- Webhook deliveries and the OIDC login trust the platform's certificate authorities plus `EXTRA_CA_CERTS_DIR`, like LDAPS, instead of a root list built into the binary.
- Endpoint snippets and required specs are written in a slightly different YAML style (double quotes, quoted version strings, long single-line texts folded with `>`); their content is unchanged. An unchanged re-provide stays a no-op, a GA re-provide is not refused, and the first re-provide of a snapshot that changes anything counts all its endpoints as updated once; a Consumer that commits a required spec sees a one-time text diff.
- Spec documents nested deeper than 64 levels are refused; the limit was 128.
- Static files carry an `ETag` and answer `If-None-Match` with `304 Not Modified`; a file path with a trailing slash returns `404 Not Found`.

### Fixed
- **Test Connection** with the saved bind password shown as `****` binds with the saved password instead of the literal `****`, as long as every other field is as saved; with any field changed it asks for the bind password again.
- The Docker image's health check no longer reports the container unhealthy where `localhost` resolves to IPv6 first; it asks `127.0.0.1`, where the service listens.

### Security
- The Helm chart no longer mounts the service account's Kubernetes API token into the pod, which Sanshain never uses; `serviceAccount.automount: true` mounts it again.
- Saving the LDAP settings with the bind password shown as `****` keeps the saved password only while every other field is as saved; with any field changed it asks for the bind password again, so the saved password can no longer be sent to another server.
- YAML is read and written by `serde-saphyr`, which is pure Rust without `unsafe` code, instead of `serde_yaml_ng` on the unmaintained `unsafe-libyaml` (RUSTSEC-2024-0449).
- `rsa` (RUSTSEC-2023-0071, Marvin attack) and `crypto-bigint` 0.5 (RUSTSEC-2026-0387) are no longer part of the build: the OIDC login verifies ID tokens with `openid` on `ring`, and `cargo audit` runs without exceptions.
- The page templates no longer pull in `basic-toml`, which was unmaintained (RUSTSEC-2026-0374).

## [2.11.0] - 2026-10-24

### Added
- Producers can be marked **external**: a provide on the admin page marks a new Producer, a switch in the admin list corrects it, and the graph draws it light grey.
- Directory groups are found by searching LDAP for part of their name, in Groups and in the Maintainers picker.
- People get an initials avatar, and optionally their Gravatar picture behind a **Gravatar pictures** switch that is off by default, from their directory address or one they choose on the account page.
- People have a **display name**, taken from LDAP or OIDC, set by local users themselves and by user managers for service accounts.
- The admin user list tags each account as **service account**, **local**, **LDAP**, **OIDC** or **unknown**.
- The landing page is a dashboard of counts and provides per day, with the 10 latest provides for signed-in users.

### Changed
- The admin page is split into the tabs **General**, **Sign-in** and **Users**.
- One picker for services, users and groups applies a choice at once, and ticks and unticks multiple choices without an accept step.
- The admin user list shows the accounts waiting for approval, and finds the others by search and chips.
- **Change Password** is offered only after a sign-in with a Sanshain password.
- Signing in lands on the dashboard instead of the account page.
- The graph's **Periphery** switch is remembered in the browser.

### Fixed
- An LDAP user signing in with both short name and e-mail address keeps one account, named by the new **Username attribute**, and existing duplicates are merged at the next sign-in.
- A version's **build** link is shown only when it came from the trunk build, so it no longer points to a deleted branch build.
- An endpoint's summary on a Producer's page sits under its path.

### Security
- Updated `ctutils` to 0.4.5 (RUSTSEC-2026-0385), `tokio` to 1.54.1 (RUSTSEC-2026-0386, unsound `AsyncFd` constructors that Sanshain does not call) and `chacha20` to 0.10.2 (0.10.0 was yanked).
- `cargo audit` ignores RUSTSEC-2026-0387 (timing variability in `crypto-bigint` 0.5.5): it comes in through `openidconnect` 4.0.1, whose newest release still needs it, and Sanshain uses it only to verify the OIDC provider's ID token signatures with a public key, so no secret can leak; the ignore goes once `openidconnect` moves on ([#74](https://github.com/paxel/sanshain-service/issues/74)).
- `cargo audit` still ignores RUSTSEC-2023-0071 (Marvin attack in `rsa`): no fix exists, and `rsa` comes in through `openidconnect`, which only verifies RS256 ID token signatures with the provider's public key, while the attack needs RSA decryption with a private key that Sanshain does not have.
- Two dependencies are unmaintained without a known vulnerability: `unsafe-libyaml` (RUSTSEC-2024-0449), which parses every received spec through `serde_yaml_ng`, and `basic-toml` (RUSTSEC-2026-0374), used only at build time by the page templates; replacing them is part of [#74](https://github.com/paxel/sanshain-service/issues/74).

## [2.10.0] - 2026-10-23

### Added
- **Off** is maintenance with a way in: the API answers 503, and only holders of `manage_auth_config` sign in, through the mode Off interrupted (LDAP or OIDC) or a local password. Everyone else is refused with the reason, and their open sessions pause until Off ends.
- `INITIAL_AUTH_MODE` (Helm: `config.initialAuthMode`) picks the auth mode of the very first start.
- A Registration switch for Local mode, next to Auto-acknowledge; registering answers whether the account can sign in at once.
- An OIDC form and mode on the admin page.
- Service accounts for automation: an administrator creates one (e.g. `jenkins`) without a password, and every holder of `manage_users` issues, sees and revokes its API tokens on the account page, each marked with who issued it.
- A **Structure** view in the spec viewer, next to the YAML and the patch: an OpenAPI or AsyncAPI version as a foldable tree of endpoints with their parameters, request body, responses or messages, every `$ref` opened in place, `allOf` merged (each member naming the part it came from), `oneOf`/`anyOf` as variants with the discriminator, and per member its type, required and other flags, description, default, example, allowed values and constraints. Every node names the version that last changed it, and a folded node says when something below it changed later. Each body has a copyable JSON example, the spec's own or one built from the schema. The choice between YAML and Structure is remembered in the browser.
- A filter over the endpoints of a Producer's version and of a Consumer: every word typed matches the path, the method or the summary, chips narrow to used, unused or deprecated endpoints (only deprecated for a Consumer), and the filter stays in the address so Back and shared links keep it. A Consumer's endpoints now show their summaries.
- The MCP tool `endpoint_structure` answers the same tree for one endpoint, with `with_examples` for a ready JSON body per request and response.

### Changed
- **Self-registration is closed after this update**: Local mode has a Registration switch, off by default, also on instances updated from 2.9.
- A Producer's version lists its endpoints by path, then method, instead of in the order the store happened to return them.
- A fresh instance starts in Off, where only the admin signs in and picks the mode, instead of in Local with open registration.
- An instance whose stored mode is Dev but whose server runs without `ALLOW_INSECURE_DEV_MODE` is switched to Local on startup, which is how it has been working.
- Dev mode opens provide, require, catalog and MCP only: the admin pages need a signed-in administrator, and only administrators sign in. On a server without `ALLOW_INSECURE_DEV_MODE` the Dev option is greyed out and switching to it is refused instead of silently doing nothing.
- Rainbow colours the graph by position, so the callers in view get colours as far apart as possible instead of mostly blue-greens, and it colours the catalog's dependsOn lines too.
- The sign-in page shows the Register tab only while registration is open, does not promise a wait when new accounts are acknowledged automatically, shows the SSO button only while OIDC is the mode, and says when only administrators can sign in.
- The Helm chart and the Kubernetes manifests run Sanshain as a StatefulSet with one replica instead of a Deployment, so an upgrade stops the old pod before the new one opens the same data volume; the data claim keeps its name.

### Removed
- The Helm chart's `replicaCount` and `autoscaling` values and its HorizontalPodAutoscaler: Sanshain runs as exactly one instance, also on PostgreSQL, and the chart refuses to render when either value is set.
- The browser's hidden WebSocket mode for live updates (the `sanshain_use_ws` switch in local storage), which sent the session token in the URL and was always refused; the pages use the update stream with the `Authorization` header. `/api/ws/updates` stays for clients that send the header.

### Fixed
- Domain frames in the graph no longer overlap: each domain's nodes are laid out as a block of their own.
- The graph's Topics switch draws the channels a producer publishes that nobody requires yet.
- Under LDAP, a local password is checked before the directory, so a user whose local and directory accounts share a name no longer locks their directory account by typing the local password.

### Security
- `SANSHAIN_DEV_MODE` no longer opens the API: with `ALLOW_INSECURE_DEV_MODE` set it made provide, require, catalog and MCP tokenless whatever the auth mode was, while the admin page showed Local, LDAP or OIDC. Dev mode is the Dev auth mode only; a server that still sets the variable logs that it is ignored.
- The `dev_user` account that dev mode creates no longer has a password: it carried a fixed one written in the source and signed in as an admin on any instance that had ever been in dev mode. An existing `dev_user` is locked on startup.

## [2.9.0] - 2026-10-21

### Added
- The start page links the documentation of the running release (`https://paxel.github.io/sanshain-service/v<version>/`).
- `sanshain_background_job_failures_total{job}` counts every failed run of a periodic job (snapshot, dependency, trunk, credential and webhook cleanup, webhook delivery), so monitoring can alert on a job that fails every run instead of an unread WARN line.
- A **Ticket Links** setting on the admin page: a URL template with `{id}` (`https://jira.acme.corp/browse/{id}`) turns the ticket ids of a version's origin into links on the version row, in the diff header and the blame; unset shows them as plain text.
- A provide may say why: `build_url`, `change_url` (the pull or merge request), `tickets` (ids) and `note` (one line) are stored with the version as its origin. The latest provide that carries any of them wins; a no-op re-provide of identical bytes only fills an empty one. Shown on the version row, in the diff header and every blame block, answered by the MCP (`describe_service`, `diff_versions`, `blame`) and carried by the `version.published` webhook.
- A **Topics** graph switch beside Compact and Rainbow: every AsyncAPI channel becomes a node between its publishers and subscribers in place of the direct messaging arrows, a channel nobody publishes stands as a dashed topic, and the topic's panel lists who publishes and who subscribes. Remembered in the browser like the other switches.
- A `component:` ref in the Component's `dependsOn` that names no Producer and no Consumer is drawn as a dashed missing component with an edge from the depending system (legend entry, panel naming who declared it); a ref with a Sanshain pendant stays ignored, so the moment that system provides or requires, the `require` edges take over (ADR-0010).
- The catalog push keeps the Component's `metadata.tags`: chips with the catalog context on the node panel and the Producer and Consumer pages, `tags` in the MCP `describe_service` answer, and `tag:<name>` in the graph's focus box narrows the drawing to the tagged systems and their neighbours.
- The catalog push reads the Component's `spec.system`: its name fills the Producer's domain, the cluster the graph draws, when no domain is set; a domain an administrator typed stays (ADR-0010).
- Endpoints carry the one line their Producer wrote about them: an OpenAPI operation's `summary` (or the first sentence of its `description`), an AsyncAPI operation, message or channel summary, or the comment above a proto `rpc`. The Producer page shows it under each endpoint, and the MCP `find_endpoint` hits and `describe_service` endpoints carry it as `summary`, so an assistant answers "what is this for" without fetching the spec. Proto snippets now keep the comment block above their `rpc`.

### Security
- `rustls-webpki` 0.103.16 and `webpki-roots` 1.0.10, closing RUSTSEC-2026-0382 (distrusted intermediates accepted) and RUSTSEC-2026-0381 (distrusted emSign intermediates in the bundled roots).

### Fixed
- Live updates in the browser never connected: the page opened the update stream with the session token in the URL, which the server refuses, so every page drew a `403` and retried it. The stream now authenticates with the `Authorization` header, and the token no longer appears in URLs or proxy logs.
- A control the caller may not use is greyed out with a tooltip naming the permission it needs, instead of a live button that answers `403`: version Delete and Promote, the graph's Create branch, the admin page's settings, cleanups, users, groups, maintainers, Producers and Consumers, the audit export. A maintainer grant on a Producer counts for its buttons.
- A greyed-out setting shows its real value: auto-acknowledge, the snapshot, dependency and trunk ages, the cache size and the ticket template are readable by everyone signed in (`GET /admin/instance-settings`); the authentication configuration, the webhook allow-list, the database, users, groups and maintainers say whose they are instead of showing an empty or wrong value. Pages no longer request what the caller may not read, which removes the bursts of `Forbidden` in the log (the audit panel asked every five seconds).
- An expired session or API token stopped working only at the end of its expiry day (UTC), not at its expiry time: the check compared the stored `…T…` timestamp with a `… …` one as text. Sessions on SQLite and API tokens on both databases were affected; both now compare instants.
- On PostgreSQL the hourly credential cleanup failed every run (`operator does not exist: timestamp without time zone < text`) and removed no expired session or API token; it now cleans both, and a failure on one no longer skips the other.

### Changed
- The Observability page's log lines show the date and time in the reader's time zone instead of a bare UTC time of day, so a line from yesterday no longer reads like one from today; the Rust module moves to a hover title. Copied lines keep the exact UTC instant and the module.
- Saving the auth config or testing the connection refuses an LDAP server URL that is not `ldap://host[:port]` or `ldaps://host[:port]` with `400`, naming the expected form. A typo like `ldap:/dc01:636` (one slash) used to be stored and then fail as an unexplained "connection refused".
- Every client and server error in the log names the request and the caller: `Client error: Forbidden (POST /admin/settings/cache, user dev-1)` instead of a bare `Client error: Forbidden`. The query string and any credential stay out of the line.
- Graph panels open after the mouse has rested on a node or edge for two seconds instead of at once, so a cursor crossing the graph no longer pops panels along its way; once a panel is open, moving onto a neighbour switches it at once, and clicking an `(unrequired)` chip opens its panel immediately as before.
- A snapshot can only be changed by the user who last provided it. Different content from anyone else is refused `409` (`snapshot_owned`) naming the provider and proposing the next free minor, so two developers who picked the same number no longer break each other's Consumer builds; identical bytes from anyone (CI rebuilding an already provided commit) stay a no-op, and an administrator deletes the snapshot to free the number.

## [2.8.0] - 2026-10-20

### Added
- **Test Connection** appends a network diagnosis when the directory could not be reached: the addresses the name resolves to, the container's resolvers, and per address an ICMP echo, the kernel's route lookup and a TCP probe of the port (`diagnostics` in the `400` body, shown under the message on the admin page). On Kubernetes the echo line says when unprivileged ping is not permitted in the pod.
- The documentation site keeps every release: the version chip in the header is a menu that opens the same chapter in any release since 2.6.1 (under `/vX.Y.Z/`, the latest also at the root), pages of an older release carry a pointer to the latest one, and the changelog link of a release points at that release's notes.
- Two graph switches next to the direction toggle: **Compact** tightens the gaps between nodes and ranks for a graph that has outgrown the screen, **Rainbow** gives the plain arrows one colour per Consumer so they can be told apart where they cross; circular, missing, outdated and stale edges keep their warning colours. Both and the direction are remembered in the browser.

### Changed
- The `(unrequired)` box, and islands that find no room inside the graph, sit beside a graph that is taller than wide and below one that is wider than tall, instead of always at the end of the flow, so the drawing squares up rather than growing longer.
- An LDAP server that cannot be reached is explained in plain words with where to look: name not resolved, no route from this container, network unreachable, port closed, or no answer within 5 s, instead of the kernel's `No route to host (os error 113)` alone. TLS failures name the cause the same way (untrusted certificate with the `EXTRA_CA_CERTS_DIR` hint, wrong hostname, expired, plain port behind `ldaps://`, refused handshake).

## [2.7.0] - 2026-10-19

### Changed
- `maintenance.yaml` declares the permission and scope of every administrative operation (`x-permission`, `x-scope`, `x-api-tokens`) and `api.yaml` the token rule of every operation (`x-auth`, with a declared bearer security scheme); a build-time test keeps them equal to the router's guards, and the documentation site reads them instead of the prose.
- `api.yaml` documents the routes an API token could already reach but the contract did not list: `/report`, `/report/markdown`, `/report/isolation`, `/endpoint-versions`, `/api/sse/updates`, `/api/ws/updates` and the session-only `/api/audit/timeline`, with their schemas; the REST reference shows them.
- `api.yaml` carries a recorded example for every request body and answer of the Producer and Consumer API (the 409 with `proposed_version`, the read-only refusal, a require snippet, the report, the history, a token), taken from a live 2.6.1 instance; the REST reference shows them instead of placeholders.

### Fixed
- The container image upgrades Alpine's base packages at build time, so a release picks up OpenSSL and zlib security fixes published after the base image; the weekly scan had flagged the v2.6.1 image for `libssl3`/`libcrypto3` 3.3.7-r1 and `zlib` 1.3.2-r0.

## [2.6.1] - 2026-10-19

### Added
- A documentation site with search, index and light and dark themes, built with `just site` and published to GitHub Pages on every release; the Markdown guides moved into it, re-checked against this release, and were deleted. Its REST and maintenance references are generated from the two contracts at every build, so they cannot drift; the arc42 architecture view is generated from the whiteboxed export the same way, every box but the User a link; two recorded walkthroughs (a team's story and an operator's story) show the real answers of this release step by step, re-recordable with `just record-walkthroughs`.

### Fixed
- `CLEANUP_INTERVAL_SECS=0` is refused at startup with a message naming the variable, instead of crashing the service right after it logged its start.
- The Helm chart and the Kustomize manifests no longer set `PROMETHEUS_ENDPOINT` and `LOGIN_SESSION_DURATION_HOURS`, two variables the service never read.
- `autoscaling.enabled` in the Helm chart now renders a HorizontalPodAutoscaler from `minReplicas`, `maxReplicas` and the CPU and memory targets; before, those values existed but no autoscaler was created.
- The Helm chart gained `extraEnv` for every variable its ConfigMap does not render (`PUBLIC_BASE_URL`, the webhook, MCP, OTEL and LDAP timeout settings and more), as `name`/`value` or `valueFrom` entries.
- The startup log line for a claimed `SANSHAIN_ROOT_USERS` name no longer tells the operator to reset a password that does not exist; it says the placeholder is taken over by the first LDAP or OIDC login under that name.
- `maintenance.yaml` documents `201` for granting a role, which is what the route has always answered; the generated reference follows.
- The first-start message names the admin page under `PUBLIC_BASE_URL` (or the bind address) instead of a hardcoded `http://localhost:3000/admin.html`.
- A default Helm or Kustomize install no longer creates the initial admin with an empty password: an empty `INITIAL_ADMIN_PASSWORD` or `DATABASE_URL` counts as unset (random password, SQLite default), the charts render the two Secret keys only when set, and login refuses an empty password outright.

## [2.6.0] - 2026-10-18

### Added
- Webhooks: Sanshain emits signed events (`version.published`, `provide.rejected`, `version.deprecated`, `dependency.recorded`, `branch.cut`, `catalog.recorded`) as a `POST` to registered hooks — global hooks with event-type and Producer-glob filters on the admin page, a Producer's or Consumer's own hooks on its page (a Consumer's hooks follow its require graph). The body is the JSON envelope or a ready-made Slack or Teams message, signed with HMAC-SHA256 (`Sanshain-Signature`) under a secret shown once; events are written to an outbox with the fact they describe and delivered by a worker with exponential backoff for 24 hours, with a delivery log, pause/resume, redeliver, test events and secret rotation. Receivers must be on an admin-managed allow-list of hosts (`/admin/settings/webhook-allowed-hosts`); `WEBHOOKS_ENABLED`, `WEBHOOK_WORKER_INTERVAL_SECS`, `WEBHOOK_DELIVERY_TIMEOUT_SECS` and `PUBLIC_BASE_URL` configure it, `sanshain_webhook_deliveries_total` and `sanshain_webhook_outbox_pending` watch it. See [Webhooks](https://paxel.github.io/sanshain-service/operator/webhooks.html) and ADR-0009.
- The catalog push also records the system's owner, description, source location and links from its Backstage `catalog-info.yaml`; the graph's node panel, the Producer and Consumer pages (`GET /admin/producers/{name}`, `GET /admin/consumers/{name}`), `/report` (`systems`), the graph scope payload and the MCP `describe_service` tool show them, and a push with unchanged content changes nothing.
- On SQLite, admins can download a consistent snapshot of the database while the service runs (`GET /admin/backup/sqlite`, also a button on the admin page), the Helm chart renders an optional backup CronJob for SQLite or `pg_dump`, and the deployment guide documents backup and restore for both engines.
- Every release ships CycloneDX SBOMs (as release assets and as a cosign attestation on the image), the image is signed keyless with cosign, and the weekly security run scans the released image with grype; the deployment guide explains how to verify a release.

### Changed
- Every in-memory data cache now expires its entries after 10 s, so on a multi-replica PostgreSQL install a provide handled by one replica is visible on the others within 10 s instead of until memory pressure evicts the old entry; a single replica behaves as before. See the Scaling section of the deployment guide for the session-affinity recommendation.
- The container image now trusts public certificate authorities, so `ldaps://` against a publicly signed directory works without a certificate mount; private CAs still go through `EXTRA_CA_CERTS_DIR`.

### Fixed
- An LDAP directory that accepts the connection and never answers (typically `ldaps://` on the plain port or StartTLS on the TLS port) now fails within 10 s with a message that names the URL and the likely port/scheme mismatch, instead of hanging until the ingress answers "Bad Gateway"; `LDAP_OPERATION_TIMEOUT_SECS` overrides the limit.

## [2.5.0] - 2026-10-17

### Added
- API tokens have a scope: `full` (as before) or `read_only`, chosen with a "Read-only (for AI / MCP clients)" checkbox when the token is created and immutable afterwards. A read-only token may read reports, versions and the update streams but is refused with `403` on every route that changes the catalog (provide, retire, require, catalog push).
- The account page shows each token's scope and when it last authenticated a request.
- An MCP endpoint at `/mcp` (Streamable HTTP, stateless) for AI clients, authenticated with an API token of either scope; `MCP_ENABLED`, `MCP_CALLS_PER_MINUTE` and `MCP_MAX_RESULT_BYTES` configure it, and `sanshain_mcp_tool_calls_total` / `sanshain_mcp_result_bytes_total` count its tool calls.
- Seven read-only MCP tools over the catalog: `list_services`, `describe_service`, `find_endpoint` (a new endpoint search by path, channel or method name), `get_spec` (with line paging), `get_graph`, `diff_versions` and `blame`; answers too large for the size budget come back as a summary with a hint.

### Fixed
- `GET /auth/tokens` no longer sends each token's SHA-256 hash to the browser; the listing carries id, name, scope and dates only, as `api.yaml` always documented.

## [2.4.0] - 2026-10-16

### Added
- `PUT /catalog/{systemname}`: a build can push its Backstage `catalog-info.yaml`, and Sanshain records the **Peripheral Resources** (databases, buckets, queues…) the system's Component lists under `dependsOn`. Only `resource:` refs are read, and each push replaces the system's previous set. A trunk build updates the main graph as well as the dev graph. A file Sanshain cannot read as the system's Component answers `200` with `recorded: false` and a `Sanshain-Warning` header, and records nothing. Clients point to the file with `catalogInfo` in `sanshain.yaml`.
- `/report` carries `peripheral_dependencies` (system → resource edges) for its scope, and the new `GET /admin/periphery?scope=` answers the same edges for `dev`, `main[@instant]` or `<branch>[@instant]`. A past instant shows the periphery as it was then.
- Sanshain-branches copy the trunk periphery when they are cut (also retroactively, as of the cut's instant). The graph diff reports `periphery_added`/`periphery_removed`, and periphery changes show up as timeline instants. Deleting a Producer or Consumer closes the periphery of a system that has no role left; branch copies are kept.
- The network graph draws Peripheral Resources as their own node kind (slate, dashed outline, labelled `name` or `namespace/name`), with dashed edges from the systems that depend on them. Systems sharing a resource point at one node. A new **Periphery** switch next to the protocol filters hides them, and a legend entry highlights them. The main, branch and timeline views show the periphery of that scope and instant, and the compare panel lists added and removed periphery edges.
- Version diffs on the Producers page and in the full-spec viewer have an **Ignore whitespace** switch (off by default), and these and the endpoint viewer's diff a **Unified / Side by side** switch (side by side by default on wide screens, remembered per browser, always unified below 768px). `GET /admin/producers/{name}/diff` takes `ignore_whitespace`, `context` (`all` for the whole document), `format=json` and, with `path` and `method`, diffs one endpoint's snippet.
- `format=openapi` on `GET /require/asyncapi` and `POST /require-bundle` (query parameter) answers an AsyncAPI requirement as an OpenAPI 3.0.3 document holding only the required messages' payload schemas; `format: openapi` in `sanshain.yaml` requests it. Unknown formats, other API types, schema name clashes and non-AsyncAPI payload schema formats (e.g. Avro) are rejected with `400`.
- `GET /admin/graph/scope?scope=` answers, for `dev`, `main[@instant]` or `<branch>[@instant]`, the producers in that scope at that instant with their version lines (API type, version, stability, last provided) and the scope's harvested subscriptions. Trunk now records the version each trunk-flagged provide carries, so the main view at a past instant knows its producers; versions already marked as trunk's are recorded from their current marker onwards.
- The network graph collects the producers of the view that nobody requires and that require nothing into one **(unrequired)** box of compact name chips at the end of the flow (below a vertical graph, right of a horizontal one), in both renderers (a mermaid `subgraph`). Clicking a chip opens the node panel with the producer's version lines in that view (e.g. `openapi 1.4.0 ga · asyncapi 0.3.0 snapshot`) and when it was last provided. An **Unrequired** switch next to Periphery hides it (remembered in the URL), protocol and focus filters narrow it, and the Circular view hides it. In the main view it replaces the loose trunk-producer nodes.
- Disconnected islands — a system nobody requires and that requires nothing, with its Peripheral Resources — are packed into empty space inside the graph instead of widening it; what does not fit goes to the end of the flow, before the (unrequired) box.
- A snapshot whose version is below the latest GA of its version line is **superseded**: the Producers page marks it `superseded by X ga`, and the graph's Outdated highlight counts a pin to it as outdated and names that GA in the edge tooltip.

### Changed
- An unknown `tag`, or `trunk` and `tag` together, on provides, requires and bundles (dry-runs included) no longer fails with `404`/`400`: the call succeeds, is recorded in the dev graph only, and answers a `Sanshain-Warning` header.
- Provides normalize the uploaded document before hashing, checking and storing it: CRLF and lone CR line endings become LF and a leading UTF-8 BOM is removed. `content_hash` and the stored document are those of the normalized text, and `/validate` checks the same normalized text.
- The first start of 2.4.0 rewrites spec text stored by earlier releases the same way, once (ADR-0008): stored documents, gRPC snippets and channel-message contract payloads lose their carriage returns and BOM, and `content_hash` is recomputed. GA versions keep their stability, attribution and timestamps.
- The spec and endpoint viewer's blame groups consecutive lines last changed in the same version into one block: user, version and date appear once on the block's first line, a gutter bar spans the block and neighbouring blocks alternate background. Blame is computed by the service (`GET /admin/producers/{name}/blame`) with the same diff as the diff views.
- Graph nodes show their protocols as badges instead of the ✉/⛓️/⬡ glyphs: solid badges on the top edge for what a node provides (REST, gRPC, messaging, Peripheral Resource), outlined badges on the bottom edge for how it requires others, derived from the view's version lines and edges at the viewed instant. The mermaid renderer shows them as a second label line (`▲ REST · MSG   ▼ gRPC`), and the legend explains them.

### Removed
- The graph's virtual `BROKER` node and its "register" edges. A harvested subscription whose channel nobody provides points at a dashed missing node named `<channel> ?` instead, in both graph renderers.

### Fixed
- A graph node no longer keeps a messaging or gRPC mark (and colour role) after that version line was deleted, and the main view no longer marks a node for a line that is not trunk-provided; marks follow the view's version lines.
- The spec viewer's diff of large documents shows the real changes instead of marking most of the document as removed and re-added.
- Re-providing a GA spec from a Windows checkout (CRLF line endings) is the idempotent no-op instead of a `409` immutability conflict, and a document starting with a UTF-8 BOM is accepted instead of rejected as unparsable YAML.
- gRPC snippets split from a CRLF `.proto` no longer carry stray carriage returns.
- Graph provides badges in the main view at a past instant and in branch views now come from that scope's version lines, instead of from whatever its pins required of the producer.
- The graph's main, branch and timeline views no longer draw every harvested subscription: live main shows the trunk-flagged ones, branch views and past instants none, as the dev view always showed all.
- The graph's node panel shows what the node provides and requires instead of the producer's sticky tags, which kept naming protocols whose version lines were deleted.

### Security
- Updated `quinn-proto` to 0.11.19 (RUSTSEC-2026-0339, RUSTSEC-2026-0341, RUSTSEC-2026-0342).
- Updated `rustls` to 0.23.46 (RUSTSEC-2026-0346, RUSTSEC-2026-0347, RUSTSEC-2026-0348, RUSTSEC-2026-0349).

## [2.3.0] - 2026-10-03

### Changed
- An OpenAPI GA publish without a major bump is now rejected when it removes or newly requires a parameter, changes a parameter's type, drops a request enum value, or changes a nested or inline request/response body schema; moving an inline schema into a `$ref` with the same shape still passes.

### Security
- Updated `h2` to 0.4.19 (RUSTSEC-2026-0258) and `rustls` to 0.23.45 (RUSTSEC-2026-0285).

## [2.2.0] - 2026-08-06

### Added
- Human login via an external **OpenID Connect** provider (SSO): choose the `oidc` auth mode and
  configure the provider (issuer, client, `/auth/oidc/callback` redirect); a "Sign in with SSO"
  button runs the PKCE authorization-code flow, verifies the ID token (JWKS signature, nonce,
  issuer, audience, expiry), and creates a session. Machine/Consumer clients keep API tokens —
  OIDC is human-only. Local/root password login stays available so a provider outage can't lock
  everyone out. See [administration.md](docs/administration.md).
- AsyncAPI `subscribe` operations are now harvested on every provide as version-less consumer
  edges in the dependency graph — previously they were dropped with a server-side log the Producer
  never saw. Each resolves to the channel's PUB owner (or shows as pending when none exists yet),
  and is validated as an expectation: reading fewer fields than the contract is fine, but expecting
  a field the contract does not guarantee is rejected with `409` on a GA provide and reported as an
  advisory `harvested_subscriptions` note on a snapshot. See [ADR-0006](docs/adr/0006-asyncapi-subscribe-harvesting.md).
- A Producer can retire an API family it no longer provides, by sending `retired: true` on that
  family's provide call with no specification body: clears the messaging/grpc capability tag,
  drops the family from the current main graph (keeping its timeline history), and releases its
  AsyncAPI channel-message contracts for another Producer to claim, without deleting version
  history or breaking existing pins. Meant for the client plugin to send when a service's
  `sanshain.yaml` drops a protocol. Retiring needs the `releaser` role — which CI already holds to
  publish GA — or a maintainer grant on the Producer; combining it with a body, `stability`,
  `trunk` or `tag` answers `400`.
- Version strings — `info.version`, the proto `// sanshain-version:` marker, and pinned `version`
  parameters — now accept an optional leading `v` and omitted MINOR/PATCH with implicit zeroes
  (`v2` → `2.0.0`); previously only exact `MAJOR.MINOR.PATCH` was accepted. Stored and answered
  versions stay canonical three-part.
- Version rows on the producers page now offer "View spec": the full stored document opens in the
  viewer with the same version-history sidebar, diff and blame as the endpoint view — previously
  the UI only offered it as a file download.
- When a GA re-provide differs only in bytes the splitter doesn't see (whitespace, line endings,
  comments), the `409` now says so instead of only asking whether you forgot to bump — content
  comparison is and stays byte-for-byte.
- Provides accept an optional `trunk: true` flag (ADR-0004): the version entry is marked as
  trunk's current version — shown as a badge on the producers page — with no effect on version
  rules or stability. Absent flag, nothing changes.
- Requires (and require-bundle) accept the same optional `trunk` flag: the pin is additionally
  recorded in a new append-only trunk store where the last write per endpoint defines the current
  trunk pin set, exposed as `trunk_graph` in the `/report` payload.
- The graph page gained a Main/Dev toggle (ADR-0004): the main view draws producers at their
  trunk version with the current trunk pins as edges, highlights major-lag conflicts, and the
  legend shows only markers the active view can draw.
- Sanshain-branches (ADR-0005): `POST /admin/branches` (releaser-gated, built for the release-cut
  script) creates a named copy of the trunk graph — or another branch — at a chosen instant,
  including retroactively; `GET /admin/branches` lists them and
  `GET /admin/branches/{name}/graph[?at=…]` answers a branch's pin set.
- Provides and requires accept an optional `tag=<branch>` (release-branch hotfixes): the call
  updates that sanshain-branch's graph and member versions instead of trunk. `trunk` and `tag`
  together answer `400`; an unknown tag answers an instructive `404` — no auto-create.
- Sanshain-branches can be renamed (repairing a botched name; membership and timeline survive)
  and deleted (freeing the name) — admin-only, audited, from the admin dashboard's new
  Sanshain-Branches section or `PUT`/`DELETE /admin/branches/{name}`.
- Trunk data ages visibly: a configurable month-scale TTL (`trunk_max_age_days`, default 90)
  closes trunk pins and clears trunk markers not refreshed in time — they leave the main graph
  but stay as history — and the main graph highlights entries as stale (amber, ⚠) once they pass
  half the TTL, so forgotten producers and dead requires surface before they vanish.
- Reports take a graph scope: `?scope=dev` (default, unchanged), `main[@instant]` (trunk pins),
  or `<branch>[@instant]` — so a release-scoped architecture or isolation report describes what
  production actually is. The reports page gained the matching selector.
- The graph page draws sanshain-branches: pick one from the new branch selector. A pin whose
  version was deleted renders as a dangling reference (dotted orange, own legend entry) and heals
  automatically when the number is re-provided; the delete-version confirmation now also names
  referencing sanshain-branches alongside pinned Consumers.
- Provide/require audit entries record their declared stream (`trunk`, a branch tag, or none),
  and the audit timeline filters by it — "who changed Release Maribou, when?" is one query.
- The graph page gained a timeline (ADR-0005): a slider over the change instants of the main
  graph or a branch renders the graph as it was at that date (`GET /admin/trunk/graph?at=…`,
  `…/timeline`), and releasers can "create branch here" — the retroactive release cut.
- Reverse lookup: producer version rows show chips naming every sanshain-branch referencing that
  version (`GET /admin/producers/{name}/branch-memberships`). Graph exports (SVG/PNG/mermaid)
  are stamped with their view, branch and instant; scoped reports carry a `Scope:` line.
- New metrics: `sanshain_branch_updates_total{branch}` and a `sanshain_branches` gauge, with the
  branch count shown on the observability page.
- Graph diffing (`GET /admin/graph/diff?left=…&right=…`, and a Compare panel on the graph page):
  a structured diff between any two graph selections — release vs release, release vs main, any
  at a past instant — naming added/removed services and added/removed/changed pins.

### Changed
- The SQLite connection pool default (`MAX_SQLITE_CONNECTIONS`) is raised from 1 to 5, so
  concurrent requests no longer queue on a single database connection; write transactions take
  the write lock up front so writers still queue safely.
- Password hashing now runs on the blocking thread pool, so concurrent logins no longer stall
  unrelated requests.
- Settings reads (auth mode, dev mode, …) are served from the in-memory cache instead of querying
  the database on every request; in multi-instance deployments a settings change made on another
  instance now takes up to 10 seconds to be visible.
- Spec parsing (provide, bundle merge, `/validate`) runs on the blocking thread pool, so a large
  document no longer stalls unrelated requests; the public `/validate` endpoint additionally caps
  concurrent parses at 4, queueing excess callers.
- Group and group-role lookups used by directory-based authorisation are cached like stored
  roles, removing their per-request database queries; the same 10-second cross-instance
  staleness bound applies.
- The dependency graph's messaging badge now marks only actual AsyncAPI providers, not every
  consumer of one, and the virtual broker node is named `BROKER` rather than asserting Kafka.
- Outdated pins are split into two tiers with their own colours and toggles — behind within the
  same major, and a whole major behind; previously one patch behind and three majors behind
  looked identical.
- A spec whose paths differ only in a path-parameter name (`/users/{id}` and `/users/{userId}`),
  a trailing slash, or doubled separators is now refused with `400` naming both — OpenAPI forbids
  them as identical and nothing downstream can tell them apart; previously both were stored and a
  Consumer pinning one of them got an arbitrary answer.
- UI messages and docs no longer explain resolution by contrast with removed 1.x mechanics
  ("fails immediately", "hard-fail", "no fallback and nothing waits"); they now state the
  current behavior plainly (a missing Pin answers 404, a missing endpoint 410).

### Fixed
- A consumer-only node in the dependency graph now links to the consumers page focused on that
  consumer; previously its "View Service Details" pointed at the producers page, which answered
  "Fetch error: 404" since a pure Consumer has no version line.
- The observability page's audit panel no longer loses real changes to a burst of rejected
  provides: it reads a wider window and offers a "Hide rejected provides" toggle.
- `LOG_BUFFER_SIZE` now actually bounds how many log messages are kept per level; previously it
  only sized the initial allocation while the retention stayed fixed at 100.
- The observability page's log copy/download now includes the `[service@version]` context the
  on-screen view shows — previously the export dropped it, leaving provide lines without any
  reference to the producer they concern.
- The max-age settings (snapshot, dependency, trunk) reject `days` above 36500 (~100 years) with
  a `400`; previously any number was stored, and an absurd value could crash the cleanup task.
- A dry-run provide of unchanged content no longer refreshes the snapshot's use-based expiry —
  previously a pipeline that only ever dry-ran kept its snapshots alive indefinitely.
- Deleting a Producer or Consumer is refused with `409` while a sanshain-branch's recorded graph
  still references it, naming the branches to retire first. Its trunk history is preserved: the
  pin rows store the participant name by value, so a delete closes the participant's open trunk
  pins (it leaves the current main graph) but the timeline still reconstructs the era it was
  active, instead of the rows being erased.

### Security
- LDAP with **Use TLS** on a plain `ldap://` server URL now upgrades the connection in-band via
  StartTLS before any bind; previously such connections silently stayed plaintext (`ldaps://` was
  and remains TLS from the scheme).
- The Content-Security-Policy now sets `script-src 'self'` (previously `'unsafe-inline'` plus two
  CDN hosts) and adds `frame-ancestors 'none'`: all UI behaviour moved off inline event handlers
  onto a delegated dispatcher, so a stored/reflected HTML injection can no longer run inline
  script. `style-src` still allows `'unsafe-inline'` because the diagram library injects styles at
  render time.

## [2.1.0] - 2026-08-04

### Security
- Publishing `stability: ga` now requires the `release_ga` permission (new `releaser` role; admins
  and root hold it implicitly) — previously any authenticated token could release, and snapshots are
  unaffected. **On upgrade, grant `releaser` to whatever pushes GA today — typically your CI user —
  or releases fail with an instructive `403`.**
- Changing the membership or existence of a group that holds an admin-guarded role (`admin`,
  `releaser`), and deleting a user who holds such a role or is a configured root account, now
  additionally require an admin — previously any `manage_roles` (or, for user deletion,
  `manage_users`) holder could do so and thereby grant or strip those rights. Replacing a group's
  role set already required an admin for `admin` in 2.0; that guard now covers `releaser` too.

### Added
- `releaser`: a global role conferring exactly `release_ga`, grantable to users, native groups and
  directory groups. Like `admin`, it is admin-guarded — only an admin (or root) may grant or revoke
  it.
- Refused release attempts are recorded: a real (non-dry-run) GA Provide without the permission
  writes a `VERSION_REJECTED` audit entry and increments
  `sanshain_version_rejected_total{reason="ga_requires_releaser"}`. Dry-runs get the same `403`
  without the telemetry.
- **One-click promote.** Snapshot entries on the producers page and the admin dashboard offer a
  "Promote to GA" button to holders of `release_ga`
  (`POST /admin/producers/{name}/versions/{api_type}/{version}/promote`). It releases the stored
  content in place — same gate, attribution and audit trail as re-providing it as GA; promoting an
  already-GA version is a harmless no-op.

## [2.0.0] - 2026-08-02

Sanshain 2.0 replaces branches with **producer-declared versions** (see
[ADR-0003](docs/adr/0003-versions-replace-branches.md)). You publish your spec
under the version written in the document itself and say whether it is an
overwritable `snapshot` or an immutable `ga` release; consumers pin the exact
version they build against. Nothing changes underneath you anymore — not by
inheritance, not by fallback, not by someone else's push.

### Breaking Changes
- **Every request changes shape.** A Provide carries `stability: snapshot | ga` and no version parameter — the version is read from the spec itself (`info.version`; for proto a mandatory `// sanshain-version: MAJOR.MINOR.PATCH` comment). A Require pins a required exact `version`. The 1.x parameters `branch`, `base_version`, `force`, `timeout`, `source_protected_branch` and `pull_from_branch` are rejected by name.
- **Upgrading drops all stored spec data.** Branches, endpoints, per-branch history and dependencies have no honest mapping onto version lines; accounts, tokens, roles, groups, maintainers, settings and the audit log survive. Back up the database, then roll out by republishing each Producer under a real version and repointing Consumers' pins.
- **Resolution is exact-pin only.** You get GA for your pinned version, else the same-numbered snapshot, else an immediate `404`; a version that exists but deliberately lacks the endpoint answers `410`. Previously (1.7.0) a branch without its own spec inherited from an ancestor, and an unknown endpoint could long-poll until `timeout`.
- **Versions must be strict semver.** `1.0`, `v2.0.0` and `1.2.0-SNAPSHOT` are rejected with an explanation — snapshot status is the stability flag, never part of the version string.
- Requests with a wrong-shaped JSON body (missing `stability`, 1.x fields) answer `422`; malformed specs and bad versions answer `400`, both as JSON. Previously (1.7.0) errors could be plain text.

### Added
- **You cannot forget to bump anymore.** Re-publishing a GA version with different content, publishing a snapshot for a released number, or hiding a breaking change behind a minor bump is rejected with `proposed_version` — the exact next version to publish instead. Fix the version, republish, done; no admin involved.
- **Promotion.** Publishing GA for a number that exists as a snapshot releases it in place — iterate on a snapshot, then promote the same version. The Provide response reports `promoted: true`, even when the released content is byte-identical.
- **Snapshots clean themselves up.** A snapshot neither provided nor required for `snapshot_max_age_days` (default 30, `0` disables) is removed; GA versions are never touched, and anything a Consumer still builds against stays.
- `GET /producers/{producername}/versions`: every version of a Producer with stability, endpoint count, last provider and snapshot expiry — the "what can I upgrade to?" answer.
- `POST /validate`: a free, unauthenticated spec validator on the landing page — paste an OpenAPI, AsyncAPI or Protobuf document and get exactly the verdict a publish would produce (strict version check, parse, and a preview of the endpoints Sanshain would store). Stateless; nothing is saved.
- The admin dashboard's producer creation is now paste-a-spec: name, API type, the full document and a GA toggle go through the same `/provide*` endpoints as any client, with a dry-run Validate button. Previously (1.7.0) manual creation fabricated a placeholder API.
- Admin dashboard: native groups can now be given and stripped of members directly on the group card; directory groups keep stating that their membership lives in the directory.
- **Delete-version** for administrators and maintainers: the one escape hatch from GA immutability. The Consumers pinned to the version are shown before you confirm and named in the audit log.
- Version-rule rejections are counted: every real (non-dry-run) 409 writes a `VERSION_REJECTED` audit entry under the Rejected filter and increments the `sanshain_version_rejected_total{reason, producer}` Prometheus counter — forgotten bumps, snapshots on released numbers and unbumped breaking changes become a visible metric.
- **The dashboard thinks in versions.** Producers show one timeline per API type with GA/SNAPSHOT badges, diff between any two versions, and per-endpoint blame ("last changed in 1.3.0 by …"); Consumers show their pins, cross-linked; the graph highlights **Outdated** (pinned below the latest GA) and **Snapshot-pinned** dependencies with independent toggles.
- `maintenance.yaml`: the `/admin/*` surface has its own OpenAPI contract naming the permission each endpoint requires, kept in sync with the router by build-time checks.
- Roles, groups and maintainers: users hold `admin`, `user_manager` or `viewer` directly or through groups (with a directory-origin badge), and a user or group can be made maintainer of specific Producers — all administered from the dashboard. See [Administration](docs/administration.md).
- `SANSHAIN_ROOT_USERS`: usernames holding every permission by configuration, so root cannot be revoked from inside the application. Defaults to `INITIAL_ADMIN_USERNAME`; unclaimed root names are claimed at startup with locked accounts and cannot be taken through open registration. See [Configuration](docs/configuration.md).

### Changed
- Reports are instance-wide: `GET /report` and the markdown/isolation exports cover every recorded dependency with its pinned version and stability, instead of one branch at a time.
- Attribution is the authenticated token: the client-supplied `author` hint is gone from the contract. A promotion carrying byte-identical content keeps the snapshot's provider on the released version — the developer who built it stays credited — while the audit records the promoting Actor.
- Snapshot overwrites are last-writer-wins but never silent: the previous provider is named in the audit trail and shown in the UI.
- AsyncAPI message contracts are keyed globally by `(channel, message)` and enforced on GA publishes only, so work-in-progress can neither claim nor violate topic ownership.
- The audit log records the version where it recorded a branch (old entries stay readable), and its timeline filter parameter is `version`.

### Removed
- The entire branch model: protected-branch patterns, inheritance and fallback, pull-from, per-branch history, stale-branch cleanup, branch deletion/nuke, and `/branches/*`. Pinned versions carry the intent branches were being used to guess at.
- Breaking-change gatekeeping and review: pinned Consumers cannot be broken by a new version, so refusals and held submissions are gone — every rejection is now self-service. (1.7.0's `REJECTED_SPEC` refusals no longer occur.)
- `base_version` optimistic concurrency and require long-polling: GA immutability is the concurrency control, and a missing pinned version is a configuration error that fails immediately.
- Manual endpoint editing: stored content is immutable; the way out is delete-version and a republish.
- The pre-1.6 wire aliases `servicename`/`clientname`: only the canonical `producername`/`consumername` are accepted, and the aliases are rejected as unknown fields.
- The `external` endpoint flag: nothing could set it anymore, and provenance is carried by the version's `provided_by` attribution (an admin's name vs. a CI token) instead of a marker.
- The `/admin/settings/dev-mode` routes: the auth-mode setting already persists the dev toggle, so the second write path (and a broken unauthenticated UI fallback reading it) served nothing.

### Fixed
- A directory user's privileges now follow their directory groups. Previously (1.7.0) membership was read once at first login and never refreshed, so a promotion or demotion in the directory never took effect; it is now re-read and cached for `SANSHAIN_DIRECTORY_GROUP_TTL_SECS` (default 5 minutes).
- LDAP connection attempts are bounded by a 5-second timeout, and a failed membership read is cached like a successful one. Previously (1.7.0) an unreachable directory could stall logins for the OS's TCP timeout.

---

## [1.7.0] - 2026-07-29

### Added
- `EXTRA_CA_CERTS_DIR`: directory of CA certificates to trust for LDAPS, added to the platform trust store. Startup fails, naming the file, on a bad certificate. See [Configuration](docs/configuration.md).
- Helm chart: `extraVolumes` and `extraVolumeMounts`. Unset, the chart renders as in 1.6.2.
- Rejected Provides on a Protected branch are recorded in the audit log as `REJECTED_SPEC`, with the Producer, Branch and reason, and are filterable in the timeline under the new "Rejected" type. Previously (1.6.2) a refusal left only a transient log line — and the refusal to remove a non-deprecated endpoint left nothing at all — so there was no way to review what a Protected branch had blocked. The caller still receives the same `409` and message.

### Security
- The audit timeline (`GET /api/audit/timeline`) is now admin-only; previously (1.6.2) any signed-in account or API token could read it. Non-admins now get `403`, anonymous `401`, and API tokens no longer work on this route. The Audit nav link is hidden from non-admins.

### Changed
- A Provide that changes no endpoint no longer bumps the version, stores a revision, or notifies listeners. Previously (1.6.2) every Provide bumped the patch version, so re-publishing an unchanged spec produced a version per build.
- Consequently, an edit confined to `info`, `servers` or other document-level fields is no longer versioned or stored. The first Provide still establishes `1.0.0`.
- The logo images shrank from 3.2 MB to ~123 KB combined, and the favicon is its own small file. Previously (1.6.2) both logos were roughly 20x oversized for how they are drawn and the icon link pointed at the full-resolution logo, so every page load fetched 865 KB and the first dark-mode toggle a further 2.3 MB.

### Fixed
- The **Edit** button on the endpoint view now appears for admins, and the editor opens instead of answering "Admin access required." Editing an endpoint from the UI has never worked since the button was added; the auth helper resolved the signed-in Actor but did not pass it to the code gating the button.
- LDAPS no longer panics on first use with "Could not automatically determine the process-level CryptoProvider", which terminated the process in 1.6.2. Local authentication and plain LDAP were unaffected.
- LDAPS no longer silently trusts nothing when reading the platform certificates partly fails; previously (1.6.2) any such error left an empty trust store.


## [1.6.2] - 2026-07-28

### Added
- `GET /branches/protected`, `GET /branches/metadata` and `GET /version` are part of the published contract, so generated SDKs cover them instead of requiring a hand-written call. All three already worked; previously (1.6.1) `api.yaml` described only the `/provide*` and `/require*` surface. The descriptions state what a caller needs and could not tell from the response alone: `/branches/protected` returns the protected-branch *patterns* (`release/*`), not the branch names matching them; `/branches/metadata`'s `last_modified` tracks publishes, not reads; and `/version`'s `instance_id` changes on restart.

### Fixed
- The API docs describe the current parameter names again. Previously (1.6.1) [API Usage](docs/api-usage.md), [CI Integration](docs/ci-integration.md) and [sanshain.yaml](docs/sanshain-yaml.md) still presented the pre-1.6.0 `servicename`/`clientname` as *the* field names in every example — the 1.6.0 rename never reached them — so anyone integrating from the docs built against the compatibility aliases while `api.yaml` documented those same names as legacy-only. The examples now use `producername`/`consumername`, and [API Usage](docs/api-usage.md) states in one place what the rename means for an existing caller: which request fields keep a legacy alias, that supplying both spellings of the same value is rejected as a duplicate field rather than resolved by precedence, and that the admin routes and discovery pages (`/admin/services*`, `/admin/clients*`, `services.html`, `clients.html`) were renamed with **no** alias and still return `404` under their old paths.
- `api.yaml` reports the version it actually describes. Previously (1.6.1) its `info.version` still read `1.6.0`, so a generated SDK or a spec-diffing gateway saw the 1.6.1 contract labelled as the release before it.

## [1.6.1] - 2026-07-27

### Fixed
- `/provide*` and `/require*` accept `servicename`/`clientname` again, as aliases for `producername`/`consumername`. The 1.6.0 rename shipped with no alias and broke every existing client. Documented in `api.yaml`. The renamed admin routes and discovery pages are **not** aliased and still 404 under their old paths.

## [1.6.0] - 2026-07-27

### Fixed
- Viewing an endpoint's spec works again. Previously (1.5.2) `yaml.html` and `edit.html` requested `/admin/endpoints/yaml`, but the route is `/admin/endpoint-yaml`, so that fetch always returned 404. A branch with no recorded version history — which includes every freshly created service, since history is only kept on protected branches — therefore reported *"This endpoint isn't available on the server"* even though the spec had been published successfully. Master appeared unaffected only because it renders from version history rather than that fetch. The endpoint editor was loading an empty document for the same reason.
- Deleting an endpoint on a branch is no longer undone by inheritance. Previously (1.5.2) a request for an endpoint a branch did not carry was answered from a protected branch whenever the requested branch was not itself protected — without checking whether that branch had published an API of its own. A producer that deprecated an endpoint on `master` and removed it on a feature branch still served `master`'s copy to consumers of that branch, in the UI *and in their builds*, so the removal silently did not take effect. See [ADR 0001](docs/adr/0001-endpoint-resolution-model.md).
- A branch's own published spec is now shown in preference to an ancestor's recorded history. Previously (1.5.2) a feature branch that had published its own spec but had no version rows of its own (only protected branches record history) displayed `master`'s history under its own name — an API that branch did not serve.
- Browsing no longer creates services or branches. Previously (1.5.2) opening a branch's endpoint list called `ensure_service`/`ensure_branch`, so a mistyped or stale URL permanently created an empty branch that then appeared in the services overview and in stale-branch cleanup.
- The Admin page's **Database Configuration** panel now shows the backend and connection URL. Previously (1.5.2) it requested `/admin/settings/database`, which was never implemented, and both fields showed `—`. The URL is credential-stripped: the password is removed from the connection string and from any `password`-style query parameter, so it is never sent to the browser.

### Changed
- **The two roles are now called Producer and Consumer.** "Service" and "client" each meant two things: a service was both something that publishes an API and Sanshain itself, and a client was both something that requires endpoints and the tooling that talks to Sanshain (`api.yaml` was titled *"Sanshain Client API"* while `clientname` on the same page meant the consuming system). Sanshain is a spec registry, so it now uses the registry vocabulary its users already have. A **Producer** provides a spec; a **Consumer** requires endpoints; the Maven plugin and CLIs are **tooling**, not clients. These are roles, not entity types — one system is normally both. `/provide` and `/require` keep their names, and `publish`/`subscribe` were deliberately not reused as verbs because AsyncAPI channel operations already own those words. Breaking, and shipped with no aliases on the assumption that nothing consumed the API yet — which was wrong: every known client (Go/JS/Rust/Conan/Maven) sent the old field names, so 1.6.1 restored them as aliases. The route and page renames have no aliases and stand:
  - Request/query parameters: `servicename` → `producername`, `clientname` → `consumername` (aliased again since 1.6.1).
  - Routes: `/admin/services*` → `/admin/producers*`, `/admin/clients*` → `/admin/consumers*`, `/admin/nuke/services` → `/admin/nuke/producers`, `/admin/nuke/clients` → `/admin/nuke/consumers`.
  - The UI's tabs, headings and breadcrumbs.
  - The database schema is deliberately **unchanged**: tables and columns stay `services`/`clients`, with the mapping recorded in `CONTEXT.md`. Renaming them would cost a migration against live data and buy nothing.
  - The two discovery pages moved: `services.html` → `producers.html`, `clients.html` → `consumers.html`. Bookmarks to the old paths will 404.
- Every endpoint lookup now reports **how** it was resolved, and which branch answered. A branch that has published a spec is *authoritative*: that spec is the complete statement of its API, so an endpoint missing from it is missing deliberately. Only a branch that has never published inherits from another branch.
  - `/require`, `/require/asyncapi`, `/require/grpc` and `/require-bundle` return `X-Sanshain-Resolution` (`published` or `inherited`) and `X-Sanshain-Served-Branch` alongside the unchanged YAML body.
  - Requesting an endpoint that an authoritative branch deliberately does not publish returns **`410 Gone`**, immediately, even when `timeout` is set — no later publish of the current spec can change the answer. `404` continues to mean no branch has the endpoint, and remains the only state a long-poll waits on. A protected branch that has not published yet also answers `404`, so a consumer building before the producer's first push still waits rather than failing.
  - The unmet dependency is still recorded for a `410`, so a consumer requiring an endpoint its producer has dropped still appears in the dependency views.
  - `GET /admin/endpoint-yaml` now returns a JSON object (`state`, `served_branch`, `version`, `yaml`, `deprecated`, `external`) instead of a bare YAML body, so the UI is told what happened instead of inferring it from an empty response.

## [1.5.2] - 2026-07-27

### Added
- Branch fallback resolution (`/provide`, `/require`, endpoint history) can now be steered explicitly instead of guessing: `source_protected_branch` is a new, optional field on `/provide` and `/require` — a sticky, per-branch hint recording which protected branch (e.g. a `release/X.Y` line) this branch defers to when it has no data of its own. It takes effect the first time it is supplied for a given branch; a later, differing value from a different caller is ignored (and logged as a mismatch, tagged service/branch) rather than silently overwriting it, so different CI runs or machines can't flip-flop the effective answer — only an admin can change it afterward, via a new `GET`/`PUT /admin/services/{name}/branches/{branch}/source-protected-branch`. This replaces the previous behavior (falling back to alphabetical order over all protected branches), which had no way to distinguish which release line a given branch actually belonged to once more than one protected branch existed — a hotfix cut from an old `release/X.Y` line could silently resolve against `master`'s current, diverged API. Separately, `pull_from_branch` is a one-shot override that resolves a single request against an exact branch, bypassing `source_protected_branch` and all fallback resolution, without persisting anything — for a client whose own understanding of its lineage disagrees with what's stored. Both fields are accepted by `/require`, `/require/asyncapi`, `/require/grpc` (query parameters) and `/require-bundle` (body fields), and all of them resolve lineage through the identical chain.
- The observability log viewer now shows which service/branch a log line refers to, for `provide` and `require` events: a compact `[service/branch]` chip appears inline when the event carries that context (most other lines — auth, startup, migrations — have none and show no chip). Previously (1.5.1) every event's structured fields other than the message text were silently discarded by the log-capture layer, and neither the provide nor the require code path attached service/branch context to their log lines at INFO level in the first place, so there was no way to tell from the log stream which service/branch a given line was about.
- The full API spec for a branch can now be viewed/downloaded: a **"Download full API"** button on the services branch view reassembles the branch's stored per-endpoint specs into one document (OpenAPI merged into a single document; AsyncAPI/proto concatenated) via a new authenticated endpoint, `GET /admin/services/{name}/branches/{branch}/full-spec?api_type=…`.
- The services overview now shows each branch's **last-published time** on its branch card (or "No publishes yet" when it has never received a publishing change). The timestamp reflects the last spec change published to that branch, not merely when it was last viewed.
- The services overview now shows an amber **"Expires in Nd"** badge on a branch card when a non-protected branch is within 3 days of removal by stale-branch cleanup (computed from its last publish and the configured retention window, `branch_max_age_days`). Protected branches, which are never culled, show no badge.
- `/provide` now accepts an optional `author` field to override who gets credited in an endpoint's version history (the blame view in the endpoint YAML page), for clients — typically a CI pipeline — that publish under a shared service-account identity but know the real author of the change. Sanshain has no git access, so this is a pure, unverified client-supplied hint: an `author` override affects blame display only and never changes the audit log, which always records the real authenticated caller that made the request. Previously (1.5.1) version-history blame always showed the authenticated caller, with no way to distinguish "who published this" from "who actually wrote it."

### Fixed
- Wildcard protected-branch patterns (e.g. `release/*`) now actually protect the branches they match, and mean the same thing on both database backends. Previously (1.5.1) `is_branch_protected` compared patterns by exact string, so a wildcard pattern was accepted and exempted matching branches from stale cleanup, yet those branches were still treated as *unprotected* everywhere else — breaking changes were not rejected, per-endpoint version history was not recorded, and the endpoint fallback resolver skipped them. Pattern matching is now performed uniformly in one place rather than delegated to each backend's SQL dialect: `*` matches any sequence and `?` exactly one character, everywhere. This also removes a PostgreSQL-only hazard, where patterns were matched with SQL `LIKE` and a pattern such as `feature_x` silently treated `_` as a single-character wildcard (protecting `featureAx` as well) while SQLite did not. **Upgrade note (PostgreSQL only):** a branch that was protected *only* because an `_` in some pattern happened to match it was never really meant to be protected, and is no longer. Such a branch becomes eligible for stale-branch cleanup and will be deleted by the next sweep once it is past the retention window (`branch_max_age_days`). If any of your protected-branch patterns contain `_`, review them before upgrading — write the wildcard you actually mean (`feature*`) or add the exact branch names. Wildcard-protected branches are now also ordered first in the services overview, excluded from the stale-cleanup expiry badge, and reachable as fallback targets — `list_protected_branches` returns patterns, so the resolver previously looked for a branch literally named `release/*` and found none. Exact patterns like `main`/`master` are unchanged.
- Editing an endpoint's spec from the admin UI now counts as branch activity and advances the branch's last-published time. Previously (1.5.1) only a `provide` did, so a manually edited branch could still show a stale "last published" time and be removed by stale-branch cleanup despite the recent edit.
- Opening an endpoint's history for a branch the server never published — for example one a client *requires* but the service only *provides* on `master` — now falls back to the service's configured fallback branch, then to any protected branch, and shows **that** branch's history with a note ("Branch X has no published spec — showing history from master"). Previously (1.5.1) the history view (`/admin/endpoint-versions`) queried the exact branch only and failed with a raw "Failed to load versions: 404". Only when no branch at all has the endpoint does it now show an explicit "not available" state. (The endpoint YAML view already resolved branches this way; the history view now matches it.) The same fallback now also applies to a branch that *does* hold the endpoint's real content — e.g. a feature branch branched from `master` with identical, unchanged content — since only protected branches ever accumulate version rows; such a branch previously reported an empty history of its own instead of inheriting the real one recorded on `master`.
- The "resolved → service" link on a client's endpoint now carries the endpoint's API type, so AsyncAPI and gRPC/proto endpoints open with the correct viewer instead of defaulting to OpenAPI.
- A branch's "last updated" time (`branches.updated_at`) is now advanced only when a spec change is actually published to it, not when the branch is merely viewed. Previously (1.5.1) any read that resolved the branch — viewing an endpoint's history, listing a branch's endpoints — bumped the timestamp, with two consequences: "last activity" reflected the last *view* instead of the last *publish*, and the stale-branch cleanup (which deletes branches whose `updated_at` is older than the retention window) had its timer reset just by someone looking at the branch, so a viewed-but-unpublished branch was never culled. Viewing no longer keeps a branch alive; only a publishing change does. (A no-op re-publish of an identical spec does not advance it either, consistent with it producing no change.)
- Revoking an API token that doesn't exist (or was already revoked) now correctly returns `404` instead of silently reporting success and writing a "Revoked" audit entry regardless.
- Opening an endpoint's history for a *protected* branch that holds the endpoint but has no recorded versions of its own no longer shows a different protected branch's history under that branch's name. A protected branch is authoritative for its own line, so it never inherits another's history — matching the rule the endpoint YAML view already applied.

### Changed
- The services overview ("server" browsing view) now only lists a service/branch if it actually serves something. Providing an OpenAPI spec with no `paths` is still accepted (a branch is created, and a client's dependency report still works), but such an empty branch — and a service whose branches are *all* empty — no longer appears in the services list or its branch cards, since there is nothing there to browse. Admin management (branch/service deletion, the audit-log dependent views) is unaffected and still sees every branch, including empty ones. The dependency graph already excluded empty branches (it is built from actual endpoint dependencies) and needed no change.
- Branches in the services overview are now ordered deterministically — protected branches (e.g. `master`/`main`) first, then by most recent publish (newest first), then alphabetically. Previously (1.5.1) the per-service branch list came back in an unspecified order (SQLite `GROUP_CONCAT`), so it could look unsorted and vary between requests.
- Viewing a branch no longer creates a "Generated report" audit entry. The branch view fetches `GET /report` to render, and that read is no longer audited — so the audit timeline stops filling with a report row on every view. Explicit report *exports* (`GET /report/markdown`, `/report/isolation`, `/report/merged`) are still audited. Previously (1.5.1) each branch view added a `REPORT`/`READ` audit entry.
- A `provide` that results in no endpoint changes (re-uploading an identical spec) no longer creates a `PROVIDE_SPEC` audit entry. Previously (1.5.1) every non-dry-run provide was audited even when it changed nothing (`+0, ~0, -0`), cluttering the audit timeline. Applies to OpenAPI, AsyncAPI, and gRPC/proto provides.

### Security
- The audit log (`GET /admin/observability/audit-logs` and its CSV export) now requires admin privileges. Previously (1.5.1) both were reachable by any authenticated user — the routes lived under `/admin/` by naming convention only; the actual middleware (`authenticated_auth`) accepted any valid session, not just admins. A non-admin, regular user could view the full audit trail — every provide/require, token create/revoke, branch/service deletion, and settings change, across all users. The observability stats and raw log-stream views remain open to any authenticated user, unchanged.
- API token creation and revocation audit entries ("Created an API token" / "Revoked an API token") no longer include the token's name or its internal ID. Previously (1.5.1) both were logged in plain text (`Created API token 'name' with ID '...'`); since audit log entries are permanent, a token name the creator considered private, or the ID itself, had no way to be redacted after the fact. The repository layer no longer returns a revoked token's name at all, so the value cannot be reintroduced into a log by a future caller.
- Service and branch names are now HTML-escaped when rendered in the services overview, and its buttons bind their handlers as event listeners instead of embedding those names in generated `onclick` attributes. Service and branch names arrive from client `/provide` payloads and are not validated, so a name containing markup was previously (1.5.1) interpolated raw into the page — letting any client holding an API token store script that ran in an admin's browser when the affected service was browsed.

## [1.5.1] - 2026-07-22

### Fixed
- The endpoint version-history view (`yaml.html`) no longer shows an empty *"No version history found for this endpoint"* screen for services whose branch has no recorded history — most commonly a freshly uploaded service that has no protected `master`/`main` branch yet. Endpoint versions are only recorded on protected branches, so in 1.5.0 every endpoint of such a service displayed the empty message and no spec at all. The view now falls back to the endpoint's current stored spec (served by `GET /admin/endpoints/yaml`, which is protection-agnostic), rendered as a single current version with a note that version tracking begins on protected branches.

## [1.5.0] - 2026-07-21

### Added
- Initial preparation for version 1.5.0.
- Configurable request body size limit: requests with a body larger than `MAX_SPEC_BODY_BYTES` are rejected with `413 Payload Too Large` before any spec parsing happens. Earlier releases silently enforced the web framework's built-in 2 MiB limit; it is now explicit, configurable, and defaults to 4 MiB — so spec uploads between 2 and 4 MiB that previously failed now succeed. Documented in `docs/configuration.md`; the client API contract (`api.yaml`) now lists the `413` response for `/provide*` and `/require-bundle`.
- Real readiness probe: a new unauthenticated `GET /ready` endpoint runs a `SELECT 1` against the database and returns `200` when it is reachable or `503` when it is not, so orchestrators stop routing traffic to a pod with a broken database. Liveness (`GET /health`) stays database-independent. The Kubernetes readiness probe now targets `/ready`.
- The no-panic policy is now machine-enforced: `unwrap()`, `expect()`, `panic!`, `todo!`, `unimplemented!`, and `dbg!` are denied by clippy in production code via the `[lints.clippy]` table in `Cargo.toml` (test code stays exempt through `clippy.toml`).
- Breaking-change detection on protected branches now also covers AsyncAPI and gRPC/proto specs. Previously only OpenAPI updates were checked; incompatible AsyncAPI or proto changes (removed messages or payload properties, payload/field type changes, changed proto field numbers or `repeated` labels, changed rpc signatures) were accepted silently and could break consumers. Such updates are now rejected with `409 Conflict`, like their OpenAPI counterparts. Enum changes and AsyncAPI `required` changes are not analyzed. See `docs/api-lifecycle.md`.
- Multi-producer AsyncAPI safety via **message-level channel contracts** (the properly designed replacement for the removed shared-contract mechanism). Because Kafka topic names are a global namespace, each *named* `publish` message (identified by its `name`, falling back to `title`) registers a contract keyed by `(branch, channel, message name)`, owned by the first service to publish it. The owner may widen its own message, but a breaking payload change is rejected with `409`; a *different* service publishing the same channel + message name is accepted only if its payload schema is identical, otherwise rejected `409` naming the owning service ("align the schema or rename your message"). Enforced on **all** branches (including feature branches, where general endpoint breaking changes are otherwise allowed) and `force` does not bypass it. Unnamed messages have no cross-service identity and are skipped — name your messages to make a topic multi-producer-safe. AsyncAPI provides also gain proper SemVer classification (new channels/messages/properties → minor, doc-only → patch, removals/incompatible changes → major); previously every AsyncAPI change bumped only the patch level. Contract rows for removed/stale branches are pruned by the periodic cleanup task. See `docs/api-lifecycle.md` §6 and `docs/user-guide.md`.

### Removed
- The legacy "shared contract" mechanism. Since contracts were scoped per service, its original cross-service multi-publisher conflict detection had long been inert; all it still did was reject breaking changes on **non-protected** branches (requiring `force: true`) for services already published on a protected branch — contradicting the documented lifecycle, which promises free iteration on feature branches. Now breaking changes on non-protected branches are always accepted, and protected branches remain the only compatibility gate. Consequences: the `force` flag is accepted but has no effect on non-protected branches (still rejected with `400` on protected ones); the `GET /admin/shared-contract` endpoint is gone; the `has_changes` field ("modified" badge) is gone from endpoint listings; the `shared_contracts` table is dropped by migration. Multi-producer conflict detection returns properly designed as message-level AsyncAPI channel contracts.

### Changed
- Deprecated API elements may now be removed on protected branches without counting as a breaking change: endpoints whose previously published spec marked them deprecated (OpenAPI `deprecated: true` on the operation, AsyncAPI `deprecated`/`x-deprecated: true` on the operation, proto `option deprecated = true;` in the rpc) can be deleted, and deprecated schema properties / proto fields (`[deprecated = true]`) can be dropped. Previously *any* endpoint removal on a protected branch was rejected, with no deprecation-based escape hatch. Removing non-deprecated elements is still rejected — the error now says to deprecate them first.
- The Kubernetes manifest now defaults to a single replica: the default SQLite backend uses a `ReadWriteOnce` PVC that only one pod can mount, and concurrent writers would corrupt the database file. Scaling above one replica now requires PostgreSQL — documented in `docs/deployment.md`.
- `/provide*` parse-failure warnings now log a compact fingerprint of the submitted spec (byte length + short SHA-256 prefix) plus the parser error, instead of dumping the entire document. This keeps the in-memory (admin-viewable) log buffer from being flooded by large submissions; the parser error is still returned to the caller.

### Fixed
- Re-providing a spec that re-introduces a previously removed endpoint (same path + method) no longer fails with `500 Internal Server Error` (`duplicate key value violates unique constraint "endpoints_branch_id_api_type_path_method_key"`). Removed endpoints are soft-deleted internally, so their row still occupied the uniqueness slot; the re-introduction now revives that row instead of colliding with it. In earlier releases this surfaced whenever a branch that had once had an endpoint removed later received a spec re-adding it — most commonly after the branch was no longer protected, where the re-introduction guard does not apply. Fixed in both the SQLite and PostgreSQL backends.
- Removed panic paths from the `/require`, `/require/asyncapi`, `/require/grpc`, and `/require-bundle` handlers: a malformed ETag can no longer abort the response, and unmatched OpenAPI method comparison no longer panics. Malformed ETags now degrade to serving the response without a cache validator instead of failing the request.
- Removed the last production `expect()` calls: the OpenAPI path normalizer and proto splitter no longer have a regex panic path, and a failing OTLP exporter build at startup (`OTEL_ENABLED=true`) now exits with a clear error message instead of panicking.
- The endpoint version-history view (`yaml.html`) no longer hangs on the "Loading…" screen forever when an endpoint has no version history. Previously the page fetched the (empty) history successfully and wrote "No version history found for this endpoint." into the viewer, but returned early without dismissing the loading overlay — so the message stayed hidden behind a spinner that never went away. The overlay is now dismissed on the empty-history path as well.

### Security
- Newly created API tokens now carry 256 bits of CSPRNG entropy (earlier releases derived them from a UUIDv4, i.e. 122 bits), matching session tokens. Existing tokens keep working unchanged — storage stays SHA-256-at-rest and validation is format-agnostic. New tokens are 36 characters longer; clients that store them as opaque strings are unaffected.
- API tokens are no longer accepted from a `?token=` query parameter — they must be supplied via the `Authorization: Bearer <token>` header. Query-string credentials leak through server/proxy logs, browser history, and referrer headers; header-only auth closes that exposure. Update any client that passed `?token=...` to send the header instead.
- Dev mode (which disables authentication on public API endpoints) now requires an explicit production safety gate: it only activates when requested (`SANSHAIN_DEV_MODE=true` or the persisted admin setting) **and** `ALLOW_INSECURE_DEV_MODE=true` is set in the environment. A requested-but-ungated dev mode fails closed — authentication stays enforced and a clear `SECURITY:` error is logged at startup — so a stray env var or configuration drift can no longer silently expose a production instance. See `docs/administration.md`.
- Excluded in-memory test doubles (`MockRepo`) from release builds behind a new `test-support` Cargo feature, so test-only code no longer ships in the production binary. Its lock handling was also made panic-free.

## [1.4.0] - 2026-06-26

### Added
- **Audit Log with Filtering & Timeline**: Created a dedicated Audit page with a unified chronological timeline, powerful search capabilities (date range, action type, wildcard support), compact 1-2 line per entry layout, and side-by-side diff viewing via `diff2html`.
- **Read-Access Tracking**: Added auditing for specification discovery requests, providing full visibility into who is consuming which services.
- **Semantic Versioning (SemVer) for Specs**: Support for MAJOR.MINOR.PATCH versions with automatic version bump calculation based on change impact (MAJOR for breaking changes, MINOR for additions, PATCH for non-functional changes).
- **OpenTelemetry Tracing**: Integrated OpenTelemetry (OTEL) for distributed tracing using OTLP/gRPC, with instrumentation across application services and database repositories.
- **Interactive Graph Popups & PNG Export**: Enhanced the dependency graph with interactive tooltips showing service metadata and endpoint details with direct links, plus high-resolution PNG export (up to 10,000px).
- **Live Updates (SSE)**: Integrated Server-Sent Events to provide real-time updates across all dashboard pages when specifications are changed or deleted.
- **Log Viewer Copy & Download**: Added copy-to-clipboard and download-as-text-file buttons to the Observability log viewer, with a toggleable auto-scroll control and a fallback for non-HTTPS contexts.

### Fixed
- **PNG Graph Export**: Fixed PNG download failure by updating the Content Security Policy (CSP) to allow `blob:` URLs for images. Added robust error handling and sanitization to the export process to handle browser security restrictions, particularly for complex Mermaid graphs.
- **Graph Fit-to-View**: Fixed scaling and centering of the dependency graph by correctly calculating actual bounding box after layout compaction.
- **Favorites in Dev Mode**: Fixed FOREIGN KEY constraint error when marking services/clients as favorites in dev mode by ensuring the dev user exists in the database.
- **Log Spam**: Reduced `tower_http` trace logging from INFO to DEBUG/WARN to eliminate repetitive "finished processing request" messages from stdout.

### Changed
- **Full Accountability**: Completely removed all username masking logic from the backend and healed historical audit logs, ensuring full usernames are always used for all audit logs and specification metadata.
- **Comprehensive Auditing**: Extended audit logging to cover bundle requests, report generation, and backfilled missing action types for older entries, ensuring full visibility into specification usage.
- **UI Cache Control**: Implemented strict `Cache-Control: no-store` headers across all UI and API responses to prevent stale data visibility.
- **Documentation Restructuring**: Moved detailed API, Configuration, and Benchmark information from the root README.md to dedicated files in the `docs/` directory for better readability and maintainability.
- **Enhanced Breaking Change Detection**: Improved compatibility checks to detect removed paths, removed operations, and new required fields in request bodies as breaking changes on protected branches. Introduced a dedicated `BreakingChange` error variant for clearer feedback.

## [1.3.1] - 2026-06-09

### Added
- **Migration Integrity Protection**: Re-implemented automated SHA-256 integrity checksum tests (`migration_checksum_test.rs`) for all SQLite and PostgreSQL schema migration scripts to prevent accidental inline changes that break upgrade compatibility.
- **Upgrades Flow Fix**: Separated the default setting logic of `auth_mode` into a safe new database migration step `20240506000000_add_auth_mode_default.sql`, preventing checksum mismatches for upgrading users of `v1.2.0`.

### Changed
- **Version Bump**: Bumped the version to `1.3.1`.

## [1.3.0] - 2026-06-04

### Added
- **Branch Dropdown Selector Sorting**: Enhanced the user experience on the dependency graph and report views by sorting all branch selection dropdowns. Protected branches are displayed first, followed by non-protected (feature) branches sorted by their last modified date (descending, newest updated first), falling back to alphabetical sorting when modification dates match. Added a database query, repository port `list_branches_with_metadata`, and secure `/branches/metadata` REST API endpoint to retrieve branch last-modified timestamps.
- **Interactive User Favorites (Services & Clients)**: Implemented personalized favorites for services and clients. Users can mark/toggle any service or client as a favorite using an interactive star toggle icon. Marked items are dynamically pinned to the top of list views in alphabetical order, while preserving the standard alphabetical ordering for all other non-favorite items.
- **Favorites Management REST API**: Added secure API endpoints to retrieve user favorites (`GET /auth/favorites`) and manage favorites (`POST` and `DELETE /auth/favorites/{item_type}/{item_name}`), fully protected by JWT-based session authentication.
- **Database Support and Schema Migrations**: Created and integrated SQLite and PostgreSQL migration scripts for the new `user_favorites` table with complete cascade-deletion behaviors.
- **Linkable Top-Layer YAML Viewer**: Introduced a dedicated `/yaml.html` page featuring a completely scrollable YAML viewport, sidebar-driven version list and compare panel, and full deep-linking support for direct URL sharing of specific versions or unified patch diffs.
- **Interactive Blame Attribution**: Built a lightweight client-side blame algorithm displaying line-by-line history metadata (version number, author, branch, and timestamp) in real-time.
- **Unified Patch-Set Diff and Export**: Created a Git-style unified diff formatter merging differences into hunks. Enabled downloading the active YAML version or downloading the active diff as a standard `.patch` file.
- **Separate Metadata Schema**: Added a new database-level schema `endpoint_version_metadata` in SQLite and PostgreSQL to securely track uploading actor's name and source branch without altering the core schemas or impacting database performance.
- **Frontend Deep-Linking and History Support**: Implemented comprehensive client-side deep-linking and browser history support for `services.html`, `clients.html`, `graph.html`, and `reports.html`. Users can now copy URLs directly from their browser's address bar to share specific views (services/clients lists, branches, selected endpoints, diagram configurations, focus tags, protocol filters, and reports). Clicking cards or options dynamically updates the address bar via the HTML5 History API without page reloads, and the browser's Back and Forward controls work seamlessly across all pages.
- **Persistent Database Audit Log**: Implemented a database-backed audit logging system for both SQLite and PostgreSQL. All successful database mutating operations (spec uploads, client token creation/revocation, user registration/approval/deletion, settings updates, and admin database resets) are now securely recorded.
- **Audit Masking and Security**: Built safe, automated username masking (e.g., `root` -> `r**t`) and absolute data sanitization, ensuring raw passwords, secrets, or API keys are never persisted. Exposed secure JSON and CSV retrieval endpoints requiring proper authentication.
- **Observability Audit Log Table**: Integrated a live-updating, auto-refreshing Database Audit Log table in the System Observability dashboard along with single-click CSV export functionality.
- **Reset History UI Action**: Added a "Reset History" button next to each branch under the "Services" list on the Admin Dashboard (`/admin.html`) with interactive confirmation, and generalized the shared confirmation modal in `static/js/common.js` to support dynamic titles and action-specific confirmation button labels.
- **OFF / Maintenance Mode**: Added `AuthMode::Disabled` as a secure-by-default initial installation state. Anonymous and token-based interaction with provide/require API endpoints are blocked in this state, returning `503 Service Unavailable`.
- **OFF / Maintenance Option**: Added "OFF / Maintenance" option to the unified 4-switch Authentication configuration selector on the admin dashboard.

### Changed
- **Discovery Endpoint Click Experience**: Replaced the modal-based preview container in `services.html` and `clients.html` to directly route users to `/yaml.html`.
- **Admin Dashboard Simplification**: Removed the redundant Developer Mode toggle section card and its obsolete JS functions (`loadDevMode`, `updateDevModeUI`, `toggleDevMode`, and `devModeEnabled`), consolidating all configuration into the single Authentication 4-switch selector.
- **Secure Default State**: Fresh installations now default to the secure "OFF / Maintenance" mode rather than "Dev Mode".

## [1.2.0] - 2026-06-01

### Added
- **Reset History Feature**: Added a new admin feature to reset version history for a branch. This prunes all old versions of endpoints, renumbers the latest version to 1, and resets the branch-level version counter, while preserving existing endpoints and client dependencies.
- **Admin API**: New endpoint `POST /admin/services/{name}/branches/{branch}/reset-history` to trigger the history reset.
- **Verify Release Skill**: Created `.junie/skills/verify_release` to automate full service verification, including Rust tests, JS lints, security audits, and integration tests.
- **Skill Creator**: Created `.junie/skills/skill_creator` to automate the creation and validation of AI skills according to the official Agent Skills specification.
- **Favicon**: Added a favicon link to the layout template using the service logo.
- **Graph Visualization**: Fixed a bug where circular dependency lines were incorrectly rendered as dashed lines; they are now solid purple as intended.
- **Modified Endpoint Highlighting**: Service and Client views now display a "modified" label next to endpoints that have diverged from their protected branch baseline, providing immediate visual feedback on changes.

### Fixed
- **OpenAPI Splitting Determinism**: Ensured that OpenAPI splitting is bit-for-bit deterministic by using ordered collections and explicit sorting of components, preventing false-positive change detection.
- **CI Stability & Caching**: Fixed a persistent hang and random cancellations during Playwright installation in GitHub Actions by purging `needrestart`, adding GHA caching for Playwright browsers, and removing the slow, I/O-intensive `Free up space` step across all GHA workflows to prevent disk I/O saturation. Added verbose diagnostics to the installation process. Added `trap` to ensure background services are properly terminated on failure.
- **Release Trigger Fix**: Fixed a critical bug where the release workflow (`release.yml`) failed to trigger on new tag pushes because the pattern was incorrectly specified as a Regular Expression (`'v[0-9]+.[0-9]+.[0-9]+'`) instead of a valid GHA Glob pattern (`'v[0-9]*.[0-9]*.[0-9]*'`).
- **Repository Cleanup**: Removed untracked temporary files (`demo_test.db`, `playwright-report/`) and removed `verify_service.log` from version control.
- **UI Tests Timeout**: Resolved a critical issue where UI tests could hang for up to 6 hours in CI due to an incomplete `dialog` event listener in Playwright. Added a robust `playwright.config.js` with a 10-minute global timeout and automatic dialog dismissal to prevent future hangs.
- **Demo Scripts**: Restored functionality of `demo.sh`, `demo2.sh`, `demo3.sh`, and `demo_protocols.sh`.
  - Added automatic authentication support via `SANSHAIN_PASSWORD`.
  - Fixed `require-bundle` payload structure and usage in `demo.sh`.
  - Standardized `BASE_URL` handling across all scripts.
  - Added missing `branch` and `service` parameters to various API calls.
  - Corrected AsyncAPI operations in `demo_protocols.sh` to ensure compatibility with service filtering.
- **Skill Visibility**: Moved skills from `.agents/` to `.junie/skills/` so they are correctly discovered and displayed by the Junie CLI.
- **Skill Creator**: Updated validation script and instructions to use `.junie/skills/` as the primary skill location.

### Removed
- **Playwright CI Tests**: Removed Playwright UI smoke tests from CI to avoid browser-install timeouts; local UI test scripts remain available.

### Changed
- **Skill Conformity**: Updated `.junie/skills/version-management/SKILL.md` to conform to the official AI SKILL definitions (YAML frontmatter and standard sections).
- **Version Bump**: Bumped minor version to `1.2.0`.
- **Login Efficiency**: `auth_login` no longer loads all users to determine admin status; the `login` service now returns the authenticated user directly.
- **Configurable Static Directory**: Allowed overriding the static assets directory via the `STATIC_DIR` environment variable, defaulting to `"static"`.

### Security
- **Removed CSRF Test Backdoor**: Removed a hardcoded `X-CSRF-Token: test-csrf-token` bypass that was shipped in production CSRF middleware and allowed any caller to skip CSRF validation. Tests now register a real, non-expired token through the normal validation path.
- **Secure CSRF Skill**: Added `.junie/skills/secure-csrf` to prevent test-only bypasses or hardcoded secrets from leaking into production security checks.
- **Session Tokens Hashed at Rest**: Session tokens are now stored as SHA-256 hashes (matching API-token handling), so a database read no longer yields usable live sessions.
- **CSRF Bearer Fallback Hardened**: The CSRF exemption for API clients now requires a proper `Authorization: Bearer ` prefix instead of accepting any `Authorization` header value.
- **Unsafe Default Warnings**: The server now logs loud `SECURITY WARNING` messages at startup when `dev_mode` is enabled (unauthenticated API access) or when binding to all interfaces (`0.0.0.0`).
- **Hiding Password Hashes**: Prevented password hashes from being serialized and exposed in `/auth/me` and `/admin/users` responses by adding `#[serde(skip_serializing, default)]` on `User::password_hash`.
- **LDAP Bind Password Protection**: Prevented admin config updates from overwriting the stored LDAP bind password with `"****"` masking string.
- **Telemetry Mutex Poisoning**: Replaced silent swallowing of mutex locks with robust poison recovery (`.unwrap_or_else(|e| e.into_inner())`) on log buffers to prevent telemetry from silently stopping on panics.
- **Destructive Endpoint Audit Logs**: Added explicit audit logging with authenticated user context for all `/admin/nuke/*` endpoints.

## [1.1.0] - 2026-05-11

### Changed
- **Version Bump**: Promoted service to `1.1.0` to reflect accumulated improvements since `1.0.1`.
- **Version Synchronization**: Updated `api.yaml` and `README.md` to reflect the current `1.1.0` version.

### Fixed
- **Bundle Hash Stability**: `/require-bundle` responses now produce identical ETags and response bodies regardless of the order endpoints are requested, improving client-side caching.

### Added
- **Graph Fallback for Feature Branches**: New `GET /report/merged?branch=X&target=Y` endpoint merges dependency reports from two branches, tagging each node/edge as `Branch`, `Target`, or `Both`. The graph UI shows a "Target" dropdown (defaulting to the first protected branch) and renders target-only nodes as faded ghosts (30% opacity, dashed borders, 👻 indicator). Conflict detection highlights services with incompatible endpoint changes (⚠ badge).
- **Public Protected Branches Endpoint**: New `GET /branches/protected` endpoint accessible to any authenticated user, enabling the graph page to populate the target dropdown without admin privileges.
- **Version Management Skill**: Created `.agents/version-management/SKILL.md` to automate version bumping across all project files for AI-assisted development.
- **Auto-Skip for New Services**: Services with no endpoints on any protected branch automatically skip shared contract backward-compatibility checks on feature branches, allowing free iteration during onboarding.
- **Force Mode**: New `force` parameter on all provide endpoints (`/provide`, `/provide/asyncapi`, `/provide/grpc`) resets the shared contract source to the current upload, bypassing compatibility checks. Blocked on protected branches (returns 400).
- **Shared Contract Diff Viewer**: New `GET /admin/shared-contract` endpoint and "Shared Contract" tab in the endpoint detail modal on the Services page. Shows a diff between source (protected branch) and current (feature branch) YAML, owner service badge, and handles no-divergence state.

## [1.0.1] - 2026-05-07

### Fixed
- **Shared Contract Collision**: Resolved a critical bug where independent services with identical endpoint paths (e.g., `/notification`) incorrectly shared a single contract. Contracts are now explicitly scoped by `(branch_name, service_id)`, ensuring each service maintains compatibility only with its own endpoints.
- **Database Schema**: Refactored `shared_contracts` table to use `(branch_name, service_id)` as the uniqueness constraint for both SQLite and PostgreSQL, replacing the previous global `branch_name`-only scope.

### Added
- **Cross-Service Testing**: Expanded the automated integration test suite (`itest.sh`) with dedicated scenarios verifying endpoint independence across different services.

## [1.0.0] - 2026-05-02

### Breaking Changes
- **Database Migration Squash**: All legacy database migrations have been squashed into a single `20240430000000_initial_schema.sql`.
  - **IMPORTANT**: This makes direct upgrades from `v0.13.x` impossible without manual intervention. Users must either nuke their existing database or manually reconcile their schema.
  - This change was necessary to fix critical PostgreSQL production issues and establish a stable baseline for `1.0.0`.

### Major Changes
- **Migration Squashing**: Consolidated all database migrations into a single initial schema for both SQLite and PostgreSQL. This resolves issues with "previously applied but modified" migrations and simplifies fresh installations.
- **PostgreSQL Stability**: Fixed a critical `name[] = text[]` operator error in PostgreSQL migrations.
- **Robust Data Deletion**: Implemented `ON DELETE CASCADE` across all major foreign key relationships, ensuring reliable cleanup of dependent data (branches, endpoints, versions, etc.) during deletion operations.
- **Shared Contract Schema**: Established the `shared_contracts` table with `branch_name`-based scoping in the initial schema.

### Added
- **PostgreSQL Testing**: Integrated `testcontainers` for automated PostgreSQL integration testing. The test suite now verifies full API flows against a real PostgreSQL instance.

## [0.13.2] - 2026-04-30

### Fixed
- **Security Update**: Resolved a `cargo audit` vulnerability (`RUSTSEC-2025-0111` in `tokio-tar`) and warning (`RUSTSEC-2025-0134` in `rustls-pemfile`) by bumping the `testcontainers` and `testcontainers-modules` dev-dependencies to their latest versions.
- **LDAP Debugging**: Added detailed error feedback to the admin dashboard for LDAP connection failures. The UI now displays the specific error message from the backend and provides a troubleshooting guide for common LDAP issues.
- **UI Test Reliability**: Fixed a critical mismatch in element IDs (`#admin-dashboard` instead of `#admin-panel`) in Playwright smoke tests. Hardened tests by clearing `localStorage` and `sessionStorage` before runs and using unambiguous selectors, and added automatic dismissal of the "Reload" banner.
- **Security & CSRF**: Implemented a functional CSRF protection mechanism with appropriate bypasses for authenticated API clients and login routes, hardening the frontend/backend interface.
- **UI Testing**: Corrected a regression in Playwright smoke tests where an invalid element ID (`#user-display-name`) and improper wait logic caused false negatives in login verification.
- **CI Hardening**: Resolved "Connection Refused" errors in Playwright tests by explicitly decoupling compilation from service startup and increasing health check timeouts in GitHub Actions and SourceHut.
- **CI Resilience**: Hardened GitHub Actions workflows against disk space issues by adding automated cleanup of pre-installed runner software and optimizing Rust caching with `Swatinem/rust-cache`.
- **Robust CI Tooling**: Switched to `taiki-e/install-action` for installing `cargo-audit` and `cargo-tarpaulin`. This is more reliable than manual binary installation and significantly reduces CI build times and disk usage.
- **Git Maintenance**: Added `test-results/` to `.gitignore` to prevent Playwright artifacts from being tracked.
- **Automated CI Integration**: Enhanced CI pipelines for both GitHub and SourceHut:
    - **Integration Testing**: Integrated `scripts/itest.sh` into GitHub Actions and SourceHut `.build.yml` to verify the full API lifecycle on every push.
    - **UI Automation**: Added Playwright-based UI smoke tests to GitHub Actions, including automated browser dependency management.
    - **Fixed Task Runners**: Corrected the modern task runners (`justfile`, `package.json`) to use direct commands, resolving issues with broken `cargo` aliases in CI environments.
- **21st-Century Automation**: Replaced the legacy `Makefile` with modern alternatives:
    - **Cargo Aliases**: Integrated standardized task automation directly into `cargo` via `.cargo/config.toml` (`cargo fmt-check`, `cargo lint`).
    - **Justfile**: Added `justfile` for modern, clean task execution.
    - **NPM Orchestration**: Expanded the root `package.json` to coordinate tasks across the entire polyglot monorepo.
- **Standardized Test Scripts**: Added npm scripts to `package.json` for consistent local verification.
- **Enhanced `itest.sh`**: Integrated `cargo fmt --check` into the integration test suite to ensure all contributions follow the project's formatting standards.
- **ETag Support for Require**: Implemented server-side ETag generation and `If-None-Match` validation for all `/require` and `/require-bundle` endpoints. This enables client-side caching (e.g., in the Maven plugin) to avoid redundant downloads when API specifications are unchanged.
- **Cache Health Monitoring**: Enhanced the `CachedSpecRepository::cache_stats` API to provide accurate, real-time statistics including entry counts and memory usage by ensuring internal cache maintenance tasks are flushed before reporting.
- **Maven Plugin Automation Scripts**: Introduced a new `scripts/` directory in `SanshainMaven` containing demonstration and automation scripts (`demo.sh`, `setup-demo.sh`, `provide.sh`, `require.sh`).
- **Standardized Configuration Examples**: Added `settings-example.xml` in `SanshainMaven/scripts` to demonstrate how to securely manage Sanshain credentials using Maven settings and environment variables.
- **Multi-Type API Support Demo**: The Maven demo project now showcases simultaneous support for OpenAPI, AsyncAPI, and Protocol Buffers (gRPC) specifications managed via a single `sanshain.yaml`.
- **Comprehensive Integration Test Suite**: Introduced `scripts/itest.sh`, a bash-based integration test suite that verifies the full lifecycle of service operations (Auth, Provider, Consumer, Admin, Observability, and Shared Contract Rollback) with assertions and summary reporting.
- **Interface Consistency Tests**: Introduced a new suite of integration tests in `tests/interface_test.rs` that strictly validate JSON response structures for administrative endpoints, preventing regressions where raw values (booleans/integers) are returned instead of expected JSON objects.
- **UI Smoke Testing Suite**: Added a Playwright-based smoke testing framework in `tests/ui/smoke.test.js` to automate UI validation, including landing page rendering and admin settings persistence.
- **Comprehensive Admin OpenAPI Spec**: Expanded `api.yaml` to include all administrative endpoints, serving as a single source of truth for the entire API.
- **Improved Git Maintenance**: Hardened `.gitignore` to cover SQLite temporary files, JetBrains workspace state, local environment files, and tool-specific temporary folders, ensuring a cleaner repository state.

### Changed
- **Nuke Database Behavior**: Refactored `nuke_database` into a "factory reset" operation. It now preserves configuration (protected branches, settings) while wiping all transient data (services, endpoints, dependencies, non-admin users). Added transaction support for atomicity.
- **Backend API Standardization**: Hardened all administrative endpoints (including nuke operations and settings toggles) to consistently return JSON objects. For example, `/admin/nuke/branch/{branch}` now returns `{"deleted": count}` instead of a raw integer.
- **Content Security Policy**: Updated CSP to allow Tailwind CSS and jsDelivr CDNs, restoring UI functionality across all service pages including Services, Clients, Graph, Reports, and Observability.
- **Image Robustness**: Added explicit `width` and `height` attributes to critical UI images (logo, landing page graphics, account icons) across all pages to prevent layout shifts and oversized images when CSS/JS is slow or blocked.
- **Code Quality Rules**: Strengthened the AI development rules around KISS refactoring, dead-code and unused-file cleanup, duplicate setup removal, coverage targets, and required security checks.

### Fixed
- **Database Deletion Integrity**: Fixed `FOREIGN KEY` constraint failures in `delete_branch` and `delete_service` by ensuring all dependent records (including `service_spec_versions`) are cleaned up before primary record deletion. Wrapped these operations in transactions for atomicity.
- **Admin Settings Persistence**: Fixed an issue where "developer mode", "local user registration", and "auto-approve" settings were not persisting in the UI. The backend API now returns these boolean settings as JSON objects (e.g., `{"dev_mode": true}`) instead of raw boolean values, matching the frontend expectations.
- **Proto Splitting Robustness**: Replaced brittle byte-index service parsing with boundary-safe service-block extraction and added edge-case tests for non-ASCII headers and malformed service blocks.
- **Integration Test Maintainability**: Consolidated duplicated integration-test application-state setup into one shared helper.
- **PostgreSQL Migration Safety**: Hardened the `20240316000000_api_type` PostgreSQL migration so it drops legacy unique constraints by their constrained columns instead of relying on fragile auto-generated constraint names, ensuring production PostgreSQL databases can safely support multiple API types per endpoint/dependency key.
- **Dependency Deduplication Migration Coverage**: Added regression coverage for the NULL-endpoint dependency deduplication migration and clarified that it keeps the newest inserted duplicate row before enforcing the partial unique index.

### Security
- **Hardened YAML Parsing**: Migrated from the deprecated `serde_yaml` to `serde_yaml_ng`, a maintained and community-trusted fork. This addresses security audit findings and ensures continued support for OpenAPI/AsyncAPI parsing.
- **HTTP Security Headers**: Implemented standard security headers across all API and page routes, including `Content-Security-Policy`, `X-Content-Type-Options`, `X-Frame-Options`, and `Referrer-Policy`.
- **Zero Unsafe Verification**: Verified that the service source code contains zero `unsafe` blocks, achieving maximum memory safety for all internal logic.

## [0.13.1] - 2026-04-27

### Added
- **DDD Hexagonal Architecture**: refactored the entire service from a monolithic state into a clean Domain-Driven Design structure. Logic is now separated into Domain (models/ports), Application (services), Infrastructure (adapters), and Presentation (Axum handlers) layers.
- **Centralized Error Handling**: implemented a robust error management system using `thiserror` and Axum's `IntoResponse`, ensuring consistent and helpful error messages across the API.
- **Modern Rust 2024 Features**: migrated to Rust 2024 edition, utilizing `let_chains` and other modern language features for cleaner code.

### Changed
- **Isolation Report Redesign**: Replaced bullet-point lists in the Service Isolation Report with well-formatted markdown tables showing network connections with Target, Protocol, and Port columns. AsyncAPI connections now route through the central message service (KAFKA) instead of showing direct client-to-service links.
- **Report Viewer Flexible Layout**: Widened the report viewer container from `max-w-5xl` to `max-w-7xl` and added horizontal scrolling for tables with long service names. Table cells no longer wrap, ensuring readability with long paths.
- **Service Discovery Page Split**: Split the monolithic `service.html` (1693 lines) into four standalone pages — `services.html`, `clients.html`, `graph.html`, `reports.html` — each served as a first-level route. Shared utilities extracted into `js/discovery.js`. Old `/service.html` URLs redirect to the correct new page for backward compatibility.
- **Landing Page Redesign**: Replaced central link cards on the home page with a visual "How it Works" graphic explaining the Provide -> Manage -> Require lifecycle.
- **Protocol Support Visibility**: Added a new section highlighting support for OpenAPI, AsyncAPI, and Protobuf with icons.
- **Improved Navigation**: Updated the top banner to link the logged-in username directly to the account management page.
- **Code Quality & Maintenance**: eliminated AI-generated anti-patterns, duplicate logic, and primitive obsession. Manual library-call re-implementations were replaced with standard library or crate calls.
- **Unified Logic Consolidation**: consolidated shared logic between JSON and HTMX handlers in the Application layer, improving maintainability and reducing code duplication.
- **Security Hardening**: improved authentication middleware and ensured sensitive fields (like LDAP passwords) are properly redacted in responses.
- **Dependency Refresh**: updated core dependencies to their latest versions, including `axum` 0.8, `rand` 0.10, and `argon2` 0.5.

### Fixed
- **Admin API Routes**: Fixed a bug where several admin endpoints (client branches, endpoint YAML/versions) were missing from the router, causing 404 errors in the service discovery UI.
- **Service Discovery Page Robustness**: Fixed a bug where navigating directly to Reports or Graph views via URL hash would result in empty branch selectors. All discovery views (Services, Clients, Reports, Graph) are now fully autonomous and ensure their required data is loaded independently.
- **Integration Test Alignment**: resolved all 35/35 integration test failures by aligning the new architecture with legacy API contracts and behavior.
- **Graph Protocol Icons for Clients**: Fixed missing protocol icons (AsyncAPI/Protobuf) on client nodes in the dependency graph. Client tags are now derived from their dependency edge `api_type`, so clients using messaging or gRPC protocols display the correct icons.
- **Observability Metrics Link**: Restored the Prometheus endpoint at `/metrics`, fixing the broken raw metrics link from the observability page and adding regression coverage so the route cannot silently disappear again.
- **Admin Navigation and User Settings**: Restored the missing Observability link on the landing/info banner, fixed consistent active-page highlighting across the top navigation, re-enabled admin password changes by restoring the `/auth/change-password` route, and exposed the auto-acknowledge/auto-approve new users toggle in the admin UI.
- **Root Password Change Session Flow**: Fixed password changes to rotate the authenticated session and return a fresh token so `root` stays signed in after updating the password and can immediately continue using the admin/account pages without getting stuck on an invalidated session.
- **Password Change Logout Bug**: Fixed the password change forms on both the account and admin pages so that entering an incorrect current password shows a clear "Current password is incorrect" error instead of silently logging the user out and preventing re-login.
- **Logout Redirect**: Fixed logout redirecting to the non-existent `/index.html` instead of `/`, which caused a 404 after signing out.
- **Deep-Link Infinite Loading**: Fixed the services page showing an infinite loading screen when navigating via deep-links (e.g., clicking a client's "resolved → service" link). The `showServiceBranchEndpoints` and `showServiceBranches` functions now properly manage the loader overlay.
- **Admin Link Visibility**: The Admin navigation link in the top banner is now hidden for non-admin users and only shown when the logged-in user has admin privileges.
- **Cargo Audit Vulnerability**: Added `.cargo/audit.toml` to ignore RUSTSEC-2023-0071 (`rsa` crate Marvin Attack), a transitive dependency via `sqlx-mysql` that is never used at runtime since the project only uses SQLite and PostgreSQL backends. No upstream fix is available.
- **SQLite Migration Ordering**: Fixed the `20240316000000_api_type` SQLite migration so it drops the dependent `dependencies` table before rebuilding `endpoints`, avoiding foreign-key failures during startup migrations on existing databases.

## [0.13.0] - 2026-04-25

### Changed
- **Unified Navigation Banner & Footer**: harmonized the shared header across the info, admin, dashboard, account, and discovery views. The Sanshain logo now consistently links to `/`, the banner includes quick links to Discovery and Admin, and the right side consistently shows sign-in or username/logout state. Footers now include direct links to the GitHub repository and the project license.
- **Discovery Navigation Restoration**: expanded the shared banner links to include direct entry points for Services, Clients, Graph, and Reports, and taught `service.html` to honor `#clients`, `#graph`, and `#reports` deep links so those views are reachable again from every page.
- **Project License**: switched the project licensing metadata and `LICENSE` file content to Apache License 2.0.
- **AsyncAPI PUB-Only Provide**: the `/provide/asyncapi` endpoint now only stores PUB (publish/send) operations. SUB (subscribe/receive) operations are silently filtered out with a warning log. Subscribers should declare their dependencies in `sanshain.yaml` `requires` instead.
- **Circular Dependency Color**: changed circular dependency edge color in the dependency graph from red to purple (`#a855f7`) to clearly distinguish it from the orange missing dependency color.
- **Bidirectional PUB/SUB Edges**: connections between two services that have both PUB and SUB operations are now rendered as dotted lines with no arrows on either side, visually distinguishing bidirectional messaging from directional dependencies.
- **Virtual KAFKA Node**: when any AsyncAPI dependency exists in the graph, a virtual "KAFKA" node (with `messaging` tag, rendered as a rectangle with an oil drum `🛢️` emoji) is automatically added. All services involved in AsyncAPI connections are linked to it with blue dashed "register" lines (no arrows), visually distinct from PUB/SUB bidirectional edges, providing a clear visual hub for Kafka-based message-driven communication.

### Added
- **Multi-Publisher Conflict Detection (Problem 2)**: implemented a shared contract mechanism for non-protected branches. When multiple services provide the same endpoint (e.g., shared AsyncAPI channels), the first provide establishes a "source" version. Subsequent modifications by any service must be backward-compatible with the source. If a service (owner) maintains a modification, other services' changes must be backward-compatible with the owner's version. This ensures that concurrent development on the same branch doesn't lead to breaking contract conflicts.
- **Optimistic Concurrency Control (Problem 3)**: implemented version-based concurrency control for the `provide` endpoints. Each service/branch now tracks a monotonic `spec_version`. Provide requests can include an optional `base_version`; if the server's current version has advanced beyond the base, the request is rejected with a `409 Conflict` to prevent overwriting concurrent changes.
- **Provide Response Body (Problem 4)**: the `provide`, `/provide/asyncapi`, and `/provide/proto` endpoints now return a `202 Accepted` response with a JSON body containing the new `version`, a SHA-256 `content_hash` of the specification, and a summary of changes (inserts, updates, deletes).
- **Client-Side Caching Support (Problem 5)**: the server now skips specification processing and version increments if the provided content's hash matches the stored version's hash. This enables client-side plugins to implement efficient skip-if-unchanged logic.
- **Require-Side Caching**: implemented standard HTTP caching via `ETag` and `If-None-Match` headers for all require endpoints (`/require`, `/require-bundle`). This allows client plugins to skip re-downloading and re-processing specifications if they haven't changed since the last build.
- **Simplified Dependency Graph Nodes**: replaced complex node shapes (hexagon, diamond, cylinder, octagon) with standard rectangles for all services. Added clear symbols (emojis and SVG icons) to distinguish specialized services: `🛢️` (oil drum) for Kafka (AsyncAPI/messaging), `⛓️` (chains) for gRPC/Proto, and `!` in the top-left for missing services.
- **Improved Kafka Visualization**: renamed the virtual "MESSAGING" node to "KAFKA", renamed "Messaging" tag to "Kafka", and replaced the scaled Kafka logo with a more recognizable `🛢️` emoji.
- **Enhanced Register Lines**: changed the "messaging-register" dashed lines from grey to blue for better visibility and distinction.
- **Removed Hypothetical Tags**: removed the visual distinction (unique colors/shapes) and legend entries for "database" and "infrastructure" tags to simplify the graph and focus on actual communication protocols.
- **Updated Graph Legend**: the legend now reflects the new symbol-based notation, including the oil drum emoji for Kafka and the chains emoji for gRPC.

### Documentation
- **API Specification Update**: updated `api.yaml` with the new `base_version` request field and the `ProvideResponse` structure for all provide endpoints.
- **CI Integration Guide**: added a detailed section on **Optimistic Concurrency & Caching** to `docs/ci-integration.md`, explaining how to use `base_version` and `content_hash` to optimize pipelines and prevent overwrites.
- **README Update**: updated the core `README.md` with new payload examples, response structures, and explanations for content-based skipping and multi-publisher conflict detection.
- **Client Configuration Guide**: updated `docs/sanshain-yaml.md` with the new `baseVersion` field for optimistic concurrency, documented the provide response JSON format, and added a section on how to implement require-side caching in client plugins.

### Fixed
- **Consistent Banner Navigation**: fixed the shared banner rollout so all main views expose the same useful navigation targets, including direct access to Services, Clients, Graph, and Reports instead of forcing users back through the info page.
- **License Link Availability**: fixed the previously dead `/LICENSE` link in the shared footer so the project license opens correctly from the UI.

## [0.12.0] - 2026-04-23

### Added
- **AsyncAPI 3.x Support**: the service now supports both AsyncAPI 2.x and 3.x specifications. AsyncAPI 3.x documents (which use top-level `operations` with `action: send/receive` instead of `publish`/`subscribe` on channels) are now correctly parsed and split into per-operation snippets.
- **Markdown Report Viewer**: added a dedicated `report-viewer.html` page that renders markdown reports as beautifully formatted HTML using `marked.js`. Reports now open in a styled viewer with a header, copy-to-clipboard, and download buttons instead of displaying raw markdown in the browser. Both the Service Isolation Report and Full Dependency Report use the new viewer. Report button colors are now consistent (indigo-600).
- **Admin Nuke Buttons**: added bulk-delete ("nuke") actions for services, clients, non-admin users, and the entire database in the admin dashboard. Each action requires typing an exact confirmation phrase (e.g., `DELETE ALL SERVICES`) in a modal dialog to prevent accidental data loss. Skull/danger emoji emphasize the destructive nature of these operations.
- **Admin Search/Filter for Services & Clients**: added real-time search/filter input fields to the services and clients lists in the admin dashboard, with item counts and scrollable containers for large lists.
- **Danger Zone Section**: added a dedicated "Danger Zone" section at the bottom of the admin dashboard for the full database nuke operation, styled with red borders and warning text.
- **Nuke API Endpoints**: added `POST /admin/nuke/services`, `/admin/nuke/clients`, `/admin/nuke/users`, and `/admin/nuke/database` endpoints, all requiring exact confirmation text in the request body.
- **Missing Endpoint Graph Visualization**: dependency edges targeting unresolved/missing endpoints are now rendered as orange dashed lines with orange arrowheads in the custom dependency graph. Services where ALL inbound edges are missing are displayed as orange hexagonal nodes, providing immediate visual feedback on unresolved dependencies.
- **Graph Legend Updates**: added legend entries for missing dependency edges (orange dashed) and missing service nodes (orange hexagon).
- **Integration Tests for Missing Endpoints**: added tests verifying that clients with only missing endpoint dependencies appear in the client list, and that duplicate NULL endpoint_id dependency rows are properly deduplicated.

### Fixed
- **Duplicate NULL Endpoint Dependencies**: fixed a SQLite bug where the `ON CONFLICT` clause on the `dependencies` table never fired for rows with `endpoint_id IS NULL` (SQLite treats NULLs as distinct for UNIQUE constraints). Added a partial unique index and split the upsert logic to handle NULL and non-NULL endpoint_id separately, preventing duplicate dependency rows.
- **Dark Mode Graph Toolbar Visibility**: fixed the graph filter toolbar row and its buttons being invisible/unreadable in dark mode. Added dark-mode CSS overrides for the toolbar background (`bg-slate-100/50`), hover states, focus tag pills, and label text colors.
- **Report Navigation**: reports now open in the same tab instead of a new tab, so the "Back to Dashboard" link in the report viewer works as expected.
- **Missing Nuke Buttons in Admin Dashboard**: the nuke buttons (Nuke Users, Nuke Services, Nuke Clients, Danger Zone / Nuke Database) were present in the static HTML file but missing from the Askama template actually served at `/admin.html`. Added all nuke buttons, the Danger Zone section, the nuke confirmation modal, and the nuke JS functions to `templates/admin.html`.
- **Protected Branch Nuke Warning**: branch delete buttons in the admin dashboard now distinguish between protected and feature branches. Protected branches are highlighted with a red background, shield icon, and a prominent "☠️ Nuke" button with an extra warning confirmation. Feature branches retain the simple "Delete" button.
- **Branches Not Visible in Admin Dashboard**: service branches in the Services & Clients tab were hidden behind a small toggle arrow and not loaded by default. Branches are now easily expandable with a single click on the toggle arrow.
- **Infinite Loading Screen on Graph Page**: fixed an issue where the dependency graph page could get stuck on the loading screen if the graph data fetch failed or returned empty results. The loader is now properly dismissed in all code paths.

### Added
- **Nuke Branch Across All Services**: added a new section in the admin dashboard (Services & Clients tab) that allows deleting a specific branch from every service at once. Enter a branch name and confirm to remove it globally, eliminating the need to delete branches one service at a time. Backed by a new `POST /admin/nuke/branches/{branch}` endpoint.
- **Nuke Branch Autocomplete**: the branch name input for the "Nuke Branch Across All Services" action now features autocomplete, suggesting existing branch names fetched from the server for faster and error-free selection.
- **Client Branches in Admin Dashboard**: clients in the admin dashboard now have expandable branch lists, matching the service branch UI. Click the toggle arrow on any client to view its branches.
- **PUB/SUB Bidirectional Legend Entry**: added a "PUB/SUB bidir." entry to the graph legend with a dashed line style to document the new bidirectional messaging edge rendering.
- **Legend Hover-to-Highlight**: hovering over any legend entry in the dependency graph now highlights matching nodes or edges and dims everything else, making it easy to visually isolate specific node roles (client, service, tags) or edge types (circular, missing, PUB/SUB).

## [0.11.1] - 2026-04-22

### Added
- **Enhanced Graph Filtering**: added quick filter toggle buttons (OpenAPI, AsyncAPI, Proto) to the dependency graph toolbar. Users can now selectively hide or show service dependencies based on their protocol.
- **Improved Observability & Logging**: added detailed logging for specification processing.
    - Providing invalid YAML now logs the full erroneous input content at the `WARN` level to facilitate debugging of client-side issues.
    - Detailed `DEBUG` logs now report why specific endpoints are considered unchanged during a `provide` operation.
    - Successful `provide` operations now log a concise `INFO` summary of the changes applied (inserts, updates, deletes).
    - Database adapter operations (`apply_spec_changes`) now log the number of changes and individual operations at the `DEBUG` level for both SQLite and PostgreSQL backends.
- **Graph Edge Visualization**: implemented asynchronous arrow start and end points (66% outbound, 33% inbound) to reduce overlap and improve readability of complex dependency structures.
- **Unified Log View**: removed separation between important and standard logs in the observability dashboard. All logs are now displayed in a single unified stream, sorted chronologically from oldest (top) to newest (bottom).
- **Japanese Branding**: added Japanese characters for "Sanshain" (サンシャイン) and "Soka" (そうか) to the root banner, with automatic switching between the two versions based on the active theme.
- **Dark Mode Rebranding**: renamed the dark mode "Socke" gimmick to "SOKA" (Japanese for "I see").
- **Technical Performance Tuning**: exposed several internal parameters via environment variables for production tuning, including database pool sizes (`MAX_POSTGRES_CONNECTIONS`, `MAX_SQLITE_CONNECTIONS`), SQLite busy timeouts, background cleanup intervals, and in-memory buffer sizes.
- **Performance Optimization**: optimized OpenAPI specification processing with an 87% performance gain. `split_openapi` is now ~8x faster by using direct object model traversal instead of redundant YAML serializations.
- **Bulk Repository Operations**: introduced `find_endpoints_bulk` and `record_dependencies_bulk` to minimize database roundtrips during client requirement bundling.
- **N+1 Frontend Optimization**: refactored the admin dashboard to fetch services and their branches in a single bulk call, eliminating the N+1 request bottleneck for large service counts.
- **High-Performance Database Indexing**: added critical indices for branch, endpoint, and dependency lookups to ensure sub-millisecond query times.
- **Criterion.rs Benchmarking**: integrated `Criterion.rs` for reliable micro-benchmarking of hot paths and documented results in `README.md`.
- **Expanded Benchmarks**: added benchmarks for `split_asyncapi`, `split_proto`, `normalize_path`, `generate_diff`, and `check_backward_compatibility` to the Criterion suite for comprehensive performance tracking.
- **Static Regex Compilation**: replaced per-call `Regex::new()` in `normalize_path` (2 regexes) and `split_proto` (1 regex) with `LazyLock` statics, yielding a ~50% improvement in `split_openapi` throughput.
- **In-Memory Spec Cache**: added a high-performance, memory-bounded in-memory cache layer (`CachedSpecRepository`) using the `moka` crate. The cache sits between the application services and the database, dramatically reducing DB round-trips for hot read paths (provide, require, require-bulk, reports, graph). Features include lazy fill on cache miss, write-through invalidation on every DB write, weighted byte-size eviction (TinyLFU + LRU), configurable memory limit via `CACHE_MEMORY_MB` env var (default 256 MB), admin UI for runtime configuration and cache stats, and a JSON stats endpoint for observability.
- **Graph Focus Tag Cloud**: replaced the single-service focus input with a multi-service tag cloud. Users can add multiple services as tags (Enter key), each with an × remove button. All tagged services and their direct peers are drawn. Removing the last tag restores the full graph.
- **Viewport-Sized Graph Canvas**: the graph SVG now fills the available browser viewport height with fit-to-view scaling and centering, eliminating page-level scrolling. Navigation is done entirely via built-in zoom/pan. The canvas auto-resizes on window resize.
- **Graph Toolbar Reorganization**: moved Circular and Protocol toggle buttons to the right side of the toolbar, grouped with Direction/Copy/Download. The left side now contains only the Focus tag cloud and input.
- **Configurable Instance ID**: added support for the `INSTANCE_ID` environment variable to allow overriding the randomly generated unique ID for a service instance.
- **Custom Prometheus Endpoint**: introduced the `PROMETHEUS_ENDPOINT` environment variable, allowing administrators to customize the metrics scraping path (defaults to `/metrics`).
- **Configurable Static Assets Directory**: added the `STATIC_DIR` environment variable to allow serving web assets from a custom directory.
- **Enhanced Initial Admin Setup**: the initial root user can now be pre-configured via `INITIAL_ADMIN_USERNAME` and `INITIAL_ADMIN_PASSWORD` environment variables. The startup message now also dynamically includes the correct `BIND_ADDRESS`.
- **Configurable Session Duration**: added `LOGIN_SESSION_DURATION_HOURS` to allow customizing how long user sessions remain valid (defaults to 24 hours).
- **Flexible Log Capture Filtering**: introduced `CAPTURE_LOG_FILTER` to allow tuning the level and scope of logs captured in the in-memory observability buffer independently from the main stdout logs.
- **Simplified `sanshain.yaml` Format**: relocated `serviceName` to the root of the configuration file and replaced protocol-specific file fields (`openApiFile`, `protoFile`, etc.) with a single, generic `file` parameter. `apiType` now defaults to `openapi` if omitted.
- **Multiple Provides Support**: updated `docs/sanshain-yaml.md` to support a `provides` list in `sanshain.yaml`, allowing a single service to publish multiple API specifications simultaneously.
- **Extended Configuration Example**: updated the main `sanshain.yaml` example in `docs/sanshain-yaml.md` to demonstrate a multi-protocol configuration supporting OpenAPI, AsyncAPI, and gRPC/Proto simultaneously.
- **Unified Client Configuration**: updated `docs/sanshain-yaml.md` with detailed support and examples for AsyncAPI and gRPC/Proto in the `sanshain.yaml` format.
- **Protocol-Specific Examples**: added comprehensive examples for providing and requiring AsyncAPI channels and gRPC methods, including instructions on how to call the endpoints.
- **AsyncAPI v2→v3 Upgrade Guide**: added a version compatibility section to `docs/sanshain-yaml.md` documenting the key differences between AsyncAPI 2.x and 3.x (operation mapping, channel identifier resolution), the restriction around channel `address` vs key name in v3, and a step-by-step migration checklist.
- **Spec-to-YAML Matching Guide**: added a comprehensive "How Matching Works" section to `docs/sanshain-yaml.md` with detailed side-by-side examples showing exactly how OpenAPI paths, AsyncAPI channels, and Proto services/methods from spec files map to `sanshain.yaml` `path` and `method` fields, including a quick-reference table.

### Security
- **Removed pre-created admin session token**: the initial admin setup no longer creates a long-lived session token (previously valid until 2099) or prints it to stderr. This eliminates the risk of tokens leaking through log aggregation systems (Loki, etc.). Admins must now log in via `POST /login` with the printed credentials to obtain a session token. The `INITIAL_ADMIN_TOKEN` environment variable is no longer supported.

### Fixed
- **Docker Release Build**: fixed the release Docker build by ensuring database migrations are included in the Docker build context. The release workflow now copies migrations alongside static assets, and `Dockerfile.release.template` references the correct context-relative path.
- **Resolved CVE-2023-0071 (rsa/Marvin Attack)**: completely eliminated the `rsa` vulnerability by removing the `sqlx-mysql` dependency. Switched to manual `FromRow` implementation and runtime migrations to allow dropping the `sqlx/macros` feature.
- **Resolved CVE-2026-0104 (rustls-webpki)**: updated `rustls-webpki` to `0.103.13` to fix a reachable panic in certificate revocation list parsing.
- **Improved Code Quality**: ensured 100% `cargo clippy` compliance and zero unsafe code (outside of standard CSP headers).
- **Reduced Binary Size & Dependencies**: dropped the heavy `sqlx-macros` and `sqlx-mysql` dependencies, leading to faster compile times and a smaller security surface area.

## [0.10.0] - 2026-04-22

### Added
- **AI Clippy & Error Handling Rules**: added stricter rules to `ai/ai-rules.md` forbidding `unwrap()` in production code and requiring `cargo clippy` verification for all changes.
- **Improved Error Type**: implemented `Display` and `Error` traits for `AppError` for better error reporting and idiomatic integration with the standard library.
- **gRPC/Proto Support**: added support for `.proto` files. Services can provide their Proto definitions via `POST /provide/grpc`, and clients can require individual methods via `GET /require/grpc`.
- **Protocol Demo Script**: added `demo_protocols.sh` to demonstrate AsyncAPI and gRPC/Proto integration and unified dependency tracking.
- **Protocol-Aware Dependency Tracking**: the service now tracks and displays the protocol (OpenAPI, AsyncAPI, Proto) for all endpoints and dependencies in the UI and reports.
- **Enhanced Require-Bundle**: the `/require-bundle` endpoint now supports an optional `api_type` parameter to bundle AsyncAPI or Proto snippets.
- **Lenient Path Matching**: introduced normalized path matching to handle common differences in OpenAPI path definitions and client requirements. The service now collapses redundant slashes, trims whitespace, and ignores path variable names (e.g., `/api/{id}` matches `/api/{userId}`) by using a universal placeholder during lookup.
- **Normalized Path Database Indexing**: added a `normalized_path` column to the `endpoints` and `dependencies` tables with a database index to ensure O(log N) lookup performance for lenient matching.
- **Auto-Approve Users**: added an "Auto-Approve Users" toggle in the admin dashboard (User Management tab). When enabled, self-registered users are automatically approved and can log in immediately without manual admin intervention.
- **Authorized User Discovery Access**: non-admin authorized users (any logged-in user) can now access service discovery data and view the dependency graph. Read-only discovery endpoints were moved to a less restrictive authentication layer while preserving admin-only access for destructive operations.
- **Improved Graph Node Readability**: significantly increased the base font size (13px → 16px) and node dimensions in the custom dependency graph to improve readability. Text wrapping now uses a larger line height and wider estimated character widths for better centering within the adapted node boxes.
- **Graph SVG Download**: enabled the download and copy-to-clipboard buttons for the custom dependency graph. Users can now export the interactive graph as a high-quality SVG file or copy the SVG markup directly.
- **Autobahn Flow Layout**: reorganized nodes within each graph rank to follow a logical "client-to-server" flow. Nodes are aligned into global lanes based on their architectural roles (Client Only, Both, Service Only), ensuring that the "leftest" nodes of the same role are consistently aligned across all ranks, eliminating zig-zag patterns. Increased the gap between role groups to further improve visual separation.
- **System Reports Section**: introduced a dedicated "Reports" section in the service discovery UI. This centralizes access to system-wide reports like the Service Isolation Report and Markdown Report, organized by branch. Redundant links were removed from service and graph views to improve navigation clarity.
- **Service Isolation Report**: added a new markdown report that lists all outbound service-to-service communication in a table-per-service format. The report identifies which target services each service "talks" to, including placeholder columns for port and protocol as required by compliance auditors. Available via `GET /report/isolation` and through the new Reports section.
- **Snoozing Cat Loader**: added a playful, cat-themed loading animation that appears during long-running tasks like graph generation or service list fetching.
- **Improved UI Stability**: eliminated "login flicker" by hiding main content by default and using a full-screen loading overlay until authentication state is confirmed.
- **Advanced Dependency Graph UI**: improved the dependency graph interface by moving the legend to a sticky side panel and introducing a new toolbar row for advanced filtering.
- **Graph Redraw & Filtering**: added "Show All" and "Circular Dependencies" redraw options.
- **Graph Focus Mode**: added a service-specific focus mode with autocomplete support that filters the graph to show only a selected service and its direct neighbors.
- **Optimized Graph Toolbar**: consolidated graph controls (orientation toggle, copy, download) into a unified toolbar for better ergonomics.
- **SOKA Dark-Mode Gimmick**: introduced a "SOKA" theme gimmick that automatically rebrands the service from "Sanshain" to "SOKA" and swaps the sun logo for a "SOKA" image when dark mode is enabled.

### Fixed
- **Startup Robustness**: replaced several `expect()` calls in `src/main.rs` with graceful termination, proper logging, and improved signal handling (Ctrl+C and SIGTERM).
- **Graceful LDAP Error**: replaced a risky `expect()` in the LDAP provider with proper error propagation.
- **Clippy Compliance**: resolved several clippy warnings including `needless_borrows_for_generic_args`, `trim_split_whitespace`, and `derivable_impls`.
- **Refactored Too-Many-Arguments**: replaced the 8-argument `record_dependency` method in the `SpecRepository` trait with a parameter object (`RecordDependencyParams`) to comply with clippy's complexity limits.
- **Startup Panic on Port In Use**: replaced `unwrap()` on `TcpListener::bind` with graceful error handling and a helpful hint when the port is already in use.
- **Graph Layout Crash**: fixed a "nodeW is not defined" reference error in the dependency graph renderer caused by stale fixed-size layout remnants.

### Removed
- **Dependency Graph Clustering**: removed the structural clustering and brick-staggering layout. While intended to reduce noise, the automatic grouping was found to be confusing and unpredictable in many architectural scenarios. The graph now uses a cleaner, simplified layout while preserving the Autobahn role-based grouping.

## [0.9.0] - 2026-04-20

### Added
- **Demo 3 Scenario — Google Cloud Online Boutique**: added `demo3.sh`, a CLI-registration script that provisions the 11-service "Online Boutique" (a.k.a. Hipster Shop) e-commerce microservices architecture published by Google at [GoogleCloudPlatform/microservices-demo](https://github.com/GoogleCloudPlatform/microservices-demo). All services are registered on a dedicated `google` branch (overridable via `DEMO3_BRANCH`), so the scenario can be viewed side-by-side with `demo.sh`/`demo2.sh` (`main` branch) by switching the branch selector in the service UI — the dependency graph reloads automatically with the selected branch's topology. The public source is cited in the script header.
- **Brand Logo (Sonne)**: integrated the `sonne.png` brand image across the UI and documentation. The image was moved from `templates/` (where it was not being served) to `static/images/sonne.png` so it is exposed via the `ServeDir` at `/images/sonne.png`. The logo now appears in the shared layout footer, the landing page nav + hero, the admin / account / service page navs, the admin and account login screens, and at the top of `README.md`.
- **Dependency Graph Clustering**: implemented structural clustering for the custom dependency graph. Services sharing the same set of clients are now automatically grouped into dashed "Cluster" boxes to reduce visual noise in large-scale scenarios like `demo2.sh`.
- **Intelligent Cluster Naming**: added an algorithm that identifies global "noise" words (common prefixes/suffixes) across all services and filters them out to generate concise, meaningful labels for clusters (e.g., "ETL" or "ML"). Labels are omitted if no distinctive common words are found.
- **Improved Graph Spacing & Compaction**: updated the Dagre layout with significantly increased rank spacing. Implemented a "bricks in a wall" vertical and horizontal staggering effect to "compact" large clusters into overlapping multiple rows, drastically reducing horizontal space while keeping standalone services on a clean, single line per rank.
- **Structured Per-Rank Repacking**: added a math-based post-layout step that treats each rank as a 1D packing problem. Standalone nodes and clusters (as single blocks with their compacted width) are re-packed left-to-right with a uniform gap around each rank's original midpoint, reclaiming the horizontal space freed by cluster compaction and eliminating visual misalignment between clustered and non-clustered rows.
- **Elegant Curved Edge Routing**: replaced the stale Dagre polyline waypoints (which were routing around pre-compaction node positions and creating chaotic detours) with freshly-computed cubic Bezier curves. Top-to-bottom edges now use vertical tangents proportional to rank distance for a smooth "river" flow, while same-rank/reverse edges use a lateral S-curve bow so arrows never cut through nodes.
- **Graph Direction Pivot**: added a toggle button next to the graph mode selector to flip the dependency graph between vertical (top→bottom) and horizontal (left→right) orientation. The whole compaction, brick-staggering, cluster-bounds and Bezier-tangent pipeline is now rank-axis parametric, so both orientations render with the same quality.
- **Dagre Compound Graph Support**: migrated the custom graph renderer to use Dagre's compound graph layout for stable cluster positioning.

### Fixed
- **Horizontal Graph Node Overlap**: in horizontal (LR) mode, nodes on the same rank were overlapping along the Y axis because the Dagre `nodesep` and the brick-layout flow-axis gaps were sized for the TB orientation (where the flow axis is X, not Y). Made `nodesep`, `GAP`, `BRICK_GAP` and `BRICK_DR` direction-aware so LR layouts get proper vertical separation between stacked nodes and bricks.
- **Vertical Cluster Y-axis Overlap**: in vertical (TB) mode, clustered nodes staggered into the "brick" second row had only 5px Y clearance because the rank-axis stagger (`BRICK_DR`) was 45px while node height is 40px. Increased `BRICK_DR` in TB to 70px so staggered bricks now have a comfortable 30px vertical gap.
- **Dependency Graph Z-index**: fixed an issue where cluster boxes were overlapping arrows by reordering SVG rendering. Clusters are now drawn in the background behind edges and nodes.
- **Admin UX - Developer Mode Visibility**: moved the "Developer Mode" (auth bypass) toggle from the "System Config" tab to the "User Management" tab in the admin dashboard for better discoverability and logical grouping. Added a clearer "Auth Bypass" warning badge.
- **Graph Toolbar Visibility**: the Vertical/Horizontal direction toggle is now only shown when the custom "Graph" mode is active (it has no effect on Mermaid/Detailed views), and the Copy/Download buttons (which export the Mermaid code) are now only shown in Mermaid/Detailed modes — eliminating the misleading UI where all three buttons were visible regardless of the active mode.
- **Horizontal Cluster X-axis Overlap**: in horizontal (LR) mode, clusters were still heavily overlapping because the brick-row stagger (`BRICK_DR=90`) was smaller than the 160px node width along the rank axis, so the second brick row sat on top of the first, and the 180px `ranksep` left no room for the stagger to push into the gap between ranks. Raised LR `BRICK_DR` to 200 (nodeW + 40px clearance) and LR `ranksep` to 260 so staggered cluster members no longer overlap each other or the neighbouring rank.
- **Horizontal Cluster Layout — No Brick Weaving**: in horizontal (LR) mode the brick-weaving pattern was causing cluster members to spread along the X axis into the next rank; switched LR clusters to a straight single-column stack along the flow (Y) axis with no rank-axis stagger. Cluster members now sit neatly under each other, making large clusters like the ETL pipeline much easier to read in horizontal view. TB (vertical) mode still uses the 2-row brick pattern to keep horizontal footprint compact. LR `ranksep` relaxed from 260 → 200 accordingly.
- **Horizontal Layer Gap Tightened**: reduced LR `ranksep` further from 200 → 110 now that brick weaving is gone on the rank (X) axis, bringing rank columns closer together for a denser, more readable horizontal graph while still leaving room for the Bezier edge curvature between layers.

## [0.8.1] - 2026-04-19

### Added
- **Complex Scenario Demo**: added `demo2.sh`, a realistic scenario with 30 services representing a complex data pipeline and ML system with central orchestration and infrastructure wrappers.

### Fixed
- **Release workflow and binary naming**: fixed the GitHub Actions release failure by updating all references from the legacy `sanshain_service_bin` name to the new idiomatic `sanshain_service` name.
- **Project architecture alignment**: ensured Dockerfile and documentation are fully aligned with the binary-library separation refactor.

## [0.8.0] - 2026-04-19

### Changed
- **Admin Dashboard Refactoring**: reorganized the admin page into a tabbed interface (Observability, User Management, System Config, Services & Clients).
- **Dependency Updates**: updated core dependencies to their latest major/minor versions (askama v0.15, similar v3, sysinfo v0.38, sha2 v0.11) and refreshed the lockfile.
- **Security & Safety Verification**: confirmed zero unsafe code usage via `cargo geiger` and performed a security sweep with `cargo audit`. Acknowledged a known vulnerability in `rsa` (via `sqlx-mysql`) with no current upstream fix, noting it does not impact the service's runtime as MySQL is not used.

### Added
- **AI Clippy Rule**: added a mandatory rule for AI agents to run `cargo clippy` and verify tests for every task involving code changes.
- **Security Audit**: performed a comprehensive security audit covering SQL injection, path traversal, access control, and web security headers. Findings documented in `ai/security-audit.md`.
- **Process-aware Uptime**: added process uptime tracking to the observability dashboard to distinguish between service restarts and system-wide uptime.
- **System Observability Dashboard**: added a new "System Observability" section to the admin dashboard with real-time monitoring and debugging tools.
- **In-memory Log Buffer**: implemented a 100-message ring buffer that captures application logs in real-time with level filtering.
- **Live System Statistics**: added real-time tracking of CPU, memory, uptime, and request/failure counters using `sysinfo`.
- **Improved Request Tracking**: focused request and failure counters on business logic endpoints, excluding admin and static traffic.
- **Dynamic Debug Tracing**: introduced toggleable debug flags for "Business Logic" and "Admin/User Activity" to enable detailed tracing at runtime.
- **Custom Tracing Layer**: implemented a custom `tracing-subscriber` layer to intercept logs and populate the in-memory buffer.
- **Request & Failure Counters**: added a global middleware to track total requests and 5xx failures for high-level health monitoring.
- **Transactional specification updates**: `provide` operations now apply all database changes within a single transaction to ensure data and history sync.
- **SQLite reliability tuning**: optimized SQLite with WAL mode, normal synchronous mode, and a 5-second busy timeout for better concurrent performance.
- **Service-specific Fallback Branch**: introduced per-service custom fallback branches prioritized during endpoint resolution.
- **Service Detail Enhancement**: updated the Admin UI to allow configuring fallback branches for each registered service via an inline form.
- **Enhanced Log Viewer**: expanded log viewer height and added a "Copy Logs" button for easier troubleshooting.

### Fixed
- **Security Dependency Updates**: resolved multiple high and medium severity vulnerabilities identified by `cargo audit`.
  - Upgraded `ldap3` to `v0.12.1` to fix vulnerable/unmaintained `ring` `v0.16.20`.
  - Upgraded `rand` to `v0.10.1` to resolve soundness issues in `v0.8`/`v0.9`.
  - Downgraded `argon2` to stable `v0.5.3` to avoid yanked dependencies (`digest`, `password-hash`) in `v0.6.0-rc.8`.
  - Resolved vulnerabilities in `rustls-webpki` and `time` via `cargo update`.
- **Code Quality & Maintenance**: resolved all remaining `clippy::type_complexity` and `clippy::too_many_arguments` issues by introducing parameter objects and database row structs, eliminating the need for `#[allow]` annotations.
- **Improved AuthMode parsing**: implemented `std::str::FromStr` for `AuthMode` for better idiomatic string parsing.
- **Optimized OpenAPI splitting**: pre-calculates a component dependency graph, reducing complexity from O(N*M) to O(N+M) for faster updates.
- **Improved Backward Compatibility checking**: validates compatibility once for the entire specification, eliminating O(N*M) redundancy.
- **LDAP Server URL validation**: added basic validation for LDAP server URLs to ensure valid protocols and host formats, mitigating SSRF risks.
- **Date/Time library migration**: replaced manual date formatting with the `chrono` library throughout the application service layer.
- **CSRF Token Memory Leak & Security**: replaced `HashSet` with a `HashMap` that tracks creation time and prunes tokens older than 24 hours.
- **CSRF Bypass for API Tokens**: requests using `Authorization: Bearer` headers now bypass CSRF protection for easier automation.
- **Event-driven Long-polling**: replaced the busy-wait loop in `/require` with a `tokio::sync` watch/broadcast mechanism for immediate wake-ups.
- **Improved error handling and robustness**: replaced unsafe `.unwrap()` calls in critical paths with proper error handling and descriptive `.expect()`.
- **Prometheus Metrics**: integrated `axum-prometheus` to expose standard HTTP metrics at the `/metrics` endpoint.
- **Structured JSON Logging**: added support for JSON log format via the `LOG_FORMAT=json` environment variable.
- **Kubernetes Deployment**: added a full set of Kubernetes manifests and Kustomization support in `deploy/kubernetes/`.
- **LDAP Injection Vulnerability**: added filter escaping for usernames in the LDAP authentication provider to prevent injection attacks.
- **Admin page config switches missing after login**: fixed a bug where dashboard fragments wouldn't render immediately after login without a refresh.
- **Integration Test Stability**: resolved a race condition and panic in integration tests caused by multiple Prometheus recorder registrations.

## [0.7.0]

### Added
- **Backward compatibility checking for protected branches**: instead of rejecting all YAML changes on protected branches, the service now parses and compares the old and new OpenAPI specs structurally. Backward-compatible changes (adding optional fields, new schemas, new endpoints) are accepted; breaking changes (removing fields, changing types, removing response codes or schemas) are rejected with a descriptive error.
- **Endpoint version history**: every backward-compatible update on a protected branch records a new version with the full YAML content and a unified diff from the previous version. New `GET /endpoint-versions` API endpoint returns the version history for a given endpoint (query params: `servicename`, `branch`, `path`, `method`).
- **`endpoint_versions` database table**: new migration adds version tracking storage for both SQLite and PostgreSQL backends.
- **Version history & diff UI**: when viewing an endpoint with multiple versions, the modal now shows a tabbed interface with "Current YAML" and "Version History" tabs. The history tab lists all versions with expandable YAML view and diff-from-previous buttons, plus a compare tool to diff any two arbitrary versions using client-side LCS diff with color-coded added/removed lines.
- **Dark/light mode toggle**: a 🌙/☀️ button in the navigation bar lets users switch between light and dark themes. Preference is stored in a cookie (`sanshain_theme`) and persists across sessions and pages.
- **Dedicated read-only admin endpoints for the UI**: three new read-only admin endpoints replace the previous pattern of abusing `/require` for YAML previews: `GET /admin/endpoint-yaml` (fetch YAML content), `GET /admin/endpoint-versions` (fetch version history), and `GET /admin/services/{name}/branches/{branch}/endpoints` (list endpoints for a service branch). This eliminates the `_viewer` ghost client issue and enforces proper separation between business APIs and UI data access.
- **Stale UI detection**: each page now checks the server's version and instance ID on load. When the server has been restarted or updated, a yellow banner appears offering a one-click reload, eliminating the need to manually clear browser cache.
- **Custom interactive dependency graph (MVP)**: added a new dagre-based SVG graph view as the default dependency visualization, replacing Mermaid as the primary view. Features topological top-down layout (clients on top, services below), color-coded nodes (client-only, service-only, both), red dashed edges for circular dependencies, hover tooltips showing HTTP method and path on edges, click-to-highlight connected subgraph (dims unrelated nodes), and mouse wheel zoom + drag pan. Mermaid and Detailed views remain available via a view-mode toggle. Copy and Download buttons adapt to the active view (SVG export for custom graph, `.mmd` for Mermaid).

- **Cross-navigation between services and clients**: the "N clients" badge on service endpoints now shows a dropdown listing each client with a click-to-navigate link. The "resolved" badge on client endpoints now links back to the providing service endpoint. This makes it easy to explore the dependency graph directly from the endpoint views.

### Fixed
- **Dependency graph filtering**: fixed over-aggressive JOIN that hid valid endpoints from the dependency report/UI. Now uses LEFT JOIN with a WHERE filter so dependencies are shown unless the target endpoint is explicitly soft-deleted.
- **Diff view readability**: stored diffs now render with colored add/remove spans instead of unstyled black text on dark background.
- **Service endpoints not visible in UI**: the service detail page was fetching endpoints only from the `/report` endpoint (dependency graph + unused), which meant services with no client dependencies (e.g., dry-run-service) showed "No endpoints found". Now fetches the authoritative list from `/admin/services/{name}/branches/{branch}/endpoints` and merges report data for client/usage info.
- **Dry-run mode no longer creates database records**: `provide` and `require` with `dry_run=true` previously called `ensure_service`/`ensure_branch`/`ensure_client` which created service, branch, and client records as a side effect. Now uses read-only `find_service`/`find_branch` lookups so dry-run is truly side-effect-free.
- **Graph zoom/pan not centering on mouse cursor**: zoom via mouse wheel now correctly centers on the cursor position, and panning moves at the expected speed. Previously, the coordinate conversion between screen pixels and SVG viewBox space was missing, causing the graph to drift down-right when zooming.

## [0.6.0]

### Added
- **Dry-run mode for provide and require**: all three endpoints (`/provide`, `/require`, `/require-bundle`) now accept a `dry_run` parameter (boolean, in JSON body or query string). When `true`, the request validates everything (YAML parsing, conflict detection, endpoint lookup) but does not persist any data — no specs are stored, no client dependencies are recorded. This enables CI pipelines to test whether a feature branch would be valid against the main branch before allowing a PR to be merged.
- **YAML viewer copy & download buttons**: the paginated YAML display on the service overview page now includes "Copy" (clipboard) and "Download" (`.yaml` file) buttons for easy content export.
- **Graph view copy & download buttons**: the dependency graph view now includes "Copy" (clipboard) and "Download" (`.mmd` file) buttons to export the generated Mermaid code.

### Changed
- **Descriptive errors for provide conflicts**: `/provide` now returns a descriptive error message in the response body on 409 Conflict, including the method, path, branch, and service name (e.g., "DTO changed for GET /users on protected branch 'main' of service 'my-svc'").
- **Descriptive errors for missing endpoints**: `/require` and `/require-bundle` now return the missing endpoint details (method, path, service name, branch) in the response body instead of a bare 404/400 status. `/require-bundle` with partially missing endpoints now returns 404 (was 400) with a list of all missing endpoints, helping clients identify which endpoints were removed on the service side.

### Fixed
- **Phantom services in service list**: services that were only referenced by client dependencies (via `/require`) but never had specs uploaded no longer appear in the services list with 0 branches.
- **Phantom clients in client list**: clients whose dependencies were removed (e.g., after deleting a service) no longer appear in the clients list with 0 branches.

## [0.5.1]

### Fixed
- **Broken navigation links on landing page**: the index page linked to `/admin`, `/account`, and `/services` which had no matching routes. Added redirect routes for `/account` → `/account.html` and `/services` → `/service.html`, and changed the admin link to point to `/admin.html` (since `/admin` is reserved for the API namespace).
- **Unhelpful error on server unreachable**: login and registration forms showed a raw browser "NetworkError" when the server was not running. Now displays a clear "Server is not reachable" message. Added show/hide password toggle buttons to all password fields.
- **Docker container ignores Ctrl+C**: the container kept running (as "unhealthy") after pressing Ctrl+C because PID 1 did not handle signals. Added `tini` as init process in both Dockerfiles, `init: true` in docker-compose template, and graceful shutdown signal handling (SIGINT/SIGTERM) in the server.
- **Aggressive browser caching of static files**: updated JS/HTML was not picked up by browsers without a hard reload. Added `Cache-Control: no-cache, must-revalidate` header to all static file responses so browsers always revalidate with the server.
- **CSP blocked htmx from unpkg.com**: the Content-Security-Policy `script-src` directive did not include `https://unpkg.com`, causing the browser to block the htmx script on the admin dashboard.

## [0.5.0]

### Added
- **Web frontend modularisation (Phase 1)**: extracted shared Askama layout template (`templates/layout.html`) with nav, footer, and common CSS/JS. Landing page (`index.html`) and dashboard now extend the layout. Created `static/js/common.js` with shared fetch helpers, CSRF token management, HTML escaping, and confirm modal logic. Refactored `admin.html`, `account.html`, and `service.html` to use `common.js` instead of duplicating ~60 lines of JS each.
- **Endpoint pruning on provide**: when a new spec is uploaded via `POST /provide`, endpoints present in the previous spec but missing from the new one are now removed. On protected branches, removed endpoints are soft-deleted (marked `deleted`) so that re-introducing them later is rejected as a contract violation. On feature branches, removed endpoints are hard-deleted and can be freely re-added.
- **Stale dependency pruning**: dependency rows are now timestamped with `last_seen_at` (updated on every `/require` or `/require-bundle` call). A background task (hourly, alongside branch cleanup) deletes dependency rows older than a configurable max-age (default 30 days). Admins can configure via `GET/POST /admin/settings/dependency-max-age` and trigger immediate cleanup via `POST /admin/settings/dependency-cleanup`.
- **htmx-powered admin dashboard (Phase 2)**: replaced ~500 lines of vanilla JavaScript DOM manipulation in `admin.html` with htmx attributes and server-rendered Askama HTML fragments. All dynamic sections (users, services, clients, settings toggles, protected branches, auth config, cleanup controls) are now loaded and updated via `hx-get`/`hx-post`/`hx-delete` attributes that swap HTML fragments from `/fragments/admin/*` routes. Only ~80 lines of JS remain for login/logout flow, LDAP test, auth config save, and password change modal.

### Fixed
- **Duplicate dependencies**: added UNIQUE constraint on the dependencies table and `INSERT OR IGNORE` / `ON CONFLICT DO NOTHING` to prevent duplicate endpoint entries when clients re-register the same dependency.
- **Graph branch selector**: replaced hardcoded `branch=main` in the dependency graph with a dynamic branch dropdown populated from all known service branches, fixing "No dependencies found" when the branch name differs.
- **Node.js 20 deprecation warnings**: set `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24=true` in the release workflow to silence GitHub Actions Node.js 20 deprecation annotations.

## [0.4.4]

### Fixed
- **CI build cache fix**: removed `target/` directory from the cargo cache to prevent stale proc-macro artifacts (`zerofrom_derive`) from causing cross-compilation failures.

## [0.4.3]

### Fixed
- **aarch64 cross-compilation CI fix**: replaced manual musl cross-compiler download (musl.cc is unreliable) with `cross-rs/cross`, the standard Rust cross-compilation tool that handles all toolchains via Docker containers.

## [0.4.2]

### Changed
- **Release workflow tag trigger**: the GitHub Actions release workflow now triggers automatically on `vX.X.X` version tags in addition to manual `workflow_dispatch`.

## [0.4.1] - 2026-04-01

### Fixed
- **Cross-compilation fix**: aarch64-unknown-linux-musl builds now use the correct musl cross-compiler toolchain instead of glibc, fixing linker errors with undefined symbols (`open64`, `stat64`, etc.).

## [0.4.0] - 2026-04-01

### Added
- **Branch max-age auto-cleanup**: non-protected branches are automatically deleted after a configurable period of inactivity (default: 30 days). A background task runs hourly. Admins can configure the max-age via `GET/POST /admin/settings/branch-max-age` and trigger immediate cleanup via `POST /admin/settings/branch-cleanup`.

### Fixed
- **Gzip request decompression**: the server now decompresses gzip-encoded request bodies (`Content-Encoding: gzip`), fixing failures when clients (e.g., Maven plugin) upload specs with compression enabled.

### Changed
- **Multi-architecture release builds**: GitHub Release now publishes Linux binaries for both `x86_64` and `aarch64`. Docker images are built as multi-platform manifests (`linux/amd64`, `linux/arm64`) and pushed to GHCR. Windows and macOS are not supported.
- **Release binary naming**: binaries use standard architecture names (`sanshain-linux-x86_64`, `sanshain-linux-aarch64`) instead of Docker-style `amd64`/`arm64`.

## [0.3.0]

### Added
- **`POST /require-bundle` endpoint**: request multiple endpoints from a single service in one call and receive a single merged OpenAPI YAML with deduplicated schemas/components. Solves the problem of duplicate DTOs when clients (e.g., Java/Maven) require multiple endpoints that share the same models.
- **`sanshain.yaml` client configuration format**: documented standard config file format for client plugins (Maven, Gradle, Cargo, etc.) covering provide, require, and require-bundle settings. See `docs/sanshain-yaml.md`.
- **Server-side gzip compression**: responses are automatically gzip-compressed when clients send `Accept-Encoding: gzip`. Enabled via `tower-http` `CompressionLayer`. The `compression: true` option in `sanshain.yaml` is now functional.


## [0.2.0] - 2026-03-26

### Changed
- **OpenAPI splitting now includes only referenced schemas**: each endpoint snippet contains only the `components/schemas` (and other component types) that are actually referenced by that operation, resolved transitively. Previously all schemas were included in every snippet.

### Added
- **LDAP authentication support**: new Auth Mode selector (Dev / Local / LDAP) on the admin dashboard.
- `AuthMode` enum and `LdapConfig` model in the domain layer; `AuthProvider` port trait for pluggable authentication.
- `LdapAuthProvider` adapter (ldap3 crate) with bind-and-search authentication and group-based admin detection.
- `LocalAuthProvider` adapter wrapping existing Argon2 password verification.
- Auth-mode and LDAP config CRUD services in the application layer (`get_auth_mode`, `set_auth_mode`, `get_ldap_config`, `set_ldap_config`, `test_ldap_connection`, `login_with_provider`).
- `GET /api/admin/auth-config`, `PUT /api/admin/auth-config`, and `POST /api/admin/auth-config/test` admin API endpoints.
- Login handler dispatches to the active auth provider; LDAP users are auto-provisioned as shadow accounts.
- Admin UI: Authentication section with radio buttons, LDAP configuration form, and "Test Connection" button.
- Bind password is redacted (`****`) in API responses; re-submitting `****` preserves the stored password.
- Unit tests for auth mode, LDAP config validation, provider dispatch (mock), and connection testing.
- Integration test for auth-config API endpoints (CRUD, validation, auth requirement).
- PostgreSQL database backend as an alternative to SQLite, selectable via `DATABASE_URL` environment variable.
- `PostgresSpecRepository` adapter with full feature parity to the SQLite adapter.
- `DatabaseRepo` enum-based dispatch layer for runtime database backend selection.
- PostgreSQL migration script (`src/infrastructure/migrations/postgres/`).
- Admin dashboard "Database Configuration" section showing current backend and (masked) connection URL.
- `GET /admin/settings/database` endpoint returning current database backend info.
- Documentation: PostgreSQL setup guide in `docs/getting-started.md` (Docker, Docker Compose, bare metal) and Database Configuration section in `docs/administration.md`.

## [0.1.1] - 2026-03-14

### Added
- `ai/ai-rules.md` with Rust and service development best practices for AI-assisted development.
- `docs/` Detailed User doc started.
- `docs/user-guide.md` — Day-to-day usage guide covering concepts, web UI navigation, dependency reports, and build tool plugin overview (links to individual tools will be added as they become available).

### Changed
- `demo.sh` now registers multiple services and clients (with feature branches) to populate a realistic dependency graph for UI testing; verbose YAML output replaced with a concise line-count summary.
- `ai/plan.md` consolidated from ~200 lines to ~50 lines; completed items grouped into a summary, only open tasks listed individually.

### Fixed
- Release workflow now builds with `x86_64-unknown-linux-musl` target so the binary runs correctly on Alpine-based Docker images (fixes "no such file or directory" error).

## [0.1.0] - 2025-03-13

### Added
- Initial release of Sanshain Service.
- `POST /provide` endpoint for uploading OpenAPI specifications.
- `GET /require` endpoint for retrieving per-endpoint YAML snippets with dependency tracking.
- `GET /report` and `GET /report/markdown` endpoints for dependency reports.
- OpenAPI splitting logic using the `openapiv3` crate.
- Immutable endpoint path policy with idempotency support.
- Feature branch fallback to `master` on `/require`.
- Long-polling support with configurable timeout on `/require`.
- Web Dashboard for browsing services, branches, and dependencies.
- SQLite database with automatic migrations.
- Integration tests for provide, require, and report flows.
- DDD Hexagonal/Onion Architecture with Domain, Application, and Infrastructure layers.
- `SpecRepository` trait (port) for persistence abstraction.
- `SqliteSpecRepository` adapter implementing the repository trait.
- Application service layer with use-case functions (`provide_spec`, `require_endpoint`, `generate_report`, `render_report_markdown`).
- Thin Axum handlers delegating to application services.
- Unit tests for OpenAPI splitting logic, application services (with mock repository), and markdown report rendering.
- Protected branch configuration: `main` and `master` are protected by default (immutable endpoints).
- Feature branch exception: on non-protected branches, endpoint DTOs can be updated freely.
- Admin API for managing protected branches (`GET/POST /admin/protected-branches`, `DELETE /admin/protected-branches/:pattern`).
- Admin API for data management: list and delete services (`GET/DELETE /admin/services/:name`), branches (`GET/DELETE /admin/services/:name/branches/:branch`), and clients (`GET/DELETE /admin/clients/:name`).
- AGPL-3.0 License.
- `GET /health` endpoint for liveness/readiness probes.
- Multi-stage `Dockerfile` (build in Rust Alpine, run in Alpine).
- `Dockerfile.release.template` for building Docker images from pre-compiled binaries during release.
- `docker-compose.release.template.yaml` for running the published Docker image with a database volume.
- `.dockerignore` to optimize Docker build context.
- SourceHut CI pipeline (`.build.yml`): build and test on Alpine Linux.
- Per-adapter migration structure (`src/infrastructure/migrations/sqlite/`) with `run_migrations()` on `SqliteSpecRepository`.
- Session-based authentication with Argon2 password hashing and 256-bit random session tokens.
- Automatic root admin user creation on first start (password printed to stderr).
- Auth endpoints: `POST /auth/login`, `POST /auth/logout`, `GET /auth/me`, `POST /auth/change-password`.
- Dev mode toggle (`POST /admin/settings/dev-mode`): when enabled, non-admin API endpoints are open without authentication; when disabled (default), all API endpoints require a valid session.
- Admin endpoints always require a valid admin session token.
- Configurable bind address via `BIND_ADDRESS` environment variable (default `0.0.0.0:3000`).
- Initial admin setup message now includes a URL (`http://localhost:3000/admin.html`) for changing the password.
- Upgraded all dependencies to latest releases: axum 0.7→0.8, sqlx 0.7→0.8, tower 0.4→0.5, tower-http 0.5→0.6, rand 0.8→0.9, openapiv3 2.0→2.2, argon2 0.5→0.6.0-rc.7.
- Admin dashboard now fetches and sends CSRF tokens for all state-changing requests (POST/DELETE).
- `api.yaml` — Hand-written OpenAPI 3.0.3 specification for the client-facing `/provide` and `/require` endpoints, intended as the contract for all client plugins (Maven, Gradle, Cargo, Go, npm, etc.).

#### API Token Management
- API token management for programmatic/CI access: `POST /auth/tokens` (create), `GET /auth/tokens` (list), `DELETE /auth/tokens/{id}` (revoke).
- Tokens use `san_` prefix (e.g., `san_a1b2c3...`) for easy identification; only SHA-256 hash stored in DB.
- Raw token shown only once at creation time; tokens have configurable expiry (1–3650 days, default 365).
- Auth middleware accepts both session cookies and `Authorization: Bearer san_...` API tokens.
- User dashboard page (`/dashboard`) with Askama server-side templates for token management UI.
- User account page (`/account.html`) — web frontend for self-registration, login, password change, and API token creation/management.
- Landing page (`/index.html`) with service info, version display, and links to Admin Dashboard, Account, and Service Overview pages.
- `GET /version` endpoint returning the service version from `Cargo.toml`.
- One-time token display modal with copy-to-clipboard and Maven `settings.xml` usage hint.
- Introduced Askama 0.13 for server-side HTML templating (compile-time checked, auto-escaped).

#### User Management
- Local user self-registration (`POST /auth/register`) — disabled by default, admin enables via `POST /admin/settings/local-users`.
- Registered users require admin approval before login (prevents unauthorized access).
- Admin endpoints for user management: list (`GET /admin/users`), approve (`POST /admin/users/{id}/approve`), delete (`DELETE /admin/users/{id}`).
- `GET /admin/settings/local-users` to check local users setting status.
- Admin dashboard UI: Local User Registration toggle, Users list with approve/delete actions and status badges (admin, approved, pending).

#### Observability
- Added structured logging for all failed REST endpoint calls (warn-level for client errors, error-level for internal errors) to aid debugging.
- Added HTTP request/response tracing via `tower-http` `TraceLayer` for full request lifecycle visibility.
- Default log level changed from `debug` to `info`; configurable via `RUST_LOG` environment variable (e.g., `RUST_LOG=sanshain_service=debug,tower_http=debug`).
- Service overview page now dynamically discovers all provided services and branches instead of only querying the `main` branch.
- Client drill-down view in service page: browse clients → branches → endpoints → YAML content, with search/filter support.
- Service drill-down view: browse services → branches → endpoints (with used/unused status and client counts) → paginated YAML preview, with search/filter support.
- Paginated YAML viewer for large OpenAPI files (80 lines per page) used in both service and client YAML views.
- New admin API endpoints: `GET /admin/clients/{name}/branches` and `GET /admin/clients/{name}/branches/{branch}/endpoints` for client dependency drill-down.

#### Graph View
- Redesigned dependency graph: unified node model where services that are also clients appear as a single node (no artificial client/service split).
- Top-down tree layout (`graph TD`) for clearer hierarchy visualization.
- Cycle detection with red-colored edges and a warning banner when circular dependencies exist.
- Detailed view toggle: labels each edge with endpoint path and HTTP method.
- Color-coded legend distinguishing client-only, service-only, and dual-role nodes.
- Improved mermaid theming with custom colors, fonts, and stroke styles.

#### DevOps
- GitHub Actions CI workflow: build and test on every push and pull request.
- GitHub Actions Release workflow: manually triggered via GitHub UI to create a release with Linux binary, Dockerfile, docker-compose.yaml, and CHANGELOG.
- Docker image built from release template (pre-compiled binary) and pushed to GitHub Container Registry (ghcr.io) on release.
- Release includes a ready-to-use `Dockerfile` and `docker-compose.yaml` (with correct image version) generated from templates.
- README updated with initial admin password setup procedure and installation options (source, binary, Docker).
