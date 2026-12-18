use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct NusaworkConfig {
    pub base_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NusaworkEmployee {
    pub external_id: String,
    pub nik: String,
    pub email: String,
    pub full_name: String,
    pub job_title: Option<String>,
    pub status: String,
    pub timezone: Option<String>,
    pub branch_external_id: Option<String>,
    pub branch_name: Option<String>,
    pub department_external_id: Option<String>,
    pub department_name: Option<String>,
    pub manager_external_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NusaworkLeave {
    pub employee_external_id: String,
    pub leave_date: NaiveDate,
    pub leave_type: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NusaworkPresence {
    pub employee_external_id: String,
    pub presence_date: NaiveDate,
    pub presence_status: String,
    pub check_in_at: Option<DateTime<Utc>>,
    pub check_out_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NusaworkSnapshot {
    pub employees: Vec<NusaworkEmployee>,
    pub leaves: Vec<NusaworkLeave>,
    pub presences: Vec<NusaworkPresence>,
}

#[derive(Debug, Error)]
pub enum NusaworkError {
    #[error("Nusawork HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Nusawork endpoint returned HTTP status {0}")]
    UpstreamStatus(u16),
}

pub trait NusaworkConnector: Send + Sync {
    fn fetch_snapshot(
        &self,
    ) -> impl Future<Output = Result<NusaworkSnapshot, NusaworkError>> + Send;
}

#[derive(Debug, Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct DataEnvelope<T> {
    data: Vec<T>,
}

pub struct HttpNusaworkClient {
    config: NusaworkConfig,
    http: reqwest::Client,
}

impl HttpNusaworkClient {
    pub fn new(config: NusaworkConfig) -> Result<Self, NusaworkError> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .use_rustls_tls()
            .build()?;
        Ok(Self { config, http })
    }

    async fn fetch_app_token(&self) -> Result<String, NusaworkError> {
        let url = format!(
            "{}/auth/api/oauth/token",
            self.config.base_url.trim_end_matches('/')
        );
        // Strictly OAuth2 client_credentials (never password grant — BR-010).
        let resp = self
            .http
            .post(url)
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", self.config.client_id.as_str()),
                ("client_secret", self.config.client_secret.as_str()),
            ])
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(NusaworkError::UpstreamStatus(resp.status().as_u16()));
        }

        let token: OAuthTokenResponse = resp.json().await?;
        Ok(token.access_token)
    }

    async fn get_data<T: serde::de::DeserializeOwned>(
        &self,
        token: &str,
        endpoint: &str,
    ) -> Result<Vec<T>, NusaworkError> {
        let url = format!("{}{}", self.config.base_url.trim_end_matches('/'), endpoint);
        let resp = self.http.get(url).bearer_auth(token).send().await?;

        if !resp.status().is_success() {
            return Err(NusaworkError::UpstreamStatus(resp.status().as_u16()));
        }

        let envelope: DataEnvelope<T> = resp.json().await?;
        Ok(envelope.data)
    }
}

impl NusaworkConnector for HttpNusaworkClient {
    async fn fetch_snapshot(&self) -> Result<NusaworkSnapshot, NusaworkError> {
        let token = self.fetch_app_token().await?;

        let employees = self
            .get_data::<NusaworkEmployee>(&token, "/emp/api/v4.1/client/employee/all")
            .await?;
        let leaves = self
            .get_data::<NusaworkLeave>(&token, "/api/v2/requests/time-offs/schedule")
            .await?;
        let presences = self
            .get_data::<NusaworkPresence>(&token, "/attendance/api/client/list-presence")
            .await?;

        Ok(NusaworkSnapshot {
            employees,
            leaves,
            presences,
        })
    }
}
