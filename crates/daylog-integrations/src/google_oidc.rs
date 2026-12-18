use openidconnect::{AuthorizationCode, ClientId, ClientSecret, RedirectUrl};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct GoogleOidcConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: String,
    pub allowed_domains: Vec<String>,
    pub allow_personal_gmail: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedGoogleIdentity {
    pub sub: String,
    pub email: String,
    pub email_verified: bool,
    pub hd: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Error)]
pub enum GoogleOidcError {
    #[error("OIDC configuration invalid: {0}")]
    InvalidConfig(String),
    #[error("OIDC HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("OIDC provider returned error status {0}")]
    ProviderStatus(u16),
    #[error("Google account email is not verified")]
    EmailNotVerified,
    #[error("personal Gmail accounts are not permitted")]
    PersonalGmailForbidden,
    #[error("hosted domain `{0:?}` is not in the allowed Workspace domains")]
    DomainNotAllowed(Option<String>),
    #[error("OIDC response missing required subject or email")]
    MissingClaims,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct UserInfoResponse {
    sub: Option<String>,
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
    hd: Option<String>,
    name: Option<String>,
}

pub struct GoogleOidcClient {
    config: GoogleOidcConfig,
    http: reqwest::Client,
}

impl GoogleOidcClient {
    pub fn new(config: GoogleOidcConfig) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
        }
    }

    pub async fn exchange_and_verify(
        &self,
        authorization_code: &str,
    ) -> Result<VerifiedGoogleIdentity, GoogleOidcError> {
        let client_id = ClientId::new(self.config.client_id.clone());
        let client_secret = ClientSecret::new(self.config.client_secret.clone());
        let redirect_url = RedirectUrl::new(self.config.redirect_uri.clone())
            .map_err(|e| GoogleOidcError::InvalidConfig(e.to_string()))?;
        let auth_code = AuthorizationCode::new(authorization_code.to_string());

        let token_resp = self
            .http
            .post(&self.config.token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", auth_code.secret().as_str()),
                ("client_id", client_id.as_str()),
                ("client_secret", client_secret.secret().as_str()),
                ("redirect_uri", redirect_url.as_str()),
            ])
            .send()
            .await?;

        if !token_resp.status().is_success() {
            return Err(GoogleOidcError::ProviderStatus(
                token_resp.status().as_u16(),
            ));
        }

        let token: TokenResponse = token_resp.json().await?;

        let userinfo_resp = self
            .http
            .get(&self.config.userinfo_endpoint)
            .bearer_auth(&token.access_token)
            .send()
            .await?;

        if !userinfo_resp.status().is_success() {
            return Err(GoogleOidcError::ProviderStatus(
                userinfo_resp.status().as_u16(),
            ));
        }

        let info: UserInfoResponse = userinfo_resp.json().await?;
        let sub = info
            .sub
            .filter(|s| !s.trim().is_empty())
            .ok_or(GoogleOidcError::MissingClaims)?;
        let email = info
            .email
            .filter(|e| !e.trim().is_empty())
            .ok_or(GoogleOidcError::MissingClaims)?;

        if !info.email_verified {
            return Err(GoogleOidcError::EmailNotVerified);
        }

        let hd = info.hd.map(|d| d.trim().to_ascii_lowercase());
        if hd.is_none() && !self.config.allow_personal_gmail {
            return Err(GoogleOidcError::PersonalGmailForbidden);
        }

        if !self.config.allowed_domains.is_empty() {
            let allowed = hd.as_ref().is_some_and(|domain| {
                self.config
                    .allowed_domains
                    .iter()
                    .any(|allowed_domain| allowed_domain.eq_ignore_ascii_case(domain))
            });
            if !allowed {
                return Err(GoogleOidcError::DomainNotAllowed(hd));
            }
        }

        Ok(VerifiedGoogleIdentity {
            sub,
            email: email.to_ascii_lowercase(),
            email_verified: info.email_verified,
            hd,
            name: info.name,
        })
    }
}
