use crate::client::RestClient;
use crate::error::RestError;
use noxcord_model::{Channel, Guild, Message, SendMessagePayload, Snowflake, User};
use reqwest::Method;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct GatewayUrlResponse {
    url: String,
}

impl RestClient {
    pub async fn get_current_user(&self) -> Result<User, RestError> {
        self.request_json::<(), User>(Method::GET, "GET /users/@me", "/users/@me", None)
            .await
    }

    pub async fn get_guilds(&self) -> Result<Vec<Guild>, RestError> {
        self.request_json::<(), Vec<Guild>>(
            Method::GET,
            "GET /users/@me/guilds",
            "/users/@me/guilds",
            None,
        )
        .await
    }

    pub async fn get_guild_channels(&self, guild_id: Snowflake) -> Result<Vec<Channel>, RestError> {
        let route = format!("GET /guilds/{guild_id}/channels");
        let path = format!("/guilds/{guild_id}/channels");
        self.request_json::<(), Vec<Channel>>(Method::GET, &route, &path, None)
            .await
    }

    pub async fn get_dm_channels(&self) -> Result<Vec<Channel>, RestError> {
        self.request_json::<(), Vec<Channel>>(
            Method::GET,
            "GET /users/@me/channels",
            "/users/@me/channels",
            None,
        )
        .await
    }

    pub async fn get_messages(
        &self,
        channel_id: Snowflake,
        before: Option<Snowflake>,
        limit: u8,
    ) -> Result<Vec<Message>, RestError> {
        let limit = limit.clamp(1, 100);
        let route = format!("GET /channels/{channel_id}/messages");
        let path = match before {
            Some(before_id) => {
                format!("/channels/{channel_id}/messages?limit={limit}&before={before_id}")
            }
            None => format!("/channels/{channel_id}/messages?limit={limit}"),
        };
        self.request_json::<(), Vec<Message>>(Method::GET, &route, &path, None)
            .await
    }

    pub async fn send_message(
        &self,
        channel_id: Snowflake,
        payload: &SendMessagePayload,
    ) -> Result<Message, RestError> {
        let route = format!("POST /channels/{channel_id}/messages");
        let path = format!("/channels/{channel_id}/messages");
        self.request_json(Method::POST, &route, &path, Some(payload))
            .await
    }

    pub async fn edit_message(
        &self,
        channel_id: Snowflake,
        message_id: Snowflake,
        content: &str,
    ) -> Result<Message, RestError> {
        let route = format!("PATCH /channels/{channel_id}/messages/:id");
        let path = format!("/channels/{channel_id}/messages/{message_id}");
        let body = serde_json::json!({ "content": content });
        self.request_json(Method::PATCH, &route, &path, Some(&body))
            .await
    }

    pub async fn delete_message(
        &self,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) -> Result<(), RestError> {
        let route = format!("DELETE /channels/{channel_id}/messages/:id");
        let path = format!("/channels/{channel_id}/messages/{message_id}");
        self.request_empty::<()>(Method::DELETE, &route, &path, None)
            .await
    }

    pub async fn trigger_typing(&self, channel_id: Snowflake) -> Result<(), RestError> {
        let route = format!("POST /channels/{channel_id}/typing");
        let path = format!("/channels/{channel_id}/typing");
        self.request_empty::<()>(Method::POST, &route, &path, None)
            .await
    }

    pub async fn add_reaction(
        &self,
        channel_id: Snowflake,
        message_id: Snowflake,
        emoji_encoded: &str,
    ) -> Result<(), RestError> {
        let route = format!("PUT /channels/{channel_id}/messages/:id/reactions");
        let path = format!("/channels/{channel_id}/messages/{message_id}/reactions/{emoji_encoded}/@me");
        self.request_empty::<()>(Method::PUT, &route, &path, None)
            .await
    }

    pub async fn get_gateway_url(&self) -> Result<String, RestError> {
        let resp: GatewayUrlResponse = self
            .request_json::<(), GatewayUrlResponse>(Method::GET, "GET /gateway", "/gateway", None)
            .await?;
        Ok(resp.url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RestConfig;
    use noxcord_model::SecretToken;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn rest_get_current_user_succeeds() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/users/@me"))
            .and(header("authorization", "test_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "1001",
                "username": "nox1s",
                "global_name": "Nox1s"
            })))
            .mount(&server)
            .await;

        let client = RestClient::new(
            SecretToken::new("test_token"),
            RestConfig {
                base_url: server.uri(),
                ..RestConfig::default()
            },
        )
        .expect("create rest client");

        let user = client.get_current_user().await.expect("get user");
        assert_eq!(user.id, Snowflake::new(1001));
        assert_eq!(user.display_name(), "Nox1s");
    }

    #[tokio::test]
    async fn rest_handles_401_unauthorized() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/users/@me"))
            .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
                "message": "401: Unauthorized",
                "code": 0
            })))
            .mount(&server)
            .await;

        let client = RestClient::new(
            SecretToken::new("bad_token"),
            RestConfig {
                base_url: server.uri(),
                ..RestConfig::default()
            },
        )
        .expect("create rest client");

        let err = client.get_current_user().await.unwrap_err();
        assert!(matches!(err, RestError::Unauthorized));
    }

    #[tokio::test]
    async fn rest_retries_on_429_rate_limit() {
        let server = MockServer::start().await;

        // First request returns 429 with short retry_after.
        Mock::given(method("GET"))
            .and(path("/users/@me"))
            .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
                "message": "You are being rate limited.",
                "retry_after": 0.05,
                "global": false
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        // Second request succeeds.
        Mock::given(method("GET"))
            .and(path("/users/@me"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "2002",
                "username": "recovered"
            })))
            .mount(&server)
            .await;

        let client = RestClient::new(
            SecretToken::new("valid_token"),
            RestConfig {
                base_url: server.uri(),
                ..RestConfig::default()
            },
        )
        .expect("create rest client");

        let user = client.get_current_user().await.expect("recover after 429");
        assert_eq!(user.username, "recovered");
    }
}
