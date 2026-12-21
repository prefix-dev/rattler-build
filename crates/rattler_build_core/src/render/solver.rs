use std::{future::IntoFuture, path::Path};
use tracing::Instrument;

use crate::{metadata::PlatformWithVirtualPackages, packaging::Files, tool_configuration};
use comfy_table::Table;
use console::style;
use futures::FutureExt;
use indicatif::HumanBytes;
use itertools::Itertools;
use miette::{IntoDiagnostic, WrapErr};
use rattler::install::{DefaultProgressFormatter, IndicatifReporter, Installer};
use rattler_conda_types::{
    ChannelNoticeLevel, ChannelOrMultiChannel, MatchSpec, PrefixRecord, RepoDataRecord, Subdir,
};
use rattler_repodata_gateway::{ChannelNoticeResult, Source};
use rattler_solve::{
    ChannelPriority, ChannelRepoData, ExcludeNewer, SolveStrategy, SolverImpl, SolverTask,
    resolvo::Solver,
};

use super::reporters::GatewayReporter;

fn print_as_table(packages: &[RepoDataRecord]) {
    let mut table = Table::new();
    table.load_style(comfy_table::presets::UTF8_FULL_CONDENSED.with_rounded_corners());
    table.set_header(vec![
        "Package", "Version", "Build", "Channel", "Size",
        // "License",
    ]);
    let column = table.column_mut(4).expect("This should be column five");
    column.set_cell_alignment(comfy_table::CellAlignment::Right);

    for package in packages
        .iter()
        .sorted_by_key(|p| p.package_record.name.as_normalized())
    {
        let channel_short = if package.channel.as_deref().unwrap_or_default().contains('/') {
            package
                .channel
                .as_ref()
                .and_then(|s| s.rsplit('/').find(|s| !s.is_empty()))
                .expect("expected channel to be defined and contain '/'")
                .to_string()
        } else {
            package.channel.as_deref().unwrap_or_default().to_string()
        };

        table.add_row([
            package.package_record.name.as_normalized().to_string(),
            package.package_record.version.to_string(),
            package.package_record.build.to_string(),
            channel_short,
            HumanBytes(package.package_record.size.unwrap_or(0)).to_string(),
            // package.package_record.license.clone().unwrap_or_else(|| "".to_string()),
        ]);
    }

    tracing::info!("\n{table}");
}

#[allow(clippy::too_many_arguments)]
pub async fn solve_environment(
    name: &str,
    specs: &[MatchSpec],
    target_platform: &PlatformWithVirtualPackages,
    channels: &[ChannelOrMultiChannel],
    tool_configuration: &tool_configuration::Configuration,
    channel_priority: ChannelPriority,
    solve_strategy: SolveStrategy,
    exclude_newer: Option<ExcludeNewer>,
) -> miette::Result<Vec<RepoDataRecord>> {
    let span_msg = format!("Resolving {name} environment");
    let span = tracing::info_span!("", message = %span_msg);
    async {
        let vp_string = format!("[{}]", target_platform.virtual_packages.iter().format(", "));

        tracing::info!(
            "  Platform: {} {}",
            target_platform.platform,
            style(vp_string).dim()
        );
        tracing::info!("  Channels: ");
        for tier in channels {
            for channel in tier.channels() {
                let name = tool_configuration
                    .channel_config
                    .canonical_name(channel.base_url.url());
                match tier.multi_channel_name() {
                    Some(group) => tracing::info!(
                        "   - {} {}",
                        name,
                        style(format!("(multichannel {group})")).dim()
                    ),
                    None => tracing::info!("   - {}", name),
                }
            }
        }
        tracing::info!("  Specs:");
        for spec in specs {
            tracing::info!("   - {}", spec);
        }

        let repo_data = load_repodatas(
            channels,
            target_platform.platform,
            specs,
            tool_configuration,
        )
        .await?;

        // Now that we parsed and downloaded all information, construct the packaging
        // problem that we need to solve. We do this by constructing a
        // `SolverProblem`. This encapsulates all the information required to be
        // able to solve the problem.
        let solver_task = SolverTask {
            virtual_packages: target_platform.virtual_packages.clone(),
            specs: specs.to_vec(),
            channel_priority,
            strategy: solve_strategy,
            exclude_newer,
            // The gateway marks the repodata of every channel of a
            // multichannel with its name, so the solver puts them in one
            // priority tier.
            ..SolverTask::from_iter(repo_data.iter().map(|repo_data| ChannelRepoData {
                records: repo_data.iter(),
                multi_channel: repo_data.multi_channel(),
            }))
        };

        // Next, use a solver to solve this specific problem. This provides us with all
        // the operations we need to apply to our environment to bring it up to
        // date.
        let _permit = tool_configuration
            .solve_semaphore
            .acquire()
            .await
            .into_diagnostic()?;
        let solver_result = tool_configuration
            .fancy_log_handler
            .wrap_in_progress("solving", move || Solver.solve(solver_task))
            .into_diagnostic()?;

        // Print the result as a table
        print_as_table(&solver_result.records);

        Ok(solver_result.records)
    }
    .instrument(span)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn create_environment(
    name: &str,
    specs: &[MatchSpec],
    target_platform: &PlatformWithVirtualPackages,
    target_prefix: &Path,
    channels: &[ChannelOrMultiChannel],
    tool_configuration: &tool_configuration::Configuration,
    channel_priority: ChannelPriority,
    solve_strategy: SolveStrategy,
    exclude_newer: Option<ExcludeNewer>,
) -> miette::Result<Vec<RepoDataRecord>> {
    let required_packages = solve_environment(
        name,
        specs,
        target_platform,
        channels,
        tool_configuration,
        channel_priority,
        solve_strategy,
        exclude_newer,
    )
    .await?;

    install_packages(
        name,
        &required_packages,
        target_platform.platform,
        target_prefix,
        tool_configuration,
    )
    .await?;

    Ok(required_packages)
}

fn display_channel_notices(
    notices: &[ChannelNoticeResult],
    tool_configuration: &tool_configuration::Configuration,
) {
    let mut displayed = tool_configuration.displayed_channel_notices.lock().unwrap();

    for result in notices {
        let channel_url = result.channel.url().as_str().to_owned();
        if !displayed.insert((channel_url, result.notice.id.clone())) {
            continue;
        }

        let channel = tool_configuration
            .channel_config
            .canonical_name(result.channel.url());
        let message = format!("Channel notice from {channel}:\n{}", result.notice.message);
        match result.notice.level {
            ChannelNoticeLevel::Info => tracing::info!("{message}"),
            ChannelNoticeLevel::Warning => tracing::warn!("{message}"),
            ChannelNoticeLevel::Critical => tracing::error!("{message}"),
        }
    }
}

/// Load repodata from channels. Only includes necessary records for platform &
/// specs. Each multichannel is queried as one priority tier.
pub async fn load_repodatas(
    channels: &[ChannelOrMultiChannel],
    target_platform: Subdir,
    specs: &[MatchSpec],
    tool_configuration: &tool_configuration::Configuration,
) -> miette::Result<Vec<rattler_repodata_gateway::RepoData>> {
    // Callers can prepend local output channels after resolving the user's list.
    crate::types::validate_channels(channels).into_diagnostic()?;
    let sources = channels
        .iter()
        .cloned()
        .map(Source::try_from)
        .collect::<Result<Vec<_>, _>>()
        .into_diagnostic()?;

    let result = tool_configuration
        .repodata_gateway
        .query(sources, [target_platform, Subdir::NoArch], specs.to_vec())
        .channel_notices(true)
        .with_reporter(
            GatewayReporter::builder()
                .with_multi_progress(
                    tool_configuration
                        .fancy_log_handler
                        .multi_progress()
                        .clone(),
                )
                .with_progress_template(tool_configuration.fancy_log_handler.default_bytes_style())
                .with_finish_template(
                    tool_configuration
                        .fancy_log_handler
                        .finished_progress_style(),
                )
                .finish(),
        )
        .recursive(true)
        .into_future()
        .boxed()
        .await
        .into_diagnostic()?;

    tool_configuration
        .fancy_log_handler
        .multi_progress()
        .clear()
        .unwrap();

    // `query` returns a `RepoDataQueryOutput`: repodata records plus any
    // non-fatal warnings gathered during the query (e.g. CEP-42 channel
    // relations). Surface the warnings to the user instead of dropping them,
    // then return the records.
    for warning in &result.warnings {
        tracing::warn!("{warning}");
    }
    display_channel_notices(&result.notices, tool_configuration);

    Ok(result.repodata)
}

pub async fn install_packages(
    name: &str,
    required_packages: &[RepoDataRecord],
    target_platform: Subdir,
    target_prefix: &Path,
    tool_configuration: &tool_configuration::Configuration,
) -> miette::Result<()> {
    let span_msg = format!("Installing {name} environment");
    let span = tracing::info_span!("", message = %span_msg);
    async {
        // Trigger the lazy span header so it prints before indicatif progress bars.
        // Empty string produces no visible output ("".lines() yields nothing).
        tracing::info!("");

        // Make sure the target prefix exists, regardless of whether we'll actually
        // install anything in there.
        let prefix = rattler_conda_types::prefix::Prefix::create(target_prefix)
            .into_diagnostic()
            .wrap_err_with(|| {
                format!(
                    "failed to create target prefix: {}",
                    target_prefix.display()
                )
            })?;

        if !prefix.path().join("conda-meta/history").exists() {
            // Create an empty history file if it doesn't exist
            fs_err::create_dir_all(prefix.path().join("conda-meta")).into_diagnostic()?;
            fs_err::File::create(prefix.path().join("conda-meta/history")).into_diagnostic()?;
        }

        let installed_packages =
            PrefixRecord::collect_from_prefix(target_prefix).into_diagnostic()?;

        if !installed_packages.is_empty() && name.starts_with("host") {
            // we have to clean up extra files in the prefix
            let extra_files = Files::from_prefix(target_prefix, &Default::default(), None, None)
                .into_diagnostic()?;

            tracing::info!(
                "Cleaning up {} files in the prefix from a previous build.",
                extra_files.new_files.len()
            );

            for f in extra_files.new_files {
                if !f.is_dir() {
                    fs_err::remove_file(target_prefix.join(f)).into_diagnostic()?;
                }
            }
        }

        let mut installer =
            Installer::new()
                .with_download_client(tool_configuration.client.get_client().clone())
                .with_target_platform(target_platform)
                .with_execute_link_scripts(true)
                .with_package_cache(tool_configuration.package_cache.clone())
                .with_installed_packages(installed_packages)
                .with_max_concurrent_requests(
                    tool_configuration
                        .max_concurrent_downloads
                        .or(tool_configuration.io_concurrency_limit)
                        .unwrap_or_else(
                            rattler_config::config::concurrency::default_max_concurrent_downloads,
                        ),
                )
                .with_reporter(
                    IndicatifReporter::builder()
                        .with_multi_progress(
                            tool_configuration
                                .fancy_log_handler
                                .multi_progress()
                                .clone(),
                        )
                        .with_formatter(DefaultProgressFormatter::default().with_prefix(
                            tool_configuration.fancy_log_handler.with_indent_levels(""),
                        ))
                        .finish(),
                );

        if let Some(io_concurrency_limit) = tool_configuration.io_concurrency_limit {
            installer = installer.with_io_concurrency_limit(io_concurrency_limit);
        }

        installer
            .install(&target_prefix, required_packages.to_owned())
            .await
            .into_diagnostic()?;

        tracing::info!(
            "{} Successfully updated the {name} environment",
            console::style(console::Emoji("✔", "")).green(),
        );

        Ok(())
    }
    .instrument(span)
    .await
}

#[cfg(test)]
mod tests {
    use rattler_conda_types::{Channel, ChannelNotice, ChannelUrl};

    use super::*;

    #[tokio::test]
    async fn loads_channel_notices_with_repodata() {
        let channel_dir = tempfile::tempdir().unwrap();
        for subdir in ["linux-64", "noarch"] {
            let subdir = channel_dir.path().join(subdir);
            fs_err::create_dir(&subdir).unwrap();
            fs_err::write(
                subdir.join("repodata.json"),
                r#"{
                    "info": {},
                    "packages": {},
                    "packages.conda": {
                        "demo-1.0-0.conda": {
                            "build": "0",
                            "build_number": 0,
                            "depends": [],
                            "name": "demo",
                            "version": "1.0"
                        }
                    },
                    "repodata_version": 1
                }"#,
            )
            .unwrap();
        }
        fs_err::write(
            channel_dir.path().join("notices.json"),
            r#"{"notices":[{"id":"test","message":"Test channel notice","level":"warning"}]}"#,
        )
        .unwrap();

        let cache_dir = tempfile::tempdir().unwrap();
        let configuration = tool_configuration::Configuration::builder()
            .with_cache_dir(cache_dir.path().to_path_buf())
            .finish();
        let channel = Channel::try_from_directory(channel_dir.path()).unwrap();

        let spec = MatchSpec {
            name: rattler_conda_types::PackageNameMatcher::Exact("demo".parse().unwrap()),
            ..Default::default()
        };
        load_repodatas(&[channel.into()], Subdir::Linux64, &[spec], &configuration)
            .await
            .unwrap();

        assert_eq!(
            configuration
                .displayed_channel_notices
                .lock()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn displays_channel_notices_only_once_per_channel_and_id() {
        let cache_dir = tempfile::tempdir().unwrap();
        let configuration = tool_configuration::Configuration::builder()
            .with_cache_dir(cache_dir.path().to_path_buf())
            .finish();
        let channel = ChannelUrl::from(url::Url::parse("https://example.com/channel").unwrap());

        let notice = |id: &str, message: &str, level| ChannelNoticeResult {
            channel: channel.clone(),
            notice: ChannelNotice {
                id: id.to_owned(),
                message: message.to_owned(),
                level,
                created_at: None,
                expires_at: None,
                interval: None,
            },
        };
        let notices = [
            notice("info", "Informational message", ChannelNoticeLevel::Info),
            notice("warning", "Warning message", ChannelNoticeLevel::Warning),
            notice("critical", "Critical message", ChannelNoticeLevel::Critical),
        ];

        display_channel_notices(&notices, &configuration);
        display_channel_notices(&notices, &configuration);

        assert_eq!(
            configuration
                .displayed_channel_notices
                .lock()
                .unwrap()
                .len(),
            notices.len()
        );
    }
}
