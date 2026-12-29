//! Jenkins REST API client, data models, and URL/encoding helpers.

use openidea_plugin::host;
use openidea_plugin::{Error, HttpRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SECRET_BASIC_AUTH: &str = "basic-auth";
const ROOT_BOARD_TREE: &str = "jobs[name,url,color,buildable,inQueue,lastBuild[number,result,building,timestamp,duration,estimatedDuration,url],healthReport[score,description]],views[name,url,jobs[name]]";
const VIEW_BOARD_TREE: &str = "jobs[name,url,color,buildable,inQueue,lastBuild[number,result,building,timestamp,duration,estimatedDuration,url],healthReport[score,description]]";
const VIEWS_ONLY_TREE: &str = "views[name,url,jobs[name]]";
const BUILDS_TREE: &str = "builds[number,result,building,timestamp,duration,url]{0,10}";
const PARAMS_TREE: &str = "property[parameterDefinitions[name,type,description,choices,defaultParameterValue[value]]],actions[parameterDefinitions[name,type,description,choices,defaultParameterValue[value]]]";
const COMPUTERS_TREE: &str = "computer[displayName,offline,temporarilyOffline,offlineCauseReason,idle,numExecutors,executors[number,idle,likelyStuck,progress,currentExecutable[number,fullDisplayName,url,timestamp,estimatedDuration,building]],oneOffExecutors[number,idle,likelyStuck,progress,currentExecutable[number,fullDisplayName,url,timestamp,estimatedDuration,building]]]";
const QUEUE_TREE: &str = "items[id,inQueueSince,why,stuck,blocked,buildable,task[name,url]]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JenkinsConfig {
    pub server_url: String,
    pub default_view: String,
    pub refresh_interval_secs: u64,
    pub timeout_ms: u32,
    pub confirm_before_deploy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobParameter {
    pub name: String,
    pub param_type: String,
    pub description: String,
    pub default_value: String,
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobStatus {
    Success,
    Failed,
    Unstable,
    Building,
    Aborted,
    Disabled,
    NotBuilt,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildSummary {
    pub number: u64,
    pub result: Option<String>,
    pub building: bool,
    pub timestamp: u64,
    pub duration: u64,
    pub estimated_duration: Option<i64>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JenkinsJob {
    pub name: String,
    pub url: String,
    pub color: String,
    pub status: JobStatus,
    pub building: bool,
    pub buildable: bool,
    pub in_queue: bool,
    pub health_score: Option<u8>,
    pub health_description: Option<String>,
    pub last_build: Option<BuildSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JenkinsView {
    pub name: String,
    pub url: String,
    pub job_names: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusCounts {
    pub total: usize,
    pub success: usize,
    pub failed: usize,
    pub unstable: usize,
    pub building: usize,
    pub other: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSnapshot {
    pub jobs: Vec<JenkinsJob>,
    pub views: Vec<JenkinsView>,
    pub counts: StatusCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutableInfo {
    pub number: Option<u64>,
    pub full_display_name: String,
    pub url: String,
    pub timestamp: u64,
    pub estimated_duration: Option<i64>,
    pub building: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorItem {
    pub number: u32,
    pub idle: bool,
    pub likely_stuck: bool,
    pub progress: i32,
    pub one_off: bool,
    pub current_executable: Option<ExecutableInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeExecutors {
    pub display_name: String,
    pub offline: bool,
    pub temporarily_offline: bool,
    pub offline_cause_reason: String,
    pub idle: bool,
    pub num_executors: u32,
    pub busy_executors: usize,
    pub executors: Vec<ExecutorItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: u64,
    pub task_name: String,
    pub task_url: String,
    pub why: String,
    pub in_queue_since: u64,
    pub stuck: bool,
    pub blocked: bool,
    pub buildable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorSummary {
    pub total_nodes: usize,
    pub online_nodes: usize,
    pub offline_nodes: usize,
    pub total_executors: usize,
    pub busy_executors: usize,
    pub idle_executors: usize,
    pub queued_items: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorSnapshot {
    pub nodes: Vec<NodeExecutors>,
    pub queue: Vec<QueueItem>,
    pub summary: ExecutorSummary,
}

#[derive(Debug, Deserialize)]
struct RawBoardResponse {
    #[serde(default)]
    jobs: Vec<RawJob>,
    #[serde(default)]
    views: Vec<RawView>,
}

#[derive(Debug, Deserialize)]
struct RawViewsResponse {
    #[serde(default)]
    views: Vec<RawView>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawJob {
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    color: Option<String>,
    #[serde(default = "default_true")]
    buildable: bool,
    #[serde(default)]
    in_queue: bool,
    #[serde(default)]
    last_build: Option<RawBuild>,
    #[serde(default)]
    health_report: Vec<RawHealth>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBuild {
    number: u64,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    building: bool,
    #[serde(default)]
    timestamp: u64,
    #[serde(default)]
    duration: u64,
    #[serde(default)]
    estimated_duration: Option<i64>,
    #[serde(default)]
    url: String,
}

#[derive(Debug, Deserialize)]
struct RawHealth {
    #[serde(default)]
    score: Option<u8>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawViewJobRef {
    name: String,
}

#[derive(Debug, Deserialize)]
struct RawView {
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    jobs: Vec<RawViewJobRef>,
}

#[derive(Debug, Deserialize)]
struct RawBuildsResponse {
    #[serde(default)]
    builds: Vec<RawBuild>,
}

#[derive(Debug, Deserialize)]
struct RawParamsResponse {
    #[serde(default)]
    property: Vec<Option<RawParamContainer>>,
    #[serde(default)]
    actions: Vec<Option<RawParamContainer>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawParamContainer {
    #[serde(default)]
    parameter_definitions: Vec<RawParamDef>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawParamDef {
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    param_type: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    choices: Option<Vec<Value>>,
    #[serde(default)]
    default_parameter_value: Option<RawDefaultParamValue>,
}

#[derive(Debug, Deserialize)]
struct RawDefaultParamValue {
    #[serde(default)]
    value: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawComputersResponse {
    #[serde(default)]
    computer: Vec<RawComputer>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComputer {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    offline: bool,
    #[serde(default)]
    temporarily_offline: bool,
    #[serde(default)]
    offline_cause_reason: Option<String>,
    #[serde(default)]
    idle: bool,
    #[serde(default)]
    num_executors: u32,
    #[serde(default)]
    executors: Vec<RawExecutor>,
    #[serde(default)]
    one_off_executors: Vec<RawExecutor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawExecutor {
    #[serde(default)]
    number: u32,
    #[serde(default = "default_true")]
    idle: bool,
    #[serde(default)]
    likely_stuck: bool,
    #[serde(default = "default_progress")]
    progress: i32,
    #[serde(default)]
    current_executable: Option<RawExecutable>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawExecutable {
    #[serde(default)]
    number: Option<u64>,
    #[serde(default)]
    full_display_name: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    timestamp: u64,
    #[serde(default)]
    estimated_duration: Option<i64>,
    #[serde(default)]
    building: bool,
}

#[derive(Debug, Deserialize)]
struct RawQueueResponse {
    #[serde(default)]
    items: Vec<RawQueueItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawQueueItem {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    in_queue_since: u64,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    stuck: bool,
    #[serde(default)]
    blocked: bool,
    #[serde(default)]
    buildable: bool,
    #[serde(default)]
    task: Option<RawQueueTask>,
}

#[derive(Debug, Deserialize)]
struct RawQueueTask {
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
}

fn default_true() -> bool {
    true
}

fn default_progress() -> i32 {
    -1
}

/// Normalizes a Jenkins base URL by trimming whitespace and trailing slashes.
pub fn normalize_server_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Jenkins Server URL is empty.".into());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Jenkins Server URL must start with http:// or https://.".into());
    }
    Ok(trimmed.to_owned())
}

/// Maps Jenkins `color` strings (e.g. `blue`, `red_anime`, `yellow`, `disabled`)
/// to a normalized `(JobStatus, is_building)` pair.
pub fn parse_jenkins_color(color: Option<&str>, last_building: bool) -> (JobStatus, bool) {
    let raw = color.unwrap_or("notbuilt");
    let animated = raw.ends_with("_anime");
    let base = raw.strip_suffix("_anime").unwrap_or(raw);
    let building = animated || last_building;

    if building {
        return (JobStatus::Building, true);
    }

    let status = match base {
        "blue" => JobStatus::Success,
        "red" => JobStatus::Failed,
        "yellow" => JobStatus::Unstable,
        "aborted" => JobStatus::Aborted,
        "disabled" => JobStatus::Disabled,
        "notbuilt" | "grey" | "gray" => JobStatus::NotBuilt,
        _ => JobStatus::Unknown,
    };
    (status, false)
}

/// Percent-encodes a single URL path segment (RFC 3986 unreserved characters kept raw).
pub fn encode_path_segment(segment: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        let is_unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if is_unreserved {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

/// Encodes bytes as standard Base64 (used for HTTP Basic Auth `username:apiToken`).
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn build_board_url(base_url: &str, view: Option<&str>) -> String {
    let base = base_url.trim_end_matches('/');
    match view.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => format!("{base}/view/{}/api/json?tree={VIEW_BOARD_TREE}", encode_path_segment(v)),
        None => format!("{base}/api/json?tree={ROOT_BOARD_TREE}"),
    }
}

pub fn build_views_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/api/json?tree={VIEWS_ONLY_TREE}")
}

pub fn build_job_builds_url(base_url: &str, job_name: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/job/{}/api/json?tree={BUILDS_TREE}", encode_path_segment(job_name))
}

pub fn build_trigger_url(base_url: &str, job_name: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/job/{}/build", encode_path_segment(job_name))
}

pub fn build_trigger_with_params_url(base_url: &str, job_name: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/job/{}/buildWithParameters", encode_path_segment(job_name))
}

pub fn build_job_params_url(base_url: &str, job_name: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/job/{}/api/json?tree={PARAMS_TREE}", encode_path_segment(job_name))
}

pub fn encode_form_body(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", encode_path_segment(k), encode_path_segment(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn build_computers_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/computer/api/json?tree={COMPUTERS_TREE}")
}

pub fn build_queue_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    format!("{base}/queue/api/json?tree={QUEUE_TREE}")
}

fn convert_views(raw_views: Vec<RawView>) -> Vec<JenkinsView> {
    raw_views
        .into_iter()
        .map(|v| JenkinsView {
            name: v.name,
            url: v.url,
            job_names: v.jobs.into_iter().map(|j| j.name).collect(),
        })
        .collect()
}

pub fn parse_board_response(body: &str) -> Result<BoardSnapshot, String> {
    let raw: RawBoardResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins API response: {e}"))?;

    let mut counts = StatusCounts { total: raw.jobs.len(), ..StatusCounts::default() };
    let mut jobs = Vec::with_capacity(raw.jobs.len());

    for j in raw.jobs {
        let last_building = j.last_build.as_ref().is_some_and(|b| b.building);
        let (status, building) = parse_jenkins_color(j.color.as_deref(), last_building);
        match status {
            JobStatus::Success => counts.success += 1,
            JobStatus::Failed => counts.failed += 1,
            JobStatus::Unstable => counts.unstable += 1,
            JobStatus::Building => counts.building += 1,
            _ => counts.other += 1,
        }
        let health = j.health_report.first();
        jobs.push(JenkinsJob {
            name: j.name,
            url: j.url,
            color: j.color.unwrap_or_else(|| "notbuilt".into()),
            status,
            building,
            buildable: j.buildable,
            in_queue: j.in_queue,
            health_score: health.and_then(|h| h.score),
            health_description: health.and_then(|h| h.description.clone()),
            last_build: j.last_build.map(Into::into),
        });
    }

    let views = convert_views(raw.views);
    Ok(BoardSnapshot { jobs, views, counts })
}

pub fn parse_views_response(body: &str) -> Result<Vec<JenkinsView>, String> {
    let raw: RawViewsResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins views response: {e}"))?;
    Ok(convert_views(raw.views))
}

pub fn parse_builds_response(body: &str) -> Result<Vec<BuildSummary>, String> {
    let raw: RawBuildsResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins builds response: {e}"))?;
    Ok(raw.builds.into_iter().map(Into::into).collect())
}

fn value_to_param_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

pub fn parse_job_parameters_response(body: &str) -> Result<Vec<JobParameter>, String> {
    let raw: RawParamsResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins parameters response: {e}"))?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    // Jenkins may include null placeholders among unrelated actions or properties.
    for container in raw.property.into_iter().chain(raw.actions).flatten() {
        for def in container.parameter_definitions {
            let name = def.name.trim().to_owned();
            if name.is_empty() || !seen.insert(name.clone()) {
                continue;
            }
            let choices = def
                .choices
                .unwrap_or_default()
                .iter()
                .map(value_to_param_string)
                .collect::<Vec<_>>();
            let default_value = def
                .default_parameter_value
                .and_then(|d| d.value)
                .map(|v| value_to_param_string(&v))
                .unwrap_or_else(|| choices.first().cloned().unwrap_or_default());
            out.push(JobParameter {
                name,
                param_type: def.param_type,
                description: def.description.unwrap_or_default().trim().to_owned(),
                default_value,
                choices,
            });
        }
    }
    Ok(out)
}

fn convert_executor(raw: RawExecutor, one_off: bool) -> ExecutorItem {
    let current_executable = raw.current_executable.map(|ex| ExecutableInfo {
        number: ex.number,
        full_display_name: ex
            .full_display_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match ex.number {
                Some(n) => format!("Build #{n}"),
                None => "Running task".into(),
            }),
        url: ex.url.unwrap_or_default(),
        timestamp: ex.timestamp,
        estimated_duration: ex.estimated_duration,
        building: ex.building,
    });
    let idle = raw.idle && current_executable.is_none();
    ExecutorItem {
        number: raw.number,
        idle,
        likely_stuck: raw.likely_stuck,
        progress: raw.progress,
        one_off,
        current_executable,
    }
}

pub fn parse_computers_response(body: &str) -> Result<Vec<NodeExecutors>, String> {
    let raw: RawComputersResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins computers response: {e}"))?;

    let mut nodes = Vec::with_capacity(raw.computer.len());
    for comp in raw.computer {
        let mut executors: Vec<ExecutorItem> = comp
            .executors
            .into_iter()
            .map(|e| convert_executor(e, false))
            .collect();
        for one_off in comp.one_off_executors {
            let item = convert_executor(one_off, true);
            if !item.idle || item.current_executable.is_some() {
                executors.push(item);
            }
        }
        let busy_executors = executors.iter().filter(|e| !e.idle).count();
        nodes.push(NodeExecutors {
            display_name: if comp.display_name.trim().is_empty() {
                "Built-In Node".into()
            } else {
                comp.display_name
            },
            offline: comp.offline,
            temporarily_offline: comp.temporarily_offline,
            offline_cause_reason: comp.offline_cause_reason.unwrap_or_default().trim().to_owned(),
            idle: comp.idle,
            num_executors: comp.num_executors,
            busy_executors,
            executors,
        });
    }
    Ok(nodes)
}

pub fn parse_queue_response(body: &str) -> Result<Vec<QueueItem>, String> {
    let raw: RawQueueResponse =
        serde_json::from_str(body).map_err(|e| format!("Failed to parse Jenkins queue response: {e}"))?;
    Ok(raw
        .items
        .into_iter()
        .map(|item| {
            let (task_name, task_url) = match item.task {
                Some(t) => (t.name, t.url),
                None => (format!("Queue #{}", item.id), String::new()),
            };
            QueueItem {
                id: item.id,
                task_name,
                task_url,
                why: item.why.unwrap_or_default().trim().to_owned(),
                in_queue_since: item.in_queue_since,
                stuck: item.stuck,
                blocked: item.blocked,
                buildable: item.buildable,
            }
        })
        .collect())
}

pub fn summarize_executors(nodes: &[NodeExecutors], queue: &[QueueItem]) -> ExecutorSummary {
    let mut summary = ExecutorSummary {
        total_nodes: nodes.len(),
        queued_items: queue.len(),
        ..ExecutorSummary::default()
    };
    for node in nodes {
        if node.offline {
            summary.offline_nodes += 1;
        } else {
            summary.online_nodes += 1;
        }
        for ex in &node.executors {
            if !ex.one_off {
                summary.total_executors += 1;
                if ex.idle {
                    summary.idle_executors += 1;
                } else {
                    summary.busy_executors += 1;
                }
            } else if !ex.idle {
                summary.busy_executors += 1;
            }
        }
    }
    summary
}

impl From<RawBuild> for BuildSummary {
    fn from(b: RawBuild) -> Self {
        Self {
            number: b.number,
            result: b.result,
            building: b.building,
            timestamp: b.timestamp,
            duration: b.duration,
            estimated_duration: b.estimated_duration,
            url: b.url,
        }
    }
}

fn attach_auth_and_timeout(mut req: HttpRequest, timeout_ms: u32) -> HttpRequest {
    req = req.header("Accept", "application/json");
    if host::secret_is_set(SECRET_BASIC_AUTH) {
        req = req.header("Authorization", &format!("Basic {{{{secret:{SECRET_BASIC_AUTH}}}}}"));
    }
    req.timeout_ms = Some(timeout_ms);
    req
}

fn describe_http_error(server_url: &str, err: Error) -> String {
    match err {
        Error::Denied(reason) => {
            if server_url.starts_with("http://")
                && !server_url.starts_with("http://localhost")
                && !server_url.starts_with("http://127.0.0.1")
                && !server_url.starts_with("http://[::1]")
            {
                format!(
                    "Network access to {server_url} was denied ({reason}). For plain HTTP Jenkins servers, set Jenkins Server URL in Settings › Plugins › Jenkins Status and approve the HTTP permission, or switch to https://."
                )
            } else {
                format!(
                    "Network access to {server_url} was denied ({reason}). Grant access in Settings › Plugins › Jenkins Status."
                )
            }
        }
        Error::Failed(msg) if msg.contains("timed out") => {
            format!("Request to {server_url} timed out. Check network connectivity or increase requestTimeoutMs.")
        }
        Error::Failed(msg) => format!("Could not reach {server_url}: {msg}"),
        other => format!("Request failed: {other}"),
    }
}

fn describe_status_error(status: u16, body: &str) -> String {
    match status {
        401 | 403 => {
            "Authentication required or forbidden (HTTP 401/403). Configure Jenkins username & API token.".into()
        }
        404 => "Endpoint not found (HTTP 404). Verify the Jenkins Server URL and View name.".into(),
        _ => {
            let snippet: String = body.chars().take(160).collect();
            if snippet.trim().is_empty() {
                format!("Jenkins returned HTTP {status}.")
            } else {
                format!("Jenkins returned HTTP {status}: {}", snippet.trim())
            }
        }
    }
}

/// Fetches the Jenkins job board (optionally scoped to a Jenkins view).
pub fn fetch_board(config: &JenkinsConfig, view: Option<&str>) -> Result<BoardSnapshot, String> {
    let url = build_board_url(&config.server_url, view);
    let req = attach_auth_and_timeout(HttpRequest::get(&url), config.timeout_ms);
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if resp.status != 200 {
        return Err(describe_status_error(resp.status, &resp.text()));
    }
    parse_board_response(&resp.text())
}

/// Fetches top-level Jenkins views (tags) and their job names.
pub fn fetch_views(config: &JenkinsConfig) -> Result<Vec<JenkinsView>, String> {
    let url = build_views_url(&config.server_url);
    let req = attach_auth_and_timeout(HttpRequest::get(&url), config.timeout_ms);
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if resp.status != 200 {
        return Err(describe_status_error(resp.status, &resp.text()));
    }
    parse_views_response(&resp.text())
}

/// Fetches the Jenkins Build Executor Status (`/computer/api/json`) and Build Queue (`/queue/api/json`).
pub fn fetch_executor_status(config: &JenkinsConfig) -> Result<ExecutorSnapshot, String> {
    let computers_url = build_computers_url(&config.server_url);
    let req = attach_auth_and_timeout(HttpRequest::get(&computers_url), config.timeout_ms);
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if resp.status != 200 {
        return Err(describe_status_error(resp.status, &resp.text()));
    }
    let nodes = parse_computers_response(&resp.text())?;

    let queue_url = build_queue_url(&config.server_url);
    let queue_req = attach_auth_and_timeout(HttpRequest::get(&queue_url), config.timeout_ms);
    let queue = match host::fetch(&queue_req) {
        Ok(qresp) if qresp.status == 200 => parse_queue_response(&qresp.text()).unwrap_or_default(),
        _ => Vec::new(),
    };

    let summary = summarize_executors(&nodes, &queue);
    Ok(ExecutorSnapshot { nodes, queue, summary })
}

/// Fetches the most recent builds for a single Jenkins job.
pub fn fetch_job_builds(config: &JenkinsConfig, job_name: &str) -> Result<Vec<BuildSummary>, String> {
    let url = build_job_builds_url(&config.server_url, job_name);
    let req = attach_auth_and_timeout(HttpRequest::get(&url), config.timeout_ms);
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if resp.status != 200 {
        return Err(describe_status_error(resp.status, &resp.text()));
    }
    parse_builds_response(&resp.text())
}

/// Fetches parameter definitions for a parameterized Jenkins job (empty if none).
pub fn fetch_job_parameters(config: &JenkinsConfig, job_name: &str) -> Result<Vec<JobParameter>, String> {
    let url = build_job_params_url(&config.server_url, job_name);
    let req = attach_auth_and_timeout(HttpRequest::get(&url), config.timeout_ms);
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if resp.status != 200 {
        return Err(describe_status_error(resp.status, &resp.text()));
    }
    parse_job_parameters_response(&resp.text())
}

/// Fetches an optional Jenkins CSRF crumb (`Jenkins-Crumb`) before POST requests.
fn fetch_crumb(config: &JenkinsConfig) -> Option<(String, String)> {
    let url = format!("{}/crumbIssuer/api/json", config.server_url.trim_end_matches('/'));
    let req = attach_auth_and_timeout(HttpRequest::get(&url), config.timeout_ms);
    let resp = host::fetch(&req).ok()?;
    if resp.status != 200 {
        return None;
    }
    let v: Value = serde_json::from_str(&resp.text()).ok()?;
    let field = v.get("crumbRequestField")?.as_str()?.to_owned();
    let crumb = v.get("crumb")?.as_str()?.to_owned();
    Some((field, crumb))
}

/// Triggers a new build for `job_name` (with optional form parameters).
pub fn trigger_build(
    config: &JenkinsConfig,
    job_name: &str,
    parameters: Option<&[(String, String)]>,
) -> Result<(), String> {
    let mut req = match parameters {
        Some(params) => {
            let url = build_trigger_with_params_url(&config.server_url, job_name);
            let body = encode_form_body(params);
            attach_auth_and_timeout(HttpRequest::post(&url, body), config.timeout_ms)
                .header("Content-Type", "application/x-www-form-urlencoded")
        }
        None => {
            let url = build_trigger_url(&config.server_url, job_name);
            attach_auth_and_timeout(HttpRequest::post(&url, ""), config.timeout_ms)
        }
    };
    if let Some((field, crumb)) = fetch_crumb(config) {
        req = req.header(&field, &crumb);
    }
    let resp = host::fetch(&req).map_err(|e| describe_http_error(&config.server_url, e))?;
    if (200..300).contains(&resp.status) {
        Ok(())
    } else {
        Err(describe_status_error(resp.status, &resp.text()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_base64_and_path_segments() {
        assert_eq!(encode_base64(b"alice:secret-token"), "YWxpY2U6c2VjcmV0LXRva2Vu");
        assert_eq!(encode_base64(b"a"), "YQ==");
        assert_eq!(encode_base64(b"ab"), "YWI=");
        assert_eq!(encode_base64(b"abc"), "YWJj");
        assert_eq!(encode_path_segment("my job/1"), "my%20job%2F1");
    }

    #[test]
    fn maps_jenkins_colors_to_status() {
        assert_eq!(parse_jenkins_color(Some("blue"), false), (JobStatus::Success, false));
        assert_eq!(parse_jenkins_color(Some("blue_anime"), false), (JobStatus::Building, true));
        assert_eq!(parse_jenkins_color(Some("red"), false), (JobStatus::Failed, false));
        assert_eq!(parse_jenkins_color(Some("yellow"), false), (JobStatus::Unstable, false));
        assert_eq!(parse_jenkins_color(Some("aborted"), false), (JobStatus::Aborted, false));
        assert_eq!(parse_jenkins_color(Some("disabled"), false), (JobStatus::Disabled, false));
        assert_eq!(parse_jenkins_color(Some("notbuilt"), false), (JobStatus::NotBuilt, false));
        assert_eq!(parse_jenkins_color(Some("red"), true), (JobStatus::Building, true));
    }

    #[test]
    fn parses_board_json_and_view_job_groups() {
        let json = r#"{
            "jobs": [
                {
                    "name": "backend-ci",
                    "url": "https://ci.example.com/job/backend-ci/",
                    "color": "blue",
                    "buildable": true,
                    "inQueue": false,
                    "lastBuild": {
                        "number": 42,
                        "result": "SUCCESS",
                        "building": false,
                        "timestamp": 1700000000000,
                        "duration": 12500,
                        "estimatedDuration": 13000,
                        "url": "https://ci.example.com/job/backend-ci/42/"
                    },
                    "healthReport": [{"score": 100, "description": "Build stability: No recent builds failed."}]
                },
                {
                    "name": "deploy-prod",
                    "url": "https://ci.example.com/job/deploy-prod/",
                    "color": "red_anime",
                    "buildable": true,
                    "inQueue": false,
                    "lastBuild": {
                        "number": 9,
                        "result": null,
                        "building": true,
                        "timestamp": 1700000100000,
                        "duration": 0,
                        "url": "https://ci.example.com/job/deploy-prod/9/"
                    },
                    "healthReport": []
                },
                {
                    "name": "nightly-e2e",
                    "url": "https://ci.example.com/job/nightly-e2e/",
                    "color": "red",
                    "buildable": true,
                    "inQueue": true,
                    "lastBuild": null,
                    "healthReport": []
                }
            ],
            "views": [
                {"name": "All", "url": "https://ci.example.com/", "jobs": [{"name": "backend-ci"}, {"name": "deploy-prod"}, {"name": "nightly-e2e"}]},
                {"name": "Release", "url": "https://ci.example.com/view/Release/", "jobs": [{"name": "deploy-prod"}]}
            ]
        }"#;

        let board = parse_board_response(json).unwrap();
        assert_eq!(board.counts.total, 3);
        assert_eq!(board.counts.success, 1);
        assert_eq!(board.counts.building, 1);
        assert_eq!(board.counts.failed, 1);
        assert_eq!(board.jobs[0].health_score, Some(100));
        assert!(board.jobs[1].building);
        assert_eq!(board.views.len(), 2);
        assert_eq!(board.views[1].job_names, vec!["deploy-prod"]);
    }

    #[test]
    fn parses_computers_and_queue_responses() {
        let computers_json = r#"{
            "computer": [
                {
                    "displayName": "Built-In Node",
                    "offline": false,
                    "temporarilyOffline": false,
                    "offlineCauseReason": "",
                    "idle": false,
                    "numExecutors": 2,
                    "executors": [
                        {
                            "number": 0,
                            "idle": false,
                            "likelyStuck": false,
                            "progress": 64,
                            "currentExecutable": {
                                "number": 108,
                                "fullDisplayName": "deploy-prod #108",
                                "url": "https://ci.example.com/job/deploy-prod/108/",
                                "timestamp": 1700000100000,
                                "estimatedDuration": 60000,
                                "building": true
                            }
                        },
                        {
                            "number": 1,
                            "idle": true,
                            "likelyStuck": false,
                            "progress": -1,
                            "currentExecutable": null
                        }
                    ],
                    "oneOffExecutors": [
                        {
                            "number": 0,
                            "idle": false,
                            "likelyStuck": false,
                            "progress": 25,
                            "currentExecutable": {
                                "number": 12,
                                "fullDisplayName": "pipeline-release #12",
                                "url": "https://ci.example.com/job/pipeline-release/12/",
                                "timestamp": 1700000200000,
                                "estimatedDuration": 120000,
                                "building": true
                            }
                        }
                    ]
                },
                {
                    "displayName": "agent-macos-01",
                    "offline": true,
                    "temporarilyOffline": true,
                    "offlineCauseReason": "Maintenance",
                    "idle": true,
                    "numExecutors": 1,
                    "executors": [
                        {"number": 0, "idle": true, "likelyStuck": false, "progress": -1, "currentExecutable": null}
                    ],
                    "oneOffExecutors": []
                }
            ]
        }"#;
        let queue_json = r#"{
            "items": [
                {
                    "id": 55,
                    "inQueueSince": 1700000250000,
                    "why": "Waiting for next available executor",
                    "stuck": false,
                    "blocked": false,
                    "buildable": true,
                    "task": {
                        "name": "backend-ci",
                        "url": "https://ci.example.com/job/backend-ci/"
                    }
                }
            ]
        }"#;

        let nodes = parse_computers_response(computers_json).unwrap();
        let queue = parse_queue_response(queue_json).unwrap();
        let summary = summarize_executors(&nodes, &queue);

        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].busy_executors, 2);
        assert_eq!(nodes[0].executors.len(), 3);
        assert!(nodes[0].executors[2].one_off);
        assert!(nodes[1].offline);
        assert_eq!(nodes[1].offline_cause_reason, "Maintenance");
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].task_name, "backend-ci");
        assert_eq!(summary.total_nodes, 2);
        assert_eq!(summary.online_nodes, 1);
        assert_eq!(summary.offline_nodes, 1);
        assert_eq!(summary.total_executors, 3);
        assert_eq!(summary.busy_executors, 2);
        assert_eq!(summary.idle_executors, 2);
        assert_eq!(summary.queued_items, 1);
    }

    #[test]
    fn ignores_null_containers_without_losing_parameters() {
        let json = r#"{"_class":"hudson.model.FreeStyleProject","actions":[null,{},{"parameterDefinitions":[{"name":"TAG"}]}],"property":[null,{"parameterDefinitions":[{"name":"BRANCH","defaultParameterValue":{"value":"dev"}}]}]}"#;
        let params = parse_job_parameters_response(json).unwrap();
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].name, "BRANCH");
        assert_eq!(params[0].default_value, "dev");
        assert_eq!(params[1].name, "TAG");
        assert!(parse_job_parameters_response(r#"{"actions":[null,{}]}"#).unwrap().is_empty());
        assert!(parse_job_parameters_response(r#"{"actions":[42]}"#).is_err());
    }

    #[test]
    fn parses_job_parameters_and_encodes_form_body() {
        let json = r#"{
            "property": [
                {
                    "parameterDefinitions": [
                        {
                            "name": "BRANCH",
                            "type": "StringParameterDefinition",
                            "description": "Git branch to deploy",
                            "defaultParameterValue": { "value": "main" }
                        },
                        {
                            "name": "ENV",
                            "type": "ChoiceParameterDefinition",
                            "choices": ["staging", "prod"],
                            "defaultParameterValue": { "value": "staging" }
                        },
                        {
                            "name": "DRY_RUN",
                            "type": "BooleanParameterDefinition",
                            "defaultParameterValue": { "value": false }
                        }
                    ]
                }
            ],
            "actions": [
                {
                    "parameterDefinitions": [
                        { "name": "BRANCH", "type": "StringParameterDefinition" }
                    ]
                }
            ]
        }"#;

        let params = parse_job_parameters_response(json).unwrap();
        assert_eq!(params.len(), 3);
        assert_eq!(params[0].name, "BRANCH");
        assert_eq!(params[0].default_value, "main");
        assert_eq!(params[1].choices, vec!["staging", "prod"]);
        assert_eq!(params[2].default_value, "false");

        let body = encode_form_body(&[
            ("BRANCH".into(), "feat/a b".into()),
            ("NOTE".into(), "发布测试".into()),
        ]);
        assert_eq!(body, "BRANCH=feat%2Fa%20b&NOTE=%E5%8F%91%E5%B8%83%E6%B5%8B%E8%AF%95");
    }
}
