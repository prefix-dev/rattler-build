# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.30](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.29...rattler_build_jinja-v0.1.30) - 2026-12-17

### Fixed

- update rattler to 0.56 and accept dashed variant versions in `match` ([#3031](https://github.com/prefix-dev/rattler-build/pull/3031))

## [0.1.29](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.28...rattler_build_jinja-v0.1.29) - 2026-12-16

### Other

- update Cargo.toml dependencies

## [0.1.28](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.27...rattler_build_jinja-v0.1.28) - 2026-12-10

### Other

- update Cargo.toml dependencies

## [0.1.27](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.26...rattler_build_jinja-v0.1.27) - 2026-12-03

### Other

- update Cargo.toml dependencies

## [0.1.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.25...rattler_build_jinja-v0.1.26) - 2026-11-16

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.1.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.24...rattler_build_jinja-v0.1.25) - 2026-11-11

### Other

- update Cargo.toml dependencies

## [0.1.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.23...rattler_build_jinja-v0.1.24) - 2026-10-30

### Other

- update Cargo.toml dependencies

## [0.1.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.22...rattler_build_jinja-v0.1.23) - 2026-10-29

### Added

- Update to minijinja 3.0.1, add date/time filters and functions  ([#2880](https://github.com/prefix-dev/rattler-build/pull/2880))

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.1.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.21...rattler_build_jinja-v0.1.22) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.1.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.20...rattler_build_jinja-v0.1.21) - 2026-10-27

### Fixed

- ignore wildcards and build strings when computing variant build-string prefix ([#2893](https://github.com/prefix-dev/rattler-build/pull/2893))

## [0.1.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.19...rattler_build_jinja-v0.1.20) - 2026-10-14

### Other

- update Cargo.toml dependencies

## [0.1.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.18...rattler_build_jinja-v0.1.19) - 2026-10-12

### Other

- update Cargo.toml dependencies

## [0.1.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.17...rattler_build_jinja-v0.1.18) - 2026-10-07

### Other

- turn off gpg signing in git tests ([#2847](https://github.com/prefix-dev/rattler-build/pull/2847))

## [0.1.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.16...rattler_build_jinja-v0.1.17) - 2026-10-06

### Other

- update Cargo.toml dependencies

## [0.1.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.15...rattler_build_jinja-v0.1.16) - 2026-09-30

### Other

- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))
- *(deps)* update cargo dependencies and rattler ([#2829](https://github.com/prefix-dev/rattler-build/pull/2829))

## [0.1.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.14...rattler_build_jinja-v0.1.15) - 2026-09-14

### Other

- update Cargo.toml dependencies

## [0.1.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.13...rattler_build_jinja-v0.1.14) - 2026-08-27

### Other

- update Cargo.toml dependencies

## [0.1.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.12...rattler_build_jinja-v0.1.13) - 2026-08-21

### Other

- update Cargo.toml dependencies

## [0.1.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.11...rattler_build_jinja-v0.1.12) - 2026-08-17

### Added

- add experimental build steps ([#2646](https://github.com/prefix-dev/rattler-build/pull/2646))

### Other

- update the cargo dependency group ([#2732](https://github.com/prefix-dev/rattler-build/pull/2732))

## [0.1.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.10...rattler_build_jinja-v0.1.11) - 2026-07-25

### Added

- add iOS and Android platform support ([#2682](https://github.com/prefix-dev/rattler-build/pull/2682))

## [0.1.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.9...rattler_build_jinja-v0.1.10) - 2026-07-11

### Added

- make SHLIB_EXT available in Jinja templates ([#2612](https://github.com/prefix-dev/rattler-build/pull/2612))

### Fixed

- *(jinja)* negative indexing and slicing on split filter results ([#2644](https://github.com/prefix-dev/rattler-build/pull/2644))

## [0.1.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.8...rattler_build_jinja-v0.1.9) - 2026-06-18

### Added

- update default windows compiler ([#2136](https://github.com/prefix-dev/rattler-build/pull/2136))

## [0.1.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.7...rattler_build_jinja-v0.1.8) - 2026-05-27

### Fixed

- *(jinja)* exhaustively handle CallArg variants in used-variable collection ([#2505](https://github.com/prefix-dev/rattler-build/pull/2505))

## [0.1.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.6...rattler_build_jinja-v0.1.7) - 2026-05-20

### Added

- `git.latest_tag_distance` ([#2484](https://github.com/prefix-dev/rattler-build/pull/2484))

### Fixed

- correct `git.latest_tag_distance` parsing for dashed tag names ([#2491](https://github.com/prefix-dev/rattler-build/pull/2491))

## [0.1.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.5...rattler_build_jinja-v0.1.6) - 2026-04-13

### Fixed

- integers in skip/match conditions from variants.yaml ([#2395](https://github.com/prefix-dev/rattler-build/pull/2395))

## [0.1.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.4...rattler_build_jinja-v0.1.5) - 2026-03-31

### Other

- updated the following local packages: rattler_build_types

## [0.1.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.3...rattler_build_jinja-v0.1.4) - 2026-03-25

### Other

- update Cargo.toml dependencies

## [0.1.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.2...rattler_build_jinja-v0.1.3) - 2026-03-18

### Other

- update Cargo.toml dependencies

## [0.1.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.1...rattler_build_jinja-v0.1.2) - 2026-03-17

### Other

- update mininjinja and remove custom undefined variable handling ([#2300](https://github.com/prefix-dev/rattler-build/pull/2300))

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_jinja-v0.1.0...rattler_build_jinja-v0.1.1) - 2026-03-13

### Other

- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
