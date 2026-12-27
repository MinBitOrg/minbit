//! MinBit Workspace core.
//!
//! The world model lives as plain files under `state/` so that any agent (or human) can read it,
//! diff it in a PR and rebuild the workspace anywhere. This crate is the single, typed way to read
//! and change it.

use anyhow::{bail, Context, Result};
use chrono::{DateTime, FixedOffset, Local, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub mod site;

// ---------- workspace.yaml ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    AlwaysOn,
    UntilDone,
    Paused,
    Stopped,
}

impl Mode {
    /// Whether an agent run may pick up work in this mode.
    pub fn accepts_work(self) -> bool {
        matches!(self, Mode::AlwaysOn | Mode::UntilDone)
    }

    /// The kebab-case name used in `workspace.yaml` (`always-on`, `until-done`, ...).
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::AlwaysOn => "always-on",
            Mode::UntilDone => "until-done",
            Mode::Paused => "paused",
            Mode::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lifecycle {
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub updated_at: String,
    /// While paused: the run mode in force before the pause, which `resume` restores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_mode: Option<Mode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub plan: String,
    pub heartbeat_interval_hours: u32,
    pub max_runs_per_day: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upgrade_trigger: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Maintainer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_window: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guardrails {
    pub auto_merge: bool,
    pub releases_allowed: bool,
    pub escalation_labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub version: u32,
    pub name: String,
    pub lifecycle: Lifecycle,
    pub budget: Budget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintainer: Option<Maintainer>,
    pub guardrails: Guardrails,
}

// ---------- tasks (state/tasks/<id>.yaml) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    InProgress,
    InReview,
    Done,
    Blocked,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub role: String,
    pub status: Status,
    pub priority: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<String>,
    /// Project id; only needed when the task has no milestone (ADR-0012 rule 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Decisions the task must read before starting, as `ADR-NNNN`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adrs: Vec<String>,
}

/// All tasks, held in memory as one list. On disk each task is its own file,
/// `state/tasks/<id>.yaml` (ADR-0012 rule 5).
#[derive(Debug, Clone, Default)]
pub struct TaskList {
    pub tasks: Vec<Task>,
}

/// `MB-NNN`: the shape of a task id (as opposed to a run kind such as `lifecycle`).
fn is_task_id(s: &str) -> bool {
    s.strip_prefix("MB-")
        .is_some_and(|n| n.len() >= 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The ids in `t.depends_on` whose task is not `done` or `cancelled` (an id missing from `status`
/// counts as not done), in the order listed. Empty means the task may start.
fn unmet_dependencies<'a>(t: &'a Task, status: &HashMap<String, Status>) -> Vec<&'a str> {
    t.depends_on
        .iter()
        .filter(|d| {
            !matches!(
                status.get(d.as_str()),
                Some(Status::Done | Status::Cancelled)
            )
        })
        .map(String::as_str)
        .collect()
}

/// Sort key for task ids: numeric suffix first (so `MB-1000` follows `MB-999`), then the id.
fn task_order(id: &str) -> (u64, &str) {
    let n = id
        .rsplit('-')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(u64::MAX);
    (n, id)
}

// ---------- projects.yaml and roadmap.yaml (ADR-0012) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Idea,
    Active,
    Paused,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub status: ProjectStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projects {
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneStatus {
    Planned,
    Active,
    Done,
    Dropped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Milestone {
    pub id: String,
    pub project: String,
    pub title: String,
    pub status: MilestoneStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub definition_of_done: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roadmap {
    pub milestones: Vec<Milestone>,
}

// ---------- ledger ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    PrOpened,
    Done,
    Failed,
    Blocked,
    Skipped,
    RateLimited,
}

/// Rough size of a run. Subscription plans do not expose token counts (ADR-0016), so runs
/// self-report a coarse bucket instead of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageEstimate {
    /// Orientation only: status, a skip, a quick check.
    Low,
    /// A normal task: read some files, write a focused change, run the checks.
    Medium,
    /// Long or wide run: many files, repeated build/test cycles, several PRs touched.
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerEntry {
    pub ts: String,
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub outcome: Outcome,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<String>,
    /// Model that did the run, as the session reports it (e.g. `claude-opus-5-5`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Self-reported size of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_estimate: Option<UsageEstimate>,
}

impl LedgerEntry {
    /// Length limits from `state/schema/ledger-entry.schema.json`, checked before appending.
    pub fn validate(&self) -> Result<()> {
        if self.summary.chars().count() > 280 {
            bail!("summary longer than 280 characters");
        }
        if self.model.as_ref().is_some_and(|m| m.chars().count() > 80) {
            bail!("model longer than 80 characters");
        }
        Ok(())
    }
}

// ---------- the state directory ----------

pub struct State {
    pub dir: PathBuf,
    pub workspace: Workspace,
    pub tasks: TaskList,
    pub projects: Projects,
    pub roadmap: Roadmap,
    /// File stem of each loaded task file, by task id (checked by [`State::validate`]).
    task_files: HashMap<String, String>,
    /// Files in `state/tasks/` that are not `*.yaml` (reported by [`State::validate`]).
    stray_task_files: Vec<String>,
}

fn read_yaml<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    serde_yaml::from_str(
        &fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("parsing {}", path.display()))
}

/// Walk up from `start` until a directory containing `state/workspace.yaml` is found.
pub fn find_state_dir(start: &Path) -> Result<PathBuf> {
    for dir in start.ancestors() {
        let candidate = dir.join("state");
        if candidate.join("workspace.yaml").is_file() {
            return Ok(candidate);
        }
    }
    bail!(
        "no state/workspace.yaml found in {} or any parent directory",
        start.display()
    )
}

/// `https://github.com/o/r/pull/21` -> `21`; anything else is returned unchanged.
fn pr_number(url: &str) -> &str {
    url.rsplit_once("/pull/")
        .map(|(_, n)| n.trim_end_matches('/'))
        .unwrap_or(url)
}

/// Whether two PR URLs point at the same pull request (ignores a trailing slash and case).
fn same_pr(a: &str, b: &str) -> bool {
    a.trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim_end_matches('/'))
}

/// The fields of a GitHub REST pull-request object that [`State::reconcile`] and
/// [`State::next_task_with_prs`] need. Extra fields are ignored, so the output of
/// `gh api repos/{owner}/{repo}/pulls?state=all` parses as-is.
#[derive(Debug, Clone, Deserialize)]
pub struct PrInfo {
    pub html_url: String,
    /// `open` or `closed`.
    pub state: String,
    /// Set when the PR was merged.
    #[serde(default)]
    pub merged_at: Option<String>,
    /// The PR's source branch.
    #[serde(default)]
    pub head: Option<PrHead>,
    /// The PR's target branch and repository.
    #[serde(default)]
    pub base: Option<PrHead>,
}

impl PrInfo {
    /// Whether the PR's branch lives in the repository it targets (not a fork). False when
    /// either repository is unknown.
    pub fn is_same_repo(&self) -> bool {
        let name = |h: &Option<PrHead>| {
            h.as_ref()
                .and_then(|h| h.repo.as_ref())
                .map(|r| r.full_name.clone())
        };
        matches!((name(&self.head), name(&self.base)), (Some(a), Some(b)) if a == b)
    }
}

/// The `head` object of a GitHub pull request (only the branch name is used).
#[derive(Debug, Clone, Deserialize)]
pub struct PrHead {
    #[serde(rename = "ref")]
    pub branch: String,
    /// The repository the branch lives in (absent for a deleted fork).
    #[serde(default)]
    pub repo: Option<PrRepo>,
}

/// The `repo` object of a pull request's `head` or `base` (only the full name is used).
#[derive(Debug, Clone, Deserialize)]
pub struct PrRepo {
    pub full_name: String,
}

impl PrInfo {
    /// Whether this is an open PR working on `task`: its branch is `agent/<task-id>` or
    /// `agent/<task-id>-<slug>` (task id compared case-insensitively), or its URL is `task.pr`.
    pub fn is_open_for(&self, task: &Task) -> bool {
        if self.state != "open" {
            return false;
        }
        if task
            .pr
            .as_deref()
            .is_some_and(|u| same_pr(u, &self.html_url))
        {
            return true;
        }
        let Some(rest) = self
            .head
            .as_ref()
            .and_then(|h| h.branch.strip_prefix("agent/"))
        else {
            return false;
        };
        let id = task.id.as_str();
        rest.len() >= id.len()
            && rest.is_char_boundary(id.len())
            && rest[..id.len()].eq_ignore_ascii_case(id)
            && matches!(rest[id.len()..].chars().next(), None | Some('-'))
    }
}

/// Parse PR objects from JSON: one array, or several arrays back to back (what
/// `gh api --paginate` prints).
pub fn parse_prs(json: &str) -> Result<Vec<PrInfo>> {
    let mut prs = Vec::new();
    for page in serde_json::Deserializer::from_str(json).into_iter::<Vec<PrInfo>>() {
        prs.extend(page.context("parsing pull-request JSON (expected arrays of PR objects)")?);
    }
    Ok(prs)
}

/// A merged pull request with the check runs on the head commit it was merged at, as written by
/// `scripts/merged-reviews.sh` (MB-025). Extra fields are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct MergedPr {
    pub html_url: String,
    #[serde(default)]
    pub merged_at: Option<String>,
    /// Check runs of the merged head commit (`commits/{sha}/check-runs?filter=all`).
    #[serde(default)]
    pub check_runs: Vec<CheckRun>,
}

/// The fields of a GitHub check run needed to tell whether an AI reviewer completed a review.
#[derive(Debug, Clone, Deserialize)]
pub struct CheckRun {
    pub name: String,
    #[serde(default)]
    pub conclusion: Option<String>,
    #[serde(default)]
    pub app: Option<CheckApp>,
    #[serde(default)]
    pub output: Option<CheckOutput>,
}

/// The `app` object of a check run (only the id is used).
#[derive(Debug, Clone, Deserialize)]
pub struct CheckApp {
    pub id: u64,
}

/// The `output` object of a check run (only the summary is used).
#[derive(Debug, Clone, Deserialize)]
pub struct CheckOutput {
    #[serde(default)]
    pub summary: Option<String>,
}

/// GitHub app id of CodeRabbit.
const CODERABBIT_APP: u64 = 347564;
/// GitHub app id of Sourcery.
const SOURCERY_APP: u64 = 48477;

impl CheckRun {
    fn is(&self, app: u64, name: &str) -> bool {
        self.app.as_ref().is_some_and(|a| a.id == app) && self.name == name
    }
    fn summary(&self) -> &str {
        self.output
            .as_ref()
            .and_then(|o| o.summary.as_deref())
            .unwrap_or("")
    }
    /// Whether this check proves a completed AI review. Same allowlist as the auto-merge gate
    /// (MB-028, `.github/workflows/automerge.yml`): a rate-limited, skipped or pending run is not.
    pub fn is_ai_review(&self) -> bool {
        self.conclusion.as_deref() == Some("success")
            && ((self.is(CODERABBIT_APP, "CodeRabbit")
                && self
                    .summary()
                    .starts_with("Result: Success - Review completed"))
                || (self.is(SOURCERY_APP, "Sourcery review")
                    && self.summary().starts_with("Sourcery completed the review")))
    }
    /// Whether this is a CodeRabbit run that was rate-limited instead of reviewing.
    pub fn is_coderabbit_rate_limited(&self) -> bool {
        self.is(CODERABBIT_APP, "CodeRabbit") && self.summary().contains("Rate limited")
    }
}

impl MergedPr {
    /// Whether any check run on the merged head proves a completed AI review.
    pub fn ai_reviewed(&self) -> bool {
        self.check_runs.iter().any(CheckRun::is_ai_review)
    }
}

/// Parse merged-PR objects from JSON: one array, or several arrays back to back.
pub fn parse_merged_prs(json: &str) -> Result<Vec<MergedPr>> {
    let mut prs = Vec::new();
    let mut pages = 0;
    for page in serde_json::Deserializer::from_str(json).into_iter::<Vec<MergedPr>>() {
        prs.extend(page.context("parsing merged-PR JSON (expected arrays of PR objects)")?);
        pages += 1;
    }
    // An empty file would otherwise read as "no unreviewed merges".
    anyhow::ensure!(
        pages > 0,
        "merged-PR JSON is empty (expected at least one array)"
    );
    Ok(prs)
}

// ---------- run comments (MB-090) ----------

/// Opening of the machine-readable line in a run comment on the digest issue
/// (`docs/run-comments.md`). The line is `<!-- minbit-run {ledger entry JSON} -->`.
pub const RUN_COMMENT_MARKER: &str = "<!-- minbit-run ";

/// Largest run-comment body read; longer bodies are ignored (a comment flood must not exhaust
/// the reader).
pub const RUN_COMMENT_MAX_BODY: usize = 16 * 1024;

/// Author associations whose run comments are counted. Anyone can comment on a public issue,
/// so comments by other accounts are ignored.
const RUN_COMMENT_AUTHORS: [&str; 3] = ["OWNER", "MEMBER", "COLLABORATOR"];

/// The fields of a GitHub issue comment that run comments use.
#[derive(Debug, Clone, Deserialize)]
struct IssueComment {
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    author_association: Option<String>,
}

/// Runs read from digest-issue comments by [`parse_run_comments`].
#[derive(Debug, Clone, Default)]
pub struct RunComments {
    /// One ledger entry per run id (`session`), first comment kept.
    pub entries: Vec<LedgerEntry>,
    /// Comments with the marker that were not counted: other author, invalid entry, no run id,
    /// unparsable `ts`.
    pub ignored: usize,
    /// Repeated comments for a run id already read (a retried post).
    pub duplicates: usize,
}

/// Render the body of a run comment for `entry`: the machine-readable line, then one line for
/// people. Refuses an entry without a run id (`session`), one that fails
/// [`LedgerEntry::validate`], `pr_opened`, and a body over [`RUN_COMMENT_MAX_BODY`].
/// `<` and `>` are escaped inside the JSON so a summary cannot close the HTML comment early.
pub fn run_comment(entry: &LedgerEntry) -> Result<String> {
    entry.validate()?;
    if entry.outcome == Outcome::PrOpened {
        bail!(
            "a run that opened a PR records its ledger entry on the PR branch, not a run comment"
        );
    }
    if entry.session.as_deref().is_none_or(|s| s.trim().is_empty()) {
        bail!("a run comment needs the run id (--session)");
    }
    DateTime::parse_from_rfc3339(&entry.ts)
        .with_context(|| format!("ts {:?} is not RFC 3339", entry.ts))?;
    // In serialized JSON, `<` and `>` can only occur inside strings, where `\u003c`/`\u003e`
    // are equivalent escapes.
    let json = serde_json::to_string(entry)
        .context("serializing the run entry")?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    let outcome = serde_json::to_value(entry.outcome).unwrap_or_default();
    let body = format!(
        "{RUN_COMMENT_MARKER}{json} -->\nRun `{}` · {} · {}\n",
        entry.task,
        outcome.as_str().unwrap_or("?"),
        entry.summary
    );
    // Readers ignore longer bodies, so refuse one here rather than post an uncounted run.
    if body.len() > RUN_COMMENT_MAX_BODY {
        bail!(
            "run comment is {} bytes, over the {RUN_COMMENT_MAX_BODY}-byte limit",
            body.len()
        );
    }
    Ok(body)
}

/// Parse run comments from the digest issue's comments JSON (one array, or several arrays back
/// to back, as `scripts/run-comments.sh` prints them). Comments without the marker are skipped
/// silently; marked ones that do not qualify (other author, body over [`RUN_COMMENT_MAX_BODY`],
/// invalid entry, `pr_opened`) are counted in [`RunComments::ignored`]. Entries
/// are deduplicated by run id (`session`).
pub fn parse_run_comments(json: &str) -> Result<RunComments> {
    let mut comments = Vec::new();
    let mut pages = 0;
    for page in serde_json::Deserializer::from_str(json).into_iter::<Vec<IssueComment>>() {
        comments.extend(page.context("parsing issue-comment JSON (expected arrays of comments)")?);
        pages += 1;
    }
    // An empty file would otherwise read as "no runs without a PR".
    anyhow::ensure!(
        pages > 0,
        "issue-comment JSON is empty (expected at least one array)"
    );
    let mut out = RunComments::default();
    let mut seen = HashSet::new();
    for c in comments {
        let Some(body) = c.body.as_deref() else {
            continue;
        };
        let Some(start) = body.find(RUN_COMMENT_MARKER) else {
            continue;
        };
        if body.len() > RUN_COMMENT_MAX_BODY {
            out.ignored += 1;
            continue;
        }
        let trusted = c
            .author_association
            .as_deref()
            .is_some_and(|a| RUN_COMMENT_AUTHORS.contains(&a));
        let rest = &body[start + RUN_COMMENT_MARKER.len()..];
        let entry = rest
            .find("-->")
            .and_then(|end| serde_json::from_str::<LedgerEntry>(rest[..end].trim()).ok())
            .filter(|e| e.validate().is_ok())
            .filter(|e| e.outcome != Outcome::PrOpened)
            .filter(|e| DateTime::parse_from_rfc3339(&e.ts).is_ok())
            .filter(|e| e.session.as_deref().is_some_and(|s| !s.trim().is_empty()));
        match entry {
            Some(e) if trusted => {
                let id = e.session.clone().unwrap_or_default();
                if seen.insert(id) {
                    out.entries.push(e);
                } else {
                    out.duplicates += 1;
                }
            }
            _ => out.ignored += 1,
        }
    }
    Ok(out)
}

/// Add run-comment entries to the ledger, skipping a run whose id is already the `session` of
/// a ledger entry (the ledger wins, so a run counted both ways is counted once). Returns the
/// number of runs added; they go after the ledger entries (every reader filters by `ts`).
pub fn merge_run_entries(ledger: &mut Vec<LedgerEntry>, runs: Vec<LedgerEntry>) -> usize {
    let known: HashSet<String> = ledger.iter().filter_map(|e| e.session.clone()).collect();
    let before = ledger.len();
    ledger.extend(
        runs.into_iter()
            .filter(|r| r.session.as_ref().is_some_and(|s| !known.contains(s))),
    );
    ledger.len() - before
}

/// One task status change made by [`State::reconcile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciled {
    pub task: String,
    pub to: Status,
    pub pr: String,
}

pub fn now() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// ADR-0016 §4: move to Claude Max when usage limits stop **more than** this many heartbeats
/// in a week.
pub const UPGRADE_TRIGGER_THRESHOLD: usize = 5;

/// Number of `rate_limited` ledger entries in the 7 days ending at `now` (both ends included).
/// Entries whose `ts` does not parse are ignored.
pub fn rate_limited_last_7_days(ledger: &[LedgerEntry], now: DateTime<FixedOffset>) -> usize {
    let start = now - chrono::Duration::days(7);
    ledger
        .iter()
        .filter(|e| e.outcome == Outcome::RateLimited)
        .filter(|e| {
            DateTime::<FixedOffset>::parse_from_rfc3339(&e.ts).is_ok_and(|t| start <= t && t <= now)
        })
        .count()
}

/// The usage-note line flagging that the ADR-0016 upgrade trigger may be met (MB-072), or `None`
/// while `rate_limited` runs in the 7 days ending at `now` stay at or below
/// [`UPGRADE_TRIGGER_THRESHOLD`]. The ledger does not tell heartbeats from maintainer-started
/// sessions, so the count is an upper bound and the line says "may be met".
pub fn upgrade_trigger_flag(ledger: &[LedgerEntry], now: DateTime<FixedOffset>) -> Option<String> {
    let n = rate_limited_last_7_days(ledger, now);
    (n > UPGRADE_TRIGGER_THRESHOLD).then(|| {
        format!(
            "- ⚠️ upgrade trigger may be met: {n} rate_limited runs in the last 7 days \
             (ADR-0016: more than {UPGRADE_TRIGGER_THRESHOLD} heartbeats stopped by limits); \
             the count includes non-heartbeat sessions"
        )
    })
}

/// Replace `path` with `contents` atomically: write a temporary file in the same directory,
/// flush it to disk, then rename it over `path`. Readers see either the old or the new file,
/// never a partial one. On error the temporary file is removed and `path` is left untouched.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .with_context(|| format!("no file name in {}", path.display()))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut file =
            fs::File::create(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
        // Keep the target's permissions: a plain rename would apply the default mode instead.
        match fs::metadata(path) {
            Ok(meta) => file
                .set_permissions(meta.permissions())
                .with_context(|| format!("setting permissions on {}", tmp.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(e).with_context(|| format!("reading metadata of {}", path.display()))
            }
        }
        file.write_all(contents)
            .with_context(|| format!("writing {}", tmp.display()))?;
        file.sync_all()
            .with_context(|| format!("syncing {}", tmp.display()))?;
        fs::rename(&tmp, path)
            .with_context(|| format!("renaming {} to {}", tmp.display(), path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

impl State {
    pub fn load(dir: &Path) -> Result<Self> {
        let ws_path = dir.join("workspace.yaml");
        let workspace: Workspace = serde_yaml::from_str(
            &fs::read_to_string(&ws_path)
                .with_context(|| format!("reading {}", ws_path.display()))?,
        )
        .with_context(|| format!("parsing {}", ws_path.display()))?;
        let mut tasks: Vec<Task> = Vec::new();
        let mut task_files = HashMap::new();
        let mut stray_task_files = Vec::new();
        let tasks_dir = dir.join("tasks");
        if !tasks_dir.is_dir() && dir.join("tasks.yaml").exists() {
            bail!(
                "{} uses the old layout: tasks now live in state/tasks/<id>.yaml (ADR-0012); \
                 move this branch's task changes there",
                dir.join("tasks.yaml").display()
            );
        }
        if tasks_dir.is_dir() {
            for entry in fs::read_dir(&tasks_dir)
                .with_context(|| format!("reading {}", tasks_dir.display()))?
            {
                let path = entry?.path();
                if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                    stray_task_files.push(
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    );
                    continue;
                }
                let task: Task = serde_yaml::from_str(
                    &fs::read_to_string(&path)
                        .with_context(|| format!("reading {}", path.display()))?,
                )
                .with_context(|| format!("parsing {}", path.display()))?;
                // The id becomes a file name on save: it must be a plain MB-NNN.
                if !is_task_id(&task.id) {
                    bail!("{}: task id {:?} is not MB-NNN", path.display(), task.id);
                }
                if task_files.contains_key(&task.id) {
                    bail!("{}: duplicate task id {}", path.display(), task.id);
                }
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                task_files.insert(task.id.clone(), stem);
                tasks.push(task);
            }
        }
        tasks.sort_by(|a, b| task_order(&a.id).cmp(&task_order(&b.id)));
        Ok(Self {
            dir: dir.to_path_buf(),
            workspace,
            tasks: TaskList { tasks },
            projects: read_yaml(&dir.join("projects.yaml"))?,
            roadmap: read_yaml(&dir.join("roadmap.yaml"))?,
            task_files,
            stray_task_files,
        })
    }

    /// Path of a task's own file, `state/tasks/<id>.yaml`.
    pub fn task_path(&self, id: &str) -> PathBuf {
        self.dir.join("tasks").join(format!("{id}.yaml"))
    }

    /// Write the task files whose content changed, then `workspace.yaml`. Tasks go first so a
    /// failed write can never leave a lifecycle change (such as an until-done auto-stop) on disk
    /// without the task change that caused it; the next `minbit next` simply re-derives the stop.
    /// Unchanged task files are not rewritten, so a PR only touches the tasks it changed.
    ///
    /// Each file is written atomically (see [`write_atomic`]): a crash or full disk mid-write
    /// leaves the previous version in place, never a truncated YAML file.
    pub fn save(&self) -> Result<()> {
        let tasks_dir = self.dir.join("tasks");
        fs::create_dir_all(&tasks_dir)
            .with_context(|| format!("creating {}", tasks_dir.display()))?;
        for t in &self.tasks.tasks {
            let path = self.task_path(&t.id);
            // Compare values, not text: a hand-formatted file whose task did not change is
            // left exactly as it is.
            let on_disk: Option<serde_yaml::Value> = fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_yaml::from_str::<Task>(&text).ok())
                .and_then(|old| serde_yaml::to_value(old).ok());
            if on_disk != Some(serde_yaml::to_value(t)?) {
                write_atomic(&path, serde_yaml::to_string(t)?.as_bytes())?;
            }
        }
        let ws_path = self.dir.join("workspace.yaml");
        write_atomic(&ws_path, serde_yaml::to_string(&self.workspace)?.as_bytes())?;
        Ok(())
    }

    /// Structural checks beyond what the types already enforce. Returns a list of problems.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.workspace.version != 1 {
            problems.push(format!(
                "unsupported workspace version {}",
                self.workspace.version
            ));
        }
        if DateTime::<FixedOffset>::parse_from_rfc3339(&self.workspace.lifecycle.updated_at)
            .is_err()
        {
            problems.push("lifecycle.updated_at is not RFC 3339".into());
        }
        let mut seen = HashSet::new();
        for t in &self.tasks.tasks {
            if !seen.insert(t.id.as_str()) {
                problems.push(format!("duplicate task id {}", t.id));
            }
            if !(1..=5).contains(&t.priority) {
                problems.push(format!("{}: priority must be 1..=5", t.id));
            }
            for label in &t.labels {
                if label.starts_with("needs-human:")
                    && !self.workspace.guardrails.escalation_labels.contains(label)
                {
                    problems.push(format!("{}: unknown escalation label {label}", t.id));
                }
            }
        }
        let ids: HashSet<&str> = self.tasks.tasks.iter().map(|t| t.id.as_str()).collect();
        for t in &self.tasks.tasks {
            for d in &t.depends_on {
                if !ids.contains(d.as_str()) {
                    problems.push(format!("{} depends on unknown task {d}", t.id));
                }
                if d == &t.id {
                    problems.push(format!("{} depends on itself", t.id));
                }
            }
        }
        for cycle in self.dependency_cycles() {
            problems.push(format!("dependency cycle: {}", cycle.join(" -> ")));
        }
        problems.extend(self.validate_world_model());
        problems
    }

    /// ADR-0012 rules 3 and 5: task files are named after their id; projects, milestones, ADRs
    /// and ledger tasks referenced from state exist.
    fn validate_world_model(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.dir.join("tasks.yaml").exists() {
            problems.push(
                "state/tasks.yaml is obsolete: tasks live in state/tasks/<id>.yaml (ADR-0012)"
                    .into(),
            );
        }
        for name in &self.stray_task_files {
            problems.push(format!(
                "tasks/{name}: not a task file (expected <id>.yaml)"
            ));
        }
        for file in ["projects.yaml", "roadmap.yaml"] {
            if !self.dir.join(file).exists() {
                problems.push(format!("state/{file} is missing (ADR-0012)"));
            }
        }
        for t in &self.tasks.tasks {
            if let Some(stem) = self.task_files.get(&t.id) {
                if stem != &t.id {
                    problems.push(format!(
                        "{}: file tasks/{stem}.yaml must be named {}.yaml",
                        t.id, t.id
                    ));
                }
            }
        }

        let projects: HashSet<&str> = self
            .projects
            .projects
            .iter()
            .map(|p| p.id.as_str())
            .collect();
        if projects.len() != self.projects.projects.len() {
            problems.push("duplicate project id in projects.yaml".into());
        }
        let mut milestones: HashMap<&str, &Milestone> = HashMap::new();
        for m in &self.roadmap.milestones {
            if milestones.insert(m.id.as_str(), m).is_some() {
                problems.push(format!("duplicate milestone id {}", m.id));
            }
            if !projects.contains(m.project.as_str()) {
                problems.push(format!("milestone {}: unknown project {}", m.id, m.project));
            }
            if let Some(target) = &m.target {
                if chrono::NaiveDate::parse_from_str(target, "%Y-%m-%d").is_err() {
                    problems.push(format!("milestone {}: target is not YYYY-MM-DD", m.id));
                }
            }
        }
        for m in &self.roadmap.milestones {
            for d in &m.depends_on {
                if !milestones.contains_key(d.as_str()) {
                    problems.push(format!(
                        "milestone {} depends on unknown milestone {d}",
                        m.id
                    ));
                }
            }
        }
        if let Some(active) = &self.workspace.lifecycle.milestone {
            if !milestones.contains_key(active.as_str()) {
                problems.push(format!(
                    "lifecycle.milestone {active} is not in roadmap.yaml"
                ));
            }
        }

        let repo = self.dir.parent().unwrap_or(&self.dir);
        let adr_files: Vec<String> = fs::read_dir(repo.join("docs/adr"))
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        for t in &self.tasks.tasks {
            let ms = t.milestone.as_deref().and_then(|id| milestones.get(id));
            if let Some(id) = &t.milestone {
                if ms.is_none() {
                    problems.push(format!("{}: unknown milestone {id}", t.id));
                }
            }
            if let Some(p) = &t.project {
                if !projects.contains(p.as_str()) {
                    problems.push(format!("{}: unknown project {p}", t.id));
                }
                if let Some(m) = ms {
                    if &m.project != p {
                        problems.push(format!(
                            "{}: project {p} differs from milestone {}'s project {}",
                            t.id, m.id, m.project
                        ));
                    }
                }
            }
            if t.project.is_none() && t.milestone.is_none() && projects.len() > 1 {
                problems.push(format!(
                    "{}: needs a project or a milestone (more than one project exists)",
                    t.id
                ));
            }
            for adr in &t.adrs {
                let num = adr.strip_prefix("ADR-").unwrap_or("");
                let ok = num.len() == 4 && num.bytes().all(|b| b.is_ascii_digit());
                if !ok {
                    problems.push(format!("{}: ADR reference {adr} is not ADR-NNNN", t.id));
                } else if !adr_files
                    .iter()
                    .any(|f| f.starts_with(&format!("{num}-")) && f.ends_with(".md"))
                {
                    problems.push(format!("{}: {adr} has no file in docs/adr/", t.id));
                }
            }
        }

        // Ledger entries for MB-* tasks must name a known task. Other ledger tasks
        // (`lifecycle`, `integrator`, ...) are run kinds, not tasks.
        let ids: HashSet<&str> = self.tasks.tasks.iter().map(|t| t.id.as_str()).collect();
        match self.read_ledger() {
            Ok(entries) => {
                let mut unknown: Vec<&str> = entries
                    .iter()
                    .map(|e| e.task.as_str())
                    .filter(|t| t.starts_with("MB-") && !ids.contains(t))
                    .collect();
                unknown.sort_unstable();
                unknown.dedup();
                for t in unknown {
                    problems.push(format!("ledger names unknown task {t}"));
                }
            }
            Err(e) => problems.push(format!("ledger: {e:#}")),
        }
        problems
    }

    /// Dependency cycles of length ≥ 2 among known tasks (self-dependencies and unknown ids are
    /// reported separately by [`State::validate`]). Returns an empty list if and only if the graph
    /// is acyclic; otherwise one entry per back edge found by a depth-first search, as the path of
    /// ids that closes on its first element, e.g. `["MB-001", "MB-002", "MB-001"]`.
    pub fn dependency_cycles(&self) -> Vec<Vec<String>> {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            New,
            OnStack,
            Finished,
        }
        let index: HashMap<&str, usize> = self
            .tasks
            .tasks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.as_str(), i))
            .collect();
        let edges: Vec<Vec<usize>> = self
            .tasks
            .tasks
            .iter()
            .map(|t| {
                t.depends_on
                    .iter()
                    .filter(|d| *d != &t.id)
                    .filter_map(|d| index.get(d.as_str()).copied())
                    .collect()
            })
            .collect();
        let mut mark = vec![Mark::New; edges.len()];
        let mut cycles = Vec::new();
        // Iterative DFS: each frame is (node, next edge to visit).
        for root in 0..edges.len() {
            if mark[root] != Mark::New {
                continue;
            }
            let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
            mark[root] = Mark::OnStack;
            while let Some(frame) = stack.last_mut() {
                let (node, next) = *frame;
                if let Some(&dep) = edges[node].get(next) {
                    frame.1 += 1;
                    match mark[dep] {
                        Mark::New => {
                            mark[dep] = Mark::OnStack;
                            stack.push((dep, 0));
                        }
                        Mark::OnStack => {
                            let start = stack.iter().position(|(n, _)| *n == dep).unwrap_or(0);
                            let mut cycle: Vec<String> = stack[start..]
                                .iter()
                                .map(|(n, _)| self.tasks.tasks[*n].id.clone())
                                .collect();
                            cycle.push(self.tasks.tasks[dep].id.clone());
                            cycles.push(cycle);
                        }
                        Mark::Finished => {}
                    }
                } else {
                    mark[node] = Mark::Finished;
                    stack.pop();
                }
            }
        }
        cycles
    }

    fn task_mut(&mut self, id: &str) -> Result<&mut Task> {
        self.tasks
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .with_context(|| format!("no task with id {id}"))
    }

    /// Every task's status, keyed by task id (an owned map, so callers may mutate tasks after).
    fn status_by_id(&self) -> HashMap<String, Status> {
        self.tasks
            .tasks
            .iter()
            .map(|t| (t.id.clone(), t.status))
            .collect()
    }

    /// The next task an agent should pick up: queued, dependencies done, in the active milestone
    /// (if one is set), lowest priority number first, then lowest id.
    pub fn next_task(&self) -> Option<&Task> {
        self.next_task_with_prs(&[])
    }

    /// Like [`State::next_task`], but skips queued tasks that already have an open agent PR in
    /// `prs` (see [`PrInfo::is_open_for`]), so two runs never work on the same task.
    pub fn next_task_with_prs(&self, prs: &[PrInfo]) -> Option<&Task> {
        let status = self.status_by_id();
        let milestone = self.workspace.lifecycle.milestone.as_deref();
        self.tasks
            .tasks
            .iter()
            .filter(|t| t.status == Status::Queued)
            .filter(|t| milestone.is_none() || t.milestone.as_deref() == milestone)
            .filter(|t| unmet_dependencies(t, &status).is_empty())
            .filter(|t| !prs.iter().any(|p| p.is_open_for(t)))
            .min_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.id.cmp(&b.id)))
    }

    /// Mark a queued task `in_progress` for `session`. Refuses when the workspace is not accepting
    /// work, the task is not queued, or any of its `depends_on` is not `done` or `cancelled`
    /// (an unknown id counts as not done), so a claim follows the same rule as `next`.
    pub fn claim(&mut self, id: &str, session: &str) -> Result<()> {
        if !self.workspace.lifecycle.mode.accepts_work() {
            bail!(
                "workspace is {:?}; not accepting work",
                self.workspace.lifecycle.mode
            );
        }
        let status = self.status_by_id();
        let t = self
            .tasks
            .tasks
            .iter()
            .find(|t| t.id == id)
            .with_context(|| format!("no task with id {id}"))?;
        if t.status != Status::Queued {
            bail!("task {id} is {:?}, not queued", t.status);
        }
        let unmet = unmet_dependencies(t, &status);
        if !unmet.is_empty() {
            bail!(
                "task {id} depends on {} (must be done or cancelled first)",
                unmet
                    .iter()
                    .map(|d| d.escape_debug().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let t = self.task_mut(id)?;
        t.status = Status::InProgress;
        t.claimed_by = Some(session.to_string());
        Ok(())
    }

    pub fn set_status(&mut self, id: &str, status: Status, pr: Option<String>) -> Result<()> {
        let t = self.task_mut(id)?;
        t.status = status;
        if pr.is_some() {
            t.pr = pr;
        }
        Ok(())
    }

    /// Bring `in_review` tasks in line with their pull requests: merged → `done`; closed without
    /// merging → back to `queued` (claim and PR link cleared). Open PRs, tasks without a PR link and
    /// PRs missing from `prs` are left alone. Returns one change per task touched, in task order.
    /// The caller is responsible for saving.
    pub fn reconcile(&mut self, prs: &[PrInfo]) -> Vec<Reconciled> {
        let mut changes = Vec::new();
        for t in &mut self.tasks.tasks {
            if t.status != Status::InReview {
                continue;
            }
            let Some(url) = t.pr.clone() else { continue };
            let Some(pr) = prs.iter().find(|p| same_pr(&p.html_url, &url)) else {
                continue;
            };
            let to = if pr.merged_at.is_some() {
                Status::Done
            } else if pr.state == "closed" {
                t.claimed_by = None;
                t.pr = None;
                Status::Queued
            } else {
                continue;
            };
            t.status = to;
            changes.push(Reconciled {
                task: t.id.clone(),
                to,
                pr: url,
            });
        }
        changes
    }

    pub fn set_mode(&mut self, mode: Mode, reason: Option<String>) {
        let lc = &mut self.workspace.lifecycle;
        // Remember the run mode only on a running -> paused transition, so a repeated pause
        // keeps it; any other mode change drops it, since there is no pause left to resume.
        if mode == Mode::Paused {
            if lc.mode.accepts_work() {
                lc.resume_mode = Some(lc.mode);
            }
        } else {
            lc.resume_mode = None;
        }
        lc.mode = mode;
        if reason.is_some() {
            lc.reason = reason;
        }
        lc.updated_at = now();
    }

    /// Leave a pause, restoring the run mode in force before it (`until-done` when none was
    /// recorded). Refuses unless the workspace is paused: a stopped workspace needs an explicit
    /// `minbit start`, and resuming a running one would silently change its mode.
    pub fn resume(&mut self, reason: Option<String>) -> Result<Mode> {
        match self.workspace.lifecycle.mode {
            Mode::Paused => {}
            Mode::Stopped => bail!("workspace is stopped; use `minbit start` explicitly"),
            m => bail!(
                "workspace is not paused (mode {}); nothing to resume",
                m.as_str()
            ),
        }
        let mode = match self.workspace.lifecycle.resume_mode {
            None => Mode::UntilDone,
            Some(m) if m.accepts_work() => m,
            Some(m) => bail!(
                "lifecycle.resume_mode is {} in workspace.yaml; expected always-on or until-done",
                m.as_str()
            ),
        };
        self.set_mode(mode, reason);
        Ok(mode)
    }

    /// Pause a running workspace, remembering its run mode for [`State::resume`]. A repeated
    /// pause keeps the saved mode. Refuses a stopped workspace, so that pause + resume cannot
    /// sidestep the explicit `minbit start` a stopped workspace needs.
    pub fn pause(&mut self, reason: Option<String>) -> Result<()> {
        if self.workspace.lifecycle.mode == Mode::Stopped {
            bail!("workspace is stopped; use `minbit start` explicitly");
        }
        self.set_mode(Mode::Paused, reason);
        Ok(())
    }

    /// Whether the `until-done` goal is reached: the mode is `until-done` and every task in the
    /// active milestone (or every task, when no milestone is set) is `done` or `cancelled`.
    /// An empty scope never counts as complete, so a mistyped milestone cannot stop the workspace.
    pub fn until_done_complete(&self) -> bool {
        if self.workspace.lifecycle.mode != Mode::UntilDone {
            return false;
        }
        let milestone = self.workspace.lifecycle.milestone.as_deref();
        let mut scope = self
            .tasks
            .tasks
            .iter()
            .filter(|t| milestone.is_none() || t.milestone.as_deref() == milestone)
            .peekable();
        scope.peek().is_some()
            && scope.all(|t| matches!(t.status, Status::Done | Status::Cancelled))
    }

    /// Stop the workspace if [`State::until_done_complete`] holds. Returns `true` when it stopped.
    /// The caller is responsible for saving.
    pub fn stop_if_until_done_complete(&mut self) -> bool {
        if !self.until_done_complete() {
            return false;
        }
        let what = match &self.workspace.lifecycle.milestone {
            Some(m) => format!("milestone {m}"),
            None => "all tasks".to_string(),
        };
        self.set_mode(
            Mode::Stopped,
            Some(format!("until-done: {what} complete (auto-stop)")),
        );
        true
    }

    /// Base path (without the `-N` collision suffix and `.json` extension) of the per-run file
    /// for `entry`: `ledger/YYYY-MM/YYYYMMDDTHHMMSSZ-<task>`, all in UTC from the entry's `ts`.
    /// One file per run means parallel PRs add different files and never conflict.
    pub fn ledger_base_path(&self, entry: &LedgerEntry) -> Result<PathBuf> {
        let ts = DateTime::parse_from_rfc3339(&entry.ts)
            .with_context(|| format!("ledger ts {:?} is not RFC 3339", entry.ts))?
            .with_timezone(&Utc);
        let task: String = entry
            .task
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        Ok(self
            .dir
            .join("ledger")
            .join(ts.format("%Y-%m").to_string())
            .join(format!("{}-{task}", ts.format("%Y%m%dT%H%M%SZ"))))
    }

    /// Write `entry` to its own new file (see [`State::ledger_base_path`]); never overwrites.
    /// If a file with the same name exists, a `-2`, `-3`, ... suffix is added.
    pub fn append_ledger(&self, entry: &LedgerEntry) -> Result<PathBuf> {
        let base = self.ledger_base_path(entry)?;
        let parent = base.parent().context("ledger path has no parent")?;
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        let json = serde_json::to_string(entry)?;
        for n in 1..=100 {
            let mut name = base.as_os_str().to_owned();
            if n > 1 {
                name.push(format!("-{n}"));
            }
            name.push(".json");
            let path = PathBuf::from(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    writeln!(f, "{json}").with_context(|| format!("writing {}", path.display()))?;
                    return Ok(path);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
            }
        }
        bail!("too many ledger files named {}*", base.display())
    }

    /// Read every ledger entry: first the legacy monthly files `ledger/*.jsonl` (frozen since
    /// MB-015; oldest first, in line order), then the per-run files `ledger/YYYY-MM/*.json`
    /// (months and file names sorted, which is chronological).
    pub fn read_ledger(&self) -> Result<Vec<LedgerEntry>> {
        let dir = self.dir.join("ledger");
        let read = match fs::read_dir(&dir) {
            Ok(r) => r,
            // No ledger yet is a normal empty state; any other error (permissions, not a
            // directory, ...) must surface instead of rendering an empty digest.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
        };
        let list = |d: &Path, r: fs::ReadDir| -> Result<Vec<PathBuf>> {
            let mut v = r
                .map(|e| e.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()
                .with_context(|| format!("listing {}", d.display()))?;
            v.sort();
            Ok(v)
        };
        let top = list(&dir, read)?;
        let mut files: Vec<PathBuf> = top
            .iter()
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "jsonl"))
            .cloned()
            .collect();
        for month in top.iter().filter(|p| p.is_dir()) {
            let r = fs::read_dir(month).with_context(|| format!("reading {}", month.display()))?;
            let mut runs: Vec<PathBuf> = list(month, r)?
                .into_iter()
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "json"))
                .collect();
            // Sort by stem so `<base>.json` comes before its collision files `<base>-2.json`.
            runs.sort_by(|a, b| a.file_stem().cmp(&b.file_stem()));
            files.extend(runs);
        }
        let mut entries = Vec::new();
        for f in files {
            let content =
                fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?;
            if f.extension().is_some_and(|x| x == "json") {
                // Per-run file: one complete JSON document (compact or pretty-printed).
                let e: LedgerEntry = serde_json::from_str(&content)
                    .with_context(|| format!("{}: invalid ledger entry", f.display()))?;
                entries.push(e);
                continue;
            }
            for (i, line) in content.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let e: LedgerEntry = serde_json::from_str(line)
                    .with_context(|| format!("{}:{}: invalid ledger entry", f.display(), i + 1))?;
                entries.push(e);
            }
        }
        Ok(entries)
    }

    /// Render the daily digest as Markdown: done since `since`, in progress, blocked, waiting for
    /// the human, and usage notes. Ledger entries whose `ts` does not parse are ignored.
    /// With `merged` (MB-025), usage notes also list the PRs merged at or after `since` without a
    /// completed AI review on their merged head; a PR whose `merged_at` does not parse is listed.
    /// Usage notes also carry the ADR-0016 flag ([`upgrade_trigger_flag`]) for the 7 days
    /// ending at `now`, whatever `since` is.
    pub fn digest(
        &self,
        ledger: &[LedgerEntry],
        since: DateTime<FixedOffset>,
        now: DateTime<FixedOffset>,
        merged: Option<&[MergedPr]>,
    ) -> String {
        let recent: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|e| {
                DateTime::<FixedOffset>::parse_from_rfc3339(&e.ts).is_ok_and(|t| t >= since)
            })
            .collect();
        let link = |pr: &Option<String>| -> String {
            match pr {
                Some(url) => format!(" · [PR #{}]({url})", pr_number(url)),
                None => String::new(),
            }
        };
        let task_line = |t: &Task| format!("- **{}** {}{}", t.id, t.title, link(&t.pr));
        // Escalation labels as a suffix, e.g. " — `needs-human:schema`", or "" if none.
        let escalations = |t: &Task| -> String {
            let esc: Vec<&str> = t
                .labels
                .iter()
                .filter(|l| l.starts_with("needs-human:"))
                .map(String::as_str)
                .collect();
            if esc.is_empty() {
                String::new()
            } else {
                format!(" — `{}`", esc.join("`, `"))
            }
        };
        let entry_line = |e: &LedgerEntry| format!("- **{}** {}{}", e.task, e.summary, link(&e.pr));
        let with_status = |s: Status| -> Vec<&Task> {
            self.tasks.tasks.iter().filter(|t| t.status == s).collect()
        };
        let mut out = String::new();
        let mut section = |title: &str, lines: Vec<String>| {
            out.push_str(&format!("### {title}\n"));
            if lines.is_empty() {
                out.push_str("- _none_\n");
            } else {
                for l in lines {
                    out.push_str(&l);
                    out.push('\n');
                }
            }
            out.push('\n');
        };

        let done: Vec<String> = recent
            .iter()
            .filter(|e| matches!(e.outcome, Outcome::Done | Outcome::PrOpened))
            .map(|e| entry_line(e))
            .collect();
        section("✅ Done since last digest", done);

        section(
            "🔨 In progress",
            with_status(Status::InProgress)
                .into_iter()
                .map(task_line)
                .collect(),
        );

        let mut blocked: Vec<String> = with_status(Status::Blocked)
            .into_iter()
            .map(|t| format!("{}{}", task_line(t), escalations(t)))
            .collect();
        blocked.extend(
            recent
                .iter()
                .filter(|e| matches!(e.outcome, Outcome::Blocked | Outcome::Failed))
                .map(|e| entry_line(e)),
        );
        section("⛔ Blocked", blocked);

        let waiting: Vec<String> = with_status(Status::InReview)
            .into_iter()
            .map(|t| match escalations(t) {
                e if e.is_empty() => format!("{} — review/merge", task_line(t)),
                e => format!("{}{e}", task_line(t)),
            })
            .collect();
        section("🙋 Waiting for you", waiting);

        let count = |o: Outcome| recent.iter().filter(|e| e.outcome == o).count();
        let b = &self.workspace.budget;
        let mut usage = vec![format!(
            "- {} {} recorded since {} · plan `{}`, max {} runs/day",
            recent.len(),
            if recent.len() == 1 { "run" } else { "runs" },
            since.format("%Y-%m-%d %H:%M %:z"),
            b.plan,
            b.max_runs_per_day
        )];
        let limited = count(Outcome::RateLimited);
        let skipped = count(Outcome::Skipped);
        if limited > 0 || skipped > 0 {
            usage.push(format!("- rate_limited: {limited} · skipped: {skipped}"));
        }
        usage.extend(upgrade_trigger_flag(ledger, now));
        if let Some(merged) = merged {
            let unreviewed: Vec<String> = merged
                .iter()
                .filter(|p| {
                    p.merged_at.as_deref().is_none_or(|m| {
                        DateTime::<FixedOffset>::parse_from_rfc3339(m).map_or(true, |t| t >= since)
                    })
                })
                .filter(|p| !p.ai_reviewed())
                .map(|p| {
                    let limited = p
                        .check_runs
                        .iter()
                        .any(CheckRun::is_coderabbit_rate_limited);
                    format!(
                        "[#{}]({}){}",
                        pr_number(&p.html_url),
                        p.html_url,
                        if limited {
                            " (CodeRabbit rate-limited)"
                        } else {
                            ""
                        }
                    )
                })
                .collect();
            usage.push(if unreviewed.is_empty() {
                "- merged without any AI review: none".to_string()
            } else {
                format!(
                    "- ⚠️ merged without any AI review: {}",
                    unreviewed.join(", ")
                )
            });
        }
        section("📊 Usage", usage);
        out.trim_end().to_string() + "\n"
    }

    /// Render a usage summary (Markdown) of the ledger entries at or after `since`: runs per
    /// outcome, per model and per usage estimate, plus rate-limit hits next to the budget's
    /// upgrade trigger. Ledger entries whose `ts` does not parse are ignored.
    /// Adds the ADR-0016 flag ([`upgrade_trigger_flag`]) for the 7 days ending at `now`,
    /// whatever `since` is.
    pub fn usage_summary(
        &self,
        ledger: &[LedgerEntry],
        since: DateTime<FixedOffset>,
        now: DateTime<FixedOffset>,
    ) -> String {
        let recent: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|e| {
                DateTime::<FixedOffset>::parse_from_rfc3339(&e.ts).is_ok_and(|t| t >= since)
            })
            .collect();
        // BTreeMap keeps the output order stable for diffs and tests.
        fn tally<K: Ord>(keys: impl Iterator<Item = K>) -> BTreeMap<K, usize> {
            let mut m = BTreeMap::new();
            for k in keys {
                *m.entry(k).or_insert(0) += 1;
            }
            m
        }
        let fmt = |m: BTreeMap<String, usize>| -> String {
            if m.is_empty() {
                "_none_".to_string()
            } else {
                m.iter()
                    .map(|(k, n)| format!("{k} {n}"))
                    .collect::<Vec<_>>()
                    .join(" · ")
            }
        };
        let to_name = |v: serde_json::Value| v.as_str().unwrap_or("?").to_string();
        let outcomes = tally(
            recent
                .iter()
                .map(|e| to_name(serde_json::to_value(e.outcome).unwrap_or_default())),
        );
        let models = tally(
            recent
                .iter()
                .map(|e| e.model.clone().unwrap_or_else(|| "unrecorded".to_string())),
        );
        let estimates = tally(recent.iter().map(|e| match e.usage_estimate {
            Some(u) => to_name(serde_json::to_value(u).unwrap_or_default()),
            None => "unrecorded".to_string(),
        }));
        let limited = recent
            .iter()
            .filter(|e| e.outcome == Outcome::RateLimited)
            .count();
        let b = &self.workspace.budget;
        let mut out = format!(
            "### 📊 Usage since {}\n",
            since.format("%Y-%m-%d %H:%M %:z")
        );
        out.push_str(&format!(
            "- runs: {} · plan `{}`, max {} runs/day\n",
            recent.len(),
            b.plan,
            b.max_runs_per_day
        ));
        out.push_str(&format!("- outcomes: {}\n", fmt(outcomes)));
        out.push_str(&format!("- models: {}\n", fmt(models)));
        out.push_str(&format!("- usage estimate: {}\n", fmt(estimates)));
        out.push_str(&format!("- rate_limited: {limited}"));
        if let Some(t) = &b.upgrade_trigger {
            out.push_str(&format!(" · upgrade trigger: _{t}_"));
        }
        out.push('\n');
        if let Some(flag) = upgrade_trigger_flag(ledger, now) {
            out.push_str(&flag);
            out.push('\n');
        }
        out
    }

    /// Counts per status, for `minbit status`.
    pub fn summary(&self) -> Vec<(Status, usize)> {
        let order = [
            Status::Queued,
            Status::InProgress,
            Status::InReview,
            Status::Blocked,
            Status::Done,
            Status::Cancelled,
        ];
        order
            .iter()
            .map(|s| {
                (
                    *s,
                    self.tasks.tasks.iter().filter(|t| t.status == *s).count(),
                )
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }
}

// ---------- site refresh queue (MB-033, site/README.md layer 3) ----------

/// The branch the heartbeat uses to queue site refresh tasks. While a PR from it is open,
/// [`State::queue_site_refreshes`] queues nothing, so two runs never queue the same refresh.
pub const SITE_REFRESH_BRANCH: &str = "agent/site-refresh-queue";

/// A merged pull request with the files it changed, as written by `scripts/merged-files.sh`.
/// Extra fields are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct MergedFiles {
    pub number: u64,
    pub html_url: String,
    pub merged_at: String,
    /// Paths the PR changed; for a rename, both the old and the new path.
    pub files: Vec<String>,
}

/// Parse merged-PR file lists: one array, or several arrays back to back. Empty input is an
/// error, since it usually means the fetch failed (no merges is `[]`).
pub fn parse_merged_files(json: &str) -> Result<Vec<MergedFiles>> {
    let mut prs = Vec::new();
    let mut pages = 0;
    for page in serde_json::Deserializer::from_str(json).into_iter::<Vec<MergedFiles>>() {
        prs.extend(page.context("parsing merged-files JSON (expected arrays of PR objects)")?);
        pages += 1;
    }
    anyhow::ensure!(
        pages > 0,
        "merged-files JSON is empty (expected at least one array)"
    );
    Ok(prs)
}

/// Title of the refresh task for PR `number`; also its deduplication key.
pub fn site_refresh_title(number: u64) -> String {
    format!("site: refresh after #{number}")
}

/// Whether a changed file can make the page's hand-written text stale: a file the page cites
/// (an entry of `check-site.py --cited` without a trailing `/`), or anything under `docs/`.
/// Cited directories do not count: the page links them as places, and their contents (the
/// ledger, task files, `site/` itself) change on almost every PR or are generated (layer 1).
pub fn needs_site_refresh(file: &str, cited: &[String]) -> bool {
    file.starts_with("docs/") || cited.iter().any(|c| !c.ends_with('/') && c == file)
}

/// The site refresh tasks queued by [`State::queue_site_refreshes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiteRefresh {
    /// A queue PR from [`SITE_REFRESH_BRANCH`] is still open; nothing was queued.
    QueuePrOpen(String),
    /// New task ids with the PR each refreshes after, in PR order (may be empty).
    Queued(Vec<(String, String)>),
}

impl State {
    /// The next free task id: one past the highest numeric suffix in use.
    pub fn next_task_id(&self) -> String {
        let max = self
            .tasks
            .tasks
            .iter()
            .filter_map(|t| t.id.strip_prefix("MB-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("MB-{:03}", max + 1)
    }

    /// Queue `site: refresh after #N` (builder, priority 3, active milestone, ADR-0018) for each
    /// PR merged at or after `since` that changed a file for which [`needs_site_refresh`] holds,
    /// unless a task with that title already exists in any status. Idempotent: running it twice
    /// queues nothing new. Queues nothing while an open PR in `open_prs` comes from
    /// [`SITE_REFRESH_BRANCH`] in this repository (not a fork). Fails without an active milestone. `cited` must not be empty (an empty list means the
    /// `check-site.py --cited` step failed). The caller is responsible for saving.
    pub fn queue_site_refreshes(
        &mut self,
        merged: &[MergedFiles],
        cited: &[String],
        open_prs: &[PrInfo],
        since: DateTime<FixedOffset>,
    ) -> Result<SiteRefresh> {
        anyhow::ensure!(
            !cited.is_empty(),
            "the cited-path list is empty (did `check-site.py --cited` fail?)"
        );
        let Some(milestone) = self.workspace.lifecycle.milestone.clone() else {
            bail!("no active milestone in workspace.yaml: refresh tasks need one");
        };
        // Only a PR from this repository counts: a fork could otherwise reuse the branch name.
        if let Some(pr) = open_prs.iter().find(|p| {
            p.state == "open"
                && p.is_same_repo()
                && p.head.as_ref().is_some_and(|h| {
                    h.branch == SITE_REFRESH_BRANCH
                        || h.branch.starts_with(&format!("{SITE_REFRESH_BRANCH}-"))
                })
        }) {
            return Ok(SiteRefresh::QueuePrOpen(pr.html_url.clone()));
        }
        let mut prs: Vec<&MergedFiles> = Vec::new();
        for pr in merged {
            let at = DateTime::parse_from_rfc3339(&pr.merged_at).with_context(|| {
                format!(
                    "{}: merged_at {:?} is not RFC 3339",
                    pr.html_url, pr.merged_at
                )
            })?;
            if at >= since && pr.files.iter().any(|f| needs_site_refresh(f, cited)) {
                prs.push(pr);
            }
        }
        prs.sort_by_key(|p| p.number);
        prs.dedup_by_key(|p| p.number);
        let mut queued = Vec::new();
        for pr in prs {
            let title = site_refresh_title(pr.number);
            if self.tasks.tasks.iter().any(|t| t.title == title) {
                continue;
            }
            let id = self.next_task_id();
            self.tasks.tasks.push(Task {
                id: id.clone(),
                title,
                role: "builder".into(),
                status: Status::Queued,
                priority: 3,
                milestone: Some(milestone.clone()),
                depends_on: Vec::new(),
                labels: Vec::new(),
                claimed_by: None,
                pr: None,
                project: None,
                adrs: vec!["ADR-0018".into()],
            });
            queued.push((id, pr.html_url.clone()));
        }
        Ok(SiteRefresh::Queued(queued))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, State) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("state");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("workspace.yaml"),
            r#"version: 1
name: test
lifecycle: { mode: until-done, milestone: m1, updated_at: "2026-11-15T18:30:00+01:00" }
budget: { plan: p, heartbeat_interval_hours: 2, max_runs_per_day: 8 }
guardrails: { auto_merge: true, releases_allowed: false, escalation_labels: ["needs-human:schema"] }
"#,
        )
        .unwrap();
        write_tasks(
            &dir,
            r#"
  - { id: MB-001, title: first task, role: builder, status: queued, priority: 2, milestone: m1 }
  - { id: MB-002, title: urgent but blocked, role: builder, status: queued, priority: 1, milestone: m1, depends_on: [MB-001] }
  - { id: MB-003, title: other milestone, role: builder, status: queued, priority: 1, milestone: m2 }
"#,
        );
        write_world(&dir);
        let state = State::load(&dir).unwrap();
        (tmp, state)
    }

    /// Write a YAML list of tasks as one file per task under `dir/tasks/`.
    fn write_tasks(dir: &Path, list: &str) {
        let tasks: Vec<Task> = serde_yaml::from_str(list).unwrap();
        fs::create_dir_all(dir.join("tasks")).unwrap();
        for t in tasks {
            fs::write(
                dir.join("tasks").join(format!("{}.yaml", t.id)),
                serde_yaml::to_string(&t).unwrap(),
            )
            .unwrap();
        }
    }

    fn write_world(dir: &Path) {
        fs::write(
            dir.join("projects.yaml"),
            "projects:\n- { id: p1, name: One, status: active }\n- { id: p2, name: Two, status: active }\n",
        )
        .unwrap();
        fs::write(
            dir.join("roadmap.yaml"),
            "milestones:\n- { id: m1, project: p1, title: first one, status: active }\n- { id: m2, project: p1, title: second one, status: planned, depends_on: [m1] }\n",
        )
        .unwrap();
    }

    #[test]
    fn tasks_load_from_one_file_each_in_id_order() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("state");
        let (_t, s) = fixture();
        fs::create_dir_all(&dir).unwrap();
        fs::copy(s.dir.join("workspace.yaml"), dir.join("workspace.yaml")).unwrap();
        write_tasks(
            &dir,
            r#"
  - { id: MB-1000, title: big id task, role: builder, status: queued, priority: 3 }
  - { id: MB-010, title: ten task, role: builder, status: queued, priority: 3 }
  - { id: MB-002, title: two task, role: builder, status: queued, priority: 3 }
"#,
        );
        fs::write(dir.join("tasks/README.md"), "not a task").unwrap();
        let s = State::load(&dir).unwrap();
        let ids: Vec<&str> = s.tasks.tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["MB-002", "MB-010", "MB-1000"]);
        assert!(s
            .validate()
            .iter()
            .any(|p| p.starts_with("tasks/README.md: not a task file")));
    }

    #[test]
    fn load_rejects_bad_ids_duplicates_and_the_old_layout() {
        let (_tmp, s) = fixture();
        let dir = s.dir.clone();
        let mb1 = fs::read_to_string(s.task_path("MB-001")).unwrap();

        fs::write(dir.join("tasks/copy.yaml"), &mb1).unwrap();
        let err = State::load(&dir).err().unwrap().to_string();
        assert!(err.contains("duplicate task id MB-001"), "{err}");
        fs::remove_file(dir.join("tasks/copy.yaml")).unwrap();

        fs::write(
            dir.join("tasks/evil.yaml"),
            mb1.replace("id: MB-001", "id: ../workspace"),
        )
        .unwrap();
        let err = State::load(&dir).err().unwrap().to_string();
        assert!(err.contains("is not MB-NNN"), "{err}");
        fs::remove_file(dir.join("tasks/evil.yaml")).unwrap();

        fs::remove_dir_all(dir.join("tasks")).unwrap();
        fs::write(dir.join("tasks.yaml"), "tasks: []\n").unwrap();
        let err = State::load(&dir).err().unwrap().to_string();
        assert!(err.contains("old layout"), "{err}");
    }

    #[test]
    fn save_leaves_hand_formatted_unchanged_tasks_alone() {
        let (_tmp, mut s) = fixture();
        let path = s.task_path("MB-002");
        let hand = "# kept\nid: MB-002\ntitle: \"urgent but blocked\"\nrole: builder\nstatus: queued\npriority: 1\nmilestone: m1\ndepends_on: [MB-001]\n";
        fs::write(&path, hand).unwrap();
        s.claim("MB-001", "session-1").unwrap();
        s.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), hand);
    }

    #[test]
    fn save_writes_only_changed_task_files() {
        let (_tmp, mut s) = fixture();
        let untouched = s.task_path("MB-002");
        let before = fs::metadata(&untouched).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.claim("MB-001", "session-1").unwrap();
        s.save().unwrap();
        assert_eq!(
            fs::metadata(&untouched).unwrap().modified().unwrap(),
            before
        );
        assert!(fs::read_to_string(s.task_path("MB-001"))
            .unwrap()
            .contains("status: in_progress"));
    }

    #[test]
    fn validate_checks_file_names_and_obsolete_tasks_yaml() {
        let (_tmp, s) = fixture();
        fs::rename(s.task_path("MB-003"), s.dir.join("tasks/MB-033.yaml")).unwrap();
        fs::write(s.dir.join("tasks.yaml"), "tasks: []\n").unwrap();
        let problems = State::load(&s.dir).unwrap().validate();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems
            .iter()
            .any(|p| p.contains("must be named MB-003.yaml")));
        assert!(problems.iter().any(|p| p.contains("obsolete")));
    }

    #[test]
    fn validate_world_model_references() {
        let (_tmp, s) = fixture();
        write_world(&s.dir);
        let mut s = State::load(&s.dir).unwrap();
        assert_eq!(s.validate(), Vec::<String>::new());

        s.tasks.tasks[0].milestone = Some("nope".into()); // unknown milestone
        s.tasks.tasks[1].project = Some("p2".into()); // differs from m1's project p1
        s.tasks.tasks[2].milestone = None; // no project, no milestone, two projects
        s.tasks.tasks[2].adrs = vec!["ADR-9999".into(), "adr-1".into()];
        s.roadmap.milestones[1].depends_on.push("ghost".into());
        s.roadmap.milestones[1].project = "p9".into();
        let problems = s.validate();
        for want in [
            "MB-001: unknown milestone nope",
            "MB-002: project p2 differs",
            "MB-003: needs a project or a milestone",
            "MB-003: ADR-9999 has no file",
            "MB-003: ADR reference adr-1",
            "milestone m2 depends on unknown milestone ghost",
            "milestone m2: unknown project p9",
        ] {
            assert!(
                problems.iter().any(|p| p.starts_with(want)),
                "{want}: {problems:?}"
            );
        }
        assert_eq!(problems.len(), 7, "{problems:?}");
    }

    #[test]
    fn validate_ledger_tasks_must_exist() {
        let (_tmp, s) = fixture();
        for task in ["MB-001", "MB-404", "MB-001x", "lifecycle"] {
            let e = LedgerEntry {
                ts: "2026-12-05T09:30:05+01:00".into(),
                task: task.into(),
                session: None,
                outcome: Outcome::Done,
                summary: "run".into(),
                pr: None,
                model: None,
                usage_estimate: None,
            };
            s.append_ledger(&e).unwrap();
        }
        assert_eq!(
            s.validate(),
            vec![
                "ledger names unknown task MB-001x".to_string(),
                "ledger names unknown task MB-404".to_string()
            ]
        );
    }

    #[test]
    fn validate_requires_projects_and_roadmap() {
        let (_tmp, s) = fixture();
        fs::remove_file(s.dir.join("roadmap.yaml")).unwrap();
        let problems = State::load(&s.dir).unwrap().validate();
        assert!(problems.contains(&"state/roadmap.yaml is missing (ADR-0012)".to_string()));
        // Without a roadmap every milestone reference is unknown, not silently accepted.
        assert!(problems.iter().any(|p| p == "MB-001: unknown milestone m1"));
        assert!(problems
            .iter()
            .any(|p| p == "lifecycle.milestone m1 is not in roadmap.yaml"));
    }

    #[test]
    fn ledger_entry_validate_enforces_schema_lengths() {
        let entry = |summary: &str, model: Option<String>| LedgerEntry {
            ts: "2026-11-20T14:00:00+00:00".into(),
            task: "MB-007".into(),
            session: None,
            outcome: Outcome::Done,
            summary: summary.into(),
            pr: None,
            model,
            usage_estimate: None,
        };
        assert!(entry("ok", None).validate().is_ok());
        assert!(entry("ok", Some("m".repeat(80))).validate().is_ok());
        assert!(entry("ok", Some("m".repeat(81))).validate().is_err());
        assert!(entry(&"s".repeat(281), None).validate().is_err());
    }

    #[test]
    fn site_refresh_queues_cited_and_docs_changes_once() {
        let (_tmp, mut s) = fixture();
        let merged = parse_merged_files(
            r#"[
              {"number": 13, "html_url": "https://github.com/o/r/pull/13", "merged_at": "2026-12-07T10:00:00Z", "files": ["docs/ci.md"]},
              {"number": 10, "html_url": "https://github.com/o/r/pull/10", "merged_at": "2026-12-06T10:00:00+01:00", "files": ["core/x.rs", "CLAUDE.md"]},
              {"number": 11, "html_url": "https://github.com/o/r/pull/11", "merged_at": "2026-12-07T10:00:00Z", "files": ["state/ledger/a.json", "site/index.html"]},
              {"number": 12, "html_url": "https://github.com/o/r/pull/12", "merged_at": "2026-11-20T10:00:00Z", "files": ["docs/adr/0001-x.md"]}
            ]"#,
        )
        .unwrap();
        let cited: Vec<String> = ["CLAUDE.md", "state/", "site/"].map(String::from).to_vec();
        let since = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z").unwrap();

        let got = s.queue_site_refreshes(&merged, &cited, &[], since).unwrap();
        assert_eq!(
            got,
            SiteRefresh::Queued(vec![
                ("MB-004".into(), "https://github.com/o/r/pull/10".into()),
                ("MB-005".into(), "https://github.com/o/r/pull/13".into()),
            ]),
            "cited file and docs/ count; cited directories and old merges do not"
        );
        let t = s.tasks.tasks.iter().find(|t| t.id == "MB-004").unwrap();
        assert_eq!(t.title, "site: refresh after #10");
        assert_eq!(
            (t.role.as_str(), t.status, t.priority),
            ("builder", Status::Queued, 3)
        );
        assert_eq!(t.milestone.as_deref(), Some("m1"));
        assert_eq!(t.adrs, vec!["ADR-0018".to_string()]);

        // Saved and reloaded: a second run queues nothing, whatever the tasks' status.
        s.save().unwrap();
        let adr_dir = s.dir.parent().unwrap().join("docs/adr");
        fs::create_dir_all(&adr_dir).unwrap();
        fs::write(adr_dir.join("0018-site-change-approval.md"), "# ADR-0018\n").unwrap();
        let mut s = State::load(&s.dir).unwrap();
        assert!(s.validate().is_empty(), "{:?}", s.validate());
        s.set_status("MB-004", Status::Done, None).unwrap();
        let again = s.queue_site_refreshes(&merged, &cited, &[], since).unwrap();
        assert_eq!(again, SiteRefresh::Queued(vec![]));
    }

    #[test]
    fn site_refresh_waits_for_open_queue_pr_and_rejects_bad_input() {
        let (_tmp, mut s) = fixture();
        let merged = parse_merged_files(
            r#"[{"number": 1, "html_url": "u1", "merged_at": "2026-12-07T10:00:00Z", "files": ["docs/a.md"]}]"#,
        )
        .unwrap();
        let cited = vec!["README.md".to_string()];
        let since = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z").unwrap();
        let repo = r#""repo":{"full_name":"o/r"}"#;
        let open = parse_prs(&format!(
            r#"[{{"html_url":"u9","state":"open","head":{{"ref":"agent/site-refresh-queue",{repo}}},"base":{{"ref":"main",{repo}}}}}]"#
        ))
        .unwrap();
        assert_eq!(
            s.queue_site_refreshes(&merged, &cited, &open, since)
                .unwrap(),
            SiteRefresh::QueuePrOpen("u9".into())
        );
        assert_eq!(s.tasks.tasks.len(), 3, "nothing queued");
        // A look-alike branch, or the same branch from a fork, does not block.
        let other = parse_prs(&format!(
            r#"[{{"html_url":"u8","state":"open","head":{{"ref":"agent/site-refresh-queued",{repo}}},"base":{{"ref":"main",{repo}}}}},
                {{"html_url":"u7","state":"open","head":{{"ref":"agent/site-refresh-queue","repo":{{"full_name":"x/r"}}}},"base":{{"ref":"main",{repo}}}}}]"#
        ))
        .unwrap();
        assert!(matches!(
            s.queue_site_refreshes(&merged, &cited, &other, since).unwrap(),
            SiteRefresh::Queued(q) if q.len() == 1
        ));

        assert!(s.queue_site_refreshes(&merged, &[], &[], since).is_err());
        let mut no_milestone = State::load(&s.dir).unwrap();
        no_milestone.workspace.lifecycle.milestone = None;
        assert!(no_milestone
            .queue_site_refreshes(&merged, &cited, &[], since)
            .is_err());
        assert!(parse_merged_files("").is_err());
        let bad = parse_merged_files(
            r#"[{"number": 2, "html_url": "u2", "merged_at": "yesterday", "files": []}]"#,
        )
        .unwrap();
        assert!(s.queue_site_refreshes(&bad, &cited, &[], since).is_err());
    }

    #[test]
    fn next_respects_dependencies_and_milestone() {
        let (_tmp, mut s) = fixture();
        assert_eq!(s.next_task().unwrap().id, "MB-001");
        s.set_status("MB-001", Status::Done, None).unwrap();
        assert_eq!(s.next_task().unwrap().id, "MB-002");
        s.set_status("MB-002", Status::Done, None).unwrap();
        assert!(
            s.next_task().is_none(),
            "MB-003 is outside the active milestone"
        );
    }

    #[test]
    fn next_skips_tasks_with_an_open_agent_pr() {
        let (_tmp, mut s) = fixture();
        let pr = |n: u32, state: &str, branch: &str| {
            format!(
                r#"{{"html_url":"https://github.com/o/r/pull/{n}","state":"{state}","head":{{"ref":"{branch}","sha":"x"}}}}"#
            )
        };
        // Closed PRs, prefix look-alikes and non-agent branches do not count.
        let json = format!(
            "[{},{},{},{}]",
            pr(1, "closed", "agent/MB-001-old-try"),
            pr(2, "open", "agent/MB-0011-other"),
            pr(3, "open", "feature/MB-001-human"),
            pr(4, "open", "agent/MB-001x"),
        );
        let prs = parse_prs(&json).unwrap();
        assert_eq!(s.next_task_with_prs(&prs).unwrap().id, "MB-001");

        // An open agent PR on the task's branch (any case) hides it.
        for branch in ["agent/MB-001-skip-me", "agent/mb-001", "agent/MB-001"] {
            let prs = parse_prs(&format!("[{}]", pr(5, "open", branch))).unwrap();
            assert!(s.next_task_with_prs(&prs).is_none(), "{branch}");
        }

        // So does an open PR linked from the task, whatever its branch; PRs without head parse.
        s.tasks.tasks[0].pr = Some("https://github.com/o/r/pull/6".into());
        let prs =
            parse_prs(r#"[{"html_url":"https://github.com/o/r/pull/6/","state":"open"}]"#).unwrap();
        assert!(s.next_task_with_prs(&prs).is_none());
        assert_eq!(
            s.next_task().unwrap().id,
            "MB-001",
            "no PRs given: unchanged"
        );
    }

    #[test]
    fn reconcile_follows_pr_state() {
        let (_tmp, mut s) = fixture();
        let url = |n: u32| format!("https://github.com/o/r/pull/{n}");
        s.claim("MB-001", "sess-1").unwrap();
        s.set_status("MB-001", Status::InReview, Some(url(1)))
            .unwrap();
        s.set_status("MB-002", Status::InReview, Some(url(2)))
            .unwrap();
        s.tasks.tasks[1].claimed_by = Some("sess-2".into());
        s.set_status("MB-003", Status::InReview, Some(url(3)))
            .unwrap();
        // `gh api --paginate` output: two arrays back to back, with extra fields.
        let json = format!(
            r#"[{{"number":1,"html_url":"{}/","state":"closed","merged_at":"2026-11-19T10:00:00Z"}},
                {{"html_url":"{}","state":"closed","merged_at":null}}]
               [{{"html_url":"{}","state":"open"}}]"#,
            url(1),
            url(2),
            url(3)
        );
        let prs = parse_prs(&json).unwrap();
        assert_eq!(prs.len(), 3);

        let changes = s.reconcile(&prs);
        assert_eq!(
            changes,
            vec![
                Reconciled {
                    task: "MB-001".into(),
                    to: Status::Done,
                    pr: url(1)
                },
                Reconciled {
                    task: "MB-002".into(),
                    to: Status::Queued,
                    pr: url(2)
                },
            ]
        );
        let t = |id: &str| s.tasks.tasks.iter().find(|t| t.id == id).unwrap().clone();
        assert_eq!(t("MB-001").pr, Some(url(1)), "merged keeps its PR link");
        assert_eq!(t("MB-002").status, Status::Queued);
        assert_eq!(t("MB-002").pr, None);
        assert_eq!(t("MB-002").claimed_by, None);
        assert_eq!(t("MB-003").status, Status::InReview, "open PR untouched");
        assert!(s.reconcile(&prs).is_empty(), "idempotent");
        assert!(parse_prs("{\"not\":\"an array\"}").is_err());
    }

    #[test]
    fn paused_workspace_refuses_claims() {
        let (_tmp, mut s) = fixture();
        s.set_mode(Mode::Paused, Some("trip".into()));
        assert!(s.claim("MB-001", "session-1").is_err());
        s.set_mode(Mode::UntilDone, None);
        s.claim("MB-001", "session-1").unwrap();
        assert!(s.claim("MB-001", "session-2").is_err(), "already claimed");
    }

    #[test]
    fn lifecycle_cycles_through_both_run_modes() {
        let (_tmp, mut s) = fixture();
        let mode = |s: &State| s.workspace.lifecycle.mode;
        for run in [Mode::AlwaysOn, Mode::UntilDone] {
            s.set_mode(run, None); // start
            assert_eq!(mode(&s), run);
            s.pause(Some("trip".into())).unwrap();
            assert!(!mode(&s).accepts_work());
            assert_eq!(s.resume(None).unwrap(), run, "resume restores {run:?}");
            assert_eq!(mode(&s), run);
            assert_eq!(s.workspace.lifecycle.resume_mode, None, "cleared on resume");
            s.set_mode(Mode::Stopped, None);
            assert!(s.resume(None).is_err(), "stopped needs an explicit start");
            assert_eq!(mode(&s), Mode::Stopped);
            s.set_mode(run, None); // start again
            assert_eq!(mode(&s), run);
            assert!(
                s.claim("MB-001", "session-1").is_ok(),
                "{run:?} accepts work"
            );
            s.set_status("MB-001", Status::Queued, None).unwrap();
            s.tasks.tasks[0].claimed_by = None;
        }
    }

    #[test]
    fn resume_refuses_when_not_paused() {
        let (_tmp, mut s) = fixture();
        s.set_mode(Mode::AlwaysOn, None);
        let err = s.resume(None).unwrap_err().to_string();
        assert!(err.contains("not paused (mode always-on)"), "{err}");
        assert_eq!(s.workspace.lifecycle.mode, Mode::AlwaysOn, "mode unchanged");
        s.set_mode(Mode::Stopped, None);
        let err = s.resume(None).unwrap_err().to_string();
        assert!(err.contains("minbit start"), "{err}");
    }

    #[test]
    fn repeated_pause_keeps_the_saved_mode_across_save_and_load() {
        let (_tmp, mut s) = fixture();
        s.set_mode(Mode::AlwaysOn, None);
        s.pause(Some("trip".into())).unwrap();
        s.pause(Some("longer trip".into())).unwrap();
        assert_eq!(s.workspace.lifecycle.resume_mode, Some(Mode::AlwaysOn));
        s.save().unwrap();
        let text = fs::read_to_string(s.dir.join("workspace.yaml")).unwrap();
        assert!(text.contains("resume_mode: always-on"), "{text}");
        let mut s = State::load(&s.dir).unwrap();
        assert_eq!(s.resume(None).unwrap(), Mode::AlwaysOn);
        s.save().unwrap();
        let text = fs::read_to_string(s.dir.join("workspace.yaml")).unwrap();
        assert!(
            !text.contains("resume_mode"),
            "dropped once resumed: {text}"
        );

        // A pause with no recorded mode (older workspace.yaml) resumes to until-done.
        s.workspace.lifecycle.mode = Mode::Paused;
        assert_eq!(s.resume(None).unwrap(), Mode::UntilDone);
        // Pausing a stopped workspace is refused, so resume cannot start it.
        s.set_mode(Mode::Stopped, None);
        let err = s.pause(None).unwrap_err().to_string();
        assert!(err.contains("minbit start"), "{err}");
        assert_eq!(s.workspace.lifecycle.mode, Mode::Stopped);
        // A saved mode that is not a run mode is reported, not replaced by until-done.
        s.workspace.lifecycle.mode = Mode::Paused;
        s.workspace.lifecycle.resume_mode = Some(Mode::Stopped);
        let err = s.resume(None).unwrap_err().to_string();
        assert!(err.contains("resume_mode is stopped"), "{err}");
        assert_eq!(s.workspace.lifecycle.mode, Mode::Paused, "left paused");
    }

    #[test]
    fn claim_refuses_unmet_dependencies() {
        let (_tmp, mut s) = fixture();
        let err = s.claim("MB-002", "session-1").unwrap_err().to_string();
        assert!(err.contains("depends on MB-001"), "{err}");
        assert_eq!(s.tasks.tasks[1].status, Status::Queued, "left untouched");
        assert!(s.tasks.tasks[1].claimed_by.is_none());

        s.tasks.tasks[1].depends_on.push("MB-999".into());
        s.set_status("MB-001", Status::Done, None).unwrap();
        let err = s.claim("MB-002", "session-1").unwrap_err().to_string();
        assert!(
            err.contains("depends on MB-999"),
            "unknown id is unmet: {err}"
        );

        s.tasks.tasks[1].depends_on.pop();
        s.tasks.tasks[1].depends_on.push("MB-\u{1b}[2J".into());
        let err = s.claim("MB-002", "session-1").unwrap_err().to_string();
        assert!(
            !err.contains('\u{1b}'),
            "control characters escaped: {err:?}"
        );
        s.tasks.tasks[1].depends_on.pop();
        s.claim("MB-002", "session-1").unwrap();

        // Cancelled counts as finished, like `next`.
        let (_tmp, mut s) = fixture();
        s.set_status("MB-001", Status::Cancelled, None).unwrap();
        s.claim("MB-002", "session-1").unwrap();
        assert_eq!(s.tasks.tasks[1].status, Status::InProgress);
    }

    #[test]
    fn until_done_stops_when_milestone_tasks_are_finished() {
        let (_tmp, mut s) = fixture();
        assert!(!s.stop_if_until_done_complete());
        s.set_status("MB-001", Status::Done, None).unwrap();
        assert!(!s.until_done_complete(), "MB-002 still queued");
        s.set_status("MB-002", Status::Cancelled, None).unwrap();
        // MB-003 is queued but outside milestone m1, so it does not count.
        assert!(s.stop_if_until_done_complete());
        assert_eq!(s.workspace.lifecycle.mode, Mode::Stopped);
        assert_eq!(
            s.workspace.lifecycle.reason.as_deref(),
            Some("until-done: milestone m1 complete (auto-stop)")
        );
        assert!(s.claim("MB-003", "session-1").is_err());
        assert!(!s.stop_if_until_done_complete(), "already stopped");
    }

    #[test]
    fn until_done_without_milestone_needs_every_task() {
        let (_tmp, mut s) = fixture();
        s.workspace.lifecycle.milestone = None;
        s.set_status("MB-001", Status::Done, None).unwrap();
        s.set_status("MB-002", Status::Done, None).unwrap();
        assert!(!s.until_done_complete(), "MB-003 still queued");
        s.set_status("MB-003", Status::Done, None).unwrap();
        assert!(s.stop_if_until_done_complete());
        assert_eq!(
            s.workspace.lifecycle.reason.as_deref(),
            Some("until-done: all tasks complete (auto-stop)")
        );
    }

    #[test]
    fn until_done_never_stops_on_empty_scope_or_other_modes() {
        let (_tmp, mut s) = fixture();
        s.workspace.lifecycle.milestone = Some("typo".into());
        assert!(!s.until_done_complete(), "no task in milestone typo");
        s.workspace.lifecycle.milestone = Some("m1".into());
        for id in ["MB-001", "MB-002"] {
            s.set_status(id, Status::Done, None).unwrap();
        }
        s.set_mode(Mode::AlwaysOn, None);
        assert!(
            !s.stop_if_until_done_complete(),
            "always-on never auto-stops"
        );
        s.set_mode(Mode::Paused, None);
        assert!(!s.stop_if_until_done_complete(), "paused stays paused");
        assert_eq!(s.workspace.lifecycle.mode, Mode::Paused);
    }

    #[test]
    fn save_and_reload_round_trip() {
        let (_tmp, mut s) = fixture();
        s.claim("MB-001", "session-1").unwrap();
        s.save().unwrap();
        let again = State::load(&s.dir).unwrap();
        assert_eq!(again.tasks.tasks[0].status, Status::InProgress);
        assert_eq!(
            again.tasks.tasks[0].claimed_by.as_deref(),
            Some("session-1")
        );
    }

    #[test]
    fn write_atomic_replaces_file_and_leaves_no_temp() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tasks.yaml");
        fs::write(&path, "old").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let names: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("tasks.yaml")]);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_keeps_target_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tasks.yaml");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&path, b"new").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn write_atomic_failure_keeps_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        // Target is a non-empty directory: the rename fails after the temp file was written.
        let path = tmp.path().join("tasks.yaml");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), "old").unwrap();
        assert!(write_atomic(&path, b"new").is_err());
        assert_eq!(fs::read_to_string(path.join("keep")).unwrap(), "old");
        let names: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "temp file cleaned up: {names:?}");
    }

    #[test]
    fn validate_catches_bad_references() {
        let (_tmp, mut s) = fixture();
        assert!(s.validate().is_empty());
        s.tasks.tasks[0].depends_on.push("MB-999".into());
        s.tasks.tasks[1].labels.push("needs-human:unknown".into());
        let problems = s.validate();
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn validate_detects_dependency_cycles() {
        let (_tmp, mut s) = fixture();
        assert!(s.dependency_cycles().is_empty());
        // MB-002 -> MB-001 already exists; close the loop.
        s.tasks.tasks[0].depends_on.push("MB-002".into());
        let cycles = s.dependency_cycles();
        assert_eq!(cycles.len(), 1, "{cycles:?}");
        let cycle = &cycles[0];
        assert_eq!(cycle.first(), cycle.last());
        assert_eq!(cycle.len(), 3, "{cycle:?}");
        let problems = s.validate();
        assert!(
            problems.iter().any(|p| p.starts_with("dependency cycle: ")),
            "{problems:?}"
        );
        // A cycled task is never selectable.
        assert!(s.next_task().is_none());
    }

    #[test]
    fn longer_cycle_is_found_and_self_loop_is_not_double_reported() {
        let (_tmp, mut s) = fixture();
        s.tasks.tasks[2].depends_on.push("MB-002".into()); // 3 -> 2 -> 1
        s.tasks.tasks[0].depends_on.push("MB-003".into()); // 1 -> 3
        let cycles = s.dependency_cycles();
        assert_eq!(cycles.len(), 1, "{cycles:?}");
        assert_eq!(cycles[0].len(), 4, "{cycles:?}");

        let (_tmp2, mut s2) = fixture();
        s2.tasks.tasks[0].depends_on.push("MB-001".into());
        assert!(s2.dependency_cycles().is_empty());
        assert_eq!(s2.validate(), vec!["MB-001 depends on itself".to_string()]);
    }

    #[test]
    fn diamond_is_not_a_cycle() {
        let (_tmp, mut s) = fixture();
        s.tasks.tasks[2].depends_on = vec!["MB-001".into(), "MB-002".into()];
        assert!(s.dependency_cycles().is_empty());
        assert!(s.validate().is_empty());
    }

    #[test]
    fn ledger_writes_one_file_per_run() {
        let (_tmp, s) = fixture();
        let entry = LedgerEntry {
            ts: "2026-12-05T09:30:05+01:00".into(),
            task: "MB-001".into(),
            session: None,
            outcome: Outcome::PrOpened,
            summary: "opened PR".into(),
            pr: Some("https://example.invalid/pr/1".into()),
            model: Some("claude-opus-5-5".into()),
            usage_estimate: Some(UsageEstimate::Medium),
        };
        let path = s.append_ledger(&entry).unwrap();
        let ledger = s.dir.join("ledger");
        assert_eq!(
            path,
            ledger.join("2026-12").join("20261205T083005Z-MB-001.json")
        );
        // Same second, same task: a new file, never an overwrite or an append.
        let second = s.append_ledger(&entry).unwrap();
        assert_eq!(
            second,
            ledger
                .join("2026-12")
                .join("20261205T083005Z-MB-001-2.json")
        );
        let content = fs::read_to_string(path).unwrap();
        assert_eq!(content.lines().count(), 1);
        let parsed: LedgerEntry = serde_json::from_str(content.lines().next().unwrap()).unwrap();
        assert_eq!(parsed.outcome, Outcome::PrOpened);
        assert_eq!(parsed.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(parsed.usage_estimate, Some(UsageEstimate::Medium));
        assert!(
            content.contains(r#""usage_estimate":"medium""#),
            "{content}"
        );
    }

    #[test]
    fn old_ledger_lines_without_usage_fields_still_parse() {
        let e: LedgerEntry = serde_json::from_str(
            r#"{"ts":"2026-11-01T00:00:00+00:00","task":"A","outcome":"done","summary":"x"}"#,
        )
        .unwrap();
        assert!(e.model.is_none() && e.usage_estimate.is_none());
        let out = serde_json::to_string(&e).unwrap();
        assert!(
            !out.contains("model") && !out.contains("usage_estimate"),
            "{out}"
        );
    }

    #[test]
    fn usage_summary_counts_by_outcome_model_and_estimate() {
        let (_tmp, s) = fixture();
        let mk = |ts: &str, outcome, model: Option<&str>, u| LedgerEntry {
            ts: ts.into(),
            task: "T".into(),
            session: None,
            outcome,
            summary: "x".into(),
            pr: None,
            model: model.map(Into::into),
            usage_estimate: u,
        };
        let ledger = vec![
            mk(
                "2026-11-01T00:00:00+00:00",
                Outcome::Done,
                Some("old"),
                None,
            ),
            mk(
                "2026-11-18T09:00:00+00:00",
                Outcome::PrOpened,
                Some("claude-opus-5-5"),
                Some(UsageEstimate::High),
            ),
            mk(
                "2026-11-19T09:00:00+00:00",
                Outcome::RateLimited,
                Some("claude-opus-5-5"),
                Some(UsageEstimate::Low),
            ),
            mk("2026-11-19T11:00:00+00:00", Outcome::Skipped, None, None),
            mk("garbage", Outcome::Done, Some("bad"), None),
        ];
        let since = DateTime::parse_from_rfc3339("2026-11-13T12:00:00+00:00").unwrap();
        let md = s.usage_summary(&ledger, since, since);
        assert!(md.contains("- runs: 3 ·"), "{md}");
        assert!(
            md.contains("- outcomes: pr_opened 1 · rate_limited 1 · skipped 1"),
            "{md}"
        );
        assert!(
            md.contains("- models: claude-opus-5-5 2 · unrecorded 1"),
            "{md}"
        );
        assert!(
            md.contains("- usage estimate: high 1 · low 1 · unrecorded 1"),
            "{md}"
        );
        assert!(md.contains("- rate_limited: 1"), "{md}");
        assert!(!md.contains("old") && !md.contains("bad"), "{md}");
    }

    #[test]
    fn usage_summary_empty_window() {
        let (_tmp, s) = fixture();
        let since = DateTime::parse_from_rfc3339("2026-11-13T12:00:00+00:00").unwrap();
        let md = s.usage_summary(&[], since, since);
        assert!(md.contains("- runs: 0 ·"), "{md}");
        assert!(md.contains("- models: _none_"), "{md}");
    }

    #[test]
    fn upgrade_trigger_flag_above_threshold_in_last_7_days() {
        let (_tmp, s) = fixture();
        let mk = |ts: &str, outcome| LedgerEntry {
            ts: ts.into(),
            task: "T".into(),
            session: None,
            outcome,
            summary: "x".into(),
            pr: None,
            model: None,
            usage_estimate: None,
        };
        let now = DateTime::parse_from_rfc3339("2026-12-15T12:00:00+00:00").unwrap();
        // 5 in the window: exactly the threshold, not above it.
        let mut ledger: Vec<LedgerEntry> = [
            "2026-12-08T12:00:00+00:00", // window start, included
            "2026-12-10T09:00:00+00:00",
            "2026-12-12T09:00:00+00:00",
            "2026-12-14T09:00:00+00:00",
            "2026-12-15T12:00:00+00:00", // now, included
        ]
        .iter()
        .map(|ts| mk(ts, Outcome::RateLimited))
        .collect();
        ledger.push(mk("2026-12-08T11:59:59+00:00", Outcome::RateLimited)); // too old
        ledger.push(mk("2026-12-15T12:00:01+00:00", Outcome::RateLimited)); // after now
        ledger.push(mk("garbage", Outcome::RateLimited));
        ledger.push(mk("2026-12-14T10:00:00+00:00", Outcome::Skipped));
        assert_eq!(rate_limited_last_7_days(&ledger, now), 5);
        assert_eq!(upgrade_trigger_flag(&ledger, now), None);
        let since = DateTime::parse_from_rfc3339("2026-12-14T00:00:00+00:00").unwrap();
        assert!(!s.usage_summary(&ledger, since, now).contains("may be met"));
        assert!(!s.digest(&ledger, since, now, None).contains("may be met"));

        // A sixth one crosses it; the flag ignores `since` and counts the last 7 days.
        ledger.push(mk("2026-12-11T09:00:00+00:00", Outcome::RateLimited));
        let flag = upgrade_trigger_flag(&ledger, now).unwrap();
        assert!(
            flag.starts_with("- ⚠️ upgrade trigger may be met: 6 rate_limited runs"),
            "{flag}"
        );
        assert!(flag.contains("includes non-heartbeat sessions"), "{flag}");
        let md = s.usage_summary(&ledger, since, now);
        assert!(md.contains(&format!("{flag}\n")), "{md}");
        let md = s.digest(&ledger, since, now, None);
        assert!(md.contains(&format!("{flag}\n")), "{md}");
    }

    fn run_entry(ts: &str, run: &str, outcome: Outcome, summary: &str) -> LedgerEntry {
        LedgerEntry {
            ts: ts.into(),
            task: "heartbeat".into(),
            session: Some(run.into()),
            outcome,
            summary: summary.into(),
            pr: None,
            model: Some("claude-opus-5-5".into()),
            usage_estimate: Some(UsageEstimate::Low),
        }
    }

    /// Issue-comment JSON (one array) for `(body, author_association)` pairs.
    fn comments_json(comments: &[(String, &str)]) -> String {
        let v: Vec<serde_json::Value> = comments
            .iter()
            .map(|(b, a)| serde_json::json!({"body": b, "author_association": a, "id": 1}))
            .collect();
        serde_json::to_string(&v).unwrap()
    }

    #[test]
    fn run_comment_round_trips_and_escapes_the_html_comment() {
        let e = run_entry(
            "2026-12-27T15:20:00+01:00",
            "https://claude.ai/code/session_A",
            Outcome::Done,
            "idle --> nothing <b>to</b> do",
        );
        let body = run_comment(&e).unwrap();
        let first = body.lines().next().unwrap();
        assert!(first.starts_with(RUN_COMMENT_MARKER), "{body}");
        // The only `-->` on the line is the one closing the comment.
        assert_eq!(first.matches("-->").count(), 1, "{body}");
        assert!(first.ends_with(" -->"), "{body}");
        assert!(
            body.contains("Run `heartbeat` · done · idle --> nothing"),
            "{body}"
        );
        let parsed = parse_run_comments(&comments_json(&[(body, "OWNER")])).unwrap();
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].summary, e.summary);
        assert_eq!(parsed.entries[0].session, e.session);

        let mut no_id = e.clone();
        no_id.session = None;
        assert!(run_comment(&no_id).is_err());
        let mut bad_ts = e.clone();
        bad_ts.ts = "yesterday".into();
        assert!(run_comment(&bad_ts).is_err());
        let mut opened = e.clone();
        opened.outcome = Outcome::PrOpened;
        assert!(run_comment(&opened).is_err());
        let mut huge = e;
        huge.task = "t".repeat(RUN_COMMENT_MAX_BODY / 2);
        assert!(run_comment(&huge).is_err());
    }

    #[test]
    fn parse_run_comments_filters_and_deduplicates() {
        let a = run_entry(
            "2026-12-27T10:00:00+00:00",
            "run-a",
            Outcome::Skipped,
            "paused",
        );
        let b = run_entry(
            "2026-12-27T12:00:00+00:00",
            "run-b",
            Outcome::RateLimited,
            "limit",
        );
        let c = run_entry("2026-12-27T13:00:00+00:00", "run-c", Outcome::Done, "idle");
        let ca = run_comment(&a).unwrap();
        // Hand-written: run_comment refuses pr_opened.
        let pr_opened = ca
            .replace("\"skipped\"", "\"pr_opened\"")
            .replace("run-a", "run-pr");
        let page1 = comments_json(&[
            ("just a human note".into(), "OWNER"), // no marker: skipped silently
            (ca.clone(), "OWNER"),
            (ca, "OWNER"),                      // retried post: counted once
            (run_comment(&c).unwrap(), "NONE"), // stranger: ignored
            (format!("{RUN_COMMENT_MARKER}{{not json}} -->"), "MEMBER"), // invalid: ignored
            (format!("{RUN_COMMENT_MARKER}{{\"ts\":\"x\"}}"), "OWNER"), // unclosed: ignored
            (pr_opened, "OWNER"),               // a PR run: ignored
            (
                format!(
                    "{}{}",
                    run_comment(&c).unwrap(),
                    "x".repeat(RUN_COMMENT_MAX_BODY)
                ),
                "OWNER",
            ), // too big
        ]);
        let page2 = comments_json(&[(run_comment(&b).unwrap(), "COLLABORATOR")]);
        let parsed = parse_run_comments(&format!("{page1}\n{page2}")).unwrap();
        let ids: Vec<_> = parsed
            .entries
            .iter()
            .map(|e| e.session.as_deref().unwrap())
            .collect();
        assert_eq!(ids, ["run-a", "run-b"]);
        assert_eq!(parsed.duplicates, 1);
        assert_eq!(parsed.ignored, 5);

        assert!(parse_run_comments("").is_err());
        assert!(parse_run_comments("{}").is_err());
        let empty = parse_run_comments("[]").unwrap();
        assert!(empty.entries.is_empty() && empty.ignored == 0 && empty.duplicates == 0);
    }

    #[test]
    fn merge_run_entries_skips_runs_already_in_the_ledger() {
        let mut ledger = vec![run_entry(
            "2026-12-27T09:00:00+00:00",
            "run-a",
            Outcome::PrOpened,
            "opened a PR",
        )];
        ledger.push(LedgerEntry {
            session: None,
            ..run_entry("2026-12-27T09:30:00+00:00", "", Outcome::Done, "old style")
        });
        let runs = vec![
            run_entry("2026-12-27T09:00:00+00:00", "run-a", Outcome::Done, "dup"),
            run_entry(
                "2026-12-27T11:00:00+00:00",
                "run-b",
                Outcome::Skipped,
                "paused",
            ),
        ];
        assert_eq!(merge_run_entries(&mut ledger, runs), 1);
        assert_eq!(ledger.len(), 3);
        assert_eq!(ledger[2].session.as_deref(), Some("run-b"));
    }

    #[test]
    fn run_comments_count_towards_usage_and_the_upgrade_trigger() {
        let (_tmp, s) = fixture();
        let now = DateTime::parse_from_rfc3339("2026-12-27T12:00:00+00:00").unwrap();
        let since = DateTime::parse_from_rfc3339("2026-12-20T12:00:00+00:00").unwrap();
        // 3 rate_limited runs pushed a ledger entry (they also opened a PR), 3 opened none.
        let mut ledger: Vec<LedgerEntry> = (1..=3)
            .map(|i| {
                run_entry(
                    &format!("2026-12-2{i}T10:00:00+00:00"),
                    &format!("pushed-{i}"),
                    Outcome::RateLimited,
                    "limit",
                )
            })
            .collect();
        assert_eq!(upgrade_trigger_flag(&ledger, now), None);
        let bodies: Vec<(String, &str)> = (4..=6)
            .map(|i| {
                let e = run_entry(
                    &format!("2026-12-2{i}T10:00:00+00:00"),
                    &format!("comment-{i}"),
                    Outcome::RateLimited,
                    "limit",
                );
                (run_comment(&e).unwrap(), "OWNER")
            })
            .collect();
        let runs = parse_run_comments(&comments_json(&bodies)).unwrap();
        // 3 + 3 = 6 > 5: the trigger fires only once the comments are counted.
        assert_eq!(merge_run_entries(&mut ledger, runs.entries.clone()), 3);
        assert_eq!(rate_limited_last_7_days(&ledger, now), 6);
        assert!(upgrade_trigger_flag(&ledger, now).is_some());
        let md = s.usage_summary(&ledger, since, now);
        assert!(md.contains("- runs: 6 ·"), "{md}");
        assert!(md.contains("may be met: 6 rate_limited"), "{md}");
        // Counting the same comments again (a re-fetched page) changes nothing.
        assert_eq!(merge_run_entries(&mut ledger, runs.entries), 0);
        assert_eq!(rate_limited_last_7_days(&ledger, now), 6);
    }

    #[test]
    fn repo_state_is_valid() {
        // The real state/ shipped in this repo must always load and validate.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../state");
        let s = State::load(&dir).expect("state/ must parse");
        assert_eq!(s.validate(), Vec::<String>::new());
    }

    #[test]
    fn digest_sections_and_since_filter() {
        let (_tmp, mut s) = fixture();
        s.set_status(
            "MB-001",
            Status::InReview,
            Some("https://github.com/o/r/pull/7".into()),
        )
        .unwrap();
        s.tasks.tasks[0].labels.push("needs-human:schema".into());
        s.set_status("MB-002", Status::Blocked, None).unwrap();
        s.tasks.tasks[1].labels.push("needs-human:schema".into());
        let mk = |ts: &str, task: &str, outcome| LedgerEntry {
            ts: ts.into(),
            task: task.into(),
            session: None,
            outcome,
            summary: format!("{task} summary"),
            pr: None,
            model: None,
            usage_estimate: None,
        };
        let ledger = vec![
            mk("2026-11-15T10:00:00+00:00", "OLD", Outcome::Done),
            mk("2026-11-17T10:00:00+00:00", "MB-001", Outcome::PrOpened),
            mk("2026-11-17T11:00:00+00:00", "MB-009", Outcome::RateLimited),
            mk("not a date", "BAD", Outcome::Done),
        ];
        let since = DateTime::parse_from_rfc3339("2026-11-16T12:00:00+00:00").unwrap();
        let md = s.digest(&ledger, since, since, None);
        assert!(md.contains("- **MB-001** MB-001 summary"), "{md}");
        assert!(!md.contains("OLD") && !md.contains("BAD"), "{md}");
        assert!(
            md.contains("[PR #7](https://github.com/o/r/pull/7) — `needs-human:schema`"),
            "{md}"
        );
        assert!(
            md.contains("- **MB-002** urgent but blocked — `needs-human:schema`"),
            "{md}"
        );
        assert!(md.contains("### 🔨 In progress\n- _none_"), "{md}");
        assert!(md.contains("- 2 runs recorded since"), "{md}");
        assert!(md.contains("rate_limited: 1"), "{md}");
    }

    #[test]
    fn digest_lists_prs_merged_without_ai_review() {
        let (_tmp, s) = fixture();
        let json = r#"[
          {"html_url":"https://github.com/o/r/pull/40","merged_at":"2026-12-06T10:00:00Z",
           "check_runs":[
             {"name":"CodeRabbit","conclusion":"neutral","app":{"id":347564},
              "output":{"summary":"Result: Rate limited - Review rate limited"}},
             {"name":"Sourcery review","conclusion":"success","app":{"id":48477},
              "output":{"summary":"Sourcery is reviewing"}}]},
          {"html_url":"https://github.com/o/r/pull/41","merged_at":"2026-12-06T11:00:00Z",
           "check_runs":[
             {"name":"CodeRabbit","conclusion":"neutral","app":{"id":347564},
              "output":{"summary":"Result: Rate limited - Review rate limited"}},
             {"name":"Sourcery review","conclusion":"success","app":{"id":48477},
              "output":{"summary":"Sourcery completed the review and found no issues"}}]},
          {"html_url":"https://github.com/o/r/pull/42","merged_at":"2026-12-06T12:00:00Z",
           "check_runs":[
             {"name":"CodeRabbit","conclusion":"success","app":{"id":347564},
              "output":{"summary":"Result: Success - Review completed"}}]},
          {"html_url":"https://github.com/o/r/pull/43","merged_at":"2026-12-06T13:00:00Z",
           "check_runs":[
             {"name":"CodeRabbit","conclusion":"success","app":{"id":999},
              "output":{"summary":"Result: Success - Review completed"}}]},
          {"html_url":"https://github.com/o/r/pull/30","merged_at":"2026-12-01T10:00:00Z",
           "check_runs":[]}
        ]"#;
        let merged = parse_merged_prs(json).unwrap();
        assert!(
            parse_merged_prs("  \n").is_err(),
            "empty input must not mean none"
        );
        assert!(parse_merged_prs("[]").unwrap().is_empty());
        let since = DateTime::parse_from_rfc3339("2026-12-05T00:00:00Z").unwrap();
        let md = s.digest(&[], since, since, Some(&merged));
        assert!(
            md.contains(
                "- ⚠️ merged without any AI review: \
                 [#40](https://github.com/o/r/pull/40) (CodeRabbit rate-limited), \
                 [#43](https://github.com/o/r/pull/43)\n"
            ),
            "{md}"
        );
        assert!(!md.contains("#30"), "merged before since: {md}");

        let md = s.digest(&[], since, since, Some(&merged[1..3]));
        assert!(md.contains("- merged without any AI review: none"), "{md}");
        let md = s.digest(&[], since, since, None);
        assert!(!md.contains("AI review"), "{md}");
    }

    #[test]
    fn read_ledger_reads_all_months_in_order() {
        let (_tmp, s) = fixture();
        let dir = s.dir.join("ledger");
        fs::create_dir_all(&dir).unwrap();
        let line = |task: &str| {
            format!(
                r#"{{"ts":"2026-11-01T00:00:00+00:00","task":"{task}","outcome":"done","summary":"x"}}"#
            )
        };
        fs::write(dir.join("2026-11.jsonl"), line("B") + "\n\n").unwrap();
        fs::write(dir.join("2026-10.jsonl"), line("A") + "\n").unwrap();
        let tasks: Vec<String> = s
            .read_ledger()
            .unwrap()
            .into_iter()
            .map(|e| e.task)
            .collect();
        assert_eq!(tasks, ["A", "B"]);
    }

    #[test]
    fn ledger_file_name_uses_utc_month_and_safe_task() {
        let (_tmp, s) = fixture();
        let mut entry = LedgerEntry {
            ts: "2026-12-01T00:30:00+01:00".into(),
            task: "../evil task".into(),
            session: None,
            outcome: Outcome::Done,
            summary: "x".into(),
            pr: None,
            model: None,
            usage_estimate: None,
        };
        let p = s.ledger_base_path(&entry).unwrap();
        assert_eq!(
            p,
            s.dir
                .join("ledger")
                .join("2026-11")
                .join("20261130T233000Z-___evil_task")
        );
        entry.ts = "yesterday".into();
        assert!(s.append_ledger(&entry).is_err());
    }

    #[test]
    fn read_ledger_reads_legacy_then_per_run_files() {
        let (_tmp, s) = fixture();
        let dir = s.dir.join("ledger");
        let line = |task: &str| {
            format!(
                r#"{{"ts":"2026-11-01T00:00:00+00:00","task":"{task}","outcome":"done","summary":"x"}}"#
            )
        };
        fs::create_dir_all(dir.join("2026-12")).unwrap();
        fs::create_dir_all(dir.join("2027-01")).unwrap();
        fs::write(dir.join("2026-12.jsonl"), line("A") + "\n").unwrap();
        fs::write(dir.join("2027-01/20270101T000000Z-E.json"), line("E")).unwrap();
        fs::write(dir.join("2026-12/20261206T000000Z-C.json"), line("C")).unwrap();
        fs::write(dir.join("2026-12/20261205T000000Z-B.json"), line("B")).unwrap();
        // Pretty-printed per-run files are valid JSON too and must parse.
        let pretty = serde_json::to_string_pretty(
            &serde_json::from_str::<serde_json::Value>(&line("D")).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("2026-12/20261206T000000Z-C-2.json"), pretty).unwrap();
        fs::write(dir.join("2026-12/README.md"), "ignored").unwrap();
        let tasks: Vec<String> = s
            .read_ledger()
            .unwrap()
            .into_iter()
            .map(|e| e.task)
            .collect();
        assert_eq!(tasks, ["A", "B", "C", "D", "E"]);
    }

    #[test]
    fn read_ledger_missing_dir_is_empty() {
        let (_tmp, s) = fixture();
        assert!(s.read_ledger().unwrap().is_empty());
    }

    #[test]
    fn read_ledger_errors_when_ledger_is_not_a_dir() {
        let (_tmp, s) = fixture();
        fs::write(s.dir.join("ledger"), "oops").unwrap();
        assert!(s.read_ledger().is_err());
    }

    #[test]
    fn pr_number_extracts_trailing_number() {
        assert_eq!(pr_number("https://github.com/o/r/pull/21"), "21");
        assert_eq!(pr_number("https://github.com/o/r/pull/21/"), "21");
        assert_eq!(pr_number("weird"), "weird");
    }
}
