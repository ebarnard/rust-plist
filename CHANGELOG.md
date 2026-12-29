# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed
- Reject unknown entities in XML plist elements instead of dropping them, so `<string>a&foo;b</string>` is an error rather than `ab` (#235).

## [1.11.1] - 2026-12-29

### Changed
- Update `quick-xml` to v0.43.0 (#237).

### Fixed
- End ASCII plist block comments at the first `*/`, including `/**/` and comments that end in an even number of `*` (#233).
- Serialize an `Option` in a newtype enum variant in a struct field or at the top level, instead of panicking or returning an error. The variant's value is now always written as `{Some: value}` or `{None: ""}`, so a top-level `Some` written as the plain value by earlier versions no longer deserializes (#240).

## [1.11.0] - 2026-12-20

### Changed
- Add the `stream::DepthLimited` event iterator adapter behind the `enable_unstable_features_that_may_break_with_minor_version_bumps` feature (#220).
- Update `serde` to v1.0.228 (#228).

### Fixed
- Reject plists nested more than 128 levels deep when reading a `Value` or deserializing with Serde, instead of overflowing the stack (#220).
- Read CDATA sections in XML plist `<string>` and `<key>` elements instead of dropping them, and reject CDATA elsewhere, matching Apple's Swift Foundation parser (#226, #227).

## [1.10.5] - 2026-11-27

### Changed
- Read binary object references in chunks rather than one at a time (#217).
- Don't double-allocate when reading binary dictionaries (#218).
- Read binary UTF-16 strings in chunks rather than one code unit at a time (#222).

### Fixed
- Write a large enough object reference size in binary plists with exactly 256 or 65,536 objects (#219).
- End unquoted ASCII plist strings at `=`, `{`, `}` and `(` (#216).
- Fix wording and typos in some doc comments (#221).

## [1.10.4] - 2026-11-16

### Fixed
- Keep the leading `/` of unquoted ASCII plist strings (#211).
- End unquoted ASCII plist strings at a newline (#213).

## [1.10.3] - 2026-10-21

### Changed
- Add tests counting I/O operations when reading binary plists, as a baseline for optimisation (#208).
- Cache small objects of up to 8 bytes when reading binary plists so objects referenced multiple times are only read once (#209).

## [1.10.2] - 2026-10-19

### Changed
- Always buffer ASCII plist reads, improving direct ASCII reader performance (#206).

### Fixed
- Accept `\'` escape in quoted ASCII plist strings (#204).
- Decode quoted ASCII plist strings as UTF-8 (#203).

## [1.10.1] - 2026-09-06

### Changed
- Update `base64` to v0.23.1 (#196).
- Update `quick-xml` to v0.42.0 (#196).
- Update `indexmap` to v2.14.0 (#196).
- Update to Rust 2024 edition (#198).
- Run clippy in CI (#200).

### Fixed
- Don't panic when binary plist dates are out of range (#199).

## [1.10.0] - 2026-07-04

### Changed
- Add `plist!` (#184) and `plist_dict!` (#189) macros.
- Update `quick-xml` to v0.41.0 to fix RUSTSEC-2026-0194 (#190).

### Fixed
- Read binary plists with 24-bit references (#188).

## [1.9.0] - 2026-04-26

### Changed
- Bump MSRV to v1.88 as required by `time` v0.3.47.
- Update `quick-xml` to v0.39.2 (#176).
- Update `time` to v0.3.47 to fix RUSTSEC-2026-0009 (#177).

## [1.8.0] - 2025-09-15

### Changed
- Bump MSRV to v1.81 as required by `time-core` v0.1.6.
- Don't publish test data to crates.io (#164).
- Publish using crates.io Trusted Publishing.

### Fixed
- Read binary plists with 24-bit integer offset tables (#165).

## [1.7.4] - 2025-07-07

### Changed
- Update `quick-xml` to v0.38.
- Run `cargo-semver-checks` on pull requests.

## [1.7.3] - 2025-07-05

### Fixed
- Fail deserialisation if input is not completely consumed (#149).

## [1.7.2] - 2025-06-11

### Changed
- Update `quick-xml` to v0.37.

[1.11.1]: https://github.com/ebarnard/rust-plist/compare/v1.11.0...v1.11.1
[1.11.0]: https://github.com/ebarnard/rust-plist/compare/v1.10.5...v1.11.0
[1.10.5]: https://github.com/ebarnard/rust-plist/compare/v1.10.4...v1.10.5
[1.10.4]: https://github.com/ebarnard/rust-plist/compare/v1.10.3...v1.10.4
[1.10.3]: https://github.com/ebarnard/rust-plist/compare/v1.10.2...v1.10.3
[1.10.2]: https://github.com/ebarnard/rust-plist/compare/v1.10.1...v1.10.2
[1.10.1]: https://github.com/ebarnard/rust-plist/compare/v1.10.0...v1.10.1
[1.10.0]: https://github.com/ebarnard/rust-plist/compare/v1.9.0...v1.10.0
[1.9.0]: https://github.com/ebarnard/rust-plist/compare/v1.8.0...v1.9.0
[1.8.0]: https://github.com/ebarnard/rust-plist/compare/v1.7.4...v1.8.0
[1.7.4]: https://github.com/ebarnard/rust-plist/compare/v1.7.3...v1.7.4
[1.7.3]: https://github.com/ebarnard/rust-plist/compare/v1.7.2...v1.7.3
[1.7.2]: https://github.com/ebarnard/rust-plist/compare/v1.7.1...v1.7.2
