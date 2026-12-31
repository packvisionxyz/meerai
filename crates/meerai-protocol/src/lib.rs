pub mod approval;
pub mod checkpoints;
pub mod errors;
pub mod events;
pub mod host;
pub mod hub;
pub mod loop_;
pub mod memory;
pub mod openrouter;
pub mod providers;
pub mod requests;
pub mod session;
pub mod settings;
pub mod studio;
pub mod transcript;
pub mod workspace;

pub use approval::*;
pub use checkpoints::*;
pub use errors::*;
pub use events::*;
pub use host::*;
pub use loop_::*;
pub use memory::*;
pub use openrouter::*;
pub use providers::*;
pub use requests::*;
pub use session::*;
pub use settings::*;
pub use transcript::*;
pub use workspace::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDefaultsResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_email: Option<String>,
}

#[cfg(test)]
mod tests;
