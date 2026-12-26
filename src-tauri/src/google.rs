use chrono::{Duration as ChronoDuration, NaiveDate, NaiveTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GoogleStore {
    pub client_id: String,
    pub client_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: u64,
    pub email: String,
    pub name: String,
    pub avatar_url: String,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn google_file(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Qweek"));
    dir.join("qweek-google.json")
}

fn read_store(app: &AppHandle) -> GoogleStore {
    let p = google_file(app);
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_store(app: &AppHandle, store: &GoogleStore) -> Result<(), String> {
    let p = google_file(app);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs::write(p, text).map_err(|e| e.to_string())
}

fn open_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Qweek/1.0 (Desktop)")
        .build()
        .map_err(|e| e.to_string())
}

pub fn get_status(app: &AppHandle) -> Value {
    let s = read_store(app);
    json!({
        "configured": !s.client_id.trim().is_empty(),
        "connected": !s.access_token.is_empty() || !s.refresh_token.is_empty(),
        "clientId": s.client_id,
        "hasSecret": !s.client_secret.trim().is_empty(),
        "email": s.email,
        "name": s.name,
        "avatarUrl": s.avatar_url
    })
}

pub fn save_credentials(app: &AppHandle, client_id: String, client_secret: String) -> Result<Value, String> {
    let mut s = read_store(app);
    s.client_id = client_id.trim().to_string();
    if !client_secret.trim().is_empty() {
        s.client_secret = client_secret.trim().to_string();
    }
    write_store(app, &s)?;
    Ok(get_status(app))
}

pub fn disconnect(app: &AppHandle) -> Result<Value, String> {
    let mut s = read_store(app);
    s.access_token.clear();
    s.refresh_token.clear();
    s.expires_at_ms = 0;
    s.email.clear();
    s.name.clear();
    s.avatar_url.clear();
    write_store(app, &s)?;
    Ok(get_status(app))
}

async fn ensure_valid_token(app: &AppHandle) -> Result<String, String> {
    let mut s = read_store(app);
    if s.access_token.is_empty() && s.refresh_token.is_empty() {
        return Err("Google Calendar is not connected yet.".to_string());
    }
    if !s.access_token.is_empty() && s.expires_at_ms > now_ms() + 60_000 {
        return Ok(s.access_token);
    }
    if s.refresh_token.is_empty() {
        return Err("Google session expired. Please reconnect Google Calendar in Settings.".to_string());
    }

    let client = http_client()?;
    let mut params = vec![
        ("client_id", s.client_id.as_str()),
        ("refresh_token", s.refresh_token.as_str()),
        ("grant_type", "refresh_token"),
    ];
    if !s.client_secret.is_empty() {
        params.push(("client_secret", s.client_secret.as_str()));
    }

    let resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&params)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        let msg = data
            .get("error_description")
            .or_else(|| data.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to refresh Google token");
        return Err(msg.to_string());
    }

    let access_token = data
        .get("access_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let expires_in = data.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
    s.access_token = access_token.clone();
    s.expires_at_ms = now_ms() + expires_in * 1000;
    write_store(app, &s)?;
    Ok(access_token)
}

pub async fn connect_oauth(
    app: AppHandle,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> Result<Value, String> {
    let mut s = read_store(&app);
    if let Some(cid) = client_id.filter(|v| !v.trim().is_empty()) {
        s.client_id = cid.trim().to_string();
    }
    if let Some(csec) = client_secret.filter(|v| !v.trim().is_empty()) {
        s.client_secret = csec.trim().to_string();
    }
    if s.client_id.trim().is_empty() {
        return Err("Enter your Google OAuth Client ID first.".to_string());
    }
    write_store(&app, &s)?;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to start local OAuth listener: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let mut auth_url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &s.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair(
            "scope",
            "openid email profile https://www.googleapis.com/auth/calendar.events",
        )
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");

    open_browser(auth_url.as_str())?;

    // Wait up to 3 minutes for the browser callback
    let accept_res = tokio::time::timeout(Duration::from_secs(180), listener.accept())
        .await
        .map_err(|_| "Google sign-in timed out after 3 minutes.".to_string())?
        .map_err(|e| e.to_string())?;
    let (mut socket, _) = accept_res;

    let mut buf = [0u8; 4096];
    let n = socket.read(&mut buf).await.unwrap_or(0);
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let req_path = req_str
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");
    let parsed_cb = Url::parse(&format!("http://127.0.0.1:{port}{req_path}"))
        .map_err(|e| e.to_string())?;

    let mut code = String::new();
    let mut oauth_err = String::new();
    for (k, v) in parsed_cb.query_pairs() {
        if k == "code" {
            code = v.to_string();
        } else if k == "error" {
            oauth_err = v.to_string();
        }
    }

    let html_body = if code.is_empty() {
        "<html><body style='font-family:system-ui;background:#0b0b0c;color:#f4f4f5;display:flex;align-items:center;justify-content:center;height:100vh;margin:0'><div><h2>Google Sign-In Cancelled</h2><p>You can close this tab and return to Qweek.</p></div></body></html>"
    } else {
        "<html><body style='font-family:system-ui;background:#0b0b0c;color:#f4f4f5;display:flex;align-items:center;justify-content:center;height:100vh;margin:0'><div><h2>Connected to Qweek!</h2><p>You can close this tab and return to the app.</p></div></body></html>"
    };
    let http_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html_body.len(),
        html_body
    );
    let _ = socket.write_all(http_resp.as_bytes()).await;

    if !oauth_err.is_empty() {
        return Err(format!("Google sign-in denied: {oauth_err}"));
    }
    if code.is_empty() {
        return Err("No authorization code received from Google.".to_string());
    }

    let client = http_client()?;
    let mut form = vec![
        ("code", code.as_str()),
        ("client_id", s.client_id.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
    ];
    if !s.client_secret.is_empty() {
        form.push(("client_secret", s.client_secret.as_str()));
    }

    let token_resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let t_status = token_resp.status();
    let t_data: Value = token_resp.json().await.unwrap_or_else(|_| json!({}));
    if !t_status.is_success() {
        let msg = t_data
            .get("error_description")
            .or_else(|| t_data.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to exchange Google OAuth code");
        return Err(msg.to_string());
    }

    let access_token = t_data.get("access_token").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let refresh_token = t_data.get("refresh_token").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let expires_in = t_data.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);

    s.access_token = access_token.clone();
    if !refresh_token.is_empty() {
        s.refresh_token = refresh_token;
    }
    s.expires_at_ms = now_ms() + expires_in * 1000;

    // Fetch Google user profile
    if let Ok(u_resp) = client
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .bearer_auth(&access_token)
        .send()
        .await
    {
        if let Ok(u_data) = u_resp.json::<Value>().await {
            s.email = u_data.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
            s.name = u_data.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            s.avatar_url = u_data.get("picture").and_then(|v| v.as_str()).unwrap_or("").to_string();
        }
    }

    write_store(&app, &s)?;
    Ok(get_status(&app))
}

pub async fn sync_events(app: &AppHandle) -> Result<Value, String> {
    let token = ensure_valid_token(app).await?;
    let client = http_client()?;
    let time_min = (Utc::now() - ChronoDuration::days(30)).to_rfc3339();
    let mut u = Url::parse("https://www.googleapis.com/calendar/v3/calendars/primary/events").unwrap();
    u.query_pairs_mut()
        .append_pair("singleEvents", "true")
        .append_pair("timeMin", &time_min)
        .append_pair("maxResults", "250");

    let resp = client.get(u).bearer_auth(&token).send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        let msg = data
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to fetch Google Calendar events");
        return Err(msg.to_string());
    }
    let items = data.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    Ok(json!({
        "configured": true,
        "eventsCount": items.len(),
        "events": items
    }))
}

fn add_one_day(date_key: &str) -> String {
    NaiveDate::parse_from_str(date_key, "%Y-%m-%d")
        .map(|d| (d + ChronoDuration::days(1)).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| date_key.to_string())
}

pub async fn push_event(app: &AppHandle, payload: Value) -> Result<Value, String> {
    let token = ensure_valid_token(app).await?;
    let client = http_client()?;
    let action = payload.get("action").and_then(|v| v.as_str()).unwrap_or("upsert");
    let task_id = payload.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
    let gcal_id = task_id.strip_prefix("gcal-");

    if action == "delete" {
        let Some(eid) = gcal_id else {
            return Ok(json!({ "ok": true, "skipped": true }));
        };
        let url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events/{}",
            url::form_urlencoded::byte_serialize(eid.as_bytes()).collect::<String>()
        );
        let resp = client.delete(url).bearer_auth(&token).send().await.map_err(|e| e.to_string())?;
        let code = resp.status().as_u16();
        if !resp.status().is_success() && code != 404 && code != 410 {
            return Err(format!("Failed to delete Google Calendar event (HTTP {code})"));
        }
        return Ok(json!({ "ok": true, "deleted": true }));
    }

    let Some(date_str) = payload.get("date").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
        return Ok(json!({ "ok": true, "skipped": true }));
    };

    let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or("(No title)");
    let notes = payload.get("notes").and_then(|v| v.as_str()).unwrap_or("");
    let tz = payload.get("timeZone").and_then(|v| v.as_str()).unwrap_or("UTC");
    let start_time = payload.get("startTime").and_then(|v| v.as_str()).unwrap_or("");
    let duration_mins = payload.get("durationMinutes").and_then(|v| v.as_i64()).unwrap_or(60).max(15);

    let mut body = json!({
        "summary": title,
        "description": notes
    });

    if !start_time.is_empty() {
        if let (Ok(d), Ok(t)) = (
            NaiveDate::parse_from_str(date_str, "%Y-%m-%d"),
            NaiveTime::parse_from_str(start_time, "%H:%M"),
        ) {
            let start_dt = d.and_time(t);
            let end_dt = start_dt + ChronoDuration::minutes(duration_mins);
            body["start"] = json!({
                "dateTime": start_dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "timeZone": tz
            });
            body["end"] = json!({
                "dateTime": end_dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
                "timeZone": tz
            });
        }
    } else {
        body["start"] = json!({ "date": date_str });
        body["end"] = json!({ "date": add_one_day(date_str) });
    }

    let resp = if let Some(eid) = gcal_id {
        let url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events/{}",
            url::form_urlencoded::byte_serialize(eid.as_bytes()).collect::<String>()
        );
        client.patch(url).bearer_auth(&token).json(&body).send().await.map_err(|e| e.to_string())?
    } else {
        client
            .post("https://www.googleapis.com/calendar/v3/calendars/primary/events")
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?
    };

    let status = resp.status();
    let data: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        let msg = data
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to push event to Google Calendar");
        return Err(msg.to_string());
    }

    Ok(json!({
        "ok": true,
        "googleEventId": data.get("id").and_then(|v| v.as_str()).unwrap_or("")
    }))
}
