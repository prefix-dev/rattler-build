use std::{collections::HashMap, str::FromStr};

use jiff_02::Timestamp;
use pyo3::{exceptions::PyValueError, prelude::*};
use rattler_conda_types::{ChannelUrl, PackageName};
use rattler_redaction::Redact;
use rattler_solve::{ExcludeNewer, TimestampPolicy};

/// A validated cutoff policy shared by builds, tests, and debug sessions.
#[pyclass(name = "ExcludeNewer", from_py_object)]
#[derive(Clone)]
pub struct PyExcludeNewer {
    pub(crate) inner: Option<ExcludeNewer>,
}

#[pymethods]
impl PyExcludeNewer {
    #[new]
    #[pyo3(signature = (cutoff=None, *, packages=None, channels=None, include_unknown_timestamp=false))]
    fn new(
        cutoff: Option<Timestamp>,
        packages: Option<HashMap<String, Option<Timestamp>>>,
        channels: Option<HashMap<String, Option<Timestamp>>>,
        include_unknown_timestamp: bool,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: exclude_newer_policy(cutoff, packages, channels, include_unknown_timestamp)?,
        })
    }
}

/// Convert Python cutoff arguments without enabling filtering for an empty policy.
fn exclude_newer_policy(
    cutoff: Option<Timestamp>,
    packages: Option<HashMap<String, Option<Timestamp>>>,
    channels: Option<HashMap<String, Option<Timestamp>>>,
    include_unknown_timestamp: bool,
) -> PyResult<Option<ExcludeNewer>> {
    let packages = packages.unwrap_or_default();
    let channels = channels.unwrap_or_default();
    if cutoff.is_none() && packages.is_empty() && channels.is_empty() {
        return Ok(None);
    }

    let to_cutoff = |ts: Option<Timestamp>| -> PyResult<jiff::Timestamp> {
        Ok(ts
            .map(crate::timestamp::from_python)
            .transpose()?
            .unwrap_or(jiff::Timestamp::MAX))
    };
    let mut policy = ExcludeNewer::from_datetime(to_cutoff(cutoff)?).with_timestamp_policy(
        if include_unknown_timestamp {
            TimestampPolicy::AllowMissing
        } else {
            TimestampPolicy::RequireTimestamp
        },
    );
    #[allow(deprecated)]
    for (name, cutoff) in packages {
        let package = PackageName::from_str(&name).map_err(|err| {
            PyValueError::new_err(format!("invalid ExcludeNewer package name {name:?}: {err}"))
        })?;
        policy = policy.with_package_cutoff(package, to_cutoff(cutoff)?);
    }
    for (channel, cutoff) in channels {
        let url = url::Url::parse(&channel).map_err(|err| {
            PyValueError::new_err(format!("invalid ExcludeNewer channel URL: {err}"))
        })?;
        if url.cannot_be_a_base() {
            return Err(PyValueError::new_err(
                "ExcludeNewer channel keys must be absolute channel URLs",
            ));
        }
        // Repodata records use the normalized base URL with credentials
        // redacted. Match that key while leaving transport URLs untouched.
        let channel = ChannelUrl::from(url).url().clone().redact().to_string();
        policy = policy.with_channel_cutoff(channel, to_cutoff(cutoff)?);
    }
    Ok(Some(policy))
}
