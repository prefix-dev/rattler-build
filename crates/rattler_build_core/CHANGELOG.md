# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.31...rattler_build_core-v0.3.0) - 2026-12-17

### Added

- read package cache, network, repodata, and concurrency settings from the configuration ([#3025](https://github.com/prefix-dev/rattler-build/pull/3025))
- support multichannels ([#3024](https://github.com/prefix-dev/rattler-build/pull/3024))
- verify Sigstore source attestations from PyPI and GitHub releases ([#2947](https://github.com/prefix-dev/rattler-build/pull/2947))
- honour --skip-existing in --render-only and continue past solve failures ([#2943](https://github.com/prefix-dev/rattler-build/pull/2943))
- Update recipe format of generate-recipe for CRAN ([#2759](https://github.com/prefix-dev/rattler-build/pull/2759))
- build independent outputs in parallel with a shared jobserver ([#2843](https://github.com/prefix-dev/rattler-build/pull/2843))
- add --continue-on-failure=skip-dependents ([#2842](https://github.com/prefix-dev/rattler-build/pull/2842))
- expose exclude-newer policies for Python builds, tests, and debug sessions ([#2801](https://github.com/prefix-dev/rattler-build/pull/2801))
- Add `PATHS_JSON`/`INDEX_JSON` env vars at test-time ([#2620](https://github.com/prefix-dev/rattler-build/pull/2620))
- warn on overlapping output files and unused staging files ([#2790](https://github.com/prefix-dev/rattler-build/pull/2790))
- display CEP-6 channel notices ([#2749](https://github.com/prefix-dev/rattler-build/pull/2749))
- wasm64 - skip link checks for wasm64 ([#2745](https://github.com/prefix-dev/rattler-build/pull/2745))
- add runner to build configuration ([#2702](https://github.com/prefix-dev/rattler-build/pull/2702))
- read the shared config layer instead of pixi's config files ([#2724](https://github.com/prefix-dev/rattler-build/pull/2724))
- *(build-steps)* support steps in staging outputs ([#2647](https://github.com/prefix-dev/rattler-build/pull/2647))
- add experimental build steps ([#2646](https://github.com/prefix-dev/rattler-build/pull/2646))
- add iOS and Android platform support ([#2682](https://github.com/prefix-dev/rattler-build/pull/2682))
- make CMD subprocesses match `build_platform` architecture when running emulated ([#2664](https://github.com/prefix-dev/rattler-build/pull/2664))
- add tool-specific config extension and default config discovery ([#2636](https://github.com/prefix-dev/rattler-build/pull/2636))
- detect and warn when patches are already applied ([#2635](https://github.com/prefix-dev/rattler-build/pull/2635))
- warn about problematic entry point configurations ([#2623](https://github.com/prefix-dev/rattler-build/pull/2623))
- display optional dependency groups (extras) in dependency tables ([#2621](https://github.com/prefix-dev/rattler-build/pull/2621))
- adds support to publish --to cloudsmith ([#2516](https://github.com/prefix-dev/rattler-build/pull/2516))
- make SHLIB_EXT available in Jinja templates ([#2612](https://github.com/prefix-dev/rattler-build/pull/2612))
- support `source.filter` for URL and archive path sources ([#2608](https://github.com/prefix-dev/rattler-build/pull/2608))
- improve package content test failure messages with expanded globs ([#2602](https://github.com/prefix-dev/rattler-build/pull/2602))
- support late-bound build directory variables in patches and license files ([#2554](https://github.com/prefix-dev/rattler-build/pull/2554))
- Add brush interpreter support ([#2527](https://github.com/prefix-dev/rattler-build/pull/2527))
- Allow build scripts to override package contents ([#2476](https://github.com/prefix-dev/rattler-build/pull/2476))
- add warn when repodata unsupported ([#2472](https://github.com/prefix-dev/rattler-build/pull/2472))
- v3 packages ([#2452](https://github.com/prefix-dev/rattler-build/pull/2452))
- enforce clean build environment with configurable isolation modes ([#2372](https://github.com/prefix-dev/rattler-build/pull/2372))
- Add Python API for `debug` ([#2337](https://github.com/prefix-dev/rattler-build/pull/2337))
- update crates, move to workspace, drop tui ([#2331](https://github.com/prefix-dev/rattler-build/pull/2331))
- enable arwen-codesign experimentally ([#2269](https://github.com/prefix-dev/rattler-build/pull/2269))

### Fixed

- update rattler to 0.56 and accept dashed variant versions in `match` ([#3031](https://github.com/prefix-dev/rattler-build/pull/3031))
- only use dynamic width for run dependencies when in an interactive terminal ([#3018](https://github.com/prefix-dev/rattler-build/pull/3018))
- handle overlong host prefixes ([#2995](https://github.com/prefix-dev/rattler-build/pull/2995))
- *(test)* route only tested package to temp cache layer and limit concurrent downloads ([#2970](https://github.com/prefix-dev/rattler-build/pull/2970))
- Allow pin_compatible to resolve requirements from inherited staging output ([#2978](https://github.com/prefix-dev/rattler-build/pull/2978))
- expand globs in absolute `license_file` paths ([#2989](https://github.com/prefix-dev/rattler-build/pull/2989))
- count SONAME symlinks in the package itself in linking checks ([#2975](https://github.com/prefix-dev/rattler-build/pull/2975))
- ignore rattler-build test files in strict package_contents tests ([#2969](https://github.com/prefix-dev/rattler-build/pull/2969))
- name the missing license files in the packaging error ([#2956](https://github.com/prefix-dev/rattler-build/pull/2956))
- cap the file table in the GitHub step summary ([#2928](https://github.com/prefix-dev/rattler-build/pull/2928))
- Clean the build prefix when restoring a staging cache ([#2933](https://github.com/prefix-dev/rattler-build/pull/2933))
- resolve artifactory/prefix/quetz publish targets to https channels ([#2907](https://github.com/prefix-dev/rattler-build/pull/2907))
- never share a build directory between parallel builds ([#2899](https://github.com/prefix-dev/rattler-build/pull/2899))
- linking checks for symlinked SONAME libraries ([#2831](https://github.com/prefix-dev/rattler-build/pull/2831))
- use host platform for package_contents checks on noarch ([#2851](https://github.com/prefix-dev/rattler-build/pull/2851))
- preserve code signing identifier when re-signing on macOS ([#2854](https://github.com/prefix-dev/rattler-build/pull/2854))
- always use CROSSCOMPILING_EMULATOR variant ([#2810](https://github.com/prefix-dev/rattler-build/pull/2810))
- accept new Python 3.15 site-packages layout on Windows in package_contents tests ([#2819](https://github.com/prefix-dev/rattler-build/pull/2819))
- preserve inherited variant priority and staging cache inputs ([#2804](https://github.com/prefix-dev/rattler-build/pull/2804))
- use backslashes in Windows SP_DIR path ([#2779](https://github.com/prefix-dev/rattler-build/pull/2779))
- run link checks when relocation is disabled ([#2787](https://github.com/prefix-dev/rattler-build/pull/2787))
- Set SRC_PATH in tests ([#2795](https://github.com/prefix-dev/rattler-build/pull/2795))
- schedule sibling outputs when their dependencies are ready ([#2796](https://github.com/prefix-dev/rattler-build/pull/2796))
- emit canonical MatchSpecs for v3 packages ([#2758](https://github.com/prefix-dev/rattler-build/pull/2758))
- `files: []` packages nothing instead of everything ([#2784](https://github.com/prefix-dev/rattler-build/pull/2784))
- select platform-appropriate legacy test scripts ([#2751](https://github.com/prefix-dev/rattler-build/pull/2751))
- preserve namespaced Prefix channel paths ([#2743](https://github.com/prefix-dev/rattler-build/pull/2743))
- use `remove_dir_all_force` helper in `run_test.rs` ([#2729](https://github.com/prefix-dev/rattler-build/pull/2729))
- select compatible Python for downstream tests ([#2725](https://github.com/prefix-dev/rattler-build/pull/2725))
- preserve executable-relative macOS rpaths ([#2718](https://github.com/prefix-dev/rattler-build/pull/2718))
- Handle copy_metadata errors for reflinked files ([#2703](https://github.com/prefix-dev/rattler-build/pull/2703))
- use DT_RUNPATH instead of DT_RPATH on Android ([#2699](https://github.com/prefix-dev/rattler-build/pull/2699))
- use CEP-17 path for SP_DIR ([#2700](https://github.com/prefix-dev/rattler-build/pull/2700))
- deletion-only patches misdetected as already applied ([#2695](https://github.com/prefix-dev/rattler-build/pull/2695))
- stop wrapping solver errors ([#2687](https://github.com/prefix-dev/rattler-build/pull/2687))
- package content tests for ios ([#2684](https://github.com/prefix-dev/rattler-build/pull/2684))
- set `LIBRARY_PREFIX` and friends for noarch builds on Windows ([#2655](https://github.com/prefix-dev/rattler-build/pull/2655))
- consolidate license_file and license_file_late_bound into single LicenseFiles type ([#2624](https://github.com/prefix-dev/rattler-build/pull/2624))
- `--render-only --with-solve` panic when output dir missing ([#2631](https://github.com/prefix-dev/rattler-build/pull/2631))
- build test MatchSpec from typed components to support trailing-underscore versions ([#2618](https://github.com/prefix-dev/rattler-build/pull/2618))
- write github output to stderr ([#2550](https://github.com/prefix-dev/rattler-build/pull/2550))
- separate build env vars and host env vars ([#2558](https://github.com/prefix-dev/rattler-build/pull/2558))
- useful error messages for typos in `interpreter` ([#2540](https://github.com/prefix-dev/rattler-build/pull/2540))
- honor io_concurrency_limit ([#2525](https://github.com/prefix-dev/rattler-build/pull/2525))
- validate source attestations ([#2338](https://github.com/prefix-dev/rattler-build/pull/2338))
- improve error handling in DependencyResolutionError ([#2485](https://github.com/prefix-dev/rattler-build/pull/2485))
- respect `.orig`-only sources in patch application ([#2470](https://github.com/prefix-dev/rattler-build/pull/2470))
- variant tracking and env vars for staging cache inheritance ([#2455](https://github.com/prefix-dev/rattler-build/pull/2455))
- remove PKG_* environment variables in staging cache, set variant values ([#2449](https://github.com/prefix-dev/rattler-build/pull/2449))
- use force directory removal to handle Windows file locks ([#2444](https://github.com/prefix-dev/rattler-build/pull/2444))
- prevent stacking of pending-rm suffixes on Windows cleanup ([#2439](https://github.com/prefix-dev/rattler-build/pull/2439))
- set CONDA_BUILD env var in build_env.sh to fix env-isolation none ([#2433](https://github.com/prefix-dev/rattler-build/pull/2433))
- include default env vars also in test environment ([#2425](https://github.com/prefix-dev/rattler-build/pull/2425))
- resolve overlinking false positives for staging outputs ([#2402](https://github.com/prefix-dev/rattler-build/pull/2402))
- exclude new files from strip level guessing in patch application ([#2400](https://github.com/prefix-dev/rattler-build/pull/2400))
- skip empty command tests during packaging ([#2390](https://github.com/prefix-dev/rattler-build/pull/2390))
- "built with" metadata ([#2377](https://github.com/prefix-dev/rattler-build/pull/2377))
- reindex all platform subdirs in build_reindexed_channels ([#2383](https://github.com/prefix-dev/rattler-build/pull/2383))
- set variant and platform env vars in test scripts ([#2365](https://github.com/prefix-dev/rattler-build/pull/2365))
- use platform-specific script extensions for test scripts ([#2354](https://github.com/prefix-dev/rattler-build/pull/2354))
- expected commit usage ([#2335](https://github.com/prefix-dev/rattler-build/pull/2335))
- [**breaking**] remove `--debug` from CLI and Python API ([#2329](https://github.com/prefix-dev/rattler-build/pull/2329))
- honor run-export ignore from staging output ([#2282](https://github.com/prefix-dev/rattler-build/pull/2282))
- always set `SP_DIR` during script execution ([#2142](https://github.com/prefix-dev/rattler-build/pull/2142))
- crates versioning ([#2280](https://github.com/prefix-dev/rattler-build/pull/2280))

### Other

- bump & publish crates ([#3029](https://github.com/prefix-dev/rattler-build/pull/3029))
- bump & publish crates ([#3022](https://github.com/prefix-dev/rattler-build/pull/3022))
- bump & publish crates ([#2990](https://github.com/prefix-dev/rattler-build/pull/2990))
- bump & publish crates ([#2987](https://github.com/prefix-dev/rattler-build/pull/2987))
- bump & publish crates ([#2949](https://github.com/prefix-dev/rattler-build/pull/2949))
- bump rattler crates ([#2985](https://github.com/prefix-dev/rattler-build/pull/2985))
- extract subpackages_for_output into rattler_build_core ([#2955](https://github.com/prefix-dev/rattler-build/pull/2955))
- *(staging)* avoid restoring the inherited cache twice ([#2922](https://github.com/prefix-dev/rattler-build/pull/2922))
- bump & publish crates ([#2938](https://github.com/prefix-dev/rattler-build/pull/2938))
- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))
- bump & publish crates ([#2921](https://github.com/prefix-dev/rattler-build/pull/2921))
- bump & publish crates ([#2916](https://github.com/prefix-dev/rattler-build/pull/2916))
- bump & publish crates ([#2910](https://github.com/prefix-dev/rattler-build/pull/2910))
- bump & publish crates ([#2906](https://github.com/prefix-dev/rattler-build/pull/2906))
- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))
- bump & publish crates ([#2902](https://github.com/prefix-dev/rattler-build/pull/2902))
- bump & publish crates ([#2867](https://github.com/prefix-dev/rattler-build/pull/2867))
- bump & publish crates ([#2861](https://github.com/prefix-dev/rattler-build/pull/2861))
- bump rattler crates, check build string ([#2863](https://github.com/prefix-dev/rattler-build/pull/2863))
- bump & publish crates ([#2852](https://github.com/prefix-dev/rattler-build/pull/2852))
- run packaging on the blocking thread pool ([#2857](https://github.com/prefix-dev/rattler-build/pull/2857))
- *(deps)* update Rattler crates to latest releases ([#2855](https://github.com/prefix-dev/rattler-build/pull/2855))
- bump & publish crates ([#2848](https://github.com/prefix-dev/rattler-build/pull/2848))
- bump & publish crates ([#2836](https://github.com/prefix-dev/rattler-build/pull/2836))
- update rattler to 0.52 ([#2844](https://github.com/prefix-dev/rattler-build/pull/2844))
- bump & publish crates ([#2821](https://github.com/prefix-dev/rattler-build/pull/2821))
- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))
- *(deps)* update cargo dependencies and rattler ([#2829](https://github.com/prefix-dev/rattler-build/pull/2829))
- bump & publish crates ([#2776](https://github.com/prefix-dev/rattler-build/pull/2776))
- bump & publish crates ([#2773](https://github.com/prefix-dev/rattler-build/pull/2773))
- update flickzeug to 0.6.0 ([#2772](https://github.com/prefix-dev/rattler-build/pull/2772))
- bump & publish crates ([#2747](https://github.com/prefix-dev/rattler-build/pull/2747))
- bump & publish crates ([#2685](https://github.com/prefix-dev/rattler-build/pull/2685))
- update the cargo dependency group ([#2732](https://github.com/prefix-dev/rattler-build/pull/2732))
- inject RuntimeEnv into script environment generation ([#2691](https://github.com/prefix-dev/rattler-build/pull/2691))
- add an execution view for Directories ([#2694](https://github.com/prefix-dev/rattler-build/pull/2694))
- bump & publish crates ([#2651](https://github.com/prefix-dev/rattler-build/pull/2651))
- update dependencies and Rust toolchain to 1.97.1 ([#2679](https://github.com/prefix-dev/rattler-build/pull/2679))
- bump & publish crates ([#2599](https://github.com/prefix-dev/rattler-build/pull/2599))
- bump & publish crates ([#2567](https://github.com/prefix-dev/rattler-build/pull/2567))
- bump & publish crates ([#2526](https://github.com/prefix-dev/rattler-build/pull/2526))
- update rattler to latest releases ([#2559](https://github.com/prefix-dev/rattler-build/pull/2559))
- streamline script interpreters through a native shell wrapper ([#2535](https://github.com/prefix-dev/rattler-build/pull/2535))
- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))
- bump & publish crates ([#2506](https://github.com/prefix-dev/rattler-build/pull/2506))
- use `RepodataRevision` enum instead of new `v3` boolean ([#2517](https://github.com/prefix-dev/rattler-build/pull/2517))
- bump & publish crates ([#2427](https://github.com/prefix-dev/rattler-build/pull/2427))
- bump rattler crates ([#2502](https://github.com/prefix-dev/rattler-build/pull/2502))
- bump rattler crates and migrate to reqwest 0.13 ([#2493](https://github.com/prefix-dev/rattler-build/pull/2493))
- lazily initialize the `BaseClient` ([#2456](https://github.com/prefix-dev/rattler-build/pull/2456))
- bump rattler dependencies ([#2457](https://github.com/prefix-dev/rattler-build/pull/2457))
- bump & publish crates ([#2397](https://github.com/prefix-dev/rattler-build/pull/2397))
- bump & publish crates ([#2375](https://github.com/prefix-dev/rattler-build/pull/2375))
- Fix obsolete `min_pin` and `max_pin` references ([#2380](https://github.com/prefix-dev/rattler-build/pull/2380))
- bump & publish crates ([#2347](https://github.com/prefix-dev/rattler-build/pull/2347))
- improve table output ([#2369](https://github.com/prefix-dev/rattler-build/pull/2369))
- release ([#2343](https://github.com/prefix-dev/rattler-build/pull/2343))
- release ([#2327](https://github.com/prefix-dev/rattler-build/pull/2327))
- release v0.1.1 ([#2309](https://github.com/prefix-dev/rattler-build/pull/2309))
- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
- *(rattler_build_core)* release v0.1.0 ([#2281](https://github.com/prefix-dev/rattler-build/pull/2281))

## [0.2.31](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.30...rattler_build_core-v0.2.31) - 2026-12-17

### Fixed

- update rattler to 0.56 and accept dashed variant versions in `match` ([#3031](https://github.com/prefix-dev/rattler-build/pull/3031))

## [0.2.30](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.29...rattler_build_core-v0.2.30) - 2026-12-16

### Added

- read package cache, network, repodata, and concurrency settings from the configuration ([#3025](https://github.com/prefix-dev/rattler-build/pull/3025))
- support multichannels ([#3024](https://github.com/prefix-dev/rattler-build/pull/3024))

## [0.2.29](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.28...rattler_build_core-v0.2.29) - 2026-12-10

### Fixed

- only use dynamic width for run dependencies when in an interactive terminal ([#3018](https://github.com/prefix-dev/rattler-build/pull/3018))
- handle overlong host prefixes ([#2995](https://github.com/prefix-dev/rattler-build/pull/2995))
- *(test)* route only tested package to temp cache layer and limit concurrent downloads ([#2970](https://github.com/prefix-dev/rattler-build/pull/2970))
- Allow pin_compatible to resolve requirements from inherited staging output ([#2978](https://github.com/prefix-dev/rattler-build/pull/2978))

## [0.2.28](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.27...rattler_build_core-v0.2.28) - 2026-12-03

### Fixed

- expand globs in absolute `license_file` paths ([#2989](https://github.com/prefix-dev/rattler-build/pull/2989))

## [0.2.27](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.26...rattler_build_core-v0.2.27) - 2026-12-03

### Added

- verify Sigstore source attestations from PyPI and GitHub releases ([#2947](https://github.com/prefix-dev/rattler-build/pull/2947))

### Fixed

- count SONAME symlinks in the package itself in linking checks ([#2975](https://github.com/prefix-dev/rattler-build/pull/2975))
- ignore rattler-build test files in strict package_contents tests ([#2969](https://github.com/prefix-dev/rattler-build/pull/2969))
- name the missing license files in the packaging error ([#2956](https://github.com/prefix-dev/rattler-build/pull/2956))
- cap the file table in the GitHub step summary ([#2928](https://github.com/prefix-dev/rattler-build/pull/2928))

### Other

- bump rattler crates ([#2985](https://github.com/prefix-dev/rattler-build/pull/2985))
- extract subpackages_for_output into rattler_build_core ([#2955](https://github.com/prefix-dev/rattler-build/pull/2955))
- *(staging)* avoid restoring the inherited cache twice ([#2922](https://github.com/prefix-dev/rattler-build/pull/2922))

## [0.2.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.25...rattler_build_core-v0.2.26) - 2026-11-16

### Added

- honour --skip-existing in --render-only and continue past solve failures ([#2943](https://github.com/prefix-dev/rattler-build/pull/2943))

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.2.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.24...rattler_build_core-v0.2.25) - 2026-11-11

### Fixed

- Clean the build prefix when restoring a staging cache ([#2933](https://github.com/prefix-dev/rattler-build/pull/2933))

## [0.2.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.23...rattler_build_core-v0.2.24) - 2026-11-02

### Other

- update Cargo.toml dependencies

## [0.2.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.22...rattler_build_core-v0.2.23) - 2026-10-30

### Other

- update Cargo.toml dependencies

## [0.2.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.21...rattler_build_core-v0.2.22) - 2026-10-29

### Fixed

- resolve artifactory/prefix/quetz publish targets to https channels ([#2907](https://github.com/prefix-dev/rattler-build/pull/2907))

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.2.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.20...rattler_build_core-v0.2.21) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.2.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.19...rattler_build_core-v0.2.20) - 2026-10-27

### Added

- Update recipe format of generate-recipe for CRAN ([#2759](https://github.com/prefix-dev/rattler-build/pull/2759))
- build independent outputs in parallel with a shared jobserver ([#2843](https://github.com/prefix-dev/rattler-build/pull/2843))

### Fixed

- never share a build directory between parallel builds ([#2899](https://github.com/prefix-dev/rattler-build/pull/2899))
- linking checks for symlinked SONAME libraries ([#2831](https://github.com/prefix-dev/rattler-build/pull/2831))

## [0.2.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.18...rattler_build_core-v0.2.19) - 2026-10-14

### Fixed

- use host platform for package_contents checks on noarch ([#2851](https://github.com/prefix-dev/rattler-build/pull/2851))

### Other

- bump rattler crates, check build string ([#2863](https://github.com/prefix-dev/rattler-build/pull/2863))

## [0.2.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.17...rattler_build_core-v0.2.18) - 2026-10-12

### Added

- add --continue-on-failure=skip-dependents ([#2842](https://github.com/prefix-dev/rattler-build/pull/2842))

### Fixed

- preserve code signing identifier when re-signing on macOS ([#2854](https://github.com/prefix-dev/rattler-build/pull/2854))

### Other

- run packaging on the blocking thread pool ([#2857](https://github.com/prefix-dev/rattler-build/pull/2857))
- *(deps)* update Rattler crates to latest releases ([#2855](https://github.com/prefix-dev/rattler-build/pull/2855))

## [0.2.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.16...rattler_build_core-v0.2.17) - 2026-10-07

### Other

- update Cargo.toml dependencies

## [0.2.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.15...rattler_build_core-v0.2.16) - 2026-10-06

### Other

- update rattler to 0.52 ([#2844](https://github.com/prefix-dev/rattler-build/pull/2844))

## [0.2.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.14...rattler_build_core-v0.2.15) - 2026-09-30

### Added

- expose exclude-newer policies for Python builds, tests, and debug sessions ([#2801](https://github.com/prefix-dev/rattler-build/pull/2801))

### Other

- update rattler and sigstore crates ([#2834](https://github.com/prefix-dev/rattler-build/pull/2834))
- *(deps)* update cargo dependencies and rattler ([#2829](https://github.com/prefix-dev/rattler-build/pull/2829))

## [0.2.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.13...rattler_build_core-v0.2.14) - 2026-09-14

### Added

- Add `PATHS_JSON`/`INDEX_JSON` env vars at test-time ([#2620](https://github.com/prefix-dev/rattler-build/pull/2620))
- warn on overlapping output files and unused staging files ([#2790](https://github.com/prefix-dev/rattler-build/pull/2790))

### Fixed

- always use CROSSCOMPILING_EMULATOR variant ([#2810](https://github.com/prefix-dev/rattler-build/pull/2810))
- accept new Python 3.15 site-packages layout on Windows in package_contents tests ([#2819](https://github.com/prefix-dev/rattler-build/pull/2819))
- preserve inherited variant priority and staging cache inputs ([#2804](https://github.com/prefix-dev/rattler-build/pull/2804))
- use backslashes in Windows SP_DIR path ([#2779](https://github.com/prefix-dev/rattler-build/pull/2779))
- run link checks when relocation is disabled ([#2787](https://github.com/prefix-dev/rattler-build/pull/2787))
- Set SRC_PATH in tests ([#2795](https://github.com/prefix-dev/rattler-build/pull/2795))
- schedule sibling outputs when their dependencies are ready ([#2796](https://github.com/prefix-dev/rattler-build/pull/2796))
- emit canonical MatchSpecs for v3 packages ([#2758](https://github.com/prefix-dev/rattler-build/pull/2758))
- `files: []` packages nothing instead of everything ([#2784](https://github.com/prefix-dev/rattler-build/pull/2784))

## [0.2.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.12...rattler_build_core-v0.2.13) - 2026-08-27

### Other

- update flickzeug to 0.6.0 ([#2772](https://github.com/prefix-dev/rattler-build/pull/2772))

## [0.2.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.11...rattler_build_core-v0.2.12) - 2026-08-21

### Added

- display CEP-6 channel notices ([#2749](https://github.com/prefix-dev/rattler-build/pull/2749))

### Fixed

- select platform-appropriate legacy test scripts ([#2751](https://github.com/prefix-dev/rattler-build/pull/2751))

## [0.2.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.10...rattler_build_core-v0.2.11) - 2026-08-17

### Added

- wasm64 - skip link checks for wasm64 ([#2745](https://github.com/prefix-dev/rattler-build/pull/2745))
- add runner to build configuration ([#2702](https://github.com/prefix-dev/rattler-build/pull/2702))
- read the shared config layer instead of pixi's config files ([#2724](https://github.com/prefix-dev/rattler-build/pull/2724))
- *(build-steps)* support steps in staging outputs ([#2647](https://github.com/prefix-dev/rattler-build/pull/2647))
- add experimental build steps ([#2646](https://github.com/prefix-dev/rattler-build/pull/2646))

### Fixed

- preserve namespaced Prefix channel paths ([#2743](https://github.com/prefix-dev/rattler-build/pull/2743))
- use `remove_dir_all_force` helper in `run_test.rs` ([#2729](https://github.com/prefix-dev/rattler-build/pull/2729))
- select compatible Python for downstream tests ([#2725](https://github.com/prefix-dev/rattler-build/pull/2725))
- preserve executable-relative macOS rpaths ([#2718](https://github.com/prefix-dev/rattler-build/pull/2718))
- Handle copy_metadata errors for reflinked files ([#2703](https://github.com/prefix-dev/rattler-build/pull/2703))
- use DT_RUNPATH instead of DT_RPATH on Android ([#2699](https://github.com/prefix-dev/rattler-build/pull/2699))
- use CEP-17 path for SP_DIR ([#2700](https://github.com/prefix-dev/rattler-build/pull/2700))
- deletion-only patches misdetected as already applied ([#2695](https://github.com/prefix-dev/rattler-build/pull/2695))
- stop wrapping solver errors ([#2687](https://github.com/prefix-dev/rattler-build/pull/2687))

### Other

- update the cargo dependency group ([#2732](https://github.com/prefix-dev/rattler-build/pull/2732))
- inject RuntimeEnv into script environment generation ([#2691](https://github.com/prefix-dev/rattler-build/pull/2691))
- add an execution view for Directories ([#2694](https://github.com/prefix-dev/rattler-build/pull/2694))

## [0.2.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.9...rattler_build_core-v0.2.10) - 2026-07-25

### Added

- add iOS and Android platform support ([#2682](https://github.com/prefix-dev/rattler-build/pull/2682))
- make CMD subprocesses match `build_platform` architecture when running emulated ([#2664](https://github.com/prefix-dev/rattler-build/pull/2664))

### Fixed

- package content tests for ios ([#2684](https://github.com/prefix-dev/rattler-build/pull/2684))
- set `LIBRARY_PREFIX` and friends for noarch builds on Windows ([#2655](https://github.com/prefix-dev/rattler-build/pull/2655))

### Other

- update dependencies and Rust toolchain to 1.97.1 ([#2679](https://github.com/prefix-dev/rattler-build/pull/2679))

## [0.2.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.8...rattler_build_core-v0.2.9) - 2026-07-11

### Added

- add tool-specific config extension and default config discovery ([#2636](https://github.com/prefix-dev/rattler-build/pull/2636))
- detect and warn when patches are already applied ([#2635](https://github.com/prefix-dev/rattler-build/pull/2635))
- warn about problematic entry point configurations ([#2623](https://github.com/prefix-dev/rattler-build/pull/2623))
- display optional dependency groups (extras) in dependency tables ([#2621](https://github.com/prefix-dev/rattler-build/pull/2621))
- adds support to publish --to cloudsmith ([#2516](https://github.com/prefix-dev/rattler-build/pull/2516))
- make SHLIB_EXT available in Jinja templates ([#2612](https://github.com/prefix-dev/rattler-build/pull/2612))
- support `source.filter` for URL and archive path sources ([#2608](https://github.com/prefix-dev/rattler-build/pull/2608))
- improve package content test failure messages with expanded globs ([#2602](https://github.com/prefix-dev/rattler-build/pull/2602))

### Fixed

- consolidate license_file and license_file_late_bound into single LicenseFiles type ([#2624](https://github.com/prefix-dev/rattler-build/pull/2624))
- `--render-only --with-solve` panic when output dir missing ([#2631](https://github.com/prefix-dev/rattler-build/pull/2631))
- build test MatchSpec from typed components to support trailing-underscore versions ([#2618](https://github.com/prefix-dev/rattler-build/pull/2618))
- write github output to stderr ([#2550](https://github.com/prefix-dev/rattler-build/pull/2550))

## [0.2.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.7...rattler_build_core-v0.2.8) - 2026-06-26

### Other

- update Cargo.toml dependencies

## [0.2.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.6...rattler_build_core-v0.2.7) - 2026-06-18

### Added

- support late-bound build directory variables in patches and license files ([#2554](https://github.com/prefix-dev/rattler-build/pull/2554))
- Add brush interpreter support ([#2527](https://github.com/prefix-dev/rattler-build/pull/2527))

### Fixed

- separate build env vars and host env vars ([#2558](https://github.com/prefix-dev/rattler-build/pull/2558))
- useful error messages for typos in `interpreter` ([#2540](https://github.com/prefix-dev/rattler-build/pull/2540))
- honor io_concurrency_limit ([#2525](https://github.com/prefix-dev/rattler-build/pull/2525))

### Other

- update rattler to latest releases ([#2559](https://github.com/prefix-dev/rattler-build/pull/2559))
- streamline script interpreters through a native shell wrapper ([#2535](https://github.com/prefix-dev/rattler-build/pull/2535))
- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))

## [0.2.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.5...rattler_build_core-v0.2.6) - 2026-05-27

### Other

- use `RepodataRevision` enum instead of new `v3` boolean ([#2517](https://github.com/prefix-dev/rattler-build/pull/2517))

## [0.2.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.4...rattler_build_core-v0.2.5) - 2026-05-20

### Added

- Allow build scripts to override package contents ([#2476](https://github.com/prefix-dev/rattler-build/pull/2476))
- add warn when repodata unsupported ([#2472](https://github.com/prefix-dev/rattler-build/pull/2472))
- v3 packages ([#2452](https://github.com/prefix-dev/rattler-build/pull/2452))

### Fixed

- validate source attestations ([#2338](https://github.com/prefix-dev/rattler-build/pull/2338))
- improve error handling in DependencyResolutionError ([#2485](https://github.com/prefix-dev/rattler-build/pull/2485))
- respect `.orig`-only sources in patch application ([#2470](https://github.com/prefix-dev/rattler-build/pull/2470))
- variant tracking and env vars for staging cache inheritance ([#2455](https://github.com/prefix-dev/rattler-build/pull/2455))
- remove PKG_* environment variables in staging cache, set variant values ([#2449](https://github.com/prefix-dev/rattler-build/pull/2449))
- use force directory removal to handle Windows file locks ([#2444](https://github.com/prefix-dev/rattler-build/pull/2444))
- prevent stacking of pending-rm suffixes on Windows cleanup ([#2439](https://github.com/prefix-dev/rattler-build/pull/2439))
- set CONDA_BUILD env var in build_env.sh to fix env-isolation none ([#2433](https://github.com/prefix-dev/rattler-build/pull/2433))
- include default env vars also in test environment ([#2425](https://github.com/prefix-dev/rattler-build/pull/2425))

### Other

- bump rattler crates ([#2502](https://github.com/prefix-dev/rattler-build/pull/2502))
- bump rattler crates and migrate to reqwest 0.13 ([#2493](https://github.com/prefix-dev/rattler-build/pull/2493))
- lazily initialize the `BaseClient` ([#2456](https://github.com/prefix-dev/rattler-build/pull/2456))
- bump rattler dependencies ([#2457](https://github.com/prefix-dev/rattler-build/pull/2457))

## [0.2.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.3...rattler_build_core-v0.2.4) - 2026-04-13

### Added

- enforce clean build environment with configurable isolation modes ([#2372](https://github.com/prefix-dev/rattler-build/pull/2372))

### Fixed

- resolve overlinking false positives for staging outputs ([#2402](https://github.com/prefix-dev/rattler-build/pull/2402))
- exclude new files from strip level guessing in patch application ([#2400](https://github.com/prefix-dev/rattler-build/pull/2400))

## [0.2.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.2...rattler_build_core-v0.2.3) - 2026-03-31

### Fixed

- skip empty command tests during packaging ([#2390](https://github.com/prefix-dev/rattler-build/pull/2390))
- "built with" metadata ([#2377](https://github.com/prefix-dev/rattler-build/pull/2377))
- reindex all platform subdirs in build_reindexed_channels ([#2383](https://github.com/prefix-dev/rattler-build/pull/2383))
- set variant and platform env vars in test scripts ([#2365](https://github.com/prefix-dev/rattler-build/pull/2365))

### Other

- Fix obsolete `min_pin` and `max_pin` references ([#2380](https://github.com/prefix-dev/rattler-build/pull/2380))

## [0.2.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.1...rattler_build_core-v0.2.2) - 2026-03-25

### Added

- Add Python API for `debug` ([#2337](https://github.com/prefix-dev/rattler-build/pull/2337))

### Fixed

- use platform-specific script extensions for test scripts ([#2354](https://github.com/prefix-dev/rattler-build/pull/2354))

### Other

- improve table output ([#2369](https://github.com/prefix-dev/rattler-build/pull/2369))

## [0.2.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.2.0...rattler_build_core-v0.2.1) - 2026-03-18

### Fixed

- expected commit usage ([#2335](https://github.com/prefix-dev/rattler-build/pull/2335))

## [0.2.0](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.1.1...rattler_build_core-v0.2.0) - 2026-03-17

### Added

- update crates, move to workspace, drop tui ([#2331](https://github.com/prefix-dev/rattler-build/pull/2331))

### Fixed

- [**breaking**] remove `--debug` from CLI and Python API ([#2329](https://github.com/prefix-dev/rattler-build/pull/2329))

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.1.0...rattler_build_core-v0.1.1) - 2026-03-13

### Added

- enable arwen-codesign experimentally ([#2269](https://github.com/prefix-dev/rattler-build/pull/2269))

### Fixed

- honor run-export ignore from staging output ([#2282](https://github.com/prefix-dev/rattler-build/pull/2282))
- always set `SP_DIR` during script execution ([#2142](https://github.com/prefix-dev/rattler-build/pull/2142))

### Other

- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
- *(rattler_build_core)* release v0.1.0 ([#2281](https://github.com/prefix-dev/rattler-build/pull/2281))

## [0.1.0](https://github.com/prefix-dev/rattler-build/releases/tag/rattler_build_core-v0.1.0) - 2026-03-09

### Added

- WASM playground ([#2218](https://github.com/prefix-dev/rattler-build/pull/2218))
- create a TUI ([#692](https://github.com/prefix-dev/rattler-build/pull/692))

### Fixed

- crates versioning ([#2280](https://github.com/prefix-dev/rattler-build/pull/2280))
- markdown links in README.md ([#2092](https://github.com/prefix-dev/rattler-build/pull/2092))
- stricter input parsing and more lenient parsing of run exports from other packages ([#1271](https://github.com/prefix-dev/rattler-build/pull/1271))
- align recipes with format repo and update readme ([#235](https://github.com/prefix-dev/rattler-build/pull/235))

### Other

- *(rattler_build_core)* release v0.58.5 ([#2274](https://github.com/prefix-dev/rattler-build/pull/2274))
- set up release-plz ([#2273](https://github.com/prefix-dev/rattler-build/pull/2273))
- move most of `rattler-build` crate to new `rattler_build_core` ([#2271](https://github.com/prefix-dev/rattler-build/pull/2271))
- update playground URL to playground.rattler.build ([#2228](https://github.com/prefix-dev/rattler-build/pull/2228))
- improve banner image in README ([#2050](https://github.com/prefix-dev/rattler-build/pull/2050))
- Update README banner image and link ([#2049](https://github.com/prefix-dev/rattler-build/pull/2049))
- update documentation style and improve docs ([#2013](https://github.com/prefix-dev/rattler-build/pull/2013))
- *(README)* remove outdated requirement on `patch` command ([#1777](https://github.com/prefix-dev/rattler-build/pull/1777))
- need git to checkout repo ([#1683](https://github.com/prefix-dev/rattler-build/pull/1683))
- do not need tar on host system ([#1659](https://github.com/prefix-dev/rattler-build/pull/1659))
- remove schema link ([#1408](https://github.com/prefix-dev/rattler-build/pull/1408))
- Remove 'pip install' options in recipes ([#1198](https://github.com/prefix-dev/rattler-build/pull/1198))
- update readme ([#959](https://github.com/prefix-dev/rattler-build/pull/959))
- update images in the readme ([#958](https://github.com/prefix-dev/rattler-build/pull/958))
- Fix badge style ([#787](https://github.com/prefix-dev/rattler-build/pull/787))
- new banner ([#763](https://github.com/prefix-dev/rattler-build/pull/763))
- add pixi badge to the readme ([#708](https://github.com/prefix-dev/rattler-build/pull/708))
- update the distro packages section in README.md ([#683](https://github.com/prefix-dev/rattler-build/pull/683))
- add repology packaging status to README ([#663](https://github.com/prefix-dev/rattler-build/pull/663))
- miscellaneous edits throughout for style and wording ([#660](https://github.com/prefix-dev/rattler-build/pull/660))
- make examples follow some more best practices ([#652](https://github.com/prefix-dev/rattler-build/pull/652))
- fix up example recipe ([#651](https://github.com/prefix-dev/rattler-build/pull/651))
- add github action to documentation ([#633](https://github.com/prefix-dev/rattler-build/pull/633))
- fix CI badge ([#564](https://github.com/prefix-dev/rattler-build/pull/564))
- install rattler-build from homebrew-core ([#469](https://github.com/prefix-dev/rattler-build/pull/469))
- mention the Arch Linux package ([#478](https://github.com/prefix-dev/rattler-build/pull/478))
- fix test documentation ([#466](https://github.com/prefix-dev/rattler-build/pull/466))
- Update README.md ([#354](https://github.com/prefix-dev/rattler-build/pull/354))
- Add reference to installation via homebrew ([#242](https://github.com/prefix-dev/rattler-build/pull/242))
- update and align with new format ([#227](https://github.com/prefix-dev/rattler-build/pull/227))
- Update README.md ([#160](https://github.com/prefix-dev/rattler-build/pull/160))
- beautify readme a little bit ([#152](https://github.com/prefix-dev/rattler-build/pull/152))
- add pre-commit config and ran it. ([#133](https://github.com/prefix-dev/rattler-build/pull/133))
- add dependency installation docs ([#123](https://github.com/prefix-dev/rattler-build/pull/123))
- add docs and release link to README
- add release workflow
- add README and examples

## [0.58.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_core-v0.58.4...rattler_build_core-v0.58.5) - 2026-03-06

### Added

- WASM playground ([#2218](https://github.com/prefix-dev/rattler-build/pull/2218))
- create a TUI ([#692](https://github.com/prefix-dev/rattler-build/pull/692))

### Fixed

- markdown links in README.md ([#2092](https://github.com/prefix-dev/rattler-build/pull/2092))
- stricter input parsing and more lenient parsing of run exports from other packages ([#1271](https://github.com/prefix-dev/rattler-build/pull/1271))
- align recipes with format repo and update readme ([#235](https://github.com/prefix-dev/rattler-build/pull/235))

### Other

- set up release-plz ([#2273](https://github.com/prefix-dev/rattler-build/pull/2273))
- move most of `rattler-build` crate to new `rattler_build_core` ([#2271](https://github.com/prefix-dev/rattler-build/pull/2271))
- update playground URL to playground.rattler.build ([#2228](https://github.com/prefix-dev/rattler-build/pull/2228))
- improve banner image in README ([#2050](https://github.com/prefix-dev/rattler-build/pull/2050))
- Update README banner image and link ([#2049](https://github.com/prefix-dev/rattler-build/pull/2049))
- update documentation style and improve docs ([#2013](https://github.com/prefix-dev/rattler-build/pull/2013))
- *(README)* remove outdated requirement on `patch` command ([#1777](https://github.com/prefix-dev/rattler-build/pull/1777))
- need git to checkout repo ([#1683](https://github.com/prefix-dev/rattler-build/pull/1683))
- do not need tar on host system ([#1659](https://github.com/prefix-dev/rattler-build/pull/1659))
- remove schema link ([#1408](https://github.com/prefix-dev/rattler-build/pull/1408))
- Remove 'pip install' options in recipes ([#1198](https://github.com/prefix-dev/rattler-build/pull/1198))
- update readme ([#959](https://github.com/prefix-dev/rattler-build/pull/959))
- update images in the readme ([#958](https://github.com/prefix-dev/rattler-build/pull/958))
- Fix badge style ([#787](https://github.com/prefix-dev/rattler-build/pull/787))
- new banner ([#763](https://github.com/prefix-dev/rattler-build/pull/763))
- add pixi badge to the readme ([#708](https://github.com/prefix-dev/rattler-build/pull/708))
- update the distro packages section in README.md ([#683](https://github.com/prefix-dev/rattler-build/pull/683))
- add repology packaging status to README ([#663](https://github.com/prefix-dev/rattler-build/pull/663))
- miscellaneous edits throughout for style and wording ([#660](https://github.com/prefix-dev/rattler-build/pull/660))
- make examples follow some more best practices ([#652](https://github.com/prefix-dev/rattler-build/pull/652))
- fix up example recipe ([#651](https://github.com/prefix-dev/rattler-build/pull/651))
- add github action to documentation ([#633](https://github.com/prefix-dev/rattler-build/pull/633))
- fix CI badge ([#564](https://github.com/prefix-dev/rattler-build/pull/564))
- install rattler-build from homebrew-core ([#469](https://github.com/prefix-dev/rattler-build/pull/469))
- mention the Arch Linux package ([#478](https://github.com/prefix-dev/rattler-build/pull/478))
- fix test documentation ([#466](https://github.com/prefix-dev/rattler-build/pull/466))
- Update README.md ([#354](https://github.com/prefix-dev/rattler-build/pull/354))
- Add reference to installation via homebrew ([#242](https://github.com/prefix-dev/rattler-build/pull/242))
- update and align with new format ([#227](https://github.com/prefix-dev/rattler-build/pull/227))
- Update README.md ([#160](https://github.com/prefix-dev/rattler-build/pull/160))
- beautify readme a little bit ([#152](https://github.com/prefix-dev/rattler-build/pull/152))
- add pre-commit config and ran it. ([#133](https://github.com/prefix-dev/rattler-build/pull/133))
- add dependency installation docs ([#123](https://github.com/prefix-dev/rattler-build/pull/123))
- add docs and release link to README
- add release workflow
- add README and examples
