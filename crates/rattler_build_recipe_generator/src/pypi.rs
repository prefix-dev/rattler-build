#[cfg(feature = "cli")]
use clap::Parser;
use miette::{IntoDiagnostic, WrapErr};
use serde::Deserialize;
use std::collections::HashMap;
use std::io::{Cursor, Read as _};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use zip::ZipArchive;

#[cfg(not(target_arch = "wasm32"))]
use super::write_recipe;
use crate::serialize::{self, PythonTest, PythonTestInner, Test, UrlSourceElement};

/// The parselmouth PyPI to conda-forge name mapping, one JSON file per
/// normalized PyPI name.
const PYPI_TO_CONDA_URL: &str = "https://conda-mapping.prefix.dev/pypi-to-conda-v1/conda-forge";

/// A parselmouth mapping file: the conda package name for each PyPI version.
#[derive(Deserialize)]
struct PyPiToConda {
    conda_versions: indexmap::IndexMap<String, String>,
}

/// Options for generating a Python (PyPI) recipe.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "cli", derive(Parser))]
pub struct PyPIOpts {
    /// Name of the package to generate
    pub package: String,

    /// Select a version of the package to generate (defaults to latest)
    #[cfg_attr(feature = "cli", arg(long))]
    pub version: Option<String>,

    /// Whether to write the recipe to a folder
    #[cfg_attr(feature = "cli", arg(short, long))]
    pub write: bool,

    /// Whether to use the conda-forge PyPI name mapping
    #[cfg_attr(feature = "cli", arg(short, long, default_value = "true"))]
    pub use_mapping: bool,

    /// Whether to generate recipes for all dependencies
    #[cfg_attr(feature = "cli", arg(short, long))]
    pub tree: bool,

    /// Specify the PyPI index URL(s) to use for recipe generation
    #[cfg_attr(
        feature = "cli",
        arg(
            long = "pypi-index-url",
            env = "RATTLER_BUILD_PYPI_INDEX_URL",
            default_value = "https://pypi.org/pypi",
            value_delimiter = ',',
            help = "Specify the PyPI index URL(s) to use for recipe generation"
        )
    )]
    pub pypi_index_urls: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
struct PyPiRelease {
    filename: String,
    url: String,
    digests: HashMap<String, String>,
}

#[derive(Deserialize, Debug, Clone, Default)]
struct PyPiInfo {
    name: String,
    version: String,
    summary: Option<String>,
    description: Option<String>,
    home_page: Option<String>,
    license: Option<String>,
    license_expression: Option<String>,
    classifiers: Option<Vec<String>>,
    requires_dist: Option<Vec<String>>,
    project_urls: Option<HashMap<String, String>>,
    requires_python: Option<String>,
}

/// Information extracted from a wheel archive.
#[derive(Default, Debug)]
struct WheelInfo {
    /// Console script entry points (e.g. `"cmd = package.module:func"`).
    entry_points: Vec<String>,
    /// License file paths from `License-File` METADATA headers.
    license_files: Vec<String>,
}

async fn extract_wheel_info(url: &str, client: &reqwest::Client) -> miette::Result<WheelInfo> {
    // Download the wheel
    let wheel_data = client
        .get(url)
        .send()
        .await
        .into_diagnostic()?
        .bytes()
        .await
        .into_diagnostic()?;

    read_wheel_info(&wheel_data)
}

fn read_wheel_info(wheel_data: &[u8]) -> miette::Result<WheelInfo> {
    let mut archive = ZipArchive::new(Cursor::new(wheel_data)).into_diagnostic()?;

    let mut info = WheelInfo::default();

    // Extract License-File entries from METADATA
    let metadata_file = (0..archive.len()).find(|&i| {
        archive
            .by_index(i)
            .map(|file| {
                file.name()
                    .is_ok_and(|name| name.ends_with(".dist-info/METADATA"))
            })
            .unwrap_or(false)
    });

    if let Some(index) = metadata_file {
        let mut file = archive.by_index(index).into_diagnostic()?;
        let mut contents = String::new();
        file.read_to_string(&mut contents).into_diagnostic()?;

        info.license_files = contents
            .lines()
            .filter_map(|l| l.strip_prefix("License-File: "))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }

    // Extract entry_points.txt
    let entry_points_file = (0..archive.len()).find(|&i| {
        archive
            .by_index(i)
            .map(|file| {
                file.name()
                    .is_ok_and(|name| name.ends_with(".dist-info/entry_points.txt"))
            })
            .unwrap_or(false)
    });

    if let Some(index) = entry_points_file {
        let mut file = archive.by_index(index).into_diagnostic()?;
        let mut contents = String::new();
        file.read_to_string(&mut contents).into_diagnostic()?;

        // Parse console_scripts section
        info.entry_points = contents
            .lines()
            .skip_while(|l| !l.contains("[console_scripts]"))
            .skip(1) // Skip the [console_scripts] line
            .take_while(|l| !l.starts_with('['))
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .map(|s| {
                // make sure that there is a space around the `=` sign
                let (name, script) = s.split_once('=').unwrap();
                format!("{} = {}", name.trim(), script.trim())
            })
            .collect();
    }

    Ok(info)
}

#[derive(Deserialize)]
struct PyPiResponse {
    info: PyPiInfo,
    releases: HashMap<String, Vec<PyPiRelease>>,
}

#[derive(Deserialize)]
struct PyPrReleaseResponse {
    info: PyPiInfo,
    urls: Vec<PyPiRelease>,
}

/// Metadata about a PyPI release used to construct the recipe.
#[derive(Debug, Clone)]
pub struct PyPiMetadata {
    info: PyPiInfo,
    urls: Vec<PyPiRelease>,
    release: PyPiRelease,
    wheel_url: Option<String>,
}

async fn extract_build_requirements(
    url: &str,
    client: &reqwest::Client,
) -> miette::Result<Vec<String>> {
    let tar_data = crate::tarball::download(client, url).await?;
    // Only the sdist's own pyproject.toml counts; vendored or documentation
    // copies deeper in the archive must not win.
    let Some(contents) = crate::tarball::find_archive_files(&tar_data, &["pyproject.toml"])?
        .remove("pyproject.toml")
    else {
        return Ok(Vec::new());
    };

    // Parse TOML
    let toml: toml::Table = contents.parse().into_diagnostic()?;

    // Try different build system specs
    Ok(match toml.get("build-system") {
        Some(build) => build
            .get("requires")
            .and_then(|r| r.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    })
}

fn split_requirement(req: &str) -> (&str, &str) {
    let req = req.trim();
    let end = req
        .find(|c: char| !c.is_alphanumeric() && c != '.' && c != '-' && c != '_')
        .unwrap_or(req.len());
    req.split_at(end)
}

/// Extract PEP 508 extras (`[standard]` or `[socks, security]`) from the start
/// of a requirement's version/marker suffix.
fn split_dep_extras(version: &str) -> (Vec<&str>, &str) {
    let trimmed = version.trim_start();
    if let Some((extras_str, rest)) = trimmed.strip_prefix('[').and_then(|s| s.split_once(']')) {
        let extras = extras_str
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        (extras, rest)
    } else {
        (Vec::new(), version)
    }
}

/// If `marker` is a simple `extra == "<name>"` or `extra == '<name>'`
/// expression (optionally parenthesized), return the extra name.
fn parse_extra_marker(marker: &str) -> Option<&str> {
    let marker = marker.trim();
    let marker = marker
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .map_or(marker, str::trim);
    let rest = marker.strip_prefix("extra")?.trim_start();
    let rest = rest.strip_prefix("==")?.trim_start();
    if let Some(inner) = rest.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))
        && !inner.is_empty()
        && !inner.contains('\'')
    {
        return Some(inner);
    }
    if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        && !inner.is_empty()
        && !inner.contains('"')
    {
        return Some(inner);
    }
    None
}

/// If `req` is an optional dependency gated solely by `extra == "<group>"`,
/// return `(group, match_spec)` for `requirements.extras`.
///
/// Inside `requirements.extras`, V3 MatchSpec syntax (such as `extras=[...]`)
/// is supported even without `--v3`.
fn format_extra_requirement(req: &str) -> Option<(String, String)> {
    let (name, rest) = split_requirement(req);
    let (dep_extras, rest) = split_dep_extras(rest);
    let (version, marker) = rest.split_once(';')?;
    let extra_group = parse_extra_marker(marker)?;
    let version = version.trim();
    let name = name.to_lowercase();

    let formatted = if dep_extras.is_empty() {
        if version.is_empty() {
            name
        } else {
            format!("{name} {version}")
        }
    } else {
        let extras_list = dep_extras.join(", ");
        if version.is_empty() {
            format!("{name}[extras=[{extras_list}]]")
        } else {
            format!("{name}[version=\"{version}\", extras=[{extras_list}]]")
        }
    };

    Some((extra_group.to_string(), formatted))
}

/// Old-style `Requires-Dist` metadata wraps the specifier in parentheses
/// (`pytz (>=2013.6)`); conda match specs don't accept them.
fn strip_version_parens(version: &str) -> &str {
    let version = version.trim();
    version
        .strip_prefix('(')
        .and_then(|v| v.strip_suffix(')'))
        .map_or(version, str::trim)
}

fn format_requirement(req: &str) -> String {
    let (name, version) = split_requirement(req);

    // Drop PEP 508 extras (`uvicorn[standard]`) for unconditional `run`/`host`
    // requirements; V3 `extras=[...]` MatchSpec syntax in `run` requires `--v3`.
    let (_, version) = split_dep_extras(version);

    // Handle markers separately
    if let Some((version, marker)) = version.split_once(';') {
        let version = strip_version_parens(version);
        if version.is_empty() {
            format!("{} ;MARKER; {}", name.to_lowercase(), marker.trim())
        } else {
            format!(
                "{} {} ;MARKER; {}",
                name.to_lowercase(),
                version,
                marker.trim()
            )
        }
    } else {
        let version = strip_version_parens(version);
        if version.is_empty() {
            name.to_lowercase()
        } else {
            format!("{} {}", name.to_lowercase(), version)
        }
    }
}

fn post_process_markers(recipe_yaml: String) -> String {
    let mut result = Vec::new();
    for line in recipe_yaml.lines() {
        if line.contains(";MARKER;") {
            let mut l = line.replacen("- ", "# - ", 1);
            l = l.replace(";MARKER;", "#");
            result.push(l);
        } else {
            result.push(line.to_string());
        }
    }
    result.join("\n")
}

async fn is_noarch_python(urls: &[PyPiRelease]) -> bool {
    let wheels: Vec<_> = urls
        .iter()
        .filter(|r| r.filename.ends_with(".whl"))
        .collect();

    if wheels.is_empty() {
        // Conservative: if no wheels found, assume arch-specific
        return false;
    }

    // Check if all wheels are pure Python
    wheels
        .iter()
        .all(|wheel| wheel.filename.contains("-none-any.whl"))
}

/// Some PyPI-compatible indexes (e.g. Artifactory) return file URLs relative to
/// the package directory `<index>/<package>/`, for both the `<package>/json`
/// and `<package>/<version>/json` endpoints. Resolve them against that
/// directory; absolute URLs are left untouched.
fn resolve_release_urls(package_url: &str, releases: &mut [PyPiRelease]) {
    let Ok(base) = url::Url::parse(package_url) else {
        return;
    };
    for release in releases {
        if let Ok(resolved) = base.join(&release.url) {
            release.url = resolved.to_string();
        }
    }
}

async fn fetch_pypi_metadata(
    opts: &PyPIOpts,
    client: &reqwest::Client,
) -> miette::Result<PyPiMetadata> {
    // Try each PyPI index URL in sequence until one works
    let mut errors = Vec::new();

    for base_url in &opts.pypi_index_urls {
        let base_url = if base_url.ends_with('/') {
            base_url.to_string()
        } else {
            format!("{}/", base_url)
        };

        let result: Result<(PyPiInfo, Vec<PyPiRelease>), miette::Error> = async {
            if let Some(version) = &opts.version {
                let url = format!("{}{}/{}/json", base_url, opts.package, version);
                let response = client
                    .get(&url)
                    .send()
                    .await
                    .into_diagnostic()
                    .context(format!("Failed to fetch from {}", url))?;

                if !response.status().is_success() {
                    return Err(miette::miette!(
                        "Server returned status code: {}",
                        response.status()
                    ));
                }

                let release: PyPrReleaseResponse = response.json().await.into_diagnostic()?;
                let mut urls = release.urls;
                resolve_release_urls(&format!("{}{}/", base_url, opts.package), &mut urls);
                Ok((release.info, urls))
            } else {
                let url = format!("{}{}/json", base_url, opts.package);
                let response = client
                    .get(&url)
                    .send()
                    .await
                    .into_diagnostic()
                    .context(format!("Failed to fetch from {}", url))?;

                if !response.status().is_success() {
                    return Err(miette::miette!(
                        "Server returned status code: {}",
                        response.status()
                    ));
                }

                let response: PyPiResponse = response.json().await.into_diagnostic()?;

                // Get the latest release
                let urls = response
                    .releases
                    .get(&response.info.version)
                    .ok_or_else(|| miette::miette!("No source distribution found"))?;
                let mut urls = urls.clone();
                resolve_release_urls(&format!("{}{}/", base_url, opts.package), &mut urls);
                Ok((response.info, urls))
            }
        }
        .await;

        let result = result.and_then(|(info, urls)| {
            let release = urls
                .iter()
                .find(|r| r.filename.ends_with(".tar.gz"))
                .ok_or_else(|| miette::miette!("No source distribution found"))?
                .clone();

            let wheel_url = urls
                .iter()
                .find(|r| r.filename.ends_with(".whl"))
                .map(|r| r.url.clone());

            Ok(PyPiMetadata {
                info,
                urls,
                release,
                wheel_url,
            })
        });

        match result {
            Ok(metadata) => {
                tracing::info!("Successfully fetched metadata from {}", base_url);
                return Ok(metadata);
            }
            Err(err) => {
                tracing::warn!("Failed to fetch from {}: {}", base_url, err);
                errors.push(format!("{}: {}", base_url, err));
            }
        }
    }

    // If we get here, all URLs failed
    let error_message = format!(
        "Failed to fetch metadata from all provided PyPI URLs:\n- {}",
        errors.join("\n- ")
    );
    Err(miette::miette!(error_message))
}

/// Look up the conda-forge name of a PyPI package in the parselmouth mapping
/// at `mapping_url`. Returns `None` when the package is not mapped or the
/// lookup fails.
async fn conda_name(
    client: &reqwest::Client,
    mapping_url: &str,
    pypi_name: &str,
) -> Option<String> {
    // Normalize the name as in PEP 503, which the mapping files are named by.
    let normalized = pypi_name
        .to_lowercase()
        .split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let url = format!("{mapping_url}/{normalized}.json");
    let response = client
        .get(&url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mapping: PyPiToConda = response
        .json()
        .await
        .inspect_err(|e| tracing::warn!("failed to parse conda name mapping {url}: {e}"))
        .ok()?;
    // The latest PyPI version comes last.
    mapping.conda_versions.into_values().next_back()
}

/// Replace the PyPI name in `req` with its conda-forge name, keeping the
/// version constraint and markers. `mapping_url` is `None` when mapping is
/// disabled.
async fn map_requirement(req: &str, client: &reqwest::Client, mapping_url: Option<&str>) -> String {
    let (name, suffix) = split_requirement(req);
    if let Some(mapping_url) = mapping_url
        && !name.is_empty()
        && let Some(conda_name) = conda_name(client, mapping_url, name).await
    {
        return format!("{conda_name}{suffix}");
    }
    req.to_string()
}

/// Map a PyPI license classifier name (the part after `"License :: OSI Approved :: "`)
/// to an SPDX license identifier.
///
/// Many classifiers already carry the SPDX id in parentheses —
/// e.g. `"Boost Software License 1.0 (BSL-1.0)"` — and we extract it from there.
/// For the remaining ones we maintain a hand-curated lookup table derived from
/// the [PEP 639 appendix](https://peps.python.org/pep-0639/appendix-mapping-classifiers/).
///
/// Returns `(spdx_id, ambiguous)` where `ambiguous` is `true` for classifiers
/// that PEP 639 flags as not specifying a particular version/variant.
fn classifier_to_spdx(classifier_name: &str) -> Option<(&'static str, bool)> {
    // Classifiers that PEP 639 considers ambiguous — they don't specify the
    // particular version or variant.  We still map them to the most common
    // SPDX id, but flag them so callers can warn.
    // See: https://peps.python.org/pep-0639/appendix-mapping-classifiers/
    static AMBIGUOUS: &[&str] = &[
        "Academic Free License (AFL)",
        "Apache Software License",
        "Apple Public Source License",
        "Artistic License",
        "BSD License",
        "GNU Affero General Public License v3",
        "GNU Free Documentation License (FDL)",
        "GNU General Public License (GPL)",
        "GNU General Public License v2 (GPLv2)",
        "GNU General Public License v3 (GPLv3)",
        "GNU Lesser General Public License v2 (LGPLv2)",
        "GNU Lesser General Public License v2 or later (LGPLv2+)",
        "GNU Lesser General Public License v3 (LGPLv3)",
        "GNU Library or Lesser General Public License (LGPL)",
    ];

    // Static lookup for classifiers that do NOT carry the SPDX id in parens,
    // or where the parenthesised form needs correction.
    static MAP: &[(&str, &str)] = &[
        ("Academic Free License (AFL)", "AFL-3.0"),
        ("Apache Software License", "Apache-2.0"),
        ("Artistic License", "Artistic-2.0"),
        ("BSD License", "BSD-3-Clause"),
        ("Boost Software License 1.0 (BSL-1.0)", "BSL-1.0"),
        (
            "CEA CNRS Inria Logiciel Libre License, version 2.1 (CeCILL-2.1)",
            "CECILL-2.1",
        ),
        ("CMU License (MIT-CMU)", "MIT-CMU"),
        (
            "Common Development and Distribution License 1.0 (CDDL-1.0)",
            "CDDL-1.0",
        ),
        ("Common Public License", "CPL-1.0"),
        ("Eclipse Public License 1.0 (EPL-1.0)", "EPL-1.0"),
        ("Eclipse Public License 2.0 (EPL-2.0)", "EPL-2.0"),
        (
            "Educational Community License, Version 2.0 (ECL-2.0)",
            "ECL-2.0",
        ),
        ("Eiffel Forum License", "EFL-2.0"),
        ("European Union Public Licence 1.0 (EUPL 1.0)", "EUPL-1.0"),
        ("European Union Public Licence 1.1 (EUPL 1.1)", "EUPL-1.1"),
        ("European Union Public Licence 1.2 (EUPL 1.2)", "EUPL-1.2"),
        ("GNU Affero General Public License v3", "AGPL-3.0-only"),
        (
            "GNU Affero General Public License v3 or later (AGPLv3+)",
            "AGPL-3.0-or-later",
        ),
        ("GNU Free Documentation License (FDL)", "GFDL-1.3-only"),
        ("GNU General Public License (GPL)", "GPL-2.0-or-later"),
        ("GNU General Public License v2 (GPLv2)", "GPL-2.0-only"),
        (
            "GNU General Public License v2 or later (GPLv2+)",
            "GPL-2.0-or-later",
        ),
        ("GNU General Public License v3 (GPLv3)", "GPL-3.0-only"),
        (
            "GNU General Public License v3 or later (GPLv3+)",
            "GPL-3.0-or-later",
        ),
        (
            "GNU Lesser General Public License v2 (LGPLv2)",
            "LGPL-2.0-only",
        ),
        (
            "GNU Lesser General Public License v2 or later (LGPLv2+)",
            "LGPL-2.0-or-later",
        ),
        (
            "GNU Lesser General Public License v3 (LGPLv3)",
            "LGPL-3.0-only",
        ),
        (
            "GNU Lesser General Public License v3 or later (LGPLv3+)",
            "LGPL-3.0-or-later",
        ),
        (
            "GNU Library or Lesser General Public License (LGPL)",
            "LGPL-2.0-or-later",
        ),
        ("Historical Permission Notice and Disclaimer (HPND)", "HPND"),
        ("IBM Public License", "IPL-1.0"),
        ("ISC License (ISCL)", "ISC"),
        ("MIT License", "MIT"),
        ("MIT No Attribution License (MIT-0)", "MIT-0"),
        ("MirOS License (MirOS)", "MirOS"),
        ("Motosoto License", "Motosoto"),
        ("Mozilla Public License 1.0 (MPL)", "MPL-1.0"),
        ("Mozilla Public License 1.1 (MPL 1.1)", "MPL-1.1"),
        ("Mozilla Public License 2.0 (MPL 2.0)", "MPL-2.0"),
        (
            "Mulan Permissive Software License v2 (MulanPSL-2.0)",
            "MulanPSL-2.0",
        ),
        ("NASA Open Source Agreement v1.3 (NASA-1.3)", "NASA-1.3"),
        ("Nethack General Public License", "NGPL"),
        ("Nokia Open Source License", "Nokia"),
        ("Open Group Test Suite License", "OGTSL"),
        ("Open Software License 3.0 (OSL-3.0)", "OSL-3.0"),
        ("PostgreSQL License", "PostgreSQL"),
        ("Python License (CNRI Python License)", "CNRI-Python"),
        ("Python Software Foundation License", "PSF-2.0"),
        ("Qt Public License (QPL)", "QPL-1.0"),
        ("Ricoh Source Code Public License", "RSCPL"),
        ("SIL Open Font License 1.1 (OFL-1.1)", "OFL-1.1"),
        ("Sleepycat License", "Sleepycat"),
        ("Sun Public License", "SPL-1.0"),
        ("The Unlicense (Unlicense)", "Unlicense"),
        ("Universal Permissive License (UPL)", "UPL-1.0"),
        ("University of Illinois/NCSA Open Source License", "NCSA"),
        ("Vovida Software License 1.0", "VSL-1.0"),
        ("W3C License", "W3C"),
        ("Zero-Clause BSD (0BSD)", "0BSD"),
        ("zlib/libpng License", "Zlib"),
        ("Zope Public License", "ZPL-2.1"),
        // Non-OSI classifiers
        ("Apple Public Source License", "APSL-2.0"),
        ("Blue Oak Model License (BlueOak-1.0.0)", "BlueOak-1.0.0"),
    ];

    MAP.iter()
        .find(|(name, _)| *name == classifier_name)
        .map(|(_, spdx)| {
            let ambiguous = AMBIGUOUS.contains(&classifier_name);
            (*spdx, ambiguous)
        })
}

/// Try to convert a legacy `license` field value to an SPDX identifier.
///
/// Many packages set the `license` field to human-readable strings like
/// `"MIT"` or `"BSD"` rather than a proper SPDX expression. We map the most
/// common values.
/// Returns `(spdx_id, ambiguous)` where `ambiguous` is `true` for values that
/// don't clearly specify a particular version/variant.
fn legacy_license_to_spdx(license: &str) -> Option<(&'static str, bool)> {
    // Values that are ambiguous — they don't specify the particular version or
    // variant, so our mapping is a best-effort guess.
    static AMBIGUOUS: &[&str] = &[
        "BSD",
        "BSD License",
        "GPL",
        "LGPL",
        "Apache",
        "Apache Software License",
        "Artistic",
        "Artistic License",
    ];

    static MAP: &[(&str, &str)] = &[
        ("MIT", "MIT"),
        ("MIT License", "MIT"),
        ("MIT license", "MIT"),
        ("BSD", "BSD-3-Clause"),
        ("BSD License", "BSD-3-Clause"),
        ("BSD license", "BSD-3-Clause"),
        ("BSD-3-Clause", "BSD-3-Clause"),
        ("BSD 3-Clause", "BSD-3-Clause"),
        ("BSD 3-Clause License", "BSD-3-Clause"),
        ("BSD-3-Clause License", "BSD-3-Clause"),
        ("BSD 3-clause", "BSD-3-Clause"),
        ("BSD-2-Clause", "BSD-2-Clause"),
        ("BSD 2-Clause License", "BSD-2-Clause"),
        ("BSD-2-Clause License", "BSD-2-Clause"),
        ("0BSD", "0BSD"),
        ("Apache 2.0", "Apache-2.0"),
        ("Apache-2.0", "Apache-2.0"),
        ("Apache License 2.0", "Apache-2.0"),
        ("Apache License, Version 2.0", "Apache-2.0"),
        ("Apache Software License", "Apache-2.0"),
        ("Apache", "Apache-2.0"),
        ("GPL", "GPL-2.0-or-later"),
        ("GPLv2", "GPL-2.0-only"),
        ("GPLv2+", "GPL-2.0-or-later"),
        ("GPLv3", "GPL-3.0-only"),
        ("GPLv3+", "GPL-3.0-or-later"),
        ("GPL-2.0", "GPL-2.0-only"),
        ("GPL-2.0-only", "GPL-2.0-only"),
        ("GPL-2.0-or-later", "GPL-2.0-or-later"),
        ("GPL-3.0", "GPL-3.0-only"),
        ("GPL-3.0-only", "GPL-3.0-only"),
        ("GPL-3.0-or-later", "GPL-3.0-or-later"),
        ("LGPL", "LGPL-2.0-or-later"),
        ("LGPLv2", "LGPL-2.0-only"),
        ("LGPLv2+", "LGPL-2.0-or-later"),
        ("LGPLv3", "LGPL-3.0-only"),
        ("LGPLv3+", "LGPL-3.0-or-later"),
        ("LGPL-2.1", "LGPL-2.1-only"),
        ("LGPL-2.1-only", "LGPL-2.1-only"),
        ("LGPL-2.1-or-later", "LGPL-2.1-or-later"),
        ("LGPL-3.0", "LGPL-3.0-only"),
        ("LGPL-3.0-only", "LGPL-3.0-only"),
        ("LGPL-3.0-or-later", "LGPL-3.0-or-later"),
        ("ISC", "ISC"),
        ("ISC License", "ISC"),
        ("ISC license (ISCL)", "ISC"),
        ("MPL-2.0", "MPL-2.0"),
        ("MPL 2.0", "MPL-2.0"),
        ("Mozilla Public License 2.0", "MPL-2.0"),
        ("PSF", "PSF-2.0"),
        ("PSF-2.0", "PSF-2.0"),
        ("Python Software Foundation License", "PSF-2.0"),
        ("Unlicense", "Unlicense"),
        ("The Unlicense", "Unlicense"),
        ("Public Domain", "LicenseRef-Public-Domain"),
        ("Artistic", "Artistic-2.0"),
        ("Artistic License", "Artistic-2.0"),
        ("Artistic-2.0", "Artistic-2.0"),
        ("Zlib", "Zlib"),
        ("zlib", "Zlib"),
        ("WTFPL", "WTFPL"),
        ("CC0", "CC0-1.0"),
        ("CC0-1.0", "CC0-1.0"),
        ("EUPL-1.2", "EUPL-1.2"),
        ("ECL-2.0", "ECL-2.0"),
    ];

    MAP.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(license))
        .map(|(_, spdx)| {
            let ambiguous = AMBIGUOUS.iter().any(|a| a.eq_ignore_ascii_case(license));
            (*spdx, ambiguous)
        })
}

/// Result of license extraction: the SPDX expression and an optional warning.
struct ExtractedLicense {
    /// The SPDX license expression.
    spdx: String,
    /// If set, a warning that the license mapping was ambiguous.
    warning: Option<String>,
}

/// Extract the license string from PyPI metadata and convert it to SPDX.
///
/// Checks the following fields in order of preference:
/// 1. `license_expression` — the PEP 639 field, already in SPDX format
/// 2. `license` — the legacy free-text license field (skipped if it looks like
///    a full license text rather than a short identifier)
/// 3. License classifiers — e.g. `"License :: OSI Approved :: MIT License"`
///
/// Values from sources 2 and 3 are mapped to SPDX identifiers using the
/// [PEP 639 classifier mapping](https://peps.python.org/pep-0639/appendix-mapping-classifiers/).
fn extract_license(info: &PyPiInfo) -> Option<ExtractedLicense> {
    // Prefer license_expression (PEP 639) — already SPDX
    if let Some(expr) = &info.license_expression {
        let expr = expr.trim();
        if !expr.is_empty() {
            return Some(ExtractedLicense {
                spdx: expr.to_string(),
                warning: None,
            });
        }
    }

    // Fall back to legacy license field, but only if it looks like a short
    // identifier rather than a full license text.
    if let Some(license) = &info.license {
        let license = license.trim();
        if !license.is_empty() && license.len() < 100 && !license.contains('\n') {
            if let Some((spdx, ambiguous)) = legacy_license_to_spdx(license) {
                let warning = if ambiguous {
                    Some(format!(
                        "WARNING: The PyPI license field value \"{license}\" is ambiguous\n\
                         and may not map to the correct SPDX license (mapped to \"{spdx}\"). Please verify."
                    ))
                } else {
                    None
                };
                return Some(ExtractedLicense {
                    spdx: spdx.to_string(),
                    warning,
                });
            }
            // If we can't map it, return as-is and let the recipe parser validate.
            return Some(ExtractedLicense {
                spdx: license.to_string(),
                warning: Some(format!(
                    "WARNING: The PyPI license field value \"{license}\" could not be mapped\n\
                     to a known SPDX license expression. Please verify and correct."
                )),
            });
        }
    }

    // Fall back to classifiers
    if let Some(classifiers) = &info.classifiers {
        let mapped: Vec<(&str, &str, bool)> = classifiers
            .iter()
            .filter_map(|c| c.strip_prefix("License :: OSI Approved :: "))
            .filter_map(|name| classifier_to_spdx(name).map(|(spdx, amb)| (name, spdx, amb)))
            .collect();

        if !mapped.is_empty() {
            let spdx_ids: Vec<&str> = mapped.iter().map(|(_, spdx, _)| *spdx).collect();
            let ambiguous: Vec<&str> = mapped
                .iter()
                .filter(|(_, _, amb)| *amb)
                .map(|(name, _, _)| *name)
                .collect();

            let warning = if !ambiguous.is_empty() {
                let classifiers_str = ambiguous
                    .iter()
                    .map(|c| format!("  - {c}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                Some(format!(
                    "WARNING: The following PyPI classifier(s) are ambiguous (per PEP 639)\n\
                     and may not map to the correct SPDX license. Please verify:\n\
                     {classifiers_str}"
                ))
            } else {
                None
            };

            return Some(ExtractedLicense {
                spdx: spdx_ids.join(" OR "),
                warning,
            });
        }
    }

    None
}

async fn select_source_url<'a>(
    client: &reqwest::Client,
    short_url: &'a str,
    published_url: &'a str,
) -> &'a str {
    if client
        .head(short_url)
        .send()
        .await
        .is_ok_and(|response| response.status().is_success())
    {
        short_url
    } else {
        published_url
    }
}

/// Normalize a PyPI `project_urls` label per PEP 753 by lowercasing and
/// stripping ASCII punctuation and whitespace.
fn normalize_project_url_label(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_ascii_punctuation() && !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Find the first non-empty URL in `project_urls` whose normalized label
/// matches one of `candidates` (checked in priority order).
fn find_project_url(urls: &HashMap<String, String>, candidates: &[&str]) -> Option<String> {
    let normalized: HashMap<String, &str> = urls
        .iter()
        .filter_map(|(k, v)| {
            let v = v.trim();
            (!v.is_empty()).then(|| (normalize_project_url_label(k), v))
        })
        .collect();

    candidates
        .iter()
        .find_map(|candidate| normalized.get(*candidate).map(|v| (*v).to_string()))
}

/// Create a `serialize::Recipe` from the provided options and PyPI metadata.
pub async fn create_recipe(
    opts: &PyPIOpts,
    metadata: &PyPiMetadata,
    client: &reqwest::Client,
) -> miette::Result<serialize::Recipe> {
    let mut recipe = serialize::Recipe::default();
    recipe
        .context
        .insert("version".to_string(), metadata.info.version.clone());
    recipe
        .context
        .insert("build_number".to_string(), "0".to_string());
    recipe.package.name = metadata.info.name.to_lowercase();
    recipe.package.version = "${{ version }}".to_string();
    recipe.build.number = "${{ build_number }}".to_string();

    // Check if we're using the standard PyPI
    let is_default_pypi = opts
        .pypi_index_urls
        .iter()
        .any(|url| url.starts_with("https://pypi.org"));

    // replace URL with the shorter version that does not contain the hash if using the standard PyPI
    let release_url = if is_default_pypi
        && metadata
            .release
            .url
            .starts_with("https://files.pythonhosted.org/")
    {
        let simple_url = format!(
            "https://files.pythonhosted.org/packages/source/{}/{}/{}-{}.tar.gz",
            &metadata.info.name.to_lowercase()[..1],
            metadata.info.name.to_lowercase(),
            metadata.info.name.to_lowercase().replace("-", "_"),
            metadata.info.version
        );

        select_source_url(client, &simple_url, &metadata.release.url)
            .await
            .to_owned()
    } else {
        metadata.release.url.clone()
    };

    recipe.source.push(
        UrlSourceElement {
            url: vec![release_url.replace(metadata.info.version.as_str(), "${{ version }}")],
            sha256: metadata.release.digests.get("sha256").cloned(),
            md5: None,
        }
        .into(),
    );

    if let Some(wheel_url) = &metadata.wheel_url {
        // Wheel extraction is best-effort: in restricted environments (e.g. WASM/browser
        // with no CORS on files.pythonhosted.org) the request may fail. Treat that as
        // non-fatal and continue producing the rest of the recipe.
        match extract_wheel_info(wheel_url, client).await {
            Ok(wheel_info) => {
                if !wheel_info.entry_points.is_empty() {
                    recipe.build.python.entry_points = wheel_info.entry_points;
                }
                if !wheel_info.license_files.is_empty() {
                    recipe.about.license_file = wheel_info.license_files;
                }
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to extract wheel info for {}: {} — entry points and license files may be missing.",
                    opts.package,
                    e
                );
            }
        }
    } else {
        tracing::warn!(
            "No wheel found for {} - cannot extract entry points.",
            opts.package
        );
    }

    // Check if package is noarch: python
    if is_noarch_python(&metadata.urls).await {
        recipe.build.noarch = Some("python".to_string());
    }

    // Set Python requirements
    if let Some(python_req) = &metadata.info.requires_python {
        recipe
            .requirements
            .host
            .push(format!("python {}", python_req).into());
        recipe
            .requirements
            .run
            .push(format!("python {}", python_req).into());
    } else {
        recipe.requirements.host.push("python".into());
    }

    let mapping_url = opts.use_mapping.then_some(PYPI_TO_CONDA_URL);

    // Check for build requirements — best-effort, fall back to just pip.
    match extract_build_requirements(&metadata.release.url, client).await {
        Ok(build_reqs) => {
            for req in build_reqs {
                let mapped_req = map_requirement(&req, client, mapping_url).await;
                recipe
                    .requirements
                    .host
                    .push(format_requirement(&mapped_req).into());
            }
        }
        Err(e) => {
            tracing::warn!(
                "Failed to extract build requirements for {}: {} — only pip will be added as a build dep.",
                opts.package,
                e
            );
        }
    }
    recipe.requirements.host.push("pip".into());

    // Process runtime dependencies
    if let Some(deps) = &metadata.info.requires_dist {
        for req in deps {
            let mapped_req = map_requirement(req, client, mapping_url).await;
            if let Some((extra, formatted_req)) = format_extra_requirement(&mapped_req) {
                recipe
                    .requirements
                    .extras
                    .entry(extra)
                    .or_default()
                    .push(formatted_req.into());
            } else {
                let formatted_req = format_requirement(&mapped_req);
                recipe
                    .requirements
                    .run
                    .push(formatted_req.trim_start_matches("- ").into());
            }
        }
    }

    recipe.build.script = "${{ PYTHON }} -m pip install .".into();

    recipe.tests.push(Test::Python(PythonTest {
        python: PythonTestInner {
            imports: vec![metadata.info.name.replace('-', "_")],
            pip_check: true,
        },
    }));

    // Set metadata
    recipe.about.summary = metadata.info.summary.clone();
    recipe.about.description = metadata.info.description.clone();
    recipe.about.homepage = metadata
        .info
        .home_page
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            metadata
                .info
                .project_urls
                .as_ref()
                .and_then(|urls| find_project_url(urls, &["homepage"]))
        });
    if let Some(extracted) = extract_license(&metadata.info) {
        if let Some(warning) = &extracted.warning {
            tracing::warn!(
                "Ambiguous PyPI license classifier for '{}': mapped to '{}' — please verify.\n{}",
                metadata.info.name,
                extracted.spdx,
                warning
            );
        }
        recipe.about.license_warning = extracted.warning;
        recipe.about.license = Some(extracted.spdx);
    }

    if let Some(urls) = &metadata.info.project_urls {
        recipe.about.repository =
            find_project_url(urls, &["source", "repository", "sourcecode", "github"]);
        recipe.about.documentation = find_project_url(urls, &["documentation", "docs"]);
    }

    Ok(recipe)
}

/// Generate a recipe YAML string for a PyPI package.
pub async fn generate_pypi_recipe_string(opts: &PyPIOpts) -> miette::Result<String> {
    let client = reqwest::Client::new();
    let metadata = fetch_pypi_metadata(opts, &client).await?;
    let recipe = create_recipe(opts, &metadata, &client).await?;
    let string = format!("{}", recipe);
    Ok(post_process_markers(string))
}

/// Generate a recipe for a PyPI package and either write it to disk or print it.
///
/// If `opts.tree` is set, recursively generates recipes for runtime dependencies.
#[cfg(not(target_arch = "wasm32"))]
#[async_recursion::async_recursion]
pub async fn generate_pypi_recipe(opts: &PyPIOpts) -> miette::Result<()> {
    tracing::info!("Generating recipe for {}", opts.package);
    let client = reqwest::Client::new();

    let metadata = fetch_pypi_metadata(opts, &client).await?;
    let recipe = create_recipe(opts, &metadata, &client).await?;

    let string = format!("{}", recipe);
    let string = post_process_markers(string);

    if opts.write {
        write_recipe(&opts.package, &string).into_diagnostic()?;
    } else {
        print!("{}", string);
    }

    if opts.tree {
        for dep in metadata.info.requires_dist.unwrap_or_default() {
            let (dep, _) = split_requirement(&dep);
            if !dep.is_empty() && !PathBuf::from(dep).exists() {
                let opts = PyPIOpts {
                    package: dep.to_string(),
                    version: None,
                    ..opts.clone()
                };
                generate_pypi_recipe(&opts).await?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use insta::assert_yaml_snapshot;

    /// Serves HTTP on localhost, answering each request path with the status
    /// line and body that `respond` returns. Returns the server's base URL and
    /// the paths requested so far.
    async fn serve_http(
        respond: impl Fn(&str) -> (&'static str, String) + Send + 'static,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let requested = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = requested.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut request_line = String::new();
                stream.read_line(&mut request_line).await.unwrap();
                // Skip the headers, up to the empty line.
                let mut header = String::new();
                while stream.read_line(&mut header).await.unwrap() > 2 {
                    header.clear();
                }

                let path = request_line.split_whitespace().nth(1).unwrap().to_string();
                let (status, body) = respond(&path);
                log.lock().unwrap().push(path);
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream
                    .get_mut()
                    .write_all(response.as_bytes())
                    .await
                    .unwrap();
            }
        });
        (base_url, requested)
    }

    #[tokio::test]
    async fn test_map_pypi_requirement_to_conda_name() {
        let (base_url, requested) = serve_http(|path| match path {
            // Older versions were packaged under another name; the latest wins.
            "/conda-forge/torch.json" => (
                "200 OK",
                r#"{"conda_versions": {"1.0.0": "pytorch-cpu", "2.5.0": "pytorch"}}"#.into(),
            ),
            "/conda-forge/pdfminer-six.json" => (
                "200 OK",
                r#"{"conda_versions": {"20240706": "pdfminer.six"}}"#.into(),
            ),
            _ => ("404 Not Found", String::new()),
        })
        .await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mapping_url = format!("{base_url}/conda-forge");
        let map = |req: &'static str| {
            let (client, mapping_url) = (client.clone(), mapping_url.clone());
            async move { map_requirement(req, &client, Some(&mapping_url)).await }
        };

        assert_eq!(format_requirement(&map("torch>=2").await), "pytorch >=2");
        assert_eq!(
            map("torch>=2; python_version >= '3.10'").await,
            "pytorch>=2; python_version >= '3.10'"
        );
        // The lookup uses the normalized PyPI name.
        assert_eq!(map("PDFMiner.six>=2024").await, "pdfminer.six>=2024");
        // Unmapped packages keep their PyPI name.
        assert_eq!(map("numpy>=2").await, "numpy>=2");
        assert_eq!(
            *requested.lock().unwrap(),
            [
                "/conda-forge/torch.json",
                "/conda-forge/torch.json",
                "/conda-forge/pdfminer-six.json",
                "/conda-forge/numpy.json"
            ]
        );
        // Disabled mapping makes no request.
        assert_eq!(map_requirement("torch>=2", &client, None).await, "torch>=2");
        assert_eq!(requested.lock().unwrap().len(), 4);
    }

    #[test]
    fn test_wheel_console_scripts_with_blank_lines() {
        use std::io::Write as _;
        use zip::{ZipWriter, write::SimpleFileOptions};

        let mut wheel = ZipWriter::new(Cursor::new(Vec::new()));
        wheel
            .start_file(
                "example-1.0.dist-info/entry_points.txt",
                SimpleFileOptions::default(),
            )
            .unwrap();
        wheel
            .write_all(
                b"[console_scripts]\nalpha=example:alpha\n\nbeta = example:beta\n\n[gui_scripts]\ngamma = example:gamma\n",
            )
            .unwrap();
        let wheel = wheel.finish().unwrap().into_inner();

        let info = read_wheel_info(&wheel).unwrap();
        assert_eq!(
            info.entry_points,
            ["alpha = example:alpha", "beta = example:beta"]
        );
    }

    #[test]
    fn test_format_requirement_no_trailing_space() {
        assert_eq!(format_requirement("docopt"), "docopt");
        assert_eq!(format_requirement("numpy>=2.0.0"), "numpy >=2.0.0");
        assert_eq!(
            format_requirement("requests; extra == 'foo'"),
            "requests ;MARKER; extra == 'foo'"
        );
        assert_eq!(
            format_requirement("numpy>=2.0.0; extra == 'foo'"),
            "numpy >=2.0.0 ;MARKER; extra == 'foo'"
        );
    }

    #[test]
    fn test_format_requirement_strips_extras() {
        assert_eq!(format_requirement("uvicorn[standard]"), "uvicorn");
        assert_eq!(
            format_requirement("uvicorn[standard]>=0.12.0"),
            "uvicorn >=0.12.0"
        );
        assert_eq!(
            format_requirement("requests [socks, security] >=2.0"),
            "requests >=2.0"
        );
        assert_eq!(
            format_requirement("httpx[http2]>=0.27; extra == 'foo'"),
            "httpx >=0.27 ;MARKER; extra == 'foo'"
        );
    }

    #[test]
    fn test_format_extra_requirement() {
        assert_eq!(
            format_extra_requirement("requests; extra == 'foo'"),
            Some(("foo".to_string(), "requests".to_string()))
        );
        assert_eq!(
            format_extra_requirement("numpy>=2.0.0; extra == \"plot\""),
            Some(("plot".to_string(), "numpy >=2.0.0".to_string()))
        );
        assert_eq!(
            format_extra_requirement("uvicorn[standard]; extra == 'all'"),
            Some(("all".to_string(), "uvicorn[extras=[standard]]".to_string()))
        );
        assert_eq!(
            format_extra_requirement("httpx[http2]>=0.27; extra == 'all'"),
            Some((
                "all".to_string(),
                "httpx[version=\">=0.27\", extras=[http2]]".to_string()
            ))
        );
        assert_eq!(
            format_extra_requirement("requests [socks, security] >=2.0; (extra == 'net')"),
            Some((
                "net".to_string(),
                "requests[version=\">=2.0\", extras=[socks, security]]".to_string()
            ))
        );
        // Compound or non-extra markers stay in `run` as comments
        assert_eq!(
            format_extra_requirement("pywin32>=1.0; sys_platform == 'win32'"),
            None
        );
        assert_eq!(
            format_extra_requirement("foo>=1.0; extra == 'dev' and python_version < '3.11'"),
            None
        );
        assert_eq!(format_extra_requirement("uvicorn[standard]>=0.12.0"), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn test_generate_pypi_recipe_emits_extras() {
        let (base_url, _) = serve_http(|path| {
            if path != "/pypi/demo-extras/json" {
                return ("404 Not Found", String::new());
            }
            let body = serde_json::json!({
                "info": {
                    "name": "demo-extras",
                    "version": "1.0.0",
                    "requires_dist": [
                        "uvicorn[standard]>=0.12.0",
                        "matplotlib>=3.8; extra == 'plot'",
                        "httpx[http2]>=0.27; extra == 'all'",
                        "pywin32>=1.0; sys_platform == 'win32'"
                    ]
                },
                "releases": {"1.0.0": [{
                    "filename": "demo_extras-1.0.0.tar.gz",
                    "url": "https://example.invalid/demo_extras-1.0.0.tar.gz",
                    "digests": {"sha256": "0000000000000000000000000000000000000000000000000000000000000000"}
                }]}
            });
            ("200 OK", body.to_string())
        })
        .await;

        let opts = PyPIOpts {
            package: "demo-extras".to_string(),
            version: None,
            write: false,
            use_mapping: false,
            tree: false,
            pypi_index_urls: vec![format!("{base_url}/pypi/")],
        };

        let yaml = generate_pypi_recipe_string(&opts).await.unwrap();
        assert!(yaml.contains("    - uvicorn >=0.12.0\n"), "yaml:\n{yaml}");
        assert!(
            yaml.contains("    # - pywin32 >=1.0 # sys_platform == 'win32'"),
            "yaml:\n{yaml}"
        );
        assert!(
            yaml.contains(
                "  extras:\n    all:\n      - httpx[version=\">=0.27\", extras=[http2]]\n    plot:\n      - matplotlib >=3.8\n"
            ),
            "yaml:\n{yaml}"
        );
    }

    #[test]
    fn test_format_requirement_legacy_parenthesised_version() {
        assert_eq!(format_requirement("pytz (>=2013.6)"), "pytz >=2013.6");
        assert_eq!(
            format_requirement("Django (>=1.8,<2.0)"),
            "django >=1.8,<2.0"
        );
        assert_eq!(
            format_requirement("pytz (>=2013.6) ; extra == 'tz'"),
            "pytz >=2013.6 ;MARKER; extra == 'tz'"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn test_pypi_tree_uses_dependency_name() {
        let (base_url, requested) = serve_http(|path| {
            let (name, requires_dist) = match path {
                "/pypi/tree-test-parent/json" => ("tree-test-parent", vec!["idna>=3"]),
                "/pypi/idna/json" => ("idna", vec![]),
                _ => return ("404 Not Found", String::new()),
            };
            let body = serde_json::json!({
                "info": {"name": name, "version": "3.0", "requires_dist": requires_dist},
                "releases": {"3.0": [{
                    "filename": format!("{name}-3.0.tar.gz"),
                    "url": "/sdist.tar.gz",
                    "digests": {}
                }]}
            });
            ("200 OK", body.to_string())
        })
        .await;

        let opts = PyPIOpts {
            package: "tree-test-parent".into(),
            version: None,
            write: false,
            use_mapping: false,
            tree: true,
            pypi_index_urls: vec![format!("{base_url}/pypi")],
        };
        generate_pypi_recipe(&opts).await.unwrap();

        assert!(
            requested
                .lock()
                .unwrap()
                .contains(&"/pypi/idna/json".to_string())
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn test_pypi_tree_only_pins_root_version() {
        let (base_url, requested) = serve_http(|path| {
            let (name, version, requires_dist) = match path {
                "/pypi/tree-test-root/3.0/json" => {
                    ("tree-test-root", "3.0", vec!["tree-test-dependency"])
                }
                "/pypi/tree-test-dependency/json" => ("tree-test-dependency", "2.10", vec![]),
                _ => return ("404 Not Found", String::new()),
            };
            let urls = serde_json::json!([{
                "filename": format!("{name}-{version}.tar.gz"),
                "url": "/sdist.tar.gz",
                "digests": {}
            }]);
            let body = serde_json::json!({
                "info": {"name": name, "version": version, "requires_dist": requires_dist},
                "urls": urls,
                "releases": {version: urls}
            });
            ("200 OK", body.to_string())
        })
        .await;

        let opts = PyPIOpts {
            package: "tree-test-root".into(),
            version: Some("3.0".into()),
            write: false,
            use_mapping: false,
            tree: true,
            pypi_index_urls: vec![format!("{base_url}/pypi")],
        };
        generate_pypi_recipe(&opts).await.unwrap();

        let requests = requested.lock().unwrap();
        let metadata_paths: Vec<_> = requests
            .iter()
            .map(String::as_str)
            .filter(|path| path.ends_with("/json"))
            .collect();
        assert_eq!(
            metadata_paths,
            [
                "/pypi/tree-test-root/3.0/json",
                "/pypi/tree-test-dependency/json"
            ]
        );
    }

    #[test]
    fn test_resolve_release_urls() {
        let release = |url: &str| PyPiRelease {
            filename: "msgpack-1.2.4.tar.gz".into(),
            url: url.into(),
            digests: HashMap::new(),
        };
        // Artifactory returns the same relative URL for `<pkg>/json` and
        // `<pkg>/<version>/json`, relative to `<index>/<pkg>/`.
        let package_url =
            "https://jfrog.example.com/artifactory/api/pypi/pypi_remote/pypi/msgpack/";
        let mut releases = vec![
            release("../../packages/packages/cc/52/abcdef/msgpack-1.2.4.tar.gz"),
            release("https://files.example.org/msgpack-1.2.4-py3-none-any.whl"),
        ];
        resolve_release_urls(package_url, &mut releases);
        assert_eq!(
            releases[0].url,
            "https://jfrog.example.com/artifactory/api/pypi/pypi_remote/packages/packages/cc/52/abcdef/msgpack-1.2.4.tar.gz"
        );
        // Absolute URLs (pypi.org style) stay unchanged.
        assert_eq!(
            releases[1].url,
            "https://files.example.org/msgpack-1.2.4-py3-none-any.whl"
        );
    }

    #[tokio::test]
    async fn test_pypi_index_fallback_when_source_distribution_is_missing() {
        let (base_url, requested) = serve_http(|path| {
            let filename = match path {
                "/first/example/json" => "example-1.0-py3-none-any.whl",
                "/second/example/json" => "example-1.0.tar.gz",
                _ => return ("404 Not Found", String::new()),
            };
            let body = serde_json::json!({
                "info": {"name": "example", "version": "1.0"},
                "releases": {"1.0": [{"filename": filename, "url": filename, "digests": {}}]}
            });
            ("200 OK", body.to_string())
        })
        .await;

        let opts = PyPIOpts {
            package: "example".into(),
            version: None,
            write: false,
            use_mapping: false,
            tree: false,
            pypi_index_urls: vec![format!("{base_url}/first"), format!("{base_url}/second")],
        };
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let metadata = fetch_pypi_metadata(&opts, &client).await.unwrap();

        assert_eq!(
            metadata.release.url,
            format!("{base_url}/second/example/example-1.0.tar.gz")
        );
        assert_eq!(
            *requested.lock().unwrap(),
            ["/first/example/json", "/second/example/json"]
        );
    }

    #[tokio::test]
    async fn test_recipe_generation() {
        let opts = PyPIOpts {
            package: "numpy".into(),
            version: Some("1.24.0".into()),
            write: false,
            use_mapping: true,
            tree: false,
            pypi_index_urls: vec!["https://pypi.org/pypi".to_string()],
        };

        let client = reqwest::Client::new();
        let metadata = fetch_pypi_metadata(&opts, &client).await.unwrap();
        let recipe = create_recipe(&opts, &metadata, &client).await.unwrap();

        assert_yaml_snapshot!(recipe);
    }

    #[tokio::test]
    async fn test_flask_noarch_recipe_generation() {
        let opts = PyPIOpts {
            package: "flask".into(),
            version: Some("3.1.0".into()),
            write: false,
            use_mapping: true,
            tree: false,
            pypi_index_urls: vec!["https://pypi.org/pypi".to_string()],
        };

        let client = reqwest::Client::new();
        let metadata = fetch_pypi_metadata(&opts, &client).await.unwrap();
        let recipe = create_recipe(&opts, &metadata, &client).await.unwrap();

        assert_yaml_snapshot!(recipe);
        // The rendered YAML is what users get (flask's description ends in a
        // blank line, which exercises the block scalar handling).
        insta::assert_snapshot!(
            "flask_noarch_rendered",
            post_process_markers(recipe.to_string())
        );
    }

    #[tokio::test]
    async fn test_build_requirements_with_markers() {
        let opts = PyPIOpts {
            package: "xarm-python-sdk".into(),
            version: Some("1.18.4".into()),
            write: false,
            use_mapping: true,
            tree: false,
            pypi_index_urls: vec!["https://pypi.org/pypi".to_string()],
        };

        let client = reqwest::Client::new();
        let metadata = fetch_pypi_metadata(&opts, &client).await.unwrap();
        let recipe = create_recipe(&opts, &metadata, &client).await.unwrap();

        // Markers are commented out like in the run requirements, so the recipe still parses
        assert_eq!(
            recipe.requirements.host,
            [
                "python >=3.5",
                "hatchling ;MARKER; python_full_version >= '3.8'",
                "setuptools >= 40.8.0 ;MARKER; python_full_version < '3.8'",
                "pip",
            ]
            .map(serialize::Requirement::from)
        );
    }

    /// Helper: extract just the SPDX string from `extract_license`.
    fn extract_spdx(info: &PyPiInfo) -> Option<String> {
        extract_license(info).map(|e| e.spdx)
    }

    /// Helper: extract the warning from `extract_license`.
    fn extract_warning(info: &PyPiInfo) -> Option<String> {
        extract_license(info).and_then(|e| e.warning)
    }

    #[test]
    fn test_extract_license_prefers_license_expression() {
        let info = PyPiInfo {
            license_expression: Some("GPL-2.0-or-later".into()),
            license: Some("GPL".into()),
            classifiers: Some(vec![
                "License :: OSI Approved :: GNU General Public License v2 or later (GPLv2+)".into(),
            ]),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("GPL-2.0-or-later".into()));
        assert_eq!(extract_warning(&info), None);
    }

    #[test]
    fn test_extract_license_falls_back_to_license() {
        let info = PyPiInfo {
            license: Some("MIT".into()),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("MIT".into()));
    }

    #[test]
    fn test_extract_license_skips_long_license_text() {
        let info = PyPiInfo {
            license: Some("A very long license text that is clearly not a short SPDX identifier but rather the full contents of a license file which we should not use".into()),
            classifiers: Some(vec![
                "License :: OSI Approved :: MIT License".into(),
            ]),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("MIT".into()));
        // MIT License is not ambiguous
        assert_eq!(extract_warning(&info), None);
    }

    #[test]
    fn test_extract_license_falls_back_to_classifiers() {
        let info = PyPiInfo {
            classifiers: Some(vec![
                "License :: OSI Approved :: BSD License".into(),
                "Programming Language :: Python :: 3".into(),
            ]),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("BSD-3-Clause".into()));
        // BSD License is ambiguous per PEP 639
        assert!(extract_warning(&info).is_some());
    }

    #[test]
    fn test_extract_license_maps_legacy_field_to_spdx() {
        let info = PyPiInfo {
            license: Some("MIT License".into()),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("MIT".into()));
    }

    #[test]
    fn test_extract_license_multiple_classifiers() {
        let info = PyPiInfo {
            classifiers: Some(vec![
                "License :: OSI Approved :: MIT License".into(),
                "License :: OSI Approved :: Apache Software License".into(),
            ]),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("MIT OR Apache-2.0".into()));
        // Apache Software License is ambiguous
        let warning = extract_warning(&info).unwrap();
        assert!(warning.contains("Apache Software License"));
        // MIT License is not ambiguous, so it shouldn't be in the warning
        assert!(!warning.contains("MIT License"));
    }

    #[test]
    fn test_classifier_to_spdx_coverage() {
        // Verify a selection of common mappings
        assert_eq!(classifier_to_spdx("MIT License"), Some(("MIT", false)));
        assert_eq!(
            classifier_to_spdx("BSD License"),
            Some(("BSD-3-Clause", true))
        );
        assert_eq!(
            classifier_to_spdx("Apache Software License"),
            Some(("Apache-2.0", true))
        );
        assert_eq!(
            classifier_to_spdx("GNU General Public License v3 (GPLv3)"),
            Some(("GPL-3.0-only", true))
        );
        assert_eq!(
            classifier_to_spdx("Mozilla Public License 2.0 (MPL 2.0)"),
            Some(("MPL-2.0", false))
        );
        assert_eq!(
            classifier_to_spdx("The Unlicense (Unlicense)"),
            Some(("Unlicense", false))
        );
        assert_eq!(
            classifier_to_spdx("Zero-Clause BSD (0BSD)"),
            Some(("0BSD", false))
        );
        // Unknown classifier returns None
        assert_eq!(classifier_to_spdx("Some Unknown License"), None);
    }

    #[test]
    fn test_extract_license_maps_bsd_3clause_license() {
        // This is the format used by ipywidgets and many Jupyter packages.
        let info = PyPiInfo {
            license: Some("BSD 3-Clause License".into()),
            classifiers: Some(vec!["License :: OSI Approved :: BSD License".into()]),
            ..Default::default()
        };
        // Should map via legacy field (higher priority than classifiers)
        assert_eq!(extract_spdx(&info), Some("BSD-3-Clause".into()));
        // "BSD 3-Clause License" is NOT ambiguous — it's specific
        assert_eq!(extract_warning(&info), None);
    }

    #[test]
    fn test_extract_license_legacy_ambiguous_bsd() {
        let info = PyPiInfo {
            license: Some("BSD".into()),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("BSD-3-Clause".into()));
        let warning = extract_warning(&info).unwrap();
        assert!(warning.contains("BSD"));
        assert!(warning.contains("ambiguous"));
    }

    #[test]
    fn test_extract_license_legacy_unmapped_warns() {
        let info = PyPiInfo {
            license: Some("Custom License v42".into()),
            ..Default::default()
        };
        assert_eq!(extract_spdx(&info), Some("Custom License v42".into()));
        let warning = extract_warning(&info).unwrap();
        assert!(warning.contains("Custom License v42"));
        assert!(warning.contains("could not be mapped"));
    }

    #[test]
    fn test_extract_license_none_when_empty() {
        let info = PyPiInfo::default();
        assert!(extract_license(&info).is_none());
    }

    #[tokio::test]
    async fn test_hyphenated_imports_are_sanitized() {
        let opts = PyPIOpts {
            package: "file-read-backwards".into(),
            version: Some("3.2.0".into()),
            write: false,
            use_mapping: true,
            tree: false,
            pypi_index_urls: vec!["https://pypi.org/pypi".to_string()],
        };

        let client = reqwest::Client::new();
        let metadata = fetch_pypi_metadata(&opts, &client).await.unwrap();
        let recipe = create_recipe(&opts, &metadata, &client).await.unwrap();

        let python_test = recipe
            .tests
            .iter()
            .find_map(|t| {
                if let Test::Python(pt) = t {
                    Some(pt)
                } else {
                    None
                }
            })
            .expect("expected a Python test");
        assert_eq!(python_test.python.imports, vec!["file_read_backwards"]);
    }

    #[tokio::test]
    async fn test_source_url_requires_successful_head() {
        let (base_url, _) = serve_http(|path| match path {
            "/present-1.0.tar.gz" => ("200 OK", String::new()),
            _ => ("404 Not Found", String::new()),
        })
        .await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let published_url = "https://files.pythonhosted.org/packages/example-1.0.tar.gz";

        let missing_url = format!("{base_url}/missing-1.0.tar.gz");
        assert_eq!(
            select_source_url(&client, &missing_url, published_url).await,
            published_url
        );
        let present_url = format!("{base_url}/present-1.0.tar.gz");
        assert_eq!(
            select_source_url(&client, &present_url, published_url).await,
            present_url
        );
    }

    async fn create_recipe_for_test_urls(
        home_page: Option<&str>,
        project_urls: &[(&str, &str)],
    ) -> serialize::Recipe {
        let (base_url, _) = serve_http(|_| ("404 Not Found", String::new())).await;
        let opts = PyPIOpts {
            package: "example".into(),
            version: Some("1.0.0".into()),
            write: false,
            use_mapping: false,
            tree: false,
            pypi_index_urls: vec![base_url.clone()],
        };
        let release = PyPiRelease {
            filename: "example-1.0.0.tar.gz".into(),
            url: format!("{base_url}/example-1.0.0.tar.gz"),
            digests: HashMap::new(),
        };
        let metadata = PyPiMetadata {
            info: PyPiInfo {
                name: "example".into(),
                version: "1.0.0".into(),
                home_page: home_page.map(String::from),
                project_urls: Some(
                    project_urls
                        .iter()
                        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                        .collect(),
                ),
                ..Default::default()
            },
            urls: vec![release.clone()],
            release,
            wheel_url: None,
        };
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        create_recipe(&opts, &metadata, &client).await.unwrap()
    }

    #[tokio::test]
    async fn test_about_urls_fallback_to_pep753_project_urls() {
        // Modern PyPI packages (e.g. flask, pytest) set home_page to null and
        // use PEP 753 project_urls keys like "Source" and "Homepage".
        let recipe = create_recipe_for_test_urls(
            None,
            &[
                ("Homepage", "https://example.org/"),
                ("Source", "https://github.com/example/pkg"),
                ("Docs", "https://docs.example.org/"),
            ],
        )
        .await;
        assert_eq!(
            recipe.about.homepage.as_deref(),
            Some("https://example.org/")
        );
        assert_eq!(
            recipe.about.repository.as_deref(),
            Some("https://github.com/example/pkg")
        );
        assert_eq!(
            recipe.about.documentation.as_deref(),
            Some("https://docs.example.org/")
        );
    }

    #[tokio::test]
    async fn test_about_urls_case_and_punctuation_insensitive() {
        // Packages like hypothesis use lowercase keys ("homepage", "source", "documentation").
        let recipe = create_recipe_for_test_urls(
            Some("  "),
            &[
                ("home-page", "https://example.org/"),
                ("repository", "https://github.com/example/repo"),
                ("documentation", "https://example.org/docs"),
            ],
        )
        .await;
        assert_eq!(
            recipe.about.homepage.as_deref(),
            Some("https://example.org/")
        );
        assert_eq!(
            recipe.about.repository.as_deref(),
            Some("https://github.com/example/repo")
        );
        assert_eq!(
            recipe.about.documentation.as_deref(),
            Some("https://example.org/docs")
        );
    }

    #[tokio::test]
    async fn test_about_urls_prefers_non_empty_home_page() {
        let recipe = create_recipe_for_test_urls(
            Some("https://legacy.example.org/"),
            &[
                ("Homepage", "https://project-url.example.org/"),
                ("GitHub", "https://github.com/example/pkg"),
            ],
        )
        .await;
        assert_eq!(
            recipe.about.homepage.as_deref(),
            Some("https://legacy.example.org/")
        );
        assert_eq!(
            recipe.about.repository.as_deref(),
            Some("https://github.com/example/pkg")
        );
    }
}
