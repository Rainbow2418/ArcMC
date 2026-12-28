pub mod mirror;
pub mod pool;
pub mod proxy;

pub use mirror::{candidate_urls, rewrite_url};
pub use pool::{verify_file_sha1, DownloadItem, DownloadPool, DownloadProgress};
