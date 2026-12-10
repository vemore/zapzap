//! API Integration Tests for ZapZap Backend
//!
//! Tests the HTTP API endpoints to ensure they match the JS backend behavior exactly.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::{Service, ServiceExt};

use zapzap_backend::api;
use zapzap_backend::infrastructure::app_state::AppState;

/// Helper to create a test application
async fn create_test_app() -> Router {
    create_test_app_with_state().await.0
}

/// The test application and its state, for tests that set up a game state or read events
async fn create_test_app_with_state() -> (Router, Arc<AppState>) {
    // Set test environment
    std::env::set_var("DATABASE_URL", "sqlite::memory:");
    std::env::set_var("JWT_SECRET", "test-secret-key");
    // Bots pause 200 ms between actions, not production's seconds
    std::env::set_var("BOT_ACTION_DELAY_MS", "200");

    let state = AppState::new().await.expect("Failed to create app state");
    let state = Arc::new(state);

    // The application main.rs serves, fallbacks and root routes included
    let app = api::build_app(state.clone());
    (app, state)
}

/// Helper to send a raw request: any method, raw body, optional content type and token
async fn send_raw(
    app: &mut Router,
    method: &str,
    path: &str,
    body: &str,
    content_type: Option<&str>,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(ct) = content_type {
        builder = builder.header("Content-Type", ct);
    }
    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {}", token));
    }
    let request = builder.body(Body::from(body.to_string())).unwrap();

    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();

    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);

    (status, json)
}

/// Helper to make a POST request with JSON body
async fn post_json(app: &mut Router, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_string(&body).unwrap()))
        .unwrap();

    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();

    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);

    (status, json)
}

/// Helper to make a POST request with auth header
async fn post_json_auth(
    app: &mut Router,
    path: &str,
    body: Value,
    token: &str,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", token))
        .body(Body::from(serde_json::to_string(&body).unwrap()))
        .unwrap();

    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();

    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);

    (status, json)
}

/// Helper to make a GET request with auth header
async fn get_auth(app: &mut Router, path: &str, token: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header("Authorization", format!("Bearer {}", token))
        .body(Body::empty())
        .unwrap();

    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();

    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);

    (status, json)
}

// ============================================================================
// Auth Tests
// ============================================================================

#[tokio::test]
async fn test_register_missing_credentials() {
    let mut app = create_test_app().await;

    // Test with empty body
    let (status, body) = post_json(&mut app, "/api/auth/register", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "MISSING_CREDENTIALS");
    assert_eq!(body["error"], "Username and password are required");

    // Test with only username
    let (status, body) =
        post_json(&mut app, "/api/auth/register", json!({"username": "test"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "MISSING_CREDENTIALS");

    // Test with only password
    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({"password": "test123"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "MISSING_CREDENTIALS");
}

#[tokio::test]
async fn test_register_success() {
    let mut app = create_test_app().await;

    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "testuser",
            "password": "password123"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["success"], true);
    assert!(body["user"]["id"].is_string());
    assert_eq!(body["user"]["username"], "testuser");
    assert!(
        body["user"]["createdAt"].is_i64(),
        "Unix seconds as Node: {body}"
    );
    assert!(body["token"].is_string());
}

#[tokio::test]
async fn test_register_duplicate_username() {
    let mut app = create_test_app().await;

    // First registration
    let (status, _) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "duplicate",
            "password": "password123"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Second registration with same username
    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "duplicate",
            "password": "password456"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "USERNAME_EXISTS");
    assert_eq!(body["error"], "Username already exists");
}

#[tokio::test]
async fn test_login_missing_credentials() {
    let mut app = create_test_app().await;

    let (status, body) = post_json(&mut app, "/api/auth/login", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "MISSING_CREDENTIALS");
    assert_eq!(body["error"], "Username and password are required");
}

#[tokio::test]
async fn test_login_invalid_credentials() {
    let mut app = create_test_app().await;

    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({
            "username": "nonexistent",
            "password": "wrongpassword"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "INVALID_CREDENTIALS");
    assert_eq!(body["error"], "Invalid username or password");
}

#[tokio::test]
async fn test_login_success() {
    let mut app = create_test_app().await;

    // First register
    let (_, _) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "logintest",
            "password": "password123"
        }),
    )
    .await;

    // Then login
    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({
            "username": "logintest",
            "password": "password123"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
    assert!(body["user"]["id"].is_string());
    assert_eq!(body["user"]["username"], "logintest");
    assert!(body["user"]["isAdmin"].is_boolean());
    assert!(body["token"].is_string());
}

/// The stored password hash of `username`
async fn stored_hash(state: &AppState, username: &str) -> String {
    state
        .user_repo
        .find_by_username(username)
        .await
        .unwrap()
        .expect("user saved")
        .password_hash
        .expect("password user")
}

#[tokio::test]
async fn test_register_stores_node_compatible_bcrypt() {
    use zapzap_backend::infrastructure::auth::PasswordService;
    let (mut app, state) = create_test_app_with_state().await;

    register(&mut app, "bcryptreg").await;

    // Node verifies with bcryptjs only: the hash must be bcrypt at Node's cost
    let hash = stored_hash(&state, "bcryptreg").await;
    assert!(
        hash.starts_with("$2b$10$"),
        "not a Node bcrypt hash: {hash}"
    );
    assert!(PasswordService::verify("password123", &hash).unwrap());
}

#[tokio::test]
async fn test_login_leaves_the_bcrypt_hash_unchanged() {
    let (mut app, state) = create_test_app_with_state().await;

    // A user as Node wrote it: a bcryptjs 2.x `$2a$` hash of "demo123"
    let node_hash = bcrypt::hash("demo123", 10)
        .unwrap()
        .replacen("$2b$", "$2a$", 1);
    let user = User::new_human(
        uuid::Uuid::new_v4().to_string(),
        "nodeuser".to_string(),
        node_hash.clone(),
    );
    state.user_repo.save(&user).await.unwrap();

    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": "nodeuser", "password": "demo123"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");

    assert_eq!(stored_hash(&state, "nodeuser").await, node_hash);
}

#[tokio::test]
async fn test_login_with_an_unreadable_hash_is_401() {
    let (mut app, state) = create_test_app_with_state().await;

    // An unknown format, and a bcrypt prefix over a truncated hash
    for (username, hash) in [("badhash1", "not-a-hash"), ("badhash2", "$2b$10$short")] {
        let user = User::new_human(
            uuid::Uuid::new_v4().to_string(),
            username.to_string(),
            hash.to_string(),
        );
        state.user_repo.save(&user).await.unwrap();

        let (status, body) = post_json(
            &mut app,
            "/api/auth/login",
            json!({"username": username, "password": "demo123"}),
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED, "{username}: {body}");
        assert_eq!(body["code"], "INVALID_CREDENTIALS");
    }
}

// ============================================================================
// Party Tests
// ============================================================================

#[tokio::test]
async fn test_create_party_requires_auth() {
    let mut app = create_test_app().await;

    let (status, _) = post_json(
        &mut app,
        "/api/party",
        json!({
            "name": "Test Party"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_create_party_missing_name() {
    let mut app = create_test_app().await;

    // Register and get token
    let (_, register_resp) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "partytest",
            "password": "password123"
        }),
    )
    .await;
    let token = register_resp["token"].as_str().unwrap();

    // Try to create party without name
    let (status, body) = post_json_auth(&mut app, "/api/party", json!({}), token).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "MISSING_PARTY_NAME");
}

#[tokio::test]
async fn test_create_party_success() {
    let mut app = create_test_app().await;

    // Register and get token
    let (_, register_resp) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "partycreator",
            "password": "password123"
        }),
    )
    .await;
    let token = register_resp["token"].as_str().unwrap();
    let user_id = register_resp["user"]["id"].as_str().unwrap();

    // Create party
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({
            "name": "My Test Party",
            "visibility": "public",
            "settings": {
                "playerCount": 4,
                "allowSpectators": true,
                "turnTimeLimit": 60
            }
        }),
        token,
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["success"], true);
    assert!(body["party"]["id"].is_string());
    assert_eq!(body["party"]["name"], "My Test Party");
    assert_eq!(body["party"]["ownerId"], user_id);
    assert!(body["party"]["inviteCode"].is_string());
    assert_eq!(body["party"]["visibility"], "public");
    assert_eq!(body["party"]["status"], "waiting");
    // The settings keys, and only them
    assert_eq!(
        body["party"]["settings"],
        json!({"playerCount": 4, "allowSpectators": true, "turnTimeLimit": 60})
    );
    assert!(
        body["party"]["createdAt"].is_i64(),
        "Unix seconds as Node: {body}"
    );
    assert!(body["botsJoined"].is_number());
}

#[tokio::test]
async fn test_list_parties() {
    let mut app = create_test_app().await;

    // Register and get token
    let (_, register_resp) = post_json(
        &mut app,
        "/api/auth/register",
        json!({
            "username": "listtest",
            "password": "password123"
        }),
    )
    .await;
    let token = register_resp["token"].as_str().unwrap();

    // Create a party
    let (_, _) = post_json_auth(
        &mut app,
        "/api/party",
        json!({
            "name": "List Test Party"
        }),
        token,
    )
    .await;

    // List parties
    let (status, body) = get_auth(&mut app, "/api/party", token).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
    assert!(body["parties"].is_array());
    assert!(body["total"].is_number());
    assert!(body["limit"].is_number());
    assert!(body["offset"].is_number());
}

// ============================================================================
// Shared setup for the error-contract tests
// ============================================================================

use zapzap_backend::domain::entities::{BotDifficulty, User, DELETED_USER_ID_PREFIX};
use zapzap_backend::domain::repositories::{PartyRepository, UserRepository};
use zapzap_backend::domain::value_objects::GameAction;

/// Register a user; returns (token, user id)
async fn register(app: &mut Router, username: &str) -> (String, String) {
    let (status, body) = post_json(
        app,
        "/api/auth/register",
        json!({"username": username, "password": "password123"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register {username}: {body}");
    (
        body["token"].as_str().unwrap().to_string(),
        body["user"]["id"].as_str().unwrap().to_string(),
    )
}

/// Create a public party owned by `token`; returns its id
async fn create_party(app: &mut Router, token: &str, name: &str) -> String {
    let (status, body) = post_json_auth(app, "/api/party", json!({"name": name}), token).await;
    assert_eq!(status, StatusCode::CREATED, "create party: {body}");
    body["party"]["id"].as_str().unwrap().to_string()
}

/// Create a public party of `seats` (settings.playerCount) owned by `token`; returns its id
async fn create_party_with_seats(app: &mut Router, token: &str, name: &str, seats: u8) -> String {
    let (status, body) = post_json_auth(
        app,
        "/api/party",
        json!({"name": name, "settings": {"playerCount": seats}}),
        token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create party: {body}");
    body["party"]["id"].as_str().unwrap().to_string()
}

/// Save a bot user straight into the repository; returns its id
async fn create_bot(state: &AppState, username: &str) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    let bot = User::new_bot(id.clone(), username.to_string(), BotDifficulty::Easy);
    state.user_repo.save(&bot).await.unwrap();
    id
}

/// Three humans in a started party; returns (party id, tokens by player index)
async fn started_party(app: &mut Router, prefix: &str) -> (String, Vec<String>) {
    let (owner, _) = register(app, &format!("{prefix}_a")).await;
    let (second, _) = register(app, &format!("{prefix}_b")).await;
    let (third, _) = register(app, &format!("{prefix}_c")).await;
    let party_id = create_party(app, &owner, &format!("{prefix} party")).await;
    for token in [&second, &third] {
        let (status, body) = post_json_auth(
            app,
            &format!("/api/party/{party_id}/join"),
            json!({}),
            token,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "join: {body}");
    }
    let (status, body) = post_json_auth(
        app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    (party_id, vec![owner, second, third])
}

/// Replace the stored game state: hands, scores, current turn and action
async fn set_game_state(
    state: &AppState,
    party_id: &str,
    hands: &[&[u8]],
    scores: &[u16],
    turn: u8,
    action: GameAction,
) {
    let mut gs = state
        .party_repo
        .get_game_state(party_id)
        .await
        .unwrap()
        .expect("game state");
    for (i, hand) in hands.iter().enumerate() {
        gs.hands[i] = smallvec::SmallVec::from_slice(hand);
    }
    for (i, score) in scores.iter().enumerate() {
        gs.scores[i] = *score;
    }
    gs.current_turn = turn;
    gs.current_action = action;
    state
        .party_repo
        .save_game_state(party_id, &gs)
        .await
        .unwrap();
}

/// Replace the played pile; `empty_deck` also empties the deck and the discard pile
async fn set_piles(state: &AppState, party_id: &str, played: &[u8], empty_deck: bool) {
    let mut gs = state
        .party_repo
        .get_game_state(party_id)
        .await
        .unwrap()
        .expect("game state");
    gs.last_cards_played = smallvec::SmallVec::from_slice(played);
    if empty_deck {
        gs.deck.clear();
        gs.discard_pile.clear();
    }
    state
        .party_repo
        .save_game_state(party_id, &gs)
        .await
        .unwrap();
}

/// Assert a Node-shaped error: the status, the code, a string `error`
fn assert_error(status: StatusCode, body: &Value, want_status: StatusCode, want_code: &str) {
    assert_eq!(status, want_status, "body: {body}");
    assert_eq!(body["code"], want_code, "body: {body}");
    assert!(body["error"].is_string(), "body: {body}");
}

// ============================================================================
// Party route family: client errors answer Node's status and code, never 500
// ============================================================================

#[tokio::test]
async fn test_join_party_errors() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "join_owner").await;
    let (other, _) = register(&mut app, "join_other").await;
    let party_id = create_party(&mut app, &owner, "Join errors").await;

    let (status, body) = post_json_auth(&mut app, "/api/party/nope/join", json!({}), &other).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    // The owner is already seated: 409, not the 500 of the old message matching
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &owner,
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "ALREADY_IN_PARTY");

    // A second human still joins: the errors above left the party intact
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &other,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
}

#[tokio::test]
async fn test_join_started_party_is_409() {
    let mut app = create_test_app().await;
    let (party_id, _) = started_party(&mut app, "late").await;
    let (late, _) = register(&mut app, "late_d").await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &late,
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_STARTED");
}

#[tokio::test]
async fn test_join_full_party_is_409() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "full_owner").await;
    let (late, _) = register(&mut app, "full_late").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Full party", 8).await;
    for i in 0..7 {
        let bot_id = create_bot(&state, &format!("full_bot_{i}")).await;
        let (status, body) = post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/bots"),
            json!({"botId": bot_id}),
            &owner,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "add bot {i}: {body}");
    }

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &late,
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
}

#[tokio::test]
async fn test_leave_party_errors() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "leave_owner").await;
    let (outsider, _) = register(&mut app, "leave_outsider").await;
    let party_id = create_party(&mut app, &owner, "Leave errors").await;

    let (status, body) = post_json_auth(&mut app, "/api/party/nope/leave", json!({}), &owner).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    // Not a member: 403 NOT_IN_PARTY, not the 500 of the old exact-message match
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/leave"),
        json!({}),
        &outsider,
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_IN_PARTY");

    // During a game: 409 (Node answers 500 here)
    let (started_id, tokens) = started_party(&mut app, "leave_game").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{started_id}/leave"),
        json!({}),
        &tokens[1],
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_PLAYING");
}

#[tokio::test]
async fn test_start_party_errors() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "start_owner").await;
    let (member, _) = register(&mut app, "start_member").await;
    let party_id = create_party(&mut app, &owner, "Start errors").await;
    post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &member,
    )
    .await;

    let (status, body) = post_json_auth(&mut app, "/api/party/nope/start", json!({}), &owner).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &member,
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_OWNER");

    // Two players: 400 (Node answers 500 here)
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &owner,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "NOT_ENOUGH_PLAYERS");

    let (started_id, tokens) = started_party(&mut app, "restart").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{started_id}/start"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_ALREADY_PLAYING");
}

#[tokio::test]
async fn test_delete_party_errors() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "del_owner").await;
    let (member, _) = register(&mut app, "del_member").await;
    let party_id = create_party(&mut app, &owner, "Delete errors").await;
    post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &member,
    )
    .await;

    let (status, body) = send_raw(
        &mut app,
        "DELETE",
        "/api/party/nope",
        "",
        None,
        Some(&owner),
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    let (status, body) = send_raw(
        &mut app,
        "DELETE",
        &format!("/api/party/{party_id}"),
        "",
        None,
        Some(&member),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_AUTHORIZED");

    // During a game: 409, not the 500 of the old "active game" match
    let (started_id, tokens) = started_party(&mut app, "del_game").await;
    let (status, body) = send_raw(
        &mut app,
        "DELETE",
        &format!("/api/party/{started_id}"),
        "",
        None,
        Some(&tokens[0]),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_PLAYING");
}

#[tokio::test]
async fn test_get_party_details_not_found() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "details_user").await;

    let (status, body) = get_auth(&mut app, "/api/party/nope", &token).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");
}

#[tokio::test]
async fn test_create_party_unreadable_body_is_400_json() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "body_creator").await;

    // Malformed JSON: 400 with a JSON body, not axum's 422 plain text
    let (status, body) = send_raw(
        &mut app,
        "POST",
        "/api/party",
        "{\"name\": ",
        Some("application/json"),
        Some(&token),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");

    // A mistyped field
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Typed", "settings": {"playerCount": "five"}}),
        &token,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");

    // No JSON content type reads as an empty body, as on Express: the name is missing
    let (status, body) = send_raw(
        &mut app,
        "POST",
        "/api/party",
        "name=Plain",
        Some("text/plain"),
        Some(&token),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "MISSING_PARTY_NAME");
}

// ============================================================================
// partyCreated event, isMyTurn, adding a bot
// ============================================================================

#[tokio::test]
async fn test_create_party_emits_party_created() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, user_id) = register(&mut app, "event_creator").await;
    let mut receiver = state.event_sender.new_receiver();

    let party_id = create_party(&mut app, &token, "Evented party").await;

    let mut created = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        if event.action.as_deref() == Some("partyCreated") {
            created.push(event);
        }
    }
    assert_eq!(created.len(), 1, "one partyCreated event");
    let event = serde_json::to_value(&created[0]).unwrap();
    assert_eq!(event["type"], "partyUpdate");
    assert_eq!(event["partyId"], party_id);
    assert_eq!(event["userId"], user_id);
    assert_eq!(event["action"], "partyCreated");
}

#[tokio::test]
async fn test_list_parties_is_my_turn() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "turn").await;
    let (outsider, _) = register(&mut app, "turn_outsider").await;
    let waiting_id = create_party(&mut app, &tokens[0], "Turn waiting").await;

    set_game_state(&state, &party_id, &[], &[], 1, GameAction::Play).await;

    let is_my_turn = |body: &Value, id: &str| {
        body["parties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .map(|p| p["isMyTurn"].clone())
            .unwrap_or(Value::Null)
    };
    for (index, token) in tokens.iter().enumerate() {
        let (status, body) = get_auth(&mut app, "/api/party", token).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            is_my_turn(&body, &party_id),
            json!(index == 1),
            "player {index}"
        );
        assert_eq!(is_my_turn(&body, &waiting_id), json!(false));
    }
    let (_, body) = get_auth(&mut app, "/api/party", &outsider).await;
    assert_eq!(is_my_turn(&body, &party_id), json!(false), "non-member");

    // A finished round is nobody's turn
    set_game_state(&state, &party_id, &[], &[], 1, GameAction::Finished).await;
    let (_, body) = get_auth(&mut app, "/api/party", &tokens[1]).await;
    assert_eq!(is_my_turn(&body, &party_id), json!(false), "finished round");
}

#[tokio::test]
async fn test_add_bot_to_waiting_party() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "bot_owner").await;
    let party_id = create_party(&mut app, &owner, "Bot seats").await;
    let bot_id = create_bot(&state, "seat_bot").await;
    let mut receiver = state.event_sender.new_receiver();

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/bots"),
        json!({"botId": bot_id}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body: {body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["playerIndex"], 1);
    assert_eq!(body["bot"]["id"], bot_id);
    assert_eq!(body["bot"]["botDifficulty"], "easy");

    let event = receiver.try_recv().expect("playerJoined event");
    assert_eq!(event.action.as_deref(), Some("playerJoined"));
    assert_eq!(event.party_id.as_deref(), Some(party_id.as_str()));
    assert_eq!(event.user_id.as_deref(), Some(bot_id.as_str()));

    let (_, details) = get_auth(&mut app, &format!("/api/party/{party_id}"), &owner).await;
    assert_eq!(details["players"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn test_add_bot_errors() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "bote_owner").await;
    let (member, member_id) = register(&mut app, "bote_member").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Bot errors", 8).await;
    post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &member,
    )
    .await;
    let bot_id = create_bot(&state, "bote_bot").await;
    let path = format!("/api/party/{party_id}/bots");

    let (status, body) = post_json_auth(&mut app, &path, json!({}), &owner).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "MISSING_BOT_ID");

    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": 7}), &owner).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "MISSING_BOT_ID");

    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": bot_id}), &member).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_OWNER");

    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": "nobody"}), &owner).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "BOT_NOT_FOUND");

    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": member_id}), &owner).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "NOT_A_BOT");

    let (status, _) = post_json_auth(&mut app, &path, json!({"botId": bot_id}), &owner).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": bot_id}), &owner).await;
    assert_error(status, &body, StatusCode::CONFLICT, "ALREADY_IN_PARTY");

    let (status, body) = post_json_auth(
        &mut app,
        "/api/party/nope/bots",
        json!({"botId": bot_id}),
        &owner,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    // A full party: 5 more bots make 8 players
    for i in 0..5 {
        let id = create_bot(&state, &format!("bote_fill_{i}")).await;
        let (status, _) = post_json_auth(&mut app, &path, json!({"botId": id}), &owner).await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let extra = create_bot(&state, "bote_extra").await;
    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": extra}), &owner).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");

    // A started party
    let (started_id, tokens) = started_party(&mut app, "bote_started").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{started_id}/bots"),
        json!({"botId": extra}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_STARTED");
}

// ============================================================================
// Game route family: client errors answer Node's status and code, never 500
// ============================================================================

#[tokio::test]
async fn test_game_actions_on_missing_or_waiting_party() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "gw_owner").await;
    let party_id = create_party(&mut app, &owner, "Waiting game").await;

    let actions = [
        ("selectHandSize", json!({"handSize": 5})),
        ("play", json!({"cardIds": [1]})),
        ("draw", json!({"source": "deck"})),
        ("zapzap", json!({})),
        ("nextRound", json!({})),
    ];
    for (action, body) in &actions {
        let (status, resp) = post_json_auth(
            &mut app,
            &format!("/api/game/nope/{action}"),
            body.clone(),
            &owner,
        )
        .await;
        assert_error(status, &resp, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

        // Node answers 500 for these on a party that is not playing, except nextRound
        let (status, resp) = post_json_auth(
            &mut app,
            &format!("/api/game/{party_id}/{action}"),
            body.clone(),
            &owner,
        )
        .await;
        assert_error(
            status,
            &resp,
            StatusCode::BAD_REQUEST,
            "INVALID_PARTY_STATE",
        );
    }

    let (status, body) = get_auth(&mut app, "/api/game/nope/state", &owner).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");
}

#[tokio::test]
async fn test_game_action_errors() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "ga").await;
    let (outsider, _) = register(&mut app, "ga_outsider").await;
    let path = |action: &str| format!("/api/game/{party_id}/{action}");

    // Not a member: 403 NOT_IN_PARTY on every action (was 500)
    for (action, body) in [
        ("selectHandSize", json!({"handSize": 5})),
        ("play", json!({"cardIds": [1]})),
        ("draw", json!({"source": "deck"})),
        ("zapzap", json!({})),
    ] {
        let (status, resp) = post_json_auth(&mut app, &path(action), body, &outsider).await;
        assert_error(status, &resp, StatusCode::FORBIDDEN, "NOT_IN_PARTY");
    }

    // Hand size phase, player 0's turn
    set_game_state(&state, &party_id, &[], &[], 0, GameAction::SelectHandSize).await;
    let (status, body) = post_json_auth(
        &mut app,
        &path("selectHandSize"),
        json!({"handSize": 5}),
        &tokens[1],
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_YOUR_TURN");
    let (status, body) = post_json_auth(
        &mut app,
        &path("selectHandSize"),
        json!({"handSize": 3}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "INVALID_HAND_SIZE");
    let (status, body) =
        post_json_auth(&mut app, &path("play"), json!({"cardIds": [1]}), &tokens[0]).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "INVALID_ACTION_STATE",
    );
    let (status, body) = post_json_auth(&mut app, &path("nextRound"), json!({}), &tokens[0]).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "ROUND_NOT_FINISHED");

    // Play phase, player 0 holds A♠ 2♠ 3♠ K♠ (1 + 2 + 3 + 13 points)
    let hands: [&[u8]; 3] = [&[0, 1, 2, 12], &[13, 14, 15], &[26, 27, 28]];
    set_game_state(&state, &party_id, &hands, &[], 0, GameAction::Play).await;
    let (status, body) =
        post_json_auth(&mut app, &path("play"), json!({"cardIds": [1]}), &tokens[2]).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_YOUR_TURN");
    let (status, body) = post_json_auth(
        &mut app,
        &path("play"),
        json!({"cardIds": [40]}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "INVALID_CARDS");
    let (status, body) = post_json_auth(
        &mut app,
        &path("play"),
        json!({"cardIds": [0, 12]}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "INVALID_PLAY");
    let (status, body) =
        post_json_auth(&mut app, &path("play"), json!({"cardIds": []}), &tokens[0]).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "MISSING_CARDS");
    let (status, body) = post_json_auth(
        &mut app,
        &path("draw"),
        json!({"source": "deck"}),
        &tokens[0],
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "INVALID_ACTION_STATE",
    );
    let (status, body) = post_json_auth(
        &mut app,
        &path("draw"),
        json!({"source": "hand"}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "INVALID_SOURCE");
    let (status, body) = post_json_auth(&mut app, &path("zapzap"), json!({}), &tokens[0]).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "HAND_TOO_HIGH");

    // Draw phase, one played card (5♠) on the pile
    set_game_state(&state, &party_id, &hands, &[], 0, GameAction::Draw).await;
    set_piles(&state, &party_id, &[4], false).await;
    let (status, body) = post_json_auth(
        &mut app,
        &path("draw"),
        json!({"source": "played", "cardId": 51}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "CARD_NOT_AVAILABLE");

    // No played card left, then no deck nor discard to reshuffle
    set_piles(&state, &party_id, &[], true).await;
    let (status, body) = post_json_auth(
        &mut app,
        &path("draw"),
        json!({"source": "played"}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "NO_CARDS_AVAILABLE");
    let (status, body) = post_json_auth(
        &mut app,
        &path("draw"),
        json!({"source": "deck"}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "DECK_EMPTY");
    let (status, body) = post_json_auth(&mut app, &path("zapzap"), json!({}), &tokens[0]).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "INVALID_ACTION_STATE",
    );
}

#[tokio::test]
async fn test_game_bodies_missing_field_are_400_json() {
    let mut app = create_test_app().await;
    let (party_id, tokens) = started_party(&mut app, "gb").await;
    let token = Some(tokens[0].as_str());
    let path = |action: &str| format!("/api/game/{party_id}/{action}");
    let json_ct = Some("application/json");

    let cases = [
        ("play", "{}", "MISSING_CARDS"),
        ("play", "{\"cardIds\": \"1\"}", "MISSING_CARDS"),
        ("play", "{\"cardIds\": [", "MISSING_CARDS"),
        ("draw", "{}", "INVALID_SOURCE"),
        ("draw", "{\"source\": 3}", "INVALID_SOURCE"),
        ("draw", "not json", "INVALID_SOURCE"),
        ("selectHandSize", "{}", "INVALID_HAND_SIZE"),
        (
            "selectHandSize",
            "{\"handSize\": \"5\"}",
            "INVALID_HAND_SIZE",
        ),
        ("selectHandSize", "{\"handSize\": 5.5}", "INVALID_HAND_SIZE"),
    ];
    for (action, raw, code) in cases {
        let (status, body) = send_raw(&mut app, "POST", &path(action), raw, json_ct, token).await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, code);
    }

    // No JSON content type: read as `{}`, which misses the field
    let (status, body) = send_raw(&mut app, "POST", &path("play"), "", None, token).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "MISSING_CARDS");
}

// ============================================================================
// zapzap response: `scores` are running totals, round points under `roundScores`
// ============================================================================

#[tokio::test]
async fn test_zapzap_scores_are_running_totals() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "zz").await;

    // Player 0: A♠ 2♠ = 3 points; players 1 and 2: A 2 3 = 6 points each
    let hands: [&[u8]; 3] = [&[0, 1], &[13, 14, 15], &[26, 27, 28]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 20, 30],
        0,
        GameAction::Play,
    )
    .await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/zapzap"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["zapzapSuccess"], true);
    assert_eq!(body["counteracted"], false);
    assert_eq!(body["counteractedBy"], Value::Null);
    assert_eq!(body["scores"], json!({"0": 10, "1": 26, "2": 36}));
    assert_eq!(body["roundScores"], json!({"0": 0, "1": 6, "2": 6}));
    assert_eq!(body["handPoints"], json!({"0": 3, "1": 6, "2": 6}));
    assert_eq!(body["callerPoints"], 3);
    assert!(body.get("gameFinished").is_none());

    // The totals match what /state reports
    let (_, state_body) =
        get_auth(&mut app, &format!("/api/game/{party_id}/state"), &tokens[0]).await;
    assert_eq!(state_body["gameState"]["scores"], body["scores"]);
    assert_eq!(state_body["gameState"]["roundScores"], body["roundScores"]);
}

#[tokio::test]
async fn test_zapzap_counteracted_scores() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "zc").await;

    // Player 1 ties the caller at 3 points: counteracted, caller gets 3 + (3 - 1) × 5
    let hands: [&[u8]; 3] = [&[0, 1], &[13, 14], &[26, 27, 28]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 20, 30],
        0,
        GameAction::Play,
    )
    .await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/zapzap"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["zapzapSuccess"], false);
    assert_eq!(body["counteracted"], true);
    assert_eq!(body["counteractedBy"], 1);
    assert_eq!(body["roundScores"], json!({"0": 13, "1": 0, "2": 6}));
    assert_eq!(body["scores"], json!({"0": 23, "1": 20, "2": 36}));
}

// ============================================================================
// Review follow-ups: private parties, finished parties, seats, body limits
// ============================================================================

/// Mark a party finished, as the last zapzap of a game does
async fn finish_party(state: &AppState, party_id: &str) {
    let mut party = state
        .party_repo
        .find_by_id(party_id)
        .await
        .unwrap()
        .expect("party");
    party.finish();
    state.party_repo.save(&party).await.unwrap();
}

#[tokio::test]
async fn test_create_private_party_emits_no_event() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, _) = register(&mut app, "private_creator").await;
    let mut receiver = state.event_sender.new_receiver();

    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Hidden party", "visibility": "private"}),
        &token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body: {body}");

    while let Ok(event) = receiver.try_recv() {
        assert_ne!(
            event.action.as_deref(),
            Some("partyCreated"),
            "a private party is not announced"
        );
    }
}

#[tokio::test]
async fn test_leave_finished_party_is_200() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "leave_fin").await;
    finish_party(&state, &party_id).await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/leave"),
        json!({}),
        &tokens[1],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["success"], true);
}

#[tokio::test]
async fn test_start_finished_party_is_409() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "start_fin").await;
    finish_party(&state, &party_id).await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_ALREADY_PLAYING");
    assert_eq!(body["error"], "Party has finished");
}

/// The seats of a party, from its details
async fn seats(app: &mut Router, party_id: &str, token: &str) -> Vec<u64> {
    let (_, details) = get_auth(app, &format!("/api/party/{party_id}"), token).await;
    let mut seats: Vec<u64> = details["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["playerIndex"].as_u64().unwrap())
        .collect();
    seats.sort();
    seats
}

#[tokio::test]
async fn test_join_after_leave_takes_the_free_seat() {
    let mut app = create_test_app().await;
    let (a, _) = register(&mut app, "seat_a").await;
    let (b, _) = register(&mut app, "seat_b").await;
    let (c, _) = register(&mut app, "seat_c").await;
    let (d, _) = register(&mut app, "seat_d").await;
    let party_id = create_party(&mut app, &a, "Seats").await;
    let path = |action: &str| format!("/api/party/{party_id}/{action}");

    for token in [&b, &c] {
        let (status, _) = post_json_auth(&mut app, &path("join"), json!({}), token).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = post_json_auth(&mut app, &path("leave"), json!({}), &b).await;
    assert_eq!(status, StatusCode::OK);

    // Seats 0 and 2 are held: `players.len()` = 2 would collide, the free seat is 1
    let (status, body) = post_json_auth(&mut app, &path("join"), json!({}), &d).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(body["playerIndex"], 1);
    assert_eq!(seats(&mut app, &party_id, &a).await, vec![0, 1, 2]);

    let (status, body) = post_json_auth(&mut app, &path("start"), json!({}), &a).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    for token in [&a, &c, &d] {
        let (status, body) =
            get_auth(&mut app, &format!("/api/game/{party_id}/state"), token).await;
        assert_eq!(status, StatusCode::OK, "body: {body}");
        assert!(!body["gameState"]["playerHand"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn test_start_renumbers_seats_left_with_a_gap() {
    let mut app = create_test_app().await;
    let (a, _) = register(&mut app, "gap_a").await;
    let (b, _) = register(&mut app, "gap_b").await;
    let (c, _) = register(&mut app, "gap_c").await;
    let (d, _) = register(&mut app, "gap_d").await;
    let party_id = create_party(&mut app, &a, "Gap").await;
    let path = |action: &str| format!("/api/party/{party_id}/{action}");
    for token in [&b, &c, &d] {
        post_json_auth(&mut app, &path("join"), json!({}), token).await;
    }
    post_json_auth(&mut app, &path("leave"), json!({}), &b).await;
    assert_eq!(seats(&mut app, &party_id, &a).await, vec![0, 2, 3]);

    // The game state knows seats 0..n-1 only: start closes the gap
    let (status, body) = post_json_auth(&mut app, &path("start"), json!({}), &a).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert_eq!(seats(&mut app, &party_id, &a).await, vec![0, 1, 2]);
    for token in [&a, &c, &d] {
        let (status, body) =
            get_auth(&mut app, &format!("/api/game/{party_id}/state"), token).await;
        assert_eq!(status, StatusCode::OK, "body: {body}");
        assert!(!body["gameState"]["playerHand"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn test_add_party_player_twice_is_already_exists() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, user_id) = register(&mut app, "twice_owner").await;
    let party_id = create_party(&mut app, &token, "Twice").await;

    // A second seat for the same user: what a concurrent join or add-bot runs into
    let err = state
        .party_repo
        .add_party_player(&party_id, &user_id, 5)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            zapzap_backend::domain::repositories::RepositoryError::AlreadyExists(_)
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn test_play_card_ids_out_of_range_are_invalid_cards() {
    let mut app = create_test_app().await;
    let (party_id, tokens) = started_party(&mut app, "range").await;
    let path = format!("/api/game/{party_id}/play");

    for ids in [json!([300]), json!([-1]), json!(["a"]), json!([1, 999])] {
        let (status, body) =
            post_json_auth(&mut app, &path, json!({ "cardIds": ids }), &tokens[0]).await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "INVALID_CARDS");
    }
    // Missing or not an array stays the route's missing-field code
    for body in [json!({}), json!({"cardIds": null}), json!({"cardIds": 3})] {
        let (status, resp) = post_json_auth(&mut app, &path, body, &tokens[0]).await;
        assert_error(status, &resp, StatusCode::BAD_REQUEST, "MISSING_CARDS");
    }
}

#[tokio::test]
async fn test_body_too_large_is_413() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "big_body").await;

    // Past axum's 2 MB default body limit
    let big = format!("{{\"name\": \"{}\"}}", "x".repeat(3 * 1024 * 1024));
    let (status, body) = send_raw(
        &mut app,
        "POST",
        "/api/party",
        &big,
        Some("application/json"),
        Some(&token),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::PAYLOAD_TOO_LARGE,
        "PAYLOAD_TOO_LARGE",
    );
}

// ============================================================================
// Security: JWT secret, authorization, SSE filtering
// ============================================================================

/// Create a party owned by the token's user; returns its id and invite code.
async fn create_party_visible(app: &mut Router, token: &str, visibility: &str) -> (String, String) {
    let (status, body) = post_json_auth(
        app,
        "/api/party",
        json!({ "name": "Table", "visibility": visibility }),
        token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create party: {body}");
    (
        body["party"]["id"].as_str().unwrap().to_string(),
        body["party"]["inviteCode"].as_str().unwrap().to_string(),
    )
}

/// A request without any Authorization header.
async fn request_no_auth(app: &mut Router, method: &str, path: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .unwrap();
    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();
    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&body_bytes).unwrap_or(Value::Null),
    )
}

/// Run the server binary with `jwt_secret` (None: unset) and return its exit status and
/// stderr; a server still running after 20 s is killed and reported as such.
fn run_server_binary(jwt_secret: Option<&str>) -> (Option<std::process::ExitStatus>, String) {
    use std::io::Read;
    use std::process::{Command, Stdio};

    // An empty working directory with no .env in it or above it (dotenvy looks upwards)
    let dir = std::env::temp_dir().join(format!(
        "zapzap-jwt-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_zapzap-backend"));
    cmd.current_dir(&dir)
        .env_clear()
        .env("DATABASE_URL", "sqlite::memory:")
        .env("PORT", "0")
        .env("RUST_LOG", "off")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(secret) = jwt_secret {
        cmd.env("JWT_SECRET", secret);
    }
    let mut child = cmd.spawn().expect("start the server binary");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (status, stderr)
}

#[test]
fn test_server_refuses_to_start_without_jwt_secret() {
    let (status, stderr) = run_server_binary(None);
    let status = status.expect("the server kept running without JWT_SECRET");
    assert!(!status.success());
    assert!(stderr.contains("JWT_SECRET is not set"), "stderr: {stderr}");

    // The default the code and the compose file used to carry is public: refused too
    let (status, stderr) = run_server_binary(Some("zapzap-secret-key-change-in-production"));
    let status = status.expect("the server kept running with the public default secret");
    assert!(!status.success());
    assert!(stderr.contains("placeholder"), "stderr: {stderr}");
}

#[test]
fn test_rust_compose_takes_jwt_secret_from_the_environment_without_default() {
    let compose = include_str!("../docker-compose.yml");
    let line = compose
        .lines()
        .find(|l| l.trim_start().starts_with("- JWT_SECRET="))
        .expect("JWT_SECRET in zapzap-rust/docker-compose.yml");
    assert!(
        line.contains("${JWT_SECRET:?"),
        "compose must refuse to start without JWT_SECRET: {line}"
    );
    assert!(!line.contains(":-"), "no default for JWT_SECRET: {line}");
}

#[tokio::test]
async fn test_join_private_party_requires_its_invite_code() {
    let (mut app, _) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "privowner").await;
    let (guest, _) = register(&mut app, "privguest").await;
    let (party_id, invite_code) = create_party_visible(&mut app, &owner, "private").await;
    let path = format!("/api/party/{party_id}/join");

    // Node answers 500 here (its messages have no branch): a Node bug, Rust says 403
    let (status, body) = post_json_auth(&mut app, &path, json!({}), &guest).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "PRIVATE_PARTY");
    assert_eq!(body["error"], "Party is private. Use invite code to join.");

    let (status, body) =
        post_json_auth(&mut app, &path, json!({ "inviteCode": "WRONG1" }), &guest).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "INVALID_INVITE_CODE");
    assert_eq!(body["error"], "Invalid invite code");

    let (status, body) = post_json_auth(
        &mut app,
        &path,
        json!({ "inviteCode": invite_code }),
        &guest,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["success"], true);
}

#[tokio::test]
async fn test_private_party_details_refused_to_non_member() {
    let (mut app, _) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "detowner").await;
    let (stranger, _) = register(&mut app, "detstranger").await;
    let (party_id, invite_code) = create_party_visible(&mut app, &owner, "private").await;
    let path = format!("/api/party/{party_id}");

    let (status, body) = get_auth(&mut app, &path, &stranger).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "NOT_IN_PARTY");
    assert!(
        !body.to_string().contains(&invite_code),
        "the invite code leaked: {body}"
    );

    let (status, body) = get_auth(&mut app, &path, &owner).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["party"]["inviteCode"], invite_code.as_str());
}

#[tokio::test]
async fn test_game_state_refused_to_non_member() {
    let (mut app, _) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "stateowner").await;
    let (stranger, _) = register(&mut app, "statestranger").await;
    let (party_id, _) = create_party_visible(&mut app, &owner, "public").await;

    let path = format!("/api/game/{party_id}/state");
    let (status, body) = get_auth(&mut app, &path, &stranger).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "NOT_IN_PARTY");
    assert_eq!(body["error"], "User is not in this party");

    let (status, _) = get_auth(&mut app, &path, &owner).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn test_next_round_refused_to_non_member() {
    let (mut app, _) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "nrowner").await;
    let (stranger, _) = register(&mut app, "nrstranger").await;
    let (party_id, _) = create_party_visible(&mut app, &owner, "public").await;

    let path = format!("/api/game/{party_id}/nextRound");
    let (status, body) = post_json_auth(&mut app, &path, json!({}), &stranger).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "NOT_IN_PARTY");

    let (status, body) = post_json_auth(
        &mut app,
        "/api/game/no-such-party/nextRound",
        json!({}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "PARTY_NOT_FOUND");
}

#[tokio::test]
async fn test_trigger_bot_refused_to_non_member() {
    let (mut app, _) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "tbowner").await;
    let (stranger, _) = register(&mut app, "tbstranger").await;
    let (party_id, _) = create_party_visible(&mut app, &owner, "public").await;

    let path = format!("/api/game/{party_id}/trigger-bot");
    let (status, body) = post_json_auth(&mut app, &path, json!({}), &stranger).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "NOT_IN_PARTY");

    // A member still triggers (no game state yet: nothing to do)
    let (status, body) = post_json_auth(&mut app, &path, json!({}), &owner).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn test_private_history_refused_to_non_member() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "histowner").await;
    let (stranger, _) = register(&mut app, "histstranger").await;
    let (private_id, _) = create_party_visible(&mut app, &owner, "private").await;
    let (public_id, _) = create_party_visible(&mut app, &owner, "public").await;

    // Both games finished, won by the owner
    for party_id in [&private_id, &public_id] {
        sqlx::query(
            "INSERT INTO game_results (party_id, winner_user_id, winner_final_score, total_rounds,
                                       was_golden_score, player_count, finished_at, created_at)
             VALUES (?, ?, 12, 3, 0, 1, 1700000500, 1700000500)",
        )
        .bind(party_id)
        .bind(&owner_id)
        .execute(&state.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO player_game_results (party_id, user_id, final_score, finish_position,
                                              rounds_played, is_winner, created_at)
             VALUES (?, ?, 12, 1, 3, 1, 1700000500)",
        )
        .bind(party_id)
        .bind(&owner_id)
        .execute(&state.db)
        .await
        .unwrap();
    }

    let (status, body) = get_auth(&mut app, &format!("/api/history/{private_id}"), &stranger).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "Access denied. Party is private.");

    let (status, body) = get_auth(&mut app, &format!("/api/history/{private_id}"), &owner).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // A public game's history stays readable by anyone signed in, as in Node
    let (status, body) = get_auth(&mut app, &format!("/api/history/{public_id}"), &stranger).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn test_admin_routes_require_a_token_and_an_admin() {
    let (mut app, state) = create_test_app_with_state().await;
    let (user, _) = register(&mut app, "plainuser").await;
    let (admin, admin_id) = register(&mut app, "theadmin").await;

    let routes = [
        ("GET", "/api/admin/users"),
        ("DELETE", "/api/admin/users/someone"),
        ("POST", "/api/admin/users/someone/admin"),
        ("GET", "/api/admin/parties"),
        ("POST", "/api/admin/parties/some-party/stop"),
        ("DELETE", "/api/admin/parties/some-party"),
        ("GET", "/api/admin/statistics"),
    ];
    for (method, path) in routes {
        let (status, _) = request_no_auth(&mut app, method, path).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{method} {path} without a token"
        );
    }

    let (status, body) = get_auth(&mut app, "/api/admin/users", &user).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "ADMIN_REQUIRED");
    assert_eq!(body["error"], "Admin access required");

    // Made admin in the database: gets in at once, with the token it already had (the
    // middleware reads the flag from the database, the handlers no longer check the token)
    sqlx::query("UPDATE users SET is_admin = 1 WHERE id = ?")
        .bind(&admin_id)
        .execute(&state.db)
        .await
        .unwrap();
    let (status, body) = get_auth(&mut app, "/api/admin/statistics", &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Revoked in the database: refused at once
    sqlx::query("UPDATE users SET is_admin = 0 WHERE id = ?")
        .bind(&admin_id)
        .execute(&state.db)
        .await
        .unwrap();
    let (status, body) = get_auth(&mut app, "/api/admin/statistics", &admin).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "ADMIN_REQUIRED");
}

/// Open `/suscribeupdate` (with `token` if any); returns the response headers and body.
async fn open_sse(app: &mut Router, token: Option<&str>) -> (axum::http::HeaderMap, Body) {
    let uri = match token {
        Some(t) => format!("/suscribeupdate?token={t}"),
        None => "/suscribeupdate".to_string(),
    };
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers().clone();
    (headers, response.into_body())
}

/// Read the SSE body until `sentinel` shows up; returns everything read.
async fn read_sse_until(body: &mut Body, sentinel: &str) -> String {
    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while !text.contains(sentinel) {
        let frame = tokio::time::timeout_at(deadline, body.frame())
            .await
            .unwrap_or_else(|_| panic!("no {sentinel} within 10 s; read: {text}"))
            .expect("the SSE stream ended")
            .unwrap();
        if let Ok(data) = frame.into_data() {
            text.push_str(&String::from_utf8_lossy(&data));
        }
    }
    text
}

#[tokio::test]
async fn test_sse_client_receives_only_its_parties_events() {
    use zapzap_backend::infrastructure::app_state::GameEvent;

    let (mut app, state) = create_test_app_with_state().await;
    let (alice, alice_id) = register(&mut app, "ssealice").await;
    let (bob, bob_id) = register(&mut app, "ssebob").await;
    let (alice_party, _) = create_party_visible(&mut app, &alice, "public").await;
    let (bob_party, _) = create_party_visible(&mut app, &bob, "public").await;

    let (headers, mut alice_stream) = open_sse(&mut app, Some(&alice)).await;
    assert_eq!(headers["x-accel-buffering"], "no");
    let (_, mut anonymous_stream) = open_sse(&mut app, None).await;

    let party_event = |party: &str, user: &str, marker: &str| {
        GameEvent::new(
            "gameUpdate",
            Some(party.to_string()),
            Some(user.to_string()),
        )
        .with_action("play")
        .with_data(json!({ "marker": marker }))
    };
    state.broadcast_event(party_event(&bob_party, &bob_id, "bob-party-event"));
    state.broadcast_event(party_event(&alice_party, &alice_id, "alice-party-event"));
    // A global event (no party), as Node sends userConnected/userStatusChanged to everyone
    state.broadcast_event(
        GameEvent::new("userStatusChanged", None, Some(bob_id.clone()))
            .with_data(json!({ "marker": "global-sentinel" })),
    );

    let alice_saw = read_sse_until(&mut alice_stream, "global-sentinel").await;
    assert!(alice_saw.contains("alice-party-event"), "{alice_saw}");
    assert!(!alice_saw.contains("bob-party-event"), "{alice_saw}");

    let anonymous_saw = read_sse_until(&mut anonymous_stream, "global-sentinel").await;
    assert!(!anonymous_saw.contains("party-event"), "{anonymous_saw}");
}

#[tokio::test]
async fn test_sse_public_party_lifecycle_reaches_every_stream() {
    use zapzap_backend::infrastructure::app_state::GameEvent;

    let (mut app, state) = create_test_app_with_state().await;
    let (alice, _) = register(&mut app, "lifealice").await;
    let (bob, bob_id) = register(&mut app, "lifebob").await;
    let (public_party, _) = create_party_visible(&mut app, &bob, "public").await;
    let (private_party, _) = create_party_visible(&mut app, &bob, "private").await;

    // Alice plays in neither party
    let (_, mut alice_stream) = open_sse(&mut app, Some(&alice)).await;
    let (_, mut anonymous_stream) = open_sse(&mut app, None).await;

    let event = |event_type: &str, party: &str, action: &str, data: Value| {
        GameEvent::new(event_type, Some(party.to_string()), Some(bob_id.clone()))
            .with_action(action)
            .with_data(data)
    };
    state.broadcast_event(event(
        "partyUpdate",
        &public_party,
        "playerJoined",
        json!({ "marker": "public-joined" }),
    ));
    state.broadcast_event(event(
        "partyUpdate",
        &public_party,
        "partyCreated",
        json!({ "marker": "public-created" }),
    ));
    state.broadcast_event(event(
        "gameUpdate",
        &public_party,
        "play",
        json!({ "marker": "public-move" }),
    ));
    state.broadcast_event(event(
        "partyUpdate",
        &private_party,
        "playerJoined",
        json!({ "marker": "private-joined" }),
    ));
    state.broadcast_event(event(
        "partyUpdate",
        "gone-public",
        "partyDeleted",
        json!({ "marker": "public-deleted", "visibility": "public" }),
    ));
    state.broadcast_event(event(
        "partyUpdate",
        "gone-private",
        "partyDeleted",
        json!({ "marker": "private-deleted", "visibility": "private" }),
    ));
    state.broadcast_event(
        GameEvent::new("userStatusChanged", None, None)
            .with_data(json!({ "marker": "global-sentinel" })),
    );

    for saw in [
        read_sse_until(&mut alice_stream, "global-sentinel").await,
        read_sse_until(&mut anonymous_stream, "global-sentinel").await,
    ] {
        assert!(saw.contains("public-joined"), "{saw}");
        assert!(saw.contains("public-created"), "{saw}");
        assert!(saw.contains("public-deleted"), "{saw}");
        assert!(!saw.contains("public-move"), "{saw}");
        assert!(!saw.contains("private-joined"), "{saw}");
        assert!(!saw.contains("private-deleted"), "{saw}");
    }
}

#[tokio::test]
async fn test_public_history_lists_public_games_only() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "pubhistowner").await;
    let (private_id, _) = create_party_visible(&mut app, &owner, "private").await;
    let (public_id, _) = create_party_visible(&mut app, &owner, "public").await;
    for party_id in [&private_id, &public_id] {
        sqlx::query(
            "INSERT INTO game_results (party_id, winner_user_id, winner_final_score, total_rounds,
                                       was_golden_score, player_count, finished_at, created_at)
             VALUES (?, ?, 12, 3, 0, 1, 1700000500, 1700000500)",
        )
        .bind(party_id)
        .bind(&owner_id)
        .execute(&state.db)
        .await
        .unwrap();
    }

    let (status, body) = request_no_auth(&mut app, "GET", "/api/history/public").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body["games"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["partyId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [public_id.as_str()], "{body}");
    assert_eq!(body["pagination"]["hasMore"], false, "{body}");
}

#[tokio::test]
async fn test_deleted_users_token_is_refused() {
    use zapzap_backend::infrastructure::app_state::GameEvent;

    let (mut app, state) = create_test_app_with_state().await;
    let (token, user_id) = register(&mut app, "goneuser").await;
    let (other, _) = register(&mut app, "stayinguser").await;
    let (private_party, _) = create_party_visible(&mut app, &other, "private").await;

    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(&user_id)
        .execute(&state.db)
        .await
        .unwrap();

    let (status, _) =
        post_json_auth(&mut app, "/api/party", json!({ "name": "Table" }), &token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // SSE: the token names nobody, so not even the user's own private-party action reaches
    // the stream, and the user is not marked online
    let (_, mut stream) = open_sse(&mut app, Some(&token)).await;
    state.broadcast_event(
        GameEvent::new("partyUpdate", Some(private_party), Some(user_id.clone()))
            .with_action("playerLeft")
            .with_data(json!({ "marker": "own-action" })),
    );
    state.broadcast_event(
        GameEvent::new("userStatusChanged", None, None)
            .with_data(json!({ "marker": "global-sentinel" })),
    );
    let saw = read_sse_until(&mut stream, "global-sentinel").await;
    assert!(!saw.contains("own-action"), "{saw}");
    assert!(!saw.contains("userConnected"), "{saw}");
}

/// Record a finished game won by `winner_id`, with each player's (id, score, position, won)
async fn record_finished_game(
    state: &AppState,
    party_id: &str,
    winner_id: &str,
    results: &[(&str, i32, i32, bool)],
    golden: bool,
    finished_at: i64,
) {
    sqlx::query(
        "INSERT INTO game_results (party_id, winner_user_id, winner_final_score, total_rounds,
                                   was_golden_score, player_count, finished_at, created_at)
         VALUES (?, ?, 12, 7, ?, ?, ?, ?)",
    )
    .bind(party_id)
    .bind(winner_id)
    .bind(golden)
    .bind(results.len() as i32)
    .bind(finished_at)
    .bind(finished_at)
    .execute(&state.db)
    .await
    .unwrap();
    for (user_id, score, position, winner) in results {
        sqlx::query(
            "INSERT INTO player_game_results (party_id, user_id, final_score, finish_position,
                                              rounds_played, is_winner, created_at)
             VALUES (?, ?, ?, ?, 7, ?, ?)",
        )
        .bind(party_id)
        .bind(user_id)
        .bind(score)
        .bind(position)
        .bind(winner)
        .bind(finished_at)
        .execute(&state.db)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn test_history_listings_carry_nodes_keys() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "keyhistowner").await;
    let (_, rival_id) = register(&mut app, "keyhistrival").await;
    let (older, _) = create_party_visible(&mut app, &owner, "public").await;
    let (newer, _) = create_party_visible(&mut app, &owner, "public").await;
    let results = [
        (owner_id.as_str(), 12, 1, true),
        (rival_id.as_str(), 80, 2, false),
    ];
    record_finished_game(&state, &older, &owner_id, &results, false, 1700000100).await;
    record_finished_game(&state, &newer, &owner_id, &results, true, 1700000200).await;

    // Mine, one per page: the newest game, with Node's keys and the caller's own result
    let (status, body) = get_auth(&mut app, "/api/history?limit=1", &owner).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let game = &body["games"][0];
    assert!(game["id"].is_i64(), "{body}");
    assert_eq!(game["partyId"], newer.as_str());
    assert_eq!(game["winnerUserId"], owner_id.as_str());
    assert_eq!(game["winnerUsername"], "keyhistowner");
    assert_eq!(game["winnerFinalScore"], 12);
    assert_eq!(game["totalRounds"], 7);
    assert_eq!(game["wasGoldenScore"], true);
    assert_eq!(game["playerCount"], 2);
    assert_eq!(game["visibility"], "public");
    assert_eq!(game["userPlacement"], 1);
    assert_eq!(game["userScore"], 12);
    assert!(game.get("roundsPlayed").is_none(), "{body}");
    assert!(body.get("total").is_none(), "{body}");
    assert_eq!(
        body["pagination"],
        json!({ "limit": 1, "offset": 0, "hasMore": true })
    );

    let (_, body) = get_auth(&mut app, "/api/history?limit=1&offset=1", &owner).await;
    assert_eq!(body["games"][0]["partyId"], older.as_str());
    assert_eq!(body["games"][0]["wasGoldenScore"], false);

    // Public: the same entry, without visibility or a caller's result
    let (status, body) = request_no_auth(&mut app, "GET", "/api/history/public").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let game = &body["games"][0];
    assert!(game["id"].is_i64(), "{body}");
    assert_eq!(game["winnerUserId"], owner_id.as_str());
    for absent in ["visibility", "userPlacement", "userScore", "roundsPlayed"] {
        assert!(game.get(absent).is_none(), "{absent}: {body}");
    }
    assert_eq!(
        body["pagination"],
        json!({ "limit": 20, "offset": 0, "hasMore": false })
    );
}

#[tokio::test]
async fn test_leaderboard_carries_average_score_criteria_and_pagination() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "boardowner").await;
    let (_, rival_id) = register(&mut app, "boardrival").await;
    for (i, finished_at) in [1700000100, 1700000200].into_iter().enumerate() {
        let (party, _) = create_party_visible(&mut app, &owner, "public").await;
        let rival_score = 40 + 20 * i as i32;
        let results = [
            (owner_id.as_str(), 10, 1, true),
            (rival_id.as_str(), rival_score, 2, false),
        ];
        record_finished_game(&state, &party, &owner_id, &results, false, finished_at).await;
    }

    let (status, body) =
        request_no_auth(&mut app, "GET", "/api/stats/leaderboard?minGames=2&limit=1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let first = &body["leaderboard"][0];
    assert_eq!(first["userId"], owner_id.as_str());
    assert_eq!(first["winRate"], 1.0);
    assert_eq!(first["averageScore"], 10.0);
    assert_eq!(
        body["criteria"],
        json!({ "minGames": 2, "sortBy": "winRate" })
    );
    assert_eq!(
        body["pagination"],
        json!({ "limit": 1, "offset": 0, "hasMore": true })
    );
    assert!(body.get("total").is_none(), "{body}");

    let (_, body) = request_no_auth(
        &mut app,
        "GET",
        "/api/stats/leaderboard?minGames=2&offset=1",
    )
    .await;
    assert_eq!(body["leaderboard"][0]["userId"], rival_id.as_str());
    assert_eq!(body["leaderboard"][0]["rank"], 2);
    assert_eq!(body["leaderboard"][0]["averageScore"], 50.0);
    assert_eq!(body["pagination"]["hasMore"], false);
}

/// An admin: registered, then made admin in the database; returns (token, user id)
async fn register_admin(app: &mut Router, state: &AppState, username: &str) -> (String, String) {
    let (token, user_id) = register(app, username).await;
    sqlx::query("UPDATE users SET is_admin = 1 WHERE id = ?")
        .bind(&user_id)
        .execute(&state.db)
        .await
        .unwrap();
    (token, user_id)
}

#[tokio::test]
async fn test_admin_parties_carry_nodes_fields() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "partyadmin").await;
    let (owner, owner_id) = register(&mut app, "listedowner").await;
    let (party_id, invite_code) = create_party_visible(&mut app, &owner, "private").await;

    let (status, body) = get_auth(&mut app, "/api/admin/parties", &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let party = &body["parties"][0];
    assert_eq!(party["id"], party_id.as_str());
    assert_eq!(party["ownerId"], owner_id.as_str());
    assert_eq!(party["ownerUsername"], "listedowner");
    assert_eq!(party["inviteCode"], invite_code.as_str());
    assert_eq!(party["visibility"], "private");
    assert_eq!(party["status"], "waiting");
    // JSON-encoded, as Node sends it and the React admin parses it
    let settings: Value = serde_json::from_str(party["settings"].as_str().unwrap()).unwrap();
    assert!(settings.is_object(), "{body}");
    assert!(party["currentRoundId"].is_null(), "{body}");
    assert_eq!(party["playerCount"], 1);
    assert!(party["createdAt"].is_i64(), "{body}");
    assert!(party["updatedAt"].is_i64(), "{body}");
    assert_eq!(body["pagination"]["total"], 1);
}

#[tokio::test]
async fn test_admin_set_admin_answers_the_user_and_the_new_right() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "grantadmin").await;
    let (_, user_id) = register(&mut app, "granted").await;
    let path = format!("/api/admin/users/{user_id}/admin");

    for is_admin in [true, false] {
        let (status, body) =
            post_json_auth(&mut app, &path, json!({ "isAdmin": is_admin }), &admin).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body,
            json!({ "success": true, "userId": user_id, "username": "granted", "isAdmin": is_admin })
        );
    }
}

#[tokio::test]
async fn test_admin_delete_user_answers_who_was_deleted() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "deleteadmin").await;
    let (_, user_id) = register(&mut app, "deleted").await;

    let path = format!("/api/admin/users/{user_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "success": true, "deletedUserId": user_id, "deletedUsername": "deleted" })
    );
}

#[tokio::test]
async fn test_admin_stop_and_delete_party_answer_the_party() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "stopadmin").await;
    let (owner, _) = register(&mut app, "stoppedowner").await;
    let party_id = create_party(&mut app, &owner, "Stopped table").await;

    let path = format!("/api/admin/parties/{party_id}/stop");
    let (status, body) = post_json_auth(&mut app, &path, json!({}), &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "success": true, "partyId": party_id, "partyName": "Stopped table", "stopped": true })
    );

    let path = format!("/api/admin/parties/{party_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "success": true, "partyId": party_id, "partyName": "Stopped table", "deleted": true })
    );
}

// ============================================================================
// Google login and bot administration
// ============================================================================

mod google_and_bot_admin {
    use super::*;
    use jsonwebtoken::jwk::JwkSet;
    use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
    use zapzap_backend::infrastructure::services::GoogleOAuthService;

    /// Test-only RSA key; its public half is the JWK below. No network: the service gets
    /// this key set instead of Google's certs.
    const TEST_KEY_PEM: &str = include_str!("fixtures/google_oauth_test_rsa.pem");
    const TEST_KEY_N: &str = "ru3qPMAYvaU0HR8RHvqgNiQlq-XRKFtj5IkfTZaIfdiU5r_RyjSXi4Jx826eUZt38mjTFKgVd_apxmwjPxY-Odal5arEXdNuxxkHUI6_lJiZOv2qJrTRiylyipOobKWmQUrGamIT6F4tSx4wggUL7jST-EVUrI4jmdZqbx9BtYZoOUXBVK0QxEjNG4Zj7InwYEup64F7gC4nKyiFrfOQI3rsL85P7fFPttxFaZuyurMCSditw_VkAul88pIRmpf6ZvKjP6aMrTdxAuy4iaUbWyUOmPKRgG9fAWYwHptvHjyH8rjFJH2Q6SFE38Mup51QeVakOVGILMg8ZzFsl4k0Sw";
    const CLIENT_ID: &str = "api-test.apps.googleusercontent.com";

    /// The test app, with its state, and a Google verifier when `google` is true
    async fn app_with_state(google: bool) -> (Router, Arc<AppState>) {
        std::env::set_var("DATABASE_URL", "sqlite::memory:");
        std::env::set_var("JWT_SECRET", "test-secret-key");
        let mut state = AppState::new().await.expect("Failed to create app state");
        state.google_oauth = if google {
            let keys: JwkSet = serde_json::from_value(json!({
                "keys": [{"kty": "RSA", "alg": "RS256", "kid": "k1", "n": TEST_KEY_N, "e": "AQAB"}]
            }))
            .unwrap();
            Some(Arc::new(GoogleOAuthService::with_keys(
                CLIENT_ID.to_string(),
                keys,
            )))
        } else {
            None
        };
        let state = Arc::new(state);
        let app = Router::new()
            .nest("/api", api::routes::create_api_router(state.clone()))
            .with_state(state.clone());
        (app, state)
    }

    fn google_token(sub: &str, aud: &str) -> String {
        let now = chrono::Utc::now().timestamp();
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("k1".to_string());
        encode(
            &header,
            &json!({
                "iss": "accounts.google.com", "aud": aud, "sub": sub,
                "email": "ada@example.com", "email_verified": true, "name": "Ada Lovelace",
                "iat": now, "exp": now + 600
            }),
            &EncodingKey::from_rsa_pem(TEST_KEY_PEM.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    async fn delete_auth(app: &mut Router, path: &str, token: Option<&str>) -> (StatusCode, Value) {
        send_raw(app, "DELETE", path, "", None, token).await
    }

    /// Register a human and return (id, token); `admin` makes it an admin (read from the
    /// database by admin_middleware)
    async fn user_token(
        app: &mut Router,
        state: &AppState,
        name: &str,
        admin: bool,
    ) -> (String, String) {
        let (token, id) = register(app, name).await;
        if admin {
            state.user_repo.set_admin(&id, true).await.unwrap();
        }
        (id, token)
    }

    #[tokio::test]
    async fn test_google_missing_credential() {
        let (mut app, _) = app_with_state(true).await;
        for body in [
            json!({}),
            json!({"credential": ""}),
            json!({"credential": null}),
        ] {
            let (status, body) = post_json(&mut app, "/api/auth/google", body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["code"], "MISSING_CREDENTIAL");
            assert_eq!(body["error"], "Token Google requis");
        }
    }

    #[tokio::test]
    async fn test_google_forged_token_is_refused() {
        let (mut app, state) = app_with_state(true).await;
        for credential in [
            "forged.token.value".to_string(),
            google_token("g-1", "another-client"),
        ] {
            let (status, body) = post_json(
                &mut app,
                "/api/auth/google",
                json!({"credential": credential}),
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
            assert_eq!(body["code"], "GOOGLE_AUTH_FAILED");
        }
        assert!(state
            .user_repo
            .find_by_google_id("g-1")
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn test_google_not_configured() {
        // Node without GOOGLE_OAUTH_CLIENT_ID: the placeholder use case throws
        // "Google OAuth non configuré sur ce serveur", which its route answers with 401
        let (mut app, _) = app_with_state(false).await;
        let (status, body) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": google_token("g-1", CLIENT_ID)}),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["code"], "GOOGLE_AUTH_FAILED");
        assert_eq!(body["error"], "Google OAuth non configuré sur ce serveur");
    }

    #[tokio::test]
    async fn test_google_login_creates_then_logs_in() {
        let (mut app, _) = app_with_state(true).await;
        let credential = google_token("g-42", CLIENT_ID);

        let (status, first) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": credential}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{first}");
        assert_eq!(first["success"], true);
        assert_eq!(first["isNewUser"], true);
        assert_eq!(first["user"]["username"], "ada_lovelace");
        assert_eq!(first["user"]["email"], "ada@example.com");
        assert_eq!(first["user"]["isAdmin"], false);
        assert_eq!(first["user"]["isGoogleUser"], true);
        let token = first["token"].as_str().unwrap();
        let (status, _) = get_auth(&mut app, "/api/stats/me", token).await;
        assert_eq!(status, StatusCode::OK);

        let (status, second) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": credential}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(second["isNewUser"], false);
        assert_eq!(second["user"]["id"], first["user"]["id"]);
    }

    #[tokio::test]
    async fn test_bot_admin_requires_admin() {
        let (mut app, state) = app_with_state(false).await;
        let body = json!({"username": "RoboBot", "difficulty": "easy"});

        let (status, _) = post_json(&mut app, "/api/bots", body.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = delete_auth(&mut app, "/api/bots/whatever", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (_, token) = user_token(&mut app, &state, "plainuser", false).await;
        let (status, _) = post_json_auth(&mut app, "/api/bots", body, &token).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = delete_auth(&mut app, "/api/bots/whatever", Some(&token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(state
            .user_repo
            .find_by_username("RoboBot")
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn test_bot_admin_create_and_delete() {
        let (mut app, state) = app_with_state(false).await;
        let (human_id, token) = user_token(&mut app, &state, "adminuser", true).await;

        let (status, body) = post_json_auth(
            &mut app,
            "/api/bots",
            json!({"username": "  RoboBot ", "difficulty": "HARD"}),
            &token,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["success"], true);
        let bot = &body["bot"];
        assert_eq!(bot["username"], "RoboBot");
        assert_eq!(bot["userType"], "bot");
        assert_eq!(bot["botDifficulty"], "hard");
        assert_eq!(bot["isAdmin"], false);
        assert_eq!(bot["isGoogleUser"], false);
        assert!(bot["createdAt"].is_i64());
        let bot_id = bot["id"].as_str().unwrap().to_string();

        let (status, body) = get_auth(&mut app, "/api/bots?difficulty=hard", &token).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body["bots"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["id"] == bot_id));

        // Duplicate username
        let (status, body) = post_json_auth(
            &mut app,
            "/api/bots",
            json!({"username": "RoboBot", "difficulty": "easy"}),
            &token,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body,
            json!({"success": false, "error": "Username \"RoboBot\" already exists"})
        );

        // Unknown difficulty (thibot is listable but not creatable, as in Node)
        for difficulty in [json!("insane"), json!("thibot"), Value::Null] {
            let (status, body) = post_json_auth(
                &mut app,
                "/api/bots",
                json!({"username": "OtherBot", "difficulty": difficulty}),
                &token,
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(
                body["error"],
                "Difficulty must be one of: easy, medium, hard, hard_vince, ml, drl, llm"
            );
        }

        // Missing and invalid usernames
        let (status, body) =
            post_json_auth(&mut app, "/api/bots", json!({"difficulty": "easy"}), &token).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "Username is required");
        let (status, body) = post_json_auth(
            &mut app,
            "/api/bots",
            json!({"username": "no spaces", "difficulty": "easy"}),
            &token,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body["error"],
            "Username can only contain alphanumeric characters, hyphens, and underscores"
        );

        // A human cannot be deleted here
        let (status, body) =
            delete_auth(&mut app, &format!("/api/bots/{}", human_id), Some(&token)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body["error"],
            "User is not a bot - cannot delete human users via this endpoint"
        );
        assert!(state
            .user_repo
            .find_by_id(&human_id)
            .await
            .unwrap()
            .is_some());

        // Delete, then the same id is unknown
        let path = format!("/api/bots/{}", bot_id);
        let (status, body) = delete_auth(&mut app, &path, Some(&token)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"success": true, "deletedBotId": bot_id}));
        assert!(state.user_repo.find_by_id(&bot_id).await.unwrap().is_none());

        let (status, body) = delete_auth(&mut app, &path, Some(&token)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({"success": false, "error": "Bot not found"}));
    }

    #[tokio::test]
    async fn test_google_account_deletes_itself_with_a_fresh_google_token() {
        let (mut app, state) = app_with_state(true).await;
        let (status, login) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": google_token("g-del", CLIENT_ID)}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{login}");
        let token = login["token"].as_str().unwrap().to_string();
        let delete = |body: Value| {
            let token = token.clone();
            let mut app = app.clone();
            async move {
                send_raw(
                    &mut app,
                    "DELETE",
                    "/api/auth/me",
                    &body.to_string(),
                    Some("application/json"),
                    Some(&token),
                )
                .await
            }
        };

        // No password to give, and another Google account's token is not this one's
        let (status, body) = delete(json!({"password": "whatever"})).await;
        assert_error(
            status,
            &body,
            StatusCode::BAD_REQUEST,
            "MISSING_CONFIRMATION",
        );
        let (status, body) =
            delete(json!({"credential": google_token("g-other", CLIENT_ID)})).await;
        assert_error(status, &body, StatusCode::FORBIDDEN, "GOOGLE_AUTH_FAILED");
        let (status, body) =
            delete(json!({"credential": google_token("g-del", "another-client")})).await;
        assert_error(status, &body, StatusCode::FORBIDDEN, "GOOGLE_AUTH_FAILED");
        assert!(state
            .user_repo
            .find_by_google_id("g-del")
            .await
            .unwrap()
            .is_some());

        let (status, body) = delete(json!({"credential": google_token("g-del", CLIENT_ID)})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["deletedUserId"], login["user"]["id"]);
        // The Google link went with the user: the same Google account signs up anew
        assert!(state
            .user_repo
            .find_by_google_id("g-del")
            .await
            .unwrap()
            .is_none());
        let (status, _) = get_auth(&mut app, "/api/stats/me", &token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (_, again) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": google_token("g-del", CLIENT_ID)}),
        )
        .await;
        assert_eq!(again["isNewUser"], true, "{again}");
    }

    #[tokio::test]
    async fn test_google_account_sets_a_first_password_with_a_fresh_google_token() {
        let (mut app, _) = app_with_state(true).await;
        let (status, login) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": google_token("g-pw", CLIENT_ID)}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{login}");
        assert_eq!(login["user"]["hasPassword"], false, "{login}");
        let username = login["user"]["username"].as_str().unwrap().to_string();
        let token = login["token"].as_str().unwrap().to_string();
        let client = app.clone();
        let send = |method: &'static str, path: &'static str, body: Value| {
            let token = token.clone();
            let mut app = client.clone();
            async move {
                send_raw(
                    &mut app,
                    method,
                    path,
                    &body.to_string(),
                    Some("application/json"),
                    Some(&token),
                )
                .await
            }
        };
        let login_status = |password: &'static str| {
            let username = username.clone();
            let mut app = client.clone();
            async move {
                post_json(
                    &mut app,
                    "/api/auth/login",
                    json!({"username": username, "password": password}),
                )
                .await
                .0
            }
        };

        // No password to confirm with; another Google account's token is not this one's
        let (status, body) = send(
            "PUT",
            "/api/auth/me/password",
            json!({"currentPassword": "guess", "newPassword": "firstone"}),
        )
        .await;
        assert_error(
            status,
            &body,
            StatusCode::BAD_REQUEST,
            "MISSING_CONFIRMATION",
        );
        let (status, body) = send(
            "PUT",
            "/api/auth/me/password",
            json!({"credential": google_token("g-other", CLIENT_ID), "newPassword": "firstone"}),
        )
        .await;
        assert_error(status, &body, StatusCode::FORBIDDEN, "GOOGLE_AUTH_FAILED");
        assert_eq!(login_status("firstone").await, StatusCode::UNAUTHORIZED);

        let (status, body) = send(
            "PUT",
            "/api/auth/me/password",
            json!({"credential": google_token("g-pw", CLIENT_ID), "newPassword": "firstone"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");

        // The account now signs in either way, and says it has a password. `/login`
        // describes it as `/google` does: a Google account, with its e-mail
        let (status, by_password) = post_json(
            &mut app.clone(),
            "/api/auth/login",
            json!({"username": username, "password": "firstone"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{by_password}");
        assert_eq!(by_password["user"]["isGoogleUser"], true, "{by_password}");
        assert_eq!(by_password["user"]["hasPassword"], true, "{by_password}");
        assert_eq!(by_password["user"]["email"], "ada@example.com");
        assert_eq!(by_password["user"]["id"], login["user"]["id"]);
        let (_, again) = post_json(
            &mut app,
            "/api/auth/google",
            json!({"credential": google_token("g-pw", CLIENT_ID)}),
        )
        .await;
        assert_eq!(again["isNewUser"], false, "{again}");
        assert_eq!(again["user"]["hasPassword"], true, "{again}");
        // The password now confirms a change; so does Google still
        let (status, body) = send(
            "PUT",
            "/api/auth/me/password",
            json!({"currentPassword": "firstone", "newPassword": "secondone"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(login_status("secondone").await, StatusCode::OK);
        assert_eq!(login_status("firstone").await, StatusCode::UNAUTHORIZED);
        let (status, body) = send(
            "DELETE",
            "/api/auth/me",
            json!({"credential": google_token("g-pw", CLIENT_ID)}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

// ============================================================================
// Party settings (Node's playerCount), name bounds, Node's JSON types
// ============================================================================

#[tokio::test]
async fn test_join_past_player_count_is_409_party_full() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "pc_owner").await;
    let (second, _) = register(&mut app, "pc_second").await;
    let (third, _) = register(&mut app, "pc_third").await;
    let (fourth, _) = register(&mut app, "pc_fourth").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Three seats", 3).await;
    let join = format!("/api/party/{party_id}/join");
    for token in [&second, &third] {
        let (status, body) = post_json_auth(&mut app, &join, json!({}), token).await;
        assert_eq!(status, StatusCode::OK, "join: {body}");
    }

    let (status, body) = post_json_auth(&mut app, &join, json!({}), &fourth).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
    assert_eq!(seats(&mut app, &party_id, &owner).await, vec![0, 1, 2]);

    // The list shows the seats as Node: maxPlayers is settings.playerCount
    let (_, list) = get_auth(&mut app, "/api/party", &owner).await;
    let row = list["parties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == party_id.as_str())
        .unwrap();
    assert_eq!(row["maxPlayers"], 3, "{row}");
    assert_eq!(row["playerCount"], 3, "{row}");

    // A full party starts
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
}

#[tokio::test]
async fn test_add_bot_past_player_count_is_409_party_full() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "pcb_owner").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Bot seats 3", 3).await;
    let path = format!("/api/party/{party_id}/bots");
    for i in 0..2 {
        let id = create_bot(&state, &format!("pcb_bot_{i}")).await;
        let (status, body) = post_json_auth(&mut app, &path, json!({"botId": id}), &owner).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let extra = create_bot(&state, "pcb_extra").await;
    let (status, body) = post_json_auth(&mut app, &path, json!({"botId": extra}), &owner).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
}

/// Save a bot of `difficulty` straight into the repository; returns its id
async fn create_bot_of(state: &AppState, username: &str, difficulty: BotDifficulty) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    let bot = User::new_bot(id.clone(), username.to_string(), difficulty);
    state.user_repo.save(&bot).await.unwrap();
    id
}

/// The seats of a party as `GET /party/:id` lists them: (user id, player index)
async fn seats_of(app: &mut Router, party_id: &str, token: &str) -> Vec<(String, u64)> {
    let (status, details) = get_auth(app, &format!("/api/party/{party_id}"), token).await;
    assert_eq!(status, StatusCode::OK, "{details}");
    details["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["userId"].as_str().unwrap().to_string(),
                p["playerIndex"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn test_fill_and_start_seats_distinct_bots_then_starts() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "fill_owner").await;
    let (guest, guest_id) = register(&mut app, "fill_guest").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Fill me", 6).await;
    let (status, _) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &guest,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Two medium bots, one of them already seated: the three other seats take the
    // other medium, then the next level up (hard), then the one after (thibot)
    let seated_medium = create_bot_of(&state, "fill_medium_a", BotDifficulty::Medium).await;
    let free_medium = create_bot_of(&state, "fill_medium_b", BotDifficulty::Medium).await;
    let hard = create_bot_of(&state, "fill_hard", BotDifficulty::Hard).await;
    let thibot = create_bot_of(&state, "fill_thibot", BotDifficulty::Thibot).await;
    let easy = create_bot_of(&state, "fill_easy", BotDifficulty::Easy).await;
    let (status, _) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/bots"),
        json!({"botId": seated_medium}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let mut receiver = state.event_sender.new_receiver();

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/fill-and-start"),
        json!({"difficulty": "medium"}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["party"]["status"], "playing");
    assert_eq!(body["round"]["roundNumber"], 1);
    let filled: Vec<&str> = body["bots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        filled,
        vec![free_medium.as_str(), hard.as_str(), thibot.as_str()]
    );

    // Every seat taken, nobody twice, seats 0..n-1; the easy bot was not needed
    let seats = seats_of(&mut app, &party_id, &owner).await;
    assert_eq!(seats.len(), 6);
    let mut users: Vec<&str> = seats.iter().map(|(u, _)| u.as_str()).collect();
    users.sort();
    users.dedup();
    assert_eq!(users.len(), 6, "a user seated twice: {seats:?}");
    for id in [
        &owner_id,
        &guest_id,
        &seated_medium,
        &free_medium,
        &hard,
        &thibot,
    ] {
        assert!(users.contains(&id.as_str()), "{id} not seated");
    }
    assert!(!users.contains(&easy.as_str()));
    let mut indexes: Vec<u64> = seats.iter().map(|(_, i)| *i).collect();
    indexes.sort();
    assert_eq!(indexes, (0..6).collect::<Vec<u64>>());

    // The game is dealt for six
    let (status, game) = get_auth(&mut app, &format!("/api/game/{party_id}/state"), &owner).await;
    assert_eq!(status, StatusCode::OK, "{game}");
    assert_eq!(game["players"].as_array().unwrap().len(), 6);

    // One playerJoined per seated bot, then partyStarted
    let mut actions = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        if event.party_id.as_deref() == Some(party_id.as_str()) {
            actions.push(event.action.unwrap_or_default());
        }
    }
    assert_eq!(
        actions,
        vec![
            "playerJoined",
            "playerJoined",
            "playerJoined",
            "partyStarted"
        ]
    );
}

#[tokio::test]
async fn test_fill_and_start_falls_back_downwards_from_the_top() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "fillhard_owner").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Fill hard", 3).await;
    // No hard bot at all, no stronger one: the fill goes down to medium, then easy
    let medium = create_bot_of(&state, "fillhard_medium", BotDifficulty::Medium).await;
    let easy = create_bot_of(&state, "fillhard_easy", BotDifficulty::Easy).await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/fill-and-start"),
        json!({"difficulty": "hard"}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["bots"][0]["id"], medium.as_str());
    assert_eq!(body["bots"][1]["id"], easy.as_str());
    assert_eq!(body["bots"][1]["botDifficulty"], "easy");
}

#[tokio::test]
async fn test_fill_and_start_refusals_change_nothing() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "fillno_owner").await;
    let (member, _) = register(&mut app, "fillno_member").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Fill refused", 5).await;
    post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &member,
    )
    .await;
    let path = format!("/api/party/{party_id}/fill-and-start");
    for i in 0..2 {
        create_bot_of(&state, &format!("fillno_easy_{i}"), BotDifficulty::Easy).await;
    }

    // An unknown or missing level
    for body in [
        json!({}),
        json!({"difficulty": "thibot"}),
        json!({"difficulty": 3}),
    ] {
        let (status, answer) = post_json_auth(&mut app, &path, body, &owner).await;
        assert_error(
            status,
            &answer,
            StatusCode::BAD_REQUEST,
            "INVALID_DIFFICULTY",
        );
    }

    // Not the owner
    let (status, body) =
        post_json_auth(&mut app, &path, json!({"difficulty": "easy"}), &member).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_OWNER");

    // Three free seats, two bots in the whole database: nothing is seated
    let (status, body) =
        post_json_auth(&mut app, &path, json!({"difficulty": "easy"}), &owner).await;
    assert_error(status, &body, StatusCode::CONFLICT, "NOT_ENOUGH_BOTS");
    assert_eq!(seats_of(&mut app, &party_id, &owner).await.len(), 2);

    let (status, body) = post_json_auth(
        &mut app,
        "/api/party/nope/fill-and-start",
        json!({"difficulty": "easy"}),
        &owner,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "PARTY_NOT_FOUND");

    // A started party
    let (started_id, tokens) = started_party(&mut app, "fillno_started").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{started_id}/fill-and-start"),
        json!({"difficulty": "easy"}),
        &tokens[0],
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_STARTED");

    // Without a token
    let (status, _) = post_json(&mut app, &path, json!({"difficulty": "easy"})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_fill_and_start_on_a_full_table_only_starts() {
    let (mut app, _state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "fillfull_owner").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Full already", 3).await;
    for name in ["fillfull_b", "fillfull_c"] {
        let (token, _) = register(&mut app, name).await;
        post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/join"),
            json!({}),
            &token,
        )
        .await;
    }
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/fill-and-start"),
        json!({"difficulty": "easy"}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["bots"], json!([]));
    assert_eq!(body["party"]["status"], "playing");
}

#[tokio::test]
async fn test_create_party_player_count_validation() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "pc_validator").await;

    // Outside 3-8, or missing from the settings: 400, and no party is created
    for settings in [
        json!({"playerCount": 2}),
        json!({"playerCount": 9}),
        json!({"allowSpectators": true}),
    ] {
        let (status, body) = post_json_auth(
            &mut app,
            "/api/party",
            json!({"name": "Bad seats", "settings": settings}),
            &token,
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    }

    // No settings at all: Node's PartySettings.createDefault()
    let (status, body) =
        post_json_auth(&mut app, "/api/party", json!({"name": "Defaults"}), &token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["party"]["settings"],
        json!({"playerCount": 5, "allowSpectators": false, "turnTimeLimit": 0})
    );

    let (_, list) = get_auth(&mut app, "/api/party", &token).await;
    let names: Vec<&str> = list["parties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Defaults"]);
}

#[tokio::test]
async fn test_create_party_name_bounds() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "name_bounds").await;
    let create = |name: String| json!({"name": name, "settings": {"playerCount": 3}});

    // Shorter than 3 characters once trimmed, or longer than 50: 400 VALIDATION_ERROR
    for name in ["P".to_string(), "  ab  ".to_string(), "x".repeat(51)] {
        let (status, body) = post_json_auth(&mut app, "/api/party", create(name), &token).await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    }

    // 3 and 50 characters are accepted; the name is stored trimmed
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        create("  abc  ".to_string()),
        &token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["party"]["name"], "abc");
    let (status, body) =
        post_json_auth(&mut app, "/api/party", create("é".repeat(50)), &token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn test_create_party_with_more_bots_than_seats_is_400() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, _) = register(&mut app, "bots_seats").await;
    let mut bots = Vec::new();
    for i in 0..8 {
        bots.push(create_bot(&state, &format!("bs_bot_{i}")).await);
    }

    // The owner and 8 bots do not fit in 8 seats, nor the owner and 3 bots in 3
    for (seats, count) in [(8, 8), (3, 3)] {
        let (status, body) = post_json_auth(
            &mut app,
            "/api/party",
            json!({"name": "Crowded", "settings": {"playerCount": seats}, "botIds": &bots[..count]}),
            &token,
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    }
    let (_, list) = get_auth(&mut app, "/api/party", &token).await;
    assert_eq!(list["parties"], json!([]), "no party is left behind");

    // 7 bots fill an 8-seat party
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Full house", "settings": {"playerCount": 8}, "botIds": &bots[..7]}),
        &token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["botsJoined"], 7);
}

#[tokio::test]
async fn test_party_timestamps_and_player_ids_are_numbers() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "types_owner").await;
    let (other, _) = register(&mut app, "types_other").await;
    let (status, created) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Typed party", "settings": {"playerCount": 4}}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(created["party"]["createdAt"].is_i64(), "{created}");
    let party_id = created["party"]["id"].as_str().unwrap().to_string();

    // Details, for a member and for a non-member of a public party
    for token in [&owner, &other] {
        let (status, details) = get_auth(&mut app, &format!("/api/party/{party_id}"), token).await;
        assert_eq!(status, StatusCode::OK, "{details}");
        let party = &details["party"];
        assert!(party["createdAt"].is_i64(), "{details}");
        assert!(party["updatedAt"].is_i64(), "{details}");
        assert_eq!(
            party["settings"],
            json!({"playerCount": 4, "allowSpectators": false, "turnTimeLimit": 0})
        );
        let player = &details["players"][0];
        assert!(player["id"].is_i64(), "{details}");
        assert!(player["joinedAt"].is_i64(), "{details}");
    }

    // The list: Unix seconds, and Node's keys (no visibility: only public parties are listed)
    for list in [
        get_auth(&mut app, "/api/party", &owner).await.1,
        request_no_auth(&mut app, "GET", "/api/party").await.1,
    ] {
        let row = &list["parties"][0];
        assert!(row["createdAt"].is_i64(), "{list}");
        assert!(row.get("visibility").is_none(), "{list}");
    }
}

#[tokio::test]
async fn test_party_with_node_written_settings() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "node_owner").await;
    let (second, _) = register(&mut app, "node_second").await;
    let (third, _) = register(&mut app, "node_third").await;
    let (late, _) = register(&mut app, "node_late").await;

    // A party row as Node's PartyRepository writes it (PartySettings.toJSON())
    let now = chrono::Utc::now().timestamp();
    sqlx::query(
        "INSERT INTO parties (id, name, owner_id, invite_code, visibility, status,
                              settings_json, current_round_id, created_at, updated_at)
         VALUES ('node-party', 'Node table', ?, 'NODE1234', 'public', 'waiting',
                 '{\"playerCount\":3,\"allowSpectators\":false,\"roundTimeLimit\":0}',
                 NULL, ?, ?)",
    )
    .bind(&owner_id)
    .bind(now)
    .bind(now)
    .execute(&state.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO party_players (party_id, user_id, player_index, joined_at)
         VALUES ('node-party', ?, 0, ?)",
    )
    .bind(&owner_id)
    .bind(now)
    .execute(&state.db)
    .await
    .unwrap();

    let (status, details) = get_auth(&mut app, "/api/party/node-party", &owner).await;
    assert_eq!(status, StatusCode::OK, "{details}");
    assert_eq!(
        details["party"]["settings"],
        json!({"playerCount": 3, "allowSpectators": false, "turnTimeLimit": 0})
    );
    assert_eq!(details["party"]["createdAt"], now);

    // Its playerCount holds: two more join, a fourth player is refused
    let join = "/api/party/node-party/join";
    for token in [&second, &third] {
        let (status, body) = post_json_auth(&mut app, join, json!({}), token).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = post_json_auth(&mut app, join, json!({}), &late).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
}

#[tokio::test]
async fn test_create_party_refuses_duplicate_bot_ids() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, _) = register(&mut app, "dup_bots").await;
    let bot = create_bot(&state, "dup_bot").await;
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Twice", "settings": {"playerCount": 4}, "botIds": [&bot, &bot]}),
        &token,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    assert_eq!(body["error"], "Duplicate bot IDs detected");
    let (_, list) = get_auth(&mut app, "/api/party", &token).await;
    assert_eq!(list["parties"], json!([]), "no party is left behind");
}

#[tokio::test]
async fn test_create_party_name_length_counts_utf16_units() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "utf16_names").await;
    let create = |name: String| json!({"name": name, "settings": {"playerCount": 3}});

    // "🎲🎲" is 2 characters but 4 UTF-16 units, JavaScript's length: accepted, as on Node
    let (status, body) =
        post_json_auth(&mut app, "/api/party", create("🎲🎲".to_string()), &token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // 25 dice are 50 units, 26 are 52
    let (status, body) =
        post_json_auth(&mut app, "/api/party", create("🎲".repeat(25)), &token).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) =
        post_json_auth(&mut app, "/api/party", create("🎲".repeat(26)), &token).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    assert_eq!(body["error"], "Party name must not exceed 50 characters");
}

#[tokio::test]
async fn test_create_party_player_count_out_of_range_message() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "pc_message").await;
    for count in [json!(300), json!(-1), json!(3.5), json!(2)] {
        let (status, body) = post_json_auth(
            &mut app,
            "/api/party",
            json!({"name": "Odd seats", "settings": {"playerCount": count}}),
            &token,
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
        assert_eq!(
            body["error"], "Player count must be between 3 and 8",
            "{count}"
        );
    }
    // A whole float is a whole number, as in JavaScript
    let (status, body) = post_json_auth(
        &mut app,
        "/api/party",
        json!({"name": "Float seats", "settings": {"playerCount": 4.0}}),
        &token,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["party"]["settings"]["playerCount"], 4);
}

/// Replay a lost race on a seat: `intruder_id` takes the lowest free seat of `party_id`
/// at once, but the seat reads miss it until an insert has collided with it, as when a
/// concurrent join commits between a player's read of the seats and its insert.
/// `party_players` becomes a view over the real table; its insert trigger records the
/// collision (`INSERT OR FAIL` keeps that record when the seat insert fails) and the
/// view shows the intruder from then on.
async fn steal_next_seat(state: &AppState, party_id: &str, intruder_id: &str) {
    sqlx::raw_sql(&format!(
        "INSERT INTO party_players (party_id, user_id, player_index, joined_at)
           SELECT '{party_id}', '{intruder_id}', MIN(free.i), 0
           FROM (SELECT 0 AS i UNION SELECT 1 UNION SELECT 2 UNION SELECT 3 UNION SELECT 4
                 UNION SELECT 5 UNION SELECT 6 UNION SELECT 7) AS free
           WHERE free.i NOT IN (SELECT player_index FROM party_players
                                WHERE party_id = '{party_id}');
         CREATE TABLE seat_race_lost (lost INTEGER);
         ALTER TABLE party_players RENAME TO party_players_real;
         CREATE VIEW party_players AS
           SELECT * FROM party_players_real
           WHERE user_id != '{intruder_id}' OR EXISTS (SELECT 1 FROM seat_race_lost);
         CREATE TRIGGER party_players_insert INSTEAD OF INSERT ON party_players
         BEGIN
           INSERT INTO seat_race_lost
             SELECT 1 WHERE EXISTS (SELECT 1 FROM party_players_real
                                    WHERE party_id = NEW.party_id
                                      AND player_index = NEW.player_index);
           INSERT OR FAIL INTO party_players_real (party_id, user_id, player_index, joined_at)
             VALUES (NEW.party_id, NEW.user_id, NEW.player_index, NEW.joined_at);
         END;"
    ))
    .execute(&state.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn test_join_that_loses_its_seat_takes_the_next_one() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "race_owner").await;
    let (joiner, _) = register(&mut app, "race_joiner").await;
    let (_, intruder_id) = register(&mut app, "race_intruder").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Race", 4).await;
    steal_next_seat(&state, &party_id, &intruder_id).await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &joiner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["playerIndex"], 2,
        "seat 1 went to the intruder: {body}"
    );
    assert_eq!(seats(&mut app, &party_id, &owner).await, vec![0, 1, 2]);
}

#[tokio::test]
async fn test_join_that_loses_the_last_seat_is_party_full() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "race_full_owner").await;
    let (second, _) = register(&mut app, "race_full_second").await;
    let (joiner, _) = register(&mut app, "race_full_joiner").await;
    let (_, intruder_id) = register(&mut app, "race_full_intruder").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Race full", 3).await;
    let join = format!("/api/party/{party_id}/join");
    let (status, body) = post_json_auth(&mut app, &join, json!({}), &second).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    steal_next_seat(&state, &party_id, &intruder_id).await;

    let (status, body) = post_json_auth(&mut app, &join, json!({}), &joiner).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
}

#[tokio::test]
async fn test_add_bot_that_loses_its_seat_takes_the_next_one() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, _) = register(&mut app, "race_bot_owner").await;
    let (_, intruder_id) = register(&mut app, "race_bot_intruder").await;
    let bot = create_bot(&state, "race_bot").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Race bot", 4).await;
    steal_next_seat(&state, &party_id, &intruder_id).await;

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/bots"),
        json!({"botId": bot}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["playerIndex"], 2, "{body}");
}

#[tokio::test]
async fn test_party_with_loosely_typed_node_settings_keeps_its_seats() {
    let (mut app, state) = create_test_app_with_state().await;
    let (owner, owner_id) = register(&mut app, "loose_owner").await;
    sqlx::query(
        "INSERT INTO parties (id, name, owner_id, invite_code, visibility, status,
                              settings_json, current_round_id, created_at, updated_at)
         VALUES ('loose-party', 'Loose', ?, 'LOOSE123', 'public', 'waiting',
                 '{\"playerCount\":6,\"allowSpectators\":1}', NULL, 1700000000, 1700000000)",
    )
    .bind(&owner_id)
    .execute(&state.db)
    .await
    .unwrap();
    let (status, details) = get_auth(&mut app, "/api/party/loose-party", &owner).await;
    assert_eq!(status, StatusCode::OK, "{details}");
    assert_eq!(
        details["party"]["settings"],
        json!({"playerCount": 6, "allowSpectators": true, "turnTimeLimit": 0})
    );
}

// ============================================================================
// Auth refusals, unknown routes and health answer Node's bodies
// ============================================================================

/// A GET with a raw Authorization header value (None: no header at all).
async fn get_with_auth_header(
    app: &mut Router,
    path: &str,
    header: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("GET").uri(path);
    if let Some(value) = header {
        builder = builder.header("Authorization", value);
    }
    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&body_bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn test_auth_missing_header_answers_missing_auth_header() {
    let mut app = create_test_app().await;
    for path in ["/api/stats/me", "/api/history", "/api/admin/users"] {
        for header in [None, Some("")] {
            let (status, body) = get_with_auth_header(&mut app, path, header).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{path} {header:?}: {body}"
            );
            assert_eq!(
                body,
                json!({"error": "Missing authorization header", "code": "MISSING_AUTH_HEADER"}),
                "{path} {header:?}"
            );
        }
    }
    let (status, body) = request_no_auth(&mut app, "POST", "/api/party").await;
    assert_error(
        status,
        &body,
        StatusCode::UNAUTHORIZED,
        "MISSING_AUTH_HEADER",
    );
}

#[tokio::test]
async fn test_auth_malformed_header_answers_invalid_auth_format() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "formatuser").await;
    let bad = [
        token.clone(),
        format!("Basic {token}"),
        format!("bearer {token}"),
        "Bearer".to_string(),
        format!("Bearer  {token}"),
        format!("Bearer {token} extra"),
    ];
    for header in bad {
        let (status, body) = get_with_auth_header(&mut app, "/api/stats/me", Some(&header)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{header}: {body}");
        assert_eq!(
            body,
            json!({
                "error": "Invalid authorization header format",
                "code": "INVALID_AUTH_FORMAT",
                "details": {"expected": "Bearer <token>"}
            }),
            "{header}"
        );
    }
    // The well-formed header with the same token gets in
    let (status, body) =
        get_with_auth_header(&mut app, "/api/stats/me", Some(&format!("Bearer {token}"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn test_auth_bad_token_answers_invalid_token() {
    let mut app = create_test_app().await;
    let (status, body) =
        get_with_auth_header(&mut app, "/api/stats/me", Some("Bearer not-a-jwt")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(
        body,
        json!({"error": "Invalid or expired token", "code": "INVALID_TOKEN"})
    );
}

#[tokio::test]
async fn test_auth_token_of_deleted_user_answers_invalid_token() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, user_id) = register(&mut app, "vanisheduser").await;
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(&user_id)
        .execute(&state.db)
        .await
        .unwrap();

    let (status, body) = get_auth(&mut app, "/api/stats/me", &token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(
        body,
        json!({"error": "Invalid or expired token", "code": "INVALID_TOKEN"})
    );
    // Behind the admin routes too: the token check comes before the admin check
    let (status, body) = get_auth(&mut app, "/api/admin/users", &token).await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "INVALID_TOKEN");
}

#[tokio::test]
async fn test_unknown_api_route_answers_route_not_found() {
    let mut app = create_test_app().await;
    for (method, path, want_path) in [
        ("GET", "/api/nope", "/api/nope"),
        ("POST", "/api/party/abc/nothing", "/api/party/abc/nothing"),
        ("GET", "/api/nope?x=1", "/api/nope"),
    ] {
        let (status, body) = request_no_auth(&mut app, method, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
        assert_eq!(
            body,
            json!({
                "error": "Not Found",
                "code": "ROUTE_NOT_FOUND",
                "path": want_path,
                "message": "The requested endpoint does not exist"
            }),
            "{method} {path}"
        );
    }
}

/// A timestamp as JavaScript's `toISOString()` writes it: UTC, milliseconds, `Z`.
fn assert_iso_timestamp(value: &Value) {
    let text = value.as_str().expect("timestamp is a string");
    assert!(
        chrono::DateTime::parse_from_rfc3339(text).is_ok() && text.ends_with('Z'),
        "{text}"
    );
    assert_eq!(text.len(), "2026-09-24T12:00:00.000Z".len(), "{text}");
}

#[tokio::test]
async fn test_api_health_answers_status_timestamp_uptime() {
    let mut app = create_test_app().await;
    let (status, body) = request_no_auth(&mut app, "GET", "/api/health").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.as_object().unwrap().len(), 3, "{body}");
    assert_eq!(body["status"], "ok");
    assert_iso_timestamp(&body["timestamp"]);
    assert!(body["uptime"].as_f64().unwrap() >= 0.0, "{body}");
}

#[tokio::test]
async fn test_root_health_and_unknown_root_path_answer_nodes_bodies() {
    // create_test_app is api::build_app, the router main.rs serves
    let mut app = create_test_app().await;

    let (status, body) = request_no_auth(&mut app, "GET", "/health").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.as_object().unwrap().len(), 3, "{body}");
    assert_eq!(body["status"], "ok");
    assert_eq!(body["api"], "v2 (Clean Architecture)");
    assert_iso_timestamp(&body["timestamp"]);

    let (status, body) = request_no_auth(&mut app, "GET", "/nowhere").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "ROUTE_NOT_FOUND");
    assert_eq!(body["path"], "/nowhere");
}

mod cors {
    //! `ALLOWED_ORIGINS` (`infrastructure/cors.rs`): the origins CORS answers, every origin
    //! when unset. The value is parsed here rather than set in the environment, which the
    //! tests running in parallel share.
    use super::*;
    use axum::http::{header, HeaderMap};
    use zapzap_backend::infrastructure::cors::AllowedOrigins;

    /// `build_app` with `ALLOWED_ORIGINS` set to `value` (`None`: unset)
    async fn app_with_origins(value: Option<&str>) -> Router {
        std::env::set_var("DATABASE_URL", "sqlite::memory:");
        std::env::set_var("JWT_SECRET", "test-secret-key");
        let mut state = AppState::new().await.expect("Failed to create app state");
        state.allowed_origins = AllowedOrigins::parse(value).expect("ALLOWED_ORIGINS");
        api::build_app(Arc::new(state))
    }

    /// Sends `method path` with these headers; answers the status and the headers
    async fn send(
        app: &mut Router,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap) {
        let mut builder = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let response = ServiceExt::<Request<Body>>::ready(app)
            .await
            .unwrap()
            .call(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        (response.status(), response.headers().clone())
    }

    /// A browser's preflight for a cross-origin `POST /api/auth/login` with a JSON body
    async fn preflight(app: &mut Router, origin: &str) -> (StatusCode, HeaderMap) {
        send(
            app,
            "OPTIONS",
            "/api/auth/login",
            &[
                ("Origin", origin),
                ("Access-Control-Request-Method", "POST"),
                (
                    "Access-Control-Request-Headers",
                    "content-type,authorization",
                ),
            ],
        )
        .await
    }

    /// The preflight's `Access-Control-Request-Headers` granted by name, never as `*`
    fn assert_allows_the_requested_headers(headers: &HeaderMap) {
        let allowed = headers[header::ACCESS_CONTROL_ALLOW_HEADERS]
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        let allowed: Vec<&str> = allowed.split(',').map(str::trim).collect();
        assert!(allowed.contains(&"authorization"), "{allowed:?}");
        assert!(allowed.contains(&"content-type"), "{allowed:?}");
        assert!(!allowed.contains(&"*"), "{allowed:?}");
    }

    fn allow_origin(headers: &HeaderMap) -> Option<&str> {
        headers
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .map(|v| v.to_str().unwrap())
    }

    #[tokio::test]
    async fn test_cors_allowed_origins_grants_the_listed_origin_only() {
        let mut app = app_with_origins(Some("https://a.example")).await;

        let (status, headers) = preflight(&mut app, "https://a.example").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), Some("https://a.example"));
        assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_METHODS], "*");
        // The headers asked for, by name: `*` never covers `Authorization` (Fetch standard)
        assert_allows_the_requested_headers(&headers);

        let (_, headers) = preflight(&mut app, "https://b.example").await;
        assert_eq!(allow_origin(&headers), None, "{headers:?}");
        // A look-alike of the listed origin is another origin
        let (_, headers) = preflight(&mut app, "https://a.example.evil").await;
        assert_eq!(allow_origin(&headers), None, "{headers:?}");
        let (_, headers) = preflight(&mut app, "http://a.example").await;
        assert_eq!(allow_origin(&headers), None, "{headers:?}");
    }

    #[tokio::test]
    async fn test_cors_allowed_origins_still_serves_requests_without_a_grant() {
        let mut app = app_with_origins(Some("https://a.example")).await;

        // The Android app and a same-origin GET send no Origin: served as before
        let (status, headers) = send(&mut app, "GET", "/api/health", &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), None);

        // The listed origin reads the answer
        let (status, headers) = send(
            &mut app,
            "GET",
            "/api/health",
            &[("Origin", "https://a.example")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), Some("https://a.example"));
        let vary = headers[header::VARY].to_str().unwrap().to_ascii_lowercase();
        assert!(vary.contains("origin"), "{vary}");

        // Another origin is served too, without the grant: the browser withholds the answer
        let (status, headers) = send(
            &mut app,
            "GET",
            "/api/health",
            &[("Origin", "https://b.example")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), None);
    }

    #[tokio::test]
    async fn test_cors_unset_allowed_origins_answers_every_origin() {
        let mut app = app_with_origins(None).await;

        let (status, headers) = preflight(&mut app, "https://b.example").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), Some("*"));
        assert_allows_the_requested_headers(&headers);

        // A `*` among listed origins answers every origin too
        let mut app = app_with_origins(Some("https://a.example,*")).await;
        let (_, headers) = preflight(&mut app, "https://b.example").await;
        assert_eq!(allow_origin(&headers), Some("*"));

        let mut app = app_with_origins(None).await;
        let (status, headers) = send(
            &mut app,
            "GET",
            "/api/health",
            &[("Origin", "http://localhost:8080")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(allow_origin(&headers), Some("*"));
    }
}

/// Node routes by method and path together, so a served path asked with another method
/// falls through to its 404 like an unknown path; axum's bare 405 must not show.
#[tokio::test]
async fn test_unserved_method_answers_route_not_found() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "methoduser").await;
    for (method, path) in [
        ("PUT", "/api/party"),
        // Only POST is behind auth_middleware there: no 401 for a GET, as on Node
        ("GET", "/api/party/some-party/join"),
        ("PATCH", "/api/game/some-party/play"),
        ("PUT", "/api/bots"),
        ("POST", "/api/stats/leaderboard"),
        ("DELETE", "/api/health"),
        ("POST", "/health"),
        ("POST", "/suscribeupdate"),
    ] {
        let (status, body) = request_no_auth(&mut app, method, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
        assert_eq!(body["code"], "ROUTE_NOT_FOUND", "{method} {path}");
        assert_eq!(body["path"], path, "{method} {path}");
    }
    // With a token too
    let (status, body) = send_raw(&mut app, "PUT", "/api/party", "", None, Some(&token)).await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "ROUTE_NOT_FOUND");
}

/// Node checks the token and the admin flag on every `/api/admin` path before routing
/// (its admin router's `router.use`): only an admin learns that a path does not exist.
#[tokio::test]
async fn test_unknown_admin_path_is_behind_auth_and_admin() {
    let (mut app, state) = create_test_app_with_state().await;
    let (user, _) = register(&mut app, "plainadminprobe").await;
    let (admin, admin_id) = register(&mut app, "realadminprobe").await;
    sqlx::query("UPDATE users SET is_admin = 1 WHERE id = ?")
        .bind(&admin_id)
        .execute(&state.db)
        .await
        .unwrap();

    for (method, path) in [
        ("GET", "/api/admin/nope"),
        ("GET", "/api/admin/users/someone/nothing"),
        // A served path with an unserved method
        ("PUT", "/api/admin/users"),
    ] {
        let (status, body) = request_no_auth(&mut app, method, path).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}: {body}");
        assert_eq!(body["code"], "MISSING_AUTH_HEADER", "{method} {path}");

        let (status, body) = send_raw(&mut app, method, path, "", None, Some(&user)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {body}");
        assert_eq!(body["code"], "ADMIN_REQUIRED", "{method} {path}");

        let (status, body) = send_raw(&mut app, method, path, "", None, Some(&admin)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
        assert_eq!(body["code"], "ROUTE_NOT_FOUND", "{method} {path}");
        assert_eq!(body["path"], path, "{method} {path}");
    }
}

// ============================================================================
// GET /state and POST /nextRound answer Node's shapes
// ============================================================================

/// The keys of a JSON object, sorted
fn keys_of(v: &Value) -> Vec<String> {
    let mut keys: Vec<String> = v
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

async fn game_state(app: &mut Router, party_id: &str, token: &str) -> Value {
    let (status, body) = get_auth(app, &format!("/api/game/{party_id}/state"), token).await;
    assert_eq!(status, StatusCode::OK, "state: {body}");
    body
}

#[tokio::test]
async fn test_state_sends_nodes_always_present_keys() {
    let (mut app, _state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "sk").await;

    let body = game_state(&mut app, &party_id, &tokens[0]).await;
    assert!(body["party"]["currentRoundId"].is_string(), "{body}");
    assert_eq!(body["gameState"]["wasCounterActed"], false, "{body}");
    assert_eq!(body["gameState"]["gameFinished"], false, "{body}");
    // Node's players are {playerIndex, userId, username}
    for p in body["players"].as_array().unwrap() {
        assert_eq!(keys_of(p), ["playerIndex", "userId", "username"], "{p}");
    }
    // No move yet this round
    assert!(body["gameState"]["lastAction"].is_null(), "{body}");
}

#[tokio::test]
async fn test_state_last_action_of_select_play_and_draw() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "la").await;
    let url = |a: &str| format!("/api/game/{party_id}/{a}");

    // selectHandSize: {type, playerIndex, handSize}, no timestamp (as Node)
    let starter = game_state(&mut app, &party_id, &tokens[0]).await["gameState"]["currentTurn"]
        .as_u64()
        .unwrap() as usize;
    let (status, body) = post_json_auth(
        &mut app,
        &url("selectHandSize"),
        json!({"handSize": 5}),
        &tokens[starter],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let la = &game_state(&mut app, &party_id, &tokens[0]).await["gameState"]["lastAction"];
    assert_eq!(
        *la,
        json!({"type": "selectHandSize", "playerIndex": starter, "handSize": 5})
    );

    // play: {type, playerIndex, cardIds, timestamp}
    let hands: [&[u8]; 3] = [
        &[0, 1, 2, 3, 4],
        &[13, 14, 15, 16, 17],
        &[26, 27, 28, 29, 30],
    ];
    set_game_state(&state, &party_id, &hands, &[0, 0, 0], 0, GameAction::Play).await;
    set_piles(&state, &party_id, &[40], false).await;
    let (status, body) =
        post_json_auth(&mut app, &url("play"), json!({"cardIds": [4]}), &tokens[0]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let la = game_state(&mut app, &party_id, &tokens[1]).await["gameState"]["lastAction"].clone();
    assert_eq!(
        keys_of(&la),
        ["cardIds", "playerIndex", "timestamp", "type"],
        "{la}"
    );
    assert_eq!(la["type"], "play");
    assert_eq!(la["playerIndex"], 0);
    assert_eq!(la["cardIds"], json!([4]));
    assert!(
        la["timestamp"].as_u64().unwrap() > 1_600_000_000_000,
        "{la}"
    );

    // draw from the deck: {type, playerIndex, source, deckReshuffled, timestamp} — the
    // card drawn stays secret (Node's cardId leak is not copied)
    let (status, body) = post_json_auth(
        &mut app,
        &url("draw"),
        json!({"source": "deck"}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let la = game_state(&mut app, &party_id, &tokens[1]).await["gameState"]["lastAction"].clone();
    assert_eq!(
        keys_of(&la),
        [
            "deckReshuffled",
            "playerIndex",
            "source",
            "timestamp",
            "type"
        ],
        "{la}"
    );
    assert_eq!(la["type"], "draw");
    assert_eq!(la["playerIndex"], 0);
    assert_eq!(la["source"], "deck");
    assert_eq!(la["deckReshuffled"], false);
    assert!(
        la.get("cardId").is_none(),
        "a deck draw names no card: {la}"
    );

    // draw from the played pile: the card taken is on the table for all, and named
    let (status, body) =
        post_json_auth(&mut app, &url("play"), json!({"cardIds": [17]}), &tokens[1]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post_json_auth(
        &mut app,
        &url("draw"),
        json!({"source": "played", "cardId": 4}),
        &tokens[1],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let la = game_state(&mut app, &party_id, &tokens[2]).await["gameState"]["lastAction"].clone();
    assert_eq!(la["type"], "draw");
    assert_eq!(la["playerIndex"], 1);
    assert_eq!(la["source"], "played");
    assert_eq!(la["cardId"], 4);
    assert_eq!(la["deckReshuffled"], false);
}

#[tokio::test]
async fn test_state_last_action_of_a_reshuffling_draw() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "rs").await;
    let hands: [&[u8]; 3] = [&[0, 1, 2], &[13, 14, 15], &[26, 27, 28]];
    set_game_state(&state, &party_id, &hands, &[0, 0, 0], 0, GameAction::Draw).await;
    let mut gs = state
        .party_repo
        .get_game_state(&party_id)
        .await
        .unwrap()
        .unwrap();
    gs.deck.clear();
    gs.discard_pile = vec![40, 41, 42];
    state
        .party_repo
        .save_game_state(&party_id, &gs)
        .await
        .unwrap();

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/draw"),
        json!({"source": "deck"}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let la = game_state(&mut app, &party_id, &tokens[0]).await["gameState"]["lastAction"].clone();
    assert_eq!(la["source"], "deck");
    assert_eq!(la["deckReshuffled"], true, "{la}");
}

#[tokio::test]
async fn test_state_last_action_of_a_zapzap() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "lz").await;

    // Player 1 calls with 3 points, player 0 ties: counteracted by seat 0, which Node's
    // `counterActedByPlayerIndex || null` turns into null; Rust answers 0
    let hands: [&[u8]; 3] = [&[0, 1], &[13, 14], &[26, 27, 28]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 20, 30],
        1,
        GameAction::Play,
    )
    .await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/zapzap"),
        json!({}),
        &tokens[1],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let body = game_state(&mut app, &party_id, &tokens[0]).await;
    let gs = &body["gameState"];
    let la = &gs["lastAction"];
    assert_eq!(
        keys_of(la),
        [
            "callerHandPoints",
            "counterActedByPlayerIndex",
            "playerIndex",
            "roundScores",
            "timestamp",
            "type",
            "wasCounterActed"
        ],
        "{la}"
    );
    assert_eq!(la["type"], "zapzap");
    assert_eq!(la["playerIndex"], 1);
    assert_eq!(la["wasCounterActed"], true);
    assert_eq!(la["counterActedByPlayerIndex"], 0);
    assert_eq!(la["callerHandPoints"], 3);
    assert_eq!(la["roundScores"], json!({"0": 0, "1": 13, "2": 6}));
    assert_eq!(gs["wasCounterActed"], true);
    assert_eq!(gs["counterActedByPlayerIndex"], 0);
    assert_eq!(gs["roundScores"], la["roundScores"]);
    assert_eq!(gs["gameFinished"], false);
}

#[tokio::test]
async fn test_next_round_answers_nodes_keys() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "nr").await;
    let players = state.party_repo.get_party_players(&party_id).await.unwrap();
    let user_of = |i: u8| {
        players
            .iter()
            .find(|p| p.player_index == i)
            .unwrap()
            .user_id
            .clone()
    };

    // A finished round, player 1 out past 100
    let hands: [&[u8]; 3] = [&[0], &[13], &[26]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 120, 30],
        0,
        GameAction::Finished,
    )
    .await;
    let mut gs = state
        .party_repo
        .get_game_state(&party_id)
        .await
        .unwrap()
        .unwrap();
    gs.eliminate_player(1);
    state
        .party_repo
        .save_game_state(&party_id, &gs)
        .await
        .unwrap();

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/nextRound"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        keys_of(&body),
        [
            "eliminatedPlayers",
            "gameFinished",
            "round",
            "scores",
            "startingPlayer",
            "success"
        ],
        "{body}"
    );
    assert_eq!(body["gameFinished"], false);
    assert_eq!(keys_of(&body["round"]), ["id", "roundNumber", "status"]);
    assert_eq!(body["round"]["status"], "active");
    assert_eq!(body["scores"], json!({"0": 10, "1": 120, "2": 30}));
    assert_eq!(
        body["eliminatedPlayers"],
        json!([{"userId": user_of(1), "playerIndex": 1, "score": 120}])
    );
}

#[tokio::test]
async fn test_next_round_at_the_end_of_the_game_answers_nodes_keys() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "ng").await;
    let players = state.party_repo.get_party_players(&party_id).await.unwrap();
    let user_of = |i: u8| {
        players
            .iter()
            .find(|p| p.player_index == i)
            .unwrap()
            .user_id
            .clone()
    };

    // Players 1 and 2 out: player 0 wins
    let hands: [&[u8]; 3] = [&[0], &[13], &[26]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 120, 130],
        0,
        GameAction::Finished,
    )
    .await;
    let mut gs = state
        .party_repo
        .get_game_state(&party_id)
        .await
        .unwrap()
        .unwrap();
    gs.eliminate_player(1);
    gs.eliminate_player(2);
    state
        .party_repo
        .save_game_state(&party_id, &gs)
        .await
        .unwrap();

    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/nextRound"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        keys_of(&body),
        [
            "eliminatedPlayers",
            "finalScores",
            "gameFinished",
            "success",
            "winner"
        ],
        "{body}"
    );
    assert_eq!(body["gameFinished"], true);
    assert_eq!(
        body["winner"],
        json!({"userId": user_of(0), "playerIndex": 0, "score": 10})
    );
    assert_eq!(body["finalScores"], json!({"0": 10, "1": 120, "2": 130}));
    assert_eq!(
        body["eliminatedPlayers"],
        json!([
            {"userId": user_of(1), "playerIndex": 1, "score": 120},
            {"userId": user_of(2), "playerIndex": 2, "score": 130}
        ])
    );

    // The branch finished the party: a second call is refused, the results saved once
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/nextRound"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "INVALID_PARTY_STATE",
    );
    assert_eq!(game_results_rows(&state, &party_id).await, 1);
}

async fn game_results_rows(state: &AppState, party_id: &str) -> i64 {
    let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM game_results WHERE party_id = ?")
        .bind(party_id)
        .fetch_one(&state.db)
        .await
        .unwrap();
    rows
}

#[tokio::test]
async fn test_next_round_after_the_game_ending_zapzap_is_refused() {
    let (mut app, state) = create_test_app_with_state().await;
    let (party_id, tokens) = started_party(&mut app, "ge").await;

    // Player 0 calls with 3 points; players 1 and 2 go past 100: the zapzap ends the game
    let hands: [&[u8]; 3] = [&[0, 1], &[13, 14, 15, 16, 17], &[26, 27, 28, 29, 30]];
    set_game_state(
        &state,
        &party_id,
        &hands,
        &[10, 95, 95],
        0,
        GameAction::Play,
    )
    .await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/zapzap"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["gameFinished"], true);
    assert_eq!(game_results_rows(&state, &party_id).await, 1);

    // The party is over: nextRound's game-over branch is not reached
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/nextRound"),
        json!({}),
        &tokens[0],
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "INVALID_PARTY_STATE",
    );
    assert_eq!(game_results_rows(&state, &party_id).await, 1);
}

// ============================================================================
// The last items of the former Node/Rust comparison: Node's answers to a bad set-admin
// body, a join of a full started party and a delete by a non-member
// ============================================================================

#[tokio::test]
async fn test_admin_set_admin_bad_body_answers_nodes_400() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "badbodyadmin").await;
    let (_, user_id) = register(&mut app, "badbodytarget").await;
    let path = format!("/api/admin/users/{user_id}/admin");
    let want = json!({ "success": false, "error": "isAdmin must be a boolean" });

    // A mistyped field, a missing one, and malformed JSON: Node's 400, not axum's 422
    for body in [r#"{"isAdmin":"yes"}"#, "{}", "{not json"] {
        let (status, got) = send_raw(
            &mut app,
            "POST",
            &path,
            body,
            Some("application/json"),
            Some(&admin),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {got}");
        assert_eq!(got, want, "{body}");
    }
}

#[tokio::test]
async fn test_join_full_started_party_answers_party_full() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "fullstart_a").await;
    let party_id = create_party_with_seats(&mut app, &owner, "Full started", 3).await;
    for name in ["fullstart_b", "fullstart_c"] {
        let (token, _) = register(&mut app, name).await;
        let (status, body) = post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/join"),
            json!({}),
            &token,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "join: {body}");
    }
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");

    // Node checked a full party before anything else
    let (late, _) = register(&mut app, "fullstart_d").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &late,
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_FULL");
}

#[tokio::test]
async fn test_delete_party_by_a_non_member_answers_not_in_party() {
    let mut app = create_test_app().await;
    let (owner, _) = register(&mut app, "nonmember_owner").await;
    let (outsider, _) = register(&mut app, "nonmember_out").await;
    let waiting_id = create_party(&mut app, &owner, "Not yours").await;
    let (playing_id, tokens) = started_party(&mut app, "nonmember_game").await;

    // Node's order: membership first, whatever the party's state
    for party_id in [&waiting_id, &playing_id] {
        let path = format!("/api/party/{party_id}");
        let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&outsider)).await;
        assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_IN_PARTY");
    }

    // Then the owner (or the only human): a member who is neither, even during a game
    let path = format!("/api/party/{playing_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&tokens[1])).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_AUTHORIZED");
}

/// The user ids `GET /api/players/connected` lists
async fn connected_ids(app: &mut Router, token: &str) -> Vec<String> {
    let (status, body) = get_auth(app, "/api/players/connected", token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["userId"].as_str().unwrap().to_string())
        .collect()
}

/// The `userConnected` / `userDisconnected` events of `user_id` broadcast so far
fn presence_events(
    events: &mut async_broadcast::Receiver<zapzap_backend::infrastructure::app_state::GameEvent>,
    user_id: &str,
) -> Vec<String> {
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        let presence =
            event.event_type == "userConnected" || event.event_type == "userDisconnected";
        if presence && event.user_id.as_deref() == Some(user_id) {
            seen.push(event.event_type);
        }
    }
    seen
}

#[tokio::test]
async fn test_sse_disconnect_unlists_the_user_after_the_last_stream() {
    let (mut app, state) = create_test_app_with_state().await;
    let (alice, alice_id) = register(&mut app, "presalice").await;
    let (bob, _) = register(&mut app, "presbob").await;
    let mut events = state.event_sender.new_receiver();

    // One stream: alice is listed, and her arrival broadcast
    let (_, first) = open_sse(&mut app, Some(&alice)).await;
    assert!(connected_ids(&mut app, &bob).await.contains(&alice_id));
    assert_eq!(presence_events(&mut events, &alice_id), ["userConnected"]);

    // A second stream (another tab, a reconnection) is no new arrival, and keeps her status
    state.session_manager.update_status(
        &alice_id,
        zapzap_backend::infrastructure::services::SessionStatus::Game,
        Some("some-party".to_string()),
    );
    let (_, mut second) = open_sse(&mut app, Some(&alice)).await;
    read_sse_until(&mut second, "Connected to SSE stream").await;
    assert!(presence_events(&mut events, &alice_id).is_empty());

    // The client drops its first stream: she stays listed, with her status
    drop(first);
    assert!(connected_ids(&mut app, &bob).await.contains(&alice_id));
    let session = state.session_manager.get_session(&alice_id).unwrap();
    assert_eq!(session.status.as_str(), "game");
    assert!(presence_events(&mut events, &alice_id).is_empty());

    // It drops the last one: she is gone, and her departure broadcast once
    drop(second);
    assert!(!connected_ids(&mut app, &bob).await.contains(&alice_id));
    assert_eq!(
        presence_events(&mut events, &alice_id),
        ["userDisconnected"]
    );

    // An anonymous stream registers nobody
    let before = state.session_manager.count();
    let (_, anonymous) = open_sse(&mut app, None).await;
    drop(anonymous);
    assert_eq!(state.session_manager.count(), before);
}

#[tokio::test]
async fn test_only_human_deletes_a_playing_party_against_bots() {
    let (mut app, state) = create_test_app_with_state().await;
    let (human, _) = register(&mut app, "solo_human").await;
    let party_id = create_party_with_seats(&mut app, &human, "Solo vs bots", 3).await;
    for name in ["solo_bot1", "solo_bot2"] {
        let bot_id = create_bot(&state, name).await;
        let (status, body) = post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/bots"),
            json!({"botId": bot_id}),
            &human,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "add bot: {body}");
    }
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &human,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    // Let the bots' loop take the party, as a game in progress does
    zapzap_backend::application::bot::trigger_bot_turns(&state, &party_id)
        .await
        .unwrap();

    let path = format!("/api/party/{party_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&human)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["deletedPartyId"], party_id.as_str());

    // The party, its game state and its bot loop are gone
    assert!(state
        .party_repo
        .find_by_id(&party_id)
        .await
        .unwrap()
        .is_none());
    assert!(state
        .party_repo
        .get_game_state(&party_id)
        .await
        .unwrap()
        .is_none());
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while state.bot_runner.party_count() > 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the deleted party's bots are still kept"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    // An owner with another human in a playing party still waits for its end
    let (owner, _) = register(&mut app, "duo_owner").await;
    let (other, _) = register(&mut app, "duo_other").await;
    let duo_id = create_party_with_seats(&mut app, &owner, "Duo and a bot", 3).await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{duo_id}/join"),
        json!({}),
        &other,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    let bot_id = create_bot(&state, "duo_bot").await;
    post_json_auth(
        &mut app,
        &format!("/api/party/{duo_id}/bots"),
        json!({"botId": bot_id}),
        &owner,
    )
    .await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{duo_id}/start"),
        json!({}),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    let path = format!("/api/party/{duo_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&owner)).await;
    assert_error(status, &body, StatusCode::CONFLICT, "PARTY_PLAYING");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&other)).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "NOT_AUTHORIZED");
}

// ========== Seeding (`zapzap-backend seed [--demo]`) ==========

#[tokio::test]
async fn test_seed_twice_on_an_empty_database_creates_each_bot_once() {
    use zapzap_backend::infrastructure::database::seed::{self, SEED_BOTS};

    // A file that does not exist yet: the seed creates it and its schema
    let path = std::env::temp_dir().join(format!("zapzap-seed-{}.db", uuid::Uuid::new_v4()));
    let db = seed::open(path.to_str().unwrap()).await.unwrap();

    let first = seed::seed(&db, false).await.unwrap();
    assert_eq!(first.created.len(), SEED_BOTS.len());
    assert!(first.existing.is_empty());

    let second = seed::seed(&db, false).await.unwrap();
    assert!(
        second.created.is_empty(),
        "second seed created {:?}",
        second.created
    );
    assert_eq!(second.existing.len(), SEED_BOTS.len());

    for (username, difficulty) in SEED_BOTS {
        let rows: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT user_type, bot_difficulty FROM users WHERE username = ?")
                .bind(username)
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(
            rows,
            vec![("bot".to_string(), Some(difficulty.as_str().to_string()))],
            "{username}"
        );
    }
    // No demo user without --demo
    let humans: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE user_type = 'human'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(humans, 0);

    db.close().await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn test_seed_with_demo_users_lets_a_demo_user_log_in_with_demo123() {
    use zapzap_backend::infrastructure::database::seed::{self, DEMO_USERS};
    let (mut app, state) = create_test_app_with_state().await;

    seed::seed(&state.db, true).await.unwrap();
    let again = seed::seed(&state.db, true).await.unwrap();
    assert!(
        again.created.is_empty(),
        "second seed created {:?}",
        again.created
    );

    for username in DEMO_USERS {
        let (status, body) = post_json(
            &mut app,
            "/api/auth/login",
            json!({ "username": username, "password": "demo123" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{username}: {body}");
        assert_eq!(body["user"]["username"], username);
        assert!(body["token"].is_string());
    }
}

// ========== `zapzap-backend reset-password <username>` ==========

#[tokio::test]
async fn test_reset_password_logs_in_with_the_new_password_and_the_old_one_answers_401() {
    use zapzap_backend::infrastructure::database::reset_password::{reset_password, ResetOutcome};

    let (mut app, state) = create_test_app_with_state().await;
    register(&mut app, "resetme").await;

    let outcome = reset_password(&state.db, "resetme", "a-brand-new-password")
        .await
        .unwrap();
    assert_eq!(outcome, ResetOutcome::Reset);

    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({ "username": "resetme", "password": "a-brand-new-password" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["username"], "resetme");

    // The password `register` set (`password123`) no longer works
    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({ "username": "resetme", "password": "password123" }),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::UNAUTHORIZED,
        "INVALID_CREDENTIALS",
    );
}

#[tokio::test]
async fn test_reset_password_of_an_unknown_username_answers_not_found() {
    use zapzap_backend::infrastructure::database::reset_password::{reset_password, ResetOutcome};

    let (_app, state) = create_test_app_with_state().await;
    let outcome = reset_password(&state.db, "nobody-here", "whatever-password")
        .await
        .unwrap();
    assert_eq!(outcome, ResetOutcome::NotFound);
}

// ============================================================================
// A player deletes their own account (DELETE /api/auth/me)
// ============================================================================

/// DELETE /api/auth/me with a JSON body
async fn delete_me(app: &mut Router, token: &str, body: Value) -> (StatusCode, Value) {
    send_raw(
        app,
        "DELETE",
        "/api/auth/me",
        &body.to_string(),
        Some("application/json"),
        Some(token),
    )
    .await
}

#[tokio::test]
async fn test_delete_own_account_then_its_token_is_refused() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, user_id) = register(&mut app, "leaving").await;

    // Unconfirmed or wrongly confirmed: 400 / 403 (not 401, which signs the client out),
    // and nothing is deleted
    let (status, body) = delete_me(&mut app, &token, json!({})).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "MISSING_CONFIRMATION",
    );
    let (status, body) = delete_me(&mut app, &token, json!({"password": "wrong-one"})).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "INVALID_PASSWORD");
    assert!(state
        .user_repo
        .find_by_id(&user_id)
        .await
        .unwrap()
        .is_some());
    let (status, _) = get_auth(&mut app, "/api/history", &token).await;
    assert_eq!(status, StatusCode::OK);

    // Without a token: the usual 401
    let (status, _) = send_raw(&mut app, "DELETE", "/api/auth/me", "{}", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = delete_me(&mut app, &token, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"success": true, "deletedUserId": user_id}));
    assert!(state
        .user_repo
        .find_by_id(&user_id)
        .await
        .unwrap()
        .is_none());

    // The token names nobody now, the password opens nothing, the name is free again
    let (status, body) = get_auth(&mut app, "/api/history", &token).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, _) = delete_me(&mut app, &token, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": "leaving", "password": "password123"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    register(&mut app, "leaving").await;
}

#[tokio::test]
async fn test_deleted_player_stays_anonymised_in_the_others_history() {
    let (mut app, state) = create_test_app_with_state().await;
    let (leaver, leaver_id) = register(&mut app, "gonewinner").await;
    let (stayer, stayer_id) = register(&mut app, "stayer").await;
    // The leaver owns the party and won it: the deepest ties a user has to a game
    let party_id = create_party(&mut app, &leaver, "Shared table").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &stayer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    finish_party(&state, &party_id).await;
    let results = [
        (leaver_id.as_str(), 3, 1, true),
        (stayer_id.as_str(), 40, 2, false),
    ];
    record_finished_game(&state, &party_id, &leaver_id, &results, false, 1700000300).await;
    for (user_id, index) in [(&leaver_id, 0), (&stayer_id, 1)] {
        sqlx::query(
            "INSERT INTO round_scores (party_id, round_number, user_id, player_index,
                 score_this_round, total_score_after, hand_points, created_at)
             VALUES (?, 1, ?, ?, 3, 3, 3, 1700000300)",
        )
        .bind(&party_id)
        .bind(user_id)
        .bind(index)
        .execute(&state.db)
        .await
        .unwrap();
    }

    let (status, body) = delete_me(&mut app, &leaver, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The stayer's history still lists the game, the leaver under an anonymous user
    let (status, body) = get_auth(&mut app, "/api/history", &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let games = body["games"].as_array().unwrap();
    assert_eq!(games.len(), 1, "{body}");
    let anon_id = games[0]["winnerUserId"].as_str().unwrap().to_string();
    assert!(anon_id.starts_with("deleted-"), "{body}");
    assert_ne!(games[0]["winnerUsername"], "gonewinner");
    assert_eq!(games[0]["partyId"], party_id.as_str());
    assert_eq!(games[0]["userPlacement"], 2);

    let (status, body) = get_auth(&mut app, &format!("/api/history/{party_id}"), &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text = body.to_string();
    assert!(!text.contains("gonewinner"), "{body}");
    assert!(!text.contains(&leaver_id), "{body}");
    assert!(text.contains(&anon_id), "{body}");
    assert!(text.contains("stayer"), "{body}");

    // Nothing of the leaver remains under their id
    for (table, column) in [
        ("parties", "owner_id"),
        ("party_players", "user_id"),
        ("round_scores", "user_id"),
        ("game_results", "winner_user_id"),
        ("player_game_results", "user_id"),
    ] {
        let left: i64 =
            sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE {column} = ?"))
                .bind(&leaver_id)
                .fetch_one(&state.db)
                .await
                .unwrap();
        assert_eq!(left, 0, "{table}.{column}");
    }

    // The anonymous user is no account: not on the leaderboard, not in the admin lists,
    // and nobody can sign in as it
    let (status, body) =
        request_no_auth(&mut app, "GET", "/api/stats/leaderboard?minGames=1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.to_string().contains("deleted-"), "{body}");
    assert!(state
        .user_repo
        .find_all_humans(50, 0)
        .await
        .unwrap()
        .iter()
        .all(|u| !u.id.starts_with("deleted-")));
    let (status, _) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": anon_id, "password": "password123"}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_delete_account_seated_in_a_waiting_party_is_409() {
    let (mut app, state) = create_test_app_with_state().await;

    // Owner of a waiting party
    let (owner, owner_id) = register(&mut app, "waitowner").await;
    let party_id = create_party(&mut app, &owner, "Waiting table").await;
    let (status, body) = delete_me(&mut app, &owner, json!({"password": "password123"})).await;
    assert_error(status, &body, StatusCode::CONFLICT, "ACTIVE_PARTY");
    assert!(state
        .user_repo
        .find_by_id(&owner_id)
        .await
        .unwrap()
        .is_some());

    // Seated, not owner, in a waiting party
    let (guest, guest_id) = register(&mut app, "waitguest").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &guest,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    let (status, body) = delete_me(&mut app, &guest, json!({"password": "password123"})).await;
    assert_error(status, &body, StatusCode::CONFLICT, "ACTIVE_PARTY");
    assert!(state
        .user_repo
        .find_by_id(&guest_id)
        .await
        .unwrap()
        .is_some());
}

/// Read an SSE body until the server ends it; returns everything read. Fails when the
/// stream is still open after 10 s.
async fn read_sse_to_end(body: &mut Body) -> String {
    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let frame = tokio::time::timeout_at(deadline, body.frame())
            .await
            .unwrap_or_else(|_| panic!("the SSE stream is still open after 10 s; read: {text}"));
        match frame {
            Some(Ok(frame)) => {
                if let Ok(data) = frame.into_data() {
                    text.push_str(&String::from_utf8_lossy(&data));
                }
            }
            Some(Err(_)) | None => return text,
        }
    }
}

#[tokio::test]
async fn test_delete_account_forfeits_the_seat_and_the_game_goes_on() {
    let (mut app, state) = create_test_app_with_state().await;
    // Seats: the leaver (owner) 0, a human 1, a bot 2
    let (leaver, leaver_id) = register(&mut app, "forfeiter").await;
    let (stayer, stayer_id) = register(&mut app, "playson").await;
    let party_id = create_party(&mut app, &leaver, "Forfeit table").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &stayer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    let bot_id = create_bot(&state, "forfeitbot").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/bots"),
        json!({"botId": bot_id}),
        &leaver,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "add bot: {body}");
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &leaver,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    // The leaver is to play
    set_game_state(
        &state,
        &party_id,
        &[&[0, 1, 2, 3], &[4, 5, 6, 7], &[8, 9, 10, 11]],
        &[10, 20, 30],
        0,
        GameAction::Play,
    )
    .await;
    let (_, mut stayer_stream) = open_sse(&mut app, Some(&stayer)).await;
    read_sse_until(&mut stayer_stream, "connected").await;

    let (status, body) = delete_me(&mut app, &leaver, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(state
        .user_repo
        .find_by_id(&leaver_id)
        .await
        .unwrap()
        .is_none());

    // The others hear of it; the seat is out, the human after it is to play
    let events = read_sse_until(&mut stayer_stream, "playerForfeited").await;
    assert!(events.contains(r#""playerIndex":0"#), "{events}");
    let body = game_state(&mut app, &party_id, &stayer).await;
    assert_eq!(body["party"]["status"], "playing", "{body}");
    assert_eq!(body["gameState"]["eliminatedPlayers"], json!([0]), "{body}");
    assert_eq!(body["gameState"]["currentTurn"], 1, "{body}");
    assert_eq!(body["gameState"]["currentAction"], "play", "{body}");
    assert_eq!(body["gameState"]["scores"]["0"], 10, "{body}");
    // Its hand left play: the seat holds no card
    assert_eq!(body["gameState"]["otherPlayersHandSizes"]["0"], 0, "{body}");
    let seat = body["players"][0]["userId"].as_str().unwrap();
    assert!(seat.starts_with("deleted-"), "{body}");
    assert!(!body.to_string().contains("forfeiter"), "{body}");
    // The party the leaver owned is the stayer's now
    let party = state
        .party_repo
        .find_by_id(&party_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(party.owner_id, stayer_id);

    // The game goes on: the stayer plays, then the bot, and the turn skips the lost seat
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/play"),
        json!({"cardIds": [4]}),
        &stayer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "play: {body}");
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/game/{party_id}/draw"),
        json!({"source": "deck"}),
        &stayer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "draw: {body}");
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let body = game_state(&mut app, &party_id, &stayer).await;
        let turn = body["gameState"]["currentTurn"].as_u64().unwrap();
        assert_ne!(turn, 0, "the forfeited seat never plays: {body}");
        if turn == 1 && body["gameState"]["currentAction"] == "play" {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the bot did not play within 10 s: {body}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn test_delete_account_forfeit_leaving_one_player_finishes_the_game() {
    let (mut app, state) = create_test_app_with_state().await;
    // Three seats: the leaver 0, the stayer 1, and seat 2 already out past 100
    let (party_id, tokens) = started_party(&mut app, "lastforfeit").await;
    let (leaver, stayer) = (tokens[0].clone(), tokens[1].clone());
    let user_id = |name: &'static str| {
        let state = state.clone();
        async move {
            state
                .user_repo
                .find_by_username(name)
                .await
                .unwrap()
                .unwrap()
                .id
        }
    };
    let leaver_id = user_id("lastforfeit_a").await;
    let stayer_id = user_id("lastforfeit_b").await;
    set_game_state(
        &state,
        &party_id,
        &[&[0, 1, 2, 3], &[4, 5, 6, 7], &[]],
        &[30, 50, 120],
        1,
        GameAction::Play,
    )
    .await;
    let mut gs = state
        .party_repo
        .get_game_state(&party_id)
        .await
        .unwrap()
        .unwrap();
    gs.eliminate_player(2);
    state
        .party_repo
        .save_game_state(&party_id, &gs)
        .await
        .unwrap();
    let (_, mut stayer_stream) = open_sse(&mut app, Some(&stayer)).await;
    read_sse_until(&mut stayer_stream, "connected").await;

    let (status, body) = delete_me(&mut app, &leaver, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(state
        .user_repo
        .find_by_id(&leaver_id)
        .await
        .unwrap()
        .is_none());

    // One player left: the game is over, won by the stayer
    let events = read_sse_until(&mut stayer_stream, "gameFinished").await;
    assert!(events.contains(&stayer_id), "{events}");
    let body = game_state(&mut app, &party_id, &stayer).await;
    assert_eq!(body["party"]["status"], "finished", "{body}");
    // The state says so too, so the board shows the end screen; the leaver's score (30)
    // was the lowest, yet an eliminated seat never wins
    assert_eq!(body["gameState"]["currentAction"], "finished", "{body}");
    assert_eq!(body["gameState"]["gameFinished"], true, "{body}");
    assert_eq!(body["gameState"]["winner"]["playerIndex"], 1, "{body}");
    assert_eq!(
        body["gameState"]["winner"]["userId"],
        stayer_id.as_str(),
        "{body}"
    );

    // The stayer's history holds the game, won, the leaver anonymised
    let (status, body) = get_auth(&mut app, "/api/history", &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let games = body["games"].as_array().unwrap();
    assert_eq!(games.len(), 1, "{body}");
    assert_eq!(games[0]["partyId"], party_id.as_str());
    assert_eq!(games[0]["winnerUserId"], stayer_id.as_str());
    assert_eq!(games[0]["userPlacement"], 1);
    let (status, body) = get_auth(&mut app, &format!("/api/history/{party_id}"), &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text = body.to_string();
    assert!(text.contains("deleted-"), "{body}");
    assert!(!text.contains("lastforfeit_a"), "{body}");
    assert!(!text.contains(&leaver_id), "{body}");
}

#[tokio::test]
async fn test_delete_account_forfeit_leaving_only_bots_deletes_the_party() {
    let (mut app, state) = create_test_app_with_state().await;
    let (leaver, _) = register(&mut app, "botsonly").await;
    let party_id = create_party(&mut app, &leaver, "Bot table").await;
    for name in ["lonebot1", "lonebot2"] {
        let bot_id = create_bot(&state, name).await;
        let (status, body) = post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/bots"),
            json!({"botId": bot_id}),
            &leaver,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "add bot: {body}");
    }
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &leaver,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");

    let (status, body) = delete_me(&mut app, &leaver, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(state
        .party_repo
        .find_by_id(&party_id)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn test_delete_account_ends_its_event_streams() {
    let (mut app, _) = create_test_app_with_state().await;
    let (leaver, _) = register(&mut app, "streamgone").await;
    let (stayer, _) = register(&mut app, "streamstays").await;
    let (_, mut leaver_stream) = open_sse(&mut app, Some(&leaver)).await;
    read_sse_until(&mut leaver_stream, "connected").await;
    let (_, mut stayer_stream) = open_sse(&mut app, Some(&stayer)).await;
    read_sse_until(&mut stayer_stream, "connected").await;

    let (status, body) = delete_me(&mut app, &leaver, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The deleted account's stream ends; the others' stays open and hears it leave
    read_sse_to_end(&mut leaver_stream).await;
    read_sse_until(&mut stayer_stream, "userDisconnected").await;
}

#[tokio::test]
async fn test_the_only_admin_cannot_delete_their_account() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, admin_id) = register(&mut app, "soleadmin").await;
    state.user_repo.set_admin(&admin_id, true).await.unwrap();
    let (status, body) = delete_me(&mut app, &admin, json!({"password": "password123"})).await;
    assert_error(status, &body, StatusCode::CONFLICT, "LAST_ADMIN");

    // With a second admin, the first may go
    let (_, other_id) = register(&mut app, "otheradmin").await;
    state.user_repo.set_admin(&other_id, true).await.unwrap();
    let (status, body) = delete_me(&mut app, &admin, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn test_admin_delete_user_keeps_their_finished_games_anonymised() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "eraseradmin").await;
    let (leaver, leaver_id) = register(&mut app, "adminerased").await;
    let (stayer, stayer_id) = register(&mut app, "adminstayer").await;
    let party_id = create_party(&mut app, &leaver, "Admin table").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &stayer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    finish_party(&state, &party_id).await;
    let results = [
        (leaver_id.as_str(), 3, 1, true),
        (stayer_id.as_str(), 40, 2, false),
    ];
    record_finished_game(&state, &party_id, &leaver_id, &results, false, 1700000400).await;

    let path = format!("/api/admin/users/{leaver_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "success": true, "deletedUserId": leaver_id, "deletedUsername": "adminerased" })
    );

    // The stayer's history still lists the game, the deleted player anonymised
    let (status, body) = get_auth(&mut app, "/api/history", &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let games = body["games"].as_array().unwrap();
    assert_eq!(games.len(), 1, "{body}");
    assert_eq!(games[0]["partyId"], party_id.as_str());
    assert!(
        games[0]["winnerUserId"]
            .as_str()
            .unwrap()
            .starts_with("deleted-"),
        "{body}"
    );
    let (status, body) = get_auth(&mut app, &format!("/api/history/{party_id}"), &stayer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.to_string().contains("adminerased"), "{body}");
    assert!(!body.to_string().contains(&leaver_id), "{body}");

    // Deleted already: 404
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn test_admin_delete_user_seated_in_a_live_game_forfeits_the_seat() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "liveadmin").await;
    let (party_id, tokens) = started_party(&mut app, "adminlive").await;
    let user_id = state
        .user_repo
        .find_by_username("adminlive_b")
        .await
        .unwrap()
        .unwrap()
        .id;

    let path = format!("/api/admin/users/{user_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(state
        .user_repo
        .find_by_id(&user_id)
        .await
        .unwrap()
        .is_none());
    let body = game_state(&mut app, &party_id, &tokens[0]).await;
    assert_eq!(body["party"]["status"], "playing", "{body}");
    assert_eq!(body["gameState"]["eliminatedPlayers"], json!([1]), "{body}");
}

#[tokio::test]
async fn test_admin_delete_user_refuses_a_bot() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "botrefuseadmin").await;
    let (human, _) = register(&mut app, "botrefusehuman").await;
    let party_id = create_party_with_seats(&mut app, &human, "Bot refusal", 3).await;
    let bot_id = create_bot(&state, "botrefusebot").await;
    let other_bot_id = create_bot(&state, "botrefuseother").await;
    for id in [&bot_id, &other_bot_id] {
        let (status, body) = post_json_auth(
            &mut app,
            &format!("/api/party/{party_id}/bots"),
            json!({"botId": id}),
            &human,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "add bot: {body}");
    }
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/start"),
        json!({}),
        &human,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");

    let path = format!("/api/admin/users/{bot_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["success"], false, "{body}");

    // The bot and its seat in the live game are untouched
    assert!(state.user_repo.find_by_id(&bot_id).await.unwrap().is_some());
    let body = game_state(&mut app, &party_id, &human).await;
    assert_eq!(body["party"]["status"], "playing", "{body}");
    assert_eq!(body["gameState"]["eliminatedPlayers"], json!([]), "{body}");
}

#[tokio::test]
async fn test_admin_delete_user_refuses_a_deleted_stand_in() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "standinadmin").await;
    let stand_in_id = format!("{DELETED_USER_ID_PREFIX}{}", uuid::Uuid::new_v4());
    let stand_in = User::new_human(
        stand_in_id.clone(),
        "standinname".to_string(),
        "unused-hash".to_string(),
    );
    state.user_repo.save(&stand_in).await.unwrap();

    let path = format!("/api/admin/users/{stand_in_id}");
    let (status, body) = send_raw(&mut app, "DELETE", &path, "", None, Some(&admin)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["success"], false, "{body}");
    assert!(state
        .user_repo
        .find_by_id(&stand_in_id)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn test_admin_party_list_names_a_deleted_owner_anonymously() {
    let (mut app, state) = create_test_app_with_state().await;
    let (admin, _) = register_admin(&mut app, &state, "listadmin").await;
    let (owner, owner_id) = register(&mut app, "goneowner").await;
    let (guest, guest_id) = register(&mut app, "stillhere").await;
    let party_id = create_party(&mut app, &owner, "Owned table").await;
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &guest,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    finish_party(&state, &party_id).await;
    let results = [
        (owner_id.as_str(), 3, 1, true),
        (guest_id.as_str(), 40, 2, false),
    ];
    record_finished_game(&state, &party_id, &owner_id, &results, false, 1700000500).await;
    let (status, body) = delete_me(&mut app, &owner, json!({"password": "password123"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = get_auth(&mut app, "/api/admin/parties", &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let party = &body["parties"][0];
    assert_eq!(party["id"], party_id.as_str());
    assert!(
        party["ownerId"].as_str().unwrap().starts_with("deleted-"),
        "{body}"
    );
    assert_eq!(party["ownerUsername"], "Joueur supprimé", "{body}");
    let (status, body) = get_auth(&mut app, "/api/admin/parties?status=finished", &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["parties"][0]["ownerUsername"], "Joueur supprimé",
        "{body}"
    );
}

// ============================================================================
// A player renames their account and changes their password (PATCH /api/auth/me,
// PUT /api/auth/me/password)
// ============================================================================

/// `method path` with a JSON body, signed in
async fn send_me(
    app: &mut Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    send_raw(
        app,
        method,
        path,
        &body.to_string(),
        Some("application/json"),
        Some(token),
    )
    .await
}

async fn login_status(app: &mut Router, username: &str, password: &str) -> StatusCode {
    post_json(
        app,
        "/api/auth/login",
        json!({"username": username, "password": password}),
    )
    .await
    .0
}

#[tokio::test]
async fn test_rename_answers_a_token_carrying_the_new_name() {
    let (mut app, state) = create_test_app_with_state().await;
    let (old_token, user_id) = register(&mut app, "renamer").await;
    let (host, _) = register(&mut app, "renamehost").await;
    let party_id = create_party(&mut app, &host, "Rename table").await;

    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        &old_token,
        json!({"username": "renamed"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["user"],
        json!({
            "id": user_id, "username": "renamed", "email": null, "isAdmin": false,
            "isGoogleUser": false, "hasPassword": true, "isGuest": false
        })
    );
    let token = body["token"].as_str().unwrap();
    let claims = state.jwt_service.verify(token).unwrap();
    assert_eq!(claims.user_id, user_id);
    assert_eq!(claims.username, "renamed");

    // The new name signs in, the old one no longer does, and is free for someone else
    assert_eq!(
        login_status(&mut app, "renamed", "password123").await,
        StatusCode::OK
    );
    assert_eq!(
        login_status(&mut app, "renamer", "password123").await,
        StatusCode::UNAUTHORIZED
    );
    register(&mut app, "renamer").await;

    // A token issued before the rename still works, and speaks with the current name
    let mut events = state.event_sender.new_receiver();
    let (status, body) = post_json_auth(
        &mut app,
        &format!("/api/party/{party_id}/join"),
        json!({}),
        &old_token,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {body}");
    let mut joined = None;
    while let Ok(event) = events.try_recv() {
        if event.action.as_deref() == Some("playerJoined") {
            joined = Some(event.data.clone());
        }
    }
    assert_eq!(joined.unwrap()["username"], "renamed");

    // Its own name again: accepted, nothing changes
    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        token,
        json!({"username": "renamed"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["username"], "renamed");
}

#[tokio::test]
async fn test_rename_refuses_a_taken_name_and_sign_up_invalid_ones() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "keepsname").await;
    register(&mut app, "takenname").await;

    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        &token,
        json!({"username": "takenname"}),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "USERNAME_EXISTS");

    // Sign-up's rules, with sign-up's messages
    for (username, message) in [
        (json!("ab"), "Username must be at least 3 characters"),
        (json!("   "), "Username is required"),
        (json!(""), "Username is required"),
        (Value::Null, "Username is required"),
    ] {
        let (status, body) = send_me(
            &mut app,
            "PATCH",
            "/api/auth/me",
            &token,
            json!({ "username": username }),
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
        assert_eq!(body["error"], message, "{username}");
    }
    let (status, _) = send_raw(&mut app, "PATCH", "/api/auth/me", "{}", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Nothing was renamed
    assert_eq!(
        login_status(&mut app, "keepsname", "password123").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_change_password_needs_the_current_one() {
    let mut app = create_test_app().await;
    let (token, _) = register(&mut app, "changespw").await;
    let client = app.clone();
    let change = |body: Value| {
        let token = token.clone();
        let mut app = client.clone();
        async move { send_me(&mut app, "PUT", "/api/auth/me/password", &token, body).await }
    };

    // A wrong current password is 403, as DELETE /api/auth/me answers it (a 401 would
    // sign the client out), and changes nothing
    let (status, body) =
        change(json!({"currentPassword": "wrong-one", "newPassword": "brandnew"})).await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "INVALID_PASSWORD");
    let (status, body) = change(json!({"newPassword": "brandnew"})).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "MISSING_CONFIRMATION",
    );
    let (status, body) =
        change(json!({"currentPassword": "password123", "newPassword": "abc"})).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    assert_eq!(body["error"], "Password must be at least 6 characters");
    let (status, body) =
        change(json!({"currentPassword": "password123", "newPassword": "12345"})).await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    assert_eq!(
        login_status(&mut app, "changespw", "password123").await,
        StatusCode::OK
    );
    assert_eq!(
        login_status(&mut app, "changespw", "brandnew").await,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = send_raw(&mut app, "PUT", "/api/auth/me/password", "{}", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) =
        change(json!({"currentPassword": "password123", "newPassword": "brandnew"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["user"]["username"], "changespw");
    assert_eq!(body["user"]["hasPassword"], true);
    assert_eq!(body["user"]["isGuest"], false);

    // The new password signs in, the old one does not; the session goes on
    assert_eq!(
        login_status(&mut app, "changespw", "brandnew").await,
        StatusCode::OK
    );
    assert_eq!(
        login_status(&mut app, "changespw", "password123").await,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = get_auth(&mut app, "/api/history", &token).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn test_rename_never_extends_the_session() {
    let (mut app, state) = create_test_app_with_state().await;
    let (_, user_id) = register(&mut app, "expiring").await;
    // A session with an hour left, not the 7 days a fresh token gets
    let exp = chrono::Utc::now().timestamp() as usize + 3600;
    let token = state
        .jwt_service
        .sign_until(&user_id, "expiring", false, exp)
        .unwrap();

    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        &token,
        json!({"username": "stillexpiring"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let renamed = state
        .jwt_service
        .verify(body["token"].as_str().unwrap())
        .unwrap();
    assert_eq!(renamed.username, "stillexpiring");
    assert_eq!(renamed.exp, exp);
    assert_eq!(renamed.exp, state.jwt_service.verify(&token).unwrap().exp);
}

#[tokio::test]
async fn test_reserved_names_are_refused_at_sign_up_and_rename() {
    let (mut app, state) = create_test_app_with_state().await;
    let (token, _) = register(&mut app, "ordinary").await;

    // "admin", whatever its case: taken, for the player. The deleted player's names have
    // spaces or accents: the username rules refuse them before the reserved list is asked
    for name in ["admin", "ADMIN", " Admin "] {
        let (status, body) = post_json(
            &mut app,
            "/api/auth/register",
            json!({"username": name, "password": "password123"}),
        )
        .await;
        assert_error(status, &body, StatusCode::CONFLICT, "USERNAME_EXISTS");
        assert_eq!(body["error"], "Username is reserved", "{name}");

        let (status, body) = send_me(
            &mut app,
            "PATCH",
            "/api/auth/me",
            &token,
            json!({ "username": name }),
        )
        .await;
        assert_error(status, &body, StatusCode::CONFLICT, "USERNAME_EXISTS");
        assert_eq!(body["error"], "Username is reserved", "{name}");
    }
    assert_eq!(
        login_status(&mut app, "ordinary", "password123").await,
        StatusCode::OK
    );

    // The default admin keeps its own name, and may change its case
    let admin = User::new_human(
        "u-admin".into(),
        "admin".into(),
        zapzap_backend::infrastructure::auth::PasswordService::hash("adminpw").unwrap(),
    );
    state.user_repo.save(&admin).await.unwrap();
    let admin_token = state.jwt_service.sign(&admin.id, "admin", false).unwrap();
    for name in ["admin", "Admin"] {
        let (status, body) = send_me(
            &mut app,
            "PATCH",
            "/api/auth/me",
            &admin_token,
            json!({ "username": name }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        assert_eq!(body["user"]["username"], name);
    }
    for name in ["Joueur supprimé", "Deleted player"] {
        for path_token in [&token, &admin_token] {
            let (status, body) = send_me(
                &mut app,
                "PATCH",
                "/api/auth/me",
                path_token,
                json!({ "username": name }),
            )
            .await;
            assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
        }
    }
}

/// The clients' username and password rules hold at sign-up, rename and password change
#[tokio::test]
async fn test_username_and_password_rules_at_sign_up_rename_and_change() {
    let (mut app, state) = create_test_app_with_state().await;
    let (bob_token, _) = register(&mut app, "bob").await;
    let (other_token, _) = register(&mut app, "other").await;

    for name in [
        "a".repeat(31),
        "a b c".to_string(),
        "ab".to_string(),
        "é_é_é".to_string(),
    ] {
        let (status, body) = post_json(
            &mut app,
            "/api/auth/register",
            json!({"username": name, "password": "password123"}),
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
        let (status, body) = send_me(
            &mut app,
            "PATCH",
            "/api/auth/me",
            &other_token,
            json!({ "username": name }),
        )
        .await;
        assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");
    }
    // 30 characters and the allowed punctuation are fine
    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({"username": format!("{}-_", "a".repeat(28)), "password": "password123"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // A short password is refused at sign-up
    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({"username": "shortpw", "password": "12345"}),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "VALIDATION_ERROR");

    // A case-variant of an existing name is taken, at sign-up and on a rename
    let (status, body) = post_json(
        &mut app,
        "/api/auth/register",
        json!({"username": "BOB", "password": "password123"}),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "USERNAME_EXISTS");
    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        &other_token,
        json!({"username": "Bob"}),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "USERNAME_EXISTS");

    // Bob may change the case of his own name
    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        &bob_token,
        json!({"username": "Bob"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["username"], "Bob");

    // An account whose name breaks the rules signs in all the same
    let old = User::new_human(
        "u-old".into(),
        "x".into(),
        zapzap_backend::infrastructure::auth::PasswordService::hash("pw").unwrap(),
    );
    state.user_repo.save(&old).await.unwrap();
    assert_eq!(login_status(&mut app, "x", "pw").await, StatusCode::OK);
}

#[tokio::test]
async fn test_login_answers_the_account_shape() {
    let mut app = create_test_app().await;
    let (_, user_id) = register(&mut app, "shapely").await;
    let (status, body) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": "shapely", "password": "password123"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["user"],
        json!({
            "id": user_id, "username": "shapely", "email": null, "isAdmin": false,
            "isGoogleUser": false, "hasPassword": true, "isGuest": false
        })
    );
}

// ========== Guest accounts (POST /api/auth/guest) ==========

/// `POST /api/auth/guest`, no body, with `forwarded_for` as `X-Forwarded-For` (`None`:
/// no such header)
async fn post_guest(app: &mut Router, forwarded_for: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("POST").uri("/api/auth/guest");
    if let Some(xff) = forwarded_for {
        builder = builder.header("X-Forwarded-For", xff);
    }
    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// What DSM then nginx make of a request from `client`: DSM appends the client's address,
/// nginx DSM's
fn via_proxies(client: &str) -> String {
    format!("{client}, 192.168.1.25")
}

#[tokio::test]
async fn test_guest_account_has_a_guest_name_and_a_password_that_signs_in() {
    use zapzap_backend::application::auth::validate_username;
    let mut app = create_test_app().await;

    let (status, first) = post_guest(&mut app, Some(&via_proxies("198.51.100.1"))).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["success"], true);
    let username = first["user"]["username"].as_str().unwrap();
    assert!(username.starts_with("Guest_"), "{username}");
    validate_username(username).unwrap();
    assert_eq!(
        first["user"],
        json!({
            "id": first["user"]["id"], "username": username, "email": null,
            "isAdmin": false, "isGoogleUser": false, "hasPassword": true, "isGuest": true
        })
    );
    let password = first["password"].as_str().unwrap();
    assert!(password.len() >= 24, "{password}");

    // Its token is a session, and its password signs it in again, still a guest
    let token = first["token"].as_str().unwrap();
    let (status, _) = get_auth(&mut app, "/api/history", token).await;
    assert_eq!(status, StatusCode::OK);
    let (status, login) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": username, "password": password}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!(login["user"]["id"], first["user"]["id"]);
    assert_eq!(login["user"]["isGuest"], true);

    // Another call, another account
    let (status, second) = post_guest(&mut app, Some(&via_proxies("198.51.100.1"))).await;
    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert_ne!(second["user"]["id"], first["user"]["id"]);
    assert_ne!(second["user"]["username"], first["user"]["username"]);
    assert_ne!(second["password"], first["password"]);
    assert_eq!(
        login_status(&mut app, username, second["password"].as_str().unwrap()).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn test_guest_accounts_are_rate_limited_per_client_address() {
    let mut app = create_test_app().await;
    let client = via_proxies("198.51.100.7");
    for n in 0..zapzap_backend::infrastructure::rate_limit::GUEST_PER_IP {
        let (status, body) = post_guest(&mut app, Some(&client)).await;
        assert_eq!(status, StatusCode::CREATED, "guest {n}: {body}");
    }

    let (status, body) = post_guest(&mut app, Some(&client)).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    // An address the client puts in front itself changes nothing: DSM's entry counts
    let (status, body) = post_guest(&mut app, Some(&format!("203.0.113.9, {client}"))).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");

    // Another client still gets through
    let (status, body) = post_guest(&mut app, Some(&via_proxies("198.51.100.8"))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn test_a_client_cannot_choose_its_guest_rate_limit_key() {
    use zapzap_backend::infrastructure::rate_limit::GUEST_PER_IP;
    let mut app = create_test_app().await;

    // A hop missing (one entry, which the client may have written): a new forged address
    // each time still counts against the one key of the connection
    for n in 0..GUEST_PER_IP {
        let forged = format!("203.0.113.{n}");
        let (status, body) = post_guest(&mut app, Some(&forged)).await;
        assert_eq!(status, StatusCode::CREATED, "guest {n}: {body}");
    }
    let (status, body) = post_guest(&mut app, Some("203.0.113.200")).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    // So does an entry that is not an address, in the client's place
    let (status, body) = post_guest(&mut app, Some("not-an-ip, 192.168.1.25")).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");

    // An IPv6 client is one key for its whole /64
    for n in 0..GUEST_PER_IP {
        let client = via_proxies(&format!("2001:db8:7:7::{n:x}"));
        let (status, body) = post_guest(&mut app, Some(&client)).await;
        assert_eq!(status, StatusCode::CREATED, "guest {n}: {body}");
    }
    let (status, body) = post_guest(&mut app, Some(&via_proxies("2001:db8:7:7:ab::1"))).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    let (status, body) = post_guest(&mut app, Some(&via_proxies("2001:db8:7:8::1"))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// `POST /api/auth/guest` for `host`, as the proxies passed it on with `xff`
async fn post_guest_for(app: &mut Router, host: &str, xff: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/guest")
        .header("Host", host)
        .header("X-Forwarded-For", xff)
        .body(Body::empty())
        .unwrap();
    let response = ServiceExt::<Request<Body>>::ready(app)
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn test_the_guest_rate_limit_counts_the_hops_of_each_domain() {
    use zapzap_backend::infrastructure::client_ip::ProxyHops;
    use zapzap_backend::infrastructure::rate_limit::GUEST_PER_IP;
    std::env::set_var("DATABASE_URL", "sqlite::memory:");
    std::env::set_var("JWT_SECRET", "test-secret-key");
    let mut state = AppState::new().await.unwrap();
    // Production's counts (docker-compose.prod.yml, tests/prod_compose_tests.rs)
    state.proxy_hops =
        ProxyHops::parse(Some("2".into()), Some("zapzap.vemore.fr.eu.org=3")).unwrap();
    let mut app = api::build_app(Arc::new(state));

    // Through Cloudflare: a new forged entry each time, left of Cloudflare's, still counts
    // against the one client
    let new = "zapzap.vemore.fr.eu.org";
    for n in 0..GUEST_PER_IP {
        let xff = format!("203.0.113.{n}, 198.51.100.1, 162.158.1.1, 192.168.1.25");
        let (status, body) = post_guest_for(&mut app, new, &xff).await;
        assert_eq!(status, StatusCode::CREATED, "guest {n}: {body}");
    }
    let xff = "203.0.113.99, 198.51.100.1, 162.158.1.1, 192.168.1.25";
    let (status, body) = post_guest_for(&mut app, new, xff).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    // Another client behind the same Cloudflare edge has its own key
    let xff = "198.51.100.2, 162.158.1.1, 192.168.1.25";
    let (status, body) = post_guest_for(&mut app, new, xff).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // The old domain, DSM and nginx alone: each client its own key, not one shared by all
    let old = "zapzap.ombivince.synology.me";
    for client in ["198.51.100.3", "198.51.100.4"] {
        for n in 0..GUEST_PER_IP {
            let xff = format!("203.0.113.{n}, {client}, 192.168.1.25");
            let (status, body) = post_guest_for(&mut app, old, &xff).await;
            assert_eq!(status, StatusCode::CREATED, "{client} guest {n}: {body}");
        }
        let xff = format!("{client}, 192.168.1.25");
        let (status, body) = post_guest_for(&mut app, old, &xff).await;
        assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    }
}

#[tokio::test]
async fn test_guest_accounts_have_a_global_cap() {
    use zapzap_backend::infrastructure::rate_limit::RateLimiter;
    std::env::set_var("DATABASE_URL", "sqlite::memory:");
    std::env::set_var("JWT_SECRET", "test-secret-key");
    let mut state = AppState::new().await.unwrap();
    state.guest_limiter = Arc::new(RateLimiter::new(5, 2, std::time::Duration::from_secs(3600)));
    let mut app = api::build_app(Arc::new(state));

    for client in ["198.51.100.1", "198.51.100.2"] {
        let (status, body) = post_guest(&mut app, Some(&via_proxies(client))).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = post_guest(&mut app, Some(&via_proxies("198.51.100.3"))).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
    // Without the header (and, in a test, without a connection) every request shares
    // one address, under the same cap
    let (status, body) = post_guest(&mut app, None).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
}

#[tokio::test]
async fn test_a_guest_is_claimed_by_setting_its_own_password() {
    let (mut app, state) = create_test_app_with_state().await;
    let (_, guest) = post_guest(&mut app, None).await;
    let token = guest["token"].as_str().unwrap();
    let password = guest["password"].as_str().unwrap();
    let user_id = guest["user"]["id"].as_str().unwrap();

    // A rename alone does not claim the account
    let (status, body) = send_me(
        &mut app,
        "PATCH",
        "/api/auth/me",
        token,
        json!({"username": "Nouveau_joueur"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["isGuest"], true);
    let token = body["token"].as_str().unwrap().to_string();

    // A wrong current password is refused and leaves it a guest
    let (status, body) = send_me(
        &mut app,
        "PUT",
        "/api/auth/me/password",
        &token,
        json!({"currentPassword": "not-the-one", "newPassword": "mon-secret"}),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "INVALID_PASSWORD");
    let stored = state.user_repo.find_by_id(user_id).await.unwrap().unwrap();
    assert!(stored.is_guest);

    // A password of the player's own, confirmed by the generated one: claimed
    let (status, body) = send_me(
        &mut app,
        "PUT",
        "/api/auth/me/password",
        &token,
        json!({"currentPassword": password, "newPassword": "mon-secret"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["isGuest"], false);
    assert_eq!(body["user"]["username"], "Nouveau_joueur");
    let stored = state.user_repo.find_by_id(user_id).await.unwrap().unwrap();
    assert!(!stored.is_guest);

    let (status, login) = post_json(
        &mut app,
        "/api/auth/login",
        json!({"username": "Nouveau_joueur", "password": "mon-secret"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!(login["user"]["isGuest"], false);
    assert_eq!(
        login_status(&mut app, "Nouveau_joueur", password).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn test_a_failed_guest_creation_does_not_count_against_the_client() {
    let (mut app, state) = create_test_app_with_state().await;
    let client = via_proxies("198.51.100.9");
    // The database refuses every new user: each creation fails with a 500
    sqlx::raw_sql(
        "CREATE TRIGGER refuse_users BEFORE INSERT ON users \
         BEGIN SELECT RAISE(ABORT, 'refused'); END;",
    )
    .execute(&state.db)
    .await
    .unwrap();
    // More failures than the quota: none of them is a 429
    for _ in 0..=zapzap_backend::infrastructure::rate_limit::GUEST_PER_IP {
        let (status, body) = post_guest(&mut app, Some(&client)).await;
        assert_error(
            status,
            &body,
            StatusCode::INTERNAL_SERVER_ERROR,
            "GUEST_ERROR",
        );
    }

    // The failures gave their slots back: the client still has its whole quota
    sqlx::raw_sql("DROP TRIGGER refuse_users")
        .execute(&state.db)
        .await
        .unwrap();
    for n in 0..zapzap_backend::infrastructure::rate_limit::GUEST_PER_IP {
        let (status, body) = post_guest(&mut app, Some(&client)).await;
        assert_eq!(status, StatusCode::CREATED, "guest {n}: {body}");
    }
    let (status, body) = post_guest(&mut app, Some(&client)).await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED");
}
