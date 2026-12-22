use super::*;

pub struct IntegrationApiService<'a> {
    pub(super) pool: &'a PgPool,
}

impl<'a> IntegrationApiService<'a> {
    pub fn new(pool: &'a PgPool) -> Self {
        Self { pool }
    }

    pub async fn register_source(
        &self,
        slug: &str,
        name: &str,
        auth_type: &str,
        api_key: Option<&str>,
        webhook_secret: Option<&str>,
    ) -> Result<IntegrationSource, IntegrationApiError> {
        let api_key_hash = api_key.map(sha256_hex);
        let source = daylog_db::integrations::query_as::<_, IntegrationSource>(
            daylog_db::integrations::SQL_INTEGRATIONS_API_01,
        )
        .bind(slug)
        .bind(name)
        .bind(auth_type)
        .bind(api_key_hash)
        .bind(webhook_secret)
        .fetch_one(self.pool)
        .await?;
        Ok(source)
    }

    pub async fn authenticate_api_key(
        &self,
        raw_key: &str,
    ) -> Result<IntegrationSource, IntegrationApiError> {
        let key_hash = sha256_hex(raw_key);
        let source = daylog_db::integrations::query_as::<_, IntegrationSource>(
            daylog_db::integrations::SQL_INTEGRATIONS_API_02,
        )
        .bind(key_hash)
        .fetch_optional(self.pool)
        .await?
        .ok_or(IntegrationApiError::Unauthorized)?;
        Ok(source)
    }

    pub async fn upsert_identity_mapping(
        &self,
        source_id: Uuid,
        external_user_id: &str,
        user_id: Uuid,
    ) -> Result<(), IntegrationApiError> {
        daylog_db::integrations::query(daylog_db::integrations::SQL_INTEGRATIONS_API_03)
            .bind(source_id)
            .bind(external_user_id)
            .bind(user_id)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    /// Resolves an employee strictly in order: `external_user_id` -> `NIK` -> `email`.
    pub(super) async fn resolve_employee_id(
        &self,
        source_id: Uuid,
        emp_ref: &EmployeeRef,
    ) -> Result<Option<Uuid>, IntegrationApiError> {
        if let Some(ext_uid) = emp_ref.external_user_id.as_deref() {
            let mapped: Option<Uuid> = daylog_db::integrations::query_scalar(
                daylog_db::integrations::SQL_INTEGRATIONS_API_04,
            )
            .bind(source_id)
            .bind(ext_uid)
            .fetch_optional(self.pool)
            .await?;
            if mapped.is_some() {
                return Ok(mapped);
            }
        }

        if let Some(nik) = emp_ref.nik.as_deref() {
            let by_nik: Option<Uuid> = daylog_db::integrations::query_scalar(
                daylog_db::integrations::SQL_INTEGRATIONS_API_05,
            )
            .bind(nik)
            .fetch_optional(self.pool)
            .await?;
            if by_nik.is_some() {
                return Ok(by_nik);
            }
        }

        if let Some(email) = emp_ref.email.as_deref() {
            let by_email: Option<Uuid> = daylog_db::integrations::query_scalar(
                daylog_db::integrations::SQL_INTEGRATIONS_API_06,
            )
            .bind(email)
            .fetch_optional(self.pool)
            .await?;
            if by_email.is_some() {
                return Ok(by_email);
            }
        }

        Ok(None)
    }

    pub(super) async fn upsert_single_activity(
        &self,
        source_id: Uuid,
        batch_id: &str,
        item: &ActivityPayload,
        record_event: bool,
    ) -> Result<ActivityItemResult, IntegrationApiError> {
        let external_id = item.external_id.trim();
        if external_id.is_empty() || item.title.trim().is_empty() {
            return Err(IntegrationApiError::ValidationFailed(
                "external_id dan title wajib diisi.".to_string(),
            ));
        }

        let activity_ts_fixed =
            parse_rfc3339_with_offset(&item.activity_timestamp, "activity_timestamp")?;
        let activity_date = activity_ts_fixed.date_naive();
        let activity_ts_utc = activity_ts_fixed.with_timezone(&Utc);
        let source_updated_utc = match item.source_updated_at.as_deref() {
            Some(raw) => parse_rfc3339_with_offset(raw, "source_updated_at")?.with_timezone(&Utc),
            None => activity_ts_utc,
        };

        // Resolve employee vs Team/Branch Activity (BR-008: never create fake accounts)
        let resolved_user_id = match &item.employee_ref {
            Some(emp_ref) => {
                let uid = self.resolve_employee_id(source_id, emp_ref).await?;
                if uid.is_none() {
                    if record_event {
                        daylog_db::integrations::query(
                            daylog_db::integrations::SQL_INTEGRATIONS_API_07,
                        )
                        .bind(batch_id)
                        .bind(source_id)
                        .bind(external_id)
                        .bind(serde_json::to_value(item).unwrap_or_else(|_| json!({})))
                        .execute(self.pool)
                        .await?;
                    }
                    return Ok(ActivityItemResult {
                        external_id: external_id.to_string(),
                        internal_id: None,
                        status: "queued_for_mapping".to_string(),
                    });
                }
                uid
            }
            None => {
                if item.team_id.is_none() && item.branch_id.is_none() {
                    return Err(IntegrationApiError::ValidationFailed(
                        "Wajib menyertakan employee_ref atau team_id/branch_id.".to_string(),
                    ));
                }
                None
            }
        };

        // Check if corresponding diary entry is already Published or Locked (Edge Case #12)
        let is_late = if let Some(uid) = resolved_user_id {
            let diary_status: Option<String> = daylog_db::integrations::query_scalar(
                daylog_db::integrations::SQL_INTEGRATIONS_API_08,
            )
            .bind(uid)
            .bind(activity_date)
            .fetch_optional(self.pool)
            .await?;
            matches!(diary_status.as_deref(), Some("published") | Some("locked"))
        } else {
            false
        };

        // Upsert idempotently, guarding against out-of-order older source_updated_at
        let row: ActivityItem =
            daylog_db::integrations::query_as(daylog_db::integrations::SQL_INTEGRATIONS_API_09)
                .bind(source_id)
                .bind(external_id)
                .bind(resolved_user_id)
                .bind(item.team_id)
                .bind(item.branch_id)
                .bind(&item.activity_type)
                .bind(&item.title)
                .bind(&item.description)
                .bind(activity_date)
                .bind(activity_ts_utc)
                .bind(&item.source_url)
                .bind(&item.status)
                .bind(is_late)
                .bind(source_updated_utc)
                .bind(&item.metadata)
                .fetch_one(self.pool)
                .await?;

        Ok(ActivityItemResult {
            external_id: external_id.to_string(),
            internal_id: Some(row.id),
            status: "upserted".to_string(),
        })
    }

    pub async fn ingest_batch(
        &self,
        source_id: Uuid,
        idempotency_key: Option<&str>,
        request: BatchActivitiesRequest,
    ) -> Result<BatchActivitiesResponse, IntegrationApiError> {
        if request.activities.len() > MAX_BATCH_ACTIVITIES {
            return Err(IntegrationApiError::ValidationFailed(format!(
                "Batch maksimal berisi {MAX_BATCH_ACTIVITIES} item."
            )));
        }

        let batch_id = format!("evt_{}", &Uuid::new_v4().simple().to_string()[..10]);

        // Edge Case #11: Deduplicate by Idempotency-Key per source
        if let Some(idem_key) = idempotency_key {
            let existing: Option<String> = daylog_db::integrations::query_scalar(
                daylog_db::integrations::SQL_INTEGRATIONS_API_10,
            )
            .bind(source_id)
            .bind(idem_key)
            .fetch_optional(self.pool)
            .await?;

            if let Some(prev_batch_id) = existing {
                let results = request
                    .activities
                    .into_iter()
                    .map(|a| ActivityItemResult {
                        external_id: a.external_id,
                        internal_id: None,
                        status: "duplicate".to_string(),
                    })
                    .collect();
                return Ok(BatchActivitiesResponse {
                    batch_id: prev_batch_id,
                    processed: 0,
                    queued_for_mapping: 0,
                    failed: 0,
                    results,
                });
            }

            daylog_db::integrations::query(daylog_db::integrations::SQL_INTEGRATIONS_API_11)
                .bind(&batch_id)
                .bind(source_id)
                .bind(idem_key)
                .bind(serde_json::to_value(&request).unwrap_or_else(|_| json!({})))
                .execute(self.pool)
                .await?;
        }

        let mut processed = 0usize;
        let mut queued_for_mapping = 0usize;
        let mut failed = 0usize;
        let mut results = Vec::with_capacity(request.activities.len());

        for item in &request.activities {
            match self
                .upsert_single_activity(source_id, &batch_id, item, true)
                .await
            {
                Ok(res) => {
                    if res.status == "queued_for_mapping" {
                        queued_for_mapping += 1;
                    } else {
                        processed += 1;
                    }
                    results.push(res);
                }
                Err(IntegrationApiError::ValidationFailed(msg)) => {
                    failed += 1;
                    results.push(ActivityItemResult {
                        external_id: item.external_id.clone(),
                        internal_id: None,
                        status: format!("failed: {msg}"),
                    });
                }
                Err(err) => return Err(err),
            }
        }

        Ok(BatchActivitiesResponse {
            batch_id,
            processed,
            queued_for_mapping,
            failed,
            results,
        })
    }
}
