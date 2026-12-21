use super::*;

/// Produced by `argon2` 0.5.3 with `password-hash` 0.5.0 (the versions
/// before the 0.6 upgrade) for [`STORED_HASH_PASSWORD`]. Stored user
/// hashes look like this, so they must keep verifying.
const STORED_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$T7K5JjqB1fUUQzsQ/+MR+w$Xpb1teSfij478HKP1JRtuEHb2NyWmv9TfTRaqOhIPUI";
const STORED_HASH_PASSWORD: &str = "correct horse battery staple";

#[test]
fn a_hash_stored_by_the_previous_versions_still_verifies() {
    assert!(verify_password(STORED_HASH_PASSWORD, STORED_HASH));
    assert!(!verify_password("not the password", STORED_HASH));
}

#[test]
fn a_new_hash_verifies_and_a_wrong_password_does_not() {
    let hash = hash_password("a brand new password").unwrap();
    assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    assert!(verify_password("a brand new password", &hash));
    assert!(!verify_password("a brand new passwore", &hash));
    assert_ne!(hash, hash_password("a brand new password").unwrap());
}

#[test]
fn a_malformed_hash_does_not_verify() {
    assert!(!verify_password("anything", "not a phc string"));
}

async fn password_hash_for(pool: &PgPool, email: &str) -> Option<String> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn reset_token_for(pool: &PgPool, email: &str) -> String {
    sqlx::query_scalar(
        "SELECT prt.token FROM password_reset_tokens prt \
         JOIN users u ON u.id = prt.user_id \
         WHERE u.email = $1 ORDER BY prt.created_at DESC LIMIT 1",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_creates_user_and_signs_them_in(pool: PgPool) {
    let session_token = sign_up(&pool, "New@Example.com", "Nina", "correct-horse-battery")
        .await
        .unwrap();

    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "new@example.com", "email should be lowercased");
    assert_eq!(user.name, "Nina");
    assert!(password_hash_for(&pool, "new@example.com").await.is_some());
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_rejects_a_short_password(pool: PgPool) {
    let result = sign_up(&pool, "short@example.com", "Shorty", "short1").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_rejects_a_duplicate_email(pool: PgPool) {
    sign_up(&pool, "dup@example.com", "First", "correct-horse-battery")
        .await
        .unwrap();
    let result = sign_up(&pool, "Dup@Example.com", "Second", "correct-horse-battery").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn fifth_new_signup_is_rejected_once_at_the_cap(pool: PgPool) {
    for i in 0..MAX_USERS {
        let email = format!("user{i}@example.com");
        sign_up(&pool, &email, "User", "correct-horse-battery")
            .await
            .unwrap_or_else(|e| panic!("user {i} should be allowed to sign up: {e}"));
    }

    let fifth = sign_up(&pool, "user4@example.com", "User", "correct-horse-battery").await;
    assert!(
        fifth.is_err(),
        "a 5th new signup should be rejected at the cap"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn log_in_succeeds_with_the_right_password(pool: PgPool) {
    sign_up(&pool, "login@example.com", "Loggy", "correct-horse-battery")
        .await
        .unwrap();

    let session_token = log_in(&pool, "Login@Example.com", "correct-horse-battery")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "login@example.com");
}

#[sqlx::test(migrations = "../../migrations")]
async fn log_in_fails_with_the_wrong_password(pool: PgPool) {
    sign_up(
        &pool,
        "wrong@example.com",
        "Wrongy",
        "correct-horse-battery",
    )
    .await
    .unwrap();

    let result = log_in(&pool, "wrong@example.com", "not-the-password").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn log_in_fails_for_an_unknown_email_with_the_same_generic_error(pool: PgPool) {
    let known_err = {
        sign_up(&pool, "known@example.com", "Known", "correct-horse-battery")
            .await
            .unwrap();
        log_in(&pool, "known@example.com", "wrong-password")
            .await
            .unwrap_err()
    };
    let unknown_err = log_in(&pool, "nobody@example.com", "whatever-password")
        .await
        .unwrap_err();
    assert_eq!(
        known_err, unknown_err,
        "a wrong password and an unknown email must produce the same error"
    );
}

/// The migration path for the app's one existing production user:
/// they exist with `password_hash = NULL` (a magic-link-only account
/// predating this migration), and logging in against that must fail
/// gracefully rather than panicking or ever matching.
#[sqlx::test(migrations = "../../migrations")]
async fn log_in_against_a_null_password_hash_fails_gracefully(pool: PgPool) {
    sqlx::query("INSERT INTO users (email, name) VALUES ($1, $2)")
        .bind("legacy@example.com")
        .bind("Legacy User")
        .execute(&pool)
        .await
        .unwrap();

    let result = log_in(&pool, "legacy@example.com", "any-password-at-all").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn requesting_a_reset_for_an_unknown_email_mints_no_token_but_still_succeeds(pool: PgPool) {
    let sender = crate::email::EmailSender::Console;
    let result = request_password_reset(
        &pool,
        &sender,
        "http://localhost:3000",
        "nobody@example.com",
    )
    .await;
    assert!(result.is_ok());

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM password_reset_tokens")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn requesting_a_reset_for_a_known_email_mints_a_token(pool: PgPool) {
    sign_up(
        &pool,
        "reset@example.com",
        "Resetter",
        "correct-horse-battery",
    )
    .await
    .unwrap();

    let sender = crate::email::EmailSender::Console;
    request_password_reset(&pool, &sender, "http://localhost:3000", "Reset@Example.com")
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM password_reset_tokens")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

/// The scenario with real production stakes: a user who signed up via
/// magic link and has never had a password (`password_hash = NULL`)
/// completes a password reset, and can then log in with the new
/// password they just set.
#[sqlx::test(migrations = "../../migrations")]
async fn password_reset_migrates_a_null_password_hash_user_onto_a_real_password(pool: PgPool) {
    sqlx::query("INSERT INTO users (email, name) VALUES ($1, $2)")
        .bind("migrate@example.com")
        .bind("Migrating User")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        password_hash_for(&pool, "migrate@example.com")
            .await
            .is_none()
    );

    let sender = crate::email::EmailSender::Console;
    request_password_reset(
        &pool,
        &sender,
        "http://localhost:3000",
        "migrate@example.com",
    )
    .await
    .unwrap();
    let token = reset_token_for(&pool, "migrate@example.com").await;

    confirm_password_reset(&pool, &token, "a-brand-new-password")
        .await
        .unwrap();
    assert!(
        password_hash_for(&pool, "migrate@example.com")
            .await
            .is_some()
    );

    let session_token = log_in(&pool, "migrate@example.com", "a-brand-new-password")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "migrate@example.com");
}

#[sqlx::test(migrations = "../../migrations")]
async fn password_reset_token_cannot_be_redeemed_twice(pool: PgPool) {
    sign_up(
        &pool,
        "reuse@example.com",
        "Reuser",
        "correct-horse-battery",
    )
    .await
    .unwrap();
    let sender = crate::email::EmailSender::Console;
    request_password_reset(&pool, &sender, "http://localhost:3000", "reuse@example.com")
        .await
        .unwrap();
    let token = reset_token_for(&pool, "reuse@example.com").await;

    confirm_password_reset(&pool, &token, "first-new-password")
        .await
        .unwrap();
    let second_attempt = confirm_password_reset(&pool, &token, "second-new-password").await;
    assert!(second_attempt.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn expired_reset_token_is_rejected(pool: PgPool) {
    sign_up(
        &pool,
        "expired@example.com",
        "Expirer",
        "correct-horse-battery",
    )
    .await
    .unwrap();
    let user_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind("expired@example.com")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO password_reset_tokens (token, user_id, expires_at) \
         VALUES ($1, $2, now() - interval '1 hour')",
    )
    .bind("already-expired-token")
    .bind(user_id)
    .execute(&pool)
    .await
    .unwrap();

    let result = confirm_password_reset(&pool, "already-expired-token", "new-password-here").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn unknown_reset_token_is_rejected(pool: PgPool) {
    let result = confirm_password_reset(&pool, "never-issued", "new-password-here").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn password_reset_revokes_existing_sessions(pool: PgPool) {
    let session_token = sign_up(
        &pool,
        "revoke@example.com",
        "Revoker",
        "correct-horse-battery",
    )
    .await
    .unwrap();
    assert!(user_for_session(&pool, &session_token).await.is_some());

    let sender = crate::email::EmailSender::Console;
    request_password_reset(
        &pool,
        &sender,
        "http://localhost:3000",
        "revoke@example.com",
    )
    .await
    .unwrap();
    let token = reset_token_for(&pool, "revoke@example.com").await;
    confirm_password_reset(&pool, &token, "a-different-password")
        .await
        .unwrap();

    assert!(
        user_for_session(&pool, &session_token).await.is_none(),
        "the old session should be revoked by the reset"
    );
}

async fn invite_token_for(pool: &PgPool, email: &str) -> String {
    sqlx::query_scalar(
        "SELECT token FROM invites WHERE email = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_invite_mints_a_token_for_a_new_email(pool: PgPool) {
    let inviter = sign_up(&pool, "inviter@example.com", "Inviter", "correct-horse")
        .await
        .unwrap();
    let inviter_id = user_for_session(&pool, &inviter).await.unwrap().id;

    create_invite(&pool, inviter_id, "Friend@Example.com")
        .await
        .unwrap();

    let token = invite_token_for(&pool, "friend@example.com").await;
    assert_eq!(token.len(), 64, "generate_token() produces 32 hex bytes");
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_invite_rejects_an_email_that_already_has_an_account(pool: PgPool) {
    let inviter = sign_up(&pool, "inviter2@example.com", "Inviter", "correct-horse")
        .await
        .unwrap();
    let inviter_id = user_for_session(&pool, &inviter).await.unwrap().id;
    sign_up(&pool, "existing@example.com", "Existing", "correct-horse")
        .await
        .unwrap();

    let result = create_invite(&pool, inviter_id, "existing@example.com").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_invite_is_rejected_once_at_the_cap(pool: PgPool) {
    let mut inviter_id = Uuid::nil();
    for i in 0..MAX_USERS {
        let email = format!("capuser{i}@example.com");
        let session = sign_up(&pool, &email, "User", "correct-horse-battery")
            .await
            .unwrap_or_else(|e| panic!("user {i} should be allowed to sign up: {e}"));
        inviter_id = user_for_session(&pool, &session).await.unwrap().id;
    }

    let result = create_invite(&pool, inviter_id, "onemore@example.com").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_via_invite_creates_user_bound_to_the_invites_email(pool: PgPool) {
    let inviter = sign_up(&pool, "inviter3@example.com", "Inviter", "correct-horse")
        .await
        .unwrap();
    let inviter_id = user_for_session(&pool, &inviter).await.unwrap().id;
    create_invite(&pool, inviter_id, "newfriend@example.com")
        .await
        .unwrap();
    let token = invite_token_for(&pool, "newfriend@example.com").await;

    let session_token = sign_up_via_invite(&pool, &token, "New Friend", "correct-horse-battery")
        .await
        .unwrap();

    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "newfriend@example.com");
    assert_eq!(user.name, "New Friend");
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_via_invite_rejects_an_unknown_token(pool: PgPool) {
    let result = sign_up_via_invite(&pool, "never-issued", "Someone", "correct-horse").await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_via_invite_rejects_an_already_used_token(pool: PgPool) {
    let inviter = sign_up(&pool, "inviter4@example.com", "Inviter", "correct-horse")
        .await
        .unwrap();
    let inviter_id = user_for_session(&pool, &inviter).await.unwrap().id;
    create_invite(&pool, inviter_id, "reused@example.com")
        .await
        .unwrap();
    let token = invite_token_for(&pool, "reused@example.com").await;

    sign_up_via_invite(&pool, &token, "First", "correct-horse-battery")
        .await
        .unwrap();
    let second_attempt = sign_up_via_invite(&pool, &token, "Second", "correct-horse-battery").await;
    assert!(second_attempt.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_up_via_invite_rejects_an_expired_token(pool: PgPool) {
    let inviter = sign_up(&pool, "inviter5@example.com", "Inviter", "correct-horse")
        .await
        .unwrap();
    let inviter_id = user_for_session(&pool, &inviter).await.unwrap().id;
    sqlx::query(
        "INSERT INTO invites (token, email, invited_by, expires_at) \
         VALUES ($1, $2, $3, now() - interval '1 hour')",
    )
    .bind("already-expired-invite")
    .bind("expired-invitee@example.com")
    .bind(inviter_id)
    .execute(&pool)
    .await
    .unwrap();

    let result = sign_up_via_invite(
        &pool,
        "already-expired-invite",
        "Someone",
        "correct-horse-battery",
    )
    .await;
    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn deleted_session_no_longer_resolves_to_a_user(pool: PgPool) {
    let session_token = sign_up(
        &pool,
        "logout@example.com",
        "Loggerouter",
        "correct-horse-battery",
    )
    .await
    .unwrap();

    assert!(user_for_session(&pool, &session_token).await.is_some());
    delete_session(&pool, &session_token).await;
    assert!(user_for_session(&pool, &session_token).await.is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_name_changes_the_display_name(pool: PgPool) {
    let session_token = sign_up(&pool, "name@example.com", "Old Name", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    update_name(&pool, user.id, "New Name").await.unwrap();

    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.name, "New Name");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_name_rejects_an_empty_name(pool: PgPool) {
    let session_token = sign_up(&pool, "empty@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    assert!(update_name(&pool, user.id, "   ").await.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_email_requires_the_correct_current_password(pool: PgPool) {
    let session_token = sign_up(&pool, "old@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    let result = update_email(&pool, user.id, "wrong-password", "new@example.com").await;

    assert!(result.is_err());
    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "old@example.com", "email should be unchanged");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_email_changes_it_with_the_right_password(pool: PgPool) {
    let session_token = sign_up(&pool, "old2@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    update_email(&pool, user.id, "correct-horse", "New2@Example.com")
        .await
        .unwrap();

    let user = user_for_session(&pool, &session_token).await.unwrap();
    assert_eq!(user.email, "new2@example.com", "email should be lowercased");
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_email_rejects_a_duplicate(pool: PgPool) {
    sign_up(&pool, "taken@example.com", "First", "correct-horse")
        .await
        .unwrap();
    let session_token = sign_up(&pool, "second@example.com", "Second", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    let result = update_email(&pool, user.id, "correct-horse", "taken@example.com").await;

    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_email_fails_against_a_null_password_hash_user(pool: PgPool) {
    let user_id: Uuid =
        sqlx::query_scalar("INSERT INTO users (email, name) VALUES ($1, $2) RETURNING id")
            .bind("migrated@example.com")
            .bind("Migrating User")
            .fetch_one(&pool)
            .await
            .unwrap();

    let result = update_email(&pool, user_id, "whatever", "new@example.com").await;

    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_requires_the_correct_current_password(pool: PgPool) {
    let session_token = sign_up(&pool, "cp1@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    let result = change_password(&pool, user.id, "wrong-password", "new-password-123").await;

    assert!(result.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_allows_logging_in_with_the_new_password(pool: PgPool) {
    let session_token = sign_up(&pool, "cp2@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    change_password(&pool, user.id, "correct-horse", "new-password-123")
        .await
        .unwrap();

    assert!(
        log_in(&pool, "cp2@example.com", "correct-horse")
            .await
            .is_err()
    );
    assert!(
        log_in(&pool, "cp2@example.com", "new-password-123")
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_revokes_every_existing_session(pool: PgPool) {
    let session_token = sign_up(&pool, "cp3@example.com", "Someone", "correct-horse")
        .await
        .unwrap();
    let user = user_for_session(&pool, &session_token).await.unwrap();

    change_password(&pool, user.id, "correct-horse", "new-password-123")
        .await
        .unwrap();

    assert!(
        user_for_session(&pool, &session_token).await.is_none(),
        "the session active during the change should be revoked too"
    );
}

proptest::proptest! {
    // Argon2 is deliberately slow (that's the whole point of using
    // it for passwords) — far fewer cases than proptest's default
    // keeps this from dominating the test suite's runtime, without
    // weakening what the property itself actually checks.
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(10))]

    /// The one thing `hash_password`/`verify_password` exist for:
    /// a password must always verify successfully against a fresh
    /// hash of itself, for any password.
    #[test]
    fn hash_password_then_verify_password_always_succeeds(password in ".{1,100}") {
        let hash = hash_password(&password).unwrap();
        proptest::prop_assert!(verify_password(&password, &hash));
    }
}

proptest::proptest! {
    /// Login passes `verify_password` whatever's actually stored in
    /// the `password_hash` column — it must degrade to "doesn't
    /// verify" rather than panic on anything that isn't a
    /// well-formed Argon2 hash. No real Argon2 work happens on the
    /// parse-failure path, so this can run at the default case
    /// count cheaply.
    #[test]
    fn verify_password_never_panics_on_a_malformed_hash(password in ".*", garbage_hash in ".*") {
        let _ = verify_password(&password, &garbage_hash);
    }

    /// `validate_password` counts Unicode *characters*, not bytes —
    /// generating from a multi-byte range (Latin-1 Supplement /
    /// Extended-A, e.g. "é", "ñ") specifically exercises the case
    /// where byte length and char count diverge, which an
    /// ASCII-only input never would.
    #[test]
    fn validate_password_counts_multi_byte_characters_as_one_each(
        password in proptest::strategy::Strategy::prop_map(
            proptest::collection::vec(proptest::char::range('\u{00C0}', '\u{024F}'), 0..20),
            |chars| chars.into_iter().collect::<String>(),
        ),
    ) {
        let char_count = password.chars().count();
        proptest::prop_assert_eq!(validate_password(&password).is_ok(), char_count >= MIN_PASSWORD_LEN);
    }

    /// Anything shaped like `local@domain.tld` must be accepted —
    /// this is a shape check, not a real-deliverability check.
    #[test]
    fn validate_email_accepts_anything_shaped_like_an_email(
        local in "[a-zA-Z0-9]{1,10}",
        domain in "[a-zA-Z0-9]{1,10}",
        tld in "[a-zA-Z]{2,5}",
    ) {
        let email = format!("{local}@{domain}.{tld}");
        proptest::prop_assert!(validate_email(&email).is_ok());
    }

    /// No `@` at all must always be rejected.
    #[test]
    fn validate_email_rejects_anything_without_an_at_sign(s in "[a-zA-Z0-9]{0,20}") {
        proptest::prop_assert!(validate_email(&s).is_err());
    }

    /// An `@` with no `.` anywhere after it must always be
    /// rejected — a domain needs a TLD.
    #[test]
    fn validate_email_rejects_a_domain_with_no_dot(
        local in "[a-zA-Z0-9]{1,10}",
        domain in "[a-zA-Z0-9]{1,10}",
    ) {
        let email = format!("{local}@{domain}");
        proptest::prop_assert!(validate_email(&email).is_err());
    }
}
