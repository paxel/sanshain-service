# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.25.1]

### Security
- LDAPS connections, webhook deliveries and the OIDC login offer post-quantum key exchange (X25519MLKEM768) first, on the aws-lc-rs crypto provider instead of ring ([san-1087](https://github.com/paxel/sanshain-service/issues/228)).
- Dependencies updated, among them rustls 0.23.49, serde-saphyr 3, openid 0.26 and the Prometheus metrics crates ([san-1087](https://github.com/paxel/sanshain-service/issues/228)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
