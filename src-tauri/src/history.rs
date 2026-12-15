//! The list of submitted pull requests.

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::github::RecoveredPr;

const MAX_RECENT_PACKAGES: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionEntry {
    pub package_id: String,
    pub version: String,
    pub pr_url: String,
    pub date: String,
    pub user: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserHistory {
    pub submissions: Vec<SubmissionEntry>,
    pub recent_package_ids: Vec<String>,
}

/// Package and version from "New version: Publisher.Package version 1.2.3".
fn parse_pr_title(title: &str) -> Option<(String, String)> {
    let (kind, rest) = title.split_once(':')?;
    if !["new version", "new package"].iter().any(|k| kind.eq_ignore_ascii_case(k)) {
        return None;
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    let at = words.iter().position(|word| word.eq_ignore_ascii_case("version"))?;
    if at == 0 || at + 1 == words.len() {
        return None;
    }
    Some((words[..at].join(" "), words[at + 1..].join(" ")))
}

impl From<RecoveredPr> for SubmissionEntry {
    fn from(pr: RecoveredPr) -> Self {
        let (package_id, version) =
            parse_pr_title(&pr.title).unwrap_or_else(|| (pr.title.clone(), "-".to_string()));
        Self { package_id, version, pr_url: pr.pr_url, date: pr.created_at, user: pr.user_login }
    }
}

/// The packages of these pull requests, without duplicates.
pub fn package_ids(prs: &[RecoveredPr]) -> Vec<String> {
    let mut ids = Vec::new();
    for (id, _) in prs.iter().filter_map(|pr| parse_pr_title(&pr.title)) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Adds pull requests found on GitHub to the history: one entry per pull request, newest first.
pub fn merge(history: UserHistory, recovered: Vec<SubmissionEntry>, max_items: usize) -> UserHistory {
    let time = |entry: &SubmissionEntry| {
        OffsetDateTime::parse(&entry.date, &Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH)
    };

    let mut submissions: Vec<SubmissionEntry> = Vec::new();
    for entry in recovered.into_iter().chain(history.submissions) {
        match submissions.iter_mut().find(|known| known.pr_url == entry.pr_url) {
            Some(known) if time(&entry) > time(known) => *known = entry,
            Some(_) => {}
            None => submissions.push(entry),
        }
    }
    submissions.sort_by_key(|entry| std::cmp::Reverse(time(entry)));

    let mut recent_package_ids = history.recent_package_ids;
    for entry in &submissions {
        if !recent_package_ids.contains(&entry.package_id) {
            recent_package_ids.push(entry.package_id.clone());
        }
    }
    recent_package_ids.truncate(MAX_RECENT_PACKAGES);
    submissions.truncate(max_items.clamp(1, 10));
    UserHistory { submissions, recent_package_ids }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, url: &str, date: &str) -> SubmissionEntry {
        SubmissionEntry {
            package_id: id.into(),
            version: "1".into(),
            pr_url: url.into(),
            date: date.into(),
            user: "me".into(),
        }
    }

    #[test]
    fn titles() {
        let parse = |title| parse_pr_title(title).map(|(id, v)| format!("{id}|{v}"));
        assert_eq!(parse("New version: A.B version 1.2").as_deref(), Some("A.B|1.2"));
        assert_eq!(parse("new package: A.B  version 1.2 beta").as_deref(), Some("A.B|1.2 beta"));
        for title in ["Fix A.B version 1", "New version: version 1", "New version: A.B version", "A.B"] {
            assert_eq!(parse(title), None, "{title}");
        }
    }

    #[test]
    fn merging_keeps_the_newest_of_each_pull_request() {
        let history = UserHistory {
            submissions: vec![
                entry("A.Local", "pr/1", "2026-03-01T10:00:00.123Z"),
                entry("B", "pr/2", "2026-01-01T00:00:00Z"),
                entry("Z", "pr/9", "not a date"),
            ],
            recent_package_ids: vec!["Old".into(), "B".into()],
        };
        let recovered = vec![
            entry("A", "pr/1", "2026-03-01T09:00:00Z"),
            entry("C", "pr/3", "2026-02-01T00:00:00Z"),
        ];
        let merged = merge(history.clone(), recovered.clone(), 10);
        let ids: Vec<_> = merged.submissions.iter().map(|s| s.package_id.as_str()).collect();
        assert_eq!(ids, ["A.Local", "C", "B", "Z"]);
        assert_eq!(merged.recent_package_ids, ["Old", "B", "A.Local", "C", "Z"]);
        assert_eq!(merge(history, recovered, 2).submissions.len(), 2);
    }
}
