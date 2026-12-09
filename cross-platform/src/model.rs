use crate::core::{
    SD2FileInfo, SD2MetadataSource, SD2Parser, SD2RichMetadata, SD2ToWAVConverter,
    SplitChannelRole, SplitStereoDetector, WAVMetadataMode,
};
use crate::l10n::{AppLanguage, L10n};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq)]
pub enum ConversionJobStatus {
    Ready,
    Converting,
    Completed(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct ConversionJobItem {
    pub id: u64,
    pub primary_info: SD2FileInfo,
    pub right_partner_info: Option<SD2FileInfo>,
    pub custom_output_name: Option<String>,
    pub status: ConversionJobStatus,
}

impl ConversionJobItem {
    pub fn is_split_stereo_pair(&self) -> bool {
        self.right_partner_info.is_some()
    }

    pub fn effective_rich_metadata(&self) -> SD2RichMetadata {
        if let Some(right) = &self.right_partner_info {
            SD2RichMetadata::merge_split_stereo(
                &self.primary_info.rich_metadata,
                &right.rich_metadata,
            )
        } else {
            self.primary_info.rich_metadata.clone()
        }
    }

    pub fn display_name(&self) -> String {
        if let Some(right) = &self.right_partner_info {
            format!(
                "{} + {}",
                self.primary_info.file_name(),
                right.file_name()
            )
        } else {
            self.primary_info.file_name()
        }
    }

    pub fn output_file_name(&self) -> String {
        if let Some(custom) = &self.custom_output_name {
            if !custom.is_empty() {
                return if custom.to_lowercase().ends_with(".wav") {
                    custom.clone()
                } else {
                    format!("{}.wav", custom)
                };
            }
        }
        if self.is_split_stereo_pair() {
            if let Some(m) = SplitStereoDetector::split_channel_role(&self.primary_info.file_name())
            {
                return format!("{}.wav", m.base_title);
            }
        }
        let raw = self.primary_info.file_name();
        let lower = raw.to_lowercase();
        if lower.ends_with(".sd2") {
            format!("{}.wav", &raw[..raw.len() - 4])
        } else if lower.ends_with(".sdii") {
            format!("{}.wav", &raw[..raw.len() - 5])
        } else {
            format!("{}.wav", raw)
        }
    }
}

pub enum BatchEvent {
    ItemStarted {
        id: u64,
        index: usize,
        total: usize,
        name: String,
    },
    ItemCompleted {
        id: u64,
        output_path: PathBuf,
        progress: f32,
    },
    ItemFailed {
        id: u64,
        error: String,
        progress: f32,
    },
    Finished {
        success_count: usize,
        fail_count: usize,
    },
}

pub struct AppState {
    pub language: AppLanguage,
    pub jobs: Vec<ConversionJobItem>,
    pub merge_split_stereo: bool,
    pub preserve_timestamps: bool,
    pub metadata_mode: WAVMetadataMode,
    pub use_custom_output_directory: bool,
    pub custom_output_directory: Option<PathBuf>,
    pub default_fallback_sample_rate: u32,
    pub default_fallback_bit_depth: usize,
    pub default_fallback_channels: u16,

    pub is_converting_batch: bool,
    pub batch_progress: f32,
    pub status_summary: String,

    loaded_raw_files: Vec<SD2FileInfo>,
    next_job_id: u64,
    batch_rx: Option<Receiver<BatchEvent>>,
}

impl AppState {
    pub fn new() -> Self {
        let lang = AppLanguage::detect_default();
        let summary = L10n::new(lang).status_empty_initial().to_string();
        Self {
            language: lang,
            jobs: Vec::new(),
            merge_split_stereo: true,
            preserve_timestamps: true,
            metadata_mode: WAVMetadataMode::Auto,
            use_custom_output_directory: false,
            custom_output_directory: None,
            default_fallback_sample_rate: 44100,
            default_fallback_bit_depth: 16,
            default_fallback_channels: 2,
            is_converting_batch: false,
            batch_progress: 0.0,
            status_summary: summary,
            loaded_raw_files: Vec::new(),
            next_job_id: 1,
            batch_rx: None,
        }
    }

    pub fn l10n(&self) -> L10n {
        L10n::new(self.language)
    }

    pub fn set_language(&mut self, lang: AppLanguage) {
        if self.language != lang {
            self.language = lang;
            self.update_status_summary();
        }
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut discovered: Vec<PathBuf> = Vec::new();
        for path in &paths {
            if !path.exists() {
                continue;
            }
            if path.is_dir() {
                for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
                    if entry.file_type().is_file() {
                        let p = entry.path();
                        if SD2Parser::is_likely_sd2_file(p) {
                            discovered.push(p.to_path_buf());
                        }
                    }
                }
            } else if path.is_file() {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !name.starts_with("._") && name != ".DS_Store" {
                    discovered.push(path.clone());
                }
            }
        }

        let mut added = 0usize;
        for file_path in discovered {
            let canon = file_path.canonicalize().unwrap_or_else(|_| file_path.clone());
            let already = self.loaded_raw_files.iter().any(|existing| {
                let ex_canon = existing
                    .path
                    .canonicalize()
                    .unwrap_or_else(|_| existing.path.clone());
                ex_canon == canon
            });
            if already {
                continue;
            }
            if let Ok(mut info) = SD2Parser::analyze(&file_path, self.default_fallback_sample_rate) {
                if info.metadata_source == SD2MetadataSource::Heuristic {
                    info.format.sample_rate = self.default_fallback_sample_rate;
                }
                self.loaded_raw_files.push(info);
                added += 1;
            }
        }

        if added > 0 {
            self.rebuild_jobs_from_raw_files();
        } else if !paths.is_empty() {
            self.status_summary = self.l10n().status_no_new_files().to_string();
        }
    }

    pub fn remove_job(&mut self, id: u64) {
        if let Some(job) = self.jobs.iter().find(|j| j.id == id).cloned() {
            let p1 = job.primary_info.path;
            let p2 = job.right_partner_info.map(|r| r.path);
            self.loaded_raw_files
                .retain(|raw| raw.path != p1 && p2.as_ref().map_or(true, |r| &raw.path != r));
            self.jobs.retain(|j| j.id != id);
            self.update_status_summary();
        }
    }

    pub fn clear_all(&mut self) {
        self.loaded_raw_files.clear();
        self.jobs.clear();
        self.batch_progress = 0.0;
        self.status_summary = self.l10n().status_cleared().to_string();
    }

    pub fn rebuild_jobs_from_raw_files(&mut self) {
        if !self.merge_split_stereo {
            self.jobs = self
                .loaded_raw_files
                .iter()
                .cloned()
                .map(|info| {
                    let id = self.next_job_id;
                    self.next_job_id += 1;
                    ConversionJobItem {
                        id,
                        primary_info: info,
                        right_partner_info: None,
                        custom_output_name: None,
                        status: ConversionJobStatus::Ready,
                    }
                })
                .collect();
            self.update_status_summary();
            return;
        }

        let mut used: HashSet<PathBuf> = HashSet::new();
        let mut new_jobs: Vec<ConversionJobItem> = Vec::new();
        let mut right_candidates: HashMap<String, SD2FileInfo> = HashMap::new();

        for info in &self.loaded_raw_files {
            if let Some(m) = SplitStereoDetector::split_channel_role(&info.file_name()) {
                if m.role == SplitChannelRole::Right && info.format.channels == 1 {
                    let parent = info
                        .path
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let key = format!("{}/{}", parent, m.base_title.to_lowercase());
                    right_candidates.insert(key, info.clone());
                }
            }
        }

        for info in &self.loaded_raw_files {
            if used.contains(&info.path) {
                continue;
            }
            if let Some(m) = SplitStereoDetector::split_channel_role(&info.file_name()) {
                if m.role == SplitChannelRole::Left && info.format.channels == 1 {
                    let parent = info
                        .path
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let key = format!("{}/{}", parent, m.base_title.to_lowercase());
                    if let Some(mut right_info) = right_candidates.get(&key).cloned() {
                        if !used.contains(&right_info.path) {
                            let mut left_info = info.clone();
                            if left_info.metadata_source.has_original_metadata()
                                && !right_info.metadata_source.has_original_metadata()
                            {
                                right_info.format = left_info.format;
                                right_info.metadata_source = SD2MetadataSource::SplitPartner;
                            } else if right_info.metadata_source.has_original_metadata()
                                && !left_info.metadata_source.has_original_metadata()
                            {
                                left_info.format = right_info.format;
                                left_info.metadata_source = SD2MetadataSource::SplitPartner;
                            }

                            used.insert(left_info.path.clone());
                            used.insert(right_info.path.clone());
                            let id = self.next_job_id;
                            self.next_job_id += 1;
                            new_jobs.push(ConversionJobItem {
                                id,
                                primary_info: left_info,
                                right_partner_info: Some(right_info),
                                custom_output_name: Some(format!("{}.wav", m.base_title)),
                                status: ConversionJobStatus::Ready,
                            });
                            continue;
                        }
                    }
                }
            }
        }

        for info in &self.loaded_raw_files {
            if !used.contains(&info.path) {
                let id = self.next_job_id;
                self.next_job_id += 1;
                new_jobs.push(ConversionJobItem {
                    id,
                    primary_info: info.clone(),
                    right_partner_info: None,
                    custom_output_name: None,
                    status: ConversionJobStatus::Ready,
                });
            }
        }

        self.jobs = new_jobs;
        self.update_status_summary();
    }

    pub fn update_format(
        &mut self,
        job_id: u64,
        sample_rate: Option<u32>,
        bytes_per_sample: Option<usize>,
        channels: Option<u16>,
    ) {
        let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id) else {
            return;
        };
        if let Some(sr) = sample_rate {
            job.primary_info.format.sample_rate = sr;
            if let Some(r) = &mut job.right_partner_info {
                r.format.sample_rate = sr;
            }
        }
        if let Some(bps) = bytes_per_sample {
            job.primary_info.format.bytes_per_sample = bps;
            if let Some(r) = &mut job.right_partner_info {
                r.format.bytes_per_sample = bps;
            }
        }
        if let Some(ch) = channels {
            if !job.is_split_stereo_pair() {
                job.primary_info.format.channels = ch;
            }
        }
        if !job.primary_info.metadata_source.has_original_metadata() {
            job.primary_info.metadata_source = SD2MetadataSource::Manual;
        }
        job.status = ConversionJobStatus::Ready;

        let p_clone = job.primary_info.clone();
        let r_clone = job.right_partner_info.clone();
        if let Some(raw) = self
            .loaded_raw_files
            .iter_mut()
            .find(|f| f.path == p_clone.path)
        {
            *raw = p_clone;
        }
        if let Some(r) = r_clone {
            if let Some(raw) = self.loaded_raw_files.iter_mut().find(|f| f.path == r.path) {
                *raw = r;
            }
        }
    }

    pub fn apply_fallback_to_heuristic_files(&mut self) {
        let bps = (self.default_fallback_bit_depth / 8).clamp(1, 4);
        let sr = self.default_fallback_sample_rate;
        let ch = self.default_fallback_channels;

        for job in &mut self.jobs {
            if !job.primary_info.metadata_source.has_original_metadata() {
                job.primary_info.format.sample_rate = sr;
                job.primary_info.format.bytes_per_sample = bps;
                if !job.is_split_stereo_pair() {
                    job.primary_info.format.channels = ch;
                }
                if let Some(r) = &mut job.right_partner_info {
                    r.format.sample_rate = sr;
                    r.format.bytes_per_sample = bps;
                }
                job.primary_info.metadata_source = SD2MetadataSource::Manual;
                job.status = ConversionJobStatus::Ready;
            }
        }
        self.status_summary = self.l10n().status_fallback_applied().to_string();
    }

    pub fn start_convert_all(&mut self) {
        if self.jobs.is_empty() || self.is_converting_batch {
            return;
        }
        self.is_converting_batch = true;
        self.batch_progress = 0.0;

        let snapshot = self.jobs.clone();
        let use_custom = self.use_custom_output_directory;
        let custom_dir = self.custom_output_directory.clone();
        let keep_dates = self.preserve_timestamps;
        let meta_mode = self.metadata_mode;

        let (tx, rx) = mpsc::channel::<BatchEvent>();
        self.batch_rx = Some(rx);

        thread::spawn(move || {
            let total = snapshot.len();
            let mut success_count = 0usize;
            let mut fail_count = 0usize;

            for (idx, job) in snapshot.into_iter().enumerate() {
                let _ = tx.send(BatchEvent::ItemStarted {
                    id: job.id,
                    index: idx + 1,
                    total,
                    name: job.display_name(),
                });

                let dest_dir = if use_custom {
                    custom_dir.clone().unwrap_or_else(|| {
                        job.primary_info
                            .path
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .to_path_buf()
                    })
                } else {
                    job.primary_info
                        .path
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .to_path_buf()
                };
                let out_path = dest_dir.join(job.output_file_name());

                let res = if let Some(right) = &job.right_partner_info {
                    SD2ToWAVConverter::convert_split_stereo_pair(
                        &job.primary_info,
                        right,
                        &out_path,
                        keep_dates,
                        meta_mode,
                        |_| {},
                    )
                } else {
                    SD2ToWAVConverter::convert_single_file(
                        &job.primary_info,
                        &out_path,
                        keep_dates,
                        meta_mode,
                        |_| {},
                    )
                };

                let progress = (idx + 1) as f32 / (total.max(1) as f32);
                match res {
                    Ok(()) => {
                        success_count += 1;
                        let _ = tx.send(BatchEvent::ItemCompleted {
                            id: job.id,
                            output_path: out_path,
                            progress,
                        });
                    }
                    Err(err) => {
                        fail_count += 1;
                        let _ = tx.send(BatchEvent::ItemFailed {
                            id: job.id,
                            error: err,
                            progress,
                        });
                    }
                }
            }

            let _ = tx.send(BatchEvent::Finished {
                success_count,
                fail_count,
            });
        });
    }

    pub fn poll_batch_events(&mut self) {
        let mut finished = false;
        if let Some(rx) = &self.batch_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    BatchEvent::ItemStarted {
                        id,
                        index,
                        total,
                        name,
                    } => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.status = ConversionJobStatus::Converting;
                        }
                        self.status_summary = self.l10n().status_converting_item(index, total, &name);
                    }
                    BatchEvent::ItemCompleted {
                        id,
                        output_path,
                        progress,
                    } => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.status = ConversionJobStatus::Completed(output_path);
                        }
                        self.batch_progress = progress;
                    }
                    BatchEvent::ItemFailed {
                        id,
                        error,
                        progress,
                    } => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.status = ConversionJobStatus::Failed(error);
                        }
                        self.batch_progress = progress;
                    }
                    BatchEvent::Finished {
                        success_count,
                        fail_count,
                    } => {
                        self.is_converting_batch = false;
                        self.status_summary = self
                            .l10n()
                            .status_completed_summary(success_count, fail_count);
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.batch_rx = None;
        }
    }

    pub fn update_status_summary(&mut self) {
        if self.jobs.is_empty() {
            self.status_summary = self.l10n().status_empty_initial().to_string();
            return;
        }
        let split_count = self
            .jobs
            .iter()
            .filter(|j| j.is_split_stereo_pair())
            .count();
        let rsrc_count = self
            .jobs
            .iter()
            .filter(|j| j.primary_info.metadata_source.has_original_metadata())
            .count();
        self.status_summary =
            self.l10n()
                .status_ready_summary(self.jobs.len(), split_count, rsrc_count);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        if std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .is_ok()
        {
            return;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .is_ok()
        {
            return;
        }
    }

    if let Some(parent) = path.parent() {
        let _ = open::that(parent);
    }
}
