# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.0]

### Added
- The secret key can be changed by restart: with the old key in `SANSHAIN_SECRET_KEY_OLD` (or `SANSHAIN_SECRET_KEY_OLD_FILE`) beside the new one in `SANSHAIN_SECRET_KEY`, the start reseals every stored secret with the new key ([san-1086](https://github.com/paxel/sanshain-service/issues/225)).

### Fixed
- A retired system can no longer change its system annotations: a provide, require or bundle that would is refused with `409` and `rule: system_retired`, a catalog push stores none and answers `recorded: false`, and a retired Producer's changed AsyncAPI provide gets `system_retired` instead of a subscription conflict ([san-1085](https://github.com/paxel/sanshain-service/issues/224)).
- After a wrong or missing secret key, the admin page's banner stays until every stored secret is entered again, a change of the key no longer loses a secret saved while it runs, webhook deliveries waiting during a change of the key are no longer failed, and a key that does not open the stored secrets is reported as wrong also when no check value is stored ([san-1084](https://github.com/paxel/sanshain-service/issues/223)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
