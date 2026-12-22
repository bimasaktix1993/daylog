use super::*;

pub struct CollaborationService<'a> {
    pub(super) pool: &'a PgPool,
    store: Arc<dyn ObjectStore>,
    signing_secret: Vec<u8>,
}

impl<'a> CollaborationService<'a> {
    pub fn new(pool: &'a PgPool, store: Arc<dyn ObjectStore>, signing_secret: Vec<u8>) -> Self {
        Self {
            pool,
            store,
            signing_secret,
        }
    }

    // -------------------------------------------------------------------------
    // RBAC Helpers (backed by daylog-core::rbac)
    // -------------------------------------------------------------------------

    pub(super) async fn load_subject(&self, user_id: Uuid) -> Result<Subject, CollaborationError> {
        let user_status: Option<String> =
            daylog_db::collaboration::query_scalar(daylog_db::collaboration::SQL_COLLABORATION_01)
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?;
        let Some(status_str) = user_status else {
            return Err(CollaborationError::NotFound);
        };
        let status = if status_str == "active" {
            UserStatus::Active
        } else {
            UserStatus::Inactive
        };

        let role_rows: Vec<(String, String, Option<Uuid>)> =
            daylog_db::collaboration::query_as(daylog_db::collaboration::SQL_COLLABORATION_02)
                .bind(user_id)
                .fetch_all(self.pool)
                .await?;

        let mut roles = Vec::with_capacity(role_rows.len());
        for (role_code, scope_type, scope_target_id) in role_rows {
            if let (Some(role), Ok(scope)) = (
                Role::from_db_code(&role_code),
                DataScope::from_db_scope(&scope_type, scope_target_id),
            ) {
                roles.push(RoleAssignment::new(role, scope));
            }
        }

        let team_ids: Vec<Uuid> =
            daylog_db::collaboration::query_scalar(daylog_db::collaboration::SQL_COLLABORATION_03)
                .bind(user_id)
                .fetch_all(self.pool)
                .await?;
        let active_team_ids: HashSet<Uuid> = team_ids.into_iter().collect();

        #[derive(FromRow)]
        struct ReportingEdgeRow {
            employee_id: Uuid,
            manager_id: Uuid,
            effective_from: DateTime<Utc>,
            effective_to: Option<DateTime<Utc>>,
        }

        let edge_rows = daylog_db::collaboration::query_as::<_, ReportingEdgeRow>(
            daylog_db::collaboration::SQL_COLLABORATION_04,
        )
        .fetch_all(self.pool)
        .await?;
        let edges: Vec<ReportingEdge> = edge_rows
            .into_iter()
            .map(|r| ReportingEdge {
                employee_id: r.employee_id,
                manager_id: r.manager_id,
                effective_from: r.effective_from,
                effective_to: r.effective_to,
            })
            .collect();
        let active_subordinate_ids = resolve_active_subordinates(user_id, &edges, Utc::now());

        Ok(Subject {
            user_id,
            status,
            roles,
            active_team_ids,
            team_peer_read_enabled: true,
            active_subordinate_ids,
        })
    }

    pub(super) async fn load_diary_resource(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<DiaryResource, CollaborationError> {
        let entry_row: Option<(Uuid, String, Option<Uuid>, Option<Uuid>)> =
            daylog_db::collaboration::query_as(daylog_db::collaboration::SQL_COLLABORATION_05)
                .bind(diary_entry_id)
                .fetch_optional(self.pool)
                .await?;

        let Some((owner_id, status_str, owner_branch_id, owner_dept_id)) = entry_row else {
            return Err(CollaborationError::NotFound);
        };

        let status = match status_str.as_str() {
            "draft" => DiaryStatus::Draft,
            "published" => DiaryStatus::Published,
            "locked" => DiaryStatus::Locked,
            _ => DiaryStatus::Locked,
        };

        let owner_teams: Vec<Uuid> =
            daylog_db::collaboration::query_scalar(daylog_db::collaboration::SQL_COLLABORATION_06)
                .bind(owner_id)
                .fetch_all(self.pool)
                .await?;

        Ok(DiaryResource {
            owner_id,
            owner_branch_id,
            owner_dept_id,
            owner_team_ids: owner_teams.into_iter().collect(),
            status,
        })
    }

    pub(super) async fn authorize_diary(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        operation: Operation,
    ) -> Result<DiaryResource, CollaborationError> {
        let subject = self.load_subject(actor_id).await?;
        let diary = self.load_diary_resource(diary_entry_id).await?;
        authorize(&subject, operation, &ResourceTarget::Diary(diary.clone()))?;
        Ok(diary)
    }

    pub(super) fn sign_attachment_download(
        &self,
        attachment_id: Uuid,
        actor_id: Uuid,
        expires_at: i64,
    ) -> String {
        let Ok(mut mac) = HmacSha256::new_from_slice(&self.signing_secret) else {
            return String::new();
        };
        mac.update(format!("{attachment_id}:{actor_id}:{expires_at}").as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    pub(super) fn verify_attachment_signature(
        &self,
        attachment_id: Uuid,
        actor_id: Uuid,
        expires_at: i64,
        signature: &str,
    ) -> bool {
        let Ok(sig_bytes) = hex::decode(signature) else {
            return false;
        };
        let Ok(mut mac) = HmacSha256::new_from_slice(&self.signing_secret) else {
            return false;
        };
        mac.update(format!("{attachment_id}:{actor_id}:{expires_at}").as_bytes());
        mac.verify_slice(&sig_bytes).is_ok()
    }

    // -------------------------------------------------------------------------
    // Department Templates (FR-DIARY-002)
    // -------------------------------------------------------------------------

    pub async fn create_template(
        &self,
        input: CreateDiaryTemplate,
    ) -> Result<DiaryTemplate, CollaborationError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CollaborationError::InvalidInput(
                "template name cannot be empty".to_string(),
            ));
        }

        let mut tx = self.pool.begin().await?;
        if input.is_default {
            daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_07)
                .bind(input.org_unit_id)
                .execute(&mut *tx)
                .await?;
        }

        let created = daylog_db::collaboration::query_as::<_, DiaryTemplate>(
            daylog_db::collaboration::SQL_COLLABORATION_08,
        )
        .bind(input.org_unit_id)
        .bind(name)
        .bind(input.schema_json)
        .bind(input.is_default)
        .bind(input.created_by)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(created)
    }

    pub async fn list_templates_for_org_unit(
        &self,
        org_unit_id: Uuid,
    ) -> Result<Vec<DiaryTemplate>, CollaborationError> {
        let rows = daylog_db::collaboration::query_as::<_, DiaryTemplate>(
            daylog_db::collaboration::SQL_COLLABORATION_09,
        )
        .bind(org_unit_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn update_template(
        &self,
        template_id: Uuid,
        input: UpdateDiaryTemplate,
    ) -> Result<DiaryTemplate, CollaborationError> {
        let mut tx = self.pool.begin().await?;
        let existing = daylog_db::collaboration::query_as::<_, DiaryTemplate>(
            daylog_db::collaboration::SQL_COLLABORATION_10,
        )
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        let new_name = match input.name {
            Some(n) => {
                let trimmed = n.trim().to_string();
                if trimmed.is_empty() {
                    return Err(CollaborationError::InvalidInput(
                        "template name cannot be empty".to_string(),
                    ));
                }
                trimmed
            }
            None => existing.name,
        };
        let new_schema = input.schema_json.unwrap_or(existing.schema_json);
        let new_default = input.is_default.unwrap_or(existing.is_default);

        if new_default && !existing.is_default {
            daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_11)
                .bind(existing.org_unit_id)
                .bind(template_id)
                .execute(&mut *tx)
                .await?;
        }

        let updated = daylog_db::collaboration::query_as::<_, DiaryTemplate>(
            daylog_db::collaboration::SQL_COLLABORATION_12,
        )
        .bind(template_id)
        .bind(new_name)
        .bind(new_schema)
        .bind(new_default)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(updated)
    }

    pub async fn delete_template(&self, template_id: Uuid) -> Result<(), CollaborationError> {
        let res = daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_13)
            .bind(template_id)
            .execute(self.pool)
            .await?;

        if res.rows_affected() == 0 {
            return Err(CollaborationError::NotFound);
        }
        Ok(())
    }

    /// Automatically suggests the active default template for the user's primary department
    /// when creating a new diary entry (FR-DIARY-002).
    pub async fn suggest_template_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<DiaryTemplate>, CollaborationError> {
        let dept_id: Option<Uuid> =
            daylog_db::collaboration::query_scalar(daylog_db::collaboration::SQL_COLLABORATION_14)
                .bind(user_id)
                .fetch_optional(self.pool)
                .await?
                .flatten();

        let Some(org_unit_id) = dept_id else {
            return Ok(None);
        };

        let tpl = daylog_db::collaboration::query_as::<_, DiaryTemplate>(
            daylog_db::collaboration::SQL_COLLABORATION_15,
        )
        .bind(org_unit_id)
        .fetch_optional(self.pool)
        .await?;

        Ok(tpl)
    }

    // -------------------------------------------------------------------------
    // Attachments via object_store (PRD Section 15.1)
    // -------------------------------------------------------------------------

    pub async fn upload_attachment(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        file_name: &str,
        mime_type: &str,
        content: Bytes,
    ) -> Result<Attachment, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        if content.is_empty() {
            return Err(CollaborationError::EmptyFile);
        }
        if content.len() > MAX_ATTACHMENT_BYTES {
            return Err(CollaborationError::FileTooLarge);
        }
        validate_attachment_type(file_name, mime_type)?;

        let existing_total: i64 =
            daylog_db::collaboration::query_scalar(daylog_db::collaboration::SQL_COLLABORATION_16)
                .bind(diary_entry_id)
                .fetch_one(self.pool)
                .await?;

        let size_bytes = content.len() as i64;
        if existing_total + size_bytes > MAX_ENTRY_ATTACHMENTS_BYTES {
            return Err(CollaborationError::EntryAttachmentQuotaExceeded);
        }

        let attachment_id = Uuid::new_v4();
        let safe_name = sanitize_file_name(file_name);
        let file_key = format!("diaries/{diary_entry_id}/{attachment_id}/{safe_name}");
        let object_path = ObjectPath::from(file_key.as_str());

        self.store
            .put(&object_path, PutPayload::from_bytes(content))
            .await?;

        let attachment = daylog_db::collaboration::query_as::<_, Attachment>(
            daylog_db::collaboration::SQL_COLLABORATION_17,
        )
        .bind(attachment_id)
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(safe_name)
        .bind(file_key)
        .bind(mime_type.trim().to_ascii_lowercase())
        .bind(size_bytes)
        .fetch_one(self.pool)
        .await?;

        Ok(attachment)
    }

    pub async fn create_signed_download_url(
        &self,
        actor_id: Uuid,
        attachment_id: Uuid,
        ttl_seconds: Option<i64>,
    ) -> Result<SignedAttachmentUrl, CollaborationError> {
        let attachment = daylog_db::collaboration::query_as::<_, Attachment>(
            daylog_db::collaboration::SQL_COLLABORATION_18,
        )
        .bind(attachment_id)
        .fetch_optional(self.pool)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        self.authorize_diary(actor_id, attachment.diary_entry_id, Operation::ReadDiary)
            .await?;

        let ttl = ttl_seconds
            .unwrap_or(DEFAULT_SIGNED_URL_TTL_SECS)
            .clamp(1, MAX_SIGNED_URL_TTL_SECS);
        let expires_at = Utc::now().timestamp() + ttl;
        let signature = self.sign_attachment_download(attachment.id, actor_id, expires_at);
        let url = format!(
            "/api/attachments/{}/download?expires={}&sig={}",
            attachment.id, expires_at, signature
        );

        Ok(SignedAttachmentUrl {
            attachment_id: attachment.id,
            url,
            expires_at,
            signature,
        })
    }

    pub async fn download_attachment_with_signed_url(
        &self,
        actor_id: Uuid,
        attachment_id: Uuid,
        expires_at: i64,
        signature: &str,
    ) -> Result<(Attachment, Bytes), CollaborationError> {
        if Utc::now().timestamp() > expires_at {
            return Err(CollaborationError::InvalidOrExpiredSignedUrl);
        }
        if !self.verify_attachment_signature(attachment_id, actor_id, expires_at, signature) {
            return Err(CollaborationError::InvalidOrExpiredSignedUrl);
        }

        let attachment = daylog_db::collaboration::query_as::<_, Attachment>(
            daylog_db::collaboration::SQL_COLLABORATION_19,
        )
        .bind(attachment_id)
        .fetch_optional(self.pool)
        .await?
        .ok_or(CollaborationError::NotFound)?;

        // Re-verify RBAC at download time in case permissions changed since URL issuance
        self.authorize_diary(actor_id, attachment.diary_entry_id, Operation::ReadDiary)
            .await?;

        let object_path = ObjectPath::from(attachment.file_key.as_str());
        let bytes = self.store.get(&object_path).await?.bytes().await?;
        Ok((attachment, bytes))
    }

    // -------------------------------------------------------------------------
    // Tags (FR-DIARY-001, FR-DIARY-005)
    // -------------------------------------------------------------------------
}
