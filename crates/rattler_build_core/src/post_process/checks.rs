use rattler_build_recipe::stage1::build::LinkingCheckBehavior;
use rayon::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    fmt,
    path::{Path, PathBuf},
};

use crate::post_process::{package_nature::PackageNature, relink};
use crate::{
    metadata::Output,
    post_process::{package_nature::PrefixInfo, relink::RelinkError},
};

use crate::render::resolved_dependencies::{ResolvedDependencies, RunExportDependency};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use rattler_conda_types::{PackageName, PrefixRecord, Subdir};
use text_stub_library::TbdVersionedRecord;
use walkdir::WalkDir;

#[derive(thiserror::Error, Debug)]
pub enum LinkingCheckError {
    #[error("Error reading file: {0}")]
    Io(#[from] std::io::Error),

    #[error("Shared object error: {0}")]
    SharedObject(String),

    #[error("Overlinking against: {package} (file: {file:?})")]
    Overlinking { package: PathBuf, file: PathBuf },

    #[error("Overdepending against: {package}")]
    Overdepending { package: PathBuf },

    #[error("failed to build glob from pattern")]
    GlobError(#[from] globset::Error),

    #[error("DSO list validation error: {0}")]
    DsoListValidation(String),
}

#[derive(Debug)]
struct PackageFile {
    pub file: PathBuf,
    pub linked_dsos: HashMap<PathBuf, PackageName>,
    pub shared_libraries: HashSet<PathBuf>,
}

#[derive(Debug)]
struct PackageLinkInfo {
    file: PathBuf,
    linked_packages: Vec<LinkedPackage>,
}

impl fmt::Display for PackageLinkInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.display().to_string().replace('\\', "/");
        writeln!(
            f,
            "\n[{}] links against:",
            console::style(&file).white().bold()
        )?;
        for (i, package) in self.linked_packages.iter().enumerate() {
            let connector = if i != self.linked_packages.len() - 1 {
                " ├─"
            } else {
                " └─"
            };
            writeln!(f, "{connector} {package}")?;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct LinkedPackage {
    name: PathBuf,
    link_origin: LinkOrigin,
}

#[derive(Debug)]
enum LinkOrigin {
    System,
    PackageItself,
    ForeignPackage(String),
    NotFound,
}

impl fmt::Display for LinkedPackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Normalize path separators to forward slashes for consistent display.
        let name = self.name.display().to_string().replace('\\', "/");
        match &self.link_origin {
            LinkOrigin::System => {
                write!(f, "{} (system)", console::style(&name).dim())
            }
            LinkOrigin::PackageItself => {
                write!(f, "{} (package)", console::style(&name).blue())
            }
            LinkOrigin::ForeignPackage(package) => {
                write!(
                    f,
                    "{} ({})",
                    console::style(&name).green(),
                    console::style(package).italic()
                )
            }
            LinkOrigin::NotFound => {
                write!(f, "{}", console::style(&name).red())
            }
        }
    }
}

/// Returns run dependencies that originated from host run_exports and are DSO
/// libraries. These are the packages that were added to run deps because a host
/// package declared run_exports — if we didn't actually link against them, it's
/// overdepending.
fn host_run_export_dso_packages(
    output: &Output,
    package_to_nature_map: &HashMap<PackageName, PackageNature>,
) -> Vec<String> {
    output
        .finalized_dependencies
        .as_ref()
        .expect("failed to get the finalized dependencies")
        .run
        .depends
        .iter()
        .filter_map(|dep| {
            // Only consider run dependencies that came from host run_exports
            if let Some(RunExportDependency { from, .. }) = dep.as_run_export()
                && from == "host"
                && let Some(exact_name) = dep.spec().name.as_exact()
                && let Some(nature) = package_to_nature_map.get(exact_name)
                && nature == &PackageNature::DSOLibrary
            {
                return Some(exact_name.as_source().to_owned());
            }
            None
        })
        .collect()
}

/// A JSON configuration file that defines allow/deny patterns for system DLLs.
/// Used by CEP-28 to customize which DLLs are considered system libraries.
#[derive(Debug, serde::Deserialize)]
struct DsoList {
    version: u32,
    #[serde(default)]
    allow: Vec<String>,
    #[serde(default)]
    deny: Vec<String>,
    subdir: Subdir,
}

/// Validate that a dsolist glob pattern uses forward slashes and is either
/// an absolute path or starts with `**` (which the CEP considers absolute).
fn validate_dsolist_pattern(pattern: &str, file: &Path) -> Result<(), LinkingCheckError> {
    if pattern.contains('\\') {
        return Err(LinkingCheckError::DsoListValidation(format!(
            "Pattern '{}' in {} contains backslashes; use forward slashes for path separation",
            pattern,
            file.display()
        )));
    }

    // Patterns starting with ** are considered absolute per the CEP.
    // Otherwise, the path must be an absolute Windows path (drive letter followed by :/).
    let is_drive_letter_path = pattern.len() >= 3
        && pattern.as_bytes()[0].is_ascii_alphabetic()
        && pattern.as_bytes()[1] == b':'
        && pattern.as_bytes()[2] == b'/';

    if !pattern.starts_with("**") && !is_drive_letter_path {
        return Err(LinkingCheckError::DsoListValidation(format!(
            "Pattern '{}' in {} is not an absolute path; only Windows drive letter paths (e.g. C:/...) or patterns starting with ** are allowed",
            pattern,
            file.display()
        )));
    }

    Ok(())
}

/// Validate all dsolist JSON files that are about to be packaged.
/// This ensures that any `etc/conda-build/dsolists.d/*.json` files in the
/// package contents conform to the CEP-28 schema before they ship.
pub fn validate_dsolist_files(package_dir: &Path) -> Result<(), LinkingCheckError> {
    let dsolists_dir = package_dir.join("etc/conda-build/dsolists.d");

    let Ok(entries) = fs_err::read_dir(&dsolists_dir) else {
        return Ok(());
    };

    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }

        let content = fs_err::read_to_string(&path).map_err(|e| {
            LinkingCheckError::DsoListValidation(format!(
                "Failed to read dsolist file {}: {}",
                path.display(),
                e
            ))
        })?;

        let dsolist: DsoList = serde_json::from_str(&content).map_err(|e| {
            LinkingCheckError::DsoListValidation(format!(
                "Failed to parse dsolist file {}: {}",
                path.display(),
                e
            ))
        })?;

        if dsolist.version != 1 {
            return Err(LinkingCheckError::DsoListValidation(format!(
                "Unsupported dsolist version {} in {} (only version 1 is supported)",
                dsolist.version,
                path.display()
            )));
        }

        for pattern in &dsolist.allow {
            validate_dsolist_pattern(pattern, &path)?;
        }
        for pattern in &dsolist.deny {
            validate_dsolist_pattern(pattern, &path)?;
        }
    }

    Ok(())
}

/// Allow and deny glob patterns loaded from dsolist files.
type DsoAllowDeny = (Vec<String>, Vec<String>);

/// Load dsolist JSON files from the given prefix directory.
///
/// Returns `None` when no dsolist files matching `subdir` were found (the
/// caller should fall back to a hardcoded allowlist).  Returns
/// `Some((allow, deny))` when at least one matching file was processed –
/// even if the resulting lists are empty, because an explicit empty
/// allowlist means "nothing is allowed".
fn load_dsolists(
    prefix: &Path,
    subdir: &Subdir,
) -> Result<Option<DsoAllowDeny>, LinkingCheckError> {
    let dsolists_dir = prefix.join("etc/conda-build/dsolists.d");
    let mut allow_patterns = Vec::new();
    let mut deny_patterns = Vec::new();
    let mut found_matching_file = false;

    let Ok(entries) = fs_err::read_dir(&dsolists_dir) else {
        tracing::debug!(
            "DSO list directory {} does not exist, skipping...",
            dsolists_dir.display()
        );
        return Ok(None);
    };

    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }

        let content = match fs_err::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read dsolist file {}: {}", path.display(), e);
                continue;
            }
        };

        let dsolist: DsoList = match serde_json::from_str(&content) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("Failed to parse dsolist file {}: {}", path.display(), e);
                continue;
            }
        };

        if dsolist.version != 1 {
            return Err(LinkingCheckError::DsoListValidation(format!(
                "Unsupported dsolist version {} in {} (only version 1 is supported)",
                dsolist.version,
                path.display()
            )));
        }

        if dsolist.subdir != *subdir {
            continue;
        }

        found_matching_file = true;

        // Validate all patterns before accepting them
        for pattern in &dsolist.allow {
            validate_dsolist_pattern(pattern, &path)?;
        }
        for pattern in &dsolist.deny {
            validate_dsolist_pattern(pattern, &path)?;
        }

        allow_patterns.extend(dsolist.allow);
        deny_patterns.extend(dsolist.deny);
    }

    if found_matching_file {
        Ok(Some((allow_patterns, deny_patterns)))
    } else {
        Ok(None)
    }
}

/// Expand dsolist patterns following conda-build's `_expand_dsolist` behavior.
/// - Patterns containing glob wildcards (`*`, `?`, `[`) are kept as-is
/// - Absolute paths are converted to `**/{filename}` patterns
fn expand_dsolist(patterns: &[String]) -> Vec<String> {
    patterns
        .iter()
        .map(|p| {
            if p.contains('*') || p.contains('?') || p.contains('[') {
                p.clone()
            } else {
                let path = Path::new(p);
                if let Some(filename) = path.file_name().and_then(|f| f.to_str()) {
                    format!("**/{filename}")
                } else {
                    p.clone()
                }
            }
        })
        .collect()
}

/// Extract install names from .tbd files in the given sysroot directory.
/// This parses the text-based stub files that macOS SDKs use to represent
/// dynamic libraries, extracting the actual runtime library paths.
fn extract_tbd_install_names(sysroot: &Path) -> Vec<String> {
    let mut install_names = Vec::new();

    for entry in WalkDir::new(sysroot)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "tbd"))
    {
        let Ok(content) = fs_err::read_to_string(entry.path()) else {
            continue;
        };

        let Ok(records) = text_stub_library::parse_str(&content) else {
            tracing::warn!("Failed to parse .tbd file at {}", entry.path().display());
            continue;
        };

        for record in records {
            let install_name = match &record {
                TbdVersionedRecord::V1(r) => &r.install_name,
                TbdVersionedRecord::V2(r) => &r.install_name,
                TbdVersionedRecord::V3(r) => &r.install_name,
                TbdVersionedRecord::V4(r) => &r.install_name,
            };

            if !install_name.is_empty() {
                install_names.push(install_name.clone());
            }
        }
    }

    install_names
}

fn add_osx_system_libs(
    output: &Output,
    system_libs: &mut GlobSetBuilder,
) -> Result<(), globset::Error> {
    // If CONDA_BUILD_SYSROOT is set, parse .tbd files to extract install names.
    // This matches conda-build's behavior of reading actual runtime library
    // paths from the SDK's text-based stub files.
    if let Some(sysroot) = output
        .build_configuration
        .variant
        .get(&"CONDA_BUILD_SYSROOT".into())
    {
        let sysroot_path = PathBuf::from(sysroot.to_string());
        if sysroot_path.exists() {
            for name in extract_tbd_install_names(&sysroot_path) {
                system_libs.add(Glob::new(&name)?);
            }
            return Ok(());
        }
    }

    // Fallback: match conda-build behavior - allow any library in sysroot directories
    // https://github.com/conda/conda-build/blob/61e9bb24588d8b353321c11de5452d57aa2f85ca/conda_build/post.py#L1371-L1384
    const DEFAULT_SYSROOT_PATTERNS: &[&str] = &[
        "/usr/lib/**/*",
        "/opt/X11/**/*.dylib",
        // e.g. /System/Library/Frameworks/AGL.framework/*
        "/System/Library/Frameworks/*.framework/*",
    ];

    for pattern in DEFAULT_SYSROOT_PATTERNS {
        system_libs.add(Glob::new(pattern)?);
    }

    Ok(())
}

/// Glob patterns for the system libraries described by the packages installed in
/// the build and host environments.
///
/// - Linux and Android: the shared libraries of the `sysroot_*` package.
/// - Windows: the `dsolists.d` files (CEP-28).
/// - macOS and iOS: empty, their libraries come from the SDK instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SystemLibraryPatterns {
    /// Patterns of libraries that count as system libraries.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Patterns that take precedence over `allow`.
    #[serde(default)]
    pub deny: Vec<String>,
}

impl SystemLibraryPatterns {
    /// Collect the patterns while the environments are still installed.
    pub(crate) fn from_environments(
        build_dependencies: Option<&ResolvedDependencies>,
        build_prefix: &Path,
        host_prefix: &Path,
        platform: Subdir,
    ) -> Result<Self, LinkingCheckError> {
        if platform.is_osx() || platform.is_ios() {
            Ok(Self::default())
        } else if platform.is_windows() {
            Self::from_dsolists(build_prefix, host_prefix, platform)
        } else {
            // Android falls through here: its `sysroot_android-*` package and `*.so*`
            // libraries are discovered the same way as Linux.
            Self::from_sysroot(build_dependencies, build_prefix, platform)
        }
    }

    fn from_dsolists(
        build_prefix: &Path,
        host_prefix: &Path,
        platform: Subdir,
    ) -> Result<Self, LinkingCheckError> {
        // Load dsolists from both build and host prefixes.
        let (build_allow, build_deny) = load_dsolists(build_prefix, &platform)?.unwrap_or_default();
        let (host_allow, host_deny) = load_dsolists(host_prefix, &platform)?.unwrap_or_default();

        tracing::debug!(
            "Loaded dsolists - build allow: {build_allow:#?}, build deny: {build_deny:#?}, host allow: {host_allow:#?}, host deny: {host_deny:#?}"
        );

        Ok(Self {
            allow: build_allow.into_iter().chain(host_allow).collect(),
            deny: build_deny.into_iter().chain(host_deny).collect(),
        })
    }

    fn from_sysroot(
        build_dependencies: Option<&ResolvedDependencies>,
        build_prefix: &Path,
        platform: Subdir,
    ) -> Result<Self, LinkingCheckError> {
        let sysroot_name = format!("sysroot_{platform}");
        let Some(sysroot_package) = build_dependencies.and_then(|deps| {
            deps.resolved
                .iter()
                .find(|v| v.identifier.identifier.name.starts_with(&sysroot_name))
        }) else {
            return Ok(Self::default());
        };

        let prefix_record_name = format!(
            "conda-meta/{}-{}-{}.json",
            sysroot_package.package_record.name.as_normalized(),
            sysroot_package.package_record.version,
            sysroot_package.package_record.build
        );
        let record = PrefixRecord::from_path(build_prefix.join(prefix_record_name))?;

        let so_glob = Glob::new("*.so*")?.compile_matcher();
        let mut allow: Vec<String> = record
            .files
            .iter()
            .filter_map(|file| file.file_name())
            .filter(|file_name| so_glob.is_match(file_name))
            .map(|file_name| file_name.to_string_lossy().into_owned())
            .collect();
        allow.sort();
        allow.dedup();

        Ok(Self {
            allow,
            deny: Vec::new(),
        })
    }
}

/// System libraries configuration with allow and deny sets.
struct SystemLibs {
    allow: GlobSet,
    deny: GlobSet,
}

/// Returns the system libraries found in sysroot.
fn find_system_libs(output: &Output) -> Result<SystemLibs, LinkingCheckError> {
    let mut allow_builder = GlobSetBuilder::new();
    let mut deny_builder = GlobSetBuilder::new();
    let platform = output.build_configuration.target_platform;

    if platform.is_osx() || platform.is_ios() {
        // iOS links against Mach-O system libraries and frameworks, so it uses the
        // same `.tbd` stub / framework discovery as macOS.
        add_osx_system_libs(output, &mut allow_builder)?;
    } else {
        let mut patterns = SystemLibraryPatterns::from_environments(
            output
                .finalized_dependencies
                .as_ref()
                .expect("failed to get the finalized dependencies")
                .build
                .as_ref(),
            &output.build_configuration.directories.build_prefix,
            output.prefix(),
            platform,
        )?;

        // The environments of an inherited staging cache are gone by now, so use
        // the patterns that were captured when the cache was built.
        if let Some(staging) = &output.staging_library_name_map {
            let staging = staging.system_libraries.clone();
            patterns.allow.extend(staging.allow);
            patterns.deny.extend(staging.deny);
        }

        if platform.is_windows() {
            // Always add the system libraries
            patterns
                .allow
                .push("C:/Windows/System32/**/*.dll".to_string());
            patterns.allow = expand_dsolist(&patterns.allow);
            patterns.deny = expand_dsolist(&patterns.deny);
        }

        let build_glob = |pattern: &str| {
            GlobBuilder::new(pattern)
                .case_insensitive(platform.is_windows())
                .build()
        };
        for pattern in &patterns.allow {
            allow_builder.add(build_glob(pattern)?);
        }
        for pattern in &patterns.deny {
            deny_builder.add(build_glob(pattern)?);
        }
    }

    Ok(SystemLibs {
        allow: allow_builder.build()?,
        deny: deny_builder.build()?,
    })
}

pub fn perform_linking_checks(
    output: &Output,
    new_files: &HashSet<PathBuf>,
    tmp_prefix: &Path,
) -> Result<(), LinkingCheckError> {
    let dynamic_linking = &output.recipe.build().dynamic_linking;
    let system_libs = find_system_libs(output)?;

    let prefix_info = PrefixInfo::from_prefix(output.prefix())?;
    let staging_lib_map = output.staging_library_name_map.as_ref();

    let host_dso_packages = host_run_export_dso_packages(output, &prefix_info.package_to_nature);
    tracing::trace!("Host run_export DSO packages: {host_dso_packages:#?}",);

    // Collect run dependency package names so we can verify that libraries
    // linked from the host prefix actually belong to a run dependency.
    let run_dependency_names: HashSet<PackageName> = output
        .finalized_dependencies
        .as_ref()
        .expect("failed to get the finalized dependencies")
        .run
        .depends
        .iter()
        .filter_map(|dep| dep.spec().name.as_exact().cloned())
        .collect();

    // check all DSOs and what they are linking
    let target_platform = output.target_platform();
    let host_prefix = output.prefix();

    // Parallel processing of DSO files
    let package_files: Vec<PackageFile> = new_files
        .par_iter()
        .filter_map(|file| {
            // Parse the DSO to get the list of libraries it links to
            match relink::get_relinker(output.build_configuration.target_platform, file) {
                Ok(relinker) => {
                    let mut file_dsos = Vec::new();

                    let resolved_libraries = relinker.resolve_libraries(tmp_prefix, host_prefix);
                    tracing::debug!(
                        "Resolved libraries for {}: {:#?}",
                        file.display(),
                        resolved_libraries
                    );
                    for (lib, resolved) in &resolved_libraries {
                        // filter out @self on Mach-O platforms (macOS, iOS)
                        if (target_platform.is_osx() || target_platform.is_ios())
                            && lib.to_str() == Some("self")
                        {
                            continue;
                        }

                        let lib = resolved.as_ref().unwrap_or(lib);
                        let Ok(libpath) = lib.strip_prefix(host_prefix) else {
                            continue;
                        };
                        // Look up the package that owns the library path as the
                        // loader sees it (usually a SONAME symlink). If no package
                        // owns that path, fall back to the fully resolved path
                        // (e.g. when a directory in the path is a symlink).
                        let package = prefix_info
                            .path_to_package
                            .get(&libpath.to_path_buf().into())
                            .or_else(|| {
                                let canonical_prefix = dunce::canonicalize(host_prefix).ok()?;
                                let canonical = dunce::canonicalize(lib).ok()?;
                                let canonical = canonical.strip_prefix(&canonical_prefix).ok()?;
                                prefix_info
                                    .path_to_package
                                    .get(&canonical.to_path_buf().into())
                            });
                        if let Some(package) = package
                            && let Some(nature) = prefix_info.package_to_nature.get(package)
                        {
                            // Accept any package that provides shared objects (DSO libraries,
                            // interpreters like python providing python3XX.dll, plugin libraries, etc.)
                            if nature.provides_shared_objects() {
                                file_dsos.push((libpath.to_path_buf(), package.clone()));
                            }
                        }
                    }

                    Some(PackageFile {
                        file: file
                            .clone()
                            .strip_prefix(tmp_prefix)
                            .unwrap_or(file)
                            .to_path_buf(),
                        linked_dsos: file_dsos.into_iter().collect(),
                        shared_libraries: resolved_libraries
                            .into_iter()
                            .map(|(v, res)| res.unwrap_or(v.to_path_buf()))
                            .collect(),
                    })
                }
                Err(RelinkError::UnknownFileFormat) => None,
                Err(e) => {
                    tracing::error!("Failed to get relinker for file {}: {}", file.display(), e);
                    None
                }
            }
        })
        .collect();

    tracing::trace!("Package files: {package_files:#?}");

    let canonical_new_files: HashSet<PathBuf> = new_files
        .iter()
        .filter_map(|file| dunce::canonicalize(file).ok())
        .collect();

    let mut linked_packages = Vec::new();
    for package in package_files.iter() {
        let mut link_info = PackageLinkInfo {
            file: package.file.clone(),
            linked_packages: Vec::new(),
        };
        // If the package that we are linking against does not exist in run
        // dependencies then it is "overlinking".
        for lib in &package.shared_libraries {
            let lib = lib.strip_prefix(host_prefix).unwrap_or(lib);

            // skip @self on Mach-O platforms (macOS, iOS)
            if (target_platform.is_osx() || target_platform.is_ios())
                && lib.to_str() == Some("self")
            {
                continue;
            }

            // Check if the library is provided by a package in the host prefix
            // AND that package is in the run dependencies. If the package is not
            // a run dependency, this is overlinking — we fall through to the
            // overlinking detection below.
            if let Some(providing_package) = package.linked_dsos.get(lib) {
                if run_dependency_names.contains(providing_package) {
                    link_info.linked_packages.push(LinkedPackage {
                        name: lib.to_path_buf(),
                        link_origin: LinkOrigin::ForeignPackage(
                            providing_package.as_normalized().to_string(),
                        ),
                    });
                    continue;
                }
                tracing::debug!(
                    "Library {lib:?} is provided by host package '{}' which is not in run dependencies",
                    providing_package.as_normalized()
                );
            }

            // Fallback: if the library couldn't be resolved on disk (e.g. from
            // a staging cache whose host deps are not installed), try to match
            // it by filename against the cached library name map.
            if let Some(lib_map) = staging_lib_map
                && let Some(providing_package) = lib_map.find_package(lib)
                && run_dependency_names.contains(&providing_package)
            {
                tracing::debug!(
                    "Library {lib:?} matched to '{}' via staging library name map",
                    providing_package.as_normalized()
                );
                link_info.linked_packages.push(LinkedPackage {
                    name: lib.to_path_buf(),
                    link_origin: LinkOrigin::ForeignPackage(
                        providing_package.as_normalized().to_string(),
                    ),
                });
                continue;
            }

            // Check if the library is one of the system libraries (i.e. comes from sysroot).
            if system_libs.allow.is_match(lib) && !system_libs.deny.is_match(lib) {
                link_info.linked_packages.push(LinkedPackage {
                    name: lib.to_path_buf(),
                    link_origin: LinkOrigin::System,
                });
                continue;
            }

            // Check if the package itself has the shared library. `new_files`
            // holds only regular files, while `lib` is usually the SONAME
            // symlink (e.g. `lib/libfoo.so.1` -> `libfoo.so.1.2.3`), so also
            // accept a symlink in the package whose target is one of them.
            if new_files.iter().any(|file| file.ends_with(lib))
                || dunce::canonicalize(tmp_prefix.join(lib))
                    .is_ok_and(|target| canonical_new_files.contains(&target))
            {
                link_info.linked_packages.push(LinkedPackage {
                    name: lib.to_path_buf(),
                    link_origin: LinkOrigin::PackageItself,
                });
                continue;
            }

            // Check if we allow overlinking.
            if dynamic_linking.missing_dso_allowlist.is_match(lib) {
                tracing::info!(
                    "{lib:?} is missing in run dependencies for {:?}, \
                    yet it is included in the allow list. Skipping...",
                    package.file
                );
            // Error on overlinking.
            } else if dynamic_linking.overlinking_behavior == LinkingCheckBehavior::Error {
                link_info.linked_packages.push(LinkedPackage {
                    name: lib.to_path_buf(),
                    link_origin: LinkOrigin::NotFound,
                });
                linked_packages.push(link_info);
                linked_packages.iter().for_each(|linked_package| {
                    tracing::info!("\n{linked_package}");
                });

                return Err(LinkingCheckError::Overlinking {
                    package: lib.to_path_buf(),
                    file: package.file.clone(),
                });
            } else {
                let warn_str = format!("Overlinking against {lib:?} for {:?}", package.file);
                tracing::warn!(warn_str);
                output.record_warning(&warn_str);
            }

            link_info.linked_packages.push(LinkedPackage {
                name: lib.to_path_buf(),
                link_origin: LinkOrigin::NotFound,
            });
        }
        linked_packages.push(link_info);
    }

    linked_packages.iter().for_each(|linked_package| {
        tracing::info!("{linked_package}");
    });

    // If there are any host packages with DSOs that we didn't link against,
    // it is "overdepending".
    for host_package in host_dso_packages.iter() {
        if !package_files
            .iter()
            .map(|package| {
                package
                    .linked_dsos
                    .values()
                    .map(|v| v.as_source().to_string())
                    .collect::<Vec<String>>()
            })
            .any(|libraries| libraries.contains(host_package))
        {
            if dynamic_linking.overdepending_behavior == LinkingCheckBehavior::Error {
                return Err(LinkingCheckError::Overdepending {
                    package: PathBuf::from(host_package),
                });
            }
            tracing::warn!("Overdepending against {host_package}");
            output.record_warning(&format!("Overdepending against {host_package}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::post_process::package_nature::LibraryNameMap;
    use fs_err;

    #[test]
    fn test_extract_tbd_install_names() {
        let test_sysroot = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data/tbd_files");

        let install_names = extract_tbd_install_names(&test_sysroot);

        // Should extract install names from both .tbd files
        assert!(
            install_names.contains(&"/usr/lib/libSystem.B.dylib".to_string()),
            "Should contain libSystem.B.dylib, got: {:?}",
            install_names
        );
        assert!(
            install_names.contains(&"/usr/lib/libz.1.dylib".to_string()),
            "Should contain libz.1.dylib, got: {:?}",
            install_names
        );
    }

    #[test]
    fn test_load_dsolists_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/KERNEL32.dll", "C:/Windows/System32/USER32.dll"],
            "deny": ["C:/Windows/System32/ucrtbased.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let (allow, deny) = load_dsolists(tmp.path(), &Subdir::Win64)
            .unwrap()
            .expect("should find matching dsolist files");
        assert_eq!(
            allow,
            vec![
                "C:/Windows/System32/KERNEL32.dll",
                "C:/Windows/System32/USER32.dll"
            ]
        );
        assert_eq!(deny, vec!["C:/Windows/System32/ucrtbased.dll"]);
    }

    #[test]
    fn test_load_dsolists_wrong_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "linux-64",
            "allow": ["**/libc.so.6"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        // File exists but targets a different subdir → no match
        assert!(
            load_dsolists(tmp.path(), &Subdir::Win64).unwrap().is_none(),
            "should return None when no files match the subdir"
        );
    }

    #[test]
    fn test_load_dsolists_invalid_version_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 99,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/KERNEL32.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = load_dsolists(tmp.path(), &Subdir::Win64);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("Unsupported dsolist version 99"), "got: {err}");
    }

    #[test]
    fn test_load_dsolists_no_directory() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(
            load_dsolists(tmp.path(), &Subdir::Win64).unwrap().is_none(),
            "should return None when directory does not exist"
        );
    }

    #[test]
    fn test_load_dsolists_multiple_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json1 = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/KERNEL32.dll"]
        });
        let json2 = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/USER32.dll"],
            "deny": ["**/ucrtbased.dll"]
        });
        fs_err::write(dsolists_dir.join("a.json"), json1.to_string()).unwrap();
        fs_err::write(dsolists_dir.join("b.json"), json2.to_string()).unwrap();

        let (allow, deny) = load_dsolists(tmp.path(), &Subdir::Win64)
            .unwrap()
            .expect("should find matching dsolist files");
        assert!(allow.contains(&"C:/Windows/System32/KERNEL32.dll".to_string()));
        assert!(allow.contains(&"C:/Windows/System32/USER32.dll".to_string()));
        assert_eq!(deny, vec!["**/ucrtbased.dll"]);
    }

    #[test]
    fn test_load_dsolists_rejects_backslashes() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:\\Windows\\System32\\KERNEL32.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = load_dsolists(tmp.path(), &Subdir::Win64);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("backslashes"), "got: {err}");
    }

    #[test]
    fn test_load_dsolists_rejects_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["relative/path/KERNEL32.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = load_dsolists(tmp.path(), &Subdir::Win64);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("not an absolute path"), "got: {err}");
    }

    #[test]
    fn test_load_dsolists_accepts_glob_star_patterns() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["**/R.dll", "C:/Windows/System32/*.dll"],
            "deny": ["**/ucrtbased.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let (allow, deny) = load_dsolists(tmp.path(), &Subdir::Win64)
            .unwrap()
            .expect("should find matching dsolist files");
        assert_eq!(allow, vec!["**/R.dll", "C:/Windows/System32/*.dll"]);
        assert_eq!(deny, vec!["**/ucrtbased.dll"]);
    }

    #[test]
    fn test_validate_dsolist_pattern() {
        let file = Path::new("test.json");

        // Valid patterns
        assert!(validate_dsolist_pattern("C:/Windows/System32/*.dll", file).is_ok());
        assert!(validate_dsolist_pattern("D:/some/path/lib.dll", file).is_ok());
        assert!(validate_dsolist_pattern("**/R.dll", file).is_ok());

        // Invalid: backslashes
        assert!(validate_dsolist_pattern("C:\\Windows\\System32\\foo.dll", file).is_err());

        // Invalid: Unix absolute paths
        assert!(validate_dsolist_pattern("/usr/lib/libc.so.6", file).is_err());

        // Invalid: relative path
        assert!(validate_dsolist_pattern("relative/foo.dll", file).is_err());
        assert!(validate_dsolist_pattern("foo.dll", file).is_err());

        // Invalid: bare glob without **
        assert!(validate_dsolist_pattern("*.dll", file).is_err());
    }

    #[test]
    fn test_expand_dsolist_wildcard_passthrough() {
        let patterns = vec!["*.dll".to_string(), "**/foo.dll".to_string()];
        let expanded = expand_dsolist(&patterns);
        assert_eq!(expanded, vec!["*.dll", "**/foo.dll"]);
    }

    #[test]
    fn test_expand_dsolist_absolute_path_conversion() {
        let patterns = vec![
            "C:/Windows/System32/KERNEL32.dll".to_string(),
            "/usr/lib/libc.so.6".to_string(),
        ];
        let expanded = expand_dsolist(&patterns);
        assert_eq!(expanded, vec!["**/KERNEL32.dll", "**/libc.so.6"]);
    }

    #[test]
    fn test_expand_dsolist_mixed() {
        let patterns = vec![
            "*.dll".to_string(),
            "C:/Windows/System32/ucrtbased.dll".to_string(),
        ];
        let expanded = expand_dsolist(&patterns);
        assert_eq!(expanded, vec!["*.dll", "**/ucrtbased.dll"]);
    }

    #[test]
    fn test_expand_dsolist_glob_in_middle_kept_as_is() {
        // Patterns with wildcards anywhere (not just at the start) should be
        // kept as-is to avoid turning "C:/Windows/System32/**/*.dll" into
        // the overly broad "**/*.dll".
        let patterns = vec![
            "C:/Windows/System32/**/*.dll".to_string(),
            "/usr/lib/x86_64-linux-gnu/lib?.so".to_string(),
            "/opt/[ab]/lib.so".to_string(),
        ];
        let expanded = expand_dsolist(&patterns);
        assert_eq!(
            expanded,
            vec![
                "C:/Windows/System32/**/*.dll",
                "/usr/lib/x86_64-linux-gnu/lib?.so",
                "/opt/[ab]/lib.so",
            ]
        );
    }

    #[test]
    fn test_validate_dsolist_files_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/*.dll", "**/R.dll"],
            "deny": ["**/ucrtbased.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        assert!(validate_dsolist_files(tmp.path()).is_ok());
    }

    #[test]
    fn test_validate_dsolist_files_no_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(validate_dsolist_files(tmp.path()).is_ok());
    }

    #[test]
    fn test_validate_dsolist_files_rejects_invalid_version() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 2,
            "subdir": "win-64",
            "allow": ["C:/Windows/System32/*.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = validate_dsolist_files(tmp.path());
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Unsupported dsolist version 2")
        );
    }

    #[test]
    fn test_validate_dsolist_files_rejects_backslashes() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["C:\\Windows\\System32\\foo.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = validate_dsolist_files(tmp.path());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("backslashes"));
    }

    #[test]
    fn test_validate_dsolist_files_rejects_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        let json = serde_json::json!({
            "version": 1,
            "subdir": "win-64",
            "allow": ["relative/KERNEL32.dll"]
        });
        fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();

        let result = validate_dsolist_files(tmp.path());
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("not an absolute path")
        );
    }

    #[test]
    fn test_validate_dsolist_files_rejects_invalid_json() {
        let tmp = tempfile::tempdir().unwrap();
        let dsolists_dir = tmp.path().join("etc/conda-build/dsolists.d");
        fs_err::create_dir_all(&dsolists_dir).unwrap();

        fs_err::write(dsolists_dir.join("bad.json"), "not valid json").unwrap();

        let result = validate_dsolist_files(tmp.path());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Failed to parse"));
    }

    /// Write the conda-meta record of a sysroot package into `prefix` and return
    /// build dependencies that contain the package.
    fn install_sysroot(prefix: &Path) -> ResolvedDependencies {
        let record = serde_json::json!({
            "name": "sysroot_linux-64",
            "version": "2.28",
            "build": "h4ee821c_9",
            "build_number": 9,
            "subdir": "noarch",
            "fn": "sysroot_linux-64-2.28-h4ee821c_9.conda",
            "url": "https://conda.anaconda.org/conda-forge/noarch/sysroot_linux-64-2.28-h4ee821c_9.conda",
            "channel": "https://conda.anaconda.org/conda-forge",
            "files": [
                "x86_64-conda-linux-gnu/sysroot/lib64/libc.so.6",
                "x86_64-conda-linux-gnu/sysroot/usr/lib64/libc.so.6",
                "x86_64-conda-linux-gnu/sysroot/usr/lib64/libm.so",
                "x86_64-conda-linux-gnu/sysroot/usr/include/stdio.h"
            ],
        });
        let conda_meta = prefix.join("conda-meta");
        fs_err::create_dir_all(&conda_meta).unwrap();
        fs_err::write(
            conda_meta.join("sysroot_linux-64-2.28-h4ee821c_9.json"),
            record.to_string(),
        )
        .unwrap();
        serde_json::from_value(serde_json::json!({ "specs": [], "resolved": [record] })).unwrap()
    }

    #[test]
    fn test_system_library_patterns_from_sysroot() {
        let build = tempfile::tempdir().unwrap();
        let host = tempfile::tempdir().unwrap();
        let deps = install_sysroot(build.path());
        let patterns = |deps, platform| {
            SystemLibraryPatterns::from_environments(deps, build.path(), host.path(), platform)
        };

        let linux = patterns(Some(&deps), Subdir::Linux64).unwrap();
        assert_eq!(linux.allow, vec!["libc.so.6", "libm.so"]);
        assert!(linux.deny.is_empty());

        // No sysroot for this platform, or no build dependencies at all.
        for (deps, platform) in [
            (Some(&deps), Subdir::LinuxAarch64),
            (Some(&deps), Subdir::Osx64),
            (None, Subdir::Linux64),
        ] {
            assert_eq!(
                patterns(deps, platform).unwrap(),
                SystemLibraryPatterns::default()
            );
        }

        // A resolved sysroot without its conda-meta record is an error.
        fs_err::remove_dir_all(build.path().join("conda-meta")).unwrap();
        assert!(matches!(
            patterns(Some(&deps), Subdir::Linux64),
            Err(LinkingCheckError::Io(_))
        ));
    }

    #[test]
    fn test_system_library_patterns_from_dsolists() {
        let build = tempfile::tempdir().unwrap();
        let host = tempfile::tempdir().unwrap();
        for (prefix, allow, deny) in [
            (&build, "**/vcruntime140.dll", "**/ucrtbased.dll"),
            (&host, "**/opengl32.dll", "**/msvcp140d.dll"),
        ] {
            let dsolists_dir = prefix.path().join("etc/conda-build/dsolists.d");
            fs_err::create_dir_all(&dsolists_dir).unwrap();
            let json = serde_json::json!({
                "version": 1, "subdir": "win-64", "allow": [allow], "deny": [deny]
            });
            fs_err::write(dsolists_dir.join("test.json"), json.to_string()).unwrap();
        }

        let patterns = SystemLibraryPatterns::from_environments(
            None,
            build.path(),
            host.path(),
            Subdir::Win64,
        )
        .unwrap();
        assert_eq!(
            patterns.allow,
            vec!["**/vcruntime140.dll", "**/opengl32.dll"]
        );
        assert_eq!(patterns.deny, vec!["**/ucrtbased.dll", "**/msvcp140d.dll"]);
    }

    /// The environments of the staging cache are not installed anymore, only the
    /// patterns that were captured when it was built are left.
    #[test]
    fn test_find_system_libs_includes_staging_patterns() {
        let mut output: Output = serde_yaml::from_str(include_str!(
            "../../../../test-data/rendered_recipes/rich_recipe.yaml"
        ))
        .unwrap();
        let mut system_libs = |platform, allow: &str, deny: &[&str]| {
            output.build_configuration.target_platform = platform;
            output.staging_library_name_map = Some(LibraryNameMap {
                system_libraries: SystemLibraryPatterns {
                    allow: vec![allow.to_string()],
                    deny: deny.iter().map(|p| p.to_string()).collect(),
                },
                ..Default::default()
            });
            find_system_libs(&output).unwrap()
        };

        let linux = system_libs(Subdir::Linux64, "libc.so.6", &[]);
        assert!(linux.allow.is_match("libc.so.6"));
        assert!(!linux.allow.is_match("libz.so.1"));

        let windows = system_libs(
            Subdir::Win64,
            "C:/Windows/System32/VCRUNTIME140.dll",
            &["C:/Windows/System32/ucrtbased.dll"],
        );
        assert!(windows.allow.is_match("lib/vcruntime140.dll"));
        assert!(windows.allow.is_match("C:/Windows/System32/kernel32.dll"));
        assert!(windows.deny.is_match("C:/Windows/System32/UCRTBASED.dll"));
    }

    #[test]
    fn test_library_name_map_without_system_libraries() {
        // Written by a version that did not capture the system libraries.
        let map: LibraryNameMap =
            serde_json::from_str(r#"{"library_to_package": {"libz.so.1": "libzlib"}}"#).unwrap();
        assert!(map.find_package(Path::new("libz.so.1")).is_some());
        assert_eq!(map.system_libraries, SystemLibraryPatterns::default());
    }
}
