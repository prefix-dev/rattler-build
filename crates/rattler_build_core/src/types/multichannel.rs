//! Multichannels: named groups of channels that share one channel priority
//! tier when solving.
//!
//! Build and test configurations keep their channels as a flat, ordered list
//! of URLs, so everything that does not care about multichannels (indexing,
//! metadata, skip-existing checks) keeps working unchanged. The grouping is
//! carried next to it as a list of [`MultiChannelUrls`], and only the
//! repodata query and the solve use it.

use rattler_conda_types::{
    Channel, ChannelConfig, ChannelOrMultiChannel, ChannelSpecifier, ChannelUrl, MultiChannel,
    MultiChannelError, MultiChannels,
};
use rattler_repodata_gateway::{MultiSource, Source};
use serde::{Deserialize, Serialize};

/// The channel URLs of a named multichannel, in order of preference.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MultiChannelUrls {
    /// The name of the multichannel.
    pub name: String,
    /// The URLs of the channels of the multichannel, in order of preference.
    pub channels: Vec<ChannelUrl>,
}

impl From<&MultiChannel> for MultiChannelUrls {
    fn from(multi_channel: &MultiChannel) -> Self {
        Self {
            name: multi_channel.name.clone(),
            channels: multi_channel
                .channels
                .iter()
                .map(|channel| channel.base_url.clone())
                .collect(),
        }
    }
}

/// Resolves channels against the multichannel definitions and splits them
/// into the flat list of channel URLs and the multichannels among them.
///
/// A name that matches a definition in `multichannels` resolves to all of its
/// channels, and an inline multichannel (`NAME=CHANNEL,CHANNEL,...`) to the
/// channels it lists.
pub fn resolve_channels(
    channels: impl IntoIterator<Item = ChannelSpecifier>,
    multichannels: &MultiChannels,
    channel_config: &ChannelConfig,
) -> Result<(Vec<ChannelUrl>, Vec<MultiChannelUrls>), MultiChannelError> {
    let mut urls = Vec::new();
    let mut groups = Vec::new();
    for channel in channels {
        let channel = channel.resolve(multichannels, channel_config)?;
        urls.extend(channel.channels().iter().map(|c| c.base_url.clone()));
        if let ChannelOrMultiChannel::MultiChannel(multi_channel) = &channel {
            groups.push(MultiChannelUrls::from(multi_channel));
        }
    }
    Ok((urls, groups))
}

/// Converts `channels` into gateway sources, grouping the channels of every
/// multichannel into one [`MultiSource`] at the position of its first
/// channel. The gateway marks the repodata of those channels with the name of
/// the multichannel, which puts them in one priority tier when solving.
pub fn gateway_sources(channels: &[ChannelUrl], multichannels: &[MultiChannelUrls]) -> Vec<Source> {
    let mut sources = Vec::with_capacity(channels.len());
    let mut emitted = Vec::new();
    for channel in channels {
        match multichannels
            .iter()
            .find(|multi_channel| multi_channel.channels.contains(channel))
        {
            None => sources.push(Source::Channel(Channel::from_url(channel.clone()))),
            Some(multi_channel) => {
                if emitted.contains(&multi_channel.name) {
                    continue;
                }
                emitted.push(multi_channel.name.clone());
                let members = multi_channel
                    .channels
                    .iter()
                    .cloned()
                    .map(|url| Source::Channel(Channel::from_url(url)))
                    .collect();
                sources.push(Source::Multi(
                    MultiSource::new(multi_channel.name.as_str(), members)
                        .expect("a resolved multichannel is non-empty and has no duplicates"),
                ));
            }
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    fn describe(sources: &[Source]) -> Vec<String> {
        sources
            .iter()
            .map(|source| match source {
                Source::Channel(channel) => channel.base_url.to_string(),
                Source::Multi(multi) => format!("multi:{}", multi.name()),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn groups_multichannel_at_its_first_member() {
        let channel_config = ChannelConfig::default_with_root_dir(std::env::current_dir().unwrap());
        let multichannels: MultiChannels = [(
            "defaults".to_string(),
            vec![
                "https://repo.anaconda.com/pkgs/main".parse().unwrap(),
                "https://repo.anaconda.com/pkgs/r".parse().unwrap(),
            ],
        )]
        .into_iter()
        .collect();

        let (urls, groups) = resolve_channels(
            ["conda-forge", "defaults", "mine=bioconda,robostack"]
                .map(|c| c.parse::<ChannelSpecifier>().unwrap()),
            &multichannels,
            &channel_config,
        )
        .unwrap();
        assert_eq!(
            urls.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [
                "https://conda.anaconda.org/conda-forge/",
                "https://repo.anaconda.com/pkgs/main/",
                "https://repo.anaconda.com/pkgs/r/",
                "https://conda.anaconda.org/bioconda/",
                "https://conda.anaconda.org/robostack/",
            ]
        );

        // A member listed before its group's first member still lands in the
        // group, which keeps the position of its first listed member.
        let reordered = [
            urls[0].clone(),
            urls[2].clone(),
            urls[1].clone(),
            urls[3].clone(),
        ];
        assert_eq!(
            describe(&gateway_sources(&reordered, &groups)),
            [
                "https://conda.anaconda.org/conda-forge/",
                "multi:defaults",
                "multi:mine",
            ]
        );
    }
}
