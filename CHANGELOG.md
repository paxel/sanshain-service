# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.20.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
