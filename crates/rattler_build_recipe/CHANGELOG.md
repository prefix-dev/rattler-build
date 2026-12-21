# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.31](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.30...rattler_build_recipe-v0.1.31) - 2026-12-21

### Other

- updated the following local packages: rattler_build_script

## [0.1.30](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.29...rattler_build_recipe-v0.1.30) - 2026-12-17

### Fixed

- update rattler to 0.56 and accept dashed variant versions in `match` ([#3031](https://github.com/prefix-dev/rattler-build/pull/3031))

## [0.1.29](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.28...rattler_build_recipe-v0.1.29) - 2026-12-16

### Other

- update Cargo.toml dependencies

## [0.1.28](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.27...rattler_build_recipe-v0.1.28) - 2026-12-10

### Fixed

- follow run exports of inherited staging outputs with `--up-to` ([#2991](https://github.com/prefix-dev/rattler-build/pull/2991))
- order builds by the requirements of inherited staging outputs ([#2973](https://github.com/prefix-dev/rattler-build/pull/2973))

### Other

- update rattler to 0.55.13 ([#3020](https://github.com/prefix-dev/rattler-build/pull/3020))

## [0.1.27](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.26...rattler_build_recipe-v0.1.27) - 2026-12-03

### Added

- verify source attestations without the experimental flag ([#2964](https://github.com/prefix-dev/rattler-build/pull/2964))
- verify Sigstore source attestations from PyPI and GitHub releases ([#2947](https://github.com/prefix-dev/rattler-build/pull/2947))

## [0.1.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.25...rattler_build_recipe-v0.1.26) - 2026-11-16

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.1.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.24...rattler_build_recipe-v0.1.25) - 2026-11-11

### Other

- update Cargo.toml dependencies

## [0.1.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.23...rattler_build_recipe-v0.1.24) - 2026-10-30

### Other

- update Cargo.toml dependencies

## [0.1.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.22...rattler_build_recipe-v0.1.23) - 2026-10-29

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.1.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.21...rattler_build_recipe-v0.1.22) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.1.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.20...rattler_build_recipe-v0.1.21) - 2026-10-27

### Added

- allow build.flags without --v3 ([#2882](https://github.com/prefix-dev/rattler-build/pull/2882))

### Fixed

- ignore wildcards and build strings when computing variant build-string prefix ([#2893](https://github.com/prefix-dev/rattler-build/pull/2893))

## [0.1.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.19...rattler_build_recipe-v0.1.20) - 2026-10-14

### Other

- bump rattler crates, check build string ([#2863](https://github.com/prefix-dev/rattler-build/pull/2863))

## [0.1.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.18...rattler_build_recipe-v0.1.19) - 2026-10-12

### Other

- update Cargo.toml dependencies

## [0.1.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.17...rattler_build_recipe-v0.1.18) - 2026-10-07

### Other

- updated the following local packages: rattler_build_jinja, rattler_build_yaml_parser, rattler_build_variant_config

## [0.1.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.16...rattler_build_recipe-v0.1.17) - 2026-10-06

### Other

- update Cargo.toml dependencies

## [0.1.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.15...rattler_build_recipe-v0.1.16) - 2026-09-30

### Other

- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))
- *(deps)* update cargo dependencies and rattler ([#2829](https://github.com/prefix-dev/rattler-build/pull/2829))

## [0.1.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.14...rattler_build_recipe-v0.1.15) - 2026-09-14

### Fixed

- always use CROSSCOMPILING_EMULATOR variant ([#2810](https://github.com/prefix-dev/rattler-build/pull/2810))
- allow extras in test section ([#2813](https://github.com/prefix-dev/rattler-build/pull/2813))
- allow v3 matchspecs in legacy extras ([#2812](https://github.com/prefix-dev/rattler-build/pull/2812))
- preserve inherited variant priority and staging cache inputs ([#2804](https://github.com/prefix-dev/rattler-build/pull/2804))
- document `ignore_keys` and propagate top-level `use_keys` / `ignore_keys` ([#2802](https://github.com/prefix-dev/rattler-build/pull/2802))
- diagnose malformed `skip` expressions instead of ignoring them ([#2783](https://github.com/prefix-dev/rattler-build/pull/2783))
- schedule sibling outputs when their dependencies are ready ([#2796](https://github.com/prefix-dev/rattler-build/pull/2796))
- emit canonical MatchSpecs for v3 packages ([#2758](https://github.com/prefix-dev/rattler-build/pull/2758))
- `files: []` packages nothing instead of everything ([#2784](https://github.com/prefix-dev/rattler-build/pull/2784))

## [0.1.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.13...rattler_build_recipe-v0.1.14) - 2026-08-27

### Fixed

- allow legacy-compatible optional dependencies ([#2768](https://github.com/prefix-dev/rattler-build/pull/2768))

## [0.1.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.12...rattler_build_recipe-v0.1.13) - 2026-08-21

### Other

- update Cargo.toml dependencies

## [0.1.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.11...rattler_build_recipe-v0.1.12) - 2026-08-17

### Added

- *(build-steps)* support steps in staging outputs ([#2647](https://github.com/prefix-dev/rattler-build/pull/2647))
- Allow $schema top-level field in recipe.yaml ([#2645](https://github.com/prefix-dev/rattler-build/pull/2645))
- add experimental build steps ([#2646](https://github.com/prefix-dev/rattler-build/pull/2646))

### Fixed

- inherit all top-level build settings for cache outputs ([#2641](https://github.com/prefix-dev/rattler-build/pull/2641))

### Other

- update the cargo dependency group ([#2732](https://github.com/prefix-dev/rattler-build/pull/2732))

## [0.1.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.10...rattler_build_recipe-v0.1.11) - 2026-07-25

### Other

- update dependencies and Rust toolchain to 1.97.1 ([#2679](https://github.com/prefix-dev/rattler-build/pull/2679))

## [0.1.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.9...rattler_build_recipe-v0.1.10) - 2026-07-11

### Added

- allow empty sha256 as all-zeros placeholder for recipe scaffolding ([#2610](https://github.com/prefix-dev/rattler-build/pull/2610))
- support `source.filter` for URL and archive path sources ([#2608](https://github.com/prefix-dev/rattler-build/pull/2608))

### Fixed

- treat empty/null-like `noarch` as absent; hint `default` filter for undefined variant keys ([#2626](https://github.com/prefix-dev/rattler-build/pull/2626))
- consolidate license_file and license_file_late_bound into single LicenseFiles type ([#2624](https://github.com/prefix-dev/rattler-build/pull/2624))
- don't treat non-exact run_constraints pins as build-order edges ([#2537](https://github.com/prefix-dev/rattler-build/pull/2537))
- preserve explicit empty license_file in output packages ([#2600](https://github.com/prefix-dev/rattler-build/pull/2600))
- report YAML parse error location for malformed Jinja ([#2603](https://github.com/prefix-dev/rattler-build/pull/2603))

### Other

- fix down_prioritize_variant documentation and example value ([#2606](https://github.com/prefix-dev/rattler-build/pull/2606))

## [0.1.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.8...rattler_build_recipe-v0.1.9) - 2026-06-18

### Added

- support late-bound build directory variables in patches and license files ([#2554](https://github.com/prefix-dev/rattler-build/pull/2554))

### Other

- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))

## [0.1.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.7...rattler_build_recipe-v0.1.8) - 2026-05-27

### Other

- use `RepodataRevision` enum instead of new `v3` boolean ([#2517](https://github.com/prefix-dev/rattler-build/pull/2517))

## [0.1.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.6...rattler_build_recipe-v0.1.7) - 2026-05-20

### Added

- v3 packages ([#2452](https://github.com/prefix-dev/rattler-build/pull/2452))
- remove experimental guard for staging outputs ([#2432](https://github.com/prefix-dev/rattler-build/pull/2432))

### Fixed

- inherit build number for cache outputs ([#2460](https://github.com/prefix-dev/rattler-build/pull/2460))
- variant tracking and env vars for staging cache inheritance ([#2455](https://github.com/prefix-dev/rattler-build/pull/2455))
- disable build file auto-discovery for multi-output recipes ([#2436](https://github.com/prefix-dev/rattler-build/pull/2436))

### Other

- bump rattler dependencies ([#2457](https://github.com/prefix-dev/rattler-build/pull/2457))

## [0.1.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.5...rattler_build_recipe-v0.1.6) - 2026-04-13

### Added

- Allow for build_string_prefix passed into packages ([#2384](https://github.com/prefix-dev/rattler-build/pull/2384))

### Fixed

- reset origin URL and sync submodules before update ([#2401](https://github.com/prefix-dev/rattler-build/pull/2401))
- integers in skip/match conditions from variants.yaml ([#2395](https://github.com/prefix-dev/rattler-build/pull/2395))

## [0.1.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.4...rattler_build_recipe-v0.1.5) - 2026-03-31

### Other

- updated the following local packages: rattler_build_types, rattler_build_jinja, rattler_build_yaml_parser, rattler_build_variant_config

## [0.1.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.3...rattler_build_recipe-v0.1.4) - 2026-03-25

### Other

- adapt recipe stage 0 to fit Pixi's needs ([#2373](https://github.com/prefix-dev/rattler-build/pull/2373))

## [0.1.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.2...rattler_build_recipe-v0.1.3) - 2026-03-18

### Other

- update Cargo.toml dependencies

## [0.1.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.1...rattler_build_recipe-v0.1.2) - 2026-03-17

### Added

- update crates, move to workspace, drop tui ([#2331](https://github.com/prefix-dev/rattler-build/pull/2331))

### Other

- update mininjinja and remove custom undefined variable handling ([#2300](https://github.com/prefix-dev/rattler-build/pull/2300))

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe-v0.1.0...rattler_build_recipe-v0.1.1) - 2026-03-13

### Other

- enable topological sorting of build outputs ([#2268](https://github.com/prefix-dev/rattler-build/pull/2268))
- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
