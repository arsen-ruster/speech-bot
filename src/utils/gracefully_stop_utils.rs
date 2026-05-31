use std::sync::OnceLock;

use tokio::sync::watch::{Receiver, Sender, channel};

static STOP_RECEIVER: OnceLock<Receiver<bool>> = OnceLock::new();

pub fn init_and_get_sender() -> Sender<bool> {
    let (sender, receiver) = channel(false);
    STOP_RECEIVER
        .set(receiver)
        .expect("init_and_get_sender called not at first time");
    sender
}

pub fn get_stop_receiver() -> Receiver<bool> {
    STOP_RECEIVER
        .get()
        .expect("get_stop_receiver called before init")
        .clone()
}

pub trait SenderMethods {
    fn send_stop_signal(&self);
}

impl SenderMethods for Sender<bool> {
    fn send_stop_signal(&self) {
        if let Err(_) = self.send(true) {
            eprintln!("Failed to send stop_sender signal");
        };
    }
}

#[allow(async_fn_in_trait)]
pub trait ReceiverMethods {
    async fn await_or_catch_stop<AwaitingFuture>(
        &mut self,
        future: AwaitingFuture,
    ) -> Option<AwaitingFuture::Output>
    where
        AwaitingFuture: Future;
}

impl ReceiverMethods for Receiver<bool> {
    async fn await_or_catch_stop<AwaitingFuture>(
        &mut self,
        future: AwaitingFuture,
    ) -> Option<AwaitingFuture::Output>
    where
        AwaitingFuture: Future,
    {
        if *self.borrow() {
            return None;
        }

        tokio::select! {
            result = future => {
                Some(result)
            }

            _ = self.changed() => {
                None
            }
        }
    }
}

pub async fn await_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut sigint = signal(SignalKind::interrupt()).expect("failed to install SIGINT handler");
        let mut sigterm =
            signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");

        tokio::select! {
            _ = sigint.recv() => eprintln!("Received SIGINT"),
            _ = sigterm.recv() => eprintln!("Received SIGTERM"),
        }
    }

    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to wait ctrl_c");
        eprintln!("Received ctrl_c");
    }
}
