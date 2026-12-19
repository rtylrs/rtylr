//! VoxHire public forms and recruiter admin HTTP surface.

pub mod api;
pub mod application;
pub mod cv_extraction;
pub mod domain;
pub mod infrastructure;

pub use cv_extraction::{
    build_cv_profile, extract_cv_text, normalize_cv_text, process_cv_target_bytes, process_cvs,
    process_pending_cvs, summarize_cv_text, truncate_bytes,
};
