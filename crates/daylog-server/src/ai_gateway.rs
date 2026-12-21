use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use daylog_core::ai_governance::{
    build_safe_prompt, SummaryScope, WritingAction, AI_GENERATED_LABEL,
};
use daylog_integrations::ai_provider::{AiCompletionRequest, AiProvider, AiProviderError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AiGatewayError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("AI quota exceeded: {0}")]
    QuotaExceeded(String),
    #[error("AI provider unavailable: {0}")]
    ProviderUnavailable(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for AiGatewayError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, self.to_string()),
            Self::InvalidRequest(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            Self::QuotaExceeded(_) => (StatusCode::TOO_MANY_REQUESTS, self.to_string()),
            Self::ProviderUnavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, self.to_string()),
            Self::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

#[derive(Debug, Clone)]
pub struct AiGatewayConfig {
    pub daily_limit: i64,
    pub monthly_limit: i64,
    pub summary_cache_ttl_secs: i64,
}

impl Default for AiGatewayConfig {
    fn default() -> Self {
        Self {
            daily_limit: 50,
            monthly_limit: 500,
            summary_cache_ttl_secs: 900,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiCitation {
    pub source_type: String,
    pub source_id: Uuid,
    pub entry_date: NaiveDate,
    pub owner_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiWritingRequest {
    pub action: WritingAction,
    pub entry_date: NaiveDate,
    #[serde(default)]
    pub draft_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSummarizeRequest {
    pub scope: SummaryScope,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiGenerationResponse {
    pub generation_id: Uuid,
    pub feature: String,
    pub label: String,
    pub auto_applied: bool,
    pub cached: bool,
    pub content: String,
    pub model: String,
    pub redaction_count: usize,
    pub citations: Vec<AiCitation>,
}

struct GenerationContext<'a> {
    user_id: Uuid,
    feature: &'a str,
    system_prompt: String,
    user_prompt: String,
    redaction_count: usize,
    citations: Vec<AiCitation>,
    cache_key: Option<String>,
}

pub struct AiGatewayService {
    pool: PgPool,
    provider: Arc<dyn AiProvider>,
    config: AiGatewayConfig,
}

impl Clone for AiGatewayService {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            provider: self.provider.clone(),
            config: self.config.clone(),
        }
    }
}

impl AiGatewayService {
    pub fn new(pool: PgPool, provider: Arc<dyn AiProvider>, config: AiGatewayConfig) -> Self {
        Self {
            pool,
            provider,
            config,
        }
    }

    async fn has_role(&self, user_id: Uuid, role_code: &str) -> Result<bool, AiGatewayError> {
        let exists = sqlx::query_scalar::<_, bool>(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM user_roles
                WHERE user_id = $1
                  AND role_code = $2
                  AND is_active = TRUE
                  AND revoked_at IS NULL
            )
            "#,
        )
        .bind(user_id)
        .bind(role_code)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }

    async fn ensure_quota(&self, user_id: Uuid, feature: &str) -> Result<(), AiGatewayError> {
        let daily_used: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('day', NOW() AT TIME ZONE 'UTC')
            "#,
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;

        if daily_used >= self.config.daily_limit {
            self.record_failure(user_id, feature, "quota_exceeded", "daily quota exceeded")
                .await;
            return Err(AiGatewayError::QuotaExceeded(format!(
                "daily limit ({}) reached",
                self.config.daily_limit
            )));
        }

        let monthly_used: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM ai_generations
            WHERE user_id = $1
              AND status = 'succeeded'
              AND created_at >= date_trunc('month', NOW() AT TIME ZONE 'UTC')
            "#,
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;

        if monthly_used >= self.config.monthly_limit {
            self.record_failure(user_id, feature, "quota_exceeded", "monthly quota exceeded")
                .await;
            return Err(AiGatewayError::QuotaExceeded(format!(
                "monthly limit ({}) reached",
                self.config.monthly_limit
            )));
        }

        Ok(())
    }

    async fn record_failure(&self, user_id: Uuid, feature: &str, status: &str, message: &str) {
        let _ = sqlx::query(
            r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, ai_label, status, error_message
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(user_id)
        .bind(feature)
        .bind(self.provider.vendor().as_str())
        .bind(self.provider.model())
        .bind(AI_GENERATED_LABEL)
        .bind(status)
        .bind(message)
        .execute(&self.pool)
        .await;
    }

    async fn execute_and_persist(
        &self,
        ctx: GenerationContext<'_>,
    ) -> Result<AiGenerationResponse, AiGatewayError> {
        let completion = match self
            .provider
            .complete(AiCompletionRequest {
                system_prompt: ctx.system_prompt,
                user_prompt: ctx.user_prompt,
                max_tokens: 1024,
                temperature: 0.2,
            })
            .await
        {
            Ok(resp) => resp,
            Err(err) => {
                let msg = match &err {
                    AiProviderError::Timeout => "provider timeout".to_string(),
                    _ => err.to_string(),
                };
                self.record_failure(ctx.user_id, ctx.feature, "unavailable", &msg)
                    .await;
                return Err(AiGatewayError::ProviderUnavailable(msg));
            }
        };

        let citations_json =
            serde_json::to_value(&ctx.citations).unwrap_or_else(|_| serde_json::json!([]));
        let generation_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO ai_generations (
                user_id, feature, provider, model, prompt_tokens, completion_tokens,
                redaction_count, ai_label, citations, cache_key, output_text, status,
                applied_by_user
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'succeeded', FALSE)
            RETURNING id
            "#,
        )
        .bind(ctx.user_id)
        .bind(ctx.feature)
        .bind(self.provider.vendor().as_str())
        .bind(&completion.model)
        .bind(completion.prompt_tokens)
        .bind(completion.completion_tokens)
        .bind(ctx.redaction_count as i32)
        .bind(AI_GENERATED_LABEL)
        .bind(citations_json)
        .bind(ctx.cache_key)
        .bind(&completion.content)
        .fetch_one(&self.pool)
        .await?;

        Ok(AiGenerationResponse {
            generation_id,
            feature: ctx.feature.to_string(),
            label: AI_GENERATED_LABEL.to_string(),
            auto_applied: false,
            cached: false,
            content: completion.content,
            model: completion.model,
            redaction_count: ctx.redaction_count,
            citations: ctx.citations,
        })
    }

    /// AI Writing Assistant: NEVER modifies or auto-publishes `diary_entries` (BR-011).
    pub async fn writing_assistant(
        &self,
        user_id: Uuid,
        req: AiWritingRequest,
    ) -> Result<AiGenerationResponse, AiGatewayError> {
        let feature = req.action.as_feature_str();
        self.ensure_quota(user_id, feature).await?;

        let mut blocks: Vec<(String, String)> = Vec::new();
        let mut citations: Vec<AiCitation> = Vec::new();

        if let Some(text) = req.draft_text.filter(|t| !t.trim().is_empty()) {
            blocks.push(("user_draft".to_string(), text));
        }

        if req.action == WritingAction::DraftFromActivities {
            let rows = sqlx::query(
                r#"
                SELECT id, title, description, activity_date
                FROM activity_items
                WHERE user_id = $1
                  AND activity_date = $2
                  AND is_deleted = FALSE
                  AND is_hidden_by_user = FALSE
                ORDER BY activity_timestamp ASC
                "#,
            )
            .bind(user_id)
            .bind(req.entry_date)
            .fetch_all(&self.pool)
            .await?;

            for (idx, r) in rows.into_iter().enumerate() {
                let id: Uuid = r.get("id");
                let title: String = r.get("title");
                let desc: Option<String> = r.get("description");
                let activity_date: NaiveDate = r.get("activity_date");
                let content = match desc {
                    Some(d) if !d.is_empty() => format!("{title}: {d}"),
                    _ => title,
                };
                blocks.push((format!("activity_{}", idx + 1), content));
                citations.push(AiCitation {
                    source_type: "activity_item".to_string(),
                    source_id: id,
                    entry_date: activity_date,
                    owner_id: user_id,
                });
            }
        } else {
            let row = sqlx::query(
                r#"
                SELECT id, content_html, entry_date
                FROM diary_entries
                WHERE user_id = $1 AND entry_date = $2
                "#,
            )
            .bind(user_id)
            .bind(req.entry_date)
            .fetch_optional(&self.pool)
            .await?;

            if let Some(r) = row {
                let id: Uuid = r.get("id");
                let html: String = r.get("content_html");
                let entry_date: NaiveDate = r.get("entry_date");
                if blocks.is_empty() && !html.trim().is_empty() {
                    blocks.push(("diary_entry".to_string(), html));
                }
                citations.push(AiCitation {
                    source_type: "diary_entry".to_string(),
                    source_id: id,
                    entry_date,
                    owner_id: user_id,
                });
            }
        }

        if blocks.is_empty() {
            return Err(AiGatewayError::InvalidRequest(
                "no source text or activities available for AI writing assistant".to_string(),
            ));
        }

        let task = match req.action {
            WritingAction::PolishNotes => {
                "Rapikan catatan kerja berikut agar jelas, ringkas, dan profesional tanpa menambah fakta baru."
            }
            WritingAction::FormatFourSections => {
                "Susun ulang catatan berikut ke dalam tepat 4 bagian: Selesai, Sedang Dikerjakan, Rencana, dan Kendala."
            }
            WritingAction::DraftFromActivities => {
                "Buat draft diary kerja harian berdasarkan daftar aktivitas integrasi berikut dengan format 4 bagian: Selesai, Sedang Dikerjakan, Rencana, dan Kendala."
            }
        };

        let block_refs: Vec<(&str, &str)> = blocks
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let (system_prompt, user_prompt, mask_stats) =
            build_safe_prompt("Anda adalah asisten penulisan Daylog.", task, &block_refs);

        self.execute_and_persist(GenerationContext {
            user_id,
            feature,
            system_prompt,
            user_prompt,
            redaction_count: mask_stats.redaction_count,
            citations,
            cache_key: None,
        })
        .await
    }

    /// AI Summarization with strict pre-retrieval RBAC, masking, citations, and team summary caching.
    pub async fn summarize(
        &self,
        actor_id: Uuid,
        req: AiSummarizeRequest,
    ) -> Result<AiGenerationResponse, AiGatewayError> {
        if req.to < req.from {
            return Err(AiGatewayError::InvalidRequest(
                "`to` must be >= `from`".to_string(),
            ));
        }
        let feature = req.scope.as_feature_str();

        // Pre-retrieval RBAC: fetch ONLY rows actor is authorized to read.
        let rows = match req.scope {
            SummaryScope::Personal => {
                sqlx::query(
                    r#"
                    SELECT id, user_id, entry_date, content_html, version
                    FROM diary_entries
                    WHERE user_id = $1
                      AND entry_date BETWEEN $2 AND $3
                    ORDER BY entry_date ASC
                    "#,
                )
                .bind(actor_id)
                .bind(req.from)
                .bind(req.to)
                .fetch_all(&self.pool)
                .await?
            }
            SummaryScope::Team | SummaryScope::ComparatorBriefing => {
                let is_manager = self.has_role(actor_id, "manager").await?;
                let is_viewer = self.has_role(actor_id, "viewer").await?;
                if !is_manager && !is_viewer {
                    return Err(AiGatewayError::Forbidden(
                        "manager or viewer role required for team summary".to_string(),
                    ));
                }
                // Strictly excludes other users' drafts (`status IN ('published', 'locked')`)
                // and scopes to active direct/dotted/delegated reports or shared active teams.
                sqlx::query(
                    r#"
                    SELECT d.id, d.user_id, d.entry_date, d.content_html, d.version
                    FROM diary_entries d
                    JOIN users u ON u.id = d.user_id AND u.status = 'active'
                    WHERE d.entry_date BETWEEN $2 AND $3
                      AND d.status IN ('published', 'locked')
                      AND (
                        d.user_id = $1
                        OR d.user_id IN (
                            SELECT employee_id
                            FROM reporting_relationships
                            WHERE manager_id = $1
                              AND effective_to IS NULL
                        )
                        OR d.user_id IN (
                            SELECT tm2.user_id
                            FROM team_memberships tm1
                            JOIN team_memberships tm2 ON tm1.team_id = tm2.team_id
                            JOIN teams t ON t.id = tm1.team_id
                            WHERE tm1.user_id = $1
                              AND tm1.team_role IN ('lead', 'viewer')
                              AND t.status = 'active'
                        )
                      )
                    ORDER BY d.entry_date ASC, d.user_id ASC
                    "#,
                )
                .bind(actor_id)
                .bind(req.from)
                .bind(req.to)
                .fetch_all(&self.pool)
                .await?
            }
        };

        if rows.is_empty() {
            return Err(AiGatewayError::InvalidRequest(
                "no authorized diary entries found in the requested date range".to_string(),
            ));
        }

        let mut blocks: Vec<(String, String)> = Vec::with_capacity(rows.len());
        let mut citations: Vec<AiCitation> = Vec::with_capacity(rows.len());
        let mut hasher = Sha256::new();
        hasher.update(actor_id.as_bytes());
        hasher.update(feature.as_bytes());
        hasher.update(req.from.to_string().as_bytes());
        hasher.update(req.to.to_string().as_bytes());

        for r in rows {
            let id: Uuid = r.get("id");
            let owner_id: Uuid = r.get("user_id");
            let entry_date: NaiveDate = r.get("entry_date");
            let html: String = r.get("content_html");
            let version: i32 = r.get("version");

            hasher.update(id.as_bytes());
            hasher.update(version.to_le_bytes());

            blocks.push((format!("diary_{entry_date}_{id}"), html));
            citations.push(AiCitation {
                source_type: "diary_entry".to_string(),
                source_id: id,
                entry_date,
                owner_id,
            });
        }

        let cache_key = if matches!(
            req.scope,
            SummaryScope::Team | SummaryScope::ComparatorBriefing
        ) {
            Some(hex::encode(hasher.finalize()))
        } else {
            None
        };

        // Check team/comparator summary cache before calling provider or consuming quota.
        if let Some(key) = &cache_key {
            let cutoff = Utc::now() - chrono::Duration::seconds(self.config.summary_cache_ttl_secs);
            let cached_row = sqlx::query(
                r#"
                SELECT id, output_text, model, redaction_count, citations
                FROM ai_generations
                WHERE cache_key = $1
                  AND status = 'succeeded'
                  AND created_at >= $2
                ORDER BY created_at DESC
                LIMIT 1
                "#,
            )
            .bind(key)
            .bind(cutoff)
            .fetch_optional(&self.pool)
            .await?;

            if let Some(cr) = cached_row {
                let output_text: String = cr
                    .get::<Option<String>, _>("output_text")
                    .unwrap_or_default();
                let cached_citations: Vec<AiCitation> =
                    serde_json::from_value(cr.get("citations")).unwrap_or_default();
                return Ok(AiGenerationResponse {
                    generation_id: cr.get("id"),
                    feature: feature.to_string(),
                    label: AI_GENERATED_LABEL.to_string(),
                    auto_applied: false,
                    cached: true,
                    content: output_text,
                    model: cr.get("model"),
                    redaction_count: cr.get::<i32, _>("redaction_count") as usize,
                    citations: cached_citations,
                });
            }
        }

        self.ensure_quota(actor_id, feature).await?;

        let task = match req.scope {
            SummaryScope::Personal => {
                "Buat ringkasan progres pribadi berdasarkan entri diary berikut. Pisahkan fakta sumber dari interpretasi."
            }
            SummaryScope::Team => {
                "Buat ringkasan progres tim dan daftar kendala utama berdasarkan entri diary berikut. Jangan membuat peringkat produktivitas individu."
            }
            SummaryScope::ComparatorBriefing => {
                "Buat ringkasan briefing harian Comparator dari entri diary berikut: progres selesai, pekerjaan berjalan, rencana berikutnya, dan blocker."
            }
        };

        let block_refs: Vec<(&str, &str)> = blocks
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let (system_prompt, user_prompt, mask_stats) =
            build_safe_prompt("Anda adalah asisten ringkasan Daylog.", task, &block_refs);

        self.execute_and_persist(GenerationContext {
            user_id: actor_id,
            feature,
            system_prompt,
            user_prompt,
            redaction_count: mask_stats.redaction_count,
            citations,
            cache_key,
        })
        .await
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, AiGatewayError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(AiGatewayError::Unauthorized)
}

async fn writing_handler(
    State(service): State<AiGatewayService>,
    headers: HeaderMap,
    Json(req): Json<AiWritingRequest>,
) -> Result<Json<AiGenerationResponse>, AiGatewayError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(service.writing_assistant(user_id, req).await?))
}

async fn summarize_handler(
    State(service): State<AiGatewayService>,
    headers: HeaderMap,
    Json(req): Json<AiSummarizeRequest>,
) -> Result<Json<AiGenerationResponse>, AiGatewayError> {
    let actor_id = extract_actor_id(&headers)?;
    Ok(Json(service.summarize(actor_id, req).await?))
}

pub fn ai_gateway_router(service: AiGatewayService) -> Router {
    Router::new()
        .route("/api/v1/ai/writing", post(writing_handler))
        .route("/api/v1/ai/summarize", post(summarize_handler))
        .with_state(service)
}
