mod analysis;
mod cfg;
mod facts;
mod local_value;
mod resolve;
mod service;
mod symbols;
mod traversal;

pub(crate) use analysis::analyze_with_value_ids;
pub use analysis::{Finding, LintFix, RepeatedValue, RepeatedValueSpan, analyze};
pub use cfg::BLOCK_KINDS;
pub(crate) use cfg::matching_end;
pub use service::{FindingMeta, SemanticService, span_json};
pub use symbols::*;
pub(crate) use traversal::{dead_actions, unwrapped, value_children, visit_action_roots};
pub use traversal::{live_actions, subroutine_callee};
