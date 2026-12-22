use super::*;

impl<'a> CollaborationService<'a> {
    pub async fn add_tag(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        tag_name: &str,
    ) -> Result<DiaryTag, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        let normalized = tag_name.trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized.len() > 64 {
            return Err(CollaborationError::InvalidInput(
                "tag must be between 1 and 64 characters".to_string(),
            ));
        }

        let tag = daylog_db::collaboration::query_as::<_, DiaryTag>(
            daylog_db::collaboration::SQL_COLLABORATION_20,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(normalized)
        .fetch_one(self.pool)
        .await?;

        Ok(tag)
    }

    pub async fn remove_tag(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        tag_name: &str,
    ) -> Result<(), CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::UpdateDiary)
            .await?;

        let normalized = tag_name.trim().to_ascii_lowercase();
        daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_21)
            .bind(diary_entry_id)
            .bind(normalized)
            .execute(self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_tags(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryTag>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = daylog_db::collaboration::query_as::<_, DiaryTag>(
            daylog_db::collaboration::SQL_COLLABORATION_22,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Comments, Reactions, & RBAC-filtered @mentions (FR-DIARY-005)
    // -------------------------------------------------------------------------

    pub async fn add_comment(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        body: &str,
    ) -> Result<AddCommentResult, CollaborationError> {
        let diary = self
            .authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(CollaborationError::InvalidInput(
                "comment body cannot be empty".to_string(),
            ));
        }

        let comment = daylog_db::collaboration::query_as::<_, DiaryComment>(
            daylog_db::collaboration::SQL_COLLABORATION_23,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(trimmed)
        .fetch_one(self.pool)
        .await?;

        let notified_user_ids = self
            .dispatch_rbac_filtered_mentions(
                actor_id,
                diary_entry_id,
                Some(comment.id),
                &diary,
                trimmed,
            )
            .await?;

        Ok(AddCommentResult {
            comment,
            notified_user_ids,
        })
    }

    async fn dispatch_rbac_filtered_mentions(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        comment_id: Option<Uuid>,
        diary: &DiaryResource,
        text: &str,
    ) -> Result<Vec<Uuid>, CollaborationError> {
        let tokens = extract_mentions(text);
        if tokens.is_empty() {
            return Ok(Vec::new());
        }

        let mut notified = Vec::new();
        let mut seen_users = HashSet::new();

        for token in tokens {
            let lowered = token.to_ascii_lowercase();
            let candidate_id: Option<Uuid> = daylog_db::collaboration::query_scalar(
                daylog_db::collaboration::SQL_COLLABORATION_24,
            )
            .bind(&lowered)
            .fetch_optional(self.pool)
            .await?;

            let Some(target_user_id) = candidate_id else {
                continue;
            };
            if target_user_id == actor_id || !seen_users.insert(target_user_id) {
                continue;
            }

            // FR-DIARY-005: only emit mention notification event if mentioned user can read the entry
            let target_subject = self.load_subject(target_user_id).await?;
            if authorize(
                &target_subject,
                Operation::ReadDiary,
                &ResourceTarget::Diary(diary.clone()),
            )
            .is_ok()
            {
                daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_25)
                    .bind(diary_entry_id)
                    .bind(comment_id)
                    .bind(actor_id)
                    .bind(target_user_id)
                    .execute(self.pool)
                    .await?;
                notified.push(target_user_id);
            }
        }

        Ok(notified)
    }

    pub async fn list_comments(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryComment>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = daylog_db::collaboration::query_as::<_, DiaryComment>(
            daylog_db::collaboration::SQL_COLLABORATION_26,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn add_reaction(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        emoji: &str,
    ) -> Result<DiaryReaction, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        let trimmed = emoji.trim();
        if trimmed.is_empty() || trimmed.len() > 32 {
            return Err(CollaborationError::InvalidInput(
                "reaction emoji must be between 1 and 32 bytes".to_string(),
            ));
        }

        let reaction = daylog_db::collaboration::query_as::<_, DiaryReaction>(
            daylog_db::collaboration::SQL_COLLABORATION_27,
        )
        .bind(diary_entry_id)
        .bind(actor_id)
        .bind(trimmed)
        .fetch_one(self.pool)
        .await?;

        Ok(reaction)
    }

    pub async fn remove_reaction(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
        emoji: &str,
    ) -> Result<(), CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::CommentOrReactDiary)
            .await?;

        daylog_db::collaboration::query(daylog_db::collaboration::SQL_COLLABORATION_28)
            .bind(diary_entry_id)
            .bind(actor_id)
            .bind(emoji.trim())
            .execute(self.pool)
            .await?;
        Ok(())
    }

    pub async fn list_reactions(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryReaction>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        let rows = daylog_db::collaboration::query_as::<_, DiaryReaction>(
            daylog_db::collaboration::SQL_COLLABORATION_29,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn list_mention_events_for_entry(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<MentionNotificationEvent>, CollaborationError> {
        let rows = daylog_db::collaboration::query_as::<_, MentionNotificationEvent>(
            daylog_db::collaboration::SQL_COLLABORATION_30,
        )
        .bind(diary_entry_id)
        .fetch_all(self.pool)
        .await?;
        Ok(rows)
    }
}
