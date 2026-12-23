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

        let tag = self
            .repo()
            .upsert_tag(diary_entry_id, actor_id, &normalized)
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
        self.repo().delete_tag(diary_entry_id, &normalized).await?;
        Ok(())
    }

    pub async fn list_tags(
        &self,
        actor_id: Uuid,
        diary_entry_id: Uuid,
    ) -> Result<Vec<DiaryTag>, CollaborationError> {
        self.authorize_diary(actor_id, diary_entry_id, Operation::ReadDiary)
            .await?;

        Ok(self.repo().list_tags(diary_entry_id).await?)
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

        let comment = self
            .repo()
            .insert_comment(diary_entry_id, actor_id, trimmed)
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

        let repo = self.repo();
        let mut notified = Vec::new();
        let mut seen_users = HashSet::new();

        for token in tokens {
            let lowered = token.to_ascii_lowercase();
            let candidate_id = repo.find_active_user_by_handle(&lowered).await?;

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
                repo.insert_mention_event(diary_entry_id, comment_id, actor_id, target_user_id)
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

        Ok(self.repo().list_comments(diary_entry_id).await?)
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

        let reaction = self
            .repo()
            .upsert_reaction(diary_entry_id, actor_id, trimmed)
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

        self.repo()
            .delete_reaction(diary_entry_id, actor_id, emoji.trim())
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

        Ok(self.repo().list_reactions(diary_entry_id).await?)
    }

    pub async fn list_mention_events_for_entry(
        &self,
        diary_entry_id: Uuid,
    ) -> Result<Vec<MentionNotificationEvent>, CollaborationError> {
        Ok(self.repo().list_mention_events(diary_entry_id).await?)
    }
}
