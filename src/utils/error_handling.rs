use std::{cmp::min, time::Duration};

use grammers_client::{InvocationError, sender::RpcError};

pub async fn handle_telegram_server_error<MakeResponseCallback, MakeResponseFuture, Response>(
    function_description: &str,
    get_response: MakeResponseCallback,
    attempts: u8,
    start_millis: u64,
    max_duration_millis: u64,
    handling_error_names: &[&str],
) -> Result<Response, InvocationError>
where
    MakeResponseCallback: Fn() -> MakeResponseFuture,
    MakeResponseFuture: Future<Output = Result<Response, InvocationError>>,
{
    let mut sleep_error_millis = start_millis;
    let mut last_error = None;
    for current_attempt in 0..=attempts {
        match get_response().await {
            Err(InvocationError::Rpc(error)) => {
                if !handling_error_names.contains(&error.name.as_str()) {
                    return Err(InvocationError::Rpc(error));
                }

                let sleep_duration = Duration::from_millis(sleep_error_millis);
                eprintln!(
                    "Telegram returned {} at {function_description}, waiting {sleep_duration:?} before retry {current_attempt}/{attempts}",
                    error.name
                );
                last_error = Some(error);
                tokio::time::sleep(sleep_duration).await;
                sleep_error_millis = min(sleep_error_millis * 2, max_duration_millis);
            }
            other => return other,
        }
    }
    Err(InvocationError::Rpc(last_error.unwrap()))
}

pub async fn handle_flood_error<MakeResponseCallback, MakeResponseFuture, Response>(
    function_description: &str,
    get_response: MakeResponseCallback,
    attempts: u8,
) -> Result<Response, InvocationError>
where
    MakeResponseCallback: Fn() -> MakeResponseFuture,
    MakeResponseFuture: Future<Output = Result<Response, InvocationError>>,
{
    let mut last_error = None;
    for current_attempt in 0..=attempts {
        match get_response().await {
            Err(InvocationError::Rpc(error)) => {
                let Some(sleep_duration) = duration_of_wait_error(&error) else {
                    return Err(InvocationError::Rpc(error));
                };

                eprintln!(
                    "Telegram returned {} at {function_description}, waiting {sleep_duration:?} before retry {current_attempt}/{attempts}",
                    error.name
                );
                last_error = Some(error);
                tokio::time::sleep(sleep_duration).await;
            }
            other => return other,
        }
    }
    Err(InvocationError::Rpc(last_error.unwrap()))
}

pub async fn handle_flood_error_with_callback<
    MakeResponseCallback,
    MakeResponseFuture,
    Response,
    ErrorCallback,
    ErrorCallbackFuture,
>(
    function_description: &str,
    get_response: MakeResponseCallback,
    attempts: u8,
    mut on_flood_error_callback: ErrorCallback,
) -> Result<Response, InvocationError>
where
    MakeResponseCallback: Fn() -> MakeResponseFuture,
    MakeResponseFuture: Future<Output = Result<Response, InvocationError>>,
    ErrorCallback: FnMut(u64) -> ErrorCallbackFuture,
    ErrorCallbackFuture: Future<Output = ()>,
{
    let mut last_error = None;
    for current_attempt in 0..=attempts {
        match get_response().await {
            Err(InvocationError::Rpc(error)) => {
                let Some(sleep_duration) = duration_of_wait_error(&error) else {
                    return Err(InvocationError::Rpc(error));
                };

                eprintln!(
                    "Telegram returned {} at {function_description}, waiting {sleep_duration:?} before retry {current_attempt}/{attempts}",
                    error.name
                );
                last_error = Some(error);
                let start_time = std::time::Instant::now();
                on_flood_error_callback(sleep_duration.as_secs()).await;
                if let Some(sleep_duration) =
                    sleep_duration.checked_sub(std::time::Instant::now().duration_since(start_time))
                {
                    tokio::time::sleep(sleep_duration).await;
                }
            }
            other => return other,
        }
    }
    Err(InvocationError::Rpc(last_error.unwrap()))
}

pub fn duration_of_wait_error(error: &RpcError) -> Option<Duration> {
    if error.code == 420
        || error.is("FLOOD_WAIT")
        || error.is("SLOWMODE_WAIT")
        || error.is("*_WAIT")
    {
        error
            .value
            .map(|seconds| Duration::from_secs(seconds as u64))
    } else {
        None
    }
}
