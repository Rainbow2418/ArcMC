use crate::config::models::DownloadSource;
use crate::download::mirror::candidate_urls;
use crate::error::LauncherError;
use futures_util::StreamExt;
use serde::Serialize;
use sha1::{Digest, Sha1};
use sha2::Sha512;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct BatchDownloadItem {
    pub candidates: Vec<String>,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub size: Option<u64>,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedDownloadItem {
    pub display_name: String,
    pub url: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub task_id: String,
    pub stage: String,
    pub completed_files: usize,
    pub total_files: usize,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bytes_per_sec: u64,
}

fn part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

pub fn verify_file_sha1(path: &Path, expected_hex: &str) -> Result<bool, LauncherError> {
    if !path.exists() {
        return Ok(false);
    }
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    Ok(actual.eq_ignore_ascii_case(expected_hex))
}

pub fn verify_file_sha512(path: &Path, expected_hex: &str) -> Result<bool, LauncherError> {
    if !path.exists() {
        return Ok(false);
    }
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha512::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    Ok(actual.eq_ignore_ascii_case(expected_hex))
}

#[derive(Clone)]
pub struct DownloadPool {
    client: reqwest::Client,
    concurrency: usize,
    source: DownloadSource,
    max_retries: usize,
}

impl DownloadPool {
    pub fn new(
        client: reqwest::Client,
        concurrency: usize,
        source: DownloadSource,
        max_retries: usize,
    ) -> Self {
        Self {
            client,
            concurrency: concurrency.clamp(1, 64),
            source,
            max_retries: max_retries.max(1),
        }
    }

    pub fn source(&self) -> DownloadSource {
        self.source
    }

    pub async fn download_item_with_candidates(
        &self,
        candidates: &[String],
        dest: &Path,
        expected_sha1: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<u64, LauncherError> {
        self.download_item_with_bytes_hook(candidates, dest, expected_sha1, None, cancel, |_| {})
            .await
    }

    pub async fn download_item_with_hashes(
        &self,
        candidates: &[String],
        dest: &Path,
        expected_sha1: Option<&str>,
        expected_sha512: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<u64, LauncherError> {
        self.download_item_with_bytes_hook(
            candidates,
            dest,
            expected_sha1,
            expected_sha512,
            cancel,
            |_| {},
        )
        .await
    }

    async fn download_item_with_bytes_hook<B>(
        &self,
        candidates: &[String],
        dest: &Path,
        expected_sha1: Option<&str>,
        expected_sha512: Option<&str>,
        cancel: &CancellationToken,
        on_chunk: B,
    ) -> Result<u64, LauncherError>
    where
        B: Fn(u64),
    {
        if cancel.is_cancelled() {
            return Err(LauncherError::Cancelled);
        }

        if let Some(sha512) = expected_sha512 {
            if verify_file_sha512(dest, sha512)? {
                let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                on_chunk(len);
                return Ok(len);
            }
        } else if let Some(sha) = expected_sha1 {
            if verify_file_sha1(dest, sha)? {
                let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
                on_chunk(len);
                return Ok(len);
            }
        } else if dest.exists() {
            let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            if len > 0 {
                on_chunk(len);
                return Ok(len);
            }
        }

        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let tmp = part_path(dest);
        let mut last_err: Option<LauncherError> = None;

        for url in candidates {
            for attempt in 0..self.max_retries {
                if cancel.is_cancelled() {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err(LauncherError::Cancelled);
                }
                if attempt > 0 {
                    let delay = Duration::from_millis(250 * (1u64 << (attempt - 1).min(4)));
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(LauncherError::Cancelled),
                        _ = tokio::time::sleep(delay) => {}
                    }
                }

                match self
                    .try_single_download(
                        url,
                        &tmp,
                        dest,
                        expected_sha1,
                        expected_sha512,
                        cancel,
                        &on_chunk,
                    )
                    .await
                {
                    Ok(bytes) => return Ok(bytes),
                    Err(err) => {
                        let _ = tokio::fs::remove_file(&tmp).await;
                        if matches!(err, LauncherError::Cancelled) {
                            return Err(err);
                        }
                        let is_404 = matches!(
                            &err,
                            LauncherError::Install(msg) if msg.contains("HTTP 404")
                        );
                        last_err = Some(err);
                        if is_404 {
                            // Immediately fall back to next candidate URL on 404.
                            break;
                        }
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| LauncherError::Install("没有可用的下载候选地址".into())))
    }

    async fn try_single_download<B>(
        &self,
        url: &str,
        tmp: &Path,
        dest: &Path,
        expected_sha1: Option<&str>,
        expected_sha512: Option<&str>,
        cancel: &CancellationToken,
        on_chunk: &B,
    ) -> Result<u64, LauncherError>
    where
        B: Fn(u64),
    {
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(LauncherError::Cancelled),
            res = self.client.get(url).send() => res?,
        };
        if !resp.status().is_success() {
            return Err(LauncherError::Install(format!(
                "下载 {} 返回 HTTP {}",
                url,
                resp.status().as_u16()
            )));
        }

        let mut file = tokio::fs::File::create(tmp).await?;
        let mut hasher1 = Sha1::new();
        let mut hasher512 = Sha512::new();
        let mut total = 0u64;
        let mut stream = resp.bytes_stream();

        while let Some(chunk_res) = tokio::select! {
            _ = cancel.cancelled() => {
                drop(file);
                let _ = tokio::fs::remove_file(tmp).await;
                return Err(LauncherError::Cancelled);
            }
            next = stream.next() => next,
        } {
            let chunk = chunk_res?;
            file.write_all(&chunk).await?;
            if expected_sha1.is_some() {
                hasher1.update(&chunk);
            }
            if expected_sha512.is_some() {
                hasher512.update(&chunk);
            }
            let n = chunk.len() as u64;
            total += n;
            on_chunk(n);
        }
        file.flush().await?;
        drop(file);

        if let Some(expected) = expected_sha512 {
            let actual = hex::encode(hasher512.finalize());
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(tmp).await;
                return Err(LauncherError::ChecksumMismatch {
                    path: dest.display().to_string(),
                    expected: expected.to_string(),
                    actual,
                });
            }
        }
        if let Some(expected) = expected_sha1 {
            let actual = hex::encode(hasher1.finalize());
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(tmp).await;
                return Err(LauncherError::ChecksumMismatch {
                    path: dest.display().to_string(),
                    expected: expected.to_string(),
                    actual,
                });
            }
        }

        tokio::fs::rename(tmp, dest).await?;
        Ok(total)
    }

    pub async fn download_batch<F>(
        &self,
        task_id: &str,
        stage: &str,
        items: Vec<DownloadItem>,
        cancel: CancellationToken,
        on_progress: F,
    ) -> Result<(), LauncherError>
    where
        F: Fn(DownloadProgress) + Send + Sync + 'static,
    {
        let total_files = items.len();
        if total_files == 0 {
            return Ok(());
        }
        let total_bytes: u64 = items.iter().filter_map(|i| i.size).sum();
        let completed_files = Arc::new(AtomicUsize::new(0));
        let downloaded_bytes = Arc::new(AtomicU64::new(0));
        let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let started = Instant::now();
        let sem = Arc::new(Semaphore::new(self.concurrency));
        let on_progress = Arc::new(on_progress);
        let task_id_arc = Arc::new(task_id.to_string());
        let stage_arc = Arc::new(stage.to_string());

        let mut handles = Vec::with_capacity(total_files);
        for item in items {
            let pool = self.clone();
            let sem = Arc::clone(&sem);
            let cancel = cancel.clone();
            let completed_files = Arc::clone(&completed_files);
            let downloaded_bytes = Arc::clone(&downloaded_bytes);
            let last_emit = Arc::clone(&last_emit);
            let on_progress = Arc::clone(&on_progress);
            let task_id_arc = Arc::clone(&task_id_arc);
            let stage_arc = Arc::clone(&stage_arc);

            handles.push(tokio::spawn(async move {
                let _permit = sem
                    .acquire_owned()
                    .await
                    .map_err(|_| LauncherError::Cancelled)?;
                let candidates = candidate_urls(&item.url, pool.source);

                let dl_bytes_ref = Arc::clone(&downloaded_bytes);
                let completed_ref = Arc::clone(&completed_files);
                let last_emit_ref = Arc::clone(&last_emit);
                let on_progress_ref = Arc::clone(&on_progress);
                let task_id_ref = Arc::clone(&task_id_arc);
                let stage_ref = Arc::clone(&stage_arc);

                pool.download_item_with_bytes_hook(
                    &candidates,
                    &item.dest,
                    item.sha1.as_deref(),
                    None,
                    &cancel,
                    move |delta| {
                        let cur = dl_bytes_ref.fetch_add(delta, Ordering::Relaxed) + delta;
                        if let Ok(mut guard) = last_emit_ref.try_lock() {
                            if guard.elapsed() >= Duration::from_millis(100) {
                                *guard = Instant::now();
                                let secs = started.elapsed().as_secs_f64().max(0.05);
                                on_progress_ref(DownloadProgress {
                                    task_id: (*task_id_ref).clone(),
                                    stage: (*stage_ref).clone(),
                                    completed_files: completed_ref.load(Ordering::Relaxed),
                                    total_files,
                                    downloaded_bytes: cur,
                                    total_bytes,
                                    speed_bytes_per_sec: (cur as f64 / secs) as u64,
                                });
                            }
                        }
                    },
                )
                .await?;

                let done = completed_files.fetch_add(1, Ordering::Relaxed) + 1;
                let cur_bytes = downloaded_bytes.load(Ordering::Relaxed);
                let secs = started.elapsed().as_secs_f64().max(0.05);
                if done == total_files
                    || last_emit
                        .lock()
                        .map(|g| g.elapsed() >= Duration::from_millis(100))
                        .unwrap_or(false)
                {
                    if let Ok(mut g) = last_emit.lock() {
                        *g = Instant::now();
                    }
                    on_progress(DownloadProgress {
                        task_id: (*task_id_arc).clone(),
                        stage: (*stage_arc).clone(),
                        completed_files: done,
                        total_files,
                        downloaded_bytes: cur_bytes,
                        total_bytes,
                        speed_bytes_per_sec: (cur_bytes as f64 / secs) as u64,
                    });
                }

                Ok::<(), LauncherError>(())
            }));
        }

        let mut first_err: Option<LauncherError> = None;
        for handle in handles {
            match handle.await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    cancel.cancel();
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
                Err(join_err) => {
                    cancel.cancel();
                    if first_err.is_none() {
                        first_err = Some(LauncherError::Internal(join_err.to_string()));
                    }
                }
            }
        }

        if let Some(err) = first_err {
            return Err(err);
        }

        let final_bytes = downloaded_bytes.load(Ordering::Relaxed);
        let secs = started.elapsed().as_secs_f64().max(0.05);
        on_progress(DownloadProgress {
            task_id: (*task_id_arc).clone(),
            stage: (*stage_arc).clone(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: final_bytes,
            total_bytes: total_bytes.max(final_bytes),
            speed_bytes_per_sec: (final_bytes as f64 / secs) as u64,
        });

        Ok(())
    }

    pub async fn download_batch_best_effort<F>(
        &self,
        task_id: &str,
        stage: &str,
        items: Vec<BatchDownloadItem>,
        cancel: CancellationToken,
        on_progress: F,
    ) -> Result<Vec<FailedDownloadItem>, LauncherError>
    where
        F: Fn(DownloadProgress) + Send + Sync + 'static,
    {
        if cancel.is_cancelled() {
            return Err(LauncherError::Cancelled);
        }
        let total_files = items.len();
        if total_files == 0 {
            return Ok(Vec::new());
        }
        let total_bytes: u64 = items.iter().filter_map(|i| i.size).sum();
        let completed_files = Arc::new(AtomicUsize::new(0));
        let downloaded_bytes = Arc::new(AtomicU64::new(0));
        let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let started = Instant::now();
        let sem = Arc::new(Semaphore::new(self.concurrency));
        let on_progress = Arc::new(on_progress);
        let task_id_arc = Arc::new(task_id.to_string());
        let stage_arc = Arc::new(stage.to_string());

        let mut handles = Vec::with_capacity(total_files);
        for item in items {
            let pool = self.clone();
            let sem = Arc::clone(&sem);
            let cancel = cancel.clone();
            let completed_files = Arc::clone(&completed_files);
            let downloaded_bytes = Arc::clone(&downloaded_bytes);
            let last_emit = Arc::clone(&last_emit);
            let on_progress = Arc::clone(&on_progress);
            let task_id_arc = Arc::clone(&task_id_arc);
            let stage_arc = Arc::clone(&stage_arc);

            handles.push(tokio::spawn(async move {
                let _permit = sem
                    .acquire_owned()
                    .await
                    .map_err(|_| LauncherError::Cancelled)?;
                if cancel.is_cancelled() {
                    return Err(LauncherError::Cancelled);
                }

                let dl_bytes_ref = Arc::clone(&downloaded_bytes);
                let completed_ref = Arc::clone(&completed_files);
                let last_emit_ref = Arc::clone(&last_emit);
                let on_progress_ref = Arc::clone(&on_progress);
                let task_id_ref = Arc::clone(&task_id_arc);
                let stage_ref = Arc::clone(&stage_arc);

                let res = pool
                    .download_item_with_bytes_hook(
                        &item.candidates,
                        &item.dest,
                        item.sha1.as_deref(),
                        item.sha512.as_deref(),
                        &cancel,
                        move |delta| {
                            let cur = dl_bytes_ref.fetch_add(delta, Ordering::Relaxed) + delta;
                            if let Ok(mut guard) = last_emit_ref.try_lock() {
                                if guard.elapsed() >= Duration::from_millis(100) {
                                    *guard = Instant::now();
                                    let secs = started.elapsed().as_secs_f64().max(0.05);
                                    on_progress_ref(DownloadProgress {
                                        task_id: (*task_id_ref).clone(),
                                        stage: (*stage_ref).clone(),
                                        completed_files: completed_ref.load(Ordering::Relaxed),
                                        total_files,
                                        downloaded_bytes: cur,
                                        total_bytes,
                                        speed_bytes_per_sec: (cur as f64 / secs) as u64,
                                    });
                                }
                            }
                        },
                    )
                    .await;

                let done = completed_files.fetch_add(1, Ordering::Relaxed) + 1;
                let cur_bytes = downloaded_bytes.load(Ordering::Relaxed);
                let secs = started.elapsed().as_secs_f64().max(0.05);
                if done == total_files
                    || last_emit
                        .lock()
                        .map(|g| g.elapsed() >= Duration::from_millis(100))
                        .unwrap_or(false)
                {
                    if let Ok(mut g) = last_emit.lock() {
                        *g = Instant::now();
                    }
                    on_progress(DownloadProgress {
                        task_id: (*task_id_arc).clone(),
                        stage: (*stage_arc).clone(),
                        completed_files: done,
                        total_files,
                        downloaded_bytes: cur_bytes,
                        total_bytes,
                        speed_bytes_per_sec: (cur_bytes as f64 / secs) as u64,
                    });
                }

                match res {
                    Ok(_) => Ok(None),
                    Err(LauncherError::Cancelled) => Err(LauncherError::Cancelled),
                    Err(e) => Ok(Some(FailedDownloadItem {
                        display_name: item.display_name,
                        url: item.candidates.first().cloned().unwrap_or_default(),
                        reason: e.to_string(),
                    })),
                }
            }));
        }

        let mut failed = Vec::new();
        for handle in handles {
            match handle.await {
                Ok(Ok(None)) => {}
                Ok(Ok(Some(fail))) => failed.push(fail),
                Ok(Err(LauncherError::Cancelled)) => return Err(LauncherError::Cancelled),
                Ok(Err(e)) => return Err(e),
                Err(join_err) => return Err(LauncherError::Internal(join_err.to_string())),
            }
        }

        if cancel.is_cancelled() {
            return Err(LauncherError::Cancelled);
        }

        let final_bytes = downloaded_bytes.load(Ordering::Relaxed);
        let secs = started.elapsed().as_secs_f64().max(0.05);
        on_progress(DownloadProgress {
            task_id: (*task_id_arc).clone(),
            stage: (*stage_arc).clone(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: final_bytes,
            total_bytes: total_bytes.max(final_bytes),
            speed_bytes_per_sec: (final_bytes as f64 / secs) as u64,
        });

        Ok(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::{Digest, Sha1};
    use tempfile::tempdir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn sha1_hex(bytes: &[u8]) -> String {
        hex::encode(Sha1::digest(bytes))
    }

    #[tokio::test]
    async fn skips_download_when_existing_file_matches_sha1() {
        let dir = tempdir().unwrap();
        let dest = dir.path().join("lib.jar");
        let payload = b"already-valid-jar";
        std::fs::write(&dest, payload).unwrap();

        let pool = DownloadPool::new(reqwest::Client::new(), 4, DownloadSource::Official, 1);
        let res = pool
            .download_batch(
                "t1",
                "libraries",
                vec![DownloadItem {
                    url: "http://127.0.0.1:9/dead.jar".into(),
                    dest: dest.clone(),
                    sha1: Some(sha1_hex(payload)),
                    size: Some(payload.len() as u64),
                }],
                CancellationToken::new(),
                |_| {},
            )
            .await;
        assert!(res.is_ok());
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
    }

    #[tokio::test]
    async fn cleans_up_part_file_on_sha1_mismatch_without_corrupting_dest() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/corrupt.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"corrupted-bytes"))
            .mount(&server)
            .await;

        let dir = tempdir().unwrap();
        let dest = dir.path().join("target.jar");
        let pool = DownloadPool::new(reqwest::Client::new(), 2, DownloadSource::Official, 1);

        let err = pool
            .download_batch(
                "t2",
                "client",
                vec![DownloadItem {
                    url: format!("{}/corrupt.jar", server.uri()),
                    dest: dest.clone(),
                    sha1: Some(sha1_hex(b"expected-good-bytes")),
                    size: None,
                }],
                CancellationToken::new(),
                |_| {},
            )
            .await
            .unwrap_err();

        assert!(matches!(err, LauncherError::ChecksumMismatch { .. }));
        assert!(!dest.exists(), "corrupt destination must never be created");
        assert!(
            !part_path(&dest).exists(),
            ".part temp file must be cleaned up"
        );
    }

    #[tokio::test]
    async fn falls_back_to_official_url_when_mirror_returns_404_or_502() {
        let mirror = MockServer::start().await;
        let official = MockServer::start().await;
        let payload = b"good-official-file";

        Mock::given(method("GET"))
            .and(path("/a.jar"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&mirror)
            .await;
        Mock::given(method("GET"))
            .and(path("/a.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(payload))
            .mount(&official)
            .await;

        let dir = tempdir().unwrap();
        let dest = dir.path().join("a.jar");
        let pool = DownloadPool::new(reqwest::Client::new(), 2, DownloadSource::Bmclapi, 2);
        let candidates = vec![
            format!("{}/a.jar", mirror.uri()),
            format!("{}/a.jar", official.uri()),
        ];

        let bytes = pool
            .download_item_with_candidates(
                &candidates,
                &dest,
                Some(&sha1_hex(payload)),
                &CancellationToken::new(),
            )
            .await
            .unwrap();

        assert_eq!(bytes, payload.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);

        // Also verify 502 mirror fallback
        let mirror502 = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/a.jar"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&mirror502)
            .await;
        let dest2 = dir.path().join("b.jar");
        let bytes2 = pool
            .download_item_with_candidates(
                &[
                    format!("{}/a.jar", mirror502.uri()),
                    format!("{}/a.jar", official.uri()),
                ],
                &dest2,
                Some(&sha1_hex(payload)),
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(bytes2, payload.len() as u64);
    }

    #[tokio::test]
    async fn download_batch_best_effort_collects_failures_without_aborting_good_files() {
        use sha2::{Digest as Sha2Digest, Sha512};

        let server = MockServer::start().await;
        let payload = b"mod-bytes-sha512-valid";
        let expected_512 = hex::encode(Sha512::digest(payload));

        Mock::given(method("GET"))
            .and(path("/good.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(payload))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/missing.jar"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let dir = tempdir().unwrap();
        let good_dest = dir.path().join("mods/good.jar");
        let bad_dest = dir.path().join("mods/missing.jar");
        let pool = DownloadPool::new(reqwest::Client::new(), 4, DownloadSource::Official, 1);

        let failed = pool
            .download_batch_best_effort(
                "pack-1",
                "modpack",
                vec![
                    BatchDownloadItem {
                        candidates: vec![format!("{}/good.jar", server.uri())],
                        dest: good_dest.clone(),
                        sha1: None,
                        sha512: Some(expected_512),
                        size: Some(payload.len() as u64),
                        display_name: "good.jar".into(),
                    },
                    BatchDownloadItem {
                        candidates: vec![format!("{}/missing.jar", server.uri())],
                        dest: bad_dest.clone(),
                        sha1: None,
                        sha512: None,
                        size: None,
                        display_name: "missing.jar".into(),
                    },
                ],
                CancellationToken::new(),
                |_| {},
            )
            .await
            .unwrap();

        assert_eq!(std::fs::read(&good_dest).unwrap(), payload);
        assert!(!bad_dest.exists());
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].display_name, "missing.jar");
    }

    #[tokio::test]
    async fn download_batch_best_effort_returns_cancelled_when_token_cancelled() {
        let dir = tempdir().unwrap();
        let pool = DownloadPool::new(reqwest::Client::new(), 2, DownloadSource::Official, 1);
        let cancel = CancellationToken::new();
        cancel.cancel();

        let err = pool
            .download_batch_best_effort(
                "pack-cancel",
                "modpack",
                vec![BatchDownloadItem {
                    candidates: vec!["http://127.0.0.1:9/x.jar".into()],
                    dest: dir.path().join("x.jar"),
                    sha1: None,
                    sha512: None,
                    size: None,
                    display_name: "x.jar".into(),
                }],
                cancel,
                |_| {},
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LauncherError::Cancelled));
    }
}
