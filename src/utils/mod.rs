pub mod client_methods;
pub mod error_handling;
pub mod forward_voice_or_video_note;
pub mod gracefully_stop_utils;
pub mod message_methods;
pub mod tokio_utils;

use std::time::{SystemTime, UNIX_EPOCH};

pub use client_methods::ClientMethods;
pub use gracefully_stop_utils::{
    SenderMethods, await_shutdown_signal, get_stop_receiver, init_and_get_sender,
};
pub use tokio_utils::JoinSetMethods;

pub fn current_timestamp_millis_u64() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time is before UNIX_EPOCH")
        .as_millis() as u64
}
