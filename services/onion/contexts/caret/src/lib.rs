//! Caret runtime, feedback, and Buddy bounded context.

pub mod api;
pub mod application;
pub mod buddy_events;
pub mod chat;
pub mod chat_tools;
pub mod domain;
pub mod infrastructure;
pub mod provider;

pub use application::{
    buddy_enabled, buddy_schedule, enqueue_due_buddy_runs, run_buddy_schedule,
    BUDDY_DEFAULT_SCHEDULE, BUDDY_ENABLED_ENV, BUDDY_SCHEDULE_BATCH_LIMIT, BUDDY_SCHEDULE_ENV,
    BUDDY_SCHEDULE_JOB_NAME,
};
pub use buddy_events::BuddyEvents;
