//! Native desktop host for Docket. Placeholder until the host is designed.

/// Human-readable build identity, e.g. `docket-desktop-host 0.1.0`.
#[must_use]
pub const fn banner() -> &'static str {
    concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::banner;

    #[test]
    fn banner_names_the_crate_and_version() {
        insta::assert_snapshot!(banner(), @"docket-desktop-host 0.1.0");
    }
}
