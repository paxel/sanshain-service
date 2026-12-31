# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.4]

### Changed

- Corporate best practices is written for the architect who sets Sanshain up for an organisation and adds six decisions: service-account tokens for pipelines, the compatibility check in the pull request build, the origin of every version, Products from a Helm umbrella chart, retiring instead of deleting, and what operations must supply (secret key, first start, verified image) ([san-1126](https://github.com/paxel/sanshain-service/issues/277)).
- Using the API says which credential every kind of route takes, that a `read_only` token is refused on provide, require and catalog push, what each `rule` of a `409` asks a build to do, which status codes come without a JSON body, and what a require answers ([san-1125](https://github.com/paxel/sanshain-service/issues/276)).
- The Reference chapter's start page says what Sanshain is, lists its six chapters in reading order with what each holds and who reads it, and now says what the code already does: three of the pages are generated, not two (REST API, Maintenance API and Architecture), only the REST API and Maintenance API pages are checked against the code by a test, and the tests behind the configuration, permissions, clients and breaking-change tables compare only the names in the first column ([san-1128](https://github.com/paxel/sanshain-service/issues/279)).
- The Benchmarking page is written for contributors and measured again on 2.25.4: it says what each of the seven benchmarks measures and on what input, that the OpenAPI ones run on the growing `api.yaml` and now take tens of milliseconds, which parts (AsyncAPI 3.x, the AsyncAPI and proto compatibility checks, the viewer's diff) are not measured, and how to compare a change against a saved baseline ([san-1127](https://github.com/paxel/sanshain-service/issues/278)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
