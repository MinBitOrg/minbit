use anyhow::{bail, Context, Result};
use chrono::{DateTime, Duration, Local};
use clap::{Parser, Subcommand, ValueEnum};
use minbit::{
    find_state_dir, merge_run_entries, now, parse_merged_files, parse_merged_prs, parse_prs,
    parse_run_comments, run_comment, LedgerEntry, Mode, Outcome, SiteRefresh, State, Status,
    UsageEstimate,
};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

/// MinBit Workspace CLI — read and change the workspace's world model.
#[derive(Parser)]
#[command(name = "minbit", version, about)]
struct Cli {
    /// Path to the state directory (default: search upwards for state/workspace.yaml)
    #[arg(long, global = true, env = "MINBIT_STATE")]
    state: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show lifecycle mode, budget and task counts
    Status,
    /// Print the next task an agent should pick up (exit 3 if none; exit 4 if until-done is
    /// complete, after stopping the workspace)
    Next {
        #[arg(long)]
        json: bool,
        /// File with PR JSON ("-" for stdin), as for `reconcile`: skip tasks that already have an
        /// open agent PR (branch `agent/<task-id>-…` or the task's linked PR)
        #[arg(long)]
        prs: Option<String>,
    },
    /// Claim a queued task for a session (its depends_on must be done or cancelled)
    Claim {
        task: String,
        #[arg(long)]
        session: String,
    },
    /// Set a task's status (stops an until-done workspace once its milestone is finished)
    SetStatus {
        task: String,
        status: StatusArg,
        #[arg(long)]
        pr: Option<String>,
    },
    /// Resume work: mode always-on or until-done
    Start {
        #[arg(long, value_enum, default_value_t = StartMode::UntilDone)]
        mode: StartMode,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Pause: no new work is claimed; state is kept (refused when stopped)
    Pause {
        #[arg(long)]
        reason: Option<String>,
    },
    /// Resume after a pause, back to the mode in force before it (refuses when not paused)
    Resume {
        #[arg(long)]
        reason: Option<String>,
    },
    /// Stop: like pause, but signals that the heartbeat should be disabled
    Stop {
        #[arg(long)]
        reason: Option<String>,
    },
    /// Append a run-ledger entry
    Ledger {
        #[arg(long)]
        task: String,
        #[arg(long, value_enum)]
        outcome: OutcomeArg,
        #[arg(long)]
        summary: String,
        #[arg(long)]
        session: Option<String>,
        #[arg(long)]
        pr: Option<String>,
        /// Model that did the run (e.g. claude-opus-5-5)
        #[arg(long)]
        model: Option<String>,
        /// Rough size of the run: low (orientation/skip), medium (normal task), high (long run)
        #[arg(long, value_enum)]
        usage_estimate: Option<UsageArg>,
    },
    /// Print a run comment for the digest issue: the ledger entry of a run that opens no PR
    /// (docs/run-comments.md). Post it with gh; nothing is written to state/.
    RunComment {
        #[arg(long)]
        task: String,
        #[arg(long, value_enum)]
        outcome: OutcomeArg,
        #[arg(long)]
        summary: String,
        /// Stable run id: the session URL, as for `ledger --session`
        #[arg(long)]
        session: String,
        #[arg(long)]
        pr: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long, value_enum)]
        usage_estimate: Option<UsageArg>,
    },
    /// Exit 0 if the comments JSON (from `scripts/run-comments.sh`) holds a run comment for
    /// SESSION that `usage`/`digest --runs` would count, 3 if not, 1 on error (used by
    /// `scripts/post-run-comment.sh`, so posting and reading share one validation)
    RunPosted {
        #[arg(long)]
        runs: PathBuf,
        #[arg(long)]
        session: String,
    },
    /// Summarise usage from the ledger (default: the last 7 days)
    Usage {
        /// Only ledger entries at or after this RFC 3339 time (overrides --days)
        #[arg(long)]
        since: Option<String>,
        /// Window length in days, ending now
        #[arg(long, default_value_t = 7)]
        days: i64,
        /// JSON of the digest issue's comments (from `scripts/run-comments.sh`): also counts
        /// the runs that opened no PR (MB-090)
        #[arg(long)]
        runs: Option<PathBuf>,
    },
    /// Render the daily digest (Markdown) from tasks + ledger
    Digest {
        /// Only ledger entries at or after this RFC 3339 time (default: 24 hours ago)
        #[arg(long)]
        since: Option<String>,
        /// JSON of merged PRs with their head check runs (from `scripts/merged-reviews.sh`):
        /// adds the PRs merged without any AI review to the usage notes
        #[arg(long)]
        merged: Option<PathBuf>,
        /// JSON of the digest issue's comments (from `scripts/run-comments.sh`): also counts
        /// the runs that opened no PR (MB-090)
        #[arg(long)]
        runs: Option<PathBuf>,
    },
    /// Write a copy of site/ with its generated blocks filled from state/ (site/README.md, layer 1)
    Site {
        /// Output directory; must be new or empty, and outside the site directory
        #[arg(long)]
        out: PathBuf,
        /// Site directory to copy (default: site/ next to the state directory)
        #[arg(long)]
        src: Option<PathBuf>,
        /// File with the open PRs' JSON ("-" for stdin), as for `next --prs`: the `minbit next`
        /// sample then skips tasks that already have an open agent PR
        #[arg(long)]
        prs: Option<String>,
    },
    /// Queue `site: refresh after #N` for recent merged PRs that changed a file the site cites
    /// or `docs/` (MB-033; idempotent: deduplicated by title)
    SiteRefresh {
        /// JSON of merged PRs with their changed files (from `scripts/merged-files.sh`)
        #[arg(long)]
        merged: PathBuf,
        /// File with the cited paths, one per line (`python3 scripts/check-site.py --cited`)
        #[arg(long)]
        cited: PathBuf,
        /// File with open-PR JSON ("-" for stdin): nothing is queued while a PR from
        /// `agent/site-refresh-queue` is open
        #[arg(long)]
        prs: String,
        /// Only PRs merged in this many days, ending now
        #[arg(long, default_value_t = 7)]
        days: i64,
        /// Ignore PRs merged before this RFC 3339 time, even inside the --days window (where
        /// tracking started, so the first runs do not queue an old backlog)
        #[arg(long)]
        not_before: Option<String>,
        /// Print what would be queued without writing state
        #[arg(long)]
        dry_run: bool,
    },
    /// Check the state files for structural problems (exit code 1 if any)
    Validate,
    /// Sync in_review tasks with their PRs: merged → done, closed unmerged → queued.
    /// Reads PR JSON from `gh api 'repos/{owner}/{repo}/pulls?state=all' --paginate`
    Reconcile {
        /// File with the PR JSON ("-" for stdin)
        #[arg(long, default_value = "-")]
        prs: String,
        /// Print the changes without writing state
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum StartMode {
    AlwaysOn,
    UntilDone,
}

#[derive(Clone, Copy, ValueEnum)]
enum StatusArg {
    Queued,
    InProgress,
    InReview,
    Done,
    Blocked,
    Cancelled,
}

impl From<StatusArg> for Status {
    fn from(s: StatusArg) -> Self {
        match s {
            StatusArg::Queued => Status::Queued,
            StatusArg::InProgress => Status::InProgress,
            StatusArg::InReview => Status::InReview,
            StatusArg::Done => Status::Done,
            StatusArg::Blocked => Status::Blocked,
            StatusArg::Cancelled => Status::Cancelled,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum OutcomeArg {
    PrOpened,
    Done,
    Failed,
    Blocked,
    Skipped,
    RateLimited,
}

impl From<OutcomeArg> for Outcome {
    fn from(o: OutcomeArg) -> Self {
        match o {
            OutcomeArg::PrOpened => Outcome::PrOpened,
            OutcomeArg::Done => Outcome::Done,
            OutcomeArg::Failed => Outcome::Failed,
            OutcomeArg::Blocked => Outcome::Blocked,
            OutcomeArg::Skipped => Outcome::Skipped,
            OutcomeArg::RateLimited => Outcome::RateLimited,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum UsageArg {
    Low,
    Medium,
    High,
}

impl From<UsageArg> for UsageEstimate {
    fn from(u: UsageArg) -> Self {
        match u {
            UsageArg::Low => UsageEstimate::Low,
            UsageArg::Medium => UsageEstimate::Medium,
            UsageArg::High => UsageEstimate::High,
        }
    }
}

/// Read PR JSON from a file, or from stdin when `src` is "-".
fn read_input(src: &str) -> Result<String> {
    if src == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .context("reading PR JSON from stdin")?;
        Ok(s)
    } else {
        std::fs::read_to_string(src).with_context(|| format!("reading {src}"))
    }
}

/// The ledger plus the runs read from `--runs`, if given. Reports on stderr how many runs the
/// comments added and how many were skipped, so the digest's numbers can be checked.
fn ledger_with_runs(state: &State, runs: Option<PathBuf>) -> Result<Vec<LedgerEntry>> {
    let mut ledger = state.read_ledger()?;
    if let Some(p) = runs {
        let json = fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
        let parsed = parse_run_comments(&json).with_context(|| format!("in {}", p.display()))?;
        let found = parsed.entries.len();
        let added = merge_run_entries(&mut ledger, parsed.entries);
        eprintln!(
            "run comments: {added} added, {} already in the ledger, {} duplicate, {} ignored",
            found - added,
            parsed.duplicates,
            parsed.ignored
        );
    }
    Ok(ledger)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let dir = match cli.state {
        Some(d) => d,
        None => find_state_dir(&std::env::current_dir()?)?,
    };
    let mut state = State::load(&dir)?;

    match cli.cmd {
        Cmd::Status => print!("{}", state.status_text()),
        Cmd::Next { json, prs } => {
            let prs = match prs {
                Some(src) => {
                    let json = read_input(&src)?;
                    // Empty input usually means the PR fetch failed; an empty list is `[]`.
                    if json.trim().is_empty() {
                        bail!("--prs {src}: no PR JSON (did the PR fetch fail? an empty list is `[]`)");
                    }
                    parse_prs(&json)?
                }
                None => Vec::new(),
            };
            if !state.workspace.lifecycle.mode.accepts_work() {
                eprintln!(
                    "workspace is {:?}; no work to pick up",
                    state.workspace.lifecycle.mode
                );
                std::process::exit(3);
            }
            if state.stop_if_until_done_complete() {
                state.save()?;
                eprintln!(
                    "{}; workspace stopped — commit state/workspace.yaml, then disable the heartbeat",
                    state.workspace.lifecycle.reason.as_deref().unwrap_or("until-done complete")
                );
                std::process::exit(4);
            }
            match state.next_task_with_prs(&prs) {
                Some(t) if json => println!("{}", serde_json::to_string_pretty(t)?),
                Some(t) => println!("{} [{}] p{} — {}", t.id, t.role, t.priority, t.title),
                None => {
                    eprintln!("no ready task in the active milestone");
                    std::process::exit(3);
                }
            }
        }
        Cmd::Claim { task, session } => {
            state.claim(&task, &session)?;
            state.save()?;
            println!("claimed {task}");
        }
        Cmd::SetStatus { task, status, pr } => {
            state.set_status(&task, status.into(), pr)?;
            let stopped = state.stop_if_until_done_complete();
            state.save()?;
            println!("{task} updated");
            if stopped {
                println!(
                    "{}; workspace stopped",
                    state
                        .workspace
                        .lifecycle
                        .reason
                        .as_deref()
                        .unwrap_or("until-done complete")
                );
            }
        }
        Cmd::Start { mode, reason } => {
            let m = match mode {
                StartMode::AlwaysOn => Mode::AlwaysOn,
                StartMode::UntilDone => Mode::UntilDone,
            };
            state.set_mode(m, reason);
            state.save()?;
            println!("mode = {m:?}");
        }
        Cmd::Pause { reason } => {
            state.pause(reason)?;
            state.save()?;
            println!("paused");
        }
        Cmd::Resume { reason } => {
            let m = state.resume(reason)?;
            state.save()?;
            println!("resumed ({})", m.as_str());
        }
        Cmd::Stop { reason } => {
            state.set_mode(Mode::Stopped, reason);
            state.save()?;
            println!("stopped — also disable the heartbeat scheduled task");
        }
        Cmd::Ledger {
            task,
            outcome,
            summary,
            session,
            pr,
            model,
            usage_estimate,
        } => {
            let entry = LedgerEntry {
                ts: now(),
                task,
                session,
                outcome: outcome.into(),
                summary,
                pr,
                model,
                usage_estimate: usage_estimate.map(Into::into),
            };
            entry.validate()?;
            let path = state.append_ledger(&entry)?;
            println!("ledger += {}", path.display());
        }
        Cmd::RunComment {
            task,
            outcome,
            summary,
            session,
            pr,
            model,
            usage_estimate,
        } => {
            let entry = LedgerEntry {
                ts: now(),
                task,
                session: Some(session),
                outcome: outcome.into(),
                summary,
                pr,
                model,
                usage_estimate: usage_estimate.map(Into::into),
            };
            print!("{}", run_comment(&entry)?);
        }
        Cmd::RunPosted { runs, session } => {
            let json =
                fs::read_to_string(&runs).with_context(|| format!("reading {}", runs.display()))?;
            let parsed =
                parse_run_comments(&json).with_context(|| format!("in {}", runs.display()))?;
            if parsed
                .entries
                .iter()
                .any(|e| e.session.as_deref() == Some(session.as_str()))
            {
                println!("run comment for {session} already posted");
            } else {
                std::process::exit(3);
            }
        }
        Cmd::Digest {
            since,
            merged,
            runs,
        } => {
            let since = match since {
                Some(s) => DateTime::parse_from_rfc3339(&s)
                    .with_context(|| format!("--since {s:?} is not RFC 3339"))?,
                None => (Local::now() - Duration::hours(24)).fixed_offset(),
            };
            let ledger = ledger_with_runs(&state, runs)?;
            let merged = merged
                .map(|p| {
                    let json = std::fs::read_to_string(&p)
                        .with_context(|| format!("reading {}", p.display()))?;
                    parse_merged_prs(&json).with_context(|| format!("in {}", p.display()))
                })
                .transpose()?;
            let now = Local::now().fixed_offset();
            print!("{}", state.digest(&ledger, since, now, merged.as_deref()));
        }
        Cmd::Usage { since, days, runs } => {
            let since = match since {
                Some(s) => DateTime::parse_from_rfc3339(&s)
                    .with_context(|| format!("--since {s:?} is not RFC 3339"))?,
                None => {
                    if days <= 0 {
                        bail!("--days must be positive");
                    }
                    Duration::try_days(days)
                        .and_then(|d| Local::now().checked_sub_signed(d))
                        .context("--days is out of range")?
                        .fixed_offset()
                }
            };
            let ledger = ledger_with_runs(&state, runs)?;
            let now = Local::now().fixed_offset();
            print!("{}", state.usage_summary(&ledger, since, now));
        }
        Cmd::SiteRefresh {
            merged,
            cited,
            prs,
            days,
            not_before,
            dry_run,
        } => {
            if days <= 0 {
                bail!("--days must be positive");
            }
            let mut since = Duration::try_days(days)
                .and_then(|d| Local::now().checked_sub_signed(d))
                .context("--days is out of range")?
                .fixed_offset();
            if let Some(nb) = not_before {
                let nb = DateTime::parse_from_rfc3339(&nb)
                    .with_context(|| format!("--not-before {nb:?} is not RFC 3339"))?;
                since = since.max(nb);
            }
            let merged = parse_merged_files(
                &fs::read_to_string(&merged)
                    .with_context(|| format!("reading {}", merged.display()))?,
            )?;
            let cited: Vec<String> = fs::read_to_string(&cited)
                .with_context(|| format!("reading {}", cited.display()))?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            let json = read_input(&prs)?;
            if json.trim().is_empty() {
                bail!("--prs {prs}: no PR JSON (did the PR fetch fail? an empty list is `[]`)");
            }
            match state.queue_site_refreshes(&merged, &cited, &parse_prs(&json)?, since)? {
                SiteRefresh::QueuePrOpen(url) => {
                    println!("a site refresh queue PR is still open ({url}); nothing queued")
                }
                SiteRefresh::Queued(q) if q.is_empty() => println!("no site refresh to queue"),
                SiteRefresh::Queued(q) => {
                    for (id, pr) in &q {
                        println!("{id} queued: site refresh after {pr}");
                    }
                    if !dry_run {
                        state.save()?;
                    }
                }
            }
        }
        Cmd::Reconcile { prs, dry_run } => {
            let json = read_input(&prs)?;
            let changes = state.reconcile(&parse_prs(&json)?);
            for c in &changes {
                println!("{} → {:?} ({})", c.task, c.to, c.pr);
            }
            if changes.is_empty() {
                println!("nothing to reconcile");
            }
            if !dry_run && !changes.is_empty() {
                let stopped = state.stop_if_until_done_complete();
                state.save()?;
                if stopped {
                    println!("until-done complete; workspace stopped");
                }
            }
        }
        Cmd::Site { out, src, prs } => {
            let prs = match prs {
                Some(src) => {
                    let json = read_input(&src)?;
                    if json.trim().is_empty() {
                        bail!("--prs {src}: no PR JSON (did the PR fetch fail? an empty list is `[]`)");
                    }
                    Some(parse_prs(&json).with_context(|| format!("in --prs {src}"))?)
                }
                None => None,
            };
            let src = match src {
                Some(s) => s,
                // Canonicalize first: the parent of a relative `--state .` is empty.
                None => dir
                    .canonicalize()
                    .with_context(|| format!("resolving {}", dir.display()))?
                    .parent()
                    .context("state directory has no parent")?
                    .join("site"),
            };
            let ledger = state.read_ledger()?;
            let blocks = state.site_blocks_with_prs(&ledger, prs.as_deref());
            minbit::site::write_site(&src, &out, &blocks)?;
            println!("wrote {}", out.display());
        }
        Cmd::Validate => {
            let problems = state.validate();
            if problems.is_empty() {
                println!("state OK ({} tasks)", state.tasks.tasks.len());
            } else {
                for p in &problems {
                    eprintln!("✗ {p}");
                }
                std::process::exit(3);
            }
        }
    }
    Ok(())
}
