pub mod api;
pub mod domain;
pub mod repo;
pub mod service;

pub use api::router;
pub use repo::PermissionRepository;
pub use service::PermissionService;
