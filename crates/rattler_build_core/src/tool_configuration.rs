//! Configuration for the Rattler-Build tool
//! This is useful when using Rattler-Build as a library

use std::{
    collections::{HashMap, HashSet},
    fmt,
    num::NonZeroUsize,
    path::PathBuf,
    str::FromStr,
    sync::{Arc, Mutex},
};

use clap::ValueEnum;
use rattler::package_cache::PackageCache;
use rattler_build_script::runner::{LocalRunner, Runner};
use rattler_conda_types::{ChannelConfig, Subdir};
use rattler_config::config::{
    concurrency::default_max_concurrent_solves,
    package_cache::PackageCacheConfig,
    repodata_config::{RepodataChannelConfig, RepodataConfig},
};
#[cfg(feature = "s3")]
use rattler_networking::s3_middleware;
use rattler_networking::{
    AuthenticationStorage,
    authentication_storage::{AuthenticationStorageError, backends::file::FileStorage},
    mirror_middleware,
};
use rattler_repodata_gateway::{Gateway, SourceConfig};
use rattler_solve::ChannelPriority;
#[cfg(feature = "s3")]
use thiserror::Error;
use url::Url;

use crate::console_utils::LoggingOutputHandler;

/// The user agent to use for the reqwest client
pub const APP_USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"),);

/// Whether to skip existing packages or not
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SkipExisting {
    /// Do not skip any packages
    None,
    /// Skip packages that already exist locally
    Local,
    /// Skip packages that already exist in any channel
    All,
}

/// Container for the CLI test strategy
#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum TestStrategy {
    /// Skip the tests
    Skip,
    /// Run the tests only if the build platform is the same as the host platform.
    /// Otherwise, skip the tests. If the target platform is noarch,
    /// the tests are always executed.
    Native,
    /// Always run the tests
    #[default]
    NativeAndEmulated,
}

/// Whether we want to continue building on failure of a package or stop the build
/// entirely
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ContinueOnFailure {
    /// Continue building on failure of a package
    Yes,
    /// Continue building on failure of a package, but skip the outputs that
    /// need an output whose build failed, instead of attempting them against
    /// the configured channels
    SkipDependents,
    /// Stop the build entirely on failure of a package
    #[default]
    #[value(skip)]
    No,
}

impl ContinueOnFailure {
    /// Whether to continue building after a package failed to build
    pub fn continues(self) -> bool {
        !matches!(self, ContinueOnFailure::No)
    }
}

// This is the key part - implement From<bool> for your type
impl From<bool> for ContinueOnFailure {
    fn from(value: bool) -> Self {
        if value {
            ContinueOnFailure::Yes
        } else {
            ContinueOnFailure::No
        }
    }
}

/// How many outputs are built at the same time, and whether they share a
/// jobserver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelBuilds {
    /// Outputs built at the same time.
    pub max_builds: NonZeroUsize,
    /// If set, a GNU make jobserver with this many job slots is shared by all
    /// builds (unix only). Without it, build environments are not changed.
    pub jobserver_jobs: Option<NonZeroUsize>,
}

impl Default for ParallelBuilds {
    fn default() -> Self {
        Self {
            max_builds: NonZeroUsize::MIN,
            jobserver_jobs: None,
        }
    }
}

impl FromStr for ParallelBuilds {
    type Err = String;

    /// Parses `<BUILDS>` or `<BUILDS>:<JOBS>`, both at least 1.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parse = |value: &str, what: &str| {
            value
                .parse::<NonZeroUsize>()
                .map_err(|_| format!("{what} must be a number of at least 1, got `{value}`"))
        };
        let (builds, jobs) = match s.split_once(':') {
            Some((builds, jobs)) => (builds, Some(jobs)),
            None => (s, None),
        };
        Ok(Self {
            max_builds: parse(builds, "BUILDS")?,
            jobserver_jobs: jobs.map(|jobs| parse(jobs, "JOBS")).transpose()?,
        })
    }
}

impl fmt::Display for ParallelBuilds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.max_builds)?;
        if let Some(jobs) = self.jobserver_jobs {
            write!(f, ":{jobs}")?;
        }
        Ok(())
    }
}

/// How an active jobserver is presented to build and test scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobserverEnv {
    /// `MAKEFLAGS` advertising the jobserver, appended to the script's own.
    pub makeflags: String,
    /// The `CPU_COUNT` for scripts: each build's share of the job slots, for
    /// recipes that pass `-j${CPU_COUNT}` and so bypass the jobserver. `None`
    /// keeps `CPU_COUNT` as it is (for example when the user set it).
    pub cpu_count: Option<usize>,
}

/// Global configuration for the build
#[derive(Clone)]
pub struct Configuration {
    /// If set to a value, a progress bar will be shown
    pub fancy_log_handler: LoggingOutputHandler,

    /// The HTTP client with S3, mirrors, and auth middleware
    pub client: rattler_build_networking::BaseClient,

    /// The source cache for downloading and caching source code
    pub source_cache: Option<Arc<rattler_build_source_cache::SourceCache>>,

    /// The runner that executes build, staging, and test scripts
    pub runner: Arc<dyn Runner>,

    /// Set this to true if you want to keep the build directory after the build
    /// is done
    pub no_clean: bool,

    /// The strategy to use for running tests
    pub test_strategy: TestStrategy,

    /// Whether to use zstd
    pub use_zstd: bool,

    /// Whether to use bzip2
    pub use_bz2: bool,

    /// Whether to use sharded repodata
    pub use_sharded: bool,

    /// Whether to skip existing packages
    pub skip_existing: SkipExisting,

    /// The noarch platform to use (noarch builds are skipped on other platforms)
    pub noarch_build_platform: Option<Subdir>,

    /// The channel configuration to use when parsing channels.
    pub channel_config: ChannelConfig,

    /// How many threads to use for compression (only relevant for `.conda`
    /// archives). This value is not serialized because the number of
    /// threads does not matter for the final result.
    pub compression_threads: Option<u32>,

    /// Concurrency limit for I/O operations
    pub io_concurrency_limit: Option<usize>,

    /// The maximum number of concurrent HTTP requests. Falls back to
    /// `io_concurrency_limit` when unset.
    pub max_concurrent_downloads: Option<usize>,

    /// Limits how many environments are solved at the same time. Shared by
    /// all clones of this configuration.
    pub(crate) solve_semaphore: Arc<tokio::sync::Semaphore>,

    /// The package cache to use to store packages in.
    pub package_cache: PackageCache,

    /// The repodata gateway to use for querying repodata
    pub repodata_gateway: Gateway,

    /// CEP-6 notices already displayed during this invocation.
    ///
    /// A build can solve several environments against the same channel. Sharing
    /// this set between cloned configurations prevents repeating a notice for
    /// every solve.
    pub(crate) displayed_channel_notices: Arc<Mutex<HashSet<(String, String)>>>,

    /// What channel priority to use in solving
    pub channel_priority: ChannelPriority,

    /// List of hosts for which SSL certificate verification should be skipped
    pub allow_insecure_host: Option<Vec<String>>,

    /// Whether to continue building on failure of a package or stop the build
    pub continue_on_failure: ContinueOnFailure,

    /// How many outputs are built at the same time
    pub parallel_builds: ParallelBuilds,

    /// The jobserver shared by parallel builds, if one is active. Set by the
    /// build loop; applied to build and test script environments.
    pub jobserver: Option<JobserverEnv>,

    /// Serialises reindexing the output channel and renaming finished packages
    /// into it, so that builds running in parallel never write its
    /// `repodata.json` concurrently or replace a package being indexed.
    /// Compressing a package does not hold it. Shared by all clones of this
    /// configuration.
    pub output_dir_lock: Arc<tokio::sync::Mutex<()>>,

    /// Whether to error if the host prefix is detected in binary files
    pub error_prefix_in_binary: bool,

    /// Whether outputs of one recipe packaging the same file is an error (defaults to a warning)
    pub error_overlapping_files: bool,

    /// Whether staging cache files not packaged by any inheriting output are an error
    /// (defaults to a warning)
    pub error_unused_staging_files: bool,

    /// Whether to allow symlinks in packages on Windows (defaults to false)
    pub allow_symlinks_on_windows: bool,

    /// Whether to allow absolute paths in license_file entries (defaults to false)
    pub allow_absolute_license_paths: bool,

    /// Whether the environments are externally managed (e.g. by `pixi-build`).
    /// This is only useful for other libraries that build their own environments and only use Rattler-Build
    /// to execute scripts / bundle up files.
    pub environments_externally_managed: bool,
}

/// Get the authentication storage from the given file
pub fn get_auth_store(
    auth_file: Option<PathBuf>,
) -> Result<AuthenticationStorage, AuthenticationStorageError> {
    match auth_file {
        Some(auth_file) => {
            let mut store = AuthenticationStorage::empty();
            store.add_backend(Arc::from(FileStorage::from_path(auth_file)?));
            Ok(store)
        }
        None => AuthenticationStorage::from_env_and_defaults(),
    }
}

/// Create a reqwest client with the authentication middleware
///
/// * `auth_file` - Optional path to an authentication file
/// * `allow_insecure_host` - Optional list of hosts for which to disable SSL certificate verification
pub fn reqwest_client_from_auth_storage(
    auth_file: Option<PathBuf>,
    #[cfg(feature = "s3")] s3_middleware_config: HashMap<String, s3_middleware::S3Config>,
    mirror_middleware_config: HashMap<Url, Vec<mirror_middleware::Mirror>>,
    allow_insecure_host: Option<Vec<String>>,
) -> Result<rattler_build_networking::BaseClient, AuthenticationStorageError> {
    Ok(reqwest_client_builder(
        auth_file,
        #[cfg(feature = "s3")]
        s3_middleware_config,
        mirror_middleware_config,
        allow_insecure_host,
    )?
    .build())
}

/// Like [`reqwest_client_from_auth_storage`], but returns the builder so that
/// further settings, such as TLS or proxies, can be applied.
pub fn reqwest_client_builder(
    auth_file: Option<PathBuf>,
    #[cfg(feature = "s3")] s3_middleware_config: HashMap<String, s3_middleware::S3Config>,
    mirror_middleware_config: HashMap<Url, Vec<mirror_middleware::Mirror>>,
    allow_insecure_host: Option<Vec<String>>,
) -> Result<rattler_build_networking::BaseClientBuilder, AuthenticationStorageError> {
    let builder = rattler_build_networking::BaseClient::builder()
        .user_agent(APP_USER_AGENT)
        .timeout(5 * 60)
        .insecure_hosts(allow_insecure_host.unwrap_or_default())
        .with_auth_file(auth_file)?;
    #[cfg(feature = "s3")]
    let builder = builder.with_s3(s3_middleware_config);
    Ok(builder.with_mirrors(mirror_middleware_config))
}

/// A builder for a [`Configuration`].
pub struct ConfigurationBuilder {
    cache_dir: Option<PathBuf>,
    fancy_log_handler: Option<LoggingOutputHandler>,
    client: Option<rattler_build_networking::BaseClient>,
    runner: Option<Arc<dyn Runner>>,
    no_clean: bool,
    no_test: bool,
    test_strategy: TestStrategy,
    use_zstd: bool,
    use_bz2: bool,
    use_sharded: bool,
    skip_existing: SkipExisting,
    noarch_build_platform: Option<Subdir>,
    channel_config: Option<ChannelConfig>,
    compression_threads: Option<u32>,
    io_concurrency_limit: Option<usize>,
    max_concurrent_downloads: Option<usize>,
    max_concurrent_solves: usize,
    repodata_config: RepodataConfig,
    channel_priority: ChannelPriority,
    allow_insecure_host: Option<Vec<String>>,
    continue_on_failure: ContinueOnFailure,
    parallel_builds: ParallelBuilds,
    error_prefix_in_binary: bool,
    error_overlapping_files: bool,
    error_unused_staging_files: bool,
    allow_symlinks_on_windows: bool,
    allow_absolute_license_paths: bool,
    environments_externally_managed: bool,
    package_cache_config: PackageCacheConfig,
}

impl Configuration {
    /// Constructs a new builder for the configuration. Using the builder allows
    /// customizing the default configuration.
    pub fn builder() -> ConfigurationBuilder {
        ConfigurationBuilder::new()
    }
}

impl ConfigurationBuilder {
    fn new() -> Self {
        Self {
            cache_dir: None,
            fancy_log_handler: None,
            client: None,
            runner: None,
            no_clean: false,
            no_test: false,
            test_strategy: TestStrategy::default(),
            use_zstd: true,
            use_bz2: true,
            use_sharded: true,
            skip_existing: SkipExisting::None,
            noarch_build_platform: None,
            channel_config: None,
            compression_threads: None,
            io_concurrency_limit: None,
            max_concurrent_downloads: None,
            max_concurrent_solves: default_max_concurrent_solves(),
            repodata_config: RepodataConfig::default(),
            channel_priority: ChannelPriority::Strict,
            allow_insecure_host: None,
            continue_on_failure: ContinueOnFailure::No,
            parallel_builds: ParallelBuilds::default(),
            error_prefix_in_binary: false,
            error_overlapping_files: false,
            error_unused_staging_files: false,
            allow_symlinks_on_windows: false,
            allow_absolute_license_paths: false,
            environments_externally_managed: false,
            package_cache_config: PackageCacheConfig::default(),
        }
    }

    /// Set the default cache directory to use for objects that need to be
    /// cached.
    pub fn with_cache_dir(self, cache_dir: PathBuf) -> Self {
        Self {
            cache_dir: Some(cache_dir),
            ..self
        }
    }

    /// Whether to continue building on failure of a package or stop the build
    pub fn with_continue_on_failure(self, continue_on_failure: ContinueOnFailure) -> Self {
        Self {
            continue_on_failure,
            ..self
        }
    }

    /// How many outputs are built at the same time, and whether they share a
    /// jobserver
    pub fn with_parallel_builds(self, parallel_builds: ParallelBuilds) -> Self {
        Self {
            parallel_builds,
            ..self
        }
    }

    /// Whether to error if the host prefix is detected in binary files
    pub fn with_error_prefix_in_binary(self, error_prefix_in_binary: bool) -> Self {
        Self {
            error_prefix_in_binary,
            ..self
        }
    }

    /// Whether outputs of one recipe packaging the same file is an error
    pub fn with_error_overlapping_files(self, error_overlapping_files: bool) -> Self {
        Self {
            error_overlapping_files,
            ..self
        }
    }

    /// Whether staging cache files not packaged by any inheriting output are an error
    pub fn with_error_unused_staging_files(self, error_unused_staging_files: bool) -> Self {
        Self {
            error_unused_staging_files,
            ..self
        }
    }

    /// Whether to allow symlinks in packages on Windows
    pub fn with_allow_symlinks_on_windows(self, allow_symlinks_on_windows: bool) -> Self {
        Self {
            allow_symlinks_on_windows,
            ..self
        }
    }

    /// Whether to allow absolute paths in license_file entries
    pub fn with_allow_absolute_license_paths(self, allow_absolute_license_paths: bool) -> Self {
        Self {
            allow_absolute_license_paths,
            ..self
        }
    }

    /// Set the default cache directory to use for objects that need to be
    /// cached.
    pub fn with_opt_cache_dir(self, cache_dir: Option<PathBuf>) -> Self {
        Self { cache_dir, ..self }
    }

    /// Set the logging output handler to use for logging
    pub fn with_logging_output_handler(self, fancy_log_handler: LoggingOutputHandler) -> Self {
        Self {
            fancy_log_handler: Some(fancy_log_handler),
            ..self
        }
    }

    /// Set whether to skip outputs that have already been build.
    pub fn with_skip_existing(self, skip_existing: SkipExisting) -> Self {
        Self {
            skip_existing,
            ..self
        }
    }

    /// Set the channel configuration to use.
    pub fn with_channel_config(self, channel_config: ChannelConfig) -> Self {
        Self {
            channel_config: Some(channel_config),
            ..self
        }
    }

    /// Set the number of threads to use for compression, or `None` to use the
    /// number of cores.
    pub fn with_compression_threads(self, compression_threads: Option<u32>) -> Self {
        Self {
            compression_threads,
            ..self
        }
    }

    /// Set the maximum I/O concurrency during package installation or None to use
    /// a default based on number of cores
    pub fn with_io_concurrency_limit(self, io_concurrency_limit: Option<usize>) -> Self {
        Self {
            io_concurrency_limit,
            ..self
        }
    }

    /// Set the maximum number of concurrent HTTP requests, or `None` to use
    /// the I/O concurrency limit.
    pub fn with_max_concurrent_downloads(self, max_concurrent_downloads: Option<usize>) -> Self {
        Self {
            max_concurrent_downloads,
            ..self
        }
    }

    /// Set how many environments may be solved at the same time.
    pub fn with_max_concurrent_solves(self, max_concurrent_solves: usize) -> Self {
        Self {
            max_concurrent_solves,
            ..self
        }
    }

    /// Set the `repodata-config` section of the configuration: which repodata
    /// variants to fetch, by default and per channel. A variant disabled with
    /// [`Self::with_zstd_repodata_enabled`] and its siblings stays disabled.
    pub fn with_repodata_config(self, repodata_config: RepodataConfig) -> Self {
        Self {
            repodata_config,
            ..self
        }
    }

    /// Sets whether to keep the build output or delete it after the build is
    /// done.
    pub fn with_keep_build(self, keep_build: bool) -> Self {
        Self {
            no_clean: keep_build,
            ..self
        }
    }

    /// Sets the request client to use for network requests.
    pub fn with_reqwest_client(self, client: rattler_build_networking::BaseClient) -> Self {
        Self {
            client: Some(client),
            ..self
        }
    }

    /// Sets the runner used to execute build, staging, and test scripts.
    pub fn with_runner(self, runner: Arc<dyn Runner>) -> Self {
        Self {
            runner: Some(runner),
            ..self
        }
    }

    /// Sets whether tests should be executed.
    pub fn with_testing(self, testing_enabled: bool) -> Self {
        Self {
            no_test: !testing_enabled,
            ..self
        }
    }

    /// Sets the test strategy to use for running tests.
    pub fn with_test_strategy(self, test_strategy: TestStrategy) -> Self {
        Self {
            test_strategy,
            ..self
        }
    }

    /// Whether downloading repodata as `.zst` files is enabled.
    pub fn with_zstd_repodata_enabled(self, zstd_repodata_enabled: bool) -> Self {
        Self {
            use_zstd: zstd_repodata_enabled,
            ..self
        }
    }

    /// Whether downloading repodata as `.bz2` files is enabled.
    pub fn with_bz2_repodata_enabled(self, bz2_repodata_enabled: bool) -> Self {
        Self {
            use_bz2: bz2_repodata_enabled,
            ..self
        }
    }

    /// Whether downloading sharded repodata is enabled.
    pub fn with_sharded_repodata_enabled(self, sharded_repodata_enabled: bool) -> Self {
        Self {
            use_sharded: sharded_repodata_enabled,
            ..self
        }
    }

    /// Define the noarch platform
    pub fn with_noarch_build_platform(self, noarch_build_platform: Option<Subdir>) -> Self {
        Self {
            noarch_build_platform,
            ..self
        }
    }

    /// Sets the channel priority to be used when solving environments
    pub fn with_channel_priority(self, channel_priority: ChannelPriority) -> Self {
        Self {
            channel_priority,
            ..self
        }
    }

    /// Set the list of hosts for which SSL certificate verification should be skipped
    pub fn with_allow_insecure_host(self, allow_insecure_host: Option<Vec<String>>) -> Self {
        Self {
            allow_insecure_host,
            ..self
        }
    }

    /// Set whether the environments are externally managed (e.g. by `pixi-build`).
    /// This is only useful for other libraries that build their own environments and only use rattler
    /// to execute scripts / bundle up files.
    pub fn with_environments_externally_managed(
        self,
        environments_externally_managed: bool,
    ) -> Self {
        Self {
            environments_externally_managed,
            ..self
        }
    }

    /// Set the `package-cache` section of the configuration. Its layers are
    /// searched, in order, before the package cache in the cache directory.
    pub fn with_package_cache_config(self, package_cache_config: PackageCacheConfig) -> Self {
        Self {
            package_cache_config,
            ..self
        }
    }

    /// Construct a [`Configuration`] from the builder.
    pub fn finish(self) -> Configuration {
        let cache_dir = self.cache_dir.unwrap_or_else(|| {
            rattler_cache::default_cache_dir().expect("failed to determine default cache directory")
        });
        let client = self.client.unwrap_or_default();
        let package_cache = PackageCache::from_package_cache_config(
            &self.package_cache_config,
            cache_dir.join(rattler_cache::PACKAGE_CACHE_DIR),
        );
        let channel_config = self.channel_config.unwrap_or_else(|| {
            ChannelConfig::default_with_root_dir(
                std::env::current_dir().unwrap_or_else(|_err| PathBuf::from("/")),
            )
        });
        // `SourceConfig::from` keeps `missing_shards_are_empty` false: we solve
        // against the full cached repodata, so a missing shard should surface
        // as an error rather than "no records".
        let source_config = |config: RepodataChannelConfig| {
            let source = SourceConfig::from(config);
            SourceConfig {
                zstd_enabled: source.zstd_enabled && self.use_zstd,
                bz2_enabled: source.bz2_enabled && self.use_bz2,
                sharded_enabled: source.sharded_enabled && self.use_sharded,
                ..source
            }
        };
        let repodata_gateway = Gateway::builder()
            .with_cache_dir(cache_dir.join(rattler_cache::REPODATA_CACHE_DIR))
            .with_package_cache(package_cache.clone())
            .with_client(client.get_client().clone())
            .with_channel_config(rattler_repodata_gateway::ChannelConfig {
                default: source_config(self.repodata_config.default.clone()),
                per_channel: self
                    .repodata_config
                    .per_channel
                    .iter()
                    .map(|(url, config)| {
                        let config = config.merge(self.repodata_config.default.clone());
                        (url.clone(), source_config(config))
                    })
                    .collect(),
            })
            .finish();

        let test_strategy = match self.no_test {
            true => TestStrategy::Skip,
            false => self.test_strategy,
        };

        Configuration {
            fancy_log_handler: self.fancy_log_handler.unwrap_or_default(),
            client,
            source_cache: None, // Built lazily on first use
            runner: self
                .runner
                .unwrap_or_else(|| Arc::new(LocalRunner::default())),
            no_clean: self.no_clean,
            test_strategy,
            use_zstd: self.use_zstd,
            use_bz2: self.use_bz2,
            use_sharded: self.use_sharded,
            skip_existing: self.skip_existing,
            noarch_build_platform: self.noarch_build_platform,
            channel_config,
            compression_threads: self.compression_threads,
            io_concurrency_limit: self.io_concurrency_limit,
            max_concurrent_downloads: self.max_concurrent_downloads,
            solve_semaphore: Arc::new(tokio::sync::Semaphore::new(self.max_concurrent_solves)),
            package_cache,
            repodata_gateway,
            displayed_channel_notices: Arc::new(Mutex::new(HashSet::new())),
            channel_priority: self.channel_priority,
            allow_insecure_host: self.allow_insecure_host,
            continue_on_failure: self.continue_on_failure,
            parallel_builds: self.parallel_builds,
            jobserver: None,
            output_dir_lock: Arc::default(),
            error_prefix_in_binary: self.error_prefix_in_binary,
            error_overlapping_files: self.error_overlapping_files,
            error_unused_staging_files: self.error_unused_staging_files,
            allow_symlinks_on_windows: self.allow_symlinks_on_windows,
            allow_absolute_license_paths: self.allow_absolute_license_paths,
            environments_externally_managed: self.environments_externally_managed,
        }
    }
}

/// Error type for S3 credential resolution
#[cfg(feature = "s3")]
#[derive(Debug, Error)]
pub enum S3CredentialError {
    /// Failed to get authentication storage
    #[error("Failed to get authentication storage: {0}")]
    AuthStorageError(#[from] AuthenticationStorageError),

    /// Failed to load credentials from AWS SDK
    #[error("Failed to load credentials from AWS SDK: {0}")]
    SdkError(#[from] rattler_s3::FromSDKError),

    /// No credentials found
    #[error(
        "No S3 credentials found for bucket '{bucket}'. Please configure credentials via `rattler auth` or AWS environment variables."
    )]
    NoCredentials {
        /// The bucket name
        bucket: String,
    },
}

/// Resolve S3 credentials for the given bucket URL.
///
/// This function tries to resolve S3 credentials in the following order:
/// 1. If S3 config is present for the bucket in the configuration, use it with auth storage
/// 2. Fall back to AWS SDK default credential chain
///
/// # Arguments
/// * `s3_config` - S3 middleware configuration (from rattler config)
/// * `auth_file` - Optional path to an authentication file
/// * `bucket_url` - The S3 bucket URL to resolve credentials for
#[cfg(feature = "s3")]
pub async fn resolve_s3_credentials(
    s3_config: &HashMap<String, s3_middleware::S3Config>,
    auth_file: Option<PathBuf>,
    bucket_url: &Url,
) -> Result<rattler_s3::S3CredentialSource, S3CredentialError> {
    let bucket_name = bucket_url.host_str().unwrap_or_default();

    // Check if we have custom S3 config for this bucket
    if let Some(config) = s3_config.get(bucket_name)
        && let s3_middleware::S3Config::Custom {
            endpoint_url,
            region,
            addressing_style,
            ..
        } = config
    {
        // Create S3Credentials from the config
        let s3_creds = rattler_s3::S3Credentials {
            endpoint_url: endpoint_url.clone(),
            region: region.clone(),
            addressing_style: *addressing_style,
            access_key_id: None,
            secret_access_key: None,
            session_token: None,
        };

        // Try to resolve with auth storage
        let auth_storage = get_auth_store(auth_file.clone())?;
        if let Some(resolved) = s3_creds.resolve(bucket_url, &auth_storage) {
            tracing::debug!(
                "Resolved S3 credentials for bucket '{}' from config + auth storage",
                bucket_name
            );
            return Ok(resolved.into());
        }
    }

    // Fall back to AWS SDK default credential chain
    tracing::debug!(
        "Using AWS SDK default credential chain for bucket '{}'",
        bucket_name
    );
    let source = rattler_s3::S3CredentialSource::from_sdk().await?;
    Ok(source)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::ParallelBuilds;

    fn n(value: usize) -> NonZeroUsize {
        NonZeroUsize::new(value).unwrap()
    }

    #[test]
    fn parallel_builds_parse_builds_and_optional_jobs() {
        assert_eq!(
            "4".parse::<ParallelBuilds>(),
            Ok(ParallelBuilds {
                max_builds: n(4),
                jobserver_jobs: None
            })
        );
        assert_eq!(
            "4:20".parse::<ParallelBuilds>(),
            Ok(ParallelBuilds {
                max_builds: n(4),
                jobserver_jobs: Some(n(20))
            })
        );
        assert_eq!(
            "4:20".parse::<ParallelBuilds>().unwrap().to_string(),
            "4:20"
        );
        assert_eq!(ParallelBuilds::default().to_string(), "1");
    }

    #[test]
    fn parallel_builds_reject_zero_and_garbage() {
        for input in ["0", "4:0", "", "4:", ":20", "a", "4:b", "4:20:1"] {
            assert!(
                input.parse::<ParallelBuilds>().is_err(),
                "`{input}` should not parse"
            );
        }
    }
}
