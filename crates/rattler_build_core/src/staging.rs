//! Staging cache support for multi-output recipes
//!
//! This module handles building and caching staging outputs in multi-output recipes.
//! Staging outputs are built once and cached, then package outputs can inherit from them
//! to avoid redundant rebuilds of common dependencies.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tracing::Instrument;

use fs_err as fs;
use miette::{Context, IntoDiagnostic};
use rattler_build_jinja::Variable;
use rattler_build_recipe::stage1::{InheritsFrom, StagingCache};
use rattler_build_script::{ExecutionContext, RuntimeEnv};
use rattler_build_types::NormalizedKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    env_vars,
    metadata::{Output, build_reindexed_channels},
    packaging::Files,
    post_process::{
        checks::SystemLibraryPatterns,
        package_nature::{LibraryNameMap, PrefixInfo},
    },
    render::resolved_dependencies::{
        FinalizedDependencies, RunExportsDownload, install_environments, resolve_dependencies,
    },
    script::prepare_build_plan_execution_args,
    source::{copy_dir::CopyDir, fetch_sources},
    utils::remove_dir_all_force,
};

/// Error type for staging cache operations
#[derive(Debug, thiserror::Error)]
pub enum StagingError {
    /// Error serializing staging cache metadata
    #[error("Error serializing staging cache: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Error during I/O operations
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Staging cache not found
    #[error("Staging cache '{0}' not found")]
    CacheNotFound(String),

    /// Invalid staging cache reference
    #[error("Invalid staging cache reference: {0}")]
    InvalidReference(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StagingCacheState {
    Built,
    Restored,
}

type StagingCacheResult = (
    FinalizedDependencies,
    Vec<rattler_build_recipe::stage1::Source>,
    LibraryNameMap,
);

/// Metadata for a built staging cache
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagingCacheMetadata {
    /// The name of the staging cache
    pub name: String,

    /// The finalized dependencies that were used to build the cache
    pub finalized_dependencies: FinalizedDependencies,

    /// The finalized sources (with exact git hashes, etc.)
    pub finalized_sources: Vec<rattler_build_recipe::stage1::Source>,

    /// The files that were produced in the prefix
    pub prefix_files: Vec<PathBuf>,

    /// The files from the work directory that are included in the cache
    pub work_dir_files: Vec<PathBuf>,

    /// The prefix path that was used at build time
    pub prefix: PathBuf,

    /// The variant configuration that was used
    pub variant: BTreeMap<NormalizedKey, Variable>,

    /// Mapping from shared library filenames to the package that provides them.
    /// Captured at staging build time while conda-meta is still present, used
    /// during overlinking checks as a fallback when these packages are not
    /// physically installed in the host prefix.
    #[serde(default)]
    pub library_name_map: LibraryNameMap,
}

impl Output {
    /// Compute a cache key for a staging cache
    ///
    /// The cache key is based on:
    /// - The staging cache configuration (requirements, sources)
    /// - The staging build's used variants, including top-level use_keys
    /// - The build and host platforms
    /// - Ordered channel tiers, channel priority and solve strategy
    pub fn staging_cache_key(&self, staging: &StagingCache) -> Result<String, StagingError> {
        // Collect variant variable names that are used in the staging requirements
        // We look at build and host requirements (build time dependencies)
        let requirement_names: std::collections::HashSet<String> = staging
            .requirements
            .build
            .iter()
            .chain(staging.requirements.host.iter())
            .filter_map(|dep| {
                if let rattler_build_recipe::stage1::Dependency::Spec(spec) = dep {
                    // Only include variables that appear in simple specs without version/build
                    if spec.version.is_none()
                        && spec.build.is_none()
                        && let Some(name) = spec.name.as_exact()
                    {
                        return Some(name.as_normalized().to_string());
                    }
                }
                None
            })
            .collect();

        // Select only the variant variables that are relevant
        let mut selected_variant = BTreeMap::new();
        for key in requirement_names.iter() {
            if let Some(value) = self.variant().get(&key.as_str().into()) {
                selected_variant.insert(key.as_ref(), value.clone());
            }
        }

        // Always include platform information
        selected_variant.insert(
            "host_platform",
            self.host_platform().platform.to_string().into(),
        );
        selected_variant.insert(
            "build_platform",
            self.build_configuration
                .build_platform
                .platform
                .to_string()
                .into(),
        );

        // The same URLs in separate tiers can select different packages.
        let config = &self.build_configuration;
        let tiers = config
            .channels
            .iter()
            .flat_map(|tier| {
                tier.channels().iter().map(move |channel| {
                    (
                        tier.multi_channel_name(),
                        &channel.base_url,
                        &channel.platforms,
                    )
                })
            })
            .collect::<Vec<_>>();
        let cache_key = (
            &staging,
            // StagingCache skips this field during serialization. Forced keys
            // can affect the environment without changing the rendered script.
            &staging.used_variant,
            &selected_variant,
            self.prefix(),
            tiers,
            config.channel_priority,
            config.solve_strategy,
        );

        // Serialize to JSON and hash
        let json = serde_json::to_vec(&cache_key)?;
        let mut hasher = Sha256::new();
        hasher.update(&json);
        Ok(hex::encode(hasher.finalize()))
    }

    /// Build a staging cache or restore it if it already exists
    ///
    /// This will:
    /// 1. Check if the cache exists and is valid
    /// 2. If yes, restore the cached files to the prefix
    /// 3. If no, build the staging cache and save it
    ///
    /// Returns the finalized dependencies, sources, and library name map from
    /// the staging cache.
    pub async fn build_or_restore_staging_cache(
        &self,
        staging: &StagingCache,
        tool_configuration: &crate::tool_configuration::Configuration,
    ) -> Result<
        (
            FinalizedDependencies,
            Vec<rattler_build_recipe::stage1::Source>,
            LibraryNameMap,
        ),
        miette::Error,
    > {
        self.build_or_restore_staging_cache_with_state(staging, tool_configuration)
            .await
            .map(|(result, _)| result)
    }

    async fn build_or_restore_staging_cache_with_state(
        &self,
        staging: &StagingCache,
        tool_configuration: &crate::tool_configuration::Configuration,
    ) -> Result<(StagingCacheResult, StagingCacheState), miette::Error> {
        let span = tracing::info_span!("Building or restoring staging cache", cache = staging.name);
        async {

        let cache_key = self
            .staging_cache_key(staging)
            .into_diagnostic()
            .context("Failed to compute staging cache key")?;

        tracing::info!("Staging cache key: {}", cache_key);

        let cache_dir = self
            .build_configuration
            .directories
            .cache_dir
            .join(format!("staging_{}", cache_key));

        // Try to restore existing cache
        if cache_dir.exists() {
            let metadata_path = cache_dir.join("metadata.json");
            if metadata_path.exists() {
                match fs::read_to_string(&metadata_path) {
                    Ok(text) => match serde_json::from_str::<StagingCacheMetadata>(&text) {
                        Ok(metadata) => {
                            tracing::info!("Restoring staging cache from {}", cache_dir.display());
                            return self.restore_staging_cache(metadata, &cache_dir)
                                .await
                                .map(|result| (result, StagingCacheState::Restored));
                        }
                        Err(e) => {
                            tracing::error!(
                                "Failed to parse staging cache metadata at {}: {:?} - rebuilding",
                                metadata_path.display(),
                                e
                            );
                            // Remove corrupted cache and rebuild
                            remove_dir_all_force(&cache_dir).into_diagnostic()?;
                        }
                    },
                    Err(e) => {
                        tracing::error!(
                            "Failed to read staging cache metadata at {}: {:?} - rebuilding",
                            metadata_path.display(),
                            e
                        );
                        remove_dir_all_force(&cache_dir).into_diagnostic()?;
                    }
                }
            }
        }

        // Build new cache
        self.build_staging_cache(staging, &cache_dir, tool_configuration)
            .await
            .map(|result| (result, StagingCacheState::Built))
        }
        .instrument(span)
        .await
    }

    /// Build a new staging cache from scratch
    async fn build_staging_cache(
        &self,
        staging: &StagingCache,
        cache_dir: &Path,
        tool_configuration: &crate::tool_configuration::Configuration,
    ) -> Result<
        (
            FinalizedDependencies,
            Vec<rattler_build_recipe::stage1::Source>,
            LibraryNameMap,
        ),
        miette::Error,
    > {
        tracing::info!("Building new staging cache: {}", staging.name);

        // Fetch sources for the staging build
        let finalized_sources = fetch_sources(
            &staging.source,
            &self.build_configuration.directories,
            &self.system_tools,
            tool_configuration,
            crate::source::patch::apply_patch_custom,
        )
        .await
        .into_diagnostic()?;

        // Resolve dependencies
        let channels = build_reindexed_channels(&self.build_configuration, tool_configuration)
            .await
            .into_diagnostic()
            .context("failed to reindex output channel")?;

        let finalized_dependencies = resolve_dependencies(
            &staging.requirements,
            self,
            &channels,
            tool_configuration,
            RunExportsDownload::DownloadMissing,
        )
        .await
        .into_diagnostic()?;

        // Install environments
        install_environments(self, &finalized_dependencies, tool_configuration)
            .await
            .into_diagnostic()?;

        // Capture the library name map while conda-meta still exists in the
        // prefix. This maps shared library filenames to their providing
        // packages so overlinking checks can attribute libraries even after
        // the staging cache's host deps are no longer installed.
        let prefix_info = PrefixInfo::from_prefix(self.prefix()).into_diagnostic()?;
        let mut library_name_map = LibraryNameMap::from_prefix_info(&prefix_info);
        // The same goes for the system libraries (e.g. the sysroot of the
        // compiler). Use the host platform, like the cache key: the target
        // platform of the output that builds the cache can be `noarch`.
        library_name_map.system_libraries = SystemLibraryPatterns::from_environments(
            finalized_dependencies.build.as_ref(),
            &self.build_configuration.directories.build_prefix,
            self.prefix(),
            self.host_platform().platform,
        )
        .into_diagnostic()?;

        // Run the build script
        let target_platform = self.build_configuration.target_platform;
        let host_platform = self.host_platform().platform;
        let runtime = RuntimeEnv::current();
        let mut env_vars = env_vars::vars(self, "BUILD");
        if let Some(host) = &finalized_dependencies.host {
            env_vars.extend(env_vars::python_vars_from_records(
                &host.resolved,
                self.prefix(),
                host_platform,
            ));
        }
        env_vars.extend(env_vars::os_vars(
            self.prefix(),
            &target_platform,
            &host_platform,
            &self.build_configuration.build_platform.platform,
            self.build_configuration.env_isolation,
            &self.build_configuration.directories.work_dir,
            &runtime,
        ));
        // Use the staging cache's own used_variant rather than the inheriting
        // output's: the staging cache is shared across all inheritors, and the
        // inheriting output may not directly reference variant keys (like
        // CONDA_BUILD_SYSROOT) that the staging cache's compilers depend on.
        env_vars.extend(env_vars::env_vars_from_variant(&staging.used_variant));

        // A staging cache does not produce a package, so the PKG_* vars
        // (which would otherwise carry the inheriting output's identity) are
        // misleading here.
        for key in [
            "PKG_NAME",
            "PKG_VERSION",
            "PKG_BUILDNUM",
            "PKG_BUILD_STRING",
            "PKG_HASH",
        ] {
            env_vars.remove(key);
        }

        let context = if staging.build.merge_build_and_host_envs {
            ExecutionContext::shared(
                runtime.clone(),
                &self.build_configuration.directories.host_prefix,
                self.build_configuration.build_platform.platform,
                host_platform,
            )
        } else {
            ExecutionContext::separate(
                runtime.clone(),
                &self.build_configuration.directories.build_prefix,
                self.build_configuration.build_platform.platform,
                &self.build_configuration.directories.host_prefix,
                host_platform,
            )
        };

        let mut exec_args = prepare_build_plan_execution_args(
            &staging.build.plan,
            self.recipe.context(),
            self.build_configuration.selector_config(),
            env_vars,
            self.build_configuration.directories.work_dir.clone(),
            &self.build_configuration.directories.recipe_dir,
            context,
            self.build_configuration.sandbox_config().cloned(),
            self.build_configuration.env_isolation,
            self.build_configuration.experimental,
        )
        .into_diagnostic()?;
        env_vars::apply_jobserver(
            &mut exec_args.env_vars,
            tool_configuration.jobserver.as_ref(),
            crate::script::plan_script_env(&staging.build.plan),
        );
        rattler_build_script::run_script(exec_args)
            .await
            .into_diagnostic()?;

        // Find the new files in the prefix
        let new_files = Files::from_prefix(
            self.prefix(),
            &staging.build.always_include_files,
            staging.build.files.as_ref(),
            None,
        )
        .into_diagnostic()?;

        // Create cache directory and copy files
        let prefix_cache_dir = cache_dir.join("prefix");
        fs::create_dir_all(&prefix_cache_dir).into_diagnostic()?;

        // Copy only the new files to the cache
        // We can't use CopyDir with a filter, so we copy files individually
        let copied_files: Vec<PathBuf> = new_files
            .new_files
            .iter()
            .filter_map(|file| {
                // Skip directories (unless they are symlinks)
                if file.is_dir() && !file.is_symlink() {
                    return None;
                }

                let stripped = file.strip_prefix(self.prefix()).ok()?;
                let dest = prefix_cache_dir.join(stripped);

                // Create parent directories if needed
                if let Some(parent) = dest.parent() {
                    let _ = fs::create_dir_all(parent);
                }

                // Copy the file (or symlink)
                if file.is_symlink() {
                    if let Ok(link_target) = fs_err::read_link(file) {
                        #[cfg(unix)]
                        {
                            let _ = std::os::unix::fs::symlink(&link_target, &dest);
                        }
                        #[cfg(windows)]
                        {
                            if link_target.is_dir() {
                                let _ = std::os::windows::fs::symlink_dir(&link_target, &dest);
                            } else {
                                let _ = std::os::windows::fs::symlink_file(&link_target, &dest);
                            }
                        }
                    }
                } else {
                    let _ = fs_err::copy(file, &dest);
                }

                Some(stripped.to_path_buf())
            })
            .collect();

        // Copy work directory files
        let work_dir_cache = cache_dir.join("work_dir");
        let copied_work_dir = CopyDir::new(
            &self.build_configuration.directories.work_dir,
            &work_dir_cache,
        )
        .run()
        .into_diagnostic()?;

        // Save metadata
        let metadata = StagingCacheMetadata {
            name: staging.name.clone(),
            finalized_dependencies: finalized_dependencies.clone(),
            finalized_sources: finalized_sources.clone(),
            prefix_files: copied_files,
            work_dir_files: copied_work_dir.copied_paths().to_vec(),
            prefix: self.prefix().to_path_buf(),
            variant: staging.used_variant.clone(),
            library_name_map: library_name_map.clone(),
        };

        let metadata_json = serde_json::to_string_pretty(&metadata).into_diagnostic()?;
        fs::write(cache_dir.join("metadata.json"), metadata_json).into_diagnostic()?;

        tracing::info!(
            "Staging cache built with {} prefix files and {} work dir files",
            metadata.prefix_files.len(),
            metadata.work_dir_files.len()
        );

        Ok((finalized_dependencies, finalized_sources, library_name_map))
    }

    /// Restore a staging cache from disk
    async fn restore_staging_cache(
        &self,
        metadata: StagingCacheMetadata,
        cache_dir: &Path,
    ) -> Result<
        (
            FinalizedDependencies,
            Vec<rattler_build_recipe::stage1::Source>,
            LibraryNameMap,
        ),
        miette::Error,
    > {
        let prefix_cache_dir = cache_dir.join("prefix");
        let work_dir_cache = cache_dir.join("work_dir");

        // IMPORTANT: Clean the prefix directory before restoring from cache
        // The prefix may already have files from dependency installation or previous builds.
        // Use `remove_dir_all_force` so Windows can rename-before-delete when a
        // lingering handle (antivirus, indexer, build tool) would otherwise
        // cause `remove_dir_all` to fail with "Access is denied" (os error 5).
        if self.prefix().exists() {
            tracing::debug!("Removing existing prefix before cache restoration");
            remove_dir_all_force(self.prefix()).into_diagnostic()?;
        }

        // Clean the build prefix as well. It is not part of the staging cache,
        // and the output's own build environment is installed into it afterwards.
        // Without this, files the staging script added to (or changed in)
        // `$BUILD_PREFIX` would leak into the inheriting output, but only when the
        // cache was built in the same run (or by a sibling output).
        let build_prefix = &self.build_configuration.directories.build_prefix;
        if build_prefix != self.prefix() && build_prefix.exists() {
            tracing::debug!("Removing existing build prefix before cache restoration");
            remove_dir_all_force(build_prefix).into_diagnostic()?;
        }

        // Clean the work directory as well
        if self.build_configuration.directories.work_dir.exists() {
            tracing::debug!("Removing existing work directory before cache restoration");
            remove_dir_all_force(&self.build_configuration.directories.work_dir)
                .into_diagnostic()?;
        }

        // Restore prefix files
        let copied_prefix = CopyDir::new(&prefix_cache_dir, self.prefix())
            .run()
            .into_diagnostic()?;

        // Restore work directory files
        let copied_work_dir = CopyDir::new(
            &work_dir_cache,
            &self.build_configuration.directories.work_dir,
        )
        .run()
        .into_diagnostic()?;

        let total_files = copied_prefix.copied_paths().len() + copied_work_dir.copied_paths().len();
        tracing::info!(
            "Restored {} files from staging cache '{}'",
            total_files,
            metadata.name
        );

        Ok((
            metadata.finalized_dependencies,
            metadata.finalized_sources,
            metadata.library_name_map,
        ))
    }

    /// Process all staging caches for this output
    ///
    /// This will build or restore all staging caches that this output depends on.
    /// If the output inherits from a staging cache, the dependencies and sources
    /// from that cache will be returned.
    pub async fn process_staging_caches(
        &self,
        tool_configuration: &crate::tool_configuration::Configuration,
    ) -> Result<
        Option<(
            FinalizedDependencies,
            Vec<rattler_build_recipe::stage1::Source>,
            LibraryNameMap,
        )>,
        miette::Error,
    > {
        tracing::debug!(
            "Processing staging caches for output '{:?}': {} caches, inherits_from: {:?}",
            self.name(),
            self.recipe.staging_caches.len(),
            self.recipe.inherits_from.as_ref().map(|i| &i.cache_name)
        );

        let mut inherited_result = None;
        for staging_cache in &self.recipe.staging_caches {
            tracing::info!(
                "Building or restoring staging cache: {}",
                staging_cache.name
            );
            let (result, state) = self
                .build_or_restore_staging_cache_with_state(staging_cache, tool_configuration)
                .await?;

            // Only a restored cache has a clean prefix. A fresh build still has
            // its dependencies installed, and a later cache replaces both directories.
            inherited_result = if state == StagingCacheState::Restored
                && self
                    .recipe
                    .inherits_from
                    .as_ref()
                    .is_some_and(|inherits| inherits.cache_name == staging_cache.name)
            {
                Some(result)
            } else {
                None
            };
        }

        if let Some(result) = inherited_result {
            return Ok(Some(result));
        }

        if let Some(inherits) = &self.recipe.inherits_from {
            // Find the staging cache by name
            let staging = self
                .recipe
                .staging_caches
                .iter()
                .find(|s| s.name == inherits.cache_name)
                .ok_or_else(|| {
                    miette::miette!(
                        "Staging cache '{}' not found in recipe",
                        inherits.cache_name
                    )
                })?;

            // Get or build the cache
            let (deps, sources, lib_map) = self
                .build_or_restore_staging_cache(staging, tool_configuration)
                .await?;

            Ok(Some((deps, sources, lib_map)))
        } else {
            Ok(None)
        }
    }
}

/// Helper to check if a staging cache should be inherited
pub fn should_inherit_staging_cache(inherits: &Option<InheritsFrom>) -> bool {
    inherits.is_some()
}

/// Get the staging cache name from an inheritance configuration
pub fn get_staging_cache_name(inherits: &InheritsFrom) -> &str {
    &inherits.cache_name
}

/// Check if run_exports should be inherited from the staging cache
pub fn should_inherit_run_exports(inherits: &InheritsFrom) -> bool {
    inherits.inherit_run_exports
}

#[cfg(test)]
mod tests {
    use super::*;
    use rattler_build_jinja::JinjaConfig;
    use rattler_build_recipe::stage1::{
        Build, Requirements,
        build::{BuildPlan, Step, StepRun},
    };
    use rattler_build_script::EnvironmentIsolation;
    use rattler_conda_types::Subdir;

    #[test]
    fn staging_cache_key_tracks_channel_priority_tiers() {
        use rattler_conda_types::{ChannelConfig, MultiChannels};
        use rattler_solve::ChannelPriority::{Disabled, Strict};

        let mut output: Output = serde_yaml::from_str(include_str!(
            "../../../test-data/rendered_recipes/rich_recipe.yaml"
        ))
        .unwrap();
        let staging = StagingCache::new(
            "compile".to_string(),
            Build::default(),
            Requirements::default(),
            Vec::new(),
            Default::default(),
        );
        let mut key = |specs: &[&str], priority| {
            output.build_configuration.channels = crate::types::resolve_channels(
                specs.iter().map(|s| s.parse().unwrap()),
                &MultiChannels::default(),
                &ChannelConfig::default_with_root_dir(std::env::current_dir().unwrap()),
            )
            .unwrap();
            output.build_configuration.channel_priority = priority;
            output.staging_cache_key(&staging).unwrap()
        };
        let flat = key(&["a", "b"], Strict);
        assert_ne!(flat, key(&["b", "a"], Strict));
        assert_ne!(flat, key(&["a", "b"], Disabled));
        assert_ne!(flat, key(&["tools=a,b"], Strict));
        assert_ne!(key(&["tools=a,b"], Strict), key(&["tools=b,a"], Strict));
        output.build_configuration.solve_strategy = rattler_solve::SolveStrategy::LowestVersion;
        let lowest = output.staging_cache_key(&staging).unwrap();
        output.build_configuration.solve_strategy = rattler_solve::SolveStrategy::Highest;
        assert_ne!(lowest, output.staging_cache_key(&staging).unwrap());
    }

    #[test]
    fn staging_cache_key_tracks_forced_variant_values() {
        let output: Output = serde_yaml::from_str(include_str!(
            "../../../test-data/rendered_recipes/rich_recipe.yaml"
        ))
        .unwrap();
        let mut staging = StagingCache::new(
            "compile".to_string(),
            Build::default(),
            Requirements::default(),
            Vec::new(),
            [("forced_key".into(), "first".into())].into(),
        );
        let first = output.staging_cache_key(&staging).unwrap();
        staging
            .used_variant
            .insert("forced_key".into(), "second".into());
        assert_ne!(first, output.staging_cache_key(&staging).unwrap());
    }

    #[test]
    fn staging_build_steps_prepare_as_sections() {
        let staging = StagingCache::new(
            "compile".to_string(),
            Build {
                plan: BuildPlan::Steps(vec![Step {
                    run: StepRun::Commands(vec!["echo hi".to_string()]),
                    env: [("FOO".to_string(), "bar".to_string())]
                        .into_iter()
                        .collect(),
                    ..Default::default()
                }]),
                ..Default::default()
            },
            Requirements::default(),
            Vec::new(),
            BTreeMap::new(),
        );

        let args = prepare_build_plan_execution_args(
            &staging.build.plan,
            &indexmap::IndexMap::new(),
            JinjaConfig::default(),
            std::collections::HashMap::new(),
            PathBuf::from("."),
            Path::new("."),
            ExecutionContext::shared(
                RuntimeEnv::for_test(Subdir::current().unwrap()),
                Path::new("."),
                Subdir::current().unwrap(),
                Subdir::current().unwrap(),
            ),
            None,
            EnvironmentIsolation::default(),
            true,
        )
        .unwrap();

        assert_eq!(args.sections.len(), 1);
        assert_eq!(args.sections[0].label.as_deref(), Some("step 0"));
        assert_eq!(
            args.sections[0].env.get("FOO").map(String::as_str),
            Some("bar")
        );
    }
}
