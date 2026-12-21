# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.29](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.28...rattler_build_recipe_generator-v0.1.29) - 2026-12-21

### Fixed

- *(generate-recipe)* handle PyPI extras as conda requirements ([#3006](https://github.com/prefix-dev/rattler-build/pull/3006))
- List each R package once in CRAN recipes ([#3017](https://github.com/prefix-dev/rattler-build/pull/3017))

## [0.1.28](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.27...rattler_build_recipe_generator-v0.1.28) - 2026-12-17

### Other

- update Cargo.toml dependencies

## [0.1.27](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.26...rattler_build_recipe_generator-v0.1.27) - 2026-12-16

### Fixed

- *(generate-recipe)* strip parentheses from legacy PyPI version specifiers ([#3014](https://github.com/prefix-dev/rattler-build/pull/3014))

## [0.1.26](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.25...rattler_build_recipe_generator-v0.1.26) - 2026-12-10

### Fixed

- *(generate-recipe)* resolve LuaRocks rockspec revision for module/version ([#3008](https://github.com/prefix-dev/rattler-build/pull/3008))
- map PyPI requirements to conda-forge names with parselmouth ([#2994](https://github.com/prefix-dev/rattler-build/pull/2994))
- keep the PyPI tree version pin on the root package ([#2993](https://github.com/prefix-dev/rattler-build/pull/2993))
- preserve PyPI console scripts after blank lines ([#2992](https://github.com/prefix-dev/rattler-build/pull/2992))
- use published PyPI source URL when shorthand fails ([#2981](https://github.com/prefix-dev/rattler-build/pull/2981))
- use package names for PyPI dependency tree lookups ([#2980](https://github.com/prefix-dev/rattler-build/pull/2980))
- try the next PyPI index when an sdist is missing ([#2979](https://github.com/prefix-dev/rattler-build/pull/2979))

## [0.1.25](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.24...rattler_build_recipe_generator-v0.1.25) - 2026-12-03

### Added

- Build compiled CRAN packages with the MinGW toolchain on Windows ([#2957](https://github.com/prefix-dev/rattler-build/pull/2957))

## [0.1.24](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.23...rattler_build_recipe_generator-v0.1.24) - 2026-11-16

### Added

- Require the OpenMP runtime for CRAN packages that use OpenMP ([#2935](https://github.com/prefix-dev/rattler-build/pull/2935))

### Fixed

- *(recipe-generator)* resolve relative file URLs from PyPI-compatible indexes ([#2941](https://github.com/prefix-dev/rattler-build/pull/2941))

### Other

- bump `rattler_menuinst` to `0.5.0` ([#2948](https://github.com/prefix-dev/rattler-build/pull/2948))

## [0.1.23](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.22...rattler_build_recipe_generator-v0.1.23) - 2026-11-11

### Added

- Require BLAS and LAPACK for CRAN packages that link them ([#2929](https://github.com/prefix-dev/rattler-build/pull/2929))
- Require the C++ compiler only for CRAN packages with C++ sources ([#2918](https://github.com/prefix-dev/rattler-build/pull/2918))

### Other

- update dependencies and drop getrandom 0.2 pin from playground ([#2934](https://github.com/prefix-dev/rattler-build/pull/2934))

## [0.1.22](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.21...rattler_build_recipe_generator-v0.1.22) - 2026-11-02

### Other

- update Cargo.toml dependencies

## [0.1.21](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.20...rattler_build_recipe_generator-v0.1.21) - 2026-10-30

### Added

- Require the Fortran compiler for CRAN packages with Fortran sources ([#2901](https://github.com/prefix-dev/rattler-build/pull/2901))

### Fixed

- update conda-forge PyPI mapping URL ([#2912](https://github.com/prefix-dev/rattler-build/pull/2912))

### Other

- release 0.80.0 ([#2913](https://github.com/prefix-dev/rattler-build/pull/2913))

## [0.1.20](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.19...rattler_build_recipe_generator-v0.1.20) - 2026-10-29

### Fixed

- comment out markers of build requirements in generated PyPI recipes ([#2897](https://github.com/prefix-dev/rattler-build/pull/2897))

### Other

- *(lint)* switch from taplo to tombi ([#2904](https://github.com/prefix-dev/rattler-build/pull/2904))

## [0.1.19](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.18...rattler_build_recipe_generator-v0.1.19) - 2026-10-27

### Other

- update Cargo.toml dependencies

## [0.1.18](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.17...rattler_build_recipe_generator-v0.1.18) - 2026-10-27

### Added

- Update recipe format of generate-recipe for CRAN ([#2759](https://github.com/prefix-dev/rattler-build/pull/2759))

### Other

- release 0.77.0 ([#2872](https://github.com/prefix-dev/rattler-build/pull/2872))

## [0.1.17](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.16...rattler_build_recipe_generator-v0.1.17) - 2026-10-14

### Added

- check R dependencies against channels, only generate missing ones with --tree ([#2622](https://github.com/prefix-dev/rattler-build/pull/2622))

## [0.1.16](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.15...rattler_build_recipe_generator-v0.1.16) - 2026-10-12

### Other

- update Cargo.toml dependencies

## [0.1.15](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.14...rattler_build_recipe_generator-v0.1.15) - 2026-10-06

### Other

- update Cargo.toml dependencies

## [0.1.14](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.13...rattler_build_recipe_generator-v0.1.14) - 2026-09-30

### Other

- update Cargo.toml dependencies

## [0.1.13](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.12...rattler_build_recipe_generator-v0.1.13) - 2026-09-14

### Other

- update Cargo.toml dependencies

## [0.1.12](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.11...rattler_build_recipe_generator-v0.1.12) - 2026-08-27

### Other

- update Cargo.toml dependencies

## [0.1.11](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.10...rattler_build_recipe_generator-v0.1.11) - 2026-08-21

### Other

- update Cargo.toml dependencies

## [0.1.10](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.9...rattler_build_recipe_generator-v0.1.10) - 2026-08-17

### Other

- update Cargo.toml dependencies

## [0.1.9](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.8...rattler_build_recipe_generator-v0.1.9) - 2026-07-25

### Other

- update dependencies and Rust toolchain to 1.97.1 ([#2679](https://github.com/prefix-dev/rattler-build/pull/2679))

## [0.1.8](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.7...rattler_build_recipe_generator-v0.1.8) - 2026-07-11

### Added

- improve CRAN recipe generation for R packages ([#2597](https://github.com/prefix-dev/rattler-build/pull/2597))
- *(playground)* add PyPI/CRAN/CPAN recipe generator ([#2538](https://github.com/prefix-dev/rattler-build/pull/2538))

### Fixed

- trailing spaces in format_requirement for packages without versions ([#2634](https://github.com/prefix-dev/rattler-build/pull/2634))
- CRAN recipe generation ([#2637](https://github.com/prefix-dev/rattler-build/pull/2637))
- use `skip` condition and platform-split script in generated R recipes ([#2609](https://github.com/prefix-dev/rattler-build/pull/2609))
- switch PyPI sources to use `files.pythonhosted.org` ([#2586](https://github.com/prefix-dev/rattler-build/pull/2586))

## [0.1.7](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.6...rattler_build_recipe_generator-v0.1.7) - 2026-06-18

### Other

- bump rattler crates to latest versions ([#2528](https://github.com/prefix-dev/rattler-build/pull/2528))

## [0.1.6](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.5...rattler_build_recipe_generator-v0.1.6) - 2026-05-20

### Other

- bump rattler crates and migrate to reqwest 0.13 ([#2493](https://github.com/prefix-dev/rattler-build/pull/2493))

## [0.1.5](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.4...rattler_build_recipe_generator-v0.1.5) - 2026-04-13

### Other

- update Cargo.toml dependencies

## [0.1.4](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.3...rattler_build_recipe_generator-v0.1.4) - 2026-03-25

### Other

- update Cargo.toml dependencies

## [0.1.3](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.2...rattler_build_recipe_generator-v0.1.3) - 2026-03-18

### Other

- update Cargo.toml dependencies

## [0.1.2](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.1...rattler_build_recipe_generator-v0.1.2) - 2026-03-17

### Other

- update Cargo.toml dependencies

## [0.1.1](https://github.com/prefix-dev/rattler-build/compare/rattler_build_recipe_generator-v0.1.0...rattler_build_recipe_generator-v0.1.1) - 2026-03-13

### Other

- use Rattler-Build for program name in doc comments and docstrings ([#2289](https://github.com/prefix-dev/rattler-build/pull/2289))
- add readme for all crates ([#2292](https://github.com/prefix-dev/rattler-build/pull/2292))
