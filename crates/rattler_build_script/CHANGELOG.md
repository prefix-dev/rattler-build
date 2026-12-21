# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.25...rattler_build_script-v0.2.26) - 2026-12-21

### Added

- highlight substituted placeholders in the build output ([#3003](https://github.com/prefix-dev/rattler-build/pull/3003))

### Fixed

- run the bash build script with bash from the build environment ([#3007](https://github.com/prefix-dev/rattler-build/pull/3007))
- forward OS and more system variables to isolated Windows build scripts ([#3036](https://github.com/prefix-dev/rattler-build/pull/3036))

## [0.2.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.24...rattler_build_script-v0.2.25) - 2026-12-17

### Other

- update Cargo.toml dependencies

## [0.2.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.23...rattler_build_script-v0.2.24) - 2026-12-16

### Other

- update Cargo.toml dependencies

## [0.2.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.22...rattler_build_script-v0.2.23) - 2026-12-10

### Fixed

- report recipe errors in build.script instead of "Script failed to execute" ([#2974](https://github.com/prefix-dev/rattler-build/pull/2974))

## [0.2.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.21...rattler_build_script-v0.2.22) - 2026-12-03

### Other

- update Cargo.toml dependencies

## [0.2.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.20...rattler_build_script-v0.2.21) - 2026-11-16

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.2.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.19...rattler_build_script-v0.2.20) - 2026-11-11

### Other

- update Cargo.toml dependencies

## [0.2.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.18...rattler_build_script-v0.2.19) - 2026-10-30

### Other

- update Cargo.toml dependencies

## [0.2.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.17...rattler_build_script-v0.2.18) - 2026-10-29

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.2.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.16...rattler_build_script-v0.2.17) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.2.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.15...rattler_build_script-v0.2.16) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.2.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.14...rattler_build_script-v0.2.15) - 2026-10-14

### Other

- update Cargo.toml dependencies

## [0.2.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.13...rattler_build_script-v0.2.14) - 2026-10-12

### Other

- update Cargo.toml dependencies

## [0.2.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.12...rattler_build_script-v0.2.13) - 2026-10-06

### Other

- update Cargo.toml dependencies

## [0.2.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.11...rattler_build_script-v0.2.12) - 2026-09-30

### Other

- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))
- *(deps)* update cargo dependencies and rattler ([#2829](https://github.com/prefix-dev/rattler-build/pull/2829))

## [0.2.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.10...rattler_build_script-v0.2.11) - 2026-09-14

### Other

- update Cargo.toml dependencies

## [0.2.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.9...rattler_build_script-v0.2.10) - 2026-08-27

### Other

- update Cargo.toml dependencies

## [0.2.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.8...rattler_build_script-v0.2.9) - 2026-08-21

### Other

- update Cargo.toml dependencies

## [0.2.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.7...rattler_build_script-v0.2.8) - 2026-08-17

### Added

- add Runner and Session execution interfaces ([#2696](https://github.com/prefix-dev/rattler-build/pull/2696))
- add experimental build steps ([#2646](https://github.com/prefix-dev/rattler-build/pull/2646))

### Fixed

- decode build output lossily instead of failing on non-UTF-8 ([#2737](https://github.com/prefix-dev/rattler-build/pull/2737))
- ignore case when querying variables from `RuntimeEnv` on Windows ([#2676](https://github.com/prefix-dev/rattler-build/pull/2676))

### Other

- inject RuntimeEnv into script environment generation ([#2691](https://github.com/prefix-dev/rattler-build/pull/2691))
- rename `NativeShellRunner` to `ShellDialect` ([#2692](https://github.com/prefix-dev/rattler-build/pull/2692))
- split process spawn from output handling ([#2690](https://github.com/prefix-dev/rattler-build/pull/2690))
- extract pure resolve_process_env ([#2677](https://github.com/prefix-dev/rattler-build/pull/2677))

## [0.2.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.6...rattler_build_script-v0.2.7) - 2026-07-25

### Added

- make CMD subprocesses match `build_platform` architecture when running emulated ([#2664](https://github.com/prefix-dev/rattler-build/pull/2664))

### Other

- run brush scripts with -euxo pipefail by default ([#2653](https://github.com/prefix-dev/rattler-build/pull/2653))

## [0.2.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.5...rattler_build_script-v0.2.6) - 2026-07-11

### Added

- *(test)* show executed commands for failing test scripts ([#2266](https://github.com/prefix-dev/rattler-build/pull/2266))

### Other

- *(script)* compose the build wrapper from scoped sections ([#2539](https://github.com/prefix-dev/rattler-build/pull/2539))

## [0.2.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.4...rattler_build_script-v0.2.5) - 2026-06-18

### Added

- Add brush interpreter support ([#2527](https://github.com/prefix-dev/rattler-build/pull/2527))

### Fixed

- don't resolve the native wrapper shell as a build-env interpreter ([#2545](https://github.com/prefix-dev/rattler-build/pull/2545))
- useful error messages for typos in `interpreter` ([#2540](https://github.com/prefix-dev/rattler-build/pull/2540))

### Other

- streamline script interpreters through a native shell wrapper ([#2535](https://github.com/prefix-dev/rattler-build/pull/2535))
- Align nushell interpreter with brush approach ([#2533](https://github.com/prefix-dev/rattler-build/pull/2533))
- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))

## [0.2.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.3...rattler_build_script-v0.2.4) - 2026-05-20

### Fixed

- set CONDA_BUILD env var in build_env.sh to fix env-isolation none ([#2433](https://github.com/prefix-dev/rattler-build/pull/2433))

### Other

- bump rattler crates and migrate to reqwest 0.13 ([#2493](https://github.com/prefix-dev/rattler-build/pull/2493))

## [0.2.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.2...rattler_build_script-v0.2.3) - 2026-04-13

### Added

- enforce clean build environment with configurable isolation modes ([#2372](https://github.com/prefix-dev/rattler-build/pull/2372))

## [0.2.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.1...rattler_build_script-v0.2.2) - 2026-03-25

### Added

- *(py)* add progress_callback to run_tests ([#2356](https://github.com/prefix-dev/rattler-build/pull/2356))

### Fixed

- use platform-specific script extensions for test scripts ([#2354](https://github.com/prefix-dev/rattler-build/pull/2354))

## [0.2.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.2.0...rattler_build_script-v0.2.1) - 2026-03-18

### Other

- update Cargo.toml dependencies

## [0.2.0](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.1.1...rattler_build_script-v0.2.0) - 2026-03-17

### Fixed

- [**breaking**] remove `--debug` from CLI and Python API ([#2329](https://github.com/prefix-dev/rattler-build/pull/2329))

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_script-v0.1.0...rattler_build_script-v0.1.1) - 2026-03-13

### Other

- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
