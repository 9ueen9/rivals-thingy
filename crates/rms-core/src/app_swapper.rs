//! Skin Swap (features/swapper/ipc.js): its channels.
use crate::ipc::App;
use crate::json::V;
use std::sync::Arc;

/// Some(answer) when the channel belongs to this page, None otherwise
pub fn route(_app: &App, _ch: &str, _a: &[V]) -> Option<Result<V, String>> { None }
/// a few seconds after the window opened
pub fn on_start(_app: &Arc<App>) {}
