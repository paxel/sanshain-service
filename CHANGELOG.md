# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [2.24.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
