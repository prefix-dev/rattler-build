//! Command-line options.

use std::{collections::HashMap, error::Error, path::PathBuf, str::FromStr};

use clap::{Parser, ValueEnum, builder::ArgPredicate, crate_version};
use clap_complete::{Generator, shells};
use clap_complete_nushell::Nushell;
use clap_verbosity_flag::{InfoLevel, Verbosity};
use miette::IntoDiagnostic;
use rattler_build_script::{SandboxArguments, SandboxConfiguration};
use rattler_conda_types::{
    ChannelSpecifier, MultiChannels, NamedChannelOrUrl, Subdir,
    compression_level::CompressionLevel, package::CondaArchiveType,
};
use rattler_config::config::{
    build::PackageFormatAndCompression, concurrency::ConcurrencyConfig,
    package_cache::PackageCacheConfig, proxy::ProxyConfig, repodata_config::RepodataConfig,
    tls::TlsRootCerts,
};
use rattler_networking::mirror_middleware;
#[cfg(feature = "s3")]
use rattler_networking::s3_middleware;
use rattler_solve::ChannelPriority;
use rattler_upload::upload::opt::UploadOpts;
use serde_json::{Value, json};
use url::Url;

use crate::{
    config::Config,
    console_utils::{Color, LogStyle},
    tool_configuration::{
        self, Configuration, ConfigurationBuilder, ContinueOnFailure, ParallelBuilds, SkipExisting,
        TestStrategy,
    },
};
#[cfg(feature = "recipe-generation")]
use rattler_build_recipe_generator::GenerateRecipeOpts;

/// Build-only options that are not shared with the publish command.
#[derive(Parser, Clone)]
pub struct BuildOnlyOpts {
    /// Override the build number for all outputs (defaults to the build number in the recipe)
    #[arg(long, help_heading = "Modifying result")]
    pub build_num: Option<u64>,

    /// Prefix to prepend to the auto-generated build string
    /// (e.g. `--build-string-prefix my_prefix` produces `my_prefix_h1234_0`)
    #[arg(long, help_heading = "Modifying result", value_parser = parse_build_string_prefix)]
    pub build_string_prefix: Option<String>,

    #[allow(missing_docs)]
    #[clap(flatten)]
    pub build: BuildOpts,
}

/// Application subcommands.
#[derive(Parser)]
#[allow(clippy::large_enum_variant)]
pub enum SubCommands {
    /// Build a package from a recipe
    Build(BuildOnlyOpts),

    /// Publish packages to a channel.
    /// This command builds packages from recipes (or uses already built packages),
    /// uploads them to a channel, and runs indexing.
    Publish(PublishOpts),

    /// Run a test for a single package
    ///
    /// This creates a temporary directory, copies the package file into it, and
    /// then runs the indexing. It then creates a test environment that
    /// installs the package and any extra dependencies specified in the
    /// package test dependencies file.
    ///
    /// With the activated test environment, the packaged test files are run:
    ///
    /// * `info/test/run_test.sh` or `info/test/run_test.bat` on Windows
    /// * `info/test/run_test.py`
    ///
    /// These test files are written at "package creation time" and are part of
    /// the package.
    Test(TestOpts),

    /// Rebuild a package from a package file instead of a recipe.
    Rebuild(RebuildOpts),

    /// Upload a package
    Upload(UploadOpts),

    /// Generate shell completion script
    Completion(ShellCompletion),

    #[cfg(feature = "recipe-generation")]
    /// Generate a recipe from PyPI, CRAN, CPAN, or LuaRocks
    GenerateRecipe(GenerateRecipeOpts),

    /// Handle authentication to external channels
    Auth(rattler::cli::auth::Args),

    /// Debug a recipe build
    Debug(DebugArgs),

    /// Package-related subcommands
    #[command(subcommand)]
    Package(PackageCommands),

    /// Bump a recipe to a new version
    ///
    /// This command updates the version and SHA256 checksum(s) in a recipe file.
    /// It can either use a specified version or auto-detect the latest version
    /// from supported providers (GitHub, PyPI, crates.io).
    BumpRecipe(BumpRecipeOpts),

    /// Migrate a recipe from the deprecated `cache:` format to `staging:` outputs
    MigrateRecipe(MigrateRecipeOpts),

    /// Download all sources of a recipe without building it
    ///
    /// Renders the recipe, fetches every source (including the sources of
    /// staging outputs) into the source cache (`<output-dir>/src_cache`) and
    /// prints a JSON document that maps each output to the on-disk location
    /// of its pristine (unpatched) sources. No build scripts are executed and
    /// no dependencies are resolved, so the sources can be inspected before
    /// running the recipe. A subsequent build re-uses the cached sources.
    FetchSources(FetchSourcesOpts),
}

/// Arguments for the `debug` command.
///
/// A subcommand is always required. Use `debug setup` to prepare a debug
/// environment from a recipe, `debug shell` to enter an existing one
/// interactively, and `debug run` to execute the build script
/// non-interactively.
#[derive(Parser)]
#[command(subcommand_required = true, arg_required_else_help = true)]
pub struct DebugArgs {
    /// The debug subcommand to run.
    #[command(subcommand)]
    pub subcommand: DebugSubCommands,
}

/// Debug subcommands
#[derive(Parser)]
pub enum DebugSubCommands {
    /// Set up a debug environment from a recipe.
    ///
    /// Resolves dependencies, downloads sources, applies patches, installs
    /// build/host environments, and creates the build script — then stops.
    /// Use `debug shell` or `debug run` afterwards to work in the environment.
    Setup(DebugSetupOpts),

    /// Open an interactive debug shell in an existing build environment.
    ///
    /// By default, reads the work directory from the last build in
    /// rattler-build-log.txt. You can also specify --work-dir explicitly.
    Shell(DebugShellOpts),

    /// Install additional packages into the host prefix
    ///
    /// This command resolves and installs the specified packages into the host
    /// environment of an existing debug build. Useful for iterating on
    /// dependencies without re-running the full debug setup.
    HostAdd(DebugEnvAddOpts),

    /// Install additional packages into the build prefix
    ///
    /// This command resolves and installs the specified packages into the build
    /// environment of an existing debug build. Useful for adding build tools
    /// without re-running the full debug setup.
    BuildAdd(DebugEnvAddOpts),

    /// Print the work directory path.
    ///
    /// Prints the absolute path to the work directory from the last debug
    /// setup (or the directory given by --work-dir). Useful for scripts and
    /// AI agents that need to locate the build directory.
    Workdir(DebugWorkdirOpts),

    /// Re-run the build script in an existing debug environment.
    ///
    /// Sources `build_env.sh` and executes `conda_build.sh` (or `.bat` on
    /// Windows). Use --trace to enable `bash -x` for verbose output.
    /// The exit code of the build script is propagated.
    Run(DebugRunOpts),

    /// Create a patch from changes in the work directory.
    ///
    /// Generates a unified diff between the original sources and your
    /// modifications. The patch file is written to the recipe directory
    /// so you can add it to the recipe's `patches:` list.
    CreatePatch(CreatePatchOpts),
}

/// Options for the `debug setup` command.
#[derive(Parser, Debug, Clone)]
pub struct DebugSetupOpts {
    /// Recipe file or directory to debug
    #[arg(short, long, default_value = ".")]
    pub recipe: PathBuf,

    /// The target platform to build for
    #[arg(long)]
    pub target_platform: Option<Subdir>,

    /// The host platform to build for (defaults to target_platform)
    #[arg(long)]
    pub host_platform: Option<Subdir>,

    /// The build platform to build for (defaults to current platform)
    #[arg(long)]
    pub build_platform: Option<Subdir>,

    /// Channels to use when building.
    /// A multichannel can be given by its name in the `multichannels`
    /// configuration or inline as `NAME=CHANNEL,CHANNEL,...`; its channels
    /// share one priority tier when solving.
    #[arg(short = 'c', long = "channel")]
    pub channels: Option<Vec<ChannelSpecifier>>,

    /// Name of the specific output to debug (only required when a recipe has
    /// multiple outputs)
    #[arg(long)]
    pub output_name: Option<String>,

    /// Variant configuration files for the build.
    #[arg(short = 'm', long)]
    pub variant_config: Option<Vec<PathBuf>>,

    /// Override specific variant values (e.g. --variant python=3.12 or --variant
    /// python=3.12,3.11). Multiple values separated by commas will create multiple
    /// build variants.
    #[arg(long = "variant", value_parser = parse_variant_override, action = clap::ArgAction::Append)]
    pub variant_overrides: Vec<(String, Vec<String>)>,

    /// Do not read the `variants.yaml` file next to a recipe.
    #[arg(long)]
    pub ignore_recipe_variants: bool,

    /// Common options (provides --output-dir among others)
    #[clap(flatten)]
    pub common: CommonOpts,
}

/// Options for the `fetch-sources` command.
#[derive(Parser, Debug, Clone)]
pub struct FetchSourcesOpts {
    /// Recipe file or directory
    #[arg(short, long, default_value = ".")]
    pub recipe: PathBuf,

    /// The target platform to render the recipe for
    #[arg(long)]
    pub target_platform: Option<Subdir>,

    /// The host platform to render the recipe for (defaults to target_platform)
    #[arg(long)]
    pub host_platform: Option<Subdir>,

    /// The build platform to render the recipe for (defaults to current platform)
    #[arg(long)]
    pub build_platform: Option<Subdir>,

    /// Only fetch the sources of the output with this name
    #[arg(long)]
    pub output_name: Option<String>,

    /// Variant configuration files for the build.
    #[arg(short = 'm', long)]
    pub variant_config: Option<Vec<PathBuf>>,

    /// Override specific variant values (e.g. --variant python=3.12 or --variant
    /// python=3.12,3.11). Multiple values separated by commas will create multiple
    /// build variants.
    #[arg(long = "variant", value_parser = parse_variant_override, action = clap::ArgAction::Append)]
    pub variant_overrides: Vec<(String, Vec<String>)>,

    /// Do not read the `variants.yaml` file next to a recipe.
    #[arg(long)]
    pub ignore_recipe_variants: bool,

    /// Write the JSON result to this file instead of stdout
    #[arg(long)]
    pub json_output: Option<PathBuf>,

    /// Common options (provides --output-dir among others)
    #[clap(flatten)]
    pub common: CommonOpts,
}

/// Options for the `debug shell` command.
#[derive(Parser, Debug, Clone)]
pub struct DebugShellOpts {
    /// Work directory to use (reads from last build in rattler-build-log.txt
    /// if not specified)
    #[arg(long)]
    pub work_dir: Option<PathBuf>,

    /// Common options (provides --output-dir among others)
    #[clap(flatten)]
    pub common: CommonOpts,
}

/// Options for the `debug workdir` command.
#[derive(Parser, Debug, Clone)]
pub struct DebugWorkdirOpts {
    /// Work directory to use (reads from last build in rattler-build-log.txt
    /// if not specified)
    #[arg(long)]
    pub work_dir: Option<PathBuf>,

    /// Common options (provides --output-dir among others)
    #[clap(flatten)]
    pub common: CommonOpts,
}

/// Options for the `debug run` command.
#[derive(Parser, Debug, Clone)]
pub struct DebugRunOpts {
    /// Work directory to use (reads from last build in rattler-build-log.txt
    /// if not specified)
    #[arg(long)]
    pub work_dir: Option<PathBuf>,

    /// Enable shell tracing (bash -x) for verbose build output
    #[arg(long)]
    pub trace: bool,

    /// Common options (provides --output-dir among others)
    #[clap(flatten)]
    pub common: CommonOpts,
}

/// Options for `debug host-add` and `debug build-add`
#[derive(Parser, Debug, Clone)]
pub struct DebugEnvAddOpts {
    /// Package specs to install (e.g. "python>=3.11", "cmake", "numpy 1.26.*")
    #[arg(required = true)]
    pub specs: Vec<String>,

    /// Channels to search for packages in.
    /// A multichannel can be given by its name in the `multichannels`
    /// configuration or inline as `NAME=CHANNEL,CHANNEL,...`; its channels
    /// share one priority tier when solving.
    #[arg(short = 'c', long = "channel")]
    pub channels: Option<Vec<ChannelSpecifier>>,

    /// Work directory to use (reads from last build in rattler-build-log.txt if not specified)
    #[arg(long)]
    pub work_dir: Option<PathBuf>,

    /// Output directory containing rattler-build-log.txt
    #[arg(short, long, default_value = "./output")]
    pub output_dir: PathBuf,

    /// Path to an auth-file to read authentication information from
    #[clap(long, env = "RATTLER_AUTH_FILE", hide = true)]
    pub auth_file: Option<PathBuf>,
}

/// Package-related subcommands.
#[derive(Parser, Debug, Clone)]
pub enum PackageCommands {
    /// Inspect and display information about a built package
    Inspect(InspectOpts),
    /// Extract a conda package to a directory
    Extract(ExtractOpts),
    /// Sign Sigstore attestations for already-built packages without uploading them
    ///
    /// Uses the ambient OIDC identity of the CI job (e.g. GitHub Actions with
    /// `id-token: write`) to sign a conda publish attestation
    /// (`https://schemas.conda.org/attestations-publish-1.schema.json`) for each
    /// package. The Sigstore bundle is written next to the package as
    /// `<filename>.sigstore.json` and can optionally be stored in GitHub's
    /// attestation API, so a channel can retrieve it later by the package's
    /// SHA-256 digest.
    #[cfg(feature = "sigstore")]
    Attest(AttestOpts),
}

/// Shell completion options.
#[derive(Parser)]
pub struct ShellCompletion {
    /// Specifies the shell for which the completions should be generated
    #[arg(short, long)]
    pub shell: Shell,
}

/// Defines the shells for which we can provide completions
#[allow(clippy::enum_variant_names)]
#[derive(ValueEnum, Clone, Debug, Copy, Eq, Hash, PartialEq)]
pub enum Shell {
    /// Bourne Again SHell (bash)
    Bash,
    /// Elvish shell
    Elvish,
    /// Friendly Interactive SHell (fish)
    Fish,
    /// Nushell
    Nushell,
    /// PowerShell
    Powershell,
    /// Z SHell (zsh)
    Zsh,
}

impl Generator for Shell {
    fn file_name(&self, name: &str) -> String {
        match self {
            Shell::Bash => shells::Bash.file_name(name),
            Shell::Elvish => shells::Elvish.file_name(name),
            Shell::Fish => shells::Fish.file_name(name),
            Shell::Nushell => Nushell.file_name(name),
            Shell::Powershell => shells::PowerShell.file_name(name),
            Shell::Zsh => shells::Zsh.file_name(name),
        }
    }

    fn generate(&self, cmd: &clap::Command, buf: &mut dyn std::io::Write) {
        match self {
            Shell::Bash => shells::Bash.generate(cmd, buf),
            Shell::Elvish => shells::Elvish.generate(cmd, buf),
            Shell::Fish => shells::Fish.generate(cmd, buf),
            Shell::Nushell => Nushell.generate(cmd, buf),
            Shell::Powershell => shells::PowerShell.generate(cmd, buf),
            Shell::Zsh => shells::Zsh.generate(cmd, buf),
        }
    }
}

#[allow(missing_docs)]
#[derive(Parser)]
#[clap(version = crate_version!())]
pub struct App {
    /// Subcommand.
    #[clap(subcommand)]
    pub subcommand: Option<SubCommands>,

    /// Enable verbose logging.
    #[command(flatten)]
    pub verbose: Verbosity<InfoLevel>,

    /// Logging style
    #[clap(
        long,
        env = "RATTLER_BUILD_LOG_STYLE",
        default_value = "fancy",
        global = true
    )]
    pub log_style: LogStyle,

    /// Wrap log lines at the terminal width.
    /// This is automatically disabled on CI (by detecting the `CI` environment variable).
    #[clap(
        long,
        env = "RATTLER_BUILD_WRAP_LOG_LINES",
        default_missing_value = "true",
        num_args = 0..=1,
        global = true
    )]
    pub wrap_log_lines: Option<bool>,

    /// The Rattler-Build configuration file to use.
    /// If not set, configuration is loaded from the default locations
    /// (the system-wide and global pixi configuration files as well as
    /// rattler-build's own configuration files)
    #[arg(long, global = true)]
    pub config_file: Option<PathBuf>,

    /// Do not load any configuration.
    /// Disables the automatic discovery of pixi/rattler-build configuration
    /// files so that only built-in defaults and command-line arguments are
    /// used (the behavior of rattler-build versions before default config
    /// discovery was added). Mutually exclusive with `--config-file`.
    #[arg(long, global = true, conflicts_with = "config_file")]
    pub no_config: bool,

    /// Enable or disable colored output from Rattler-Build.
    /// Also honors the `CLICOLOR` and `CLICOLOR_FORCE` environment variable.
    #[clap(
        long,
        env = "RATTLER_BUILD_COLOR",
        default_value = "auto",
        global = true
    )]
    pub color: Color,
}

/// Common opts that are shared between [`Rebuild`] and [`Build`]` subcommands
#[derive(Parser, Clone, Debug, Default)]
pub struct CommonOpts {
    /// Output directory for build artifacts.
    #[clap(
        long,
        env = "CONDA_BLD_PATH",
        verbatim_doc_comment,
        help_heading = "Modifying result"
    )]
    pub output_dir: Option<PathBuf>,

    /// Enable support for repodata.json.zst
    #[clap(long, env = "RATTLER_ZSTD", default_value = "true", hide = true)]
    pub use_zstd: bool,

    /// Enable support for repodata.json.bz2
    #[clap(long, env = "RATTLER_BZ2", default_value = "true", hide = true)]
    pub use_bz2: bool,

    /// Enable support for sharded repodata
    #[clap(long, env = "RATTLER_SHARDED", default_value = "true", hide = true)]
    pub use_sharded: bool,

    /// Enable experimental features
    #[arg(long, env = "RATTLER_BUILD_EXPERIMENTAL")]
    pub experimental: bool,

    /// Enable V3 recipe fields and MatchSpec syntax
    #[arg(long)]
    pub v3: bool,

    /// List of hosts for which SSL certificate verification should be skipped
    #[arg(long, value_delimiter = ',')]
    pub allow_insecure_host: Option<Vec<String>>,

    /// Path to an auth-file to read authentication information from
    #[clap(long, env = "RATTLER_AUTH_FILE", hide = true)]
    pub auth_file: Option<PathBuf>,

    /// Channel priority to use when solving
    #[arg(long)]
    pub channel_priority: Option<ChannelPriorityWrapper>,
}

#[derive(Clone, Debug)]
#[allow(missing_docs)]
pub struct CommonData {
    pub output_dir: PathBuf,
    pub experimental: bool,
    pub v3: bool,
    pub auth_file: Option<PathBuf>,
    pub channel_priority: ChannelPriority,
    #[cfg(feature = "s3")]
    pub s3_config: HashMap<String, s3_middleware::S3Config>,
    pub mirror_config: HashMap<Url, Vec<mirror_middleware::Mirror>>,
    pub allow_insecure_host: Option<Vec<String>>,
    pub use_zstd: bool,
    pub use_bz2: bool,
    pub use_sharded: bool,
    pub exclude_newer: Option<rattler_config::config::exclude_newer::ExcludeNewerConfig>,
    pub package_cache: PackageCacheConfig,
    pub tls_no_verify: bool,
    pub tls_root_certs: Option<TlsRootCerts>,
    pub proxy_config: ProxyConfig,
    pub repodata_config: RepodataConfig,
    pub concurrency: ConcurrencyConfig,
    /// The multichannel definitions of the configuration, which channel names
    /// are resolved against.
    pub multichannels: MultiChannels,
}

impl CommonData {
    /// Create a new instance of `CommonData`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        output_dir: Option<PathBuf>,
        experimental: bool,
        v3: bool,
        auth_file: Option<PathBuf>,
        config: Config,
        channel_priority: Option<ChannelPriority>,
        allow_insecure_host: Option<Vec<String>>,
        use_zstd: bool,
        use_bz2: bool,
        use_sharded: bool,
    ) -> Self {
        // mirror config
        // todo: this is a duplicate in pixi and pixi-pack: do it like in `compute_s3_config`
        let mut mirror_config = HashMap::new();
        tracing::debug!("Using mirrors: {:?}", config.mirrors);

        fn ensure_trailing_slash(url: &url::Url) -> url::Url {
            if url.path().ends_with('/') {
                url.clone()
            } else {
                // Do not use `join` because it removes the last element
                format!("{}/", url)
                    .parse()
                    .expect("Failed to add trailing slash to URL")
            }
        }

        for (key, value) in &config.mirrors {
            let mut mirrors = Vec::new();
            for v in value {
                mirrors.push(mirror_middleware::Mirror {
                    url: ensure_trailing_slash(v),
                    no_bz2: false,
                    no_zstd: false,
                    max_failures: None,
                });
            }
            mirror_config.insert(ensure_trailing_slash(key), mirrors);
        }

        #[cfg(feature = "s3")]
        let s3_config = rattler_networking::s3_middleware::compute_s3_config(&config.s3_options.0);

        Self {
            output_dir: output_dir.unwrap_or_else(|| PathBuf::from("./output")),
            experimental,
            v3,
            auth_file: auth_file.or_else(|| config.authentication_override_file.clone()),
            #[cfg(feature = "s3")]
            s3_config,
            mirror_config,
            channel_priority: channel_priority.unwrap_or(ChannelPriority::Strict),
            allow_insecure_host,
            use_zstd,
            use_bz2,
            use_sharded,
            exclude_newer: config.exclude_newer.clone(),
            package_cache: config.package_cache.clone(),
            tls_no_verify: config.tls_no_verify.unwrap_or(false),
            tls_root_certs: config.tls_root_certs,
            proxy_config: config.proxy_config.clone(),
            repodata_config: config.repodata_config.clone(),
            concurrency: config.concurrency.clone(),
            multichannels: config.multichannels.clone(),
        }
    }

    /// A tool configuration builder with the HTTP client, channel, repodata,
    /// package cache, and concurrency settings of these options.
    pub fn tool_config_builder(&self) -> miette::Result<ConfigurationBuilder> {
        let proxies =
            rattler_networking::proxy::proxies_from_config(&self.proxy_config).into_diagnostic()?;
        let client = tool_configuration::reqwest_client_builder(
            self.auth_file.clone(),
            #[cfg(feature = "s3")]
            self.s3_config.clone(),
            self.mirror_config.clone(),
            self.allow_insecure_host.clone(),
        )
        .into_diagnostic()?
        .tls_no_verify(self.tls_no_verify)
        .webpki_roots(self.tls_root_certs == Some(TlsRootCerts::Webpki))
        .proxies(proxies)
        .build();
        // `downloads` has no unset state; treat its default as unset so the
        // I/O concurrency limit keeps capping requests.
        let max_concurrent_downloads = (self.concurrency.downloads
            != ConcurrencyConfig::default().downloads)
            .then_some(self.concurrency.downloads);

        Ok(Configuration::builder()
            .with_reqwest_client(client)
            .with_channel_priority(self.channel_priority)
            .with_allow_insecure_host(self.allow_insecure_host.clone())
            .with_zstd_repodata_enabled(self.use_zstd)
            .with_bz2_repodata_enabled(self.use_bz2)
            .with_sharded_repodata_enabled(self.use_sharded)
            .with_repodata_config(self.repodata_config.clone())
            .with_package_cache_config(self.package_cache.clone())
            .with_max_concurrent_downloads(max_concurrent_downloads)
            .with_max_concurrent_solves(self.concurrency.solves))
    }

    /// Create from CLI options and config file
    pub fn from_opts_and_config(value: CommonOpts, config: Config) -> Self {
        Self::new(
            value.output_dir,
            value.experimental,
            value.v3,
            value.auth_file,
            config,
            value.channel_priority.map(|c| c.value),
            value.allow_insecure_host,
            value.use_zstd,
            value.use_bz2,
            value.use_sharded,
        )
    }
}

/// Container for rattler_solver::ChannelPriority so that it can be parsed
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChannelPriorityWrapper {
    /// The ChannelPriority value to be used when building the Configuration
    pub value: ChannelPriority,
}

impl FromStr for ChannelPriorityWrapper {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "strict" => Ok(ChannelPriorityWrapper {
                value: ChannelPriority::Strict,
            }),
            "disabled" => Ok(ChannelPriorityWrapper {
                value: ChannelPriority::Disabled,
            }),
            _ => Err("Channel priority must be either 'strict' or 'disabled'".to_string()),
        }
    }
}

/// Build options.
#[derive(Parser, Clone, Default)]
pub struct BuildOpts {
    /// The recipe file or directory containing `recipe.yaml`. Defaults to the
    /// current directory.
    #[arg(
        short,
        long = "recipe",
        default_value = ".",
        default_value_if("recipe_dir", ArgPredicate::IsPresent, None),
        conflicts_with = "recipe_dir"
    )]
    pub recipes: Vec<PathBuf>,

    /// The directory that contains recipes.
    #[arg(long, value_parser = is_dir, conflicts_with = "recipes")]
    pub recipe_dir: Option<PathBuf>,

    /// Build only the specified package and outputs needed to build it. Runtime
    /// and explicit test dependencies are also included unless tests are skipped.
    #[arg(long)]
    pub up_to: Option<String>,

    /// The build platform to use for the build (e.g. for building with
    /// emulation, or rendering).
    #[arg(long)]
    pub build_platform: Option<Subdir>,

    /// The target platform for the build.
    #[arg(long)]
    pub target_platform: Option<Subdir>,

    /// The host platform for the build. If set, it will be used to determine
    /// also the target_platform (as long as it is not noarch).
    #[arg(long)]
    pub host_platform: Option<Subdir>,

    /// Add a channel to search for dependencies in.
    /// A multichannel can be given by its name in the `multichannels`
    /// configuration or inline as `NAME=CHANNEL,CHANNEL,...`; its channels
    /// share one priority tier when solving.
    #[arg(short = 'c', long = "channel")]
    pub channels: Option<Vec<ChannelSpecifier>>,

    /// Variant configuration files for the build.
    #[arg(short = 'm', long)]
    pub variant_config: Option<Vec<PathBuf>>,

    /// Override specific variant values (e.g. --variant python=3.12 or --variant python=3.12,3.11).
    /// Multiple values separated by commas will create multiple build variants.
    #[arg(long = "variant", value_parser = parse_variant_override, action = clap::ArgAction::Append)]
    pub variant_overrides: Vec<(String, Vec<String>)>,

    /// Do not read the `variants.yaml` file next to a recipe.
    #[arg(long)]
    pub ignore_recipe_variants: bool,

    /// Render the recipe files without executing the build.
    /// Outputs that `--skip-existing` would skip are left out.
    #[arg(long)]
    pub render_only: bool,

    /// Render the recipe files with solving dependencies.
    #[arg(long, requires("render_only"))]
    pub with_solve: bool,

    /// Keep intermediate build artifacts after the build.
    #[arg(long)]
    pub keep_build: bool,

    /// Don't use build id(timestamp) when creating build directory name.
    #[arg(long)]
    pub no_build_id: bool,

    /// The package format to use for the build. Can be one of `tar-bz2` or
    /// `conda`. You can also add a compression level to the package format,
    /// e.g. `tar-bz2:<number>` (from 1 to 9) or `conda:<number>` (from -7 to
    /// 22).
    #[arg(long, help_heading = "Modifying result", verbatim_doc_comment)]
    pub package_format: Option<PackageFormatAndCompression>,

    #[arg(long)]
    /// The number of threads to use for compression (only relevant when also
    /// using `--package-format conda`)
    pub compression_threads: Option<u32>,

    #[arg(long, env = "RATTLER_IO_CONCURRENCY_LIMIT")]
    /// The maximum number of concurrent I/O operations to use when installing packages
    /// This can be controlled by the `RATTLER_IO_CONCURRENCY_LIMIT` environment variable
    /// Defaults to 8 times the number of CPUs
    pub io_concurrency_limit: Option<usize>,

    /// Don't store the recipe in the final package
    #[arg(long, help_heading = "Modifying result")]
    pub no_include_recipe: bool,

    /// Do not run tests after building (deprecated, use `--test=skip` instead)
    #[arg(long, help_heading = "Modifying result", hide = true)]
    pub no_test: bool,

    /// The strategy to use for running tests
    #[arg(long, help_heading = "Modifying result")]
    pub test: Option<TestStrategy>,

    /// Don't force colors in the output of the build script
    #[arg(long, default_value = "true", help_heading = "Modifying result")]
    pub color_build_log: bool,

    /// Environment isolation mode for build scripts.
    /// `strict` (default): clean environment with normalized locale, HOME, USER etc.
    /// `conda-build`: match conda-build behavior (forward CFLAGS, LDFLAGS, LANG, HOME etc.)
    /// `none`: inherit the entire host environment
    #[arg(long, default_value = "strict", help_heading = "Modifying result")]
    pub env_isolation: rattler_build_script::EnvironmentIsolation,

    #[allow(missing_docs)]
    #[clap(flatten)]
    pub common: CommonOpts,

    /// Whether to skip packages that already exist in any channel
    /// If set to `none`, do not skip any packages, default when not specified.
    /// If set to `local`, only skip packages that already exist locally,
    /// default when using `--skip-existing`. If set to `all`, skip packages
    /// that already exist in any channel.
    #[arg(long, default_missing_value = "local", num_args = 0..=1, help_heading = "Modifying result"
    )]
    pub skip_existing: Option<SkipExisting>,

    /// Define a "noarch platform" for which the noarch packages will be built
    /// for. The noarch builds will be skipped on the other platforms.
    #[arg(long, help_heading = "Modifying result")]
    pub noarch_build_platform: Option<Subdir>,

    /// Extra metadata to include in about.json
    #[arg(long, value_parser = parse_key_val)]
    pub extra_meta: Option<Vec<(String, Value)>>,

    #[allow(missing_docs)]
    #[clap(flatten)]
    pub sandbox_arguments: SandboxArguments,

    /// Write a markdown summary to the specified file (appends to the file).
    /// Useful for generating PR comments or custom reports.
    #[arg(long, help_heading = "Modifying result")]
    pub markdown_summary: Option<PathBuf>,

    /// Continue building even if (one) of the packages fails to build.
    /// This is useful when building many packages with `--recipe-dir`.
    /// With `=skip-dependents`, also skip every package that needs a package
    /// whose build failed in this run (as a build or host dependency, or
    /// through their run dependencies), instead of building it later against
    /// the configured channels. With `--render-only --with-solve`, leave out
    /// the outputs whose dependencies cannot be resolved instead of stopping.
    #[clap(
        long,
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "yes",
        value_name = "MODE"
    )]
    pub continue_on_failure: Option<ContinueOnFailure>,

    /// Build up to BUILDS outputs at the same time, as soon as their
    /// dependencies are available (default: 1). With `:JOBS`, the builds also
    /// share a GNU make jobserver with JOBS job slots (unix only), honoured by
    /// make >= 4.4 and ninja >= 1.13 when the build does not pass its own `-j`;
    /// `CPU_COUNT` is then set to JOBS / BUILDS unless already set.
    #[clap(long, value_name = "BUILDS[:JOBS]")]
    pub parallel_builds: Option<ParallelBuilds>,

    /// Error if the host prefix is detected in any binary files
    #[arg(long, help_heading = "Modifying result")]
    pub error_prefix_in_binary: bool,

    /// Allow symlinks in packages on Windows (defaults to false - symlinks are forbidden on Windows)
    #[arg(long, help_heading = "Modifying result")]
    pub allow_symlinks_on_windows: bool,

    /// Error instead of warn when outputs of one recipe package the same file
    #[arg(long, help_heading = "Modifying result")]
    pub error_overlapping_files: bool,

    /// Error instead of warn when files from a staging cache are not included in any
    /// output that inherits from it
    #[arg(long, help_heading = "Modifying result")]
    pub error_unused_staging_files: bool,

    /// Allow absolute paths in license_file entries (defaults to false)
    #[arg(long, hide = true, help_heading = "Modifying result")]
    pub allow_absolute_license_paths: bool,

    /// Exclude packages newer than this date from the solver, in RFC3339 format (e.g. 2024-03-15T12:00:00Z)
    #[arg(long, help_heading = "Modifying result", value_parser = parse_datetime)]
    pub exclude_newer: Option<jiff::Timestamp>,
}

/// Publish options for the `publish` command.
///
/// This command either builds packages from recipes OR publishes pre-built packages,
/// then uploads them to a specified channel (local or remote), followed by running indexing.
#[derive(Parser, Clone)]
pub struct PublishOpts {
    /// Package files (*.conda, *.tar.bz2) to publish directly, or recipe files (*.yaml) to build and publish.
    /// If .conda or .tar.bz2 files are provided, they will be published directly without building.
    /// If .yaml files are provided, they will be built first, then published.
    /// Use --recipe-dir (from build options below) to scan a directory for recipes instead.
    /// Defaults to "recipe.yaml" in the current directory if not specified.
    #[arg(default_value = "recipe.yaml")]
    pub package_or_recipe: Vec<PathBuf>,

    /// The channel or URL to publish the package to.
    ///
    /// Examples:
    /// - prefix.dev: https://prefix.dev/my-channel
    /// - anaconda.org: https://anaconda.org/my-org
    /// - Cloudsmith: cloudsmith://my-org/my-repository
    /// - S3: s3://my-bucket
    /// - Filesystem: file:///path/to/channel or /path/to/channel
    /// - Quetz: quetz://server.company.com/channel
    /// - Artifactory: artifactory://server.company.com/channel
    ///
    /// Note: This channel is also used as the highest priority channel when solving dependencies.
    #[arg(long = "to", help_heading = "Publishing")]
    pub to: NamedChannelOrUrl,

    /// Override the build number for all outputs.
    /// Use an absolute value (e.g., `--build-number=12`) or a relative bump (e.g., `--build-number=+1`).
    /// When using a relative bump, the highest build number from the target channel is used as the base.
    #[arg(long, help_heading = "Publishing")]
    pub build_number: Option<String>,

    /// Prefix to prepend to the auto-generated build string
    /// (e.g. `--build-string-prefix my_prefix` produces `my_prefix_h1234_0`)
    #[arg(long, help_heading = "Publishing", value_parser = parse_build_string_prefix)]
    pub build_string_prefix: Option<String>,

    /// Force upload even if the package already exists (not recommended - may break lockfiles).
    /// Only works with S3, filesystem, Anaconda.org, and prefix.dev channels.
    #[arg(long, help_heading = "Publishing")]
    pub force: bool,

    /// Automatically generate attestations when uploading to prefix.dev channels.
    /// Only works when uploading to prefix.dev channels with trusted publishing enabled.
    #[arg(long, help_heading = "Publishing")]
    pub generate_attestation: bool,

    /// Build options.
    #[clap(flatten)]
    pub build: BuildOpts,
}

#[allow(missing_docs)]
#[derive(Clone, Debug)]
pub struct PublishData {
    pub to: NamedChannelOrUrl,
    pub build_number: Option<String>,
    pub force: bool,
    pub generate_attestation: bool,
    pub package_files: Vec<PathBuf>,
    pub recipe_paths: Vec<PathBuf>,
    pub build: BuildData,
}

impl PublishData {
    /// Generate a new PublishData struct from PublishOpts and an optional config.
    pub fn from_opts_and_config(opts: PublishOpts, config: Option<Config>) -> Self {
        // Separate package files from recipe paths based on file extension
        let mut package_files = Vec::new();
        let mut recipe_paths = Vec::new();

        // Determine recipe paths from options, in order of priority:
        // 1. --recipe-dir flag
        // 2. --recipe flag (if not at default value)
        // 3. positional arguments
        if let Some(ref recipe_dir) = opts.build.recipe_dir {
            // Use recipe_dir - will be expanded later to find all recipes in the directory
            recipe_paths.push(recipe_dir.clone());
        } else {
            // Check if --recipe was explicitly specified (not just the default ".")
            let default_recipe = PathBuf::from(".");
            let recipe_flag_specified = opts.build.recipes.len() != 1
                || opts.build.recipes.first() != Some(&default_recipe);

            // Check if positional argument is at default value
            let default_positional = PathBuf::from("recipe.yaml");
            let positional_is_default = opts.package_or_recipe.len() == 1
                && opts.package_or_recipe.first() == Some(&default_positional);

            // If --recipe was specified and positional is at default, prefer --recipe
            let paths_to_process = if recipe_flag_specified && positional_is_default {
                opts.build.recipes.clone()
            } else {
                opts.package_or_recipe
            };

            // Process the selected paths
            for path in paths_to_process {
                if path.is_dir() && path.join("recipe.yaml").is_file() {
                    // If it's a directory containing recipe.yaml, treat it as a recipe path
                    recipe_paths.push(path);
                    continue;
                }

                if let Some(ext) = path.extension() {
                    let ext_str = ext.to_string_lossy();
                    if ext_str == "conda" || ext_str == "bz2" {
                        package_files.push(path);
                        continue;
                    } else if ext_str == "yaml" || ext_str == "yml" {
                        recipe_paths.push(path);
                        continue;
                    }
                }

                // If no extension or unrecognized, treat directories as potential recipe dirs
                if path.is_dir() {
                    recipe_paths.push(path);
                }
            }
        }

        // Prepend the --to channel to the list of channels for dependency resolution
        let mut build_opts = opts.build;
        let to_channel = rattler_build_core::publish::resolve_channel_for_repodata(&opts.to);

        // Add the to channel as the first channel (highest priority)
        let to_channel = ChannelSpecifier::Channel(to_channel);
        let channels = if let Some(mut channels) = build_opts.channels.take() {
            channels.insert(0, to_channel);
            Some(channels)
        } else {
            Some(vec![to_channel])
        };

        build_opts.channels = channels;

        let mut build_data = BuildData::from_opts_and_config(build_opts, config);
        build_data.build_string_prefix = opts.build_string_prefix;

        Self {
            to: opts.to,
            build_number: opts.build_number,
            force: opts.force,
            generate_attestation: opts.generate_attestation,
            package_files,
            recipe_paths,
            build: build_data,
        }
    }
}

#[allow(missing_docs)]
#[derive(Clone, Debug)]
pub struct BuildData {
    pub up_to: Option<String>,
    pub build_platform: Subdir,
    pub target_platform: Subdir,
    pub host_platform: Subdir,
    pub channels: Option<Vec<ChannelSpecifier>>,
    /// Whether `channels` was filled from the configuration file's
    /// `default-channels` rather than passed explicitly. Config channels are a
    /// fallback, so they lose against `channel_sources` from a variant config
    /// instead of conflicting with it.
    pub channels_from_config: bool,
    pub variant_config: Vec<PathBuf>,
    pub variant_overrides: HashMap<String, Vec<String>>,
    pub ignore_recipe_variants: bool,
    pub render_only: bool,
    pub with_solve: bool,
    pub keep_build: bool,
    pub no_build_id: bool,
    pub package_format: PackageFormatAndCompression,
    pub compression_threads: Option<u32>,
    pub io_concurrency_limit: usize,
    pub no_include_recipe: bool,
    pub test: TestStrategy,
    pub color_build_log: bool,
    pub env_isolation: rattler_build_script::EnvironmentIsolation,
    pub common: CommonData,
    pub skip_existing: SkipExisting,
    pub noarch_build_platform: Option<Subdir>,
    pub extra_meta: Option<Vec<(String, Value)>>,
    pub sandbox_configuration: Option<SandboxConfiguration>,
    pub continue_on_failure: ContinueOnFailure,
    pub parallel_builds: ParallelBuilds,
    pub error_prefix_in_binary: bool,
    pub allow_symlinks_on_windows: bool,
    pub error_overlapping_files: bool,
    pub error_unused_staging_files: bool,
    pub allow_absolute_license_paths: bool,
    pub exclude_newer: Option<jiff::Timestamp>,
    pub build_num_override: Option<u64>,
    pub build_string_prefix: Option<String>,
    pub markdown_summary: Option<PathBuf>,
}

impl BuildData {
    /// Creates a new instance of `BuildData`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        up_to: Option<String>,
        build_platform: Option<Subdir>,
        target_platform: Option<Subdir>,
        host_platform: Option<Subdir>,
        channels: Option<Vec<ChannelSpecifier>>,
        variant_config: Option<Vec<PathBuf>>,
        variant_overrides: HashMap<String, Vec<String>>,
        ignore_recipe_variants: bool,
        render_only: bool,
        with_solve: bool,
        keep_build: bool,
        no_build_id: bool,
        package_format: Option<PackageFormatAndCompression>,
        compression_threads: Option<u32>,
        io_concurrency_limit: Option<usize>,
        no_include_recipe: bool,
        test: Option<TestStrategy>,
        common: CommonData,
        skip_existing: Option<SkipExisting>,
        noarch_build_platform: Option<Subdir>,
        extra_meta: Option<Vec<(String, Value)>>,
        sandbox_configuration: Option<SandboxConfiguration>,
        env_isolation: rattler_build_script::EnvironmentIsolation,
        continue_on_failure: ContinueOnFailure,
        error_prefix_in_binary: bool,
        allow_symlinks_on_windows: bool,
        error_overlapping_files: bool,
        error_unused_staging_files: bool,
        allow_absolute_license_paths: bool,
        exclude_newer: Option<jiff::Timestamp>,
        build_num_override: Option<u64>,
        build_string_prefix: Option<String>,
        markdown_summary: Option<PathBuf>,
    ) -> Self {
        Self {
            up_to,
            build_platform: build_platform
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            target_platform: target_platform
                .or(host_platform)
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            host_platform: host_platform
                .or(target_platform)
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            channels,
            channels_from_config: false,
            variant_config: variant_config.unwrap_or_default(),
            variant_overrides,
            ignore_recipe_variants,
            render_only,
            with_solve,
            keep_build,
            no_build_id,
            package_format: package_format.unwrap_or(PackageFormatAndCompression {
                archive_type: CondaArchiveType::Conda,
                compression_level: CompressionLevel::Default,
            }),
            compression_threads,
            io_concurrency_limit: io_concurrency_limit.unwrap_or(num_cpus::get() * 8),
            no_include_recipe,
            test: test.unwrap_or_default(),
            color_build_log: true,
            env_isolation,
            common,
            skip_existing: skip_existing.unwrap_or(SkipExisting::None),
            noarch_build_platform,
            extra_meta,
            sandbox_configuration,
            continue_on_failure,
            parallel_builds: ParallelBuilds::default(),
            error_prefix_in_binary,
            allow_symlinks_on_windows,
            error_overlapping_files,
            error_unused_staging_files,
            allow_absolute_license_paths,
            exclude_newer,
            build_num_override,
            build_string_prefix,
            markdown_summary,
        }
    }
}

impl BuildData {
    /// Generate a new BuildData struct from BuildOpts and an optional pixi config.
    /// BuildOpts have higher priority than the pixi config.
    pub fn from_opts_and_config(opts: BuildOpts, config: Option<Config>) -> Self {
        let explicit_channels = opts.channels.is_some();
        let mut build_data = Self::new(
            opts.up_to,
            opts.build_platform,
            opts.target_platform, // todo: read this from config as well
            opts.host_platform,
            opts.channels.or_else(|| {
                config.as_ref().and_then(|config| {
                    config
                        .default_channels
                        .clone()
                        .map(|channels| channels.into_iter().map(Into::into).collect())
                })
            }),
            opts.variant_config,
            opts.variant_overrides.into_iter().collect(),
            opts.ignore_recipe_variants,
            opts.render_only,
            opts.with_solve,
            opts.keep_build,
            opts.no_build_id,
            opts.package_format.or_else(|| {
                config
                    .as_ref()
                    .and_then(|config| config.build.package_format.clone())
            }),
            opts.compression_threads,
            opts.io_concurrency_limit,
            opts.no_include_recipe,
            opts.test.or(if opts.no_test {
                Some(TestStrategy::Skip)
            } else {
                None
            }),
            CommonData::from_opts_and_config(opts.common, config.unwrap_or_default()),
            opts.skip_existing,
            opts.noarch_build_platform,
            opts.extra_meta,
            opts.sandbox_arguments.into(),
            opts.env_isolation,
            opts.continue_on_failure.unwrap_or_default(),
            opts.error_prefix_in_binary,
            opts.allow_symlinks_on_windows,
            opts.error_overlapping_files,
            opts.error_unused_staging_files,
            opts.allow_absolute_license_paths,
            opts.exclude_newer,
            None, // build_num_override — set by caller (BuildOnlyOpts or PublishOpts)
            None, // build_string_prefix — set by caller (BuildOnlyOpts or PublishOpts)
            opts.markdown_summary,
        );
        build_data.channels_from_config = !explicit_channels && build_data.channels.is_some();
        build_data.parallel_builds = opts.parallel_builds.unwrap_or_default();
        build_data
    }
}

fn is_dir(dir: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(dir);
    if path.is_dir() {
        Ok(path)
    } else {
        Err(format!(
            "Path '{dir}' needs to exist on disk and be a directory",
        ))
    }
}

/// Parse a single key-value pair
fn parse_key_val(s: &str) -> Result<(String, Value), Box<dyn Error + Send + Sync + 'static>> {
    let (key, value) = s
        .split_once('=')
        .ok_or_else(|| format!("invalid KEY=value: no `=` found in `{}`", s))?;
    Ok((key.to_string(), json!(value)))
}

/// Parse variant override (e.g., "python=3.12" or "python=3.12,3.11")
fn parse_variant_override(
    s: &str,
) -> Result<(String, Vec<String>), Box<dyn Error + Send + Sync + 'static>> {
    let (key, value) = s
        .split_once('=')
        .ok_or_else(|| format!("invalid KEY=value: no `=` found in `{}`", s))?;

    let values: Vec<String> = value.split(',').map(|v| v.trim().to_string()).collect();
    Ok((key.to_string(), values))
}

/// The prefix becomes part of the build string, so it must only contain
/// characters that CEP26 allows in a build string.
fn parse_build_string_prefix(s: &str) -> Result<String, String> {
    s.parse::<rattler_conda_types::package::BuildString>()
        .map(String::from)
        .map_err(|e| e.to_string())
}

/// Parse a datetime string in RFC3339 format
fn parse_datetime(s: &str) -> Result<jiff::Timestamp, String> {
    s.parse::<jiff::Timestamp>().map_err(|e| {
        format!(
            "Invalid datetime format '{}': {}. Expected RFC3339 format (e.g., 2024-03-15T12:00:00Z)",
            s, e
        )
    })
}

/// Test options.
#[derive(Parser)]
pub struct TestOpts {
    /// Channels to use when testing.
    /// A multichannel can be given by its name in the `multichannels`
    /// configuration or inline as `NAME=CHANNEL,CHANNEL,...`; its channels
    /// share one priority tier when solving.
    #[arg(short = 'c', long = "channel")]
    pub channels: Option<Vec<ChannelSpecifier>>,

    /// The package file or extracted package directory to test
    #[arg(short, long)]
    pub package_file: PathBuf,

    /// The number of threads to use for compression.
    #[clap(long, env = "RATTLER_COMPRESSION_THREADS")]
    pub compression_threads: Option<u32>,

    /// The index of the test to run. This is used to run a specific test from the package.
    #[clap(long)]
    pub test_index: Option<usize>,

    /// Common options.
    #[clap(flatten)]
    pub common: CommonOpts,
}

#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct TestData {
    pub channels: Option<Vec<ChannelSpecifier>>,
    pub package_file: PathBuf,
    pub compression_threads: Option<u32>,
    pub common: CommonData,
    pub test_index: Option<usize>,
    pub exclude_newer: Option<rattler_solve::ExcludeNewer>,
}

impl TestData {
    /// Generate a new TestData struct from TestOpts and an optional pixi config.
    /// TestOpts have higher priority than the pixi config.
    pub fn from_opts_and_config(value: TestOpts, config: Option<Config>) -> Self {
        Self::new(
            value.package_file,
            value.channels,
            value.compression_threads,
            value.test_index,
            CommonData::from_opts_and_config(value.common, config.unwrap_or_default()),
        )
    }

    /// Create a new instance of `TestData`
    pub fn new(
        package_file: PathBuf,
        channels: Option<Vec<ChannelSpecifier>>,
        compression_threads: Option<u32>,
        test_index: Option<usize>,
        common: CommonData,
    ) -> Self {
        Self {
            package_file,
            channels,
            compression_threads,
            test_index,
            common,
            exclude_newer: None,
        }
    }
}

pub use rattler_build_core::package_info::PackageSource;

/// Rebuild options.
#[derive(Parser)]
pub struct RebuildOpts {
    /// The package file to rebuild (can be a local path or URL)
    #[arg(short, long)]
    pub package_file: PackageSource,

    /// Do not run tests after building (deprecated, use `--test=skip` instead)
    #[arg(long, hide = true)]
    pub no_test: bool,

    /// The strategy to use for running tests
    #[arg(long, help_heading = "Modifying result")]
    pub test: Option<TestStrategy>,

    /// The number of threads to use for compression.
    #[clap(long, env = "RATTLER_COMPRESSION_THREADS")]
    pub compression_threads: Option<u32>,

    /// The number of threads to use for I/O operations when installing packages.
    #[clap(long, env = "RATTLER_IO_CONCURRENCY_LIMIT")]
    pub io_concurrency_limit: Option<usize>,

    /// Common options.
    #[clap(flatten)]
    pub common: CommonOpts,
}

#[derive(Debug)]
#[allow(missing_docs)]
pub struct RebuildData {
    pub package_file: PackageSource,
    pub test: TestStrategy,
    pub compression_threads: Option<u32>,
    pub common: CommonData,
}

impl RebuildData {
    /// Generate a new RebuildData struct from RebuildOpts and an optional pixi config.
    /// RebuildOpts have higher priority than the pixi config.
    pub fn from_opts_and_config(value: RebuildOpts, config: Option<Config>) -> Self {
        Self::new(
            value.package_file,
            value.test.unwrap_or(if value.no_test {
                TestStrategy::Skip
            } else {
                TestStrategy::default()
            }),
            value.compression_threads,
            CommonData::from_opts_and_config(value.common, config.unwrap_or_default()),
        )
    }

    /// Create a new instance of `RebuildData`
    pub fn new(
        package_file: PackageSource,
        test: TestStrategy,
        compression_threads: Option<u32>,
        common: CommonData,
    ) -> Self {
        Self {
            package_file,
            test,
            compression_threads,
            common,
        }
    }
}

#[derive(Debug, Clone)]
/// Data structure containing the configuration for debugging a recipe
pub struct DebugData {
    /// Path to the recipe file to debug
    pub recipe_path: PathBuf,
    /// Directory where build artifacts will be stored
    pub output_dir: PathBuf,
    /// Platform where the build is being executed
    pub build_platform: Subdir,
    /// Target platform for the build
    pub target_platform: Subdir,
    /// Host platform for runtime dependencies
    pub host_platform: Subdir,
    /// List of channels to search for dependencies
    pub channels: Option<Vec<ChannelSpecifier>>,
    /// Common configuration options
    pub common: CommonData,
    /// Name of the specific output to debug (if recipe has multiple outputs)
    pub output_name: Option<String>,
    /// Variant configuration files
    pub variant_config: Vec<PathBuf>,
    /// Variant overrides
    pub variant_overrides: HashMap<String, Vec<String>>,
    /// Whether to ignore recipe variants
    pub ignore_recipe_variants: bool,
}

impl DebugData {
    /// Generate a new DebugData struct from DebugSetupOpts and an optional
    /// config.
    pub fn from_setup_opts_and_config(opts: DebugSetupOpts, config: Option<Config>) -> Self {
        Self {
            recipe_path: opts.recipe,
            output_dir: opts
                .common
                .output_dir
                .clone()
                .unwrap_or_else(|| PathBuf::from("./output")),
            build_platform: opts
                .build_platform
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            target_platform: opts
                .target_platform
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            host_platform: opts
                .host_platform
                .or(opts.target_platform)
                .or_else(Subdir::current)
                .expect("unsupported build platform"),
            channels: opts.channels,
            common: CommonData::from_opts_and_config(opts.common, config.unwrap_or_default()),
            output_name: opts.output_name,
            variant_config: opts.variant_config.unwrap_or_default(),
            variant_overrides: opts.variant_overrides.into_iter().collect(),
            ignore_recipe_variants: opts.ignore_recipe_variants,
        }
    }
}

#[derive(Debug, Clone)]
/// Data structure containing the configuration for fetching the sources of a
/// recipe
pub struct FetchSourcesData {
    /// Recipe options (shared with `debug setup`). `channels` is unused.
    pub recipe: DebugData,
    /// Write the JSON result to this file instead of stdout
    pub json_output: Option<PathBuf>,
}

impl FetchSourcesData {
    /// Generate a new FetchSourcesData struct from FetchSourcesOpts and an
    /// optional config.
    pub fn from_opts_and_config(opts: FetchSourcesOpts, config: Option<Config>) -> Self {
        let json_output = opts.json_output;
        let setup = DebugSetupOpts {
            recipe: opts.recipe,
            target_platform: opts.target_platform,
            host_platform: opts.host_platform,
            build_platform: opts.build_platform,
            channels: None,
            output_name: opts.output_name,
            variant_config: opts.variant_config,
            variant_overrides: opts.variant_overrides,
            ignore_recipe_variants: opts.ignore_recipe_variants,
            common: opts.common,
        };
        Self {
            recipe: DebugData::from_setup_opts_and_config(setup, config),
            json_output,
        }
    }
}

/// Options for the `create-patch` command.
#[derive(Parser, Debug, Clone)]
pub struct CreatePatchOpts {
    /// Directory where we want to create the patch.
    /// Defaults to current directory if not specified.
    #[arg(short, long)]
    pub directory: Option<PathBuf>,

    /// The name for the patch file to create.
    #[arg(long, default_value = "changes")]
    pub name: String,

    /// Whether to overwrite the patch file if it already exists.
    #[arg(long, default_value = "false")]
    pub overwrite: bool,

    /// Optional directory where the patch file should be written. Defaults to the recipe directory determined from `.source_info.json` if not provided.
    #[arg(long, value_name = "DIR")]
    pub patch_dir: Option<PathBuf>,

    /// Comma-separated list of file names (or glob patterns) that should be excluded from the diff.
    #[arg(long, value_delimiter = ',')]
    pub exclude: Option<Vec<String>>,

    /// Include new files matching these glob patterns (e.g., "*.txt", "src/**/*.rs")
    #[arg(long, value_delimiter = ',')]
    pub add: Option<Vec<String>>,

    /// Only include modified files matching these glob patterns (e.g., "*.c", "src/**/*.rs")
    /// If not specified, all modified files are included (subject to --exclude)
    #[arg(long, value_delimiter = ',')]
    pub include: Option<Vec<String>>,

    /// Perform a dry-run: analyze changes and log the diff, but don't write the patch file.
    #[arg(long, default_value = "false")]
    pub dry_run: bool,
}

/// Options for the `package inspect` command.
#[derive(Parser, Debug, Clone)]
pub struct InspectOpts {
    /// Path to the package file (.conda, .tar.bz2)
    pub package_file: PathBuf,

    /// Show detailed file listing with hashes and sizes
    #[arg(long)]
    pub paths: bool,

    /// Show extended about information
    #[arg(long)]
    pub about: bool,

    /// Show run exports
    #[arg(long)]
    pub run_exports: bool,

    /// Show all available information
    #[arg(long)]
    pub all: bool,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

impl From<InspectOpts> for rattler_build_core::package_info::InspectOpts {
    fn from(opts: InspectOpts) -> Self {
        Self {
            package_file: opts.package_file,
            paths: opts.paths,
            about: opts.about,
            run_exports: opts.run_exports,
            all: opts.all,
            json: opts.json,
        }
    }
}

/// Options for the `package attest` command.
#[cfg(feature = "sigstore")]
#[derive(Parser, Debug, Clone)]
pub struct AttestOpts {
    /// Package files (.conda, .tar.bz2) to attest
    #[arg(required = true, num_args = 1..)]
    pub package_files: Vec<PathBuf>,

    /// URL of the channel the packages are published to, recorded as
    /// `targetChannel` in the attestation (e.g. `https://prefix.dev/conda-forge`)
    #[arg(long)]
    pub target_channel: Url,

    /// Directory to write the `<filename>.sigstore.json` bundles to
    /// (defaults to the directory of each package)
    #[arg(short, long)]
    pub output_dir: Option<PathBuf>,

    /// Also store the attestations in GitHub's attestation API
    /// (requires `attestations: write` permission)
    #[arg(long)]
    pub store_github_attestation: bool,

    /// GitHub repository (`owner/repo`) to store the attestations in
    #[arg(long, env = "GITHUB_REPOSITORY")]
    pub github_repository: Option<String>,

    /// GitHub token used to store the attestations
    #[arg(long, env = "GITHUB_TOKEN", hide_env_values = true, hide = true)]
    pub github_token: Option<String>,
}

/// Options for the `package extract` command.
#[derive(Parser, Debug, Clone)]
pub struct ExtractOpts {
    /// Path to the package file (.conda, .tar.bz2) or a URL to download from
    pub package_file: PackageSource,

    /// Destination directory for extraction (defaults to package name without extension)
    #[arg(short = 'd', long)]
    pub dest: Option<PathBuf>,
}

impl From<ExtractOpts> for rattler_build_core::package_info::ExtractOpts {
    fn from(opts: ExtractOpts) -> Self {
        Self {
            package_file: match opts.package_file {
                PackageSource::Path(p) => rattler_build_core::package_info::PackageSource::Path(p),
                PackageSource::Url(u) => rattler_build_core::package_info::PackageSource::Url(u),
            },
            dest: opts.dest,
        }
    }
}

/// Options for the `bump-recipe` command.
#[derive(Parser, Debug, Clone)]
pub struct BumpRecipeOpts {
    /// Path to the recipe file (recipe.yaml). Defaults to current directory.
    #[arg(short, long, default_value = ".")]
    pub recipe: PathBuf,

    /// The new version to bump to. If not specified, will auto-detect the latest
    /// version from the source URL's provider (GitHub, PyPI, crates.io).
    #[arg(long)]
    pub version: Option<String>,

    /// Include pre-release versions when auto-detecting (e.g., alpha, beta, rc).
    #[arg(long, default_value = "false")]
    pub include_prerelease: bool,

    /// Only check for updates without modifying the recipe.
    #[arg(long, default_value = "false")]
    pub check_only: bool,

    /// Perform a dry-run: show what would be changed without writing to the file.
    #[arg(long, default_value = "false")]
    pub dry_run: bool,

    /// Keep the current build number instead of resetting it to 0.
    #[arg(long, default_value = "false")]
    pub keep_build_number: bool,
}

/// Options for the `migrate-recipe` subcommand.
#[derive(Parser)]
pub struct MigrateRecipeOpts {
    /// Path to the recipe file or directory containing recipe.yaml. Defaults to
    /// current directory.
    #[arg(short, long, default_value = ".")]
    pub recipe: PathBuf,

    /// Perform a dry-run: show the migrated recipe without writing to the file.
    #[arg(long, default_value = "false")]
    pub dry_run: bool,
}
