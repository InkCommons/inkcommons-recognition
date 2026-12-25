//! Intake of volunteer capture ZIPs (M1.5, M8.14): check untrusted ZIPs,
//! classify them as accepted, quarantined or rejected, file them in the
//! private store and feed the private corpora. `inkinbox serve` adds a small
//! upload page for the maintainer. See docs/data/ingest.md.
#[cfg(not(unix))]
compile_error!("inkcommons-inbox is a Unix maintainer tool");

pub mod analysis;
pub mod capture;
pub mod config;
pub mod consent;
pub mod dates;
pub mod formula;
pub mod graphometry;
pub mod ingest;
pub mod models;
/// Population profiles live in `inkcommons_graphometry`, so that the C
/// interface can pool them too.
pub use inkcommons_graphometry::population;
pub mod raw;
pub mod registry;
pub mod server;
pub mod store;
pub mod style_generate;
pub mod util;
pub mod writers;
pub mod zip;
