//! Bridge PyO3's Jiff 0.2 datetime support to rattler's Jiff 1 timestamps.
use pyo3::{PyResult, exceptions::PyValueError};

pub(crate) fn from_python(ts: jiff_02::Timestamp) -> PyResult<jiff::Timestamp> {
    jiff::Timestamp::from_nanosecond(ts.as_nanosecond())
        .map_err(|err| PyValueError::new_err(err.to_string()))
}

pub(crate) fn to_python(ts: jiff::Timestamp) -> PyResult<jiff_02::Timestamp> {
    jiff_02::Timestamp::from_nanosecond(ts.as_nanosecond())
        .map_err(|err| PyValueError::new_err(err.to_string()))
}
