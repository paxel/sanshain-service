# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.0]

### Fixed
- After a wrong or missing secret key, the admin page's banner stays until every stored secret is entered again, a change of the key no longer loses a secret saved while it runs, webhook deliveries waiting during a change of the key are no longer failed, and a key that does not open the stored secrets is reported as wrong also when no check value is stored ([san-1084](https://github.com/paxel/sanshain-service/issues/223)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
