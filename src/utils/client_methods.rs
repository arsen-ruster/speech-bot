use grammers_client::{Client, peer::User};

#[allow(async_fn_in_trait)]
pub trait ClientMethods {
    async fn is_authorized_unchecked(&self) -> bool;
    async fn get_me_unchecked(&self) -> User;
}

impl ClientMethods for Client {
    async fn is_authorized_unchecked(&self) -> bool {
        self.is_authorized()
            .await
            .unwrap_or_else(|error| panic!("Failed to call is_authorized: {error}"))
    }
    async fn get_me_unchecked(&self) -> User {
        self.get_me()
            .await
            .unwrap_or_else(|error| panic!("Failed to call get_me: {error}"))
    }
}
