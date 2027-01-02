use async_trait::async_trait;
use forge_core::model::{OAuthCode, PasswordReset, Session, SessionActivity, SessionKind, User};
use forge_core::ports::{PasswordResetRepository, SessionRepository, UserRepository};
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn user_row(r: &AnyRow) -> DomainResult<User> {
    Ok(User {
        id: parsed(r, "id")?,
        username: opt_text(r, "username")?,
        email: opt_text(r, "email")?,
        display_name: text(r, "display_name")?,
        password_hash: opt_text(r, "password_hash")?,
        totp_secret_sealed: opt_text(r, "totp_secret_sealed")?,
        oidc_subject: opt_text(r, "oidc_subject")?,
        disabled: flag(r, "disabled")?,
        created_at: ts(r, "created_at")?,
    })
}

fn session_row(r: &AnyRow) -> DomainResult<Session> {
    Ok(Session {
        id_hash: text(r, "id_hash")?,
        user_id: parsed(r, "user_id")?,
        kind: if text(r, "kind")? == "bearer" { SessionKind::Bearer } else { SessionKind::Web },
        csrf_hash: opt_text(r, "csrf_hash")?,
        refresh_hash: opt_text(r, "refresh_hash")?,
        mfa: flag(r, "mfa")?,
        created_at: ts(r, "created_at")?,
        expires_at: ts(r, "expires_at")?,
        connection_id: opt_text(r, "connection_id")?,
    })
}

#[async_trait]
impl UserRepository for Store {
    async fn create_user(&self, u: &User) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO users (id, username, email, display_name, password_hash, totp_secret_sealed, oidc_subject, disabled, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(u.id.to_string())
        .bind(u.username.as_deref().map(str::to_lowercase))
        .bind(u.email.as_deref().map(str::to_lowercase))
        .bind(&u.display_name)
        .bind(u.password_hash.clone())
        .bind(u.totp_secret_sealed.clone())
        .bind(u.oidc_subject.clone())
        .bind(b(u.disabled))
        .bind(u.created_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn get_user(&self, id: UserId) -> DomainResult<User> {
        let r = sqlx::query("SELECT * FROM users WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(user_row).transpose()?.ok_or_else(|| DomainError::NotFound(format!("user {id}")))
    }

    async fn find_user_by_email(&self, email: &str) -> DomainResult<Option<User>> {
        let r = sqlx::query("SELECT * FROM users WHERE email = $1")
            .bind(email.to_lowercase())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(user_row).transpose()
    }

    async fn find_user_by_username(&self, username: &str) -> DomainResult<Option<User>> {
        let r = sqlx::query("SELECT * FROM users WHERE username = $1")
            .bind(username.to_lowercase())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(user_row).transpose()
    }

    async fn update_user_profile(
        &self,
        id: UserId,
        username: Option<&str>,
        email: Option<&str>,
        display_name: &str,
    ) -> DomainResult<()> {
        sqlx::query("UPDATE users SET username = $1, email = $2, display_name = $3 WHERE id = $4")
            .bind(username.map(str::to_lowercase))
            .bind(email.map(str::to_lowercase))
            .bind(display_name)
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_password_hash(&self, id: UserId, hash: &str) -> DomainResult<()> {
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(hash)
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn find_user_by_oidc_subject(&self, subject: &str) -> DomainResult<Option<User>> {
        let r = sqlx::query("SELECT * FROM users WHERE oidc_subject = $1")
            .bind(subject)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(user_row).transpose()
    }

    async fn list_users(&self) -> DomainResult<Vec<User>> {
        let rows = sqlx::query("SELECT * FROM users ORDER BY COALESCE(username, email)")
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        rows.iter().map(user_row).collect()
    }

    async fn get_users(&self, ids: &[UserId]) -> DomainResult<Vec<User>> {
        let mut out = Vec::with_capacity(ids.len());

        // One statement per 200 ids keeps the placeholder count small.
        for chunk in ids.chunks(200) {
            let marks: Vec<String> = (1..=chunk.len()).map(|i| format!("${i}")).collect();
            let sql = format!("SELECT * FROM users WHERE id IN ({})", marks.join(", "));
            let mut q = sqlx::query(&sql);

            for id in chunk {
                q = q.bind(id.to_string());
            }

            let rows = q.fetch_all(self.pool()).await.map_err(db_err)?;

            for r in &rows {
                out.push(user_row(r)?);
            }
        }

        Ok(out)
    }

    async fn set_totp_secret(&self, id: UserId, sealed: Option<&str>) -> DomainResult<()> {
        sqlx::query("UPDATE users SET totp_secret_sealed = $1 WHERE id = $2")
            .bind(sealed.map(str::to_owned))
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn claim_totp_step(&self, id: UserId, step: i64) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE users SET totp_last_step = $1 WHERE id = $2 AND (totp_last_step IS NULL OR totp_last_step < $1)",
        )
        .bind(step)
        .bind(id.to_string())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() == 1)
    }

    async fn set_oidc_subject(&self, id: UserId, subject: &str) -> DomainResult<()> {
        sqlx::query("UPDATE users SET oidc_subject = $1 WHERE id = $2")
            .bind(subject)
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_user_disabled(&self, id: UserId, disabled: bool) -> DomainResult<bool> {
        let r = sqlx::query("UPDATE users SET disabled = $1 WHERE id = $2 AND kind = 'person'")
            .bind(b(disabled))
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(r.rows_affected() == 1)
    }

    async fn last_active(&self) -> DomainResult<std::collections::HashMap<UserId, Timestamp>> {
        let rows = sqlx::query("SELECT id, last_active FROM users WHERE last_active IS NOT NULL")
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        let mut out = std::collections::HashMap::with_capacity(rows.len());

        for r in &rows {
            out.insert(parsed(r, "id")?, ts(r, "last_active")?);
        }

        Ok(out)
    }

    async fn delete_user(&self, id: UserId) -> DomainResult<()> {
        crate::user_delete::delete_user(self, id).await
    }

    async fn delete_service_account(&self, id: UserId) -> DomainResult<()> {
        crate::user_delete::delete_service_account(self, id).await
    }
}

#[async_trait]
impl SessionRepository for Store {
    async fn create_session(&self, s: &Session) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO sessions (id_hash, user_id, kind, csrf_hash, refresh_hash, mfa, created_at, expires_at,
                                   connection_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(&s.id_hash)
        .bind(s.user_id.to_string())
        .bind(s.kind.as_str())
        .bind(s.csrf_hash.clone())
        .bind(s.refresh_hash.clone())
        .bind(b(s.mfa))
        .bind(s.created_at.0)
        .bind(s.expires_at.0)
        .bind(s.connection_id.clone())
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn get_session(&self, id_hash: &str) -> DomainResult<Option<Session>> {
        let r = sqlx::query("SELECT * FROM sessions WHERE id_hash = $1")
            .bind(id_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(session_row).transpose()
    }

    async fn find_by_refresh(&self, refresh_hash: &str) -> DomainResult<Option<Session>> {
        let r = sqlx::query("SELECT * FROM sessions WHERE refresh_hash = $1")
            .bind(refresh_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(session_row).transpose()
    }

    async fn take_by_refresh(&self, refresh_hash: &str) -> DomainResult<Option<Session>> {
        let r = sqlx::query("DELETE FROM sessions WHERE refresh_hash = $1 RETURNING *")
            .bind(refresh_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(session_row).transpose()
    }

    async fn delete_session(&self, id_hash: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM sessions WHERE id_hash = $1")
            .bind(id_hash)
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn delete_user_sessions(&self, user: UserId) -> DomainResult<()> {
        sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(user.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn list_user_sessions(&self, user: UserId) -> DomainResult<Vec<(Session, SessionActivity)>> {
        let rows = sqlx::query("SELECT * FROM sessions WHERE user_id = $1 ORDER BY created_at DESC")
            .bind(user.to_string())
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(rows.len());

        for r in &rows {
            let activity = SessionActivity {
                last_seen: opt_ts(r, "last_seen")?,
                user_agent: opt_text(r, "user_agent")?,
                ip: opt_text(r, "ip")?,
            };
            out.push((session_row(r)?, activity));
        }

        Ok(out)
    }

    async fn touch_session(&self, id_hash: &str, user: UserId, activity: &SessionActivity) -> DomainResult<()> {
        let at = activity.last_seen.map(|t| t.0);
        sqlx::query("UPDATE sessions SET last_seen = $1, user_agent = $2, ip = $3 WHERE id_hash = $4")
            .bind(at)
            .bind(activity.user_agent.clone())
            .bind(activity.ip.clone())
            .bind(id_hash)
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        sqlx::query("UPDATE users SET last_active = $1 WHERE id = $2")
            .bind(at)
            .bind(user.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(())
    }

    async fn create_oauth_code(&self, c: &OAuthCode) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO oauth_codes (code_hash, user_id, client_id, redirect_uri, code_challenge, mfa, expires_at,
                                      connection_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&c.code_hash)
        .bind(c.user_id.to_string())
        .bind(&c.client_id)
        .bind(&c.redirect_uri)
        .bind(&c.code_challenge)
        .bind(b(c.mfa))
        .bind(c.expires_at.0)
        .bind(c.connection_id.clone())
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn take_oauth_code(&self, code_hash: &str) -> DomainResult<Option<OAuthCode>> {
        let r = sqlx::query("DELETE FROM oauth_codes WHERE code_hash = $1 RETURNING *")
            .bind(code_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.map(|r| {
            Ok(OAuthCode {
                code_hash: text(&r, "code_hash")?,
                user_id: parsed(&r, "user_id")?,
                client_id: text(&r, "client_id")?,
                redirect_uri: text(&r, "redirect_uri")?,
                code_challenge: text(&r, "code_challenge")?,
                mfa: flag(&r, "mfa")?,
                expires_at: ts(&r, "expires_at")?,
                connection_id: opt_text(&r, "connection_id")?,
            })
        })
        .transpose()
    }
}

fn password_reset_row(r: &AnyRow) -> DomainResult<PasswordReset> {
    Ok(PasswordReset {
        token_hash: text(r, "token_hash")?,
        user_id: parsed(r, "user_id")?,
        created_at: ts(r, "created_at")?,
        expires_at: ts(r, "expires_at")?,
    })
}

#[async_trait]
impl PasswordResetRepository for Store {
    async fn create_password_reset(&self, p: &PasswordReset) -> DomainResult<()> {
        let mut tx = self.pool().begin().await.map_err(db_err)?;

        // Expired links are dropped as new ones are made: nothing else
        // needs to sweep the table.
        sqlx::query("DELETE FROM password_resets WHERE expires_at <= $1")
            .bind(p.created_at.0)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        sqlx::query(
            "INSERT INTO password_resets (token_hash, user_id, created_at, expires_at) VALUES ($1, $2, $3, $4)",
        )
        .bind(&p.token_hash)
        .bind(p.user_id.to_string())
        .bind(p.created_at.0)
        .bind(p.expires_at.0)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;

        Ok(())
    }

    async fn get_password_reset(&self, token_hash: &str) -> DomainResult<Option<PasswordReset>> {
        let r = sqlx::query("SELECT * FROM password_resets WHERE token_hash = $1")
            .bind(token_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        r.as_ref().map(password_reset_row).transpose()
    }

    async fn take_password_reset(&self, token_hash: &str) -> DomainResult<Option<PasswordReset>> {
        let r = sqlx::query("DELETE FROM password_resets WHERE token_hash = $1 RETURNING *")
            .bind(token_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        r.as_ref().map(password_reset_row).transpose()
    }

    async fn delete_user_password_resets(&self, user: UserId) -> DomainResult<()> {
        sqlx::query("DELETE FROM password_resets WHERE user_id = $1")
            .bind(user.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(())
    }
}
