//! Jenkins Status sidebar dashboard plugin for OpenIDEA.
//!
//! Renders a native-themed HTML webview inside the `jenkins-status` left sidebar
//! tool window, communicates with the webview over `openidea.postMessage` /
//! `openidea.onMessage`, and fetches Jenkins job, view-group, and build executor
//! status data through the host HTTP API with OS keychain-backed Basic Auth.

pub mod jenkins;

use jenkins::{JenkinsConfig, SECRET_BASIC_AUTH, encode_base64, normalize_server_url};
use openidea_plugin::host::{self, storage};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
use openidea_plugin::{Error, Invocation, LogLevel, NotificationLevel, Plugin, register_plugin};
use serde_json::{Value, json};

pub const VIEW_ID: &str = "jenkins-status";
const STORAGE_SERVER_URL: &str = "server_url";
const STORAGE_LAST_SETTING_URL: &str = "last_setting_url";
const STORAGE_SELECTED_VIEW: &str = "selected_view";
const STORAGE_REFRESH_INTERVAL: &str = "refresh_interval_secs";
const STORAGE_ACTIVE_TAB: &str = "active_tab";
const TAB_JOBS: &str = "jobs";
const TAB_EXECUTORS: &str = "executors";
const PAGE: &str = include_str!("page.html");

#[derive(Default)]
pub struct JenkinsStatusPlugin;

fn normalize_tab(tab: Option<&str>) -> &'static str {
    match tab.map(str::trim) {
        Some(TAB_EXECUTORS) => TAB_EXECUTORS,
        _ => TAB_JOBS,
    }
}

fn read_active_tab() -> &'static str {
    let stored = storage::get(STORAGE_ACTIVE_TAB).ok().flatten();
    normalize_tab(stored.as_deref())
}

fn read_config() -> JenkinsConfig {
    let setting_url = host::setting_string("serverUrl").unwrap_or_default().trim().to_owned();
    let last_setting_url = storage::get(STORAGE_LAST_SETTING_URL).ok().flatten().unwrap_or_default();
    if setting_url != last_setting_url {
        let _ = storage::set(STORAGE_LAST_SETTING_URL, &setting_url);
        if !setting_url.is_empty() {
            let _ = storage::delete(STORAGE_SERVER_URL);
        }
    }
    let stored_url = storage::get(STORAGE_SERVER_URL).ok().flatten().unwrap_or_default();
    let server_url = if !stored_url.trim().is_empty() { stored_url } else { setting_url };

    let stored_view = storage::get(STORAGE_SELECTED_VIEW).ok().flatten();
    let default_view = stored_view.unwrap_or_else(|| host::setting_string("defaultView").unwrap_or_default());

    let stored_interval = storage::get(STORAGE_REFRESH_INTERVAL)
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<u64>().ok());
    let refresh_interval_secs = stored_interval.unwrap_or_else(|| {
        host::setting_number("refreshIntervalSeconds")
            .map(|n| n.max(0.0) as u64)
            .unwrap_or(30)
    });

    let timeout_ms = host::setting_number("requestTimeoutMs")
        .map(|n| n.clamp(1_000.0, 60_000.0) as u32)
        .unwrap_or(10_000);
    let confirm_before_deploy = host::setting_bool("confirmBeforeDeploy").unwrap_or(true);

    JenkinsConfig {
        server_url: server_url.trim().trim_end_matches('/').to_owned(),
        default_view: default_view.trim().to_owned(),
        refresh_interval_secs,
        timeout_ms,
        confirm_before_deploy,
    }
}

fn post(message: &Value) -> Result<(), Error> {
    host::post_view_message(VIEW_ID, &message.to_string())
}

fn start_payload(cfg: &JenkinsConfig) -> Value {
    json!({
        "serverUrl": cfg.server_url,
        "selectedView": cfg.default_view,
        "activeTab": read_active_tab(),
        "hasCredentials": host::secret_is_set(SECRET_BASIC_AUTH),
        "refreshIntervalSeconds": cfg.refresh_interval_secs,
        "confirmBeforeDeploy": cfg.confirm_before_deploy,
        "locale": host::locale(),
    })
}

fn refresh_board(override_view: Option<&str>, ensure_views: bool) -> Result<(), Error> {
    let cfg = read_config();
    let active_view = override_view
        .map(str::trim)
        .map(str::to_owned)
        .unwrap_or_else(|| cfg.default_view.clone());

    if cfg.server_url.is_empty() {
        return post(&json!({
            "op": "unconfigured",
            "config": start_payload(&cfg),
        }));
    }

    let view_arg = (!active_view.is_empty()).then_some(active_view.as_str());
    match jenkins::fetch_board(&cfg, view_arg) {
        Ok(mut snapshot) => {
            if ensure_views
                && view_arg.is_some()
                && snapshot.views.is_empty()
                && let Ok(views) = jenkins::fetch_views(&cfg)
            {
                snapshot.views = views;
            }
            post(&json!({
                "op": "board",
                "config": start_payload(&cfg),
                "selectedView": active_view,
                "board": snapshot,
            }))
        }
        Err(err) => {
            host::log(LogLevel::Warn, &format!("Jenkins refresh failed: {err}"));
            post(&json!({
                "op": "error",
                "config": start_payload(&cfg),
                "selectedView": active_view,
                "message": err,
            }))
        }
    }
}

fn refresh_executors() -> Result<(), Error> {
    let cfg = read_config();
    if cfg.server_url.is_empty() {
        return post(&json!({
            "op": "unconfigured",
            "config": start_payload(&cfg),
        }));
    }

    match jenkins::fetch_executor_status(&cfg) {
        Ok(snapshot) => post(&json!({
            "op": "executors",
            "config": start_payload(&cfg),
            "executors": snapshot,
        })),
        Err(err) => {
            host::log(LogLevel::Warn, &format!("Jenkins executor status refresh failed: {err}"));
            post(&json!({
                "op": "error",
                "config": start_payload(&cfg),
                "message": err,
            }))
        }
    }
}

fn refresh_active_tab(ensure_views: bool) -> Result<(), Error> {
    match read_active_tab() {
        TAB_EXECUTORS => refresh_executors(),
        _ => refresh_board(None, ensure_views),
    }
}

fn is_plain_remote_http(url: &str) -> bool {
    url.starts_with("http://")
        && !url.starts_with("http://localhost")
        && !url.starts_with("http://127.0.0.1")
        && !url.starts_with("http://[::1]")
}

fn prompt_configure_server(arg: Option<&str>) -> Result<Option<String>, Error> {
    let current = read_config().server_url;
    let raw = match arg {
        Some(a) => Some(a.to_owned()),
        None => host::input("Jenkins Server URL (e.g. https://jenkins.example.com)", Some(&current))?,
    };
    let Some(raw) = raw else {
        return Ok(None);
    };
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let normalized = match normalize_server_url(&raw) {
        Ok(url) => url,
        Err(msg) => {
            host::notify(NotificationLevel::Warning, "Jenkins Status", &msg);
            return Ok(None);
        }
    };
    storage::set(STORAGE_SERVER_URL, &normalized)?;
    storage::delete(STORAGE_SELECTED_VIEW).ok();

    let cfg = read_config();
    match jenkins::fetch_board(&cfg, None) {
        Ok(snapshot) => {
            let _ = post(&json!({
                "op": "board",
                "config": start_payload(&cfg),
                "selectedView": "",
                "board": snapshot,
            }));
            if read_active_tab() == TAB_EXECUTORS {
                let _ = refresh_executors();
            }
        }
        Err(err) => {
            let _ = post(&json!({
                "op": "error",
                "config": start_payload(&cfg),
                "selectedView": "",
                "message": err,
            }));
            if err.contains("was denied") {
                if is_plain_remote_http(&normalized) {
                    host::notify(
                        NotificationLevel::Warning,
                        "Jenkins Status",
                        "Plain HTTP requires setting Jenkins Server URL in Settings and approving net.http permission.",
                    );
                    let _ = host::open_settings(None);
                } else {
                    let _ = host::open_permissions();
                }
            }
        }
    }

    Ok(Some(format!("Jenkins server set to {normalized}.")))
}

fn prompt_configure_credentials() -> Result<Option<String>, Error> {
    let Some(username) = host::input("Jenkins Username", None)? else {
        return Ok(None);
    };
    let username = username.trim();
    if username.is_empty() {
        return Err(Error::Invalid("Username cannot be empty.".into()));
    }
    let Some(token) = host::input("Jenkins API Token (stored in OS keychain)", None)? else {
        return Ok(None);
    };
    let token = token.trim();
    if token.is_empty() {
        return Err(Error::Invalid("API Token cannot be empty.".into()));
    }
    let encoded = encode_base64(format!("{username}:{token}").as_bytes());
    host::secret_set(SECRET_BASIC_AUTH, &encoded)?;
    let _ = refresh_active_tab(true);
    Ok(Some(format!("Saved Jenkins credentials for {username}.")))
}

impl Plugin for JenkinsStatusPlugin {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, arg: Option<&str>) -> Result<Option<String>, Error> {
        match id {
            "open-board" => {
                host::reveal_view(VIEW_ID)?;
                let _ = refresh_active_tab(true);
                Ok(None)
            }
            "refresh" => {
                refresh_active_tab(false)?;
                Ok(None)
            }
            "configure-server" => {
                let msg = prompt_configure_server(arg)?;
                if let Some(m) = &msg {
                    host::notify(NotificationLevel::Info, "Jenkins Status", m);
                }
                Ok(msg)
            }
            "configure-credentials" => {
                let msg = prompt_configure_credentials()?;
                if let Some(m) = &msg {
                    host::notify(NotificationLevel::Info, "Jenkins Status", m);
                }
                Ok(msg)
            }
            "clear-credentials" => {
                host::secret_delete(SECRET_BASIC_AUTH)?;
                let msg = "Cleared saved Jenkins credentials.".to_owned();
                host::notify(NotificationLevel::Info, "Jenkins Status", &msg);
                let _ = refresh_active_tab(false);
                Ok(Some(msg))
            }
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }
}

impl Views for JenkinsStatusPlugin {
    fn render(&mut self, view: &str, _viewport: Option<Viewport>, _ctx: &Invocation) -> Result<View, Error> {
        if view != VIEW_ID {
            return Err(Error::NotFound(view.into()));
        }
        let cfg = read_config();
        let start = start_payload(&cfg).to_string().replace('<', "\\u003c");
        let page = PAGE.replacen(r#""__START__""#, &start, 1);
        Ok(View::new(Body::Html(page)))
    }

    fn handle(&mut self, view: &str, event: ViewEvent, _ctx: &Invocation) -> Result<(), Error> {
        if view != VIEW_ID {
            return Err(Error::NotFound(view.into()));
        }
        match event {
            ViewEvent::Button(b) if b == "refresh" => refresh_active_tab(false),
            ViewEvent::Button(b) if b == "configure" => {
                if let Some(msg) = prompt_configure_server(None)? {
                    host::notify(NotificationLevel::Info, "Jenkins Status", &msg);
                }
                Ok(())
            }
            ViewEvent::Button(b) if b == "settings" => host::open_settings(None),
            ViewEvent::Message(raw) => {
                let Ok(v) = serde_json::from_str::<Value>(&raw) else {
                    return Ok(());
                };
                match v.get("op").and_then(Value::as_str) {
                    Some("ready") => {
                        let tab = normalize_tab(v.get("tab").and_then(Value::as_str).or(Some(read_active_tab())));
                        if tab == TAB_EXECUTORS {
                            refresh_executors()
                        } else {
                            let view_name = v.get("view").and_then(Value::as_str);
                            refresh_board(view_name, true)
                        }
                    }
                    Some("refresh") => {
                        let tab = normalize_tab(v.get("tab").and_then(Value::as_str).or(Some(read_active_tab())));
                        if tab == TAB_EXECUTORS {
                            refresh_executors()
                        } else {
                            let view_name = v.get("view").and_then(Value::as_str);
                            let need_views = v.get("needViews").and_then(Value::as_bool).unwrap_or(false);
                            refresh_board(view_name, need_views)
                        }
                    }
                    Some("select_view") => {
                        let view_name = v.get("view").and_then(Value::as_str).unwrap_or("");
                        let _ = storage::set(STORAGE_SELECTED_VIEW, view_name);
                        refresh_board(Some(view_name), false)
                    }
                    Some("select_tab") => {
                        let tab = normalize_tab(v.get("tab").and_then(Value::as_str));
                        let _ = storage::set(STORAGE_ACTIVE_TAB, tab);
                        if tab == TAB_EXECUTORS {
                            refresh_executors()
                        } else {
                            let view_name = v.get("view").and_then(Value::as_str);
                            let need_views = v.get("needViews").and_then(Value::as_bool).unwrap_or(false);
                            refresh_board(view_name, need_views)
                        }
                    }
                    Some("refresh_executors") => refresh_executors(),
                    Some("set_refresh_interval") => {
                        let secs = v.get("seconds").and_then(Value::as_u64).unwrap_or(0);
                        let clamped = match secs {
                            0 | 5 | 10 | 30 | 60 | 1800 | 3600 => secs,
                            other => other.min(86_400),
                        };
                        let _ = storage::set(STORAGE_REFRESH_INTERVAL, &clamped.to_string());
                        let cfg = read_config();
                        post(&json!({
                            "op": "config",
                            "config": start_payload(&cfg),
                        }))
                    }
                    Some("job_builds") => {
                        let Some(job) = v.get("job").and_then(Value::as_str) else {
                            return Ok(());
                        };
                        let cfg = read_config();
                        match jenkins::fetch_job_builds(&cfg, job) {
                            Ok(builds) => post(&json!({
                                "op": "builds",
                                "job": job,
                                "builds": builds,
                            })),
                            Err(err) => post(&json!({
                                "op": "builds_error",
                                "job": job,
                                "message": err,
                            })),
                        }
                    }
                    Some("prepare_build") => {
                        let Some(job) = v.get("job").and_then(Value::as_str) else {
                            return Ok(());
                        };
                        let cfg = read_config();
                        match jenkins::fetch_job_parameters(&cfg, job) {
                            Ok(params) => {
                                if params.is_empty() && !cfg.confirm_before_deploy {
                                    match jenkins::trigger_build(&cfg, job, None) {
                                        Ok(()) => {
                                            host::notify(
                                                NotificationLevel::Info,
                                                "Jenkins Status",
                                                &format!("Triggered build for {job}."),
                                            );
                                            post(&json!({ "op": "triggered", "job": job }))?;
                                            refresh_board(None, false)
                                        }
                                        Err(err) => post(&json!({
                                            "op": "error",
                                            "config": start_payload(&cfg),
                                            "message": err,
                                        })),
                                    }
                                } else {
                                    post(&json!({
                                        "op": "deploy_dialog",
                                        "job": job,
                                        "params": params,
                                        "confirmBeforeDeploy": cfg.confirm_before_deploy,
                                    }))
                                }
                            }
                            Err(err) => post(&json!({
                                "op": "error",
                                "config": start_payload(&cfg),
                                "message": err,
                            })),
                        }
                    }
                    Some("trigger_build") => {
                        let Some(job) = v.get("job").and_then(Value::as_str) else {
                            return Ok(());
                        };
                        let params: Option<Vec<(String, String)>> = v.get("parameters").and_then(|raw_params| {
                            if let Some(arr) = raw_params.as_array() {
                                Some(
                                    arr.iter()
                                        .filter_map(|item| {
                                            let name = item.get("name")?.as_str()?.to_owned();
                                            let value = item.get("value")?.as_str().unwrap_or("").to_owned();
                                            Some((name, value))
                                        })
                                        .collect(),
                                )
                            } else {
                                raw_params.as_object().map(|obj| {
                                    obj.iter()
                                        .map(|(k, val)| {
                                            let s = match val {
                                                Value::String(v) => v.clone(),
                                                Value::Bool(b) => b.to_string(),
                                                Value::Number(n) => n.to_string(),
                                                Value::Null => String::new(),
                                                other => other.to_string(),
                                            };
                                            (k.clone(), s)
                                        })
                                        .collect()
                                })
                            }
                        });
                        let cfg = read_config();
                        match jenkins::trigger_build(&cfg, job, params.as_deref()) {
                            Ok(()) => {
                                host::notify(
                                    NotificationLevel::Info,
                                    "Jenkins Status",
                                    &format!("Triggered build for {job}."),
                                );
                                post(&json!({ "op": "triggered", "job": job }))?;
                                refresh_board(None, false)
                            }
                            Err(err) => post(&json!({
                                "op": "error",
                                "config": start_payload(&cfg),
                                "message": err,
                            })),
                        }
                    }
                    Some("open_url") => {
                        if let Some(url) = v.get("url").and_then(Value::as_str)
                            && (url.starts_with("http://") || url.starts_with("https://"))
                        {
                            host::open_url(url)?;
                        }
                        Ok(())
                    }
                    Some("configure_server") => {
                        if let Some(msg) = prompt_configure_server(None)? {
                            host::notify(NotificationLevel::Info, "Jenkins Status", &msg);
                        }
                        Ok(())
                    }
                    Some("configure_credentials") => {
                        if let Some(msg) = prompt_configure_credentials()? {
                            host::notify(NotificationLevel::Info, "Jenkins Status", &msg);
                        }
                        Ok(())
                    }
                    Some("open_settings") => host::open_settings(None),
                    Some("open_permissions") => host::open_permissions(),
                    _ => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }
}

register_plugin!(JenkinsStatusPlugin, views);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::HttpResponse;
    use openidea_plugin::mock::MockHost;

    #[test]
    fn renders_sidebar_view_with_toolbar_and_initial_config() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        let mut plugin = JenkinsStatusPlugin;

        let View { body: Body::Html(html), toolbar, .. } =
            plugin.render(VIEW_ID, None, &host.invocation()).unwrap()
        else {
            panic!("expected HTML view");
        };
        assert!(html.contains("https://ci.example.com"), "html missing serverUrl");
        assert!(toolbar.is_empty());
    }

    #[test]
    fn refreshes_board_and_sends_basic_auth_header_when_secret_is_set() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com", "secrets"]);
        host.set_secret(SECRET_BASIC_AUTH, "YWxpY2U6dG9rZW4=");
        host.on_fetch(|_| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: br#"{"jobs":[{"name":"web-app","url":"https://ci.example.com/job/web-app/","color":"blue","buildable":true,"inQueue":false,"lastBuild":{"number":7,"result":"SUCCESS","building":false,"timestamp":1700000000000,"duration":5000,"url":"https://ci.example.com/job/web-app/7/"},"healthReport":[{"score":100,"description":"Stable"}]}],"views":[{"name":"All","url":"https://ci.example.com/","jobs":[{"name":"web-app"}]}]}"#.to_vec(),
            })
        });

        let mut plugin = JenkinsStatusPlugin;
        plugin
            .run_command("configure-server", &host.invocation(), Some("https://ci.example.com/"))
            .unwrap();

        let msgs = host.view_messages();
        let reqs = host.requests();
        assert_eq!(reqs.len(), 1, "expected 1 request, messages={msgs:?}");
        assert!(reqs[0].url.starts_with("https://ci.example.com/api/json?tree="));
        assert!(
            reqs[0]
                .headers
                .contains(&("Authorization".into(), "Basic YWxpY2U6dG9rZW4=".into()))
        );

        let (view, raw) = msgs.last().unwrap();
        assert_eq!(view, VIEW_ID);
        let msg: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(msg["op"], "board");
        assert_eq!(msg["board"]["counts"]["success"], 1);
        assert_eq!(msg["board"]["jobs"][0]["name"], "web-app");
    }

    #[test]
    fn refreshes_only_selected_view_and_persists_refresh_interval() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        host.on_fetch(|req| {
            if req.url.contains("/view/Backend/api/json") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"jobs":[{"name":"api-service","url":"https://ci.example.com/job/api-service/","color":"red","buildable":true,"inQueue":false,"lastBuild":null,"healthReport":[]}]}"#.to_vec(),
                })
            } else {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"jobs":[],"views":[]}"#.to_vec(),
                })
            }
        });

        let mut plugin = JenkinsStatusPlugin;
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"set_refresh_interval","seconds":10}"#.into()),
                &host.invocation(),
            )
            .unwrap();
        assert_eq!(read_config().refresh_interval_secs, 10);

        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"select_view","view":"Backend"}"#.into()),
                &host.invocation(),
            )
            .unwrap();

        let reqs = host.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].url.starts_with("https://ci.example.com/view/Backend/api/json?tree="));
        let (_, raw) = host.view_messages().pop().unwrap();
        let msg: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(msg["op"], "board");
        assert_eq!(msg["selectedView"], "Backend");
        assert_eq!(msg["board"]["jobs"][0]["name"], "api-service");
    }

    #[test]
    fn switches_to_executors_tab_and_fetches_executor_status() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        host.on_fetch(|req| {
            if req.url.contains("/computer/api/json") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"computer":[{"displayName":"Built-In Node","offline":false,"temporarilyOffline":false,"offlineCauseReason":"","idle":false,"numExecutors":1,"executors":[{"number":0,"idle":false,"likelyStuck":false,"progress":50,"currentExecutable":{"number":8,"fullDisplayName":"web-app #8","url":"https://ci.example.com/job/web-app/8/","timestamp":1700000000000,"estimatedDuration":30000,"building":true}}],"oneOffExecutors":[]}]}"#.to_vec(),
                })
            } else if req.url.contains("/queue/api/json") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"items":[{"id":1,"inQueueSince":1700000001000,"why":"Waiting for executor","stuck":false,"blocked":false,"buildable":true,"task":{"name":"worker","url":"https://ci.example.com/job/worker/"}}]}"#.to_vec(),
                })
            } else {
                Ok(HttpResponse { status: 404, headers: vec![], body: vec![] })
            }
        });

        let mut plugin = JenkinsStatusPlugin;
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"select_tab","tab":"executors"}"#.into()),
                &host.invocation(),
            )
            .unwrap();

        let (_, raw) = host.view_messages().pop().unwrap();
        let msg: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(msg["op"], "executors");
        assert_eq!(msg["executors"]["summary"]["busyExecutors"], 1);
        assert_eq!(msg["executors"]["summary"]["queuedItems"], 1);
        assert_eq!(msg["executors"]["nodes"][0]["displayName"], "Built-In Node");
    }

    #[test]
    fn reports_unconfigured_state_when_server_url_missing() {
        let host = MockHost::install().with_capabilities(&["storage"]);
        let mut plugin = JenkinsStatusPlugin;
        plugin
            .handle(VIEW_ID, ViewEvent::Message(r#"{"op":"ready"}"#.into()), &host.invocation())
            .unwrap();

        let (_, raw) = host.view_messages().pop().unwrap();
        let msg: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(msg["op"], "unconfigured");
    }

    #[test]
    fn triggers_build_with_csrf_crumb() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        host.on_fetch(|req| {
            if req.url.ends_with("/crumbIssuer/api/json") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"crumbRequestField":"Jenkins-Crumb","crumb":"abc123"}"#.to_vec(),
                })
            } else if req.url.ends_with("/job/my%20job/build") {
                assert!(req.headers.contains(&("Jenkins-Crumb".into(), "abc123".into())));
                Ok(HttpResponse { status: 201, headers: vec![], body: vec![] })
            } else {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"jobs":[],"views":[]}"#.to_vec(),
                })
            }
        });

        let mut plugin = JenkinsStatusPlugin;
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"trigger_build","job":"my job"}"#.into()),
                &host.invocation(),
            )
            .unwrap();

        let notes = host.notifications();
        assert!(notes.iter().any(|n| n.body.contains("Triggered build for my job")));
    }

    #[test]
    fn prepares_parameterized_build_and_triggers_build_with_parameters() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        host.on_fetch(|req| {
            if req.url.contains("/job/deploy-svc/api/json?tree=") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"property":[{"parameterDefinitions":[{"name":"RELEASE_NOTE","type":"TextParameterDefinition","description":"Release note","defaultParameterValue":{"value":"init"}}]}],"actions":[]}"#.to_vec(),
                })
            } else if req.url.ends_with("/crumbIssuer/api/json") {
                Ok(HttpResponse { status: 404, headers: vec![], body: vec![] })
            } else if req.url.ends_with("/job/deploy-svc/buildWithParameters") {
                assert!(
                    req.headers
                        .contains(&("Content-Type".into(), "application/x-www-form-urlencoded".into()))
                );
                assert_eq!(req.body.as_deref(), Some(b"RELEASE_NOTE=hotfix%201".as_slice()));
                Ok(HttpResponse { status: 201, headers: vec![], body: vec![] })
            } else {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"jobs":[],"views":[]}"#.to_vec(),
                })
            }
        });

        let mut plugin = JenkinsStatusPlugin;
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"prepare_build","job":"deploy-svc"}"#.into()),
                &host.invocation(),
            )
            .unwrap();
        let (_, raw) = host.view_messages().pop().unwrap();
        let dialog: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(dialog["op"], "deploy_dialog");
        assert_eq!(dialog["confirmBeforeDeploy"], true);
        assert_eq!(dialog["params"][0]["name"], "RELEASE_NOTE");

        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(
                    r#"{"op":"trigger_build","job":"deploy-svc","parameters":[{"name":"RELEASE_NOTE","value":"hotfix 1"}]}"#
                        .into(),
                ),
                &host.invocation(),
            )
            .unwrap();
        assert!(host.notifications().iter().any(|n| n.body.contains("Triggered build for deploy-svc")));
    }

    #[test]
    fn respects_confirm_before_deploy_default_and_disabled_setting() {
        let host = MockHost::install().with_capabilities(&["storage", "net:ci.example.com"]);
        host.set_setting("serverUrl", r#""https://ci.example.com""#);
        host.on_fetch(|req| {
            if req.url.contains("/job/plain-job/api/json?tree=") {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"property":[],"actions":[]}"#.to_vec(),
                })
            } else if req.url.ends_with("/job/plain-job/build") {
                Ok(HttpResponse { status: 201, headers: vec![], body: vec![] })
            } else {
                Ok(HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: br#"{"jobs":[],"views":[]}"#.to_vec(),
                })
            }
        });

        let mut plugin = JenkinsStatusPlugin;
        // Default: confirmBeforeDeploy == true -> opens confirmation dialog
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"prepare_build","job":"plain-job"}"#.into()),
                &host.invocation(),
            )
            .unwrap();
        let (_, raw) = host.view_messages().pop().unwrap();
        let msg: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(msg["op"], "deploy_dialog");
        assert_eq!(msg["params"].as_array().unwrap().len(), 0);

        // Disabled: confirmBeforeDeploy == false -> triggers immediately
        host.set_setting("confirmBeforeDeploy", "false");
        plugin
            .handle(
                VIEW_ID,
                ViewEvent::Message(r#"{"op":"prepare_build","job":"plain-job"}"#.into()),
                &host.invocation(),
            )
            .unwrap();
        assert!(host.notifications().iter().any(|n| n.body.contains("Triggered build for plain-job")));
    }
}
