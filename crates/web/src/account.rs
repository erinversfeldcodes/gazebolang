use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardCard {
    pub id: Uuid,
    pub target_text: String,
    pub difficulty: f32,
    pub lapses: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub total_cards: i64,
    pub due_now: i64,
    pub reviews_today: i64,
    pub current_streak_days: i64,
    pub hardest_cards: Vec<HardCard>,
}

#[cfg(feature = "ssr")]
async fn require_user() -> Result<crate::auth::UserRow, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let cookies = leptos_axum::extract::<tower_cookies::Cookies>()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    crate::auth::require_user(&state.db_pool, &cookies)
        .await
        .map_err(ServerFnError::new)
}

#[cfg(feature = "ssr")]
async fn session_cookies() -> Result<tower_cookies::Cookies, ServerFnError> {
    leptos_axum::extract::<tower_cookies::Cookies>()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Mints an invite and emails the link. Any signed-in user may invite —
/// see `auth::create_invite`'s doc comment for why.
#[server]
pub async fn create_invite(email: String) -> Result<(), ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let base_url =
        std::env::var("APP_BASE_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    invite_and_email(
        &state.db_pool,
        &state.email_sender,
        user.id,
        &email,
        &base_url,
    )
    .await
    .map_err(ServerFnError::new)
}

/// Mints the invite, then emails the link. An invite exists only if its email was sent: when the
/// send fails, the invite just minted is withdrawn again (by its own token, never by address, so an
/// earlier invite to the same address stays) and the inviter is told that nothing was created. The
/// alternative, keeping a redeemable invite whose link the inviter has to pass on by hand, was how
/// this worked before and was changed on purpose (gazebolang #67): a failed email fails the creation.
#[cfg(feature = "ssr")]
async fn invite_and_email(
    pool: &sqlx::PgPool,
    sender: &crate::email::EmailSender,
    inviter_id: Uuid,
    email: &str,
    base_url: &str,
) -> Result<(), String> {
    let token = crate::auth::create_invite(pool, inviter_id, email).await?;
    let link = format!("{base_url}/signup?token={token}");
    let Err(sent) = sender.send_invite(email, &link).await else {
        return Ok(());
    };
    match crate::auth::withdraw_invite(pool, &token).await {
        Ok(()) => Err(format!(
            "the invite was not created: the email could not be sent: {sent}"
        )),
        Err(undo) => {
            log::error!("invite for {email} could not be withdrawn after its email failed: {undo}");
            Err(format!(
                "the email could not be sent ({sent}) and the invite could not be withdrawn \
                 ({undo}): it may still be redeemable"
            ))
        }
    }
}

/// Creates a new account by redeeming an invite token. This is now the
/// *only* way a new account gets created — open self-serve signup no
/// longer exists (see `auth::sign_up_via_invite`'s doc comment).
#[server]
pub async fn sign_up_via_invite(
    token: String,
    name: String,
    password: String,
    confirm_password: String,
) -> Result<(), ServerFnError> {
    if password != confirm_password {
        return Err(ServerFnError::new("passwords do not match"));
    }
    let state = expect_context::<crate::state::AppState>();
    let session_token = crate::auth::sign_up_via_invite(&state.db_pool, &token, &name, &password)
        .await
        .map_err(ServerFnError::new)?;
    session_cookies()
        .await?
        .add(crate::auth::build_session_cookie(session_token));
    Ok(())
}

#[server]
pub async fn log_in(email: String, password: String) -> Result<(), ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let session_token = crate::auth::log_in(&state.db_pool, &email, &password)
        .await
        .map_err(ServerFnError::new)?;
    session_cookies()
        .await?
        .add(crate::auth::build_session_cookie(session_token));
    Ok(())
}

#[server]
pub async fn request_password_reset(email: String) -> Result<(), ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let base_url =
        std::env::var("APP_BASE_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    crate::auth::request_password_reset(&state.db_pool, &state.email_sender, &base_url, &email)
        .await
        .map_err(ServerFnError::new)
}

#[server]
pub async fn confirm_password_reset(
    token: String,
    password: String,
    confirm_password: String,
) -> Result<(), ServerFnError> {
    if password != confirm_password {
        return Err(ServerFnError::new("passwords do not match"));
    }
    let state = expect_context::<crate::state::AppState>();
    crate::auth::confirm_password_reset(&state.db_pool, &token, &password)
        .await
        .map_err(ServerFnError::new)
}

#[server]
pub async fn current_user_name() -> Result<Option<String>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let cookies = leptos_axum::extract::<tower_cookies::Cookies>()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(crate::auth::current_user(&state.db_pool, &cookies)
        .await
        .map(|u| u.name))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub email: String,
}

#[server]
pub async fn current_profile() -> Result<Profile, ServerFnError> {
    let user = require_user().await?;
    Ok(Profile {
        name: user.name,
        email: user.email,
    })
}

#[server]
pub async fn update_name(name: String) -> Result<(), ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::auth::update_name(&state.db_pool, user.id, &name)
        .await
        .map_err(ServerFnError::new)
}

#[server]
pub async fn update_email(
    current_password: String,
    new_email: String,
) -> Result<(), ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::auth::update_email(&state.db_pool, user.id, &current_password, &new_email)
        .await
        .map_err(ServerFnError::new)
}

/// Revokes every session for the account server-side (same as redeeming a
/// password-reset token), so the cookie on this request is cleared too —
/// otherwise the browser would keep sending a token that no longer
/// resolves to anyone.
#[server]
pub async fn change_password(
    current_password: String,
    new_password: String,
    confirm_password: String,
) -> Result<(), ServerFnError> {
    if new_password != confirm_password {
        return Err(ServerFnError::new("passwords do not match"));
    }
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::auth::change_password(&state.db_pool, user.id, &current_password, &new_password)
        .await
        .map_err(ServerFnError::new)?;
    session_cookies()
        .await?
        .remove(tower_cookies::Cookie::new(crate::auth::SESSION_COOKIE, ""));
    Ok(())
}

#[server]
pub async fn get_daily_new_card_limit() -> Result<Option<i32>, ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::daily_new_card_limit(&state.db_pool, user.id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn set_daily_new_card_limit(limit: Option<i32>) -> Result<(), ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::set_daily_new_card_limit(&state.db_pool, user.id, limit)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

#[server]
pub async fn user_stats() -> Result<Stats, ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let db_stats = crate::db::user_stats(&state.db_pool, user.id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(Stats {
        total_cards: db_stats.total_cards,
        due_now: db_stats.due_now,
        reviews_today: db_stats.reviews_today,
        current_streak_days: db_stats.current_streak_days,
        hardest_cards: db_stats
            .hardest_cards
            .into_iter()
            .map(|c| HardCard {
                id: c.id,
                target_text: c.target_text,
                difficulty: c.difficulty,
                lapses: c.lapses,
            })
            .collect(),
    })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::email::EmailSender;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn inviter(pool: &sqlx::PgPool) -> Uuid {
        let session = crate::auth::sign_up(pool, "inviter@example.com", "Inviter", "correct-horse")
            .await
            .unwrap();
        crate::auth::user_for_session(pool, &session)
            .await
            .unwrap()
            .id
    }

    async fn invites_for(pool: &sqlx::PgPool, email: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM invites WHERE email = $1")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn a_refused_email_fails_the_creation_and_leaves_no_invite(pool: sqlx::PgPool) {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(422))
            .mount(&server)
            .await;
        let sender = EmailSender::test_resend(server.uri());
        let id = inviter(&pool).await;

        let err = invite_and_email(&pool, &sender, id, "friend@gazebo.test", "http://x")
            .await
            .expect_err("a refused send must fail the creation");
        assert!(err.contains("invite was not created"), "{err}");
        assert!(err.contains("422"), "{err}");

        assert_eq!(
            invites_for(&pool, "friend@gazebo.test").await,
            0,
            "an invite whose email was never sent must not stay redeemable"
        );
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn a_sent_email_keeps_the_invite(pool: sqlx::PgPool) {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "x"})))
            .expect(1)
            .mount(&server)
            .await;
        let sender = EmailSender::test_resend(server.uri());
        let id = inviter(&pool).await;

        invite_and_email(&pool, &sender, id, "friend@gazebo.test", "http://x")
            .await
            .expect("a sent email is a created invite");
        assert_eq!(invites_for(&pool, "friend@gazebo.test").await, 1);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn a_refused_email_does_not_withdraw_someone_elses_invite(pool: sqlx::PgPool) {
        // Withdrawing is by the token this call minted, not by the address: an earlier invite to
        // the same address stays.
        let ok = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "x"})))
            .mount(&ok)
            .await;
        let refused = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(422))
            .mount(&refused)
            .await;
        let id = inviter(&pool).await;

        invite_and_email(
            &pool,
            &EmailSender::test_resend(ok.uri()),
            id,
            "friend@gazebo.test",
            "http://x",
        )
        .await
        .unwrap();
        invite_and_email(
            &pool,
            &EmailSender::test_resend(refused.uri()),
            id,
            "friend@gazebo.test",
            "http://x",
        )
        .await
        .expect_err("the second send is refused");
        assert_eq!(
            invites_for(&pool, "friend@gazebo.test").await,
            1,
            "the first invite stays"
        );
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn an_example_com_invite_never_reaches_the_provider(pool: sqlx::PgPool) {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(422))
            .expect(0)
            .mount(&server)
            .await;
        let sender = EmailSender::test_resend(server.uri());
        let id = inviter(&pool).await;

        invite_and_email(&pool, &sender, id, "invite-spec-1@example.com", "http://x")
            .await
            .expect("an address that can never be real is not sent to");
    }
}
