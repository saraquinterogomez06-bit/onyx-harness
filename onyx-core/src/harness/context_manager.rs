use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};

#[derive(Default, Serialize)]
pub struct Turn {
    pub goal: String,
    pub reads: Vec<(String, String)>,
    pub answer: String,
    pub modified: BTreeMap<String, String>,
}

pub struct ContextBudget {
    window: usize,
    recent: VecDeque<Turn>,
    summaries: VecDeque<String>,
    modified: BTreeMap<String, String>,
}

pub fn tokens(text: &str) -> usize {
    // Estimate for mixed source and Spanish prose. Billing uses provider counters.
    text.len().div_ceil(3)
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self::new(32768)
    }
}

impl ContextBudget {
    pub fn latest_edit(&self) -> Option<&Turn> {
        self.recent.iter().rev().find(|t| !t.modified.is_empty())
    }

    pub fn lesson(&self) -> Option<String> {
        let turn = self.recent.back()?;
        let files = turn.modified.keys().cloned().collect::<Vec<_>>().join(", ");
        let steps = turn
            .reads
            .iter()
            .map(|(label, _)| format!("- {label}"))
            .collect::<Vec<_>>()
            .join("\n");
        Some(format!("# {}\n\n## Exploración\n{steps}\n\n## Archivos\n{files}\n\n## Procedimiento y resultado\n{}\n",turn.goal,turn.answer))
    }

    pub fn new(window: usize) -> Self {
        Self {
            window,
            recent: VecDeque::new(),
            summaries: VecDeque::new(),
            modified: BTreeMap::new(),
        }
    }

    pub fn input_limit(&self) -> usize {
        self.window.saturating_sub((self.window / 4).min(8192))
    }

    fn used(&self) -> usize {
        self.recent
            .iter()
            .map(|t| tokens(&serde_json::to_string(t).unwrap_or_default()))
            .sum::<usize>()
            + self.summaries.iter().map(|s| tokens(s)).sum::<usize>()
            + self.modified.values().map(|s| tokens(s)).sum::<usize>()
    }

    pub fn remember(&mut self, turn: Turn) {
        for path in turn.modified.keys() {
            self.modified.remove(path);
        }
        self.recent.push_back(turn);
        self.compact(true);
    }

    pub fn compact(&mut self, finished: bool) {
        let threshold = self.window * 7 / 10;
        if !finished && self.used() <= threshold {
            return;
        }
        while self.recent.len() > 3 {
            let turn = self.recent.pop_front().unwrap();
            let reads = turn
                .reads
                .into_iter()
                .map(|(label, body)| {
                    let first = body
                        .lines()
                        .find(|line| !line.trim().is_empty())
                        .unwrap_or_default();
                    format!(
                        "{label} ({} líneas) {}",
                        body.lines().count(),
                        first.chars().take(100).collect::<String>()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            self.summaries.push_back(format!(
                "{}\n{}\n{}",
                turn.goal.chars().take(240).collect::<String>(),
                reads,
                turn.answer.chars().take(480).collect::<String>()
            ));
            for (path, text) in turn.modified {
                if !self.recent.iter().any(|t| t.modified.contains_key(&path)) {
                    self.modified.insert(path, text);
                }
            }
        }
        while !self.summaries.is_empty() && self.used() > threshold {
            self.summaries.pop_front();
        }
    }

    // Keep originals in memory even if a single request has less room.
    pub fn history(&mut self, limit: usize) -> String {
        self.compact(false);
        let mut available = limit.min(self.window * 7 / 10);
        let mut parts = Vec::new();
        let mut add = |part: String| {
            let size = tokens(&part) + 1;
            if size > available {
                return false;
            }
            available -= size;
            parts.push(part);
            true
        };
        for turn in self.recent.iter().rev() {
            if !add(serde_json::to_string(turn).unwrap_or_default()) {
                add(format!(
                    "{} · {} · {:?}",
                    turn.goal,
                    turn.answer,
                    turn.modified.keys()
                ));
            }
        }
        for (path, text) in &self.modified {
            add(format!("{path}\n{text}"));
        }
        for s in self.summaries.iter().rev() {
            add(s.clone());
        }
        parts.reverse();
        parts.join("\n")
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.window);
    }
}

pub fn compress_logs(text: &str) -> String {
    let count = text.lines().count();
    text.lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let lower = line.to_ascii_lowercase();
            (i < 15
                || i >= count.saturating_sub(25)
                || ["error", "failed", "warning"]
                    .iter()
                    .any(|k| lower.contains(k)))
            .then_some(line)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
