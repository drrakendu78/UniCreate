//! Line-by-line comparison of a generated manifest file with the published one.

use serde::Serialize;

use crate::yaml_generator::YamlFile;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineChange {
    Same,
    Add,
    Remove,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    #[serde(rename = "type")]
    pub change: LineChange,
    pub content: String,
    pub old_num: Option<usize>,
    pub new_num: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct YamlDiff {
    pub lines: Vec<DiffLine>,
    pub added: usize,
    pub removed: usize,
}

/// The same file in another version: same name, or else the same kind of manifest (the
/// package may have been renamed).
fn find_counterpart<'a>(files: &'a [YamlFile], name: &str) -> Option<&'a YamlFile> {
    fn kind(name: &str) -> (&str, &str) {
        if name.contains(".installer.") {
            ("installer", "")
        } else if let Some((_, rest)) = name.split_once(".locale.") {
            ("locale", rest.strip_suffix(".yaml").unwrap_or_default())
        } else {
            ("version", "")
        }
    }
    files
        .iter()
        .find(|file| file.file_name == name)
        .or_else(|| files.iter().find(|file| kind(&file.file_name) == kind(name)))
}

pub fn diff_with_published(published: &[YamlFile], file: &YamlFile) -> YamlDiff {
    let old = find_counterpart(published, &file.file_name).map_or("", |f| f.content.as_str());
    let lines = diff_lines(old, &file.content);
    let count = |change| lines.iter().filter(|line| line.change == change).count();
    YamlDiff { added: count(LineChange::Add), removed: count(LineChange::Remove), lines }
}

fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let old: Vec<&str> = old.split('\n').collect();
    let new: Vec<&str> = new.split('\n').collect();

    // Longest common subsequence: `common[i][j]` is its length for the first i and j lines.
    let width = new.len() + 1;
    let mut common = vec![0u32; (old.len() + 1) * width];
    for i in 1..=old.len() {
        for j in 1..=new.len() {
            common[i * width + j] = if old[i - 1] == new[j - 1] {
                common[(i - 1) * width + j - 1] + 1
            } else {
                common[(i - 1) * width + j].max(common[i * width + j - 1])
            };
        }
    }

    let (mut i, mut j) = (old.len(), new.len());
    let mut lines = Vec::with_capacity(i.max(j));
    while i > 0 || j > 0 {
        let line = if i > 0 && j > 0 && old[i - 1] == new[j - 1] {
            let line = (LineChange::Same, old[i - 1], Some(i), Some(j));
            (i, j) = (i - 1, j - 1);
            line
        } else if j > 0 && (i == 0 || common[i * width + j - 1] >= common[(i - 1) * width + j]) {
            j -= 1;
            (LineChange::Add, new[j], None, Some(j + 1))
        } else {
            i -= 1;
            (LineChange::Remove, old[i], Some(i + 1), None)
        };
        let (change, content, old_num, new_num) = line;
        lines.push(DiffLine { change, content: content.to_string(), old_num, new_num });
    }
    lines.reverse();
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, content: &str) -> YamlFile {
        YamlFile { file_name: name.into(), content: content.into() }
    }

    #[test]
    fn changes_are_numbered_in_both_versions() {
        let diff = diff_with_published(&[file("A.B.yaml", "a\nb\nc")], &file("A.B.yaml", "a\nx\nc\nd"));
        let lines: Vec<_> =
            diff.lines.iter().map(|l| (l.change, l.content.as_str(), l.old_num, l.new_num)).collect();
        use LineChange::*;
        assert_eq!(
            lines,
            [
                (Same, "a", Some(1), Some(1)),
                (Remove, "b", Some(2), None),
                (Add, "x", None, Some(2)),
                (Same, "c", Some(3), Some(3)),
                (Add, "d", None, Some(4)),
            ]
        );
        assert_eq!((diff.added, diff.removed), (2, 1));
    }

    #[test]
    fn files_are_matched_by_kind_when_the_name_changed() {
        let published = [
            file("Old.yaml", "version"),
            file("Old.installer.yaml", "installer"),
            file("Old.locale.en-US.yaml", "english"),
        ];
        let found = |name: &str| find_counterpart(&published, name).map(|f| f.content.as_str());
        assert_eq!(found("New.yaml"), Some("version"));
        assert_eq!(found("New.installer.yaml"), Some("installer"));
        assert_eq!(found("New.locale.en-US.yaml"), Some("english"));
        assert_eq!(found("New.locale.fr-FR.yaml"), None);
    }
}
