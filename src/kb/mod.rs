//! The optional knowledge base client side that stays offline: the trusted config, the
//! request the transport script sends, and the check of what comes back. Nothing here opens a
//! connection or reads a token.

pub mod check;
pub mod config;
pub mod item;
pub mod request;

/// Which request an answer is for: `internal` for the agent's own work, `outward` for text
/// that goes into a pull request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Use {
    #[default]
    Internal,
    Outward,
}
