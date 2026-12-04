//! Bridges `jiff` 1.x timestamps across the Python boundary.
//!
//! The rattler crates use `jiff` 1.x, but `pyo3` 0.30 only provides `datetime`
//! conversions for `jiff` 0.2 (its `jiff-02` feature). [`PyTimestamp`] converts
//! through the 0.2 type so Python callers keep passing and receiving
//! `datetime.datetime` objects.

use pyo3::{exceptions::PyValueError, prelude::*, types::PyDateTime};

/// A `jiff` 1.x [`jiff::Timestamp`] that converts to and from a Python `datetime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PyTimestamp(pub jiff::Timestamp);

impl From<PyTimestamp> for jiff::Timestamp {
    fn from(value: PyTimestamp) -> Self {
        value.0
    }
}

impl From<jiff::Timestamp> for PyTimestamp {
    fn from(value: jiff::Timestamp) -> Self {
        Self(value)
    }
}

impl<'a, 'py> FromPyObject<'a, 'py> for PyTimestamp {
    type Error = PyErr;

    fn extract(ob: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        let timestamp = ob.extract::<jiff_02::Timestamp>()?;
        jiff::Timestamp::from_nanosecond(timestamp.as_nanosecond())
            .map(Self)
            .map_err(|err| PyValueError::new_err(format!("timestamp out of range: {err}")))
    }
}

impl<'py> IntoPyObject<'py> for PyTimestamp {
    type Target = PyDateTime;
    type Output = Bound<'py, Self::Target>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        jiff_02::Timestamp::from_nanosecond(self.0.as_nanosecond())
            .map_err(|err| PyValueError::new_err(format!("timestamp out of range: {err}")))?
            .into_pyobject(py)
    }
}
