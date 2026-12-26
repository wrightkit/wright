//! GitHub Actions annotation bounds: deduplicate, order, and cap the
//! workflow annotations a step may emit (ADR-0030 decisions 8-11).

pub(super) struct GithubAnnotation {
    pub(super) kind: &'static str,
    pub(super) props: Vec<String>,
    pub(super) title: String,
    pub(super) message: String,
    pub(super) path: String,
    pub(super) line: u64,
    pub(super) col: u64,
}

impl GithubAnnotation {
    fn key(&self) -> (u8, String, String, u64, u64) {
        (
            (self.kind != "error") as u8,
            self.title.clone(),
            self.path.clone(),
            self.line,
            self.col,
        )
    }
}

const GITHUB_ANNOTATION_LIMIT: usize = 10;

pub(super) fn bound_annotations(annotations: &mut Vec<GithubAnnotation>) -> usize {
    annotations.sort_by_key(|annotation| (annotation.kind != "error") as u8);
    let mut seen = std::collections::BTreeSet::new();
    annotations.retain(|annotation| seen.insert(annotation.key()));
    let mut errors = 0usize;
    let mut warnings = 0usize;
    let mut withheld = 0usize;
    annotations.retain(|annotation| {
        let shown = match annotation.kind {
            "error" => {
                errors += 1;
                errors <= GITHUB_ANNOTATION_LIMIT
            }
            _ => {
                warnings += 1;
                warnings <= GITHUB_ANNOTATION_LIMIT
            }
        };
        if shown {
            true
        } else {
            withheld += 1;
            false
        }
    });
    withheld
}
