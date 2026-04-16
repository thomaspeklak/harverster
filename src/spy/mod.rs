pub mod actions;
pub mod daemon;
pub mod hyprland;
pub mod inference;
pub mod launcher;
pub mod linear;
pub mod matcher;
pub mod notifier;
pub mod pause;
pub mod prompt_core;
pub mod tmux;
pub mod types;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum SpyError {
    #[error("db error: {0}")]
    Db(#[from] crate::db::DbError),
    #[error("api error: {0}")]
    Api(#[from] crate::api::ApiError),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(#[from] crate::user_config::UserConfigError),
    #[error("{0}")]
    Message(String),
}

pub type SpyResult<T> = Result<T, SpyError>;
