use std::{
    collections::HashMap,
    collections::HashSet,
    path::{Path, PathBuf},
};

#[cfg(feature = "cli")]
use clap::Parser;
use indexmap::IndexMap;
use itertools::Itertools;
#[cfg(not(target_arch = "wasm32"))]
use miette::Context;
use miette::IntoDiagnostic;
use rattler_conda_types::NamedChannelOrUrl;
use rattler_conda_types::version_spec::{EqualityOperator, RangeOperator};
#[cfg(not(target_arch = "wasm32"))]
use rattler_conda_types::{Channel, ChannelConfig, PackageName, Subdir};
use rattler_conda_types::{ParseStrictness, Version, VersionSpec};
use rattler_digest::compute_bytes_digest;
#[cfg(not(target_arch = "wasm32"))]
use rattler_repodata_gateway::{Gateway, RepoData};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use url::Url;

use crate::serialize::{
    self, RTest, RTestInner, Requirement, Script, ScriptStep, ScriptTest, ScriptTestFiles,
    ScriptTestRequirements, Test, UrlSourceElement,
};
use crate::tarball;
#[cfg(not(target_arch = "wasm32"))]
use crate::write_recipe;
/// Package metadata returned by the R-universe/CRAN API.
#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
pub struct PackageInfo {
    pub Package: String,
    pub Title: String,
    pub Description: String,
    pub Version: String,
    pub Author: String,
    pub Maintainer: String,
    pub License: String,
    pub URL: Option<String>,
    pub NeedsCompilation: String,
    pub Packaged: Packaged,
    pub Repository: String,
    #[serde(rename = "Date/Publication")]
    pub DatePublication: Option<String>,
    pub _user: String,
    pub _type: String,
    pub _file: String,
    pub _fileid: String,
    pub _filesize: i64,
    pub _created: String,
    pub _published: String,
    pub _upstream: String,
    /// Development repository detected by R-universe (e.g. the GitHub project),
    /// as opposed to `_upstream`, which is the CRAN mirror on GitHub.
    pub _devurl: Option<String>,
    pub _commit: Commit,
    pub _maintainer: Maintainer,
    pub _distro: String,
    pub _host: String,
    pub _status: String,
    pub _pkgdocs: Option<String>,
    /// URL of the package's pkgdown documentation site, if any.
    pub _pkgdown: Option<String>,
    pub _srconly: Option<String>,
    pub _winbinary: Option<String>,
    pub _macbinary: Option<String>,
    pub _wasmbinary: Option<String>,
    pub _buildurl: String,
    pub _registered: bool,
    pub _dependencies: Vec<Dependency>,
}

/// Packaging time and user information.
#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
pub struct Packaged {
    pub Date: String,
    pub User: String,
}

/// Options to control CRAN/R recipe generation.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "cli", derive(Parser))]
pub struct CranOpts {
    /// The R Universe to fetch the package from (defaults to `cran`)
    #[cfg_attr(feature = "cli", arg(short, long))]
    pub universe: Option<String>,

    /// Also create recipes for the dependencies that are not available in the
    /// `--check-available` channels (default: conda-forge)
    #[cfg_attr(feature = "cli", arg(short, long))]
    pub tree: bool,

    /// With `--tree`, create recipes for every dependency, without checking
    /// whether it is already available
    #[cfg_attr(feature = "cli", arg(long, requires = "tree"))]
    pub all: bool,

    /// Check dependencies against this channel (can be repeated) and warn
    /// about the ones it doesn't have
    #[cfg_attr(feature = "cli", arg(long, value_name = "CHANNEL"))]
    pub check_available: Vec<NamedChannelOrUrl>,

    /// Name of the package to generate
    pub package: String,

    /// Whether to write the recipe to a folder
    #[cfg_attr(feature = "cli", arg(short, long))]
    pub write: bool,

    /// GitHub handle(s) to list under `extra.recipe-maintainers` (repeatable)
    #[cfg_attr(
        feature = "cli",
        arg(short, long = "maintainer", value_name = "GITHUB_ID")
    )]
    pub maintainers: Vec<String>,

    /// Shape the recipe for a conda-forge staged-recipes submission: download
    /// through conda-forge's `cran_mirror` variant, leave out the `skip` for a
    /// minimum R version, require the C standard library next to the
    /// compilers, list `conda-forge/r` as a maintainer and append the
    /// package's DESCRIPTION file for reviewers
    #[cfg_attr(feature = "cli", arg(long))]
    pub staged_recipes: bool,
}

/// Commit information from the R-universe/CRAN API.
#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
pub struct Commit {
    pub id: String,
    pub author: String,
    pub committer: String,
    pub message: String,
    pub time: i64,
}

/// Maintainer information from the R-universe/CRAN API.
#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
pub struct Maintainer {
    pub name: String,
    pub email: String,
    pub login: Option<String>,
}

/// Dependency specification for a CRAN package, including role and version.
#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
pub struct Dependency {
    pub package: String,
    pub version: Option<String>,
    pub role: String,
}

/// Prefix-relative directory that the `r-base` package installs the standard
/// license texts into. Combined with a license id (see [`r_bundled_license`])
/// this yields a [`LateBoundPath`]-style `${{ PREFIX }}` reference that
/// rattler-build resolves at packaging time.
///
/// [`LateBoundPath`]: rattler_build_types::late_bound_path::LateBoundPath
const R_LICENSE_DIR: &str = "${{ PREFIX }}/lib/R/share/licenses/";

/// Map an SPDX license id to the matching license file shipped by `r-base`
/// under `lib/R/share/licenses/`, if one exists.
///
/// R packages frequently only declare a standard license (e.g. `GPL-2`) without
/// bundling the license text in their sources. conda-forge handles this by
/// pointing `license_file` at the copy that `r-base` installs, which is what
/// this mapping reproduces. `*-or-later` expressions map to the base version
/// file, which is the one actually named by the license.
fn r_bundled_license(spdx: &str) -> Option<&'static str> {
    Some(match spdx {
        "GPL-2.0-only" | "GPL-2.0-or-later" => "GPL-2",
        "GPL-3.0-only" | "GPL-3.0-or-later" => "GPL-3",
        "LGPL-2.0-only" | "LGPL-2.0-or-later" => "LGPL-2",
        "LGPL-2.1-only" | "LGPL-2.1-or-later" => "LGPL-2.1",
        "LGPL-3.0-only" | "LGPL-3.0-or-later" => "LGPL-3",
        "AGPL-3.0-only" | "AGPL-3.0-or-later" => "AGPL-3",
        "Artistic-2.0" => "Artistic-2.0",
        "BSD-2-Clause" => "BSD_2_clause",
        "BSD-3-Clause" => "BSD_3_clause",
        "MIT" => "MIT",
        "MPL-2.0" => "MPL-2.0",
        "Apache-2.0" => "Apache-2.0",
        "CC0-1.0" => "CC0",
        _ => return None,
    })
}

/// Parse a CRAN `License:` field into an SPDX expression and the list of
/// license files to ship.
///
/// The returned license files are, in order, any standard licenses provided by
/// `r-base` (referenced via `${{ PREFIX }}`) followed by any package-local file
/// declared via `+ file LICENSE`.
fn map_license(license: &str) -> (Option<String>, Vec<String>) {
    let license_replacements: HashMap<&str, &str> = [
        ("GPL-3", "GPL-3.0-only"),
        ("GPL-2", "GPL-2.0-only"),
        ("GPL (>= 3)", "GPL-3.0-or-later"),
        ("GPL (>= 3.0)", "GPL-3.0-or-later"),
        ("GPL (>= 2)", "GPL-2.0-or-later"),
        ("GPL (>= 2.0)", "GPL-2.0-or-later"),
        ("GPL (== 3)", "GPL-3.0-only"),
        ("GPL (== 2)", "GPL-2.0-only"),
        ("LGPL-3", "LGPL-3.0-only"),
        ("LGPL-2", "LGPL-2.0-only"),
        ("LGPL-2.1", "LGPL-2.1-only"),
        ("LGPL (>= 3)", "LGPL-3.0-or-later"),
        ("LGPL (>= 2)", "LGPL-2.0-or-later"),
        ("LGPL (>= 2.1)", "LGPL-2.1-or-later"),
        ("BSD_3_clause", "BSD-3-Clause"),
        ("BSD_2_clause", "BSD-2-Clause"),
        ("Apache License (== 2.0)", "Apache-2.0"),
        ("Apache License 2.0", "Apache-2.0"),
        ("MIT License", "MIT"),
        ("CC0", "CC0-1.0"),
        ("CC BY 4.0", "CC-BY-4.0"),
        ("CC BY-NC 4.0", "CC-BY-NC-4.0"),
        ("CC BY-SA 4.0", "CC-BY-SA-4.0"),
        ("AGPL-3", "AGPL-3.0-only"),
        ("AGPL (>= 3)", "AGPL-3.0-or-later"),
        ("EPL", "EPL-1.0"),
        ("EUPL", "EUPL-1.1"),
        ("Mozilla Public License 1.0", "MPL-1.0"),
        ("Mozilla Public License 2.0", "MPL-2.0"),
    ]
    .iter()
    .cloned()
    .collect();

    // Split the license string at '|' to separate licenses
    let parts: Vec<&str> = license.split(&['|', '+']).map(str::trim).collect();

    let mut final_licenses = Vec::new();
    let mut license_files = Vec::new();
    let mut package_license_file = None;

    for part in parts {
        if part.to_lowercase().contains("file") {
            // This part points at a license file shipped inside the package
            // sources (e.g. `MIT + file LICENSE`).
            package_license_file = part.split_whitespace().last().map(|s| s.to_string());
        } else {
            // This part is a license
            let mapped = license_replacements.get(part).map_or(part, |&s| s);
            // If `r-base` ships the text for this license, reference its copy so
            // the built package carries a license file even when the upstream
            // sources do not include one.
            if let Some(bundled) = r_bundled_license(mapped) {
                let path = format!("{R_LICENSE_DIR}{bundled}");
                if !license_files.contains(&path) {
                    license_files.push(path);
                }
            }
            final_licenses.push(mapped.to_string());
        }
    }

    if let Some(file) = package_license_file {
        license_files.push(file);
    }

    let final_license = if final_licenses.is_empty() {
        None
    } else {
        Some(final_licenses.join(" OR "))
    };

    (final_license, license_files)
}

fn format_r_package(package: &str, version: Option<&String>) -> String {
    let mut res = format!("r-{}", package.to_lowercase());
    if let Some(version) = version {
        res.push_str(&format!(" {}", r_version(version)));
    }
    res
}

/// An R version constraint as a conda spec writes it: without whitespace.
fn r_version(version: &str) -> String {
    version.split_whitespace().collect()
}

/// One requirement per R package of `dependent`. A package is often named by
/// more than one of `Depends`, `Imports` and `LinkingTo`, with different
/// constraints (typically `LinkingTo: Rcpp` next to `Imports: Rcpp (>= 0.11.1)`):
/// it keeps the place of its first entry and the strictest of its constraints.
/// Fails when its constraints cannot be combined.
fn r_requirements<'a>(
    dependent: &str,
    deps: impl IntoIterator<Item = &'a Dependency>,
) -> miette::Result<Vec<String>> {
    let mut constraints: IndexMap<&str, Vec<String>> = IndexMap::new();
    for dep in deps {
        let versions = constraints.entry(dep.package.as_str()).or_default();
        if let Some(version) = &dep.version {
            let version = r_version(version);
            if !versions.contains(&version) {
                versions.push(version);
            }
        }
    }
    constraints
        .into_iter()
        .map(|(package, versions)| {
            let version = match versions.as_slice() {
                [] => None,
                // A single constraint is passed on as upstream wrote it.
                [version] => Some(version.clone()),
                _ => Some(strictest_constraint(&versions).map_err(|reason| {
                    miette::miette!(
                        "{dependent} requires {package} with constraints that cannot be combined ({}): {reason}",
                        versions.join(", ")
                    )
                })?),
            };
            Ok(format_r_package(package, version.as_ref()))
        })
        .collect()
}

/// A lower or upper bound on a version: the constraint that sets it, its
/// version, and whether that version itself is allowed.
struct Bound<'a> {
    constraint: &'a str,
    version: Version,
    inclusive: bool,
}

/// The strictest of several constraints on one R package, as a conda version
/// spec: the highest lower bound and the lowest upper bound, as upstream wrote
/// them. `==` bounds from both sides, and `!=` is kept next to the bounds. Of
/// equally strict bounds the first is kept. Fails, with the reason, when no
/// version is within the bounds, or when a constraint is not one of R's
/// comparisons with a version.
///
/// Versions are compared as conda compares them, because conda is what reads
/// the spec: `1.5-0` equals `1.5.0`, and `2.26` equals `2.26.0`.
fn strictest_constraint(constraints: &[String]) -> Result<String, String> {
    let mut lower: Option<Bound> = None;
    let mut upper: Option<Bound> = None;
    let mut excluded = Vec::new();
    for constraint in constraints {
        let spec = VersionSpec::from_str(constraint, ParseStrictness::Lenient)
            .map_err(|err| format!("`{constraint}` is not a version constraint: {err}"))?;
        let bound = |version, inclusive| Bound {
            constraint,
            version,
            inclusive,
        };
        let (new_lower, new_upper) = match spec {
            VersionSpec::Range(RangeOperator::GreaterEquals, version) => {
                (Some(bound(version, true)), None)
            }
            VersionSpec::Range(RangeOperator::Greater, version) => {
                (Some(bound(version, false)), None)
            }
            VersionSpec::Range(RangeOperator::LessEquals, version) => {
                (None, Some(bound(version, true)))
            }
            VersionSpec::Range(RangeOperator::Less, version) => (None, Some(bound(version, false))),
            VersionSpec::Exact(EqualityOperator::Equals, version) => (
                Some(bound(version.clone(), true)),
                Some(bound(version, true)),
            ),
            VersionSpec::Exact(EqualityOperator::NotEquals, _) => {
                excluded.push(constraint.as_str());
                continue;
            }
            _ => {
                return Err(format!("`{constraint}` is not a comparison with a version"));
            }
        };
        // At the same version `>` is stricter than `>=`, and `<` than `<=`.
        // Comparing strictly keeps the first of equally strict bounds.
        if let Some(new) = new_lower
            && lower.as_ref().is_none_or(|current| {
                (&new.version, !new.inclusive) > (&current.version, !current.inclusive)
            })
        {
            lower = Some(new);
        }
        if let Some(new) = new_upper
            && upper.as_ref().is_none_or(|current| {
                (&new.version, new.inclusive) < (&current.version, current.inclusive)
            })
        {
            upper = Some(new);
        }
    }

    if let (Some(lower), Some(upper)) = (&lower, &upper) {
        let empty = lower.version > upper.version
            || (lower.version == upper.version && !(lower.inclusive && upper.inclusive));
        if empty {
            return Err(format!(
                "no version is within `{}` and `{}`",
                lower.constraint, upper.constraint
            ));
        }
    }
    Ok(lower
        .iter()
        .chain(&upper)
        .map(|bound| bound.constraint)
        .chain(excluded)
        // An `==` constraint is both bounds.
        .unique()
        .join(","))
}

/// What the CRAN source tarball tells us beyond the R-universe metadata.
#[derive(Debug, Default)]
struct CranTarball {
    /// SHA256 of the downloaded tarball; only recorded when the archive could
    /// be read and came from the host the recipe's source URLs reference (the
    /// CRAN mirror).
    sha256: Option<String>,
    /// The package's `DESCRIPTION` file (`<package>/DESCRIPTION`).
    description: Option<String>,
    /// Whether the package ships the testthat runner, `tests/testthat.R`.
    has_testthat_runner: bool,
    /// Whether `src/` holds Fortran sources, at any depth: vendored libraries
    /// in subdirectories are built by the package's own make rules, and also
    /// need the Fortran compiler.
    has_fortran_sources: bool,
    /// Whether `src/` holds C++ sources, at any depth, as for Fortran.
    has_cxx_sources: bool,
    /// Whether a `src/Makevars*` file links R's BLAS or LAPACK.
    links_blas_lapack: bool,
    /// Whether a `src/Makevars*` file uses R's OpenMP flags.
    uses_openmp: bool,
}

/// The Makevars files R reads from `src/`: `Makevars.in` is the template a
/// `configure` script turns into `Makevars`, and Windows builds prefer
/// `Makevars.ucrt` over `Makevars.win` over `Makevars`.
const MAKEVARS: &[&str] = &[
    "src/Makevars",
    "src/Makevars.in",
    "src/Makevars.win",
    "src/Makevars.ucrt",
];

/// Whether the make file `contents` reference the make variable `name`, as
/// `$(name)` or `${name}`.
fn references_make_variable(contents: &str, name: &str) -> bool {
    contents.contains(&format!("$({name})")) || contents.contains(&format!("${{{name}}}"))
}

impl CranTarball {
    fn parse(bytes: &[u8]) -> miette::Result<Self> {
        // One decompression pass for everything the tarball can tell us. A
        // failure here means the bytes are not a source archive at all, so
        // nothing about them — the checksum included — can be trusted.
        let wanted: Vec<&str> = ["DESCRIPTION", "tests/testthat.R"]
            .into_iter()
            .chain(MAKEVARS.iter().copied())
            .collect();
        let mut scan = tarball::scan_archive(bytes, &wanted)?;
        let makevars: Vec<&str> = MAKEVARS
            .iter()
            .filter_map(|file| scan.files.get(file).map(String::as_str))
            .collect();
        // Whether a Makevars file references any of the make variables `names`.
        let makevars_reference = |names: &[&str]| {
            makevars.iter().any(|contents| {
                names
                    .iter()
                    .any(|name| references_make_variable(contents, name))
            })
        };
        // Writing R Extensions asks for `$(BLAS_LIBS)` wherever
        // `$(LAPACK_LIBS)` is used, as some implementations ship LAPACK apart
        // from BLAS, so either one needs both libraries.
        let links_blas_lapack = makevars_reference(&["BLAS_LIBS", "LAPACK_LIBS"]);
        let uses_openmp = makevars_reference(&[
            "SHLIB_OPENMP_CFLAGS",
            "SHLIB_OPENMP_CXXFLAGS",
            "SHLIB_OPENMP_FFLAGS",
            "SHLIB_OPENMP_FCFLAGS",
        ]);
        let src_files: Vec<PathBuf> = scan
            .paths
            .iter()
            .filter_map(|path| tarball::strip_archive_prefix(path, "src"))
            .collect();
        Ok(Self {
            sha256: Some(hex::encode(compute_bytes_digest::<Sha256>(bytes))),
            description: scan.files.remove("DESCRIPTION"),
            has_testthat_runner: scan.files.contains_key("tests/testthat.R"),
            has_fortran_sources: src_files
                .iter()
                .any(|path| has_extension(path, FORTRAN_EXTENSIONS)),
            has_cxx_sources: src_files
                .iter()
                .any(|path| has_extension(path, CXX_EXTENSIONS)),
            links_blas_lapack,
            uses_openmp,
        })
    }
}

/// Extensions of Fortran source files. R compiles `.f`, `.f90` and `.f95`
/// files itself; the other extensions, and the upper-case forms that ask for
/// preprocessing, show up in vendored code built by the package's own make
/// rules.
const FORTRAN_EXTENSIONS: &[&str] = &["f", "f90", "f95", "f03", "f08"];

/// Extensions of C++ source files. R compiles `.cc` and `.cpp` files itself;
/// the others show up in vendored code, as for [`FORTRAN_EXTENSIONS`].
const CXX_EXTENSIONS: &[&str] = &["cc", "cpp", "cxx", "c++"];

/// Whether the extension of `path` is one of `extensions`, ignoring case.
fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|wanted| extension.eq_ignore_ascii_case(wanted))
        })
}

/// Checks which dependencies already exist in the `--check-available`
/// channels. CRAN package `foo` is packaged as `r-foo` by convention, so no
/// name mapping is needed.
#[cfg(not(target_arch = "wasm32"))]
struct AvailableChannels {
    gateway: Gateway,
    channels: Vec<Channel>,
    display: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl AvailableChannels {
    fn new(channels: &[NamedChannelOrUrl]) -> miette::Result<Option<Self>> {
        if channels.is_empty() {
            return Ok(None);
        }
        let channel_config =
            ChannelConfig::default_with_root_dir(std::env::current_dir().into_diagnostic()?);
        Ok(Some(Self {
            gateway: Gateway::new(),
            channels: channels
                .iter()
                .map(|channel| channel.clone().into_channel(&channel_config))
                .collect::<Result<_, _>>()
                .into_diagnostic()?,
            display: channels.iter().join(", "),
        }))
    }

    /// Returns the dependencies that none of the channels provide, sorted.
    async fn missing(&self, deps: &HashSet<String>) -> miette::Result<Vec<String>> {
        let mut missing = Vec::new();
        let mut names = HashMap::new();
        for dep in deps {
            match format_r_package(dep, None).parse::<PackageName>() {
                Ok(name) => {
                    names.insert(name, dep);
                }
                // Not a valid conda package name, so no channel can have it.
                Err(_) => missing.push(dep.clone()),
            }
        }

        if !names.is_empty() {
            let repodata = self
                .gateway
                .query(
                    self.channels.clone(),
                    Subdir::current().into_iter().chain([Subdir::NoArch]),
                    names.keys().cloned(),
                )
                .recursive(false)
                .await
                .into_diagnostic()
                .with_context(|| format!("failed to query {}", self.display))?;
            let available: HashSet<&PackageName> = repodata
                .iter()
                .flat_map(RepoData::iter)
                .map(|record| &record.package_record.name)
                .collect();
            missing.extend(
                names
                    .iter()
                    .filter(|(name, _)| !available.contains(name))
                    .map(|(_, dep)| (*dep).clone()),
            );
        }

        missing.sort();
        Ok(missing)
    }
}

/// Append the package's DESCRIPTION file to the rendered recipe as a comment
/// block, in the format `conda skeleton cran` used, so that reviewers can check
/// the recipe against the upstream metadata without opening the tarball.
fn append_description_comment(recipe: &str, description: &str) -> String {
    let mut out = recipe.trim_end_matches('\n').to_string();
    out.push_str("\n\n# The original CRAN metadata for this package was:\n\n");
    for line in description
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
    {
        out.push_str("# ");
        out.push_str(&serialize::comment_text(line));
        out.push('\n');
    }
    out
}

// Found when running `installed.packages()` in an `r-base` environment
// Updated for `R 4.4.1`
const R_BUILTINS: &[&str] = &[
    "base",
    "compiler",
    "datasets",
    "graphics",
    "grDevices",
    "grid",
    "methods",
    "parallel",
    "splines",
    "stats",
    "stats4",
    "tcltk",
    "tools",
    "utils",
];

/// The build command of pure-R (`noarch: generic`) packages, as conda-forge
/// writes it. `${{ R }}` is replaced by the path of the host prefix's R. Such
/// a package is never cross-compiled, so that R can always run.
const NOARCH_R_CMD_INSTALL: &str = "${{ R }} CMD INSTALL --build .";

/// The build command of compiled packages. `R` is left for the shell to find
/// at build time: when cross-compiling, the activation of `cross-r-base` puts
/// the R of the build platform first. `${{ R }}` is replaced before any
/// activation happens, and the R of the host prefix cannot run there.
const COMPILED_R_CMD_INSTALL: &str = "R CMD INSTALL --build .";

/// Build script for compiled packages: [`COMPILED_R_CMD_INSTALL`] with
/// `R_ARGS` passed through (spelled per shell), so that recipe authors can
/// inject e.g. `--configure-args`. Pure-R packages have no configure step.
fn compiled_build_script() -> Script {
    Script::Steps(vec![ScriptStep {
        condition: "win".to_string(),
        then: format!("{COMPILED_R_CMD_INSTALL} %R_ARGS%"),
        otherwise: Some(format!("{COMPILED_R_CMD_INSTALL} ${{R_ARGS}}")),
    }])
}

/// `cross-r-base` is required to cross-compile; `r_base` is the conda-forge
/// variant key pinning the R version. The variant names a `major.minor`
/// series (e.g. `4.5`), so `.*` is needed to match its patch releases.
fn cross_r_base_requirement() -> Requirement {
    Requirement::Conditional {
        condition: "build_platform != target_platform".to_string(),
        then: vec!["cross-r-base ${{ r_base }}.*".to_string()],
    }
}

/// The MSYS2 tools `R CMD INSTALL` runs on Windows, as conda-forge's R recipes
/// list them: the shell utilities of R's own make files and build scripts,
/// `make`, and `zip` to package the binary build.
const M2_BUILD_TOOLS: &[&str] = &[
    "m2-filesystem",
    "m2-make",
    "m2-sed",
    "m2-coreutils",
    "m2-zip",
];

/// The CRAN mirror the generated recipes download from: the CDN that
/// conda-forge also pins its `cran_mirror` variant to.
const CRAN_MIRROR: &str = "https://cloud.r-project.org";

/// Choices the caller makes about the shape of the generated recipe.
#[derive(Debug, Default)]
pub struct RecipeOptions {
    /// GitHub handles to list under `extra.recipe-maintainers`.
    pub maintainers: Vec<String>,
    /// Follow the conventions of a conda-forge staged-recipes submission:
    /// download through conda-forge's `cran_mirror` variant rather than from a
    /// mirror named in the recipe. rattler-build itself knows no `cran_mirror`,
    /// so such a recipe needs a variant config that defines one. Also leaves
    /// out the `skip` for a minimum R version, which the R versions conda-forge
    /// builds for make unnecessary, requires `${{ stdlib("c") }}` next to the
    /// compilers of a compiled package, as conda-forge's linter demands, lists
    /// [`CONDA_FORGE_R_TEAM`] first among the maintainers, and appends the
    /// package's DESCRIPTION file to the recipe as a comment block.
    pub staged_recipes: bool,
}

/// The conda-forge team that co-maintains the R feedstocks, so that it can
/// help keep a newly submitted one up to date.
const CONDA_FORGE_R_TEAM: &str = "conda-forge/r";

/// Placeholder maintainer when none is given on the command line (the same
/// convention grayskull uses).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const DEFAULT_MAINTAINER: &str = "AddYourGitHubIdHere";

/// The maintainers to list for a recipe generated from the command line:
/// the ones given, or a placeholder reminding the author to fill them in.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn cli_maintainers(given: &[String]) -> Vec<String> {
    if given.is_empty() {
        vec![DEFAULT_MAINTAINER.to_string()]
    } else {
        given.to_vec()
    }
}

/// The R version that a `Depends: R (>= x.y.z)` constraint asks for at least,
/// as `(major, minor)`. Only lower bounds (`>=` and `>`) with numeric
/// components are understood; anything else gives `None`. R separates the
/// components of a version with `.` or `-`.
fn r_minimum_version(constraint: &str) -> Option<(u64, Option<u64>)> {
    let constraint = constraint.trim();
    let version = constraint
        .strip_prefix(">=")
        .or_else(|| constraint.strip_prefix('>'))?;
    let mut components = version.trim().split(['.', '-']);
    let major = components.next()?.parse().ok()?;
    let minor = components.next().map(str::parse).transpose().ok()?;
    Some((major, minor))
}

/// The rattler-build `skip` expression for an R older than `major.minor`.
fn r_skip_condition((major, minor): (u64, Option<u64>)) -> String {
    match minor {
        Some(minor) => format!("match(r_base, \"<{major}.{minor}\")"),
        None => format!("match(r_base, \"<{major}\")"),
    }
}

/// Fetch the metadata of `package` from the R-universe API of `universe`.
async fn fetch_package_info(
    client: &reqwest::Client,
    package: &str,
    universe: &str,
) -> miette::Result<PackageInfo> {
    client
        .get(format!(
            "https://{universe}.r-universe.dev/api/packages/{package}"
        ))
        .send()
        .await
        .into_diagnostic()?
        .error_for_status()
        .into_diagnostic()?
        .json::<PackageInfo>()
        .await
        .into_diagnostic()
}

/// Where the CRAN mirror `mirror` serves the tarball named `file`: CRAN moves
/// superseded versions to `Archive/<package>/`, so that is the fallback.
fn cran_source_urls(mirror: &str, package: &str, file: &str) -> Vec<String> {
    vec![
        format!("{mirror}/src/contrib/{file}"),
        format!("{mirror}/src/contrib/Archive/{package}/{file}"),
    ]
}

/// The URLs that may serve the tarball named `file`, in the order to try.
/// CRAN hosts its own files; every other universe serves them through
/// r-universe.dev.
fn tarball_urls(universe: &str, package: &str, file: &str) -> Vec<String> {
    if universe == "cran" {
        cran_source_urls(CRAN_MIRROR, package, file)
    } else {
        vec![format!(
            "https://{universe}.r-universe.dev/src/contrib/{file}"
        )]
    }
}

/// Read the package's source tarball from the first of `urls` that serves a
/// readable archive.
async fn fetch_tarball(client: &reqwest::Client, urls: &[String]) -> Option<CranTarball> {
    for url in urls {
        match tarball::download(client, url.as_str()).await {
            Ok(bytes) => match CranTarball::parse(&bytes) {
                Ok(tarball) => return Some(tarball),
                Err(e) => tracing::warn!("{url} is not a readable source archive: {e}"),
            },
            Err(e) => tracing::debug!("Could not download {url}: {e}"),
        }
    }
    None
}

/// Fetch the metadata of `package` and, best-effort, its tarball: `None` when
/// it could not be downloaded, e.g. in restricted environments (WASM/browser
/// with no CORS on cran.r-project.org).
async fn fetch_package(
    client: &reqwest::Client,
    package: &str,
    universe: &str,
) -> miette::Result<(PackageInfo, Option<CranTarball>)> {
    tracing::info!("Generating R recipe for {}", package);
    let info = fetch_package_info(client, package, universe).await?;

    let urls = tarball_urls(universe, &info.Package, &info._file);
    let mut tarball = fetch_tarball(client, &urls).await;
    match tarball.as_mut() {
        None => tracing::warn!(
            "Could not read {} from {} — the recipe will not contain a checksum; add the sha256 by hand.",
            info._file,
            urls.join(" or ")
        ),
        // The recipe's source URLs point at the CRAN mirror, and r-universe
        // rebuilds tarballs, so its hash would not match what the recipe
        // downloads.
        Some(tarball) if universe != "cran" => {
            tarball.sha256 = None;
            tracing::warn!(
                "The package comes from the {universe} universe: the recipe's source URLs and \
                 checksum need manual attention."
            );
        }
        Some(_) => {}
    }

    Ok((info, tarball))
}

/// Turn R-universe package metadata (plus what the tarball told us, when it
/// could be downloaded) into a recipe.
///
/// `options.maintainers` fills `extra.recipe-maintainers` (omitted when empty).
/// Also returns the R packages the recipe depends on, for `--tree`. Fails when
/// the constraints on a dependency cannot be combined.
fn package_info_to_recipe(
    info: &PackageInfo,
    tarball: Option<&CranTarball>,
    options: &RecipeOptions,
) -> miette::Result<(serialize::Recipe, HashSet<String>)> {
    let mut recipe = serialize::Recipe::default();

    recipe
        .context
        .insert("version".to_string(), info.Version.clone());

    recipe.package.name = format_r_package(&info.Package, None);
    // CRAN allows `-` in versions (e.g. `0.7-5.1`), conda does not; conda-forge
    // maps it to `_`.
    recipe.package.version = if info.Version.contains('-') {
        "${{ version | replace(\"-\", \"_\") }}".to_string()
    } else {
        "${{ version }}".to_string()
    };

    // A staged-recipes submission downloads through conda-forge's pinned
    // `cran_mirror`; anywhere else the recipe has to name a mirror itself,
    // because rattler-build defines no such variable. The variant then enters
    // the build hash, which conda-forge accepts; `ignore_keys` would only stop
    // matrix expansion, and conda-smithy drops ignored keys from `.ci_support`
    // so the recipe could no longer render (conda-forge/conda-smithy#2716).
    let mirror = if options.staged_recipes {
        "${{ cran_mirror }}"
    } else {
        CRAN_MIRROR
    };
    let file_name = format!("{}_${{{{ version }}}}.tar.gz", info.Package);
    recipe.source.push(
        UrlSourceElement {
            url: cran_source_urls(mirror, &info.Package, &file_name),
            sha256: tarball.and_then(|tarball| tarball.sha256.clone()),
            md5: None,
        }
        .into(),
    );

    recipe.build.number = "0".to_string();

    // Whether the package contains code that has to be compiled. Packages that
    // declare `LinkingTo` dependencies also compile against those headers, so
    // they need a compiler even if `NeedsCompilation` is not set to `yes`.
    let mut needs_compilation = info.NeedsCompilation == "yes";

    // `r-base` is always listed without a version pin; instead a minimum-R
    // constraint from `Depends: R (>= x.y.z)` is expressed as a `skip`
    // condition so variant selectors (r_base) control it at solve time. Such
    // recipes therefore need an `r_base` variant: `match()` on an undefined
    // variable is true, so without one the output is skipped.
    let r_base = "r-base".to_string();
    let mut host_deps = Vec::new();
    let mut run_deps = Vec::new();
    let mut suggested = Vec::new();
    // The testthat test dependency keeps whatever constraint upstream declares
    // in its Suggests entry.
    let mut testthat_requirement = "r-testthat".to_string();

    let mut remaining_deps = HashSet::new();
    for dep in info._dependencies.iter() {
        if dep.package == "R" {
            continue;
        }

        // skip builtins (these ship as part of `r-base`)
        if R_BUILTINS.contains(&dep.package.as_str()) {
            continue;
        }

        if dep.role == "LinkingTo" {
            // Headers needed at build time; pulls in a compiler.
            host_deps.push(dep);
            needs_compilation = true;
            remaining_deps.insert(dep.package.clone());
        } else if dep.role == "Imports" || dep.role == "Depends" {
            host_deps.push(dep);
            run_deps.push(dep);
            remaining_deps.insert(dep.package.clone());
        } else if dep.role == "Suggests" {
            if dep.package == "testthat" {
                testthat_requirement = format_r_package(&dep.package, dep.version.as_ref());
            }
            suggested.push(format_r_package(&dep.package, dep.version.as_ref()));
        }
    }

    if !options.staged_recipes {
        // Several entries may bound R; the strictest lower bound decides.
        recipe.build.skip = info
            ._dependencies
            .iter()
            .filter(|dep| dep.package == "R")
            .filter_map(|dep| r_minimum_version(dep.version.as_deref()?))
            .max()
            .map(r_skip_condition);
    }

    let mut host = r_requirements(&info.Package, host_deps)?;
    if tarball.is_some_and(|tarball| tarball.links_blas_lapack) {
        // conda-forge's BLAS and LAPACK interfaces; the implementation behind
        // them is chosen at install time.
        host.extend(["libblas".to_string(), "liblapack".to_string()]);
    }
    recipe.requirements.host = std::iter::once(r_base.clone())
        .chain(host)
        .map(Requirement::from)
        .collect();
    if tarball.is_some_and(|tarball| tarball.uses_openmp) {
        // The OpenMP runtime of the platform's compilers: clang on macOS, GCC
        // (MinGW on Windows) everywhere else.
        recipe.requirements.host.extend([
            Requirement::Conditional {
                condition: "osx".to_string(),
                then: vec!["llvm-openmp".to_string()],
            },
            Requirement::Conditional {
                condition: "not osx".to_string(),
                then: vec!["libgomp".to_string()],
            },
        ]);
    }
    recipe.requirements.run = std::iter::once(r_base)
        .chain(r_requirements(&info.Package, run_deps)?)
        .map(Requirement::from)
        // Suggested dependencies follow the real ones, as comments.
        .chain(suggested.into_iter().map(Requirement::suggested))
        .collect();

    if needs_compilation {
        // Compiled packages need a toolchain, `cross-r-base` for cross builds,
        // and rpaths so the linker can find R's shared libraries.
        // The C compiler is always needed: R links shared objects with it,
        // even those built from Fortran sources.
        let mut languages = vec!["c"];
        // A C-only package must not get the C++ compiler, or the C++ runtime
        // it adds to the run requirements is reported as unused. Without the
        // tarball the sources are unknown, so C++ is assumed.
        if tarball.is_none_or(|tarball| tarball.has_cxx_sources) {
            languages.push("cxx");
        }
        if tarball.is_some_and(|tarball| tarball.has_fortran_sources) {
            languages.push("fortran");
        }
        // R on Windows builds packages with MinGW GCC and MSYS2 tools, the
        // `m2w64_*` compilers and `m2-*` packages of conda-forge, as Rtools
        // does for CRAN.
        let toolchain = |compiler_prefix: &str| -> Vec<String> {
            let mut specs: Vec<String> = languages
                .iter()
                .map(|language| format!("${{{{ compiler(\"{compiler_prefix}{language}\") }}}}"))
                .collect();
            if options.staged_recipes {
                // conda-forge's linter requires the C standard library next to
                // a compiler. rattler-build itself knows no `c_stdlib`, so a
                // plain build could not render it.
                specs.push(format!("${{{{ stdlib(\"{compiler_prefix}c\") }}}}"));
            }
            specs
        };
        let mut unix = toolchain("");
        unix.push("make".to_string());
        let mut windows = toolchain("m2w64_");
        windows.extend(M2_BUILD_TOOLS.iter().map(|tool| tool.to_string()));
        recipe.requirements.build = vec![
            cross_r_base_requirement(),
            Requirement::Conditional {
                condition: "not win".to_string(),
                then: unix,
            },
            Requirement::Conditional {
                condition: "win".to_string(),
                then: windows,
            },
        ];
        recipe.build.dynamic_linking = Some(serialize::DynamicLinking {
            rpaths: vec!["lib/R/lib/".to_string(), "lib/".to_string()],
        });
        recipe.build.script = compiled_build_script();
    } else {
        // Pure-R packages are architecture independent.
        recipe.build.noarch = Some("generic".to_string());
        recipe.build.script = NOARCH_R_CMD_INSTALL.into();
    }

    // `URL:` lists one or more URLs separated by commas and/or whitespace; the
    // first one is the package's home page by convention. Without one, a CRAN
    // package falls back to its CRAN page, as `conda skeleton cran` does:
    // conda-forge's linter requires a home page.
    let homepage = info.URL.as_deref().and_then(|urls| {
        urls.split(|c: char| c == ',' || c.is_whitespace())
            .find(|url| !url.is_empty())
            .map(str::to_string)
    });
    recipe.about.homepage = homepage.or_else(|| {
        (info._user == "cran")
            .then(|| format!("https://CRAN.R-project.org/package={}", info.Package))
    });

    recipe.about.summary = Some(info.Title.clone());
    // Trailing whitespace would force the description into a quoted scalar
    // instead of a readable `|-` block.
    recipe.about.description = Some(info.Description.lines().map(str::trim_end).join("\n"));
    let (license, license_files) = map_license(&info.License);
    recipe.about.license = license;
    recipe.about.license_file = license_files;
    // `_devurl` is the development repository R-universe detected, if any;
    // `_upstream` is the CRAN mirror on GitHub and is always usable.
    recipe.about.repository = Some(
        info._devurl
            .as_deref()
            .filter(|url| Url::parse(url).is_ok())
            .unwrap_or(&info._upstream)
            .to_string(),
    );
    if let Some(docs) = info._pkgdown.as_ref().or(info._pkgdocs.as_ref())
        && Url::parse(docs).is_ok()
    {
        recipe.about.documentation = Some(docs.clone());
    }

    recipe.tests.push(Test::R(RTest {
        r: RTestInner {
            libraries: vec![info.Package.clone()],
        },
    }));
    // Run the package's own test suite when it ships the testthat runner
    // (suggesting testthat alone does not guarantee `tests/testthat.R` exists).
    if tarball.is_some_and(|tarball| tarball.has_testthat_runner) {
        recipe.tests.push(Test::Script(ScriptTest {
            files: ScriptTestFiles {
                source: vec!["tests/".to_string()],
            },
            requirements: ScriptTestRequirements {
                run: vec![testthat_requirement],
            },
            script: vec![
                r#"Rscript -e "testthat::test_file('tests/testthat.R', stop_on_failure=TRUE)""#
                    .to_string(),
            ],
        }));
    }

    recipe.extra.recipe_maintainers = options
        .staged_recipes
        .then(|| CONDA_FORGE_R_TEAM.to_string())
        .into_iter()
        .chain(options.maintainers.iter().cloned())
        .unique()
        .collect();

    Ok((recipe, remaining_deps))
}

/// A rendered recipe plus what the recursive `--tree` mode and the command
/// line need alongside it.
struct GeneratedRecipe {
    /// Only `yaml` is read on wasm32, where the command-line front end that
    /// consumes the other fields is not built.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    package_name: String,
    yaml: String,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    remaining_deps: HashSet<String>,
}

/// Fetch `package` from `universe` (CRAN when `None`) and render its recipe.
async fn fetch_and_render(
    client: &reqwest::Client,
    package: &str,
    universe: Option<&str>,
    options: &RecipeOptions,
) -> miette::Result<GeneratedRecipe> {
    let (info, tarball) = fetch_package(client, package, universe.unwrap_or("cran")).await?;
    let (recipe, remaining_deps) = package_info_to_recipe(&info, tarball.as_ref(), options)?;
    let mut yaml = recipe.to_string();
    if options.staged_recipes {
        match tarball.and_then(|tarball| tarball.description) {
            Some(description) => yaml = append_description_comment(&yaml, &description),
            None => tracing::warn!("No DESCRIPTION file available to append to the recipe"),
        }
    }
    Ok(GeneratedRecipe {
        package_name: recipe.package.name,
        yaml,
        remaining_deps,
    })
}

/// Generate a CRAN recipe for `package` and return the YAML as a string.
pub async fn generate_r_recipe_string(
    package: &str,
    universe: Option<&str>,
) -> miette::Result<String> {
    let client = reqwest::Client::new();
    Ok(
        fetch_and_render(&client, package, universe, &RecipeOptions::default())
            .await?
            .yaml,
    )
}

/// Generate a CRAN recipe using `CranOpts` and either print it or write it to disk.
///
/// If `opts.write` is true, the recipe is written to a folder named after the
/// package. Otherwise, the YAML is printed to stdout. When `tree` is enabled,
/// dependencies that don't already exist locally are generated recursively:
/// those missing from the `check_available` channels (conda-forge if none are
/// given), or every dependency with `all`.
#[cfg(not(target_arch = "wasm32"))]
pub async fn generate_r_recipe(opts: &CranOpts) -> miette::Result<()> {
    let channels = if opts.check_available.is_empty() && opts.tree && !opts.all {
        vec![NamedChannelOrUrl::Name("conda-forge".to_string())]
    } else {
        opts.check_available.clone()
    };
    let available = AvailableChannels::new(&channels)?;
    // One client for the whole (possibly recursive) run, so that `--tree`
    // reuses its connections.
    let client = reqwest::Client::new();
    generate_r_recipe_recursive(&client, opts, available.as_ref()).await
}

#[cfg(not(target_arch = "wasm32"))]
#[async_recursion::async_recursion]
async fn generate_r_recipe_recursive(
    client: &reqwest::Client,
    opts: &CranOpts,
    available: Option<&AvailableChannels>,
) -> miette::Result<()> {
    let generated = fetch_and_render(
        client,
        &opts.package,
        opts.universe.as_deref(),
        &RecipeOptions {
            maintainers: cli_maintainers(&opts.maintainers),
            staged_recipes: opts.staged_recipes,
        },
    )
    .await?;

    if opts.write {
        write_recipe(&generated.package_name, &generated.yaml).into_diagnostic()?;
    } else {
        print!("{}", generated.yaml);
    }

    let missing = match available {
        Some(available) => {
            let missing = available.missing(&generated.remaining_deps).await?;
            for dep in &missing {
                tracing::warn!(
                    "Dependency '{}' is not available in {} (as '{}'), it needs a recipe as well",
                    dep,
                    available.display,
                    format_r_package(dep, None)
                );
            }
            Some(missing)
        }
        None => None,
    };
    let deps = match missing {
        Some(missing) if !opts.all => missing,
        _ => generated.remaining_deps.into_iter().sorted().collect(),
    };

    if opts.tree {
        for dep in deps {
            if !PathBuf::from(format_r_package(&dep, None)).exists() {
                let opts = CranOpts {
                    package: dep,
                    ..opts.clone()
                };
                generate_r_recipe_recursive(client, &opts, available).await?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verbatim responses of `https://cran.r-universe.dev/api/packages/<pkg>`.
    fn fixture(name: &str) -> PackageInfo {
        let json = match name {
            "tinkr" => include_str!("../test-data/cran/tinkr.json"),
            "gmp" => include_str!("../test-data/cran/gmp.json"),
            other => panic!("unknown fixture {other}"),
        };
        serde_json::from_str(json).expect("fixture must deserialize as PackageInfo")
    }

    /// Pure-R package: `noarch: generic`, single-line script, `r:` test plus a
    /// testthat test, dev repository and pkgdown site from R-universe.
    #[test]
    fn tinkr_noarch_with_testthat() {
        let info = fixture("tinkr");
        let tarball = CranTarball {
            sha256: Some(
                "425bc04af76483b8cf713ad141bdebb963cf54dd363fbdbee3a709820ec4d23e".to_string(),
            ),
            has_testthat_runner: true,
            ..Default::default()
        };
        let options = RecipeOptions {
            maintainers: cli_maintainers(&[]),
            ..Default::default()
        };
        let (recipe, deps) = package_info_to_recipe(&info, Some(&tarball), &options).unwrap();
        assert!(deps.contains("commonmark"));
        assert!(deps.contains("R6"));
        assert!(!deps.contains("testthat"), "Suggests are not recursed into");
        insta::assert_snapshot!(recipe.to_string());
    }

    /// Compiled package with a `-` in its version: compilers, cross-r-base,
    /// rpaths, platform-split script, no testthat test, explicit maintainers.
    #[test]
    fn gmp_compiled_with_dash_version() {
        let info = fixture("gmp");
        let options = RecipeOptions {
            maintainers: vec!["octocat".to_string(), "conda-forge/r".to_string()],
            ..Default::default()
        };
        let (recipe, deps) = package_info_to_recipe(&info, None, &options).unwrap();
        assert!(deps.is_empty(), "gmp only depends on base R packages");
        insta::assert_snapshot!(recipe.to_string());
    }

    /// A compiled package may be cross-compiled, so its script must leave the
    /// choice of R to the shell (see [`COMPILED_R_CMD_INSTALL`]). The snapshot
    /// pins the same text; this guards against accepting a changed one.
    #[test]
    fn compiled_build_scripts_do_not_render_the_path_of_r() {
        let script = serde_yaml::to_string(&compiled_build_script()).unwrap();
        assert!(script.contains("R CMD INSTALL --build ."), "{script}");
        assert!(!script.contains("${{"), "{script}");
    }

    /// rattler-build knows no `cran_mirror`, so only a staged-recipes
    /// submission — which conda-forge's pinning covers — may refer to it.
    #[test]
    fn only_staged_recipes_refer_to_the_cran_mirror_variant() {
        let info = fixture("tinkr");

        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        let yaml = recipe.to_string();
        assert!(
            yaml.contains(
                "    - https://cloud.r-project.org/src/contrib/tinkr_${{ version }}.tar.gz\n"
            ),
            "{yaml}"
        );
        assert!(!yaml.contains("cran_mirror"), "{yaml}");

        let staged = RecipeOptions {
            staged_recipes: true,
            ..Default::default()
        };
        let (recipe, _) = package_info_to_recipe(&info, None, &staged).unwrap();
        let yaml = recipe.to_string();
        assert!(
            yaml.contains("    - ${{ cran_mirror }}/src/contrib/tinkr_${{ version }}.tar.gz\n"),
            "{yaml}"
        );
        assert!(
            yaml.contains(
                "    - ${{ cran_mirror }}/src/contrib/Archive/tinkr/tinkr_${{ version }}.tar.gz\n"
            ),
            "{yaml}"
        );
        // conda-smithy drops ignored keys from `.ci_support`, which would
        // leave `cran_mirror` undefined (conda-forge/conda-smithy#2716).
        assert!(!yaml.contains("ignore_keys"), "{yaml}");
        // The mirror comes from the variant config, not from `context`.
        assert!(!yaml.contains("  cran_mirror:"), "{yaml}");
    }

    /// tinkr depends on `R (>= 4.1.0)`; conda-forge only builds for R versions
    /// that satisfy such a bound, so a staged-recipes submission has no `skip`.
    #[test]
    fn only_staged_recipes_leave_out_the_minimum_r_skip() {
        let info = fixture("tinkr");

        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        assert_eq!(
            recipe.build.skip.as_deref(),
            Some("match(r_base, \"<4.1\")")
        );

        let staged = RecipeOptions {
            staged_recipes: true,
            ..Default::default()
        };
        let (recipe, _) = package_info_to_recipe(&info, None, &staged).unwrap();
        assert_eq!(recipe.build.skip, None);
    }

    /// conda-forge's linter wants `stdlib("c")` next to a compiler; plain
    /// rattler-build cannot render it without a `c_stdlib` variant, so only a
    /// staged-recipes submission lists it, and only for a compiled package.
    #[test]
    fn only_staged_recipes_of_compiled_packages_require_the_c_stdlib() {
        let build_of = |name: &str, staged_recipes: bool| {
            let options = RecipeOptions {
                staged_recipes,
                ..Default::default()
            };
            package_info_to_recipe(&fixture(name), None, &options)
                .unwrap()
                .0
                .requirements
                .build
        };
        let plain = build_of("gmp", false);
        assert!(!format!("{plain:?}").contains("stdlib"), "{plain:?}");

        let staged = build_of("gmp", true);
        let (unix, windows) = toolchains(&staged);
        assert_eq!(
            unix,
            [
                "${{ compiler(\"c\") }}",
                "${{ compiler(\"cxx\") }}",
                "${{ stdlib(\"c\") }}",
                "make",
            ]
        );
        assert_eq!(
            windows[..3],
            [
                "${{ compiler(\"m2w64_c\") }}",
                "${{ compiler(\"m2w64_cxx\") }}",
                "${{ stdlib(\"m2w64_c\") }}",
            ]
        );
        // Pure-R packages have no compiler, so nothing to pair it with.
        assert!(build_of("tinkr", true).is_empty());
    }

    /// Fortran sources, which only the tarball reveals, add the Fortran
    /// compiler after the C and C++ ones.
    #[test]
    fn fortran_sources_require_the_fortran_compiler() {
        let tarball = CranTarball {
            has_fortran_sources: true,
            has_cxx_sources: true,
            ..Default::default()
        };
        let options = RecipeOptions {
            staged_recipes: true,
            ..Default::default()
        };
        let (recipe, _) =
            package_info_to_recipe(&fixture("gmp"), Some(&tarball), &options).unwrap();
        assert_eq!(
            toolchains(&recipe.requirements.build).0,
            [
                "${{ compiler(\"c\") }}",
                "${{ compiler(\"cxx\") }}",
                "${{ compiler(\"fortran\") }}",
                "${{ stdlib(\"c\") }}",
                "make",
            ]
        );
    }

    /// The build requirements of a compiled package outside and on Windows,
    /// checking the shape around them.
    fn toolchains(build: &[Requirement]) -> (&[String], &[String]) {
        match build {
            [
                cross_r_base,
                Requirement::Conditional {
                    condition: not_win,
                    then: unix,
                },
                Requirement::Conditional {
                    condition: win,
                    then: windows,
                },
            ] if *cross_r_base == cross_r_base_requirement()
                && not_win == "not win"
                && win == "win" =>
            {
                (unix, windows)
            }
            other => panic!("unexpected build requirements: {other:?}"),
        }
    }

    /// `$(BLAS_LIBS)` or `$(LAPACK_LIBS)` in any of the Makevars files R
    /// reads requires conda-forge's BLAS and LAPACK interfaces.
    #[test]
    fn makevars_linking_blas_or_lapack_require_both() {
        let parse = |files: &[(&str, &[u8])]| {
            CranTarball::parse(&crate::tarball::tarball_with(files)).unwrap()
        };
        for (makevars, contents) in [
            (
                "pkg/src/Makevars",
                &b"PKG_LIBS = $(LAPACK_LIBS) $(BLAS_LIBS) $(FLIBS)\n"[..],
            ),
            ("pkg/src/Makevars.in", b"PKG_LIBS = @LIBS@ ${BLAS_LIBS}\n"),
            ("pkg/src/Makevars.win", b"PKG_LIBS = $(LAPACK_LIBS)\n"),
        ] {
            assert!(
                parse(&[(makevars, contents)]).links_blas_lapack,
                "{makevars}"
            );
        }
        // Not R's variable, and not a Makevars file R reads.
        assert!(!parse(&[("pkg/src/Makevars", b"PKG_LIBS = -lMYBLAS_LIBS\n")]).links_blas_lapack);
        assert!(!parse(&[("pkg/src/lib/Makevars", b"LIBS = $(BLAS_LIBS)\n")]).links_blas_lapack);

        let tarball = CranTarball {
            links_blas_lapack: true,
            ..Default::default()
        };
        let (recipe, _) =
            package_info_to_recipe(&fixture("gmp"), Some(&tarball), &RecipeOptions::default())
                .unwrap();
        assert_eq!(
            recipe.requirements.host,
            vec!["r-base".into(), "libblas".into(), "liblapack".into()]
        );
    }

    /// The C++ compiler is only required for C++ sources, or when the
    /// tarball, and with it the sources, is unknown.
    #[test]
    fn only_cxx_sources_require_the_cxx_compiler() {
        let build_of = |tarball: Option<&CranTarball>| {
            package_info_to_recipe(&fixture("gmp"), tarball, &RecipeOptions::default())
                .unwrap()
                .0
                .requirements
                .build
        };
        // Both platforms share one list of languages, so one suffices.
        let has_cxx = |build: &[Requirement]| {
            toolchains(build)
                .0
                .iter()
                .any(|spec| spec == "${{ compiler(\"cxx\") }}")
        };

        let c_only = build_of(Some(&CranTarball::default()));
        assert_eq!(toolchains(&c_only).0, ["${{ compiler(\"c\") }}", "make"]);
        assert!(!has_cxx(&c_only));
        let with_cxx = CranTarball {
            has_cxx_sources: true,
            ..Default::default()
        };
        assert!(has_cxx(&build_of(Some(&with_cxx))));
        assert!(has_cxx(&build_of(None)));
    }

    /// Any of R's OpenMP flags in a Makevars file requires the OpenMP runtime
    /// that matches the platform's compilers.
    #[test]
    fn makevars_using_openmp_require_the_openmp_runtime() {
        let parse = |contents: &[u8]| {
            CranTarball::parse(&crate::tarball::tarball_with(&[(
                "pkg/src/Makevars",
                contents,
            )]))
            .unwrap()
        };
        for contents in [
            &b"PKG_CFLAGS = $(SHLIB_OPENMP_CFLAGS)\n"[..],
            b"PKG_CXXFLAGS = ${SHLIB_OPENMP_CXXFLAGS}\n",
            b"PKG_FFLAGS = $(SHLIB_OPENMP_FFLAGS)\n",
            b"PKG_FCFLAGS = $(SHLIB_OPENMP_FCFLAGS)\n",
        ] {
            assert!(
                parse(contents).uses_openmp,
                "{}",
                String::from_utf8_lossy(contents)
            );
        }
        assert!(!parse(b"PKG_CFLAGS = -O2\n").uses_openmp);

        let tarball = CranTarball {
            uses_openmp: true,
            ..Default::default()
        };
        let (recipe, _) =
            package_info_to_recipe(&fixture("gmp"), Some(&tarball), &RecipeOptions::default())
                .unwrap();
        assert_eq!(
            recipe.requirements.host,
            vec![
                "r-base".into(),
                Requirement::Conditional {
                    condition: "osx".to_string(),
                    then: vec!["llvm-openmp".to_string()],
                },
                Requirement::Conditional {
                    condition: "not osx".to_string(),
                    then: vec!["libgomp".to_string()],
                },
            ]
        );
    }

    #[test]
    fn source_extensions() {
        let cases: [(&[&str], &[&str], &[&str]); 2] = [
            (
                FORTRAN_EXTENSIONS,
                &["dgesv.f", "mod.f90", "old.f95", "new.F90", "lapack/zlarf.F"],
                &["init.c", "rcpp.cpp", "Makevars", "shim.for.c", "f90"],
            ),
            (
                CXX_EXTENSIONS,
                &[
                    "rcpp.cpp",
                    "init.cc",
                    "vendor/lib.cxx",
                    "old.c++",
                    "Win.CPP",
                ],
                &["init.c", "header.hpp", "dgesv.f", "cpp"],
            ),
        ];
        for (extensions, sources, others) in cases {
            for source in sources {
                assert!(has_extension(Path::new(source), extensions), "{source}");
            }
            for other in others {
                assert!(!has_extension(Path::new(other), extensions), "{other}");
            }
        }
    }

    /// A package may bound R more than once (`ppgm` does); the skip follows
    /// the strictest lower bound in whatever order they come, and ignores what
    /// is not a lower bound.
    #[test]
    fn the_strictest_minimum_r_decides_the_skip() {
        let skip_for = |constraints: &[&str]| {
            let mut info = fixture("tinkr");
            info._dependencies.retain(|dep| dep.package != "R");
            info._dependencies
                .extend(constraints.iter().map(|constraint| Dependency {
                    package: "R".to_string(),
                    version: Some(constraint.to_string()),
                    role: "Depends".to_string(),
                }));
            package_info_to_recipe(&info, None, &RecipeOptions::default())
                .unwrap()
                .0
                .build
                .skip
        };
        let skip = |version: &str| Some(format!("match(r_base, \"<{version}\")"));

        assert_eq!(skip_for(&[">= 4.4.0", ">= 2.10"]), skip("4.4"));
        assert_eq!(skip_for(&[">= 2.10", ">= 4.4.0"]), skip("4.4"));
        // Compared as numbers: 2.10 is newer than 2.9.
        assert_eq!(skip_for(&[">= 2.9", ">= 2.10"]), skip("2.10"));
        assert_eq!(skip_for(&["<= 4.5", ">= 4.1.0"]), skip("4.1"));
        assert_eq!(skip_for(&["> 4"]), skip("4"));
        assert_eq!(skip_for(&["< 5"]), None);
        assert_eq!(skip_for(&[]), None);
    }

    /// The gmp fixture with its dependencies replaced by `(role, package,
    /// version)` entries.
    fn gmp_with_dependencies(dependencies: &[(&str, &str, Option<&str>)]) -> PackageInfo {
        let mut info = fixture("gmp");
        info._dependencies = dependencies
            .iter()
            .map(|(role, package, version)| Dependency {
                package: package.to_string(),
                version: version.map(str::to_string),
                role: role.to_string(),
            })
            .collect();
        info
    }

    /// A package named by several of `Depends`, `Imports` and `LinkingTo` is
    /// required once, in the place of its first entry, with the strictest of its
    /// constraints. Reported for anMC in Issue 2891 of rattler-build, whose
    /// `LinkingTo: Rcpp` and `Imports: Rcpp (>= 0.11.1)` gave both `r-rcpp`
    /// and `r-rcpp >=0.11.1` in `host`.
    #[test]
    fn a_package_named_by_several_fields_is_required_once() {
        let requirements_of = |dependencies: &[(&str, &str, Option<&str>)]| {
            let info = gmp_with_dependencies(dependencies);
            let requirements = package_info_to_recipe(&info, None, &RecipeOptions::default())
                .unwrap()
                .0
                .requirements;
            (requirements.host, requirements.run)
        };
        let specs = |specs: &[&str]| -> Vec<Requirement> {
            std::iter::once("r-base")
                .chain(specs.iter().copied())
                .map(Requirement::from)
                .collect()
        };

        // anMC, in R-universe's order.
        let (host, run) = requirements_of(&[
            ("Depends", "mvtnorm", None),
            ("LinkingTo", "Rcpp", None),
            ("LinkingTo", "RcppArmadillo", None),
            ("Imports", "Rcpp", Some(">= 0.11.1")),
        ]);
        assert_eq!(
            host,
            specs(&["r-mvtnorm", "r-rcpp >=0.11.1", "r-rcpparmadillo"])
        );
        assert_eq!(run, specs(&["r-mvtnorm", "r-rcpp >=0.11.1"]));

        // prophet: the versioned entry comes first.
        let (host, run) = requirements_of(&[
            ("LinkingTo", "StanHeaders", Some(">= 2.18.0")),
            ("Imports", "StanHeaders", None),
        ]);
        assert_eq!(host, specs(&["r-stanheaders >=2.18.0"]));
        assert_eq!(run, specs(&["r-stanheaders"]));

        // lme4: a `LinkingTo` constraint stays out of `run`.
        let (host, run) = requirements_of(&[
            ("Depends", "Matrix", None),
            ("LinkingTo", "Matrix", Some(">= 1.5-0")),
        ]);
        assert_eq!(host, specs(&["r-matrix >=1.5-0"]));
        assert_eq!(run, specs(&["r-matrix"]));

        // Seurat: of two lower bounds the higher one decides.
        let (host, run) = requirements_of(&[
            ("LinkingTo", "Rcpp", Some(">= 0.11.0")),
            ("Imports", "Rcpp", Some(">= 1.0.7")),
        ]);
        assert_eq!(host, specs(&["r-rcpp >=1.0.7"]));
        assert_eq!(run, specs(&["r-rcpp >=1.0.7"]));

        // MatrixModels: a lower and an upper bound are both kept.
        let (host, run) = requirements_of(&[
            ("Imports", "Matrix", Some(">= 1.6-0")),
            ("Imports", "Matrix", Some("< 1.8-0")),
        ]);
        assert_eq!(host, specs(&["r-matrix >=1.6-0,<1.8-0"]));
        assert_eq!(run, specs(&["r-matrix >=1.6-0,<1.8-0"]));

        // rstan: identical constraints, compared without whitespace.
        let (host, run) = requirements_of(&[
            ("LinkingTo", "StanHeaders", Some(">= 2.32.0")),
            ("Imports", "StanHeaders", Some(">=2.32.0")),
        ]);
        assert_eq!(host, specs(&["r-stanheaders >=2.32.0"]));
        assert_eq!(run, specs(&["r-stanheaders >=2.32.0"]));
    }

    /// Several constraints on one package give the strictest of them: the
    /// highest lower bound and the lowest upper bound. Requested in the review
    /// of Issue 2891 of rattler-build.
    #[test]
    fn the_strictest_constraints_of_a_package_are_kept() {
        let strictest = |constraints: &[&str]| {
            strictest_constraint(
                &constraints
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>(),
            )
        };
        let kept = |constraints: &[&str]| strictest(constraints).unwrap();

        // Versions are compared by component, not as text (tibbletime).
        assert_eq!(kept(&[">=1.0.9", ">=1.0.10"]), ">=1.0.10");
        assert_eq!(kept(&[">=5.1.11.2", ">=5.1.11"]), ">=5.1.11.2");
        // R separates components with `-` as well as `.` (stan4bart, lme4).
        assert_eq!(kept(&[">=0.9-34", ">=0.9-20"]), ">=0.9-34");
        assert_eq!(kept(&[">=1.5-0", ">=1.4.2"]), ">=1.5-0");
        // `>` is stricter than `>=` of the same version, in either order.
        assert_eq!(kept(&[">=1.2", ">1.2"]), ">1.2");
        assert_eq!(kept(&[">1.2", ">=1.2"]), ">1.2");
        assert_eq!(kept(&[">1.2", ">=1.3"]), ">=1.3");
        // conda reads `2.26` and `2.26.0` as one version; the first is kept
        // (ctsem).
        assert_eq!(kept(&[">=2.26", ">=2.26.0"]), ">=2.26");
        // A bound is kept as written: conda would print `1.01` as `1.1`.
        assert_eq!(kept(&["<=1.01", "<=1.2"]), "<=1.01");
        // An upper bound stays next to the lower bound (MatrixModels), and
        // the lowest upper bound decides.
        assert_eq!(kept(&[">=1.6-0", "<1.8-0"]), ">=1.6-0,<1.8-0");
        assert_eq!(kept(&["<=2.0", "<2.0", "<3"]), "<2.0");
        // A pin that the bounds allow replaces them.
        assert_eq!(kept(&[">=1.0", "==1.2", "<2"]), "==1.2");
        // Bounds that meet in one version allow that version.
        assert_eq!(kept(&[">=1.2", "<=1.2"]), ">=1.2,<=1.2");
        // An exclusion is kept as written.
        assert_eq!(kept(&[">=1.0", "!=1.3", ">=1.2"]), ">=1.2,!=1.3");

        // No version meets these.
        for conflict in [
            &[">=2.0", "<1.0"][..],
            &[">=1.0", "<1.0"],
            &[">1.0", "<=1.0"],
            &["==1.0", "==1.1"],
            &["==1.0", ">=1.1"],
        ] {
            assert!(strictest(conflict).is_err(), "{conflict:?}");
        }
        // Not one of R's comparisons with a version.
        for unreadable in ["=>1.2", "1.2.*", ">=1.0,<2", ""] {
            assert!(strictest(&[">=1.0", unreadable]).is_err(), "{unreadable}");
        }
    }

    /// Constraints that no version can meet fail the generation, and the error
    /// names both packages and the constraints.
    #[test]
    fn conflicting_constraints_of_a_package_are_an_error() {
        let info = gmp_with_dependencies(&[
            ("LinkingTo", "Rcpp", Some(">= 2.0")),
            ("Imports", "Rcpp", Some("< 1.0")),
        ]);
        let error = package_info_to_recipe(&info, None, &RecipeOptions::default())
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "gmp requires Rcpp with constraints that cannot be combined (>=2.0, <1.0): no version is within `>=2.0` and `<1.0`"
        );
    }

    /// R-universe reports an unusable `_devurl` for some packages; the CRAN
    /// mirror in `_upstream` is always there to fall back on.
    #[test]
    fn repository_falls_back_to_upstream_for_an_unusable_devurl() {
        let mut info = fixture("tinkr");
        for devurl in [None, Some(String::new()), Some("not a url".to_string())] {
            info._devurl = devurl.clone();
            let (recipe, _) =
                package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
            assert_eq!(
                recipe.about.repository.as_deref(),
                Some(info._upstream.as_str()),
                "{devurl:?}"
            );
        }
        info._devurl = Some("https://github.com/ropensci/tinkr".to_string());
        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        assert_eq!(
            recipe.about.repository.as_deref(),
            Some("https://github.com/ropensci/tinkr")
        );
    }

    /// CRAN's `URL:` field may separate several URLs with commas, spaces or
    /// newlines; the first one is the home page.
    #[test]
    fn homepage_is_the_first_url_of_the_url_field() {
        let mut info = fixture("tinkr");
        for urls in [
            "https://a.example, https://b.example",
            "https://a.example https://b.example",
            "https://a.example,\r\nhttps://b.example",
            "https://a.example\r\nhttps://b.example",
            "https://a.example,\nhttps://b.example",
            "  https://a.example",
        ] {
            info.URL = Some(urls.to_string());
            let (recipe, _) =
                package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
            assert_eq!(
                recipe.about.homepage.as_deref(),
                Some("https://a.example"),
                "{urls:?}"
            );
        }
    }

    /// conda-forge's linter requires a home page, so a CRAN package without a
    /// usable `URL:` field gets its CRAN page. A package of another universe
    /// need not be on CRAN, and gets none.
    #[test]
    fn homepage_falls_back_to_the_cran_page_for_cran_packages() {
        let mut info = fixture("tinkr");
        for urls in [None, Some(String::new()), Some(" ,\n".to_string())] {
            info.URL = urls.clone();
            let (recipe, _) =
                package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
            assert_eq!(
                recipe.about.homepage.as_deref(),
                Some("https://CRAN.R-project.org/package=tinkr"),
                "{urls:?}"
            );
        }
        info._user = "ropensci".to_string();
        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        assert_eq!(recipe.about.homepage, None);
    }

    /// conda-forge's R team co-maintains staged-recipes submissions, ahead of
    /// the submitter, and is listed once even when given with `-m`.
    #[test]
    fn staged_recipes_list_the_r_team_as_maintainer() {
        let info = fixture("tinkr");
        let staged_recipe = |given: &[&str]| {
            let given: Vec<String> = given.iter().map(|handle| handle.to_string()).collect();
            let options = RecipeOptions {
                maintainers: cli_maintainers(&given),
                staged_recipes: true,
            };
            package_info_to_recipe(&info, None, &options).unwrap().0
        };

        let yaml = staged_recipe(&[]).to_string();
        assert!(
            yaml.contains(
                "extra:\n  recipe-maintainers:\n    - conda-forge/r\n    - AddYourGitHubIdHere\n"
            ),
            "{yaml}"
        );
        assert_eq!(
            staged_recipe(&["octocat", CONDA_FORGE_R_TEAM])
                .extra
                .recipe_maintainers,
            [CONDA_FORGE_R_TEAM, "octocat"]
        );
    }

    /// Library callers (py-rattler-build, the playground) get no `extra:`
    /// block; the placeholder is a CLI convenience.
    #[test]
    fn maintainers_are_only_defaulted_on_the_command_line() {
        let info = fixture("tinkr");
        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        assert!(recipe.extra.recipe_maintainers.is_empty());
        assert!(!recipe.to_string().contains("extra:"));

        assert_eq!(cli_maintainers(&[]), vec![DEFAULT_MAINTAINER.to_string()]);
        assert_eq!(
            cli_maintainers(&["octocat".to_string()]),
            vec!["octocat".to_string()]
        );
    }

    /// A package may suggest testthat without shipping `tests/testthat.R`
    /// (or the tarball may not have been downloaded at all).
    #[test]
    fn no_testthat_test_without_the_runner() {
        let info = fixture("tinkr");
        let without_runner = CranTarball::default();
        for tarball in [None, Some(&without_runner)] {
            let (recipe, _) =
                package_info_to_recipe(&info, tarball, &RecipeOptions::default()).unwrap();
            assert_eq!(recipe.tests.len(), 1, "only the `r:` test is expected");
            assert!(matches!(recipe.tests[0], Test::R(_)));
        }
    }

    /// Regression test for the former text-based SUGGEST marker: free text
    /// such as the description stays untouched, even when a line has the
    /// exact shape of a suggested-dependency entry.
    #[test]
    fn only_suggested_dependency_lines_are_commented_out() {
        let mut info = fixture("tinkr");
        info.Description =
            "Does things as SUGGESTED by:\n- SUGGEST mode for reviewers\n- other modes".to_string();
        let (recipe, _) = package_info_to_recipe(&info, None, &RecipeOptions::default()).unwrap();
        let yaml = recipe.to_string();
        assert!(
            yaml.contains("    - SUGGEST mode for reviewers\n"),
            "description bullet must stay untouched: {yaml}"
        );
        assert!(yaml.contains("    # - r-knitr  # suggested\n"), "{yaml}");
    }

    #[test]
    fn description_is_appended_as_a_comment_block() {
        let recipe = "package:\n  name: r-tinkr\n";
        let description =
            "Package: tinkr\nTitle: Cast '(R)Markdown' Files\n    to 'XML'  \n\nLicense: GPL-3\n";
        insta::assert_snapshot!(append_description_comment(recipe, description));
    }

    /// DESCRIPTION is free text; nothing in it may end its comment line and
    /// become part of the recipe.
    #[test]
    fn the_description_comment_adds_nothing_to_the_recipe() {
        let recipe = "package:\n  name: r-tinkr\n";
        let description = "\u{feff}Package: tinkr\nAuthor: A\u{2028}injected: 1\rother: 2\n";
        let commented = append_description_comment(recipe, description);
        assert_eq!(
            serde_yaml::from_str::<serde_yaml::Value>(&commented).unwrap(),
            serde_yaml::from_str::<serde_yaml::Value>(recipe).unwrap(),
            "{commented}"
        );
    }

    #[test]
    fn tarballs_come_from_the_requested_universe() {
        assert_eq!(
            tarball_urls("cran", "tinkr", "tinkr_0.3.1.tar.gz"),
            [
                "https://cloud.r-project.org/src/contrib/tinkr_0.3.1.tar.gz",
                "https://cloud.r-project.org/src/contrib/Archive/tinkr/tinkr_0.3.1.tar.gz",
            ]
        );
        assert_eq!(
            tarball_urls("bioconductor", "Biobase", "Biobase_2.62.0.tar.gz"),
            ["https://bioconductor.r-universe.dev/src/contrib/Biobase_2.62.0.tar.gz"]
        );
    }

    #[test]
    fn only_lower_bounds_give_a_minimum_r_version() {
        assert_eq!(r_minimum_version(">= 4.1.0"), Some((4, Some(1))));
        assert_eq!(r_minimum_version(">=3.5"), Some((3, Some(5))));
        assert_eq!(r_minimum_version("> 4"), Some((4, None)));
        assert_eq!(r_minimum_version(">= 3.1-0"), Some((3, Some(1))));
        for constraint in [
            "", "4.1", "<= 4.5", "< 5", "< 4.5.0", "== 4.1", "!= 4.2", ">= x.y", ">= 4.x",
        ] {
            assert_eq!(r_minimum_version(constraint), None, "{constraint:?}");
        }
    }

    #[test]
    fn test_license_mapping() {
        // Helper to build the expected `${{ PREFIX }}`-relative path to a
        // license shipped by `r-base`.
        let bundled = |name: &str| format!("{R_LICENSE_DIR}{name}");

        let test_cases = vec![
            // Simple cases: standard licenses gain a reference to the copy that
            // `r-base` ships.
            ("GPL-3", "GPL-3.0-only", vec![bundled("GPL-3")]),
            ("MIT", "MIT", vec![bundled("MIT")]),
            (
                "Apache License 2.0",
                "Apache-2.0",
                vec![bundled("Apache-2.0")],
            ),
            // Cases with `file LICENSE`: the bundled license comes first,
            // followed by the package-local file.
            (
                "GPL-3 + file LICENSE",
                "GPL-3.0-only",
                vec![bundled("GPL-3"), "LICENSE".to_string()],
            ),
            (
                "MIT + file LICENCE",
                "MIT",
                vec![bundled("MIT"), "LICENCE".to_string()],
            ),
            (
                "MIT + file LICENSE",
                "MIT",
                vec![bundled("MIT"), "LICENSE".to_string()],
            ),
            // Compound licenses
            (
                "GPL-2 | MIT",
                "GPL-2.0-only OR MIT",
                vec![bundled("GPL-2"), bundled("MIT")],
            ),
            (
                "Apache License 2.0 | file LICENSE",
                "Apache-2.0",
                vec![bundled("Apache-2.0"), "LICENSE".to_string()],
            ),
            // Version ranges (`*-or-later` maps to the base version file)
            ("GPL (>= 2)", "GPL-2.0-or-later", vec![bundled("GPL-2")]),
            ("LGPL (>= 3)", "LGPL-3.0-or-later", vec![bundled("LGPL-3")]),
            // More complex cases
            (
                "GPL (>= 2) | BSD_3_clause + file LICENSE",
                "GPL-2.0-or-later OR BSD-3-Clause",
                vec![
                    bundled("GPL-2"),
                    bundled("BSD_3_clause"),
                    "LICENSE".to_string(),
                ],
            ),
            (
                "LGPL-2.1 | file LICENSE",
                "LGPL-2.1-only",
                vec![bundled("LGPL-2.1"), "LICENSE".to_string()],
            ),
            (
                "GPL (>= 2.0) | file LICENCE",
                "GPL-2.0-or-later",
                vec![bundled("GPL-2"), "LICENCE".to_string()],
            ),
            // Cases without a bundled license file
            ("Unlimited", "Unlimited", vec![]),
            ("GPL (>= 2.15.1)", "GPL (>= 2.15.1)", vec![]),
            // Creative Commons licenses
            ("CC BY-SA 4.0", "CC-BY-SA-4.0", vec![]),
            ("CC BY-NC-ND 3.0 US", "CC BY-NC-ND 3.0 US", vec![]), // This one doesn't have a direct SPDX mapping
            // Multiple licenses with file
            (
                "GPL-2 | GPL-3 | MIT + file LICENSE",
                "GPL-2.0-only OR GPL-3.0-only OR MIT",
                vec![
                    bundled("GPL-2"),
                    bundled("GPL-3"),
                    bundled("MIT"),
                    "LICENSE".to_string(),
                ],
            ),
        ];

        for (input, expected_license, expected_files) in test_cases {
            let (mapped_license, license_files) = map_license(input);
            assert_eq!(
                mapped_license.as_deref(),
                Some(expected_license),
                "Failed for input: {}",
                input
            );
            assert_eq!(license_files, expected_files, "Failed for input: {}", input);
        }
    }

    /// A local channel with `r-jsonlite` in `noarch`.
    fn local_channel() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (subdir, packages) in [
            (
                Subdir::NoArch,
                r#"{"r-jsonlite-1.8.8-r44_0.conda": {"name": "r-jsonlite", "version": "1.8.8", "build": "r44_0", "build_number": 0, "depends": [], "subdir": "noarch"}}"#,
            ),
            (Subdir::current().unwrap(), "{}"),
        ] {
            let subdir = subdir.as_str();
            let path = dir.path().join(subdir);
            fs_err::create_dir_all(&path).unwrap();
            fs_err::write(
                path.join("repodata.json"),
                format!(
                    r#"{{"info": {{"subdir": "{subdir}"}}, "packages": {{}}, "packages.conda": {packages}}}"#
                ),
            )
            .unwrap();
        }
        dir
    }

    #[test]
    fn test_no_channels_means_no_check() {
        assert!(AvailableChannels::new(&[]).unwrap().is_none());
    }

    #[tokio::test]
    async fn test_missing_deps_in_local_channel() {
        let channel = local_channel();
        let available =
            AvailableChannels::new(&[channel.path().display().to_string().parse().unwrap()])
                .unwrap()
                .unwrap();
        let deps = HashSet::from(["jsonlite".to_string(), "not_packaged".to_string()]);

        let missing = available.missing(&deps).await.unwrap();

        assert_eq!(missing, vec!["not_packaged".to_string()]);
    }
}
