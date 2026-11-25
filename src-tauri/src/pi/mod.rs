//! pi inside agent containers: the RPC session over the attached stdio (`session`) and reuse of
//! the user's pi login (`auth`).

pub mod auth;
pub mod session;

pub use auth::*;
pub use session::*;
