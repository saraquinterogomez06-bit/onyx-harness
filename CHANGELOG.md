# Changelog

## [0.2.5](docs/release-0.2.5.md) &middot; Preview

### Added

- Prepare an editable follow-up after an interrupted chat task. Review the affected paths and original request before sending.
- Added a browser regression test and stream ordering and queue tests.

### Improved

- Combine ready stream fragments before desktop delivery, preserving separate draft and confirmed events.
- Surface first-task instructions, provider choices and a walkthrough of recovery in the README.

### Fixed

- A stream of frequent changes could continually restart the history timer. The timer now retains its original deadline across updates.

### Verification

[Read the installed Windows measurements, storage comparison, engine benchmarks and outstanding checks](docs/verification-0.2.5.md).

## Earlier releases

- [0.2.2](docs/release-0.2.2.md)
- [0.2.1](docs/release-0.2.1.md)
- [0.2.0](docs/release-0.2.0.md)
- [0.1.9](docs/release-0.1.9.md)
- [0.1.8](docs/release-0.1.8.md)
- [0.1.6](docs/release-0.1.6.md)
