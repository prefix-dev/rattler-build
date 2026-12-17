# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.28](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.27...rattler_build_source_cache-v0.1.28) - 2026-12-17

### Other

- update Cargo.toml dependencies

## [0.1.27](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.26...rattler_build_source_cache-v0.1.27) - 2026-12-16

### Other

- update Cargo.toml dependencies

## [0.1.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.25...rattler_build_source_cache-v0.1.26) - 2026-12-10

### Fixed

- *(test)* route only tested package to temp cache layer and limit concurrent downloads ([#2970](https://github.com/prefix-dev/rattler-build/pull/2970))

### Other

- update rattler to 0.55.13 ([#3020](https://github.com/prefix-dev/rattler-build/pull/3020))

## [0.1.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.24...rattler_build_source_cache-v0.1.25) - 2026-12-03

### Added

- verify Sigstore source attestations from PyPI and GitHub releases ([#2947](https://github.com/prefix-dev/rattler-build/pull/2947))

## [0.1.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.23...rattler_build_source_cache-v0.1.24) - 2026-11-16

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.1.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.22...rattler_build_source_cache-v0.1.23) - 2026-11-11

### Other

- update dependencies and drop getrandom 0.2 pin from playground ([#2934](https://github.com/prefix-dev/rattler-build/pull/2934))

## [0.1.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.21...rattler_build_source_cache-v0.1.22) - 2026-11-02

### Other

- update Cargo.toml dependencies

## [0.1.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.20...rattler_build_source_cache-v0.1.21) - 2026-10-30

### Other

- update Cargo.toml dependencies

## [0.1.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.19...rattler_build_source_cache-v0.1.20) - 2026-10-29

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.1.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.18...rattler_build_source_cache-v0.1.19) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.1.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.17...rattler_build_source_cache-v0.1.18) - 2026-10-27

### Other

- bump sigstore, rattler, webpki and CA roots for eMudhra incident ([#2892](https://github.com/prefix-dev/rattler-build/pull/2892))

## [0.1.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.16...rattler_build_source_cache-v0.1.17) - 2026-10-14

### Other

- update Cargo.toml dependencies

## [0.1.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.15...rattler_build_source_cache-v0.1.16) - 2026-10-12

### Other

- update Cargo.toml dependencies

## [0.1.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.14...rattler_build_source_cache-v0.1.15) - 2026-10-07

### Other

- updated the following local packages: rattler_build_networking

## [0.1.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.13...rattler_build_source_cache-v0.1.14) - 2026-10-06

### Other

- update Cargo.toml dependencies

## [0.1.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.12...rattler_build_source_cache-v0.1.13) - 2026-09-30

### Fixed

- retry source downloads that arrive empty or truncated ([#2823](https://github.com/prefix-dev/rattler-build/pull/2823))

### Other

- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))

## [0.1.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.11...rattler_build_source_cache-v0.1.12) - 2026-09-14

### Fixed

- extract .tbz and .tz2 archives as bzip2 ([#2817](https://github.com/prefix-dev/rattler-build/pull/2817))

## [0.1.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.10...rattler_build_source_cache-v0.1.11) - 2026-08-17

### Added

- read the shared config layer instead of pixi's config files ([#2724](https://github.com/prefix-dev/rattler-build/pull/2724))

## [0.1.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.9...rattler_build_source_cache-v0.1.10) - 2026-07-25

### Added

- use rattler_git's built-in LFS support in the source cache ([#2648](https://github.com/prefix-dev/rattler-build/pull/2648))

### Other

- update dependencies and Rust toolchain to 1.97.1 ([#2679](https://github.com/prefix-dev/rattler-build/pull/2679))

## [0.1.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.8...rattler_build_source_cache-v0.1.9) - 2026-07-11

### Other

- updated the following local packages: rattler_build_networking

## [0.1.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.7...rattler_build_source_cache-v0.1.8) - 2026-06-26

### Other

- updated the following local packages: rattler_build_networking

## [0.1.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.6...rattler_build_source_cache-v0.1.7) - 2026-06-18

### Other

- update rattler to latest releases ([#2559](https://github.com/prefix-dev/rattler-build/pull/2559))
- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))

## [0.1.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.5...rattler_build_source_cache-v0.1.6) - 2026-05-20

### Fixed

- validate source attestations ([#2338](https://github.com/prefix-dev/rattler-build/pull/2338))

### Other

- bump rattler crates and migrate to reqwest 0.13 ([#2493](https://github.com/prefix-dev/rattler-build/pull/2493))
- lazily initialize the `BaseClient` ([#2456](https://github.com/prefix-dev/rattler-build/pull/2456))

## [0.1.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.4...rattler_build_source_cache-v0.1.5) - 2026-04-13

### Fixed

- reset origin URL and sync submodules before update ([#2401](https://github.com/prefix-dev/rattler-build/pull/2401))

## [0.1.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.3...rattler_build_source_cache-v0.1.4) - 2026-03-25

### Other

- updated the following local packages: rattler_build_networking

## [0.1.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.2...rattler_build_source_cache-v0.1.3) - 2026-03-18

### Other

- updated the following local packages: rattler_build_networking

## [0.1.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.1...rattler_build_source_cache-v0.1.2) - 2026-03-17

### Added

- update crates, move to workspace, drop tui ([#2331](https://github.com/prefix-dev/rattler-build/pull/2331))

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_source_cache-v0.1.0...rattler_build_source_cache-v0.1.1) - 2026-03-13

### Other

- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- use Rattler-Build instead of `rattler-build` ([#2290](https://github.com/prefix-dev/rattler-build/pull/2290))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
