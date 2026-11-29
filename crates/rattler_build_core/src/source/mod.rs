//! Module for fetching sources and applying patches
use std::{
    ffi::OsStr,
    path::{Path, PathBuf, StripPrefixError},
};
use tracing::Instrument;

use crate::{
    system_tools::ToolError,
    tool_configuration,
    types::{Directories, Output},
};

use fs_err as fs;
use rattler_build_recipe::stage1::{GlobVec, Source, source::GitRev};
use rattler_build_source_cache::{Checksum, cache::is_tarball};
use rattler_build_source_cache::{
    GitSource as CacheGitSource, Source as CacheSource, UrlSource as CacheUrlSource,
};
use serde::{Deserialize, Serialize};

use crate::system_tools::SystemTools;
pub mod copy_dir;
pub mod create_patch;
pub mod patch;

#[allow(missing_docs)]
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("IO Error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Url does not point to a file: {0}")]
    UrlNotFile(url::Url),

    #[error("WalkDir Error: {0}")]
    WalkDir(#[from] walkdir::Error),

    #[error("FileSystem error: '{0}'")]
    FileSystemError(std::io::Error),

    #[error("StripPrefixError Error: {0}")]
    StripPrefixError(#[from] StripPrefixError),

    #[error("{kind} checksum validation failed\n  expected: {expected}\n  actual:   {actual}")]
    ValidationFailed {
        expected: String,
        actual: String,
        kind: String,
    },

    #[error("File not found: {0}")]
    FileNotFound(PathBuf),

    #[error("Could not find `patch` executable")]
    PatchExeNotFound,

    #[error("Patch file not found: {0}")]
    PatchNotFound(PathBuf),

    #[error("Patch application error: {0}")]
    PatchApplyError(#[from] flickzeug::ApplyError),

    #[error("Failed to parse patch: {0}")]
    PatchParseFailed(PathBuf),

    #[error("Failed to apply patch: {0}")]
    PatchFailed(String),

    #[error("{0}")]
    UnknownError(String),

    #[error("{0}")]
    UnknownErrorStr(&'static str),

    #[error("Could not walk dir")]
    IgnoreError(#[from] ignore::Error),

    #[error("Failed to parse glob pattern")]
    Glob(#[from] globset::Error),

    #[error("No checksum found for url: {0}")]
    NoChecksum(String),

    #[error("Failed to find git executable: {0}")]
    GitNotFound(#[from] ToolError),
}

/// Copies content from a cache result to the destination directory
fn copy_from_cache(
    cache_path: &Path,
    dest_dir: &Path,
    file_name: Option<&str>,
    filter: &GlobVec,
    tool_config: &tool_configuration::Configuration,
) -> Result<(), SourceError> {
    if cache_path.is_dir() {
        tracing::info!(
            "Copying source from cache: {} to {}",
            cache_path.display(),
            dest_dir.display()
        );
        tool_config.fancy_log_handler.wrap_in_progress(
            "copying source into isolated environment",
            || {
                copy_dir::CopyDir::new(cache_path, dest_dir)
                    .use_gitignore(false)
                    .with_globvec(filter)
                    .run()
            },
        )?;
    } else {
        let file_name = file_name.ok_or_else(|| {
            SourceError::UnknownError("Missing file name for file copy".to_string())
        })?;
        let target = dest_dir.join(file_name);
        tracing::info!(
            "Copying source from cache: {} to {}",
            cache_path.display(),
            target.display()
        );
        fs::copy(cache_path, &target)?;
    }
    Ok(())
}

/// Computes the destination directory from an optional target directory
fn compute_dest_dir(work_dir: &Path, target_directory: Option<&PathBuf>) -> PathBuf {
    if let Some(target_directory) = target_directory {
        work_dir.join(target_directory)
    } else {
        work_dir.to_path_buf()
    }
}

/// Convert a stage1 GitSource to a cache GitSource
pub(crate) fn convert_git_source(
    git_src: &rattler_build_recipe::stage1::source::GitSource,
    recipe_dir: &Path,
) -> Result<CacheGitSource, SourceError> {
    use rattler_build_recipe::stage1::source::{GitRev, GitUrl};
    use rattler_git::git::GitReference as RattlerGitReference;

    // Convert GitUrl to url::Url
    let url = match &git_src.url {
        GitUrl::Url(url) => url.clone(),
        GitUrl::Ssh(ssh) => {
            // For SSH URLs, we need to keep them as-is
            url::Url::parse(&format!("ssh://{}", ssh))
                .or_else(|_| url::Url::parse(ssh))
                .map_err(|e| {
                    SourceError::UnknownError(format!("Invalid SSH URL '{}': {}", ssh, e))
                })?
        }
        GitUrl::Path(path) => {
            let abs_path = if path.is_absolute() {
                path.clone()
            } else {
                recipe_dir.join(path)
            };
            url::Url::from_file_path(&abs_path).map_err(|_| {
                SourceError::UnknownError(format!("Invalid file path: {}", path.display()))
            })?
        }
    };

    // Convert GitRev to RattlerGitReference
    let reference = match &git_src.rev {
        GitRev::Branch(branch) => RattlerGitReference::Branch(branch.clone()),
        GitRev::Tag(tag) => RattlerGitReference::Tag(tag.clone()),
        GitRev::Commit(commit) => RattlerGitReference::BranchOrTagOrCommit(commit.clone()),
        GitRev::Head => RattlerGitReference::DefaultBranch,
    };

    Ok(CacheGitSource::with_expected_commit(
        url,
        reference,
        git_src.depth,
        git_src.lfs,
        git_src.submodules,
        git_src.expected_commit.clone(),
    ))
}

/// Convert a stage1 UrlSource to a cache UrlSource
pub(crate) fn convert_url_source(
    url_src: &rattler_build_recipe::stage1::source::UrlSource,
) -> Result<CacheUrlSource, SourceError> {
    use rattler_build_source_cache::{AttestationVerification, Checksum, IdentityCheck};

    // Collect all checksums so both SHA256 and MD5 are validated
    let mut checksums = Vec::new();
    if let Some(sha256) = &url_src.sha256 {
        checksums.push(Checksum::Sha256(sha256.to_vec()));
    }
    if let Some(md5) = &url_src.md5 {
        checksums.push(Checksum::Md5(md5.to_vec()));
    }

    let attestations = url_src.attestations.iter().map(|config| {
        let identity_checks = config
            .publishers
            .iter()
            .map(|pub_info| {
                let (identity, issuer) = pub_info.to_identity_and_issuer();
                IdentityCheck {
                    identity,
                    issuer,
                    ref_constraint: pub_info.ref_constraint.clone(),
                    repository_id: pub_info.repository_id.clone(),
                    owner_id: pub_info.owner_id.clone(),
                    environment: pub_info.environment.clone(),
                }
            })
            .collect();
        AttestationVerification {
            bundle_url: config.bundle_url.clone(),
            identity_checks,
        }
    });

    Ok(CacheUrlSource {
        urls: url_src.url.clone(),
        checksums,
        file_name: url_src.file_name.clone(),
        attestations: attestations.collect(),
    })
}

/// The URL source with the repository and owner IDs that verification
/// observed filled into every publisher that did not pin them, so the rendered
/// recipe records exactly which repository the source was attested by, and
/// with the digest of the bundle that satisfied each publisher.
fn with_attested_ids(
    url_src: &rattler_build_recipe::stage1::source::UrlSource,
    attested_ids: &[Vec<rattler_build_source_cache::AttestedIds>],
) -> rattler_build_recipe::stage1::source::UrlSource {
    let mut url_src = url_src.clone();
    for (attestation, attested_ids) in url_src.attestations.iter_mut().zip(attested_ids) {
        for (publisher, ids) in attestation.publishers.iter_mut().zip(attested_ids) {
            if publisher.repository_id.is_none() {
                publisher.repository_id = ids.repository_id.clone();
            }
            if publisher.owner_id.is_none() {
                publisher.owner_id = ids.owner_id.clone();
            }
            publisher.bundle_sha256 = ids.bundle_sha256.clone();
        }
    }
    url_src
}

/// Convert a stage1 PathSource checksums to cache Checksums
fn convert_path_checksums(
    path_src: &rattler_build_recipe::stage1::source::PathSource,
) -> Vec<Checksum> {
    let mut checksums = Vec::new();
    if let Some(sha256) = &path_src.sha256 {
        checksums.push(Checksum::Sha256(sha256.to_vec()));
    }
    if let Some(md5) = &path_src.md5 {
        checksums.push(Checksum::Md5(md5.to_vec()));
    }
    checksums
}

/// Result of fetching a single source
struct FetchResult {
    /// The rendered source (potentially with updated metadata like git commit)
    rendered_source: Source,
    /// For URL sources that were extracted, the relative path to the extracted directory
    extracted_path: Option<PathBuf>,
}

/// Fetch a single source and return the rendered source and extracted path
async fn fetch_source(
    source: &Source,
    source_cache: &rattler_build_source_cache::SourceCache,
    directories: &Directories,
    cache_src: &Path,
    tool_configuration: &tool_configuration::Configuration,
    apply_patch: impl Fn(&Path, &Path) -> Result<(), SourceError>,
) -> Result<FetchResult, SourceError> {
    let work_dir = &directories.work_dir;
    let recipe_dir = &directories.recipe_dir;
    let build_dir = &directories.build_dir;

    match source {
        Source::Git(git_src) => {
            tracing::info!("Fetching source from git repo: {}", git_src.url);

            let cache_git_source = convert_git_source(git_src, recipe_dir)?;

            let result = source_cache
                .get_source(&CacheSource::Git(cache_git_source))
                .await
                .map_err(|e| SourceError::UnknownError(e.to_string()))?;

            let dest_dir = compute_dest_dir(work_dir, git_src.target_directory.as_ref());
            fs::create_dir_all(&dest_dir)?;

            tool_configuration.fancy_log_handler.wrap_in_progress(
                "copying source into isolated environment",
                || {
                    copy_dir::CopyDir::new(&result.path, &dest_dir)
                        .use_gitignore(false)
                        .with_globvec(&git_src.filter)
                        .run()
                },
            )?;

            patch::apply_patches(
                &git_src.patches,
                &dest_dir,
                recipe_dir,
                work_dir,
                build_dir,
                apply_patch,
            )?;

            let updated_src = if let Some(commit_sha) = result.git_commit {
                let mut updated_git_src = git_src.clone();
                updated_git_src.rev = GitRev::Commit(commit_sha);
                Source::Git(updated_git_src)
            } else {
                source.clone()
            };

            Ok(FetchResult {
                rendered_source: updated_src,
                extracted_path: None,
            })
        }
        Source::Url(url_src) => {
            let first_url = url_src
                .url
                .first()
                .expect("we should have at least one URL");
            tracing::info!("Fetching source from url: {}", first_url);

            let cache_url_source = convert_url_source(url_src)?;

            let result = source_cache
                .get_source(&CacheSource::Url(cache_url_source))
                .await
                .map_err(|e| SourceError::UnknownError(e.to_string()))?;

            let dest_dir = compute_dest_dir(work_dir, url_src.target_directory.as_ref());
            fs::create_dir_all(&dest_dir)?;

            let extracted_path = if result.path.is_dir() {
                copy_from_cache(
                    &result.path,
                    &dest_dir,
                    None,
                    &url_src.filter,
                    tool_configuration,
                )?;

                // Track the extracted path for create-patch functionality
                result
                    .path
                    .strip_prefix(cache_src)
                    .ok()
                    .map(|p| p.to_path_buf())
            } else {
                let file_name_from_url = first_url
                    .path_segments()
                    .and_then(|mut segments| segments.next_back().map(|last| last.to_string()))
                    .ok_or_else(|| SourceError::UrlNotFile(first_url.clone()))?;

                let file_name = url_src.file_name.clone().unwrap_or(file_name_from_url);
                copy_from_cache(
                    &result.path,
                    &dest_dir,
                    Some(&file_name),
                    &url_src.filter,
                    tool_configuration,
                )?;
                None
            };

            patch::apply_patches(
                &url_src.patches,
                &dest_dir,
                recipe_dir,
                work_dir,
                build_dir,
                apply_patch,
            )?;

            Ok(FetchResult {
                rendered_source: Source::Url(with_attested_ids(url_src, &result.attested_ids)),
                extracted_path,
            })
        }
        Source::Path(path_src) => {
            let rel_src_path = &path_src.path;
            tracing::debug!("Processing source path '{}'", rel_src_path.display());
            let src_path = fs::canonicalize(recipe_dir.join(rel_src_path))?;
            tracing::info!("Fetching source from path: {}", src_path.display());

            if !src_path.exists() {
                return Err(SourceError::FileNotFound(src_path));
            }

            let dest_dir = compute_dest_dir(work_dir, path_src.target_directory.as_ref());
            fs::create_dir_all(&dest_dir)?;

            if src_path.is_dir() {
                let copy_result = tool_configuration.fancy_log_handler.wrap_in_progress(
                    "copying source into isolated environment",
                    || {
                        copy_dir::CopyDir::new(&src_path, &dest_dir)
                            .use_gitignore(path_src.use_gitignore)
                            .with_globvec(&path_src.filter)
                            .run()
                    },
                )?;
                tracing::info!(
                    "Copied {} files into isolated environment",
                    copy_result.copied_paths().len()
                );
            } else {
                let file_name_from_path = src_path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string());

                // Determine the file name, converting PathBuf to String if needed
                let file_name_string = if let Some(ref fname) = path_src.file_name {
                    fname.to_string_lossy().to_string()
                } else {
                    file_name_from_path
                        .ok_or_else(|| SourceError::FileNotFound(src_path.clone()))?
                };

                let should_extract = path_src.file_name.is_none()
                    && (is_tarball(&file_name_string)
                        || src_path.extension() == Some(OsStr::new("zip"))
                        || src_path.extension() == Some(OsStr::new("7z")));

                if should_extract {
                    let file_url = url::Url::from_file_path(&src_path).unwrap();
                    let temp_url_source = rattler_build_recipe::stage1::source::UrlSource {
                        url: vec![file_url],
                        md5: path_src.md5,
                        sha256: path_src.sha256,
                        patches: path_src.patches.clone(),
                        file_name: None,
                        target_directory: path_src.target_directory.clone(),
                        attestations: Vec::new(),
                        filter: path_src.filter.clone(),
                    };

                    let cache_url_source = convert_url_source(&temp_url_source)?;
                    let result = source_cache
                        .get_source(&CacheSource::Url(cache_url_source))
                        .await
                        .map_err(|e| SourceError::UnknownError(e.to_string()))?;

                    copy_from_cache(
                        &result.path,
                        &dest_dir,
                        Some(&file_name_string),
                        &temp_url_source.filter,
                        tool_configuration,
                    )?;
                } else {
                    let dest = dest_dir.join(&file_name_string);
                    tracing::info!(
                        "Copying source from path: {} to {}",
                        src_path.display(),
                        dest.display()
                    );

                    for checksum in convert_path_checksums(path_src) {
                        if let Err(mismatch) = checksum.validate(&src_path) {
                            return Err(SourceError::ValidationFailed {
                                expected: mismatch.expected,
                                actual: mismatch.actual,
                                kind: mismatch.kind.to_string(),
                            });
                        }
                    }

                    fs::copy(&src_path, dest)?;
                }
            }

            patch::apply_patches(
                &path_src.patches,
                &dest_dir,
                recipe_dir,
                work_dir,
                build_dir,
                apply_patch,
            )?;

            Ok(FetchResult {
                rendered_source: source.clone(),
                extracted_path: None,
            })
        }
    }
}

/// Fetches all sources in a list of sources and applies specified patches
pub async fn fetch_sources(
    sources: &[Source],
    directories: &Directories,
    _system_tools: &SystemTools, // Not needed with new cache
    tool_configuration: &tool_configuration::Configuration,
    apply_patch: impl Fn(&Path, &Path) -> Result<(), SourceError> + Copy,
) -> Result<Vec<Source>, SourceError> {
    use rattler_build_source_cache::SourceCacheBuilder;

    if sources.is_empty() {
        tracing::info!("No sources to fetch");
        return Ok(Vec::new());
    }

    // Figure out the directories we need
    let work_dir = &directories.work_dir;
    let cache_src = directories.output_dir.join("src_cache");

    // Create the source cache using the client from tool_configuration
    let mut source_cache = SourceCacheBuilder::new()
        .cache_dir(&cache_src)
        .client(tool_configuration.client.clone());
    if let Some(dir) = &tool_configuration.attestation_bundles {
        source_cache = source_cache.attestation_bundles(dir);
    }
    let source_cache = source_cache
        .build()
        .await
        .map_err(|e| SourceError::UnknownError(e.to_string()))?;

    let mut rendered_sources = Vec::new();
    let mut extracted_paths = std::collections::HashMap::new();

    for (source_idx, src) in sources.iter().enumerate() {
        let result = fetch_source(
            src,
            &source_cache,
            directories,
            &cache_src,
            tool_configuration,
            apply_patch,
        )
        .await?;

        rendered_sources.push(result.rendered_source);
        if let Some(path) = result.extracted_path {
            extracted_paths.insert(source_idx, path);
        }
    }

    // add a hidden JSON file with the source information (for compatibility)
    let source_info = SourceInformation {
        recipe_path: directories.recipe_path.clone(),
        source_cache: cache_src,
        sources: rendered_sources.clone(),
        extracted_paths,
    };
    let source_info_path = work_dir.join(".source_info.json");
    fs::write(
        &source_info_path,
        serde_json::to_string(&source_info).expect("should serialize"),
    )?;

    Ok(rendered_sources)
}

/// Represents the source information for a recipe, including the path to the recipe and the sources used
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInformation {
    /// The path to the recipe file
    pub recipe_path: PathBuf,

    /// Path to the source cache directory
    pub source_cache: PathBuf,

    /// The sources used in the recipe
    pub sources: Vec<Source>,

    /// Mapping from source index to extracted directory path (for URL sources that were extracted)
    /// This is optional for backward compatibility
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub extracted_paths: std::collections::HashMap<usize, PathBuf>,
}

impl Output {
    /// Fetches the sources for the given output and returns a new output with the finalized sources attached
    pub async fn fetch_sources(
        self,
        tool_configuration: &tool_configuration::Configuration,
        apply_patch: impl Fn(&Path, &Path) -> Result<(), SourceError> + Copy,
    ) -> Result<Self, SourceError> {
        let span = tracing::info_span!("Fetching source code");
        async {
            let rendered_sources = fetch_sources(
                &self.recipe.source,
                // self.finalized_sources
                //     .as_deref()
                //     .unwrap_or(self.recipe.source),
                &self.build_configuration.directories,
                &self.system_tools,
                tool_configuration,
                apply_patch,
            )
            .await?;

            Ok(Output {
                finalized_sources: Some(rendered_sources),
                ..self
            })
        }
        .instrument(span)
        .await
    }
}
