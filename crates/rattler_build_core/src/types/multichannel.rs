//! Each entry in a channel list is one solver priority tier.

use std::collections::{HashMap, HashSet};

use rattler_conda_types::{
    Channel, ChannelConfig, ChannelOrMultiChannel, ChannelSpecifier, ChannelUrl, MultiChannel,
    MultiChannelError, MultiChannels,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

/// A channel selection could not be resolved into unambiguous priority tiers.
#[derive(Debug, thiserror::Error)]
pub enum ResolveChannelsError {
    /// An individual channel or group could not be resolved.
    #[error(transparent)]
    Invalid(#[from] MultiChannelError),
    /// Two requests would share the same solver tier name.
    #[error("multichannel '{0}' is requested more than once")]
    RepeatedGroup(String),
    /// A channel URL has conflicting priorities.
    #[error(
        "channel '{0}' belongs to multichannel '{1}' and is also requested on its own or in another group"
    )]
    Overlap(String, String),
}

/// Resolve configured and inline multichannels before checking for overlap:
/// names, paths and URLs can refer to the same channel.
pub fn resolve_channels(
    channels: impl IntoIterator<Item = ChannelSpecifier>,
    multichannels: &MultiChannels,
    channel_config: &ChannelConfig,
) -> Result<Vec<ChannelOrMultiChannel>, ResolveChannelsError> {
    let tiers = channels
        .into_iter()
        .map(|channel| channel.resolve(multichannels, channel_config))
        .collect::<Result<Vec<_>, _>>()?;
    validate(&tiers)?;
    Ok(tiers)
}

pub(crate) fn validate(tiers: &[ChannelOrMultiChannel]) -> Result<(), ResolveChannelsError> {
    if tiers.iter().all(|tier| tier.multi_channel_name().is_none()) {
        return Ok(());
    }
    let mut groups = HashSet::new();
    let mut seen = HashMap::new();
    for tier in tiers {
        let group = tier.multi_channel_name();
        if let Some(name) = group {
            if !MultiChannel::is_valid_name(name) {
                return Err(MultiChannelError::InvalidName(name.to_owned()).into());
            }
            if !groups.insert(name) {
                return Err(ResolveChannelsError::RepeatedGroup(name.to_owned()));
            }
        }
        for channel in tier.channels() {
            // Packaging strips credentials and ChannelUrl serializes without
            // trailing slashes. Distinct tiers must still be distinct on rebuild.
            let mut url = crate::packaging::clean_url(&channel.base_url);
            let key = url.as_str().trim_end_matches('/');
            if let Some(previous) = seen.insert(key.to_owned(), group)
                && let Some(name) = previous.or(group)
            {
                url.set_query(None);
                url.set_fragment(None);
                return Err(ResolveChannelsError::Overlap(
                    url.to_string(),
                    name.to_owned(),
                ));
            }
        }
    }
    Ok(())
}

// Keep the rendered recipe format readable by older rattler-build versions.
// Only this serialization boundary splits groups from their member URLs.
#[derive(Serialize, Deserialize)]
struct RenderedChannels {
    channels: Vec<ChannelUrl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    multichannels: Vec<RenderedGroup>,
}

#[derive(Serialize, Deserialize)]
struct RenderedGroup {
    name: String,
    channels: Vec<ChannelUrl>,
}

pub(super) fn serialize<S: Serializer>(
    tiers: &[ChannelOrMultiChannel],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut channels = Vec::new();
    let mut multichannels = Vec::new();
    for tier in tiers {
        let start = channels.len();
        channels.extend(
            tier.channels()
                .iter()
                .map(|channel| channel.base_url.clone()),
        );
        if let Some(name) = tier.multi_channel_name() {
            multichannels.push(RenderedGroup {
                name: name.to_owned(),
                channels: channels[start..].to_vec(),
            });
        }
    }
    RenderedChannels {
        channels,
        multichannels,
    }
    .serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ChannelOrMultiChannel>, D::Error> {
    let rendered = RenderedChannels::deserialize(deserializer)?;
    let mut groups = rendered.multichannels.into_iter().peekable();
    let mut urls = rendered.channels.as_slice();
    let mut tiers = Vec::new();
    // The writer emits each group as one contiguous run, in declaration order.
    while let Some((url, rest)) = urls.split_first() {
        if let Some(group) = groups.next_if(|g| g.channels.first() == Some(url)) {
            urls = urls
                .strip_prefix(group.channels.as_slice())
                .ok_or_else(|| {
                    D::Error::custom("multichannel members do not match the channel list")
                })?;
            tiers.push(
                MultiChannel {
                    name: group.name,
                    channels: group.channels.into_iter().map(Channel::from_url).collect(),
                }
                .into(),
            );
        } else {
            tiers.push(Channel::from_url(url.clone()).into());
            urls = rest;
        }
    }
    if groups.next().is_some() {
        return Err(D::Error::custom(
            "multichannel missing from the channel list",
        ));
    }
    validate(&tiers).map_err(D::Error::custom)?;
    Ok(tiers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Config {
        #[serde(flatten, with = "super")]
        channels: Vec<ChannelOrMultiChannel>,
    }

    fn resolve(specs: &[&str]) -> Result<Vec<ChannelOrMultiChannel>, ResolveChannelsError> {
        let groups = MultiChannels::from_iter([(
            "defaults".into(),
            vec!["a".parse().unwrap(), "b".parse().unwrap()],
        )]);
        resolve_channels(
            specs.iter().map(|s| s.parse().unwrap()),
            &groups,
            &ChannelConfig::default_with_root_dir(std::env::current_dir().unwrap()),
        )
    }

    #[test]
    fn rejects_overlapping_priority_tiers() {
        for specs in [
            ["a", "defaults"],
            ["defaults", "https://conda.anaconda.org/b/"],
            ["defaults", "other=b,c"],
            ["defaults", "other=b"],
        ] {
            assert!(
                matches!(resolve(&specs), Err(ResolveChannelsError::Overlap(..))),
                "{specs:?}"
            );
        }
        assert!(matches!(
            resolve(&["g=a", "g=b"]),
            Err(ResolveChannelsError::RepeatedGroup(_))
        ));
    }

    #[test]
    fn rejects_tiers_that_overlap_after_packaging() {
        for (group, standalone) in [
            (
                "tools=https://user:password@example.org/a",
                "https://example.org/a",
            ),
            (
                "tools=https://example.org/t/TOKEN/a",
                "https://example.org/a",
            ),
            ("tools=https://example.org/a//", "https://example.org/a"),
            (
                "tools=https://example.org/a/?key=value",
                "https://example.org/a/?key=value",
            ),
        ] {
            let err = resolve(&[group, standalone]).unwrap_err();
            assert!(matches!(
                err,
                ResolveChannelsError::Overlap(url, name)
                    if url == "https://example.org/a/" && name == "tools"
            ));
        }
    }

    #[test]
    fn rendered_channels_preserve_tier_order() {
        let config = Config {
            channels: resolve(&["first", "defaults", "last", "mine=c,d"]).unwrap(),
        };
        let rendered = serde_json::to_value(&config).unwrap();
        assert_eq!(rendered["channels"].as_array().unwrap().len(), 6);
        assert_eq!(rendered["multichannels"][0]["name"], "defaults");
        let restored: Config = serde_json::from_value(rendered).unwrap();
        assert_eq!(restored.channels, config.channels);
    }

    #[test]
    fn inconsistent_rendered_groups_are_rejected() {
        let rendered = serde_json::json!({
            "channels": ["https://example.org/a", "https://example.org/b"],
            "multichannels": [
                {"name": "tools", "channels": ["https://example.org/a", "https://example.org/c"]}
            ]
        });
        assert!(serde_json::from_value::<Config>(rendered).is_err());
    }
}
