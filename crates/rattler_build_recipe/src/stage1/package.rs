//! Stage 1 Package - evaluated package information with concrete values

use rattler_conda_types::{PackageName, VersionWithSource};
use serde::{Deserialize, Serialize};

/// Evaluated package information with all templates and conditionals resolved
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    /// The package name (validated conda package name)
    pub name: PackageName,

    /// The package version (validated version)
    pub version: VersionWithSource,
}

impl Package {
    /// Create a new Package
    pub fn new(name: PackageName, version: VersionWithSource) -> Self {
        Self { name, version }
    }

    /// Get the package name
    pub fn name(&self) -> &PackageName {
        &self.name
    }

    /// Get the package version
    pub fn version(&self) -> &VersionWithSource {
        &self.version
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rattler_conda_types::ParseStrictness;
    use std::str::FromStr;

    #[test]
    fn test_package_creation() {
        let name = PackageName::from_str("foo").unwrap();
        let version = VersionWithSource::from_str("1.0.0", ParseStrictness::Strict).unwrap();
        let pkg = Package::new(name.clone(), version.clone());
        assert_eq!(pkg.name(), &name);
        assert_eq!(pkg.version(), &version);
    }
}
