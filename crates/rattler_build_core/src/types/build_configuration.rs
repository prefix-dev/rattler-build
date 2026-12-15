//! All the metadata that makes up a recipe file
use std::collections::BTreeMap;

use rattler_build_jinja::{JinjaConfig, Variable};
use rattler_build_recipe::stage1::HashInfo;
use rattler_build_types::NormalizedKey;
use rattler_conda_types::{Channel, ChannelUrl, PackageName, RepodataRevision, Subdir};
use rattler_solve::{ChannelPriority, ExcludeNewer, SolveStrategy};
use serde::{Deserialize, Serialize};

use crate::types::{
    Directories, MultiChannelUrls, PackageIdentifier, PackagingSettings,
    PlatformWithVirtualPackages,
};

use rattler_build_script::{EnvironmentIsolation, SandboxConfiguration};

/// Default value for store recipe for backwards compatibility
fn default_true() -> bool {
    true
}

// Build metadata omits the cutoff, but older callers may supply a scalar when
// deserializing a build configuration.
fn deserialize_exclude_newer<'de, D>(deserializer: D) -> Result<Option<ExcludeNewer>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<jiff::Timestamp>::deserialize(deserializer).map(|cutoff| cutoff.map(Into::into))
}
/// The configuration for a build of a package
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildConfiguration {
    /// The target platform for the build
    pub target_platform: Subdir,
    /// The host platform (usually target platform, but for `noarch` it's the
    /// build platform)
    pub host_platform: PlatformWithVirtualPackages,
    /// The build platform (the platform that the build is running on)
    pub build_platform: PlatformWithVirtualPackages,
    /// The selected variant for this build
    pub variant: BTreeMap<NormalizedKey, Variable>,
    /// The computed hash of the variant
    pub hash: HashInfo,
    /// The directories for the build (work, source, build, host, ...)
    pub directories: Directories,
    /// The channels to use when resolving environments
    pub channels: Vec<ChannelUrl>,
    /// The multichannels among `channels`, whose channels share one priority
    /// tier when solving
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub multichannels: Vec<MultiChannelUrls>,
    /// The channel priority that is used to resolve dependencies
    pub channel_priority: ChannelPriority,
    /// The solve strategy to use when resolving dependencies
    pub solve_strategy: SolveStrategy,
    /// The timestamp to use for the build
    pub timestamp: jiff::Timestamp,
    /// All subpackages coming from this output or other outputs from the same
    /// recipe
    pub subpackages: BTreeMap<PackageName, PackageIdentifier>,
    /// Package format (.tar.bz2 or .conda)
    pub packaging_settings: PackagingSettings,
    /// Whether to store the recipe and build instructions in the final package
    /// or not
    #[serde(skip_serializing, default = "default_true")]
    pub store_recipe: bool,
    /// Whether to set additional environment variables to force colors in the
    /// build script or not
    #[serde(skip_serializing, default = "default_true")]
    pub force_colors: bool,

    /// Whether experimental features are enabled for this build invocation.
    #[serde(skip_serializing, default)]
    pub experimental: bool,

    /// The environment isolation mode for build scripts
    #[serde(skip_serializing, default)]
    pub env_isolation: EnvironmentIsolation,

    /// The configuration for the sandbox
    #[serde(skip_serializing, default)]
    pub sandbox_config: Option<SandboxConfiguration>,
    /// Exclude packages according to global, channel, and package cutoff dates.
    #[serde(
        skip_serializing,
        default,
        deserialize_with = "deserialize_exclude_newer"
    )]
    pub exclude_newer: Option<ExcludeNewer>,
    /// Repodata revision to target when writing package metadata.
    #[serde(skip_serializing, default)]
    pub repodata_revision: RepodataRevision,

    /// All variant keys and their possible values from the variant
    /// configuration (not just the ones the recipe actually uses). When
    /// `--pass-all-variants-as-env` is passed, the keys among these
    /// that only have a single possible value are exported as environment
    /// variables to the build script in addition to the variant keys the
    /// recipe actually uses. Empty unless that flag is set.
    #[serde(skip_serializing, default)]
    pub all_variants: BTreeMap<NormalizedKey, Vec<Variable>>,
}

impl BuildConfiguration {
    /// Apply the cutoff while allowing packages from this build's output channel.
    /// Explicit package cutoffs still take precedence over the output channel.
    pub fn exclude_newer_with_build_outputs(&self) -> Option<ExcludeNewer> {
        self.exclude_newer.clone().map(|policy| {
            match Channel::try_from_directory(&self.directories.output_dir) {
                Ok(channel) => policy
                    .with_channel_cutoff(channel.base_url.url().as_str(), jiff::Timestamp::MAX),
                // Rendering can resolve dependencies before creating an output
                // directory. No output channel is available in that case.
                Err(_) => policy,
            }
        })
    }

    /// true if the build is cross-compiling
    pub fn cross_compilation(&self) -> bool {
        self.target_platform != self.build_platform.platform
    }

    /// Retrieve the sandbox configuration for this output
    pub fn sandbox_config(&self) -> Option<&SandboxConfiguration> {
        self.sandbox_config.as_ref()
    }

    /// Construct a `JinjaConfig` from the given `BuildConfiguration`
    pub fn selector_config(&self) -> JinjaConfig {
        JinjaConfig {
            target_platform: self.target_platform,
            host_platform: self.host_platform.platform,
            build_platform: self.build_platform.platform,
            variant: self.variant.clone(),
            experimental: self.experimental,
            undefined_behavior: rattler_build_jinja::UndefinedBehavior::Lenient,
            recipe_path: None,
        }
    }

    /// Variant keys from `all_variants` that only have a single possible
    /// value (empty unless `--pass-all-variants-as-env` was passed).
    pub fn single_value_variants(&self) -> BTreeMap<NormalizedKey, Variable> {
        self.all_variants
            .iter()
            .filter_map(|(key, values)| match values.as_slice() {
                [value] => Some((key.clone(), value.clone())),
                _ => None,
            })
            .collect()
    }

    /// The variant keys the recipe actually uses, plus (only when
    /// `--pass-all-variants-as-env` was passed) any additional variant keys
    /// that only have a single possible value. Used for provenance data
    /// (e.g. the `variant_config.yaml` stored in the package) rather than
    /// hashing or build-string computation.
    pub fn variant_with_single_value_extras(&self) -> BTreeMap<NormalizedKey, Variable> {
        let mut variant = self.variant.clone();
        for (key, value) in self.single_value_variants() {
            variant.entry(key).or_insert(value);
        }
        variant
    }
}

#[cfg(test)]
mod tests {
    use rattler_conda_types::{PackageRecord, RepoDataRecord, Version, utils::TimestampMs};
    use rattler_solve::TimestampPolicy;

    use super::*;

    fn build_configuration() -> BuildConfiguration {
        let output: crate::metadata::Output = serde_yaml::from_str(include_str!(
            "../../../../test-data/rendered_recipes/rich_recipe.yaml"
        ))
        .unwrap();
        output.build_configuration
    }

    #[test]
    #[allow(deprecated)]
    fn exclude_newer_exempts_only_the_build_output_channel() {
        let output_dir = tempfile::tempdir().unwrap();
        let dependency_dir = tempfile::tempdir().unwrap();
        let output_channel = Channel::try_from_directory(output_dir.path()).unwrap();
        let dependency_channel = Channel::try_from_directory(dependency_dir.path()).unwrap();
        let package: PackageName = "fresh-output".parse().unwrap();
        let cutoff: jiff::Timestamp = "2020-01-01T00:00:00Z".parse().unwrap();
        let timestamp =
            TimestampMs::from("2025-01-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap());
        let mut config = build_configuration();
        config.directories.output_dir = output_dir.path().to_path_buf();
        config.exclude_newer = Some(cutoff.into());

        let record = |channel: &str, timestamp| RepoDataRecord {
            package_record: PackageRecord {
                timestamp,
                ..PackageRecord::new(
                    package.clone(),
                    "1.0".parse::<Version>().unwrap(),
                    "0".parse().unwrap(),
                )
            },
            identifier: "fresh-output-1.0-0.conda".parse().unwrap(),
            url: "https://example.com/channel/noarch/fresh-output-1.0-0.conda"
                .parse()
                .unwrap(),
            channel: Some(channel.to_string()),
        };
        let output_url = output_channel.base_url.url().as_str();
        let policy = config.exclude_newer_with_build_outputs().unwrap();
        assert!(!policy.is_excluded(&record(output_url, Some(timestamp))));
        assert!(policy.is_excluded(&record(
            dependency_channel.base_url.url().as_str(),
            Some(timestamp),
        )));
        assert!(policy.is_excluded(&record("https://example.com/channel/", Some(timestamp))));
        assert!(policy.is_excluded(&record(output_url, None)));

        config.exclude_newer = Some(
            ExcludeNewer::from_datetime(cutoff)
                .with_package_cutoff(package.clone(), cutoff)
                .with_timestamp_policy(TimestampPolicy::AllowMissing),
        );
        let policy = config.exclude_newer_with_build_outputs().unwrap();
        assert!(policy.is_excluded(&record(output_url, Some(timestamp))));
        assert!(!policy.is_excluded(&record(output_url, None)));
    }

    #[test]
    fn exclude_newer_is_omitted_from_metadata_and_accepts_legacy_scalar() {
        let mut config = build_configuration();
        let cutoff: jiff::Timestamp = "2020-01-01T00:00:00Z".parse().unwrap();
        config.exclude_newer = Some(
            ExcludeNewer::from_datetime(cutoff)
                .with_channel_cutoff("https://example.com/channel/", jiff::Timestamp::MAX),
        );
        let mut serialized = serde_json::to_value(&config).unwrap();
        assert!(serialized.get("exclude_newer").is_none());
        let parsed: BuildConfiguration = serde_json::from_value(serialized.clone()).unwrap();
        assert!(parsed.exclude_newer.is_none());

        serialized["exclude_newer"] = serde_json::json!("2020-01-01T00:00:00Z");
        let parsed: BuildConfiguration = serde_json::from_value(serialized).unwrap();
        assert_eq!(
            parsed.exclude_newer,
            Some(ExcludeNewer::from_datetime(cutoff))
        );
    }
}
