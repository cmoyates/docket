//! Native desktop host for Docket: draws `docket-workspace` screens with Rune, and turns clicks
//! and keys into its commands.

pub mod app;
mod columns;
mod diagnostics;
mod diff;
mod journal;
pub mod options;
mod palette;
mod view;

pub use diagnostics::diagnostics;
pub use journal::start_journal;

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
