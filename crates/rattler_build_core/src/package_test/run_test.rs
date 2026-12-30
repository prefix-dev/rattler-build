//! Testing a package produced by Rattler-Build (or conda-build)
//!
//! Tests are part of the final package (under the `info/test` directory).
//! There are multiple test types:
//!
//! * `commands` - run a list of commands and check their exit code
//! * `imports` - import a list of modules and check if they can be imported
//! * `files` - check if a list of files exist
use fs_err as fs;
use miette::{IntoDiagnostic, WrapErr};
use rattler_build_jinja::Variable;
use rattler_build_recipe::stage1::{
    Dependency, TestType,
    tests::{
        CommandsTest, CommandsTestRequirements, DownstreamTest, PerlTest, PythonTest,
        PythonVersion, RTest, RubyTest,
    },
};
use rattler_build_script::{
    EnvironmentIsolation, ExecutionContext, RuntimeEnv, Script, ScriptContent,
    determine_interpreter_from_path,
};
use rattler_build_types::NormalizedKey;
use rattler_conda_types::{
    Channel, ChannelOrMultiChannel, MatchSpec, PackageName, PackageNameMatcher, ParseStrictness,
    RepoDataRecord, StringMatcher, Subdir, Version, VersionSpec,
    compression_level::CompressionLevel,
    package::{ArchiveIdentifier, CondaArchiveIdentifier, IndexJson, PackageFile},
    version_spec::EqualityOperator,
};
use rattler_index::{IndexFsConfig, index_fs};
use rattler_package_streaming::write::write_conda_package;
use rattler_shell::{
    activation::ActivationError,
    shell::{Shell, ShellEnum},
};
use rattler_solve::{ChannelPriority, ExcludeNewer, SolveStrategy};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    str::FromStr,
};
use tempfile::TempDir;
use walkdir::WalkDir;

use rattler_cache::package_cache::PackageCacheLayer;

use crate::{
    env_vars,
    metadata::PlatformWithVirtualPackages,
    render::solver::{install_packages, solve_environment},
    source::copy_dir::CopyDir,
    tool_configuration,
    utils::remove_dir_all_force,
};

/// Builds a `MatchSpec` that exactly matches the just-built artifact from its
/// archive identifier (name, version, build string).
fn match_spec_for_identifier(identifier: &ArchiveIdentifier) -> Result<MatchSpec, TestError> {
    // Parse the name and version as typed values to avoid any ambiguity that a
    // string re-parse could introduce.
    let name = PackageName::try_from(identifier.name.as_str())
        .map_err(|e| TestError::MatchSpecParse(e.to_string()))?;
    let version = Version::from_str(&identifier.version, ParseStrictness::Strict)
        .map_err(|e| TestError::MatchSpecParse(e.to_string()))?;

    Ok(MatchSpec {
        name: PackageNameMatcher::Exact(name),
        // Match the version exactly (==); VersionOrder already supports the
        // trailing-underscore convention.
        version: Some(VersionSpec::Exact(EqualityOperator::Equals, version)),
        // Match the build string literally, without glob/regex interpretation.
        build: Some(StringMatcher::Exact(identifier.build_string.clone())),
        ..Default::default()
    })
}

#[allow(missing_docs)]
#[derive(thiserror::Error, Debug)]
pub enum TestError {
    #[error("failed package content tests: {0}")]
    PackageContentTestFailed(String),

    #[error("failed package content tests: {0}")]
    PackageContentTestFailedStr(&'static str),

    #[error("failed to get environment `PREFIX` variable")]
    PrefixEnvironmentVariableNotFound,

    #[error("failed to build glob from pattern")]
    GlobError(#[from] globset::Error),

    #[error("failed to run test: {0}")]
    TestFailed(String),

    #[error(transparent)]
    IoError(#[from] std::io::Error),

    #[error("failed to write testing script: {0}")]
    FailedToWriteScript(#[from] std::fmt::Error),

    #[error("failed to parse MatchSpec: {0}")]
    MatchSpecParse(String),

    #[error("{0}")]
    TestEnvironmentSetup(miette::Report),

    #[error("{0}")]
    DownstreamPackageFetch(miette::Report),

    #[error("failed to setup test environment: {0}")]
    TestEnvironmentActivation(#[from] ActivationError),

    #[error("failed to parse tests from `info/tests/tests.yaml`: {0}")]
    TestYamlParseError(#[from] serde_yaml::Error),

    #[error("failed to parse JSON from test files: {0}")]
    TestJSONParseError(#[from] serde_json::Error),

    #[error("failed to parse MatchSpec from test files: {0}")]
    TestMatchSpecParseError(#[from] rattler_conda_types::ParseMatchSpecError),

    #[error("missing package file name")]
    MissingPackageFileName,

    #[error("archive type not supported")]
    ArchiveTypeNotSupported,

    #[error("could not determine target platform from package file (no index.json?)")]
    CouldNotDetermineTargetPlatform,

    #[error(
        "no tests found in package. Expected `info/test/` (conda-build format) or `info/tests/tests.yaml` (rattler-build format)"
    )]
    NoTestsFound,
}

impl TestError {
    /// Converts this error into a report without rendering nested reports.
    pub fn into_report(self) -> miette::Report {
        match self {
            Self::TestEnvironmentSetup(report) | Self::DownstreamPackageFetch(report) => report,
            error => miette::Report::from_err(error),
        }
    }
}

#[test]
fn test_environment_setup_preserves_diagnostic() {
    let diagnostic = miette::MietteDiagnostic::new("solver failed");
    let report = Err::<(), _>(miette::Report::new(diagnostic))
        .wrap_err("failed to setup test environment")
        .unwrap_err();
    let report = TestError::TestEnvironmentSetup(report).into_report();

    assert!(report.downcast_ref::<miette::MietteDiagnostic>().is_some());
}

/// Create a `.conda` archive from an extracted package directory.
///
/// This allows `rattler-build test` to work with already-extracted package
/// folders by repackaging them into a temporary archive that can be indexed
/// and installed into a test environment.
fn create_conda_from_directory(
    package_dir: &Path,
    output_dir: &Path,
) -> Result<PathBuf, TestError> {
    let index_json = IndexJson::from_package_directory(package_dir)?;
    let identifier = format!(
        "{}-{}-{}",
        index_json.name.as_normalized(),
        index_json.version,
        index_json.build
    );
    let archive_name = format!("{}.conda", identifier);
    let archive_path = output_dir.join(&archive_name);

    // Collect all files in the directory
    let files: Vec<PathBuf> = WalkDir::new(package_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();

    let mut file = fs::File::create(&archive_path)?;
    write_conda_package(
        &mut file,
        package_dir,
        &files,
        CompressionLevel::default(),
        None,
        &identifier,
        None,
        None,
    )
    .map_err(|e| TestError::TestFailed(format!("failed to create .conda from directory: {}", e)))?;

    Ok(archive_path)
}

#[derive(Debug)]
enum Tests {
    Commands(PathBuf),
    Python(PathBuf),
}

impl Tests {
    async fn run(
        &self,
        environment: &Path,
        cwd: &Path,
        package_folder: &Path,
        resolved_records: &[RepoDataRecord],
        config: &TestConfiguration,
    ) -> Result<(), TestError> {
        tracing::info!("Testing commands:");

        let (_, _, host_platform) = configured_test_platforms(config);

        let tmp_dir = tempfile::tempdir()?;

        // copy all test files to a temporary directory and set it as the working
        // directory
        CopyDir::new(cwd, tmp_dir.path()).run().map_err(|e| {
            TestError::IoError(std::io::Error::other(format!(
                "Failed to copy test files: {}",
                e
            )))
        })?;

        let env_vars = test_env_vars(
            environment,
            tmp_dir.path(),
            package_folder,
            resolved_records,
            config,
        )?;

        let context = shared_test_context(environment, host_platform);

        match self {
            Tests::Commands(path) => {
                let script = Script {
                    content: ScriptContent::Path(path.clone()),
                    ..Script::default()
                };

                script
                    .run_script(
                        env_vars,
                        tmp_dir.path(),
                        cwd,
                        context,
                        None::<fn(&str) -> Result<String, String>>,
                        None,
                        config.env_isolation,
                    )
                    .await
                    .map_err(|e| TestError::TestFailed(e.to_string()))?;
            }
            Tests::Python(path) => {
                let script = Script {
                    content: ScriptContent::Path(path.clone()),
                    interpreter: Some("python".into()),
                    ..Script::default()
                };

                script
                    .run_script(
                        env_vars,
                        tmp_dir.path(),
                        cwd,
                        context,
                        None::<fn(&str) -> Result<String, String>>,
                        None,
                        config.env_isolation,
                    )
                    .await
                    .map_err(|e| TestError::TestFailed(e.to_string()))?;
            }
        }
        Ok(())
    }
}

async fn legacy_tests_from_folder(
    pkg: &Path,
    build_platform: Subdir,
) -> Result<(PathBuf, Vec<Tests>), std::io::Error> {
    let mut tests = Vec::new();

    let test_folder = pkg.join("info/test");

    if !test_folder.exists() {
        return Ok((test_folder, tests));
    }

    let command_test = if build_platform.is_windows() {
        "run_test.bat"
    } else {
        "run_test.sh"
    };
    let mut read_dir = tokio::fs::read_dir(&test_folder).await?;

    while let Some(entry) = read_dir.next_entry().await? {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let Some(file_name) = path.file_name() else {
            continue;
        };
        if file_name.eq(command_test) {
            tracing::info!("test {}", file_name.to_string_lossy());
            tests.push(Tests::Commands(path));
        } else if file_name.eq("run_test.py") {
            tracing::info!("test {}", file_name.to_string_lossy());
            tests.push(Tests::Python(path));
        }
    }

    Ok((test_folder, tests))
}

fn read_legacy_test_dependencies(test_folder: &Path) -> Result<Vec<MatchSpec>, TestError> {
    let path = test_folder.join("test_time_dependencies.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let specs: Vec<String> = serde_json::from_str(&fs::read_to_string(path)?)?;
    specs
        .iter()
        .map(|spec| MatchSpec::from_str(spec, ParseStrictness::Lenient).map_err(TestError::from))
        .collect()
}

fn read_modern_tests(path: &Path, test_index: Option<usize>) -> Result<Vec<TestType>, TestError> {
    let tests: Vec<TestType> = serde_yaml::from_str(&fs::read_to_string(path)?)?;
    if let Some(index) = test_index {
        let len = tests.len();
        let test = tests.into_iter().nth(index).ok_or_else(|| {
            TestError::TestFailed(format!("Test index {index} out of range (0..{len})"))
        })?;
        return Ok(vec![test]);
    }
    Ok(tests)
}

/// Read the rendered test definitions from an archive or extracted package.
///
/// Legacy tests are represented as script tests for the current platform.
/// The optional index selects one test from `info/tests/tests.yaml`.
pub async fn render_tests(
    package_file: &Path,
    test_index: Option<usize>,
) -> Result<Vec<TestType>, TestError> {
    let package_file = dunce::canonicalize(package_file)?;
    let extracted;
    let package_dir = if package_file.is_dir() {
        package_file.as_path()
    } else {
        extracted = tempfile::tempdir()?;
        rattler_package_streaming::tokio::fs::extract(&package_file, extracted.path())
            .await
            .map_err(|err| {
                TestError::TestFailed(format!(
                    "failed to extract '{}': {err}",
                    package_file.display()
                ))
            })?;
        extracted.path()
    };

    let platform = Subdir::current().expect("unsupported build platform");
    let (test_folder, legacy_tests) = legacy_tests_from_folder(package_dir, platform).await?;
    let mut tests = Vec::new();
    if !legacy_tests.is_empty() {
        let requirements = CommandsTestRequirements {
            run: read_legacy_test_dependencies(&test_folder)?
                .into_iter()
                .map(|spec| Dependency::Spec(Box::new(spec)))
                .collect(),
            ..Default::default()
        };
        for test in legacy_tests {
            let (Tests::Commands(path) | Tests::Python(path)) = test;
            tests.push(TestType::Commands(CommandsTest {
                script: Script {
                    content: ScriptContent::Command(fs::read_to_string(&path)?),
                    interpreter: determine_interpreter_from_path(&path),
                    ..Script::default()
                },
                requirements: requirements.clone(),
                files: Default::default(),
            }));
        }
    }

    let modern_tests = package_dir.join("info/tests/tests.yaml");
    if modern_tests.exists() {
        tests.extend(read_modern_tests(&modern_tests, test_index)?);
    }
    Ok(tests)
}

/// The configuration for a test
#[derive(Clone)]
pub struct TestConfiguration {
    /// The test prefix directory (will be created)
    pub test_prefix: PathBuf,
    /// The target platform. If not set it will be discovered from the
    /// index.json metadata.
    pub target_platform: Option<Subdir>,
    /// The host platform for run-time dependencies. If not set it will be
    /// discovered from the index.json metadata.
    pub host_platform: Option<PlatformWithVirtualPackages>,
    /// The platform and virtual packages of the current platform.
    pub current_platform: PlatformWithVirtualPackages,
    /// If true, the test prefix will not be deleted after the test is run
    pub keep_test_prefix: bool,
    /// The index of the test to execute. If not set, all tests will be executed.
    pub test_index: Option<usize>,
    /// The channels to use for the test – do not forget to add the local build
    /// outputs channel if desired
    pub channels: Vec<ChannelOrMultiChannel>,
    /// The channel priority that is used to resolve dependencies
    pub channel_priority: ChannelPriority,
    /// The solve strategy to use when resolving dependencies
    pub solve_strategy: SolveStrategy,
    /// The tool configuration
    pub tool_configuration: tool_configuration::Configuration,
    /// The output directory to create the test prefixes in (will be `output_dir/test`)
    pub output_dir: PathBuf,
    /// Exclude packages according to global, channel, and package cutoff dates.
    pub exclude_newer: Option<ExcludeNewer>,
    /// The environment isolation mode for test scripts
    pub env_isolation: EnvironmentIsolation,
}

/// The packages selected by the solver for one test environment.
#[derive(Debug, serde::Serialize)]
pub struct ResolvedTestEnvironment {
    /// The archive whose test is being prepared.
    pub package: String,
    /// The index in the packaged test definitions, if this is a modern test.
    pub test_index: Option<usize>,
    /// The purpose of the environment.
    pub kind: TestEnvironmentKind,
    /// The platform for which the environment was solved.
    pub platform: Subdir,
    /// The requested package specifications.
    pub specs: Vec<MatchSpec>,
    /// All selected packages, including transitive dependencies.
    pub packages: Vec<RepoDataRecord>,
}

/// The purpose of a solved test environment.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestEnvironmentKind {
    /// Build tools used by a command test.
    Build,
    /// The package under test and its runtime and test dependencies.
    Run,
    /// The compatibility solve for the downstream package and the package under test.
    Downstream,
}

struct TestEnvironments<'a> {
    config: &'a TestConfiguration,
    package: &'a CondaArchiveIdentifier,
    test_index: Option<usize>,
    resolved: Option<&'a mut Vec<ResolvedTestEnvironment>>,
}

impl TestEnvironments<'_> {
    async fn prepare(
        &mut self,
        kind: TestEnvironmentKind,
        specs: &[MatchSpec],
        prefix: &Path,
    ) -> Result<Vec<RepoDataRecord>, TestError> {
        let config = self.config;
        let platform = match kind {
            TestEnvironmentKind::Run => config
                .host_platform
                .as_ref()
                .unwrap_or(&config.current_platform),
            TestEnvironmentKind::Build | TestEnvironmentKind::Downstream => {
                &config.current_platform
            }
        };
        let setup_error = |report: miette::Report| {
            TestError::TestEnvironmentSetup(report.wrap_err("failed to setup test environment"))
        };
        let packages = solve_environment(
            "test",
            specs,
            platform,
            &config.channels,
            &config.tool_configuration,
            config.channel_priority,
            config.solve_strategy,
            config.exclude_newer.clone(),
        )
        .await
        .map_err(setup_error)?;

        if let Some(resolved) = self.resolved.as_deref_mut() {
            resolved.push(ResolvedTestEnvironment {
                package: self.package.to_string(),
                test_index: self.test_index,
                kind,
                platform: platform.platform,
                specs: specs.to_vec(),
                packages: packages.clone(),
            });
        } else {
            install_packages(
                "test",
                &packages,
                platform.platform,
                prefix,
                &config.tool_configuration,
            )
            .await
            .map_err(setup_error)?;
        }

        Ok(packages)
    }
}

fn configured_test_platforms(config: &TestConfiguration) -> (Subdir, Subdir, Subdir) {
    let target_platform = config
        .target_platform
        .unwrap_or(config.current_platform.platform);
    let build_platform = config.current_platform.platform;
    let host_platform = config
        .host_platform
        .as_ref()
        .map(|platform| platform.platform)
        .unwrap_or(target_platform);
    (target_platform, build_platform, host_platform)
}

/// Tests without a separate build environment execute programs from the test
/// prefix, so their wrapper architecture must match the package host platform.
fn shared_test_context(prefix: &Path, host_platform: Subdir) -> ExecutionContext {
    ExecutionContext::shared(RuntimeEnv::current(), prefix, host_platform, host_platform)
}

fn env_vars_from_package(index_json: &IndexJson) -> HashMap<String, String> {
    let mut res = HashMap::new();

    res.insert(
        "PKG_NAME".to_string(),
        index_json.name.as_normalized().to_string(),
    );
    res.insert("PKG_VERSION".to_string(), index_json.version.to_string());
    res.insert("PKG_BUILD_STRING".to_string(), index_json.build.to_string());
    res.insert(
        "PKG_BUILDNUM".to_string(),
        index_json.build_number.to_string(),
    );
    res.insert(
        "PKG_BUILD_NUMBER".to_string(),
        index_json.build_number.to_string(),
    );

    res
}

/// Assemble the environment shared by legacy, script, and language tests.
fn test_env_vars(
    prefix: &Path,
    cwd: &Path,
    package_folder: &Path,
    resolved_records: &[RepoDataRecord],
    config: &TestConfiguration,
) -> Result<HashMap<String, Option<String>>, TestError> {
    let (target_platform, build_platform, host_platform) = configured_test_platforms(config);
    let mut vars = env_vars::os_vars(
        prefix,
        &target_platform,
        &host_platform,
        &build_platform,
        config.env_isolation,
        cwd,
        &RuntimeEnv::current(),
    );
    if config.env_isolation == EnvironmentIsolation::None {
        vars.retain(|key, _| key != ShellEnum::default().path_var(&build_platform));
    }
    env_vars::apply_jobserver_to_vars(&mut vars, config.tool_configuration.jobserver.as_ref());
    vars.extend(env_vars::test_vars(
        target_platform,
        build_platform,
        host_platform,
        cwd,
    ));
    vars.extend(env_vars::python_vars_from_records(
        resolved_records,
        prefix,
        host_platform,
    ));
    let index_json = IndexJson::from_package_directory(package_folder)?;
    vars.extend(
        env_vars_from_package(&index_json)
            .into_iter()
            .map(|(k, v)| (k, Some(v))),
    );
    vars.extend(env_vars_from_hash_input(package_folder));
    vars.insert(
        "PREFIX".to_string(),
        Some(prefix.to_string_lossy().into_owned()),
    );

    // The package is already extracted for reading its tests; reuse that metadata.
    for (key, file) in [("PATHS_JSON", "paths.json"), ("INDEX_JSON", "index.json")] {
        vars.insert(
            key.to_string(),
            Some(
                package_folder
                    .join("info")
                    .join(file)
                    .to_string_lossy()
                    .into_owned(),
            ),
        );
    }
    Ok(vars)
}

/// Read variant environment variables from `info/hash_input.json` in the
/// package directory.  This file contains the full variant map that was used
/// to build the package.  We expose every key as an environment variable
/// (matching the behaviour of build scripts) except for language-specific
/// keys which are already handled via `python_vars_from_records` and friends.
fn env_vars_from_hash_input(package_folder: &Path) -> HashMap<String, Option<String>> {
    let hash_input_path = package_folder.join("info/hash_input.json");
    let content = fs::read_to_string(&hash_input_path).unwrap_or_default();
    let variant: BTreeMap<NormalizedKey, Variable> =
        serde_json::from_str(&content).unwrap_or_default();
    env_vars::env_vars_from_variant(&variant)
}

/// Run a test for a single package
///
/// This function creates a temporary directory, copies the package file into
/// it, and then runs the indexing. It then creates a test environment that
/// installs the package and any extra dependencies specified in the package
/// test dependencies file.
///
/// With the activated test environment, the packaged test files are run:
///
/// * `info/test/run_test.sh` or `info/test/run_test.bat` on Windows
/// * `info/test/run_test.py`
///
/// These test files are written at "package creation time" and are part of the
/// package.
///
/// # Arguments
///
/// * `package_file` - The path to the package file
/// * `config` - The test configuration
///
/// # Returns
///
/// * `Ok(())` if the test was successful
/// * `Err(TestError::TestFailed)` if the test failed
pub async fn run_test(
    package_file: &Path,
    config: &TestConfiguration,
    downstream_package: Option<PathBuf>,
) -> Result<(), TestError> {
    run_test_inner(package_file, config, downstream_package, None).await
}

/// Solve the environments for the selected tests without installing or running them.
pub async fn solve_test_environments(
    package_file: &Path,
    config: &TestConfiguration,
) -> Result<Vec<ResolvedTestEnvironment>, TestError> {
    let mut resolved = Vec::new();
    run_test_inner(package_file, config, None, Some(&mut resolved)).await?;
    Ok(resolved)
}

#[async_recursion::async_recursion]
async fn run_test_inner(
    package_file: &Path,
    config: &TestConfiguration,
    downstream_package: Option<PathBuf>,
    resolved: Option<&mut Vec<ResolvedTestEnvironment>>,
) -> Result<(), TestError> {
    let tmp_repo = tempfile::tempdir()?;

    // create the test prefix
    fs::create_dir_all(&config.test_prefix)?;

    // If the input is a directory (already-extracted package), create a
    // temporary .conda archive so it can be indexed and installed into the
    // test environment.
    let _temp_archive_dir;
    let package_file = if package_file.is_dir() {
        tracing::info!(
            "Input is a directory, creating temporary .conda archive from '{}'",
            package_file.display()
        );
        _temp_archive_dir = tempfile::tempdir()?;
        create_conda_from_directory(package_file, _temp_archive_dir.path())?
    } else {
        package_file.to_path_buf()
    };
    let package_file = package_file.as_path();

    let target_platform = if let Some(tp) = config.target_platform {
        tp
    } else {
        let index_json: IndexJson =
            rattler_package_streaming::seek::read_package_file(package_file)
                .map_err(|_| TestError::CouldNotDetermineTargetPlatform)?;
        let subdir = index_json
            .subdir
            .ok_or(TestError::CouldNotDetermineTargetPlatform)?;
        Subdir::from_str(&subdir).map_err(|_| TestError::CouldNotDetermineTargetPlatform)?
    };

    let subdir = tmp_repo.path().join(target_platform.to_string());
    fs::create_dir_all(&subdir)?;

    fs::copy(
        package_file,
        subdir.join(
            package_file
                .file_name()
                .ok_or(TestError::MissingPackageFileName)?,
        ),
    )?;

    // Also copy the downstream package if it exists
    if let Some(ref downstream_package) = downstream_package {
        fs::copy(
            downstream_package,
            subdir.join(
                downstream_package
                    .file_name()
                    .ok_or(TestError::MissingPackageFileName)?,
            ),
        )?;
    }

    // if there is a downstream package, that's the one we actually want to test
    let package_file = downstream_package.as_deref().unwrap_or(package_file);

    let index_config = IndexFsConfig {
        channel: tmp_repo.path().to_path_buf(),
        target_platform: Some(target_platform),
        repodata_patch: None,
        write_zst: false,
        write_shards: false,
        repodata_revisions: Vec::new(),
        package_revision_assignment: Default::default(),
        force: false,
        max_parallel: num_cpus::get_physical(),
        multi_progress: None,
    };

    // index the temporary channel
    index_fs(index_config)
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    let pkg = CondaArchiveIdentifier::try_from_path(package_file)
        .ok_or_else(|| TestError::TestFailed("could not get archive identifier".to_string()))?;
    let match_spec = match_spec_for_identifier(&pkg.identifier)?;

    // Route the package under test exclusively to a temporary cache layer while
    // keeping test dependencies in the configured persistent package cache.
    // This avoids cache key conflicts with the global package cache while
    // still caching downloaded test dependencies across test runs (issue #2236).
    let temp_cache_dir = tempfile::tempdir()?;
    let temp_package_cache = config
        .tool_configuration
        .package_cache
        .clone()
        .excluding_from_all_layers(match_spec.clone())
        .with_prepended_layer(
            PackageCacheLayer::new(temp_cache_dir.path()).with_filter(match_spec),
        );

    // Use the package cache to extract the package for reading test metadata.
    // This avoids manual extraction and reuses the cache properly.
    let cache_metadata = temp_package_cache
        .get_or_fetch_from_path(package_file, None, None)
        .await
        .map_err(|e| TestError::TestFailed(format!("failed to cache package: {e}")))?;
    let package_folder = cache_metadata.path().to_path_buf();

    let test_channel = Channel::try_from_directory(tmp_repo.path())
        .expect("could not create channel from directory");
    let exclude_newer = config.exclude_newer.clone().map(|policy| {
        // Only the artifacts explicitly copied into this temporary channel
        // bypass the global cutoff. Package overrides retain precedence.
        policy.with_channel_cutoff(test_channel.base_url.url().as_str(), jiff::Timestamp::MAX)
    });
    let mut channels = config.channels.clone();
    channels.insert(0, test_channel.into());

    let host_platform = config.host_platform.clone().unwrap_or_else(|| {
        if target_platform == Subdir::NoArch {
            config.current_platform.clone()
        } else {
            PlatformWithVirtualPackages {
                platform: target_platform,
                virtual_packages: config.current_platform.virtual_packages.clone(),
            }
        }
    });

    let config = TestConfiguration {
        target_platform: Some(target_platform),
        host_platform: Some(host_platform.clone()),
        channels,
        exclude_newer,
        tool_configuration: tool_configuration::Configuration {
            package_cache: temp_package_cache,
            ..config.tool_configuration.clone()
        },
        ..config.clone()
    };

    tracing::info!("Collecting tests from '{}'", package_folder.display());

    let legacy_test_folder = package_folder.join("info/test");
    let modern_tests = package_folder.join("info/tests/tests.yaml");
    let has_legacy_tests = legacy_test_folder.exists();
    let has_modern_tests = modern_tests.exists();
    let mut environments = TestEnvironments {
        config: &config,
        package: &pkg,
        test_index: None,
        resolved,
    };

    // Run legacy tests (conda-build v0 format: info/test/)
    if has_legacy_tests {
        let prefix =
            TempDir::with_prefix_in(format!("test_{}", pkg.identifier.name), &config.test_prefix)?
                .keep();

        if environments.resolved.is_none() {
            tracing::info!("Creating test environment in '{}'", prefix.display());
        }

        let mut dependencies = read_legacy_test_dependencies(&legacy_test_folder)?;

        let match_spec = match_spec_for_identifier(&pkg.identifier)?;
        dependencies.push(match_spec);

        let resolved_records = environments
            .prepare(TestEnvironmentKind::Run, &dependencies, &prefix)
            .await?;

        if environments.resolved.is_none() {
            // These are the legacy tests
            let (test_folder, tests) =
                legacy_tests_from_folder(&package_folder, config.current_platform.platform).await?;

            for test in tests {
                test.run(
                    &prefix,
                    &test_folder,
                    &package_folder,
                    &resolved_records,
                    &config,
                )
                .await?;
            }

            tracing::info!(
                "{} all tests passed!",
                console::style(console::Emoji("✔", "")).green()
            );
        }

        if prefix.exists() {
            fs::remove_dir_all(prefix)?;
        }
    }

    if has_modern_tests {
        let tests = read_modern_tests(&modern_tests, config.test_index)?;
        for (index, test) in tests.into_iter().enumerate() {
            environments.test_index = Some(config.test_index.unwrap_or(index));
            let test_prefix = TempDir::with_prefix_in(
                format!("test_{}", pkg.identifier.name),
                &config.test_prefix,
            )?
            .keep();
            match test {
                TestType::Commands(c) => {
                    run_commands_test(&c, &package_folder, &test_prefix, &mut environments).await?
                }
                TestType::Python { python } => {
                    // A downstream package's Python test matrix describes the Python
                    // versions supported by that package in isolation. When testing it
                    // against a specific upstream artifact, let that artifact's
                    // dependencies select the compatible Python version instead.
                    let apply_python_version = downstream_package.is_none();
                    run_python_test(
                        &python,
                        &package_folder,
                        &test_prefix,
                        &mut environments,
                        apply_python_version,
                    )
                    .await?
                }
                TestType::Perl { perl } => {
                    run_perl_test(&perl, &package_folder, &test_prefix, &mut environments).await?
                }
                TestType::R { r } => {
                    run_r_test(&r, &package_folder, &test_prefix, &mut environments).await?
                }
                TestType::Ruby { ruby } => {
                    run_ruby_test(&ruby, &package_folder, &test_prefix, &mut environments).await?
                }
                TestType::Downstream(downstream) if downstream_package.is_none() => {
                    run_downstream_test(&downstream, package_file, &test_prefix, &mut environments)
                        .await?
                }
                TestType::Downstream(_) => {
                    tracing::info!(
                        "Skipping downstream test as we are already testing a downstream package"
                    )
                }
                // This test already runs during the build process and we don't need to run it again
                TestType::PackageContents { .. } => {}
            }

            if !config.keep_test_prefix {
                remove_dir_all_force(&test_prefix)?;
            }
        }

        if environments.resolved.is_none() {
            tracing::info!(
                "{} all tests passed!",
                console::style(console::Emoji("✔", "")).green()
            );
        }
    }

    Ok(())
}

/// Execute the Python test
async fn run_python_test(
    python_test: &PythonTest,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
    apply_python_version: bool,
) -> Result<(), TestError> {
    let pkg = environments.package;
    let pkg_id = format!(
        "{}-{}-{}",
        pkg.identifier.name, pkg.identifier.version, pkg.identifier.build_string
    );
    let span = tracing::info_span!("Running python test(s)", span_color = pkg_id);
    let _guard = span.enter();

    // The version spec of the package being built
    let match_spec = match_spec_for_identifier(&pkg.identifier)?;

    // The dependencies for the test environment
    // - python_version: null -> { "": ["mypackage=xx=xx"]}
    // - python_version: 3.12 -> { "3.12": ["python=3.12", "mypackage=xx=xx"]}
    // - python_version: [3.12, 3.13] -> { "3.12": ["python=3.12", "mypackage=xx=xx"], "3.13": ["python=3.13", "mypackage=xx=xx"]}
    let python_version = if apply_python_version {
        &python_test.python_version
    } else {
        &PythonVersion::None
    };
    let mut dependencies_map: BTreeMap<String, Vec<MatchSpec>> = match python_version {
        PythonVersion::Multiple(versions) => versions
            .iter()
            .map(|version| {
                (
                    version.clone(),
                    vec![
                        MatchSpec::from_str(
                            &format!("python={}", version),
                            ParseStrictness::Lenient,
                        )
                        .unwrap(),
                        match_spec.clone(),
                    ],
                )
            })
            .collect(),
        PythonVersion::Single(version) => BTreeMap::from([(
            version.clone(),
            vec![
                MatchSpec::from_str(&format!("python={}", version), ParseStrictness::Lenient)
                    .unwrap(),
                match_spec,
            ],
        )]),
        PythonVersion::None => BTreeMap::from([("".to_string(), vec![match_spec])]),
    };

    // Add `pip` if pip_check is set to true
    if python_test.pip_check {
        dependencies_map
            .iter_mut()
            .for_each(|(_, v)| v.push("pip".parse().unwrap()));
    }

    // Run tests for each python version
    for (python_version, dependencies) in dependencies_map {
        run_python_test_inner(
            python_test,
            python_version,
            dependencies,
            path,
            prefix,
            environments,
        )
        .await?;
    }

    Ok(())
}

async fn run_python_test_inner(
    python_test: &PythonTest,
    python_version: String,
    dependencies: Vec<MatchSpec>,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let span_message = match python_version.as_str() {
        "" => "Testing with default python version".to_string(),
        _ => format!("Testing with python {}", python_version),
    };
    let span = tracing::info_span!("", message = %span_message);
    let _guard = span.enter();

    let test_prefix = prefix.join("test_env");
    let resolved_records = environments
        .prepare(TestEnvironmentKind::Run, &dependencies, &test_prefix)
        .await?;
    if environments.resolved.is_some() {
        return Ok(());
    }

    let mut imports = String::new();
    for import in &python_test.imports {
        writeln!(imports, "import {}", import)?;
    }

    let script = Script {
        content: ScriptContent::Command(imports),
        interpreter: Some("python".into()),
        ..Script::default()
    };

    let (_, _, host_platform) = configured_test_platforms(config);
    let test_dir = prefix.join("test");
    fs::create_dir_all(&test_dir)?;
    let test_env_vars = test_env_vars(&test_prefix, &test_dir, path, &resolved_records, config)?;

    let context = shared_test_context(&test_prefix, host_platform);

    script
        .run_script(
            test_env_vars.clone(),
            &test_dir,
            path,
            context.clone(),
            None::<fn(&str) -> Result<String, String>>,
            None,
            config.env_isolation,
        )
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    tracing::info!(
        "{} python imports test passed!",
        console::style(console::Emoji("✔", "")).green()
    );

    if python_test.pip_check {
        let script = Script {
            content: ScriptContent::Command("pip check".into()),
            ..Script::default()
        };
        script
            .run_script(
                test_env_vars,
                path,
                path,
                context,
                None::<fn(&str) -> Result<String, String>>,
                None,
                config.env_isolation,
            )
            .await
            .map_err(|e| TestError::TestFailed(e.to_string()))?;

        tracing::info!(
            "{} pip check passed!",
            console::style(console::Emoji("✔", "")).green()
        );
    }
    Ok(())
}

/// Execute the Perl test
async fn run_perl_test(
    perl_test: &PerlTest,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let pkg = environments.package;
    let pkg_id = format!(
        "{}-{}-{}",
        pkg.identifier.name, pkg.identifier.version, pkg.identifier.build_string
    );
    let span = tracing::info_span!("Running perl test", span_color = pkg_id);
    let _guard = span.enter();

    let match_spec = match_spec_for_identifier(&pkg.identifier)?;

    let dependencies = vec!["perl".parse().unwrap(), match_spec];

    let test_prefix = prefix.join("test_env");
    let resolved_records = environments
        .prepare(TestEnvironmentKind::Run, &dependencies, &test_prefix)
        .await?;
    if environments.resolved.is_some() {
        return Ok(());
    }

    let mut imports = String::new();
    tracing::info!("Testing perl imports:\n");

    for module in &perl_test.uses {
        writeln!(imports, "use {};", module)?;
        tracing::info!("  use {};", module);
    }
    tracing::info!("\n");

    let script = Script {
        content: ScriptContent::Command(imports.clone()),
        interpreter: Some("perl".into()),
        ..Script::default()
    };

    let test_folder = prefix.join("test_files");
    fs::create_dir_all(&test_folder)?;

    let (_, _, host_platform) = configured_test_platforms(config);
    let test_env_vars = test_env_vars(&test_prefix, &test_folder, path, &resolved_records, config)?;
    let context = shared_test_context(&test_prefix, host_platform);

    script
        .run_script(
            test_env_vars,
            &test_folder,
            path,
            context,
            None::<fn(&str) -> Result<String, String>>,
            None,
            config.env_isolation,
        )
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    Ok(())
}

/// Execute the command test
async fn run_commands_test(
    commands_test: &CommandsTest,
    path: &Path,
    test_directory: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let pkg = environments.package;
    let deps = commands_test.requirements.clone();

    let pkg_str = pkg.to_string();
    let span =
        tracing::info_span!("Running script test for", recipe = %pkg_str, span_color = pkg_str);
    let _guard = span.enter();

    let build_prefix = if !deps.build.is_empty() {
        if environments.resolved.is_none() {
            tracing::info!("Installing build dependencies");
        }
        let build_prefix = test_directory.join("test_build_env");
        let build_dependencies: Vec<MatchSpec> = deps
            .build
            .iter()
            .map(|d| d.as_match_spec().clone())
            .collect();

        environments
            .prepare(
                TestEnvironmentKind::Build,
                &build_dependencies,
                &build_prefix,
            )
            .await?;
        Some(build_prefix)
    } else {
        None
    };

    let mut dependencies: Vec<MatchSpec> =
        deps.run.iter().map(|d| d.as_match_spec().clone()).collect();

    // create environment with the test dependencies
    dependencies.push(match_spec_for_identifier(&pkg.identifier)?);

    let run_prefix = test_directory.join("test_run_env");
    let resolved_records = environments
        .prepare(TestEnvironmentKind::Run, &dependencies, &run_prefix)
        .await?;
    if environments.resolved.is_some() {
        return Ok(());
    }

    let (_, build_platform, host_platform) = configured_test_platforms(config);

    // copy all test files to a temporary directory and set it as the working
    // directory
    let test_dir = test_directory.join("test");
    CopyDir::new(path, &test_dir).run().map_err(|e| {
        TestError::IoError(std::io::Error::other(format!(
            "Failed to copy test files: {}",
            e
        )))
    })?;

    let env_vars = test_env_vars(&run_prefix, &test_dir, path, &resolved_records, config)?;

    let context = if let Some(build_prefix) = build_prefix {
        ExecutionContext::separate(
            RuntimeEnv::current(),
            build_prefix,
            build_platform,
            &run_prefix,
            host_platform,
        )
    } else {
        shared_test_context(&run_prefix, host_platform)
    };

    tracing::info!("Testing commands:");
    commands_test
        .script
        .run_script(
            env_vars,
            &test_dir,
            path,
            context,
            None::<fn(&str) -> Result<String, String>>,
            None,
            config.env_isolation,
        )
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    Ok(())
}

/// Execute the downstream test
async fn run_downstream_test(
    downstream_test: &DownstreamTest,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let pkg = environments.package;
    let downstream_spec = downstream_test.downstream.clone();
    let pkg_id = format!(
        "{}-{}-{}",
        pkg.identifier.name, pkg.identifier.version, pkg.identifier.build_string
    );

    let span = tracing::info_span!(
        "Running downstream test for",
        package = downstream_spec,
        span_color = pkg_id
    );
    let _guard = span.enter();

    // first try to resolve an environment with the downstream spec and our
    // current package
    let match_specs = [
        MatchSpec::from_str(&downstream_spec, ParseStrictness::Lenient)?,
        match_spec_for_identifier(&pkg.identifier)?,
    ];

    let resolved = environments
        .prepare(TestEnvironmentKind::Downstream, &match_specs, prefix)
        .await;

    match resolved {
        Ok(solution) => {
            let spec_name = match match_specs[0].name.clone().into_exact() {
                Some(name) => name,
                None => {
                    return Err(TestError::TestFailed(
                        "Expected exact package name in matchspec".to_string(),
                    ));
                }
            };
            // we found a solution, so let's run the downstream test with that particular
            // package!
            let downstream_package = solution
                .iter()
                .find(|s| s.package_record.name == spec_name)
                .ok_or_else(|| {
                    TestError::TestFailed(
                        "Could not find package in the resolved environment".to_string(),
                    )
                })?;

            let temp_dir = tempfile::tempdir()?;
            let package_file = temp_dir
                .path()
                .join(downstream_package.identifier.to_file_name());

            fetch_downstream_package(
                downstream_package,
                &package_file,
                &config.tool_configuration,
            )
            .await
            .wrap_err_with(|| {
                format!(
                    "failed to fetch downstream package {}",
                    downstream_package.identifier
                )
            })
            .map_err(TestError::DownstreamPackageFetch)?;

            if environments.resolved.is_some() {
                tracing::info!("Collecting downstream tests from {:?}", &package_file);
            } else {
                tracing::info!("Running downstream test with {:?}", &package_file);
            }
            run_test_inner(
                path,
                config,
                Some(package_file.clone()),
                environments.resolved.as_deref_mut(),
            )
            .await
            .inspect_err(|_| {
                tracing::error!("Downstream test with {:?} failed", &package_file);
            })?;
        }
        Err(e) => {
            // ignore the error
            tracing::warn!(
                "Downstream test could not run. Environment might be unsolvable: {:?}",
                e
            );
        }
    }

    Ok(())
}

async fn fetch_downstream_package(
    package: &RepoDataRecord,
    destination: &Path,
    config: &tool_configuration::Configuration,
) -> miette::Result<()> {
    let url = &package.url;
    if url.scheme() == "file" {
        let source = url
            .to_file_path()
            .map_err(|()| miette::miette!("invalid file URL for downstream package"))?;
        fs::tokio::copy(source, destination)
            .await
            .into_diagnostic()?;
    } else {
        let bytes = config
            .client
            .for_host(url)
            .client()
            .get(url.clone())
            .send()
            .await
            .into_diagnostic()?
            .error_for_status()
            .into_diagnostic()?
            .bytes()
            .await
            .into_diagnostic()?;
        fs::tokio::write(destination, bytes)
            .await
            .into_diagnostic()?;
    }
    Ok(())
}

/// Execute the R test
async fn run_r_test(
    r_test: &RTest,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let pkg = environments.package;
    let pkg_id = format!(
        "{}-{}-{}",
        pkg.identifier.name, pkg.identifier.version, pkg.identifier.build_string
    );
    let span = tracing::info_span!("Running R test", span_color = pkg_id);
    let _guard = span.enter();

    let match_spec = match_spec_for_identifier(&pkg.identifier)?;

    let dependencies = vec!["r-base".parse().unwrap(), match_spec];
    let test_prefix = prefix.join("test_env");
    let resolved_records = environments
        .prepare(TestEnvironmentKind::Run, &dependencies, &test_prefix)
        .await?;
    if environments.resolved.is_some() {
        return Ok(());
    }

    let mut libraries = String::new();
    tracing::info!("Testing R libraries:\n");

    for library in &r_test.libraries {
        writeln!(libraries, "library({})", library)?;
        tracing::info!("  library({})", library);
    }
    tracing::info!("\n");

    let script = Script {
        content: ScriptContent::Command(libraries.clone()),
        interpreter: Some("rscript".into()),
        ..Script::default()
    };

    let test_folder = prefix.join("test_files");
    fs::create_dir_all(&test_folder)?;

    let (_, _, host_platform) = configured_test_platforms(config);
    let test_env_vars = test_env_vars(&test_prefix, &test_folder, path, &resolved_records, config)?;
    let context = shared_test_context(&test_prefix, host_platform);

    script
        .run_script(
            test_env_vars,
            &test_folder,
            path,
            context,
            None::<fn(&str) -> Result<String, String>>,
            None,
            config.env_isolation,
        )
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    Ok(())
}

/// Execute the Ruby test
async fn run_ruby_test(
    ruby_test: &RubyTest,
    path: &Path,
    prefix: &Path,
    environments: &mut TestEnvironments<'_>,
) -> Result<(), TestError> {
    let config = environments.config;
    let pkg = environments.package;
    let pkg_id = format!(
        "{}-{}-{}",
        pkg.identifier.name, pkg.identifier.version, pkg.identifier.build_string
    );
    let span = tracing::info_span!("Running Ruby test", span_color = pkg_id);
    let _guard = span.enter();

    let match_spec = match_spec_for_identifier(&pkg.identifier)?;

    let dependencies = vec!["ruby".parse().unwrap(), match_spec];

    let test_prefix = prefix.join("test_env");
    let resolved_records = environments
        .prepare(TestEnvironmentKind::Run, &dependencies, &test_prefix)
        .await?;
    if environments.resolved.is_some() {
        return Ok(());
    }

    let mut requires = String::new();
    tracing::info!("Testing Ruby requires:\n");

    for module in &ruby_test.requires {
        writeln!(requires, "require '{}'", module)?;
        tracing::info!("  require '{}'", module);
    }
    tracing::info!("\n");

    let script = Script {
        content: ScriptContent::Command(requires.clone()),
        interpreter: Some("ruby".into()),
        ..Script::default()
    };

    let test_folder = prefix.join("test_files");
    fs::create_dir_all(&test_folder)?;

    let (_, _, host_platform) = configured_test_platforms(config);
    let test_env_vars = test_env_vars(&test_prefix, &test_folder, path, &resolved_records, config)?;
    let context = shared_test_context(&test_prefix, host_platform);

    script
        .run_script(
            test_env_vars,
            &test_folder,
            path,
            context,
            None::<fn(&str) -> Result<String, String>>,
            None,
            config.env_isolation,
        )
        .await
        .map_err(|e| TestError::TestFailed(e.to_string()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[allow(deprecated)]
    async fn exclude_newer_allows_the_test_artifact_and_preserves_package_overrides() {
        let package = tempfile::tempdir().unwrap();
        fs::create_dir_all(package.path().join("info/test")).unwrap();
        fs::write(
            package.path().join("info/index.json"),
            serde_json::to_vec(&serde_json::json!({
                "name": "cutoff-test-artifact",
                "version": "1.0",
                "build": "0",
                "build_number": 0,
                "subdir": Subdir::current().unwrap().to_string(),
                "depends": [],
                "timestamp": 1735689600000i64,
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            package.path().join("info/paths.json"),
            r#"{"paths_version":1,"paths":[]}"#,
        )
        .unwrap();
        fs::write(package.path().join("info/files"), "").unwrap();
        fs::write(
            package.path().join("info/test/test_time_dependencies.json"),
            "[]",
        )
        .unwrap();

        let test_dir = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let cutoff: jiff::Timestamp = "2020-01-01T00:00:00Z".parse().unwrap();
        let mut config = TestConfiguration {
            test_prefix: test_dir.path().join("test"),
            target_platform: None,
            host_platform: None,
            current_platform: PlatformWithVirtualPackages {
                platform: Subdir::current().unwrap(),
                virtual_packages: Vec::new(),
            },
            keep_test_prefix: false,
            test_index: None,
            channels: Vec::new(),
            channel_priority: ChannelPriority::Strict,
            solve_strategy: SolveStrategy::Highest,
            tool_configuration: tool_configuration::Configuration::builder()
                .with_cache_dir(cache_dir.path().to_path_buf())
                .finish(),
            output_dir: test_dir.path().to_path_buf(),
            exclude_newer: Some(cutoff.into()),
            env_isolation: EnvironmentIsolation::default(),
        };

        run_test(package.path(), &config, None).await.unwrap();

        config.exclude_newer = Some(
            ExcludeNewer::from_datetime(cutoff)
                .with_package_cutoff("cutoff-test-artifact".parse().unwrap(), cutoff),
        );
        assert!(matches!(
            run_test(package.path(), &config, None).await,
            Err(TestError::TestEnvironmentSetup(_))
        ));
    }

    #[tokio::test]
    async fn legacy_tests_use_build_platform_scripts() {
        let package = tempfile::tempdir().unwrap();
        let test_folder = package.path().join("info/test");
        fs::create_dir_all(&test_folder).unwrap();
        for file in ["run_test.sh", "run_test.bat", "run_test.py"] {
            fs::write(test_folder.join(file), "").unwrap();
        }

        for (platform, command_test) in [
            (Subdir::Linux64, "run_test.sh"),
            (Subdir::Win64, "run_test.bat"),
        ] {
            let (_, tests) = legacy_tests_from_folder(package.path(), platform)
                .await
                .unwrap();
            let mut test_files = tests
                .into_iter()
                .map(|test| match test {
                    Tests::Commands(path) | Tests::Python(path) => {
                        path.file_name().unwrap().to_string_lossy().into_owned()
                    }
                })
                .collect::<Vec<_>>();
            test_files.sort();

            let mut expected = vec![command_test.to_string(), "run_test.py".to_string()];
            expected.sort();
            assert_eq!(test_files, expected);
        }
    }

    #[test]
    fn shared_test_context_executes_the_host_prefix_platform() {
        let context = shared_test_context(Path::new("test-prefix"), Subdir::WinArm64);
        assert_eq!(context.build().path(), Path::new("test-prefix"));
        assert_eq!(context.host().path(), Path::new("test-prefix"));
        assert_eq!(context.build().platform(), Subdir::WinArm64);
        assert_eq!(context.host().platform(), Subdir::WinArm64);
    }

    /// Verifies that a trailing-underscore version (the openssl ordering
    /// convention, e.g. `3.7_`) is assembled into a `MatchSpec` that matches the
    /// exact version, without degrading into the broken string re-parse result.
    /// Reproduces and guards <https://github.com/prefix-dev/rattler-build/issues/2590>.
    #[test]
    fn match_spec_for_trailing_underscore_version() {
        let identifier = ArchiveIdentifier {
            name: "tmux".to_string(),
            version: "3.7_".to_string(),
            build_string: "hd811a6c_0".to_string(),
        };

        let spec = match_spec_for_identifier(&identifier).expect("should build a MatchSpec");

        // Name matches exactly.
        assert_eq!(
            spec.name,
            PackageNameMatcher::Exact(PackageName::try_from("tmux").unwrap())
        );

        // The version must equal `3.7_` exactly, not be truncated to `3.7`.
        let expected_version = Version::from_str("3.7_", ParseStrictness::Strict).unwrap();
        assert_eq!(
            spec.version,
            Some(VersionSpec::Exact(
                EqualityOperator::Equals,
                expected_version.clone()
            ))
        );

        // The build string must be preserved fully, without swallowing the `_`.
        assert_eq!(
            spec.build,
            Some(StringMatcher::Exact("hd811a6c_0".to_string()))
        );

        // Key regression point: `3.7_` and `3.7` are different versions; the
        // trailing underscore must not be dropped.
        assert_ne!(
            expected_version,
            Version::from_str("3.7", ParseStrictness::Strict).unwrap()
        );
    }

    /// Same trailing-underscore bug, but with a letter before the underscore
    /// (e.g. `3.7a_`). The old string round-trip truncates the version to `3.7a`
    /// and swallows `_=` into the build string; the typed path must keep the
    /// full `3.7a_` version and the intact build string.
    /// Reproduces and guards <https://github.com/prefix-dev/rattler-build/issues/2590>.
    #[test]
    fn match_spec_for_trailing_underscore_after_letter_version() {
        let identifier = ArchiveIdentifier {
            name: "tmux".to_string(),
            version: "3.7a_".to_string(),
            build_string: "hd811a6c_0".to_string(),
        };

        let spec = match_spec_for_identifier(&identifier).expect("should build a MatchSpec");

        // The version must equal `3.7a_` exactly, not be truncated to `3.7a`.
        let expected_version = Version::from_str("3.7a_", ParseStrictness::Strict).unwrap();
        assert_eq!(
            spec.version,
            Some(VersionSpec::Exact(
                EqualityOperator::Equals,
                expected_version.clone()
            ))
        );

        // The build string must be preserved fully, without swallowing the `_`.
        assert_eq!(
            spec.build,
            Some(StringMatcher::Exact("hd811a6c_0".to_string()))
        );

        // `3.7a_` and `3.7a` are different versions; the trailing underscore
        // must not be dropped.
        assert_ne!(
            expected_version,
            Version::from_str("3.7a", ParseStrictness::Strict).unwrap()
        );
    }

    /// Directly compares the old "string round-trip parse" path against the new
    /// typed-assembly path.
    ///
    /// The old path `MatchSpec::from_str("tmux=3.7_=hd811a6c_0")` used to
    /// tokenize the `_=` incorrectly, yielding `version=3.7` (underscore
    /// dropped) and `build="_=hd811a6c_0"` (the `_=` swallowed), which failed to
    /// match the real artifact `version=3.7_`, `build=hd811a6c_0` and made the
    /// solver report "No candidates were found". `rattler_conda_types` 0.49 fixed
    /// that tokenization, so both paths now agree; we keep asserting on both so a
    /// regression on either side is caught.
    /// See <https://github.com/prefix-dev/rattler-build/issues/2590>.
    #[test]
    fn string_roundtrip_and_typed_path_agree() {
        let (name, version, build) = ("tmux", "3.7_", "hd811a6c_0");

        let legacy = MatchSpec::from_str(
            &format!("{name}={version}={build}"),
            ParseStrictness::Lenient,
        )
        .expect("string round-trip parses");
        assert_eq!(
            legacy.version,
            Some(VersionSpec::Exact(
                EqualityOperator::Equals,
                Version::from_str("3.7_", ParseStrictness::Strict).unwrap()
            )),
            "the trailing underscore must be kept as part of the version"
        );
        assert_eq!(
            legacy.build,
            Some(StringMatcher::Exact(build.to_string())),
            "the build string must not swallow the `_=`"
        );

        // New path: assembles the spec from typed fields, no parsing involved.
        let fixed = match_spec_for_identifier(&ArchiveIdentifier {
            name: name.to_string(),
            version: version.to_string(),
            build_string: build.to_string(),
        })
        .expect("new path builds a MatchSpec");
        assert_eq!(
            fixed.version,
            Some(VersionSpec::Exact(
                EqualityOperator::Equals,
                Version::from_str("3.7_", ParseStrictness::Strict).unwrap()
            ))
        );
        assert_eq!(fixed.build, Some(StringMatcher::Exact(build.to_string())));

        assert_eq!(legacy.version, fixed.version);
        assert_eq!(legacy.build, fixed.build);
    }

    /// A regular version (no trailing underscore) must also assemble correctly,
    /// ensuring the fix introduces no regression.
    #[test]
    fn match_spec_for_regular_version() {
        let identifier = ArchiveIdentifier {
            name: "python".to_string(),
            version: "3.12.1".to_string(),
            build_string: "h1234567_0".to_string(),
        };

        let spec = match_spec_for_identifier(&identifier).expect("should build a MatchSpec");

        assert_eq!(
            spec.version,
            Some(VersionSpec::Exact(
                EqualityOperator::Equals,
                Version::from_str("3.12.1", ParseStrictness::Strict).unwrap()
            ))
        );
        assert_eq!(
            spec.build,
            Some(StringMatcher::Exact("h1234567_0".to_string()))
        );
    }

    #[tokio::test]
    #[allow(deprecated)]
    async fn run_test_caches_dependencies_in_persistent_cache_and_isolates_tested_package() {
        let platform = Subdir::current().unwrap();

        // Build a dependency package in a local channel.
        let dep_src = tempfile::tempdir().unwrap();
        fs::create_dir_all(dep_src.path().join("info")).unwrap();
        fs::write(
            dep_src.path().join("info/index.json"),
            serde_json::to_vec(&serde_json::json!({
                "name": "cached-test-dep",
                "version": "1.0",
                "build": "0",
                "build_number": 0,
                "subdir": platform.to_string(),
                "depends": [],
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            dep_src.path().join("info/paths.json"),
            r#"{"paths_version":1,"paths":[]}"#,
        )
        .unwrap();
        fs::write(dep_src.path().join("info/files"), "").unwrap();

        let channel_dir = tempfile::tempdir().unwrap();
        let channel_subdir = channel_dir.path().join(platform.to_string());
        fs::create_dir_all(&channel_subdir).unwrap();
        create_conda_from_directory(dep_src.path(), &channel_subdir).unwrap();
        index_fs(IndexFsConfig {
            channel: channel_dir.path().to_path_buf(),
            target_platform: Some(platform),
            repodata_patch: None,
            write_zst: false,
            write_shards: false,
            repodata_revisions: Vec::new(),
            package_revision_assignment: Default::default(),
            force: false,
            max_parallel: 1,
            multi_progress: None,
        })
        .await
        .unwrap();

        // Build the package under test which depends on `cached-test-dep`.
        let package = tempfile::tempdir().unwrap();
        fs::create_dir_all(package.path().join("info/test")).unwrap();
        fs::write(
            package.path().join("info/index.json"),
            serde_json::to_vec(&serde_json::json!({
                "name": "tested-pkg",
                "version": "1.0",
                "build": "0",
                "build_number": 0,
                "subdir": platform.to_string(),
                "depends": ["cached-test-dep"],
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            package.path().join("info/paths.json"),
            r#"{"paths_version":1,"paths":[]}"#,
        )
        .unwrap();
        fs::write(package.path().join("info/files"), "").unwrap();
        fs::write(
            package.path().join("info/test/test_time_dependencies.json"),
            "[]",
        )
        .unwrap();

        // A configured layer that serves the dependency and, by its filter,
        // also the package under test, which must still stay out of it.
        let layer_dir = tempfile::tempdir().unwrap();
        let (with_layer, _) = rattler_config::config::ConfigBase::<
            rattler_config::config::NoExtension,
        >::from_toml_str(&format!(
            "[[package-cache.layers]]\npath = {:?}\ninclude = [\"cached-test-dep\", \"tested-pkg\"]",
            layer_dir.path()
        ))
        .unwrap();

        for package_cache_config in [Default::default(), with_layer.common.package_cache] {
            let configured_layer = package_cache_config.layers.is_some();
            let test_dir = tempfile::tempdir().unwrap();
            let cache_dir = tempfile::tempdir().unwrap();
            let pkgs_cache_dir = cache_dir.path().join(rattler_cache::PACKAGE_CACHE_DIR);

            let config = TestConfiguration {
                test_prefix: test_dir.path().join("test"),
                target_platform: None,
                host_platform: None,
                current_platform: PlatformWithVirtualPackages {
                    platform,
                    virtual_packages: Vec::new(),
                },
                keep_test_prefix: false,
                test_index: None,
                channels: vec![
                    Channel::try_from_directory(channel_dir.path())
                        .unwrap()
                        .into(),
                ],
                channel_priority: ChannelPriority::Strict,
                solve_strategy: SolveStrategy::Highest,
                tool_configuration: tool_configuration::Configuration::builder()
                    .with_cache_dir(cache_dir.path().to_path_buf())
                    .with_package_cache_config(package_cache_config)
                    .finish(),
                output_dir: test_dir.path().to_path_buf(),
                exclude_newer: None,
                env_isolation: EnvironmentIsolation::default(),
            };

            run_test(package.path(), &config, None).await.unwrap();

            // The test dependency must be persisted in the first matching
            // layer: the configured one if present, else the default cache.
            let dep = "cached-test-dep-1.0-0/info/index.json";
            assert_eq!(
                layer_dir.path().join(dep).exists(),
                configured_layer,
                "configured layer: {configured_layer}"
            );
            assert_eq!(
                pkgs_cache_dir.join(dep).exists(),
                !configured_layer,
                "configured layer: {configured_layer}"
            );
            // The package under test must stay isolated in the temporary cache layer.
            for dir in [layer_dir.path(), pkgs_cache_dir.as_path()] {
                assert!(
                    !dir.join("tested-pkg-1.0-0").exists(),
                    "expected tested package to not be written to {}",
                    dir.display()
                );
            }
        }
    }
}
