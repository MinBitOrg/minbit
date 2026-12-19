//! `minbit site`: write a copy of `site/` with its generated blocks filled from `state/`
//! (site/README.md, *Keeping it in sync*, layer 1; MB-029).
//!
//! Generated parts of `site/index.html` sit between `<!-- minbit:NAME -->` and
//! `<!-- /minbit:NAME -->`. The committed text between the markers is a dated fallback; this
//! module replaces it in a copy and never edits `site/` itself, so generated output is never
//! committed. Every value taken from `state/` is HTML-escaped: task titles and ledger summaries
//! are written by agents and are data, not markup.

use crate::{LedgerEntry, MilestoneStatus, Mode, Outcome, PrInfo, State, Status};
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Base URL for links to repository files; `scripts/check-site.py` checks these resolve.
pub const REPO_FILE: &str = "https://github.com/MinBitOrg/minbit/blob/main/";
const REPO_TREE: &str = "https://github.com/MinBitOrg/minbit/tree/main/";
const PULL_PREFIX: &str = "https://github.com/MinBitOrg/minbit/pull/";

/// How many ledger entries the `runs` block shows, newest first.
pub const LAST_RUNS: usize = 5;

/// Escape text for HTML element content and double-quoted attribute values.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn src_link(path: &str, label: &str) -> String {
    let base = if path.ends_with('/') {
        REPO_TREE
    } else {
        REPO_FILE
    };
    format!(
        r#"<a class="src" href="{base}{}">{}</a>"#,
        esc(path.trim_end_matches('/')),
        esc(label)
    )
}

/// A status as the site shows it: the bracketed design-system word (`[ok]`, `[run]`, `[warn]`,
/// `[review]`, `[todo]`) in its colour; callers follow it with a plain word, never colour alone.
fn st(class: &str) -> String {
    format!(r#"<span class="st {class}">[{class}]</span>"#)
}

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Queued => "queued",
        Status::InProgress => "in progress",
        Status::InReview => "in review",
        Status::Done => "done",
        Status::Blocked => "blocked",
        Status::Cancelled => "cancelled",
    }
}

fn mode_word(m: Mode) -> &'static str {
    match m {
        Mode::AlwaysOn => "always-on",
        Mode::UntilDone => "until-done",
        Mode::Paused => "paused",
        Mode::Stopped => "stopped",
    }
}

/// `(class, word)` for a ledger outcome.
fn outcome_st(o: Outcome) -> (&'static str, &'static str) {
    match o {
        Outcome::PrOpened => ("review", "pr opened"),
        Outcome::Done => ("ok", "done"),
        Outcome::Failed => ("warn", "failed"),
        Outcome::Blocked => ("warn", "blocked"),
        Outcome::Skipped => ("todo", "skipped"),
        Outcome::RateLimited => ("warn", "rate limited"),
    }
}

/// Task counts as `20 done · 2 in review · 14 queued` (fixed order, zero counts left out).
fn counts_text(counts: &[(Status, usize)]) -> String {
    if counts.is_empty() {
        return "no tasks yet".into();
    }
    counts
        .iter()
        .map(|(s, n)| format!("{n} {}", status_word(*s)))
        .collect::<Vec<_>>()
        .join(" · ")
}

const STATUS_ORDER: [Status; 6] = [
    Status::Done,
    Status::InReview,
    Status::InProgress,
    Status::Queued,
    Status::Blocked,
    Status::Cancelled,
];

impl State {
    /// Task counts for one milestone, in [`STATUS_ORDER`], zero counts left out.
    pub fn milestone_counts(&self, milestone: &str) -> Vec<(Status, usize)> {
        STATUS_ORDER
            .iter()
            .map(|s| {
                let n = self
                    .tasks
                    .tasks
                    .iter()
                    .filter(|t| t.milestone.as_deref() == Some(milestone) && t.status == *s)
                    .count();
                (*s, n)
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// The text `minbit status` prints.
    pub fn status_text(&self) -> String {
        let w = &self.workspace;
        let mut out = format!("workspace : {}\n", w.name);
        out.push_str(&format!(
            "mode      : {:?}{}\n",
            w.lifecycle.mode,
            w.lifecycle
                .milestone
                .as_ref()
                .map(|m| format!(" (milestone {m})"))
                .unwrap_or_default()
        ));
        if let Some(r) = &w.lifecycle.reason {
            out.push_str(&format!("reason    : {r}\n"));
        }
        out.push_str(&format!(
            "budget    : {} · heartbeat every {}h · max {} runs/day\n",
            w.budget.plan, w.budget.heartbeat_interval_hours, w.budget.max_runs_per_day
        ));
        let counts: Vec<String> = self
            .summary()
            .iter()
            .map(|(s, n)| format!("{s:?}={n}"))
            .collect();
        out.push_str(&format!("tasks     : {}\n", counts.join(" ")));
        if !w.lifecycle.mode.accepts_work() {
            out.push_str("⚠ not accepting work\n");
        }
        out
    }

    /// The `cli` block: `minbit status` and `minbit next` as they print now. With `prs` (the open
    /// PRs, as for `next --prs`), `next` skips tasks that already have an open agent PR, as a
    /// heartbeat run does, and the sample shows `--prs`; without it, the plain `minbit next`.
    fn site_cli(&self, prs: Option<&[PrInfo]>) -> String {
        let next = if !self.workspace.lifecycle.mode.accepts_work() {
            format!(
                "workspace is {:?}; no work to pick up",
                self.workspace.lifecycle.mode
            )
        } else if self.until_done_complete() {
            "until-done complete; the workspace stops on the next run".to_string()
        } else {
            match self.next_task_with_prs(prs.unwrap_or_default()) {
                Some(t) => format!("{} [{}] p{} — {}", t.id, t.role, t.priority, t.title),
                None => "no ready task in the active milestone".to_string(),
            }
        };
        let cmd = if prs.is_some() {
            "minbit next --prs open-prs.json"
        } else {
            "minbit next"
        };
        format!(
            "<pre><span class=\"c\">$</span> minbit status\n{}<span class=\"c\">$</span> {cmd}\n{}</pre>",
            esc(&self.status_text()),
            esc(&next)
        )
    }

    /// The `status` block: one table body of rows derived from `state/` only.
    fn site_status(&self, ledger: &[LedgerEntry]) -> String {
        let w = &self.workspace;
        let ws = src_link("state/workspace.yaml", "workspace.yaml");
        let row = |part: &str, status: String, detail: String| {
            format!(
                "        <tr><th scope=\"row\">{part}</th><td>{status}</td><td>{detail}</td></tr>\n"
            )
        };
        let mut rows = String::new();

        let mode = w.lifecycle.mode;
        let class = match mode {
            Mode::AlwaysOn | Mode::UntilDone => "run",
            Mode::Paused => "warn",
            Mode::Stopped => "review",
        };
        let mut detail = String::new();
        if let Some(m) = &w.lifecycle.milestone {
            detail.push_str(&format!("Milestone <code>{}</code>. ", esc(m)));
        }
        if let Some(r) = &w.lifecycle.reason {
            detail.push_str(&format!("{}. ", esc(r.trim_end_matches('.'))));
        }
        rows.push_str(&row(
            "lifecycle",
            format!("{} {}", st(class), esc(mode_word(mode))),
            format!("{detail}{ws}"),
        ));

        // Paused and stopped runs still fire; they only log `skipped` (CLAUDE.md section 1).
        let (class, word) = match mode {
            Mode::AlwaysOn | Mode::UntilDone => ("ok", "on"),
            Mode::Paused => ("warn", "paused"),
            Mode::Stopped => ("review", "stopped"),
        };
        let last = latest_run(ledger)
            .map(|e| {
                let (_, o) = outcome_st(e.outcome);
                format!(" Last run {}, {}.", esc(&utc_time(&e.ts)), o)
            })
            .unwrap_or_default();
        rows.push_str(&row(
            "heartbeat",
            format!(
                "{} {word}, every {}h",
                st(class),
                w.budget.heartbeat_interval_hours
            ),
            format!(
                "At most {} runs a day on the <code>{}</code> plan.{last} {} {}",
                w.budget.max_runs_per_day,
                esc(&w.budget.plan),
                ws,
                src_link("state/ledger/", "state/ledger/")
            ),
        ));

        rows.push_str(&row(
            "tasks",
            format!(
                "{} {} open",
                st("run"),
                self.tasks
                    .tasks
                    .iter()
                    .filter(|t| !matches!(t.status, Status::Done | Status::Cancelled))
                    .count()
            ),
            format!(
                "{}. {}",
                esc(&counts_text(&self.summary_in(&STATUS_ORDER))),
                src_link("state/tasks/", "state/tasks/")
            ),
        ));

        let labels = w.guardrails.escalation_labels.len();
        let (st_html, detail) = if w.guardrails.auto_merge {
            (
                format!("{} on", st("ok")),
                format!(
                    "Agent pull requests merge when the required checks pass; the {labels} \
                     <code>needs-human:*</code> labels wait for the maintainer."
                ),
            )
        } else {
            (
                format!("{} off", st("review")),
                "Every pull request waits for the maintainer.".to_string(),
            )
        };
        rows.push_str(&row(
            "auto-merge",
            st_html,
            format!("{detail} {ws} {}", src_link("docs/ci.md", "docs/ci.md")),
        ));

        let (st_html, flag) = if w.guardrails.releases_allowed {
            (format!("{} allowed", st("ok")), "true")
        } else {
            (format!("{} off", st("review")), "false")
        };
        rows.push_str(&row(
            "releases",
            st_html,
            format!("<code>releases_allowed: {flag}</code>. {ws}"),
        ));

        format!("<tbody>\n{rows}      </tbody>")
    }

    /// Counts per status in a given order, zero counts left out.
    fn summary_in(&self, order: &[Status]) -> Vec<(Status, usize)> {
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

    /// The `runs` block: the last [`LAST_RUNS`] ledger entries, newest first.
    fn site_runs(&self, ledger: &[LedgerEntry]) -> String {
        // Newest first by parsed time; entries whose ts does not parse follow, in file order.
        let mut dated: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|e| parse_ts(&e.ts).is_some())
            .collect();
        dated.sort_by_key(|e| std::cmp::Reverse(parse_ts(&e.ts)));
        let undated = ledger.iter().filter(|e| parse_ts(&e.ts).is_none());
        let mut rows = String::new();
        for e in dated.into_iter().chain(undated).take(LAST_RUNS) {
            let (class, word) = outcome_st(e.outcome);
            let task = if self.tasks.tasks.iter().any(|t| t.id == e.task) {
                format!(
                    r#"<a href="{REPO_FILE}state/tasks/{0}.yaml">{0}</a>"#,
                    esc(&e.task)
                )
            } else {
                esc(&e.task)
            };
            let pr =
                e.pr.as_deref()
                    .filter(|u| {
                        u.strip_prefix(PULL_PREFIX)
                            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                    })
                    .map(|u| {
                        format!(
                            r#" <a href="{0}">#{1}</a>"#,
                            esc(u),
                            esc(&u[PULL_PREFIX.len()..])
                        )
                    })
                    .unwrap_or_default();
            rows.push_str(&format!(
                "        <tr><th scope=\"row\">{}</th><td>{} {}</td><td>{task}: {}{pr}</td></tr>\n",
                esc(&utc_time(&e.ts)),
                st(class),
                word,
                esc(&e.summary)
            ));
        }
        if rows.is_empty() {
            rows.push_str(
                "        <tr><th scope=\"row\">none</th><td></td><td>No runs in the ledger yet.</td></tr>\n",
            );
        }
        format!("<tbody>\n{rows}      </tbody>")
    }

    /// The `roadmap` block: every milestone with its status, definition of done and task counts.
    fn site_roadmap(&self) -> String {
        let mut out = String::from("<ol class=\"phases\">\n");
        let src = src_link("state/roadmap.yaml", "roadmap.yaml");
        for (i, m) in self.roadmap.milestones.iter().enumerate() {
            let (class, word) = match m.status {
                MilestoneStatus::Done => ("ok", "done"),
                MilestoneStatus::Active => ("run", "active"),
                MilestoneStatus::Planned => ("todo", "planned"),
                MilestoneStatus::Dropped => ("review", "dropped"),
            };
            // Titles read "Name — what it means"; the name is the heading.
            let (name, rest) = match m.title.split_once(" — ") {
                Some((a, b)) => (a, Some(b)),
                None => (m.title.as_str(), None),
            };
            let mut lead = rest.map(capitalise).unwrap_or_default();
            if !lead.is_empty() && !lead.ends_with('.') {
                lead.push('.');
            }
            if let Some(t) = &m.target {
                let date = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d")
                    .map(|d| d.format("%-d %b %Y").to_string())
                    .unwrap_or_else(|_| t.clone());
                lead.push_str(&format!(" Target {date}."));
            }
            out.push_str(&format!(
                "        <li><span class=\"n\">{}</span><div><h3>{} {} {}</h3>\n",
                i + 1,
                esc(name),
                st(class),
                word
            ));
            if !lead.trim().is_empty() {
                out.push_str(&format!("          <p>{}</p>\n", esc(lead.trim())));
            }
            if !m.definition_of_done.is_empty() {
                let items: Vec<String> = m
                    .definition_of_done
                    .iter()
                    .map(|d| format!("<br>– {}", esc(d)))
                    .collect();
                out.push_str(&format!("          <p>Done when:{}</p>\n", items.concat()));
            }
            out.push_str(&format!(
                "          <p>Tasks: {}.</p>\n",
                esc(&counts_text(&self.milestone_counts(&m.id)))
            ));
            out.push_str(&format!(
                "          <p class=\"srcs\">{src} {}</p></div></li>\n",
                src_link("state/tasks/", "state/tasks/")
            ));
        }
        out.push_str("      </ol>");
        out
    }

    /// The task the tasks picture lights: the first task in progress, else the first in review
    /// (its pull request is open), else the latest done (by the ledger, else the highest id).
    fn lit_task(&self, ledger: &[LedgerEntry]) -> Option<&crate::Task> {
        let mut tasks: Vec<&crate::Task> = self.tasks.tasks.iter().collect();
        tasks.sort_by(|a, b| id_order(&a.id, &b.id));
        for s in [Status::InProgress, Status::InReview] {
            if let Some(t) = tasks.iter().find(|t| t.status == s) {
                return Some(t);
            }
        }
        // Newest first; of runs with the same time, the later-recorded one first.
        let mut dated: Vec<(usize, &LedgerEntry)> = ledger
            .iter()
            .enumerate()
            .filter(|(_, e)| parse_ts(&e.ts).is_some())
            .collect();
        dated.sort_by_key(|(i, e)| std::cmp::Reverse((parse_ts(&e.ts), *i)));
        dated
            .iter()
            .map(|(_, e)| e)
            .find_map(|e| {
                tasks
                    .iter()
                    .find(|t| t.id == e.task && t.status == Status::Done)
            })
            .or_else(|| tasks.iter().rev().find(|t| t.status == Status::Done))
            .copied()
    }

    /// The `tasks-art` block: one square per task, grouped by milestone in roadmap order (tasks
    /// of other or no milestones last). Done tasks are `ink`, the rest dashed outlines, and the
    /// single `bit` square is [`State::lit_task`]. Cancelled tasks are left out.
    fn site_tasks_art(&self, ledger: &[LedgerEntry]) -> String {
        let lit = self.lit_task(ledger).map(|t| t.id.clone());
        let mut names: Vec<Option<&str>> = self
            .roadmap
            .milestones
            .iter()
            .map(|m| Some(m.id.as_str()))
            .collect();
        let mut sorted: Vec<&crate::Task> = self
            .tasks
            .tasks
            .iter()
            .filter(|t| t.status != Status::Cancelled)
            .collect();
        sorted.sort_by(|a, b| id_order(&a.id, &b.id));
        for t in &sorted {
            let m = t.milestone.as_deref();
            if !names.contains(&m) {
                names.push(m);
            }
        }
        let mut groups = Vec::new();
        let mut lines = Vec::new();
        for name in names {
            let in_group: Vec<&&crate::Task> = sorted
                .iter()
                .filter(|t| t.milestone.as_deref() == name)
                .collect();
            if in_group.is_empty() {
                continue;
            }
            let is_lit = |t: &&&crate::Task| lit.as_deref() == Some(t.id.as_str());
            let done = in_group
                .iter()
                .filter(|t| t.status == Status::Done && !is_lit(t));
            let bit = in_group.iter().filter(|t| is_lit(t));
            let rest = in_group
                .iter()
                .filter(|t| t.status != Status::Done && !is_lit(t));
            let pieces: Vec<Piece> = done
                .chain(bit)
                .chain(rest)
                .map(|t| Piece {
                    class: if is_lit(t) {
                        "a-bit"
                    } else if t.status == Status::Done {
                        "a-ink"
                    } else {
                        "a-ghost"
                    },
                    title: format!("{} {}", t.id, status_word(t.status)),
                })
                .collect();
            let label = name.unwrap_or("no milestone");
            let counts: Vec<(Status, usize)> = STATUS_ORDER
                .iter()
                .map(|s| (*s, in_group.iter().filter(|t| t.status == *s).count()))
                .filter(|(_, n)| *n > 0)
                .collect();
            lines.push(format!(
                "{label}: {} {}, {}.",
                in_group.len(),
                if in_group.len() == 1 { "task" } else { "tasks" },
                counts_text(&counts)
            ));
            groups.push((label.to_string(), pieces));
        }
        let bit_text = match self.lit_task(ledger) {
            Some(t) if t.status == Status::Done => format!("{}, the latest task done", t.id),
            Some(t) => format!("{}, {}", t.id, status_word(t.status)),
            None => "none: no task is in progress or done".to_string(),
        };
        let desc = if groups.is_empty() {
            "No tasks yet, apart from cancelled ones.".to_string()
        } else {
            format!(
                "One square per task (cancelled ones left out), {ART_COLS} to a row, one band per milestone in roadmap order. {} \
                 Filled squares are done; dashed outlines are not done yet. The lit square is {bit_text}.",
                lines.join(" ")
            )
        };
        art_figure(
            "tt",
            "Tasks by milestone: one square per task, one lit",
            &desc,
            &groups,
            &format!(
                "Every task except cancelled ones, grouped by milestone. Ink: done. Dashed: not done yet. The lit bit: {}. {}",
                esc(&bit_text),
                src_link("state/tasks/", "state/tasks/")
            ),
        )
    }

    /// The `runs-art` block: one `ink` square per run (the last [`ART_RUNS`] dated ledger
    /// entries, oldest first), each titled with its status word; the latest run is the bit.
    fn site_runs_art(&self, ledger: &[LedgerEntry]) -> String {
        // Oldest first, the reverse of the runs block: entries whose ts does not parse come first
        // (the runs block lists them last), then by time, ties in ledger order (stable sort).
        let mut all: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|e| parse_ts(&e.ts).is_none())
            .rev()
            .collect();
        let mut dated: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|e| parse_ts(&e.ts).is_some())
            .collect();
        dated.sort_by_key(|e| parse_ts(&e.ts));
        all.extend(dated);
        let total = all.len();
        let shown = &all[total.saturating_sub(ART_RUNS)..];
        let pieces: Vec<Piece> = shown
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let (class, word) = outcome_st(e.outcome);
                Piece {
                    class: if i + 1 == shown.len() {
                        "a-bit"
                    } else {
                        "a-ink"
                    },
                    title: format!("[{class}] {word}, {}, {}", utc_time(&e.ts), e.task),
                }
            })
            .collect();
        let desc = match shown.last() {
            None => "No runs in the ledger yet.".to_string(),
            Some(last) => {
                let mut by_word: BTreeMap<&str, usize> = BTreeMap::new();
                for e in shown {
                    *by_word.entry(outcome_st(e.outcome).1).or_default() += 1;
                }
                let words: Vec<String> = by_word.iter().map(|(w, n)| format!("{n} {w}")).collect();
                let which = if shown.len() == total {
                    format!(
                        "All {total} {} in the ledger",
                        if total == 1 { "run" } else { "runs" }
                    )
                } else {
                    format!("The last {} of {total} runs in the ledger", shown.len())
                };
                format!(
                    "{which}, oldest first, {ART_COLS} to a row: {}. Each square is titled with its \
                     outcome. The lit square is the latest run: {}, {}, task {}.",
                    words.join(", "),
                    outcome_st(last.outcome).1,
                    utc_time(&last.ts),
                    last.task
                )
            }
        };
        let groups = if pieces.is_empty() {
            Vec::new()
        } else {
            vec![("runs".to_string(), pieces)]
        };
        art_figure(
            "rt",
            "The run ledger: one square per run, the latest lit",
            &desc,
            &groups,
            &format!(
                "One square per run, oldest first. The lit bit is the latest run. {}",
                src_link("state/ledger/", "state/ledger/")
            ),
        )
    }

    /// Every generated block, by marker name, with no PR list (the `cli` sample runs plain
    /// `minbit next`).
    pub fn site_blocks(&self, ledger: &[LedgerEntry]) -> BTreeMap<&'static str, String> {
        self.site_blocks_with_prs(ledger, None)
    }

    /// Like [`State::site_blocks`]; with `prs`, the `cli` sample's `next` skips tasks that
    /// already have an open agent PR.
    pub fn site_blocks_with_prs(
        &self,
        ledger: &[LedgerEntry],
        prs: Option<&[PrInfo]>,
    ) -> BTreeMap<&'static str, String> {
        BTreeMap::from([
            ("cli", self.site_cli(prs)),
            ("status", self.site_status(ledger)),
            ("runs", self.site_runs(ledger)),
            ("roadmap", self.site_roadmap()),
            ("tasks-art", self.site_tasks_art(ledger)),
            ("runs-art", self.site_runs_art(ledger)),
        ])
    }
}

/// Squares per row in the progress pictures.
pub const ART_COLS: usize = 12;
/// How many runs the runs picture shows, newest last.
pub const ART_RUNS: usize = 48;

/// One square of a progress picture: its class (`a-ink`, `a-ghost` or `a-bit`) and tooltip.
struct Piece {
    class: &'static str,
    title: String,
}

/// A block-art `<figure>`: 2 x 2 squares on the mark's grid, one unit apart, [`ART_COLS`] to a
/// row; each group starts a new row, one extra unit below the last. Pieces are placed in order
/// as the figure scrolls into view (`--i`). `title`, `desc` and piece titles are escaped here;
/// `caption` is HTML.
fn art_figure(
    id: &str,
    title: &str,
    desc: &str,
    groups: &[(String, Vec<Piece>)],
    caption: &str,
) -> String {
    let mut body = String::new();
    let mut y = 0usize;
    let mut i = 0usize;
    for (g, (name, pieces)) in groups.iter().enumerate() {
        if g > 0 {
            y += 2;
        }
        body.push_str(&format!("        <g><title>{}</title>", esc(name)));
        for (k, p) in pieces.iter().enumerate() {
            let (row, col) = (k / ART_COLS, k % ART_COLS);
            i += 1;
            body.push_str(&format!(
                r#"<rect class="{} p" style="--i:{i}" x="{}" y="{}" width="2" height="2"><title>{}</title></rect>"#,
                p.class,
                col * 3,
                y + row * 3,
                esc(&p.title)
            ));
        }
        body.push_str("</g>\n");
        y += pieces.len().div_ceil(ART_COLS) * 3 - 1;
    }
    let height = y.max(2);
    let width = ART_COLS * 3 - 1;
    format!(
        "<figure class=\"art\">\n      <svg class=\"grow\" viewBox=\"-0.2 -0.2 {}.4 {}.4\" role=\"img\" aria-labelledby=\"{id}-t {id}-d\">\n        \
         <title id=\"{id}-t\">{}</title>\n        <desc id=\"{id}-d\">{}</desc>\n{body}      </svg>\n      \
         <figcaption>{caption}</figcaption>\n    </figure>",
        width,
        height,
        esc(title),
        esc(desc)
    )
}

/// Task ids in numeric order where they share a prefix (`MB-999` before `MB-1000`): shorter
/// first, then by text.
fn id_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn parse_ts(ts: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// `2026-12-07 14:21 UTC`, or the raw text if it does not parse.
fn utc_time(ts: &str) -> String {
    parse_ts(ts)
        .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| ts.to_string())
}

fn latest_run(ledger: &[LedgerEntry]) -> Option<&LedgerEntry> {
    ledger
        .iter()
        .filter(|e| parse_ts(&e.ts).is_some())
        .max_by_key(|e| parse_ts(&e.ts))
}

const OPEN: &str = "<!-- minbit:";
const CLOSE: &str = "<!-- /minbit:";
const END: &str = " -->";

/// Replace the text between each `<!-- minbit:NAME -->` / `<!-- /minbit:NAME -->` pair with
/// `blocks[NAME]`, keeping the markers. Fails on a marker without a block, a block without a
/// marker, a block marked twice, or an unclosed or mismatched marker: a typo must not silently
/// leave stale text on the public page.
pub fn fill(html: &str, blocks: &BTreeMap<&str, String>) -> Result<String> {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut seen: Vec<String> = Vec::new();
    while let Some(i) = rest.find(OPEN) {
        if let Some(c) = rest.find(CLOSE) {
            if c < i {
                bail!(
                    "closing marker before any opening marker near {:?}",
                    rest[c..].chars().take(40).collect::<String>()
                );
            }
        }
        let after = &rest[i + OPEN.len()..];
        let len = after
            .find(END)
            .context("unterminated <!-- minbit:… marker")?;
        let name = &after[..len];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            bail!("bad block name {name:?}");
        }
        let block = blocks.get(name).with_context(|| {
            format!("site has a marker for block {name:?} that minbit site does not generate")
        })?;
        if seen.iter().any(|s| s == name) {
            bail!("block {name:?} is marked twice");
        }
        let open_end = i + OPEN.len() + len + END.len();
        let close = format!("{CLOSE}{name}{END}");
        let body = &rest[open_end..];
        let c = body
            .find(&close)
            .with_context(|| format!("block {name:?} has no closing marker"))?;
        if body[..c].contains(OPEN) {
            bail!("block {name:?} contains another opening marker");
        }
        if body[..c].contains(CLOSE) {
            bail!("block {name:?} contains a closing marker for another block");
        }
        out.push_str(&rest[..open_end]);
        out.push('\n');
        // Indent the block's first line like the opening marker's line.
        let line_start = rest[..i].rfind('\n').map(|n| n + 1).unwrap_or(0);
        let open_indent = &rest[line_start..i];
        if open_indent.chars().all(|ch| ch == ' ' || ch == '\t') {
            out.push_str(open_indent);
        }
        out.push_str(block);
        out.push('\n');
        // Keep the closing marker's own line indentation.
        let indent_start = body[..c].rfind('\n').map(|n| n + 1).unwrap_or(c);
        let indent = &body[indent_start..c];
        if indent.chars().all(|ch| ch == ' ' || ch == '\t') {
            out.push_str(indent);
        }
        out.push_str(&close);
        rest = &body[c + close.len()..];
        seen.push(name.to_string());
    }
    if rest.contains(CLOSE) {
        bail!("closing marker without an opening marker");
    }
    out.push_str(rest);
    for name in blocks.keys() {
        if !seen.iter().any(|s| s == name) {
            bail!("site/index.html has no marker for block {name:?}");
        }
    }
    Ok(out)
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("creating {}", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("reading {}", src.display()))? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &to)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        } else {
            bail!(
                "{}: not a regular file or directory (symlinks are not copied)",
                entry.path().display()
            );
        }
    }
    Ok(())
}

/// Copy `src` (the `site/` directory) to `out` and fill the generated blocks of
/// `out/index.html`. `out` must be new or empty and must not lie inside `src`; `src` is never
/// changed.
///
/// The copy is built in a staging directory next to `out` and the filled `index.html` is taken
/// from that copy, so the output is one consistent snapshot of `src`. Only a complete build is
/// renamed onto `out`: a failure or interruption leaves `out` untouched (a crash may leave a
/// hidden `.NAME.minbit-site-*` directory beside it), and of two concurrent builds to the same
/// `out`, the second rename fails instead of mixing files.
pub fn write_site(src: &Path, out: &Path, blocks: &BTreeMap<&str, String>) -> Result<()> {
    let src_abs = src
        .canonicalize()
        .with_context(|| format!("resolving {}", src.display()))?;
    let name = out
        .file_name()
        .with_context(|| format!("{}: output needs a directory name", out.display()))?
        .to_string_lossy()
        .into_owned();
    let parent = match out.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => Path::new(".").to_path_buf(),
    };
    if out.exists() {
        let empty = out.is_dir()
            && fs::read_dir(out)
                .with_context(|| format!("reading {}", out.display()))?
                .next()
                .is_none();
        if !empty {
            bail!("{} exists and is not an empty directory", out.display());
        }
    }
    // Inside-src check before anything is created (create_dir_all would otherwise write into src).
    let existing = parent
        .ancestors()
        .find(|a| a.as_os_str().is_empty() || a.exists())
        .filter(|a| !a.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // `..` after a missing component would resolve only once create_dir_all ran.
    if out
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        bail!("output {} must not contain `..`", out.display());
    }
    if existing.canonicalize()?.starts_with(&src_abs)
        || (out.exists() && out.canonicalize()?.starts_with(&src_abs))
    {
        bail!("output {} lies inside {}", out.display(), src.display());
    }
    fs::create_dir_all(&parent).with_context(|| format!("creating {}", parent.display()))?;
    if parent.canonicalize()?.starts_with(&src_abs) {
        bail!("output {} lies inside {}", out.display(), src.display());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let staging = parent.join(format!(
        ".{name}.minbit-site-{}-{stamp}",
        std::process::id()
    ));
    let build = || -> Result<()> {
        copy_dir(src, &staging)?;
        let index = staging.join("index.html");
        let html = fs::read_to_string(&index)
            .with_context(|| format!("reading {}", src.join("index.html").display()))?;
        let filled = fill(&html, blocks)
            .with_context(|| format!("filling {}", src.join("index.html").display()))?;
        crate::write_atomic(&index, filled.as_bytes())?;
        // rename(2) replaces an empty directory and fails on a non-empty one.
        fs::rename(&staging, out).with_context(|| {
            format!(
                "publishing to {} (did another build write it first?)",
                out.display()
            )
        })
    };
    let result = build();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (tempfile::TempDir, State) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("state");
        fs::create_dir_all(dir.join("tasks")).unwrap();
        fs::write(
            dir.join("workspace.yaml"),
            r#"version: 1
name: test
lifecycle: { mode: until-done, milestone: m1, reason: "go <now>", updated_at: "2026-11-15T18:30:00+01:00" }
budget: { plan: p, heartbeat_interval_hours: 2, max_runs_per_day: 8 }
guardrails: { auto_merge: true, releases_allowed: false, escalation_labels: ["needs-human:schema"] }
"#,
        )
        .unwrap();
        for (id, status, ms) in [
            ("MB-001", "done", "m1"),
            ("MB-002", "queued", "m1"),
            ("MB-003", "in_review", "m1"),
            ("MB-004", "queued", "m2"),
        ] {
            fs::write(
                dir.join("tasks").join(format!("{id}.yaml")),
                format!("{{ id: {id}, title: \"t <b>{id}</b>\", role: builder, status: {status}, priority: 2, milestone: {ms} }}\n"),
            )
            .unwrap();
        }
        fs::write(
            dir.join("roadmap.yaml"),
            r#"milestones:
- { id: m1, project: p1, title: "First — do the <first> thing", status: active, target: "2026-12-14", definition_of_done: ["a & b", "c"] }
- { id: m2, project: p1, title: Second, status: planned }
"#,
        )
        .unwrap();
        let state = State::load(&dir).unwrap();
        (tmp, state)
    }

    fn entry(ts: &str, task: &str, summary: &str, pr: Option<&str>) -> LedgerEntry {
        LedgerEntry {
            ts: ts.into(),
            task: task.into(),
            session: None,
            outcome: Outcome::PrOpened,
            summary: summary.into(),
            pr: pr.map(Into::into),
            model: None,
            usage_estimate: None,
        }
    }

    fn blocks(names: &[&'static str]) -> BTreeMap<&'static str, String> {
        names.iter().map(|n| (*n, format!("NEW {n}"))).collect()
    }

    #[test]
    fn fill_replaces_between_markers_and_keeps_the_rest() {
        let html = "a\n  <!-- minbit:x -->\n  old\n  <!-- /minbit:x -->\nb <!-- minbit:y -->old<!-- /minbit:y --> c\n";
        let out = fill(html, &blocks(&["x", "y"])).unwrap();
        assert_eq!(
            out,
            "a\n  <!-- minbit:x -->\n  NEW x\n  <!-- /minbit:x -->\nb <!-- minbit:y -->\nNEW y\n<!-- /minbit:y --> c\n"
        );
    }

    #[test]
    fn fill_fails_closed_on_marker_mistakes() {
        let b = blocks(&["x"]);
        for bad in [
            "no markers at all",
            "<!-- minbit:x -->open only",
            "<!-- minbit:x --><!-- /minbit:x --><!-- minbit:x --><!-- /minbit:x -->",
            "<!-- minbit:x --><!-- /minbit:x --><!-- minbit:z --><!-- /minbit:z -->",
            "<!-- /minbit:x --><!-- minbit:x --><!-- /minbit:x -->",
            "<!-- minbit:x --><!-- /minbit:x --> stray <!-- /minbit:x -->",
            "<!-- minbit:x --> <!-- minbit:x --><!-- /minbit:x -->",
            "<!-- minbit:x",
            "<!-- /minbit:x -->🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀<!-- minbit:x --><!-- /minbit:x -->",
            "<!-- minbit:x --> <!-- /minbit:y --> <!-- /minbit:x -->",
        ] {
            assert!(fill(bad, &b).is_err(), "should fail: {bad:?}");
        }
    }

    #[test]
    fn blocks_escape_state_text_and_link_only_repo_prs() {
        let (_t, s) = state();
        let ledger = vec![
            entry(
                "2026-12-07T15:00:00+01:00",
                "MB-001",
                "<script>x</script>",
                Some("https://github.com/MinBitOrg/minbit/pull/7"),
            ),
            entry(
                "2026-12-07T13:00:00Z",
                "integrator",
                "older",
                Some("javascript:alert(1)"),
            ),
            entry("not a time", "MB-002", "bad ts", None),
            entry("also bad", "MB-003", "bad ts 2", None),
            entry(
                "2026-12-07T12:00:00Z",
                "MB-003",
                "off-site",
                Some("https://example.com/MinBitOrg/minbit/pull/9"),
            ),
            entry(
                "2026-12-07T11:00:00Z",
                "MB-003",
                "other repo",
                Some("https://github.com/MinBitOrg/other/pull/9"),
            ),
        ];
        let b = s.site_blocks(&ledger);
        let all: String = b.values().cloned().collect();
        assert!(!all.contains("<script>"), "{all}");
        assert!(!all.contains("<b>"), "{all}");
        assert!(!all.contains("javascript:"), "{all}");
        assert!(!all.contains("example.com"), "{all}");
        assert!(!all.contains("MinBitOrg/other"), "{all}");
        assert!(all.contains("&lt;script&gt;x&lt;/script&gt;"));
        assert!(b["status"].contains("go &lt;now&gt;"));

        let runs = &b["runs"];
        assert!(runs.contains(r#"<a href="https://github.com/MinBitOrg/minbit/pull/7">#7</a>"#));
        assert!(runs.contains("state/tasks/MB-001.yaml"));
        // newest first; ts is shown in UTC; unparsable ts sorts last
        let first = runs.find("2026-12-07 14:00 UTC").unwrap();
        let second = runs.find("2026-12-07 13:00 UTC").unwrap();
        assert!(runs.matches("<tr>").count() == LAST_RUNS, "{runs}");
        assert!(!runs.contains("No runs in the ledger yet"), "{runs}");
        assert!(first < second, "{runs}");
        assert!(b["status"].contains("Last run 2026-12-07 14:00 UTC"));

        let roadmap = &b["roadmap"];
        assert!(roadmap.contains("<h3>First <span class=\"st run\">[run]</span> active</h3>"));
        assert!(roadmap.contains("Do the &lt;first&gt; thing. Target 14 Dec 2026."));
        assert!(roadmap.contains("<br>– a &amp; b<br>– c</p>"));
        assert!(roadmap.contains("Tasks: 1 done · 1 in review · 1 queued."));
        assert!(roadmap.contains("<h3>Second <span class=\"st todo\">[todo]</span> planned</h3>"));
        assert!(roadmap.contains("Tasks: 1 queued."));

        assert!(b["cli"]
            .starts_with("<pre><span class=\"c\">$</span> minbit status\nworkspace : test\n"));
        assert!(b["cli"]
            .contains("minbit next\nMB-002 [builder] p2 — t &lt;b&gt;MB-002&lt;/b&gt;</pre>"));
    }

    #[test]
    fn cli_next_skips_tasks_with_an_open_pr_when_given_prs() {
        let (_t, s) = state();
        let prs = crate::parse_prs(
            r#"[{"html_url":"https://github.com/MinBitOrg/minbit/pull/9","state":"open",
                 "head":{"ref":"agent/MB-002-x","repo":{"full_name":"MinBitOrg/minbit"}}}]"#,
        )
        .unwrap();
        let cli = &s.site_blocks_with_prs(&[], Some(&prs))["cli"];
        assert!(cli.contains("minbit next --prs open-prs.json\n"), "{cli}");
        assert!(!cli.contains("MB-002"), "{cli}");
        assert!(
            cli.contains("no ready task in the active milestone</pre>"),
            "{cli}"
        );

        // An empty list still shows --prs and picks the queued task.
        let cli = &s.site_blocks_with_prs(&[], Some(&[]))["cli"];
        assert!(
            cli.contains("minbit next --prs open-prs.json\nMB-002 "),
            "{cli}"
        );
    }

    #[test]
    fn runs_with_bad_timestamps_keep_file_order_after_dated_ones() {
        let (_t, s) = state();
        let ledger = vec![
            entry("bad one", "MB-001", "first in file", None),
            entry("bad two", "MB-001", "second in file", None),
            entry("2026-12-07T10:00:00Z", "MB-001", "dated", None),
        ];
        let runs = &s.site_blocks(&ledger)["runs"];
        let d = runs.find("dated").unwrap();
        let f = runs.find("first in file").unwrap();
        let g = runs.find("second in file").unwrap();
        assert!(d < f && f < g, "{runs}");
    }

    #[test]
    fn paused_heartbeat_still_fires() {
        let (_t, mut s) = state();
        s.workspace.lifecycle.mode = Mode::Paused;
        let status = &s.site_blocks(&[])["status"];
        assert!(
            status.contains("[warn]</span> paused, every 2h"),
            "{status}"
        );
    }

    /// The title of the one lit square.
    fn lit(html: &str) -> &str {
        assert_eq!(count(html, "a-bit"), 1, "{html}");
        let at = html.find("class=\"a-bit p\"").unwrap();
        let t = &html[at..];
        let start = t.find("<title>").unwrap() + "<title>".len();
        &t[start..start + t[start..].find("</title>").unwrap()]
    }

    /// Pieces of one class in a picture.
    fn count(html: &str, class: &str) -> usize {
        html.matches(&format!("class=\"{class} p\"")).count()
    }

    #[test]
    fn tasks_art_groups_by_milestone_and_lights_one_task() {
        let (_t, mut s) = state();
        s.tasks.tasks.push(crate::Task {
            id: "MB-005".into(),
            status: Status::Cancelled,
            ..s.tasks.tasks[0].clone()
        });
        s.tasks.tasks.push(crate::Task {
            id: "MB-<6>".into(),
            milestone: Some("x<y>".into()),
            status: Status::Queued,
            ..s.tasks.tasks[0].clone()
        });
        let art = &s.site_blocks(&[])["tasks-art"];
        // MB-003 is in review and nothing is in progress: it is the one bit
        assert_eq!(count(art, "a-bit"), 1, "{art}");
        assert!(art.contains(r#"<rect class="a-bit p" style="--i:2" x="3" y="0" width="2" height="2"><title>MB-003 in review</title>"#), "{art}");
        assert_eq!(count(art, "a-ink"), 1, "{art}");
        assert_eq!(count(art, "a-ghost"), 3, "{art}"); // MB-002, MB-004, MB-<6>; cancelled left out
        assert!(!art.contains("MB-005"), "{art}");
        // roadmap order, then unknown milestones; a new band starts two units lower
        let (m1, m2, x) = (
            art.find("<g><title>m1</title>").unwrap(),
            art.find("<g><title>m2</title>").unwrap(),
            art.find("<g><title>x&lt;y&gt;</title>").unwrap(),
        );
        assert!(m1 < m2 && m2 < x, "{art}");
        assert!(
            art.contains(r#"x="0" y="4" width="2" height="2"><title>MB-004 queued"#),
            "{art}"
        );
        assert!(art.contains("MB-&lt;6&gt; queued"), "{art}");
        assert!(!art.contains("<6>") && !art.contains("x<y>"), "{art}");
        assert!(
            art.contains("m1: 3 tasks, 1 done · 1 in review · 1 queued."),
            "{art}"
        );
        assert!(
            art.contains("The lit square is MB-003, in review."),
            "{art}"
        );
        assert!(
            art.contains(r#"<svg class="grow" viewBox="-0.2 -0.2 35.4 10.4" role="img""#),
            "{art}"
        );

        // in progress wins over in review
        s.tasks.tasks[1].status = Status::InProgress;
        let art = &s.site_blocks(&[])["tasks-art"];
        assert_eq!(lit(art), "MB-002 in progress");
    }

    #[test]
    fn tasks_art_lights_the_latest_done_when_nothing_is_open() {
        let (_t, mut s) = state();
        for t in &mut s.tasks.tasks {
            t.status = Status::Done;
        }
        let ledger = vec![
            entry("2026-12-07T10:00:00Z", "MB-002", "a", None),
            entry("2026-12-07T09:00:00Z", "MB-004", "b", None),
        ];
        let art = &s.site_blocks(&ledger)["tasks-art"];
        assert_eq!(lit(art), "MB-002 done");
        assert_eq!(count(art, "a-ghost"), 0, "{art}");
        // the latest done task is placed last among the done ones
        assert!(
            art.contains(r#"x="6" y="0" width="2" height="2"><title>MB-002 done"#),
            "{art}"
        );
        assert!(
            art.contains("The lit square is MB-002, the latest task done."),
            "{art}"
        );
        // without a ledger: the highest id
        let art = &s.site_blocks(&[])["tasks-art"];
        assert!(
            art.contains("The lit square is MB-004, the latest task done."),
            "{art}"
        );
        assert_eq!(lit(art), "MB-004 done");
        // a tie in time: the later-recorded run wins
        let tie = vec![
            entry("2026-12-07T10:00:00Z", "MB-002", "a", None),
            entry("2026-12-07T10:00:00Z", "MB-001", "b", None),
        ];
        assert_eq!(lit(&s.site_blocks(&tie)["tasks-art"]), "MB-001 done");
        // numeric order: MB-1000 sorts after MB-999
        for id in ["MB-1000", "MB-999"] {
            let t = crate::Task {
                id: id.into(),
                ..s.tasks.tasks[0].clone()
            };
            s.tasks.tasks.push(t);
        }
        assert_eq!(lit(&s.site_blocks(&[])["tasks-art"]), "MB-1000 done");
    }

    #[test]
    fn runs_art_shows_the_last_runs_oldest_first_with_the_latest_lit() {
        let (_t, s) = state();
        let mut ledger: Vec<LedgerEntry> = (0..ART_RUNS + 3)
            .map(|i| {
                entry(
                    &format!("2026-12-{:02}T{:02}:00:00Z", 1 + i / 24, i % 24),
                    "t<x>",
                    "s",
                    None,
                )
            })
            .collect();
        ledger.reverse(); // file order must not matter
        ledger.push(entry("bad ts", "MB-001", "s", None));
        let art = &s.site_blocks(&ledger)["runs-art"];
        assert_eq!(count(art, "a-ink") + count(art, "a-bit"), ART_RUNS, "{art}");
        assert_eq!(count(art, "a-bit"), 1, "{art}");
        let last = ART_RUNS + 2;
        let latest = format!("2026-12-{:02} {:02}:00 UTC", 1 + last / 24, last % 24);
        assert!(
            art.contains(&format!(
                r#"<rect class="a-bit p" style="--i:{ART_RUNS}" x="{}" y="{}""#,
                (ART_RUNS - 1) % ART_COLS * 3,
                (ART_RUNS - 1) / ART_COLS * 3
            )),
            "{art}"
        );
        assert!(
            art.contains(&format!(
                "<title>[review] pr opened, {latest}, t&lt;x&gt;</title></rect></g>"
            )),
            "{art}"
        );
        assert!(
            art.contains(&format!(
                "The last {ART_RUNS} of {} runs in the ledger",
                ART_RUNS + 4
            )),
            "{art}"
        );
        assert!(
            !art.contains("2026-12-01 00:00 UTC"),
            "oldest three are cut: {art}"
        );
        assert!(!art.contains("t<x>"), "{art}");
        assert!(
            !art.contains(", MB-001<"),
            "the undated run counts as oldest: {art}"
        );
        // a short ledger keeps an undated run, first
        let short = vec![
            entry("2026-12-07T10:00:00Z", "a", "s", None),
            entry("bad ts", "b", "s", None),
        ];
        let art = &s.site_blocks(&short)["runs-art"];
        assert!(art.contains("All 2 runs in the ledger"), "{art}");
        assert!(lit(art).ends_with(", a"), "{art}");
    }

    #[test]
    fn empty_pictures_say_so_and_light_nothing() {
        let (_t, mut s) = state();
        s.tasks.tasks.clear();
        let b = s.site_blocks(&[]);
        for name in ["tasks-art", "runs-art"] {
            assert_eq!(count(&b[name], "a-bit"), 0, "{}", b[name]);
            assert!(b[name].contains("<desc id="), "{}", b[name]);
        }
        assert!(b["runs-art"].contains("No runs in the ledger yet."));
        assert!(b["tasks-art"].contains("No tasks yet, apart from cancelled ones."));
    }

    #[test]
    fn real_site_has_a_marker_for_every_block() {
        let (_t, s) = state();
        let html =
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../site/index.html"))
                .unwrap();
        let out = fill(&html, &s.site_blocks(&[])).unwrap();
        assert!(out.contains("aria-labelledby=\"tt-t tt-d\""));
        assert!(out.contains("aria-labelledby=\"rt-t rt-d\""));
    }

    #[test]
    fn no_runs_gives_a_placeholder_row() {
        let (_t, s) = state();
        assert!(s.site_blocks(&[])["runs"].contains("No runs in the ledger yet."));
    }

    #[test]
    fn write_site_copies_and_fills_without_touching_src() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("site");
        fs::create_dir_all(src.join("assets")).unwrap();
        let html = "<p><!-- minbit:x -->old<!-- /minbit:x --></p>";
        fs::write(src.join("index.html"), html).unwrap();
        fs::write(src.join("assets/a.css"), "body{}").unwrap();
        let out = tmp.path().join("out");
        write_site(&src, &out, &blocks(&["x"])).unwrap();
        assert_eq!(
            fs::read_to_string(out.join("index.html")).unwrap(),
            "<p><!-- minbit:x -->\nNEW x\n<!-- /minbit:x --></p>"
        );
        assert_eq!(
            fs::read_to_string(out.join("assets/a.css")).unwrap(),
            "body{}"
        );
        assert_eq!(fs::read_to_string(src.join("index.html")).unwrap(), html);

        // non-empty output, output inside src, and a fill error are refused
        assert!(write_site(&src, &out, &blocks(&["x"])).is_err());
        assert!(write_site(&src, &src.join("gen"), &blocks(&["x"])).is_err());
        assert!(!src.join("gen").exists());
        let sneaky = tmp
            .path()
            .join("missing")
            .join("..")
            .join("site")
            .join("gen");
        assert!(write_site(&src, &sneaky, &blocks(&["x"])).is_err());
        assert!(!src.join("gen").exists());
        let out2 = tmp.path().join("out2");
        assert!(write_site(&src, &out2, &blocks(&["y"])).is_err());
        assert!(!out2.exists());
        // an existing empty output directory is filled; no staging directory is left behind
        let out3 = tmp.path().join("out3");
        fs::create_dir(&out3).unwrap();
        write_site(&src, &out3, &blocks(&["x"])).unwrap();
        assert!(out3.join("assets/a.css").exists());
        let leftovers: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("minbit-site"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
