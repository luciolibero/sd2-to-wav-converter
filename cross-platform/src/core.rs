use std::collections::HashMap;
use std::fs::{self, File, FileTimes};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Fonte da cui sono stati letti i metadati del file Sound Designer II
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SD2MetadataSource {
    ResourceFork,
    AppleDouble,
    MacBinary,
    SplitPartner,
    Heuristic,
    Manual,
}

impl SD2MetadataSource {
    pub fn has_original_metadata(self) -> bool {
        matches!(
            self,
            Self::ResourceFork | Self::AppleDouble | Self::MacBinary | Self::SplitPartner
        )
    }

    pub fn raw_label(self) -> &'static str {
        match self {
            Self::ResourceFork => "Resource Fork (Nativo)",
            Self::AppleDouble => "AppleDouble (._ file)",
            Self::MacBinary => "MacBinary Header",
            Self::SplitPartner => "Ereditato da coppia L/R",
            Self::Heuristic => "Stima Automatica (No Rsrc)",
            Self::Manual => "Impostato Manualmente",
        }
    }
}

/// Parametri audio estratti o impostati per un file SD2
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SD2AudioFormat {
    /// Dimensione del campione in byte (1 = 8-bit, 2 = 16-bit, 3 = 24-bit, 4 = 32-bit)
    pub bytes_per_sample: usize,
    /// Frequenza di campionamento in Hz (es. 44100, 48000, 88200, 96000)
    pub sample_rate: u32,
    /// Numero di canali (1 = Mono, 2 = Stereo, ecc.)
    pub channels: u16,
}

impl SD2AudioFormat {
    pub fn new(bytes_per_sample: usize, sample_rate: u32, channels: u16) -> Self {
        Self {
            bytes_per_sample: bytes_per_sample.clamp(1, 4),
            sample_rate: sample_rate.max(1000),
            channels: channels.max(1),
        }
    }

    pub fn bits_per_sample(self) -> usize {
        self.bytes_per_sample * 8
    }
}

/// Informazioni complete su un file SD2 analizzato
#[derive(Debug, Clone)]
pub struct SD2FileInfo {
    pub path: PathBuf,
    pub format: SD2AudioFormat,
    pub metadata_source: SD2MetadataSource,
    /// Offset di inizio dei dati PCM nel file (0 per SD2 standard, 128 per MacBinary)
    pub data_offset: u64,
    /// Lunghezza in byte dei dati audio PCM
    pub data_byte_count: u64,
    /// Tipo e Creatore Mac classico se rilevati (es. "Sd2f" / "sd2a")
    pub mac_file_type: Option<String>,
    pub mac_creator: Option<String>,
    pub extra_info: Option<String>,
}

impl SD2FileInfo {
    pub fn total_frames(&self) -> u64 {
        let bytes_per_frame = (self.format.bytes_per_sample as u64)
            .saturating_mul(self.format.channels as u64)
            .max(1);
        self.data_byte_count / bytes_per_frame
    }

    pub fn duration_seconds(&self) -> f64 {
        if self.format.sample_rate == 0 {
            return 0.0;
        }
        self.total_frames() as f64 / self.format.sample_rate as f64
    }

    pub fn formatted_duration(&self) -> String {
        let total = self.duration_seconds();
        if total <= 0.0 {
            return "00:00.0".to_string();
        }
        let mins = (total as u64) / 60;
        let secs = (total as u64) % 60;
        let tenths = ((total - total.floor()) * 10.0) as u64;
        format!("{:02}:{:02}.{}", mins, secs, tenths)
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitChannelRole {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitStereoMatch {
    pub base_title: String,
    pub role: SplitChannelRole,
}

pub struct SplitStereoDetector;

impl SplitStereoDetector {
    /// Riconosce pattern tipici di Pro Tools / Sound Designer II:
    /// - `Traccia.L.sd2` / `Traccia.R.sd2`
    /// - `Traccia.L` / `Traccia.R`
    /// - `Traccia_L.sd2` / `Traccia_R.sd2`
    /// - `Traccia-L.sd2` / `Traccia-R.sd2`
    pub fn split_channel_role(file_name: &str) -> Option<SplitStereoMatch> {
        let lower = file_name.to_lowercase();
        let working = if lower.ends_with(".sd2") {
            &file_name[..file_name.len() - 4]
        } else if lower.ends_with(".sdii") {
            &file_name[..file_name.len() - 5]
        } else {
            file_name
        };

        let patterns = [
            (".L", SplitChannelRole::Left),
            (".R", SplitChannelRole::Right),
            (".l", SplitChannelRole::Left),
            (".r", SplitChannelRole::Right),
            ("_L", SplitChannelRole::Left),
            ("_R", SplitChannelRole::Right),
            ("-L", SplitChannelRole::Left),
            ("-R", SplitChannelRole::Right),
        ];

        for (suffix, role) in patterns {
            if let Some(stem) = working.strip_suffix(suffix) {
                if !stem.is_empty() {
                    return Some(SplitStereoMatch {
                        base_title: stem.to_string(),
                        role,
                    });
                }
            }
        }
        None
    }
}

struct AppleDoubleContent {
    resource_fork: Vec<u8>,
    file_type: Option<String>,
    creator: Option<String>,
}

pub struct SD2Parser;

impl SD2Parser {
    /// Analizza un file SD2 cercando i metadati in:
    /// 1. Resource Fork nativo (macOS namedfork / Windows NTFS ADS `:AFP_Resource` / `:com.apple.ResourceFork`)
    /// 2. File sidecar AppleDouble `._<filename>` o `__MACOSX/._<filename>`
    /// 3. Header MacBinary I/II/III
    /// 4. Analisi euristica del segnale PCM Big-Endian se il Resource Fork è assente
    pub fn analyze(path: &Path, fallback_sample_rate: u32) -> io::Result<SD2FileInfo> {
        let metadata = fs::metadata(path)?;
        let file_size = metadata.len();

        // 1. Tentativo lettura Resource Fork nativo (macOS / NTFS Alternate Data Streams)
        if let Some(rsrc_data) = read_native_resource_fork(path) {
            if let Some((format, extra_info)) = Self::parse_resource_map_for_sd2(&rsrc_data) {
                return Ok(SD2FileInfo {
                    path: path.to_path_buf(),
                    format,
                    metadata_source: SD2MetadataSource::ResourceFork,
                    data_offset: 0,
                    data_byte_count: file_size,
                    mac_file_type: Some("Sd2f".to_string()),
                    mac_creator: None,
                    extra_info,
                });
            }
        }

        // 2. Tentativo lettura file AppleDouble sidecar (._filename o __MACOSX/._filename)
        if let Some(ad) = read_apple_double_sidecar(path) {
            if let Some((format, extra_info)) = Self::parse_resource_map_for_sd2(&ad.resource_fork)
            {
                return Ok(SD2FileInfo {
                    path: path.to_path_buf(),
                    format,
                    metadata_source: SD2MetadataSource::AppleDouble,
                    data_offset: 0,
                    data_byte_count: file_size,
                    mac_file_type: ad.file_type.or_else(|| Some("Sd2f".to_string())),
                    mac_creator: ad.creator,
                    extra_info,
                });
            }
        }

        // 3. Tentativo lettura MacBinary (header 128 byte con data fork + resource fork)
        if let Ok(Some(mac_bin)) = check_mac_binary(path, file_size) {
            return Ok(mac_bin);
        }

        // 4. Fallback: Analisi euristica dei campioni PCM Big-Endian
        let guessed = guess_pcm_format(path, file_size, fallback_sample_rate);
        Ok(SD2FileInfo {
            path: path.to_path_buf(),
            format: guessed,
            metadata_source: SD2MetadataSource::Heuristic,
            data_offset: 0,
            data_byte_count: file_size,
            mac_file_type: None,
            mac_creator: None,
            extra_info: Some("Resource Fork non trovato: formato stimato dai dati PCM".to_string()),
        })
    }

    /// Verifica se un file (anche senza estensione .sd2) è un file Sound Designer II valido
    pub fn is_likely_sd2_file(path: &Path) -> bool {
        let name = match path.file_name().and_then(|s| s.to_str()) {
            Some(n) => n,
            None => return false,
        };
        if name.starts_with("._") || name == ".DS_Store" || name.eq_ignore_ascii_case("thumbs.db") {
            return false;
        }

        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let ext_l = ext.to_lowercase();
            if ext_l == "sd2" || ext_l == "sdii" {
                return true;
            }
        }

        if let Some(rsrc) = read_native_resource_fork(path) {
            if Self::parse_resource_map_for_sd2(&rsrc).is_some() {
                return true;
            }
        }

        if let Some(ad) = read_apple_double_sidecar(path) {
            if ad.file_type.as_deref() == Some("Sd2f")
                || Self::parse_resource_map_for_sd2(&ad.resource_fork).is_some()
            {
                return true;
            }
        }

        false
    }

    /// Analizza la struttura binaria del Resource Fork classico Mac OS per estrarre le risorse `'STR '`
    /// - ID 1000 ("sample-size"): byte per campione (es. "2" = 16-bit, "3" = 24-bit)
    /// - ID 1001 ("sample-rate"): frequenza in Hz (es. "44100.0000")
    /// - ID 1002 ("channels"): numero di canali (es. "1" o "2")
    pub fn parse_resource_map_for_sd2(rsrc: &[u8]) -> Option<(SD2AudioFormat, Option<String>)> {
        if rsrc.len() < 16 {
            return None;
        }

        let data_offset = read_u32_be(rsrc, 0)? as usize;
        let map_offset = read_u32_be(rsrc, 4)? as usize;
        let data_length = read_u32_be(rsrc, 8)? as usize;
        let map_length = read_u32_be(rsrc, 12)? as usize;

        if data_offset.checked_add(data_length)? > rsrc.len()
            || map_offset.checked_add(map_length)? > rsrc.len()
            || map_offset.checked_add(28)? > rsrc.len()
        {
            return None;
        }

        let type_list_offset = map_offset.checked_add(read_u16_be(rsrc, map_offset + 24)? as usize)?;
        let name_list_offset = map_offset.checked_add(read_u16_be(rsrc, map_offset + 26)? as usize)?;

        if type_list_offset + 2 > rsrc.len() {
            return None;
        }

        let num_types_minus_1 = read_u16_be(rsrc, type_list_offset)?;
        if num_types_minus_1 == 0xFFFF {
            return None;
        }
        let num_types = (num_types_minus_1 as usize) + 1;

        let mut str_by_id: HashMap<i16, String> = HashMap::new();
        let mut str_by_name: HashMap<String, String> = HashMap::new();
        let mut has_sd2_specific = false;

        let mut type_cursor = type_list_offset + 2;
        for _ in 0..num_types {
            if type_cursor + 8 > rsrc.len() {
                break;
            }
            let type_code = decode_mac_roman(&rsrc[type_cursor..type_cursor + 4]);
            let num_res_minus_1 = read_u16_be(rsrc, type_cursor + 4)? as usize;
            let ref_list_rel_offset = read_u16_be(rsrc, type_cursor + 6)? as usize;
            type_cursor += 8;

            if matches!(type_code.as_str(), "sdDD" | "sdRL" | "ddRL" | "sdML") {
                has_sd2_specific = true;
            }

            if type_code != "STR " {
                continue;
            }

            let mut ref_cursor = match type_list_offset.checked_add(ref_list_rel_offset) {
                Some(v) => v,
                None => continue,
            };

            for _ in 0..=num_res_minus_1 {
                if ref_cursor + 12 > rsrc.len() {
                    break;
                }
                let res_id = read_u16_be(rsrc, ref_cursor)? as i16;
                let name_rel_offset = read_u16_be(rsrc, ref_cursor + 2)? as i16;
                let attr_and_offset = read_u32_be(rsrc, ref_cursor + 4)?;
                let res_data_rel_offset = (attr_and_offset & 0x00FF_FFFF) as usize;
                ref_cursor += 12;

                let abs_data_pos = match data_offset.checked_add(res_data_rel_offset) {
                    Some(v) => v,
                    None => continue,
                };
                if abs_data_pos + 4 > rsrc.len() {
                    continue;
                }
                let res_length = read_u32_be(rsrc, abs_data_pos)? as usize;
                let payload_start = abs_data_pos + 4;
                if res_length == 0 || payload_start.checked_add(res_length)? > rsrc.len() {
                    continue;
                }

                // Pascal string: byte 0 = length
                let str_len = rsrc[payload_start] as usize;
                let actual_len = str_len.min(res_length.saturating_sub(1));
                if actual_len == 0 {
                    continue;
                }
                let value = decode_mac_roman(&rsrc[payload_start + 1..payload_start + 1 + actual_len])
                    .trim()
                    .to_string();
                str_by_id.insert(res_id, value.clone());

                if name_rel_offset >= 0 {
                    if let Some(abs_name_pos) = name_list_offset.checked_add(name_rel_offset as usize)
                    {
                        if abs_name_pos + 1 <= rsrc.len() {
                            let name_len = rsrc[abs_name_pos] as usize;
                            if abs_name_pos + 1 + name_len <= rsrc.len() {
                                let res_name = decode_mac_roman(
                                    &rsrc[abs_name_pos + 1..abs_name_pos + 1 + name_len],
                                )
                                .to_lowercase();
                                str_by_name.insert(res_name, value);
                            }
                        }
                    }
                }
            }
        }

        let sample_size_str = str_by_name
            .get("sample-size")
            .or_else(|| str_by_id.get(&1000))?;
        let sample_rate_str = str_by_name
            .get("sample-rate")
            .or_else(|| str_by_id.get(&1001))?;
        let channels_str = str_by_name
            .get("channels")
            .or_else(|| str_by_id.get(&1002))?;

        let parsed_sample_size: usize = sample_size_str.parse().unwrap_or(2);
        let normalized_rate = sample_rate_str.replace(',', ".");
        let parsed_rate_f64: f64 = normalized_rate.parse().unwrap_or(44100.0);
        let parsed_sample_rate = parsed_rate_f64.round() as u32;
        let parsed_channels: u16 = channels_str.parse().unwrap_or(1);

        if !(1..=4).contains(&parsed_sample_size)
            || !(1000..=384_000).contains(&parsed_sample_rate)
            || !(1..=64).contains(&parsed_channels)
        {
            return None;
        }

        let format = SD2AudioFormat::new(parsed_sample_size, parsed_sample_rate, parsed_channels);
        let extra = if has_sd2_specific {
            "Risorse SD2 complete (STR + sdDD/sdRL)".to_string()
        } else {
            "Risorse STR 1000/1001/1002".to_string()
        };
        Some((format, Some(extra)))
    }
}

fn read_native_resource_fork(path: &Path) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        let named_fork = format!("{}/..namedfork/rsrc", path.to_string_lossy());
        if let Ok(data) = fs::read(&named_fork) {
            if !data.is_empty() {
                return Some(data);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        // NTFS Alternate Data Streams usati da SMB/MacDrive/Services for Macintosh
        let base = path.to_string_lossy();
        for suffix in [":AFP_Resource", ":com.apple.ResourceFork"] {
            let ads_path = format!("{}{}", base, suffix);
            if let Ok(data) = fs::read(&ads_path) {
                if !data.is_empty() {
                    return Some(data);
                }
            }
        }
    }

    let _ = path;
    None
}

fn read_apple_double_sidecar(path: &Path) -> Option<AppleDoubleContent> {
    let parent = path.parent()?;
    let file_name = path.file_name()?.to_string_lossy();
    let sidecar_name = format!("._{}", file_name);
    let candidates = [
        parent.join(&sidecar_name),
        parent.join("__MACOSX").join(&sidecar_name),
    ];

    for candidate in candidates {
        let data = match fs::read(&candidate) {
            Ok(d) if d.len() >= 26 => d,
            _ => continue,
        };
        // Magic AppleDouble = 0x00051607
        if read_u32_be(&data, 0) != Some(0x0005_1607) {
            continue;
        }
        let num_entries = read_u16_be(&data, 24)? as usize;
        let mut cursor = 26;
        let mut rsrc_data: Option<Vec<u8>> = None;
        let mut f_type: Option<String> = None;
        let mut f_creator: Option<String> = None;

        for _ in 0..num_entries {
            if cursor + 12 > data.len() {
                break;
            }
            let entry_id = read_u32_be(&data, cursor)?;
            let offset = read_u32_be(&data, cursor + 4)? as usize;
            let length = read_u32_be(&data, cursor + 8)? as usize;
            cursor += 12;

            if length == 0 || offset.checked_add(length).map_or(true, |end| end > data.len()) {
                continue;
            }
            if entry_id == 2 {
                rsrc_data = Some(data[offset..offset + length].to_vec());
            } else if entry_id == 9 && length >= 8 {
                f_type = Some(decode_mac_roman(&data[offset..offset + 4]));
                f_creator = Some(decode_mac_roman(&data[offset + 4..offset + 8]));
            }
        }

        if let Some(rsrc) = rsrc_data {
            if !rsrc.is_empty() {
                return Some(AppleDoubleContent {
                    resource_fork: rsrc,
                    file_type: f_type,
                    creator: f_creator,
                });
            }
        }
    }
    None
}

fn check_mac_binary(path: &Path, file_size: u64) -> io::Result<Option<SD2FileInfo>> {
    if file_size <= 128 {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let mut header = [0u8; 128];
    file.read_exact(&mut header)?;

    let version0 = header[0];
    let name_len = header[1] as usize;
    if version0 != 0 || !(1..=63).contains(&name_len) || header[74] != 0 {
        return Ok(None);
    }

    let file_type = Some(decode_mac_roman(&header[65..69]));
    let file_creator = Some(decode_mac_roman(&header[69..73]));
    let data_len = read_u32_be(&header, 83).unwrap_or(0) as u64;
    let rsrc_len = read_u32_be(&header, 87).unwrap_or(0) as u64;

    let padded_data_len = ((data_len + 127) / 128) * 128;
    let rsrc_offset = 128 + padded_data_len;

    if data_len == 0 || rsrc_len == 0 || rsrc_offset + rsrc_len > file_size {
        return Ok(None);
    }

    file.seek(SeekFrom::Start(rsrc_offset))?;
    let mut rsrc_data = vec![0u8; rsrc_len as usize];
    file.read_exact(&mut rsrc_data)?;

    if let Some((format, _)) = SD2Parser::parse_resource_map_for_sd2(&rsrc_data) {
        return Ok(Some(SD2FileInfo {
            path: path.to_path_buf(),
            format,
            metadata_source: SD2MetadataSource::MacBinary,
            data_offset: 128,
            data_byte_count: data_len,
            mac_file_type: file_type,
            mac_creator: file_creator,
            extra_info: Some("Estratto da contenitore MacBinary".to_string()),
        }));
    }

    Ok(None)
}

fn guess_pcm_format(path: &Path, file_size: u64, default_sample_rate: u32) -> SD2AudioFormat {
    if file_size < 64 {
        return SD2AudioFormat::new(2, default_sample_rate, 2);
    }
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return SD2AudioFormat::new(2, default_sample_rate, 2),
    };

    let sample_window_size = 48_000usize;
    let read_offset = if file_size > (sample_window_size as u64) * 2 {
        ((file_size / 3) / 12) * 12
    } else {
        0
    };

    if file.seek(SeekFrom::Start(read_offset)).is_err() {
        return SD2AudioFormat::new(2, default_sample_rate, 2);
    }

    let mut bytes = vec![0u8; sample_window_size.min((file_size - read_offset) as usize)];
    let n = file.read(&mut bytes).unwrap_or(0);
    bytes.truncate(n);
    if bytes.len() < 240 {
        return SD2AudioFormat::new(2, default_sample_rate, 2);
    }

    let score16_mono = smoothness_score_16be(&bytes, 1);
    let score16_stereo = smoothness_score_16be(&bytes, 2);
    let score24_mono = smoothness_score_24be(&bytes, 1);
    let score24_stereo = smoothness_score_24be(&bytes, 2);

    let best16 = score16_mono.min(score16_stereo);
    let best24 = score24_mono.min(score24_stereo);

    let divisible_by_2 = file_size % 2 == 0;
    let divisible_by_3 = file_size % 3 == 0;
    let divisible_by_4 = file_size % 4 == 0;
    let divisible_by_6 = file_size % 6 == 0;

    let chosen_bps = if divisible_by_3 && !divisible_by_2 {
        3
    } else if divisible_by_3 && best24 < best16 * 0.75 {
        3
    } else {
        2
    };

    let full_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem_lower = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    if SplitStereoDetector::split_channel_role(&full_name).is_some()
        || stem_lower.ends_with("_m")
        || stem_lower.contains("mono")
    {
        return SD2AudioFormat::new(chosen_bps, default_sample_rate, 1);
    }

    let chosen_channels = if chosen_bps == 2 {
        if !divisible_by_4 {
            1
        } else if score16_stereo <= score16_mono * 1.05 {
            2
        } else {
            1
        }
    } else if !divisible_by_6 {
        1
    } else if score24_stereo <= score24_mono * 1.05 {
        2
    } else {
        1
    };

    SD2AudioFormat::new(chosen_bps, default_sample_rate, chosen_channels)
}

fn smoothness_score_16be(bytes: &[u8], channels: usize) -> f64 {
    let step = 2 * channels;
    let count = bytes.len() / step;
    if count <= 10 {
        return f64::MAX;
    }
    let mut total_diff = 0.0;
    let mut total_abs = 0.0;
    for i in 1..count {
        let p = (i - 1) * step;
        let c = i * step;
        let prev = i16::from_be_bytes([bytes[p], bytes[p + 1]]) as f64;
        let curr = i16::from_be_bytes([bytes[c], bytes[c + 1]]) as f64;
        total_diff += (curr - prev).abs() / 32768.0;
        total_abs += curr.abs() / 32768.0;
    }
    if total_abs <= 0.0001 {
        1.0
    } else {
        total_diff / total_abs
    }
}

fn smoothness_score_24be(bytes: &[u8], channels: usize) -> f64 {
    let step = 3 * channels;
    let count = bytes.len() / step;
    if count <= 10 {
        return f64::MAX;
    }
    let mut total_diff = 0.0;
    let mut total_abs = 0.0;
    for i in 1..count {
        let p = (i - 1) * step;
        let c = i * step;
        let prev = (((bytes[p] as i8) as i32) << 16
            | ((bytes[p + 1] as i32) << 8)
            | (bytes[p + 2] as i32)) as f64;
        let curr = (((bytes[c] as i8) as i32) << 16
            | ((bytes[c + 1] as i32) << 8)
            | (bytes[c + 2] as i32)) as f64;
        total_diff += (curr - prev).abs() / 8_388_608.0;
        total_abs += curr.abs() / 8_388_608.0;
    }
    if total_abs <= 0.0001 {
        1.0
    } else {
        total_diff / total_abs
    }
}

fn decode_mac_roman(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[inline]
fn read_u16_be(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

#[inline]
fn read_u32_be(data: &[u8], offset: usize) -> Option<u32> {
    let slice = data.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

// MARK: - Motore di Conversione Bit-Perfect SD2 -> WAV

pub struct SD2ToWAVConverter;

impl SD2ToWAVConverter {
    pub fn convert_single_file<F>(
        info: &SD2FileInfo,
        output_path: &Path,
        preserve_timestamps: bool,
        mut progress_handler: F,
    ) -> Result<(), String>
    where
        F: FnMut(f64),
    {
        let format = info.format;
        let bps = format.bytes_per_sample;
        let channels = format.channels as usize;
        let bytes_per_frame = bps * channels;
        let total_frames = info.total_frames();
        let pcm_byte_size = total_frames * (bytes_per_frame as u64);

        if pcm_byte_size == 0 {
            return Err("Il file non contiene dati audio validi / Empty audio data.".to_string());
        }

        let mut in_file = File::open(&info.path)
            .map_err(|e| format!("Cannot read {}: {}", info.file_name(), e))?;

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
        let mut out_file = File::create(output_path)
            .map_err(|e| format!("Cannot create {}: {}", output_path.display(), e))?;

        let header = Self::build_wav_header(
            pcm_byte_size,
            format.sample_rate,
            format.channels,
            bps as u16,
        );
        out_file
            .write_all(&header)
            .map_err(|e| format!("Write error: {}", e))?;

        in_file
            .seek(SeekFrom::Start(info.data_offset))
            .map_err(|e| format!("Seek error: {}", e))?;

        let frames_per_chunk = ((1024 * 1024) / bytes_per_frame).max(1);
        let chunk_byte_size = frames_per_chunk * bytes_per_frame;
        let mut raw_buf = vec![0u8; chunk_byte_size];
        let mut out_buf = vec![0u8; chunk_byte_size];

        let mut remaining = pcm_byte_size;
        let mut processed = 0u64;

        while remaining > 0 {
            let to_read = (chunk_byte_size as u64).min(remaining) as usize;
            let n = read_full_or_eof(&mut in_file, &mut raw_buf[..to_read])
                .map_err(|e| format!("Read error: {}", e))?;
            if n == 0 {
                break;
            }
            let aligned = (n / bps) * bps;
            if aligned == 0 {
                break;
            }
            Self::convert_be_pcm_to_wav_le_into(&raw_buf[..aligned], &mut out_buf[..aligned], bps);
            out_file
                .write_all(&out_buf[..aligned])
                .map_err(|e| format!("Write error: {}", e))?;

            remaining -= aligned as u64;
            processed += aligned as u64;
            progress_handler(processed as f64 / pcm_byte_size as f64);
        }

        out_file
            .flush()
            .map_err(|e| format!("Flush error: {}", e))?;
        drop(out_file);

        if preserve_timestamps {
            copy_file_timestamps(&info.path, output_path);
        }
        Ok(())
    }

    pub fn convert_split_stereo_pair<F>(
        left_info: &SD2FileInfo,
        right_info: &SD2FileInfo,
        output_path: &Path,
        preserve_timestamps: bool,
        mut progress_handler: F,
    ) -> Result<(), String>
    where
        F: FnMut(f64),
    {
        let bps = left_info.format.bytes_per_sample;
        let sample_rate = left_info.format.sample_rate;

        if right_info.format.bytes_per_sample != bps {
            return Err(format!(
                "Bit depth mismatch between L ({}-bit) and R ({}-bit)",
                bps * 8,
                right_info.format.bits_per_sample()
            ));
        }

        let left_frames = left_info.data_byte_count / (bps as u64);
        let right_frames = right_info.data_byte_count / (bps as u64);
        let total_frames = left_frames.min(right_frames);
        let output_channels: u16 = 2;
        let output_bytes_per_frame = (bps as u64) * 2;
        let total_output_pcm = total_frames * output_bytes_per_frame;

        if total_output_pcm == 0 {
            return Err("Empty audio data.".to_string());
        }

        let mut left_file = File::open(&left_info.path)
            .map_err(|e| format!("Cannot read {}: {}", left_info.file_name(), e))?;
        let mut right_file = File::open(&right_info.path)
            .map_err(|e| format!("Cannot read {}: {}", right_info.file_name(), e))?;

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder: {}", e))?;
        }
        let mut out_file = File::create(output_path)
            .map_err(|e| format!("Cannot create {}: {}", output_path.display(), e))?;

        let header =
            Self::build_wav_header(total_output_pcm, sample_rate, output_channels, bps as u16);
        out_file
            .write_all(&header)
            .map_err(|e| format!("Write error: {}", e))?;

        left_file
            .seek(SeekFrom::Start(left_info.data_offset))
            .map_err(|e| format!("Seek error: {}", e))?;
        right_file
            .seek(SeekFrom::Start(right_info.data_offset))
            .map_err(|e| format!("Seek error: {}", e))?;

        let frames_per_chunk = ((512 * 1024) / bps).max(1);
        let in_chunk_bytes = frames_per_chunk * bps;
        let mut left_buf = vec![0u8; in_chunk_bytes];
        let mut right_buf = vec![0u8; in_chunk_bytes];
        let mut out_buf = vec![0u8; in_chunk_bytes * 2];

        let mut remaining_frames = total_frames;
        let mut processed_frames = 0u64;

        while remaining_frames > 0 {
            let frames_to_read = (frames_per_chunk as u64).min(remaining_frames) as usize;
            let bytes_to_read = frames_to_read * bps;

            let ln = read_full_or_eof(&mut left_file, &mut left_buf[..bytes_to_read])
                .map_err(|e| format!("Read L error: {}", e))?;
            let rn = read_full_or_eof(&mut right_file, &mut right_buf[..bytes_to_read])
                .map_err(|e| format!("Read R error: {}", e))?;

            let actual_frames = ln.min(rn) / bps;
            if actual_frames == 0 {
                break;
            }

            let out_len = actual_frames * bps * 2;
            Self::interleave_and_convert_split_stereo(
                &left_buf[..actual_frames * bps],
                &right_buf[..actual_frames * bps],
                &mut out_buf[..out_len],
                actual_frames,
                bps,
            );
            out_file
                .write_all(&out_buf[..out_len])
                .map_err(|e| format!("Write error: {}", e))?;

            remaining_frames -= actual_frames as u64;
            processed_frames += actual_frames as u64;
            progress_handler(processed_frames as f64 / total_frames as f64);
        }

        out_file
            .flush()
            .map_err(|e| format!("Flush error: {}", e))?;
        drop(out_file);

        if preserve_timestamps {
            copy_file_timestamps(&left_info.path, output_path);
        }
        Ok(())
    }

    /// Genera un buffer WAV in memoria (primi `max_seconds` secondi) per l'anteprima audio
    pub fn build_preview_wav_data(
        info: &SD2FileInfo,
        partner_info: Option<&SD2FileInfo>,
        max_seconds: u32,
    ) -> Result<Vec<u8>, String> {
        let format = info.format;
        let bps = format.bytes_per_sample;

        if let Some(right_info) = partner_info {
            let max_frames = (info.data_byte_count / bps as u64)
                .min(right_info.data_byte_count / bps as u64)
                .min((format.sample_rate as u64) * (max_seconds as u64))
                as usize;
            let bytes_to_read = max_frames * bps;
            let mut left_file = File::open(&info.path).map_err(|e| e.to_string())?;
            let mut right_file = File::open(&right_info.path).map_err(|e| e.to_string())?;
            left_file
                .seek(SeekFrom::Start(info.data_offset))
                .map_err(|e| e.to_string())?;
            right_file
                .seek(SeekFrom::Start(right_info.data_offset))
                .map_err(|e| e.to_string())?;

            let mut l_buf = vec![0u8; bytes_to_read];
            let mut r_buf = vec![0u8; bytes_to_read];
            let ln = read_full_or_eof(&mut left_file, &mut l_buf).map_err(|e| e.to_string())?;
            let rn = read_full_or_eof(&mut right_file, &mut r_buf).map_err(|e| e.to_string())?;
            let actual_frames = ln.min(rn) / bps;
            let out_len = actual_frames * bps * 2;

            let mut out_pcm = vec![0u8; out_len];
            Self::interleave_and_convert_split_stereo(
                &l_buf[..actual_frames * bps],
                &r_buf[..actual_frames * bps],
                &mut out_pcm,
                actual_frames,
                bps,
            );

            let mut wav = Self::build_wav_header(out_len as u64, format.sample_rate, 2, bps as u16);
            wav.extend_from_slice(&out_pcm);
            Ok(wav)
        } else {
            let bytes_per_frame = (bps * (format.channels as usize)).max(1);
            let max_frames = info
                .total_frames()
                .min((format.sample_rate as u64) * (max_seconds as u64))
                as usize;
            let bytes_to_read = max_frames * bytes_per_frame;

            let mut file = File::open(&info.path).map_err(|e| e.to_string())?;
            file.seek(SeekFrom::Start(info.data_offset))
                .map_err(|e| e.to_string())?;

            let mut raw = vec![0u8; bytes_to_read];
            let n = read_full_or_eof(&mut file, &mut raw).map_err(|e| e.to_string())?;
            let aligned = (n / bytes_per_frame) * bytes_per_frame;
            let mut converted = vec![0u8; aligned];
            Self::convert_be_pcm_to_wav_le_into(&raw[..aligned], &mut converted, bps);

            let mut wav = Self::build_wav_header(
                aligned as u64,
                format.sample_rate,
                format.channels,
                bps as u16,
            );
            wav.extend_from_slice(&converted);
            Ok(wav)
        }
    }

    pub fn convert_be_pcm_to_wav_le_into(src: &[u8], dst: &mut [u8], bps: usize) {
        let count = src.len().min(dst.len());
        match bps {
            1 => {
                // SD2 8-bit è Signed (-128..127); WAV 8-bit è Unsigned (0..255)
                for i in 0..count {
                    dst[i] = src[i] ^ 0x80;
                }
            }
            2 => {
                let mut i = 0;
                while i + 1 < count {
                    dst[i] = src[i + 1];
                    dst[i + 1] = src[i];
                    i += 2;
                }
            }
            3 => {
                let mut i = 0;
                while i + 2 < count {
                    dst[i] = src[i + 2];
                    dst[i + 1] = src[i + 1];
                    dst[i + 2] = src[i];
                    i += 3;
                }
            }
            4 => {
                let mut i = 0;
                while i + 3 < count {
                    dst[i] = src[i + 3];
                    dst[i + 1] = src[i + 2];
                    dst[i + 2] = src[i + 1];
                    dst[i + 3] = src[i];
                    i += 4;
                }
            }
            _ => dst[..count].copy_from_slice(&src[..count]),
        }
    }

    fn interleave_and_convert_split_stereo(
        left: &[u8],
        right: &[u8],
        dst: &mut [u8],
        frames: usize,
        bps: usize,
    ) {
        match bps {
            1 => {
                for f in 0..frames {
                    let o = f * 2;
                    dst[o] = left[f] ^ 0x80;
                    dst[o + 1] = right[f] ^ 0x80;
                }
            }
            2 => {
                for f in 0..frames {
                    let i = f * 2;
                    let o = f * 4;
                    dst[o] = left[i + 1];
                    dst[o + 1] = left[i];
                    dst[o + 2] = right[i + 1];
                    dst[o + 3] = right[i];
                }
            }
            3 => {
                for f in 0..frames {
                    let i = f * 3;
                    let o = f * 6;
                    dst[o] = left[i + 2];
                    dst[o + 1] = left[i + 1];
                    dst[o + 2] = left[i];
                    dst[o + 3] = right[i + 2];
                    dst[o + 4] = right[i + 1];
                    dst[o + 5] = right[i];
                }
            }
            4 => {
                for f in 0..frames {
                    let i = f * 4;
                    let o = f * 8;
                    dst[o] = left[i + 3];
                    dst[o + 1] = left[i + 2];
                    dst[o + 2] = left[i + 1];
                    dst[o + 3] = left[i];
                    dst[o + 4] = right[i + 3];
                    dst[o + 5] = right[i + 2];
                    dst[o + 6] = right[i + 1];
                    dst[o + 7] = right[i];
                }
            }
            _ => {}
        }
    }

    pub fn build_wav_header(
        pcm_data_length: u64,
        sample_rate: u32,
        channels: u16,
        bytes_per_sample: u16,
    ) -> Vec<u8> {
        let block_align = channels * bytes_per_sample;
        let byte_rate = sample_rate * (block_align as u32);
        let bits_per_sample = bytes_per_sample * 8;

        // Se supera i 4 GB -> RF64 (EBU Tech 3306)
        if pcm_data_length + 36 > u32::MAX as u64 {
            let mut h = Vec::with_capacity(80);
            let total_riff_size = pcm_data_length + 72;
            h.extend_from_slice(b"RF64");
            h.extend_from_slice(&u32::MAX.to_le_bytes());
            h.extend_from_slice(b"WAVE");

            h.extend_from_slice(b"ds64");
            h.extend_from_slice(&28u32.to_le_bytes());
            h.extend_from_slice(&total_riff_size.to_le_bytes());
            h.extend_from_slice(&pcm_data_length.to_le_bytes());
            let sample_frames = pcm_data_length / (block_align.max(1) as u64);
            h.extend_from_slice(&sample_frames.to_le_bytes());
            h.extend_from_slice(&0u32.to_le_bytes());

            h.extend_from_slice(b"fmt ");
            h.extend_from_slice(&16u32.to_le_bytes());
            h.extend_from_slice(&1u16.to_le_bytes());
            h.extend_from_slice(&channels.to_le_bytes());
            h.extend_from_slice(&sample_rate.to_le_bytes());
            h.extend_from_slice(&byte_rate.to_le_bytes());
            h.extend_from_slice(&block_align.to_le_bytes());
            h.extend_from_slice(&bits_per_sample.to_le_bytes());

            h.extend_from_slice(b"data");
            h.extend_from_slice(&u32::MAX.to_le_bytes());
            return h;
        }

        let mut h = Vec::with_capacity(44);
        let riff_chunk_size = (pcm_data_length + 36) as u32;
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&riff_chunk_size.to_le_bytes());
        h.extend_from_slice(b"WAVE");

        h.extend_from_slice(b"fmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&channels.to_le_bytes());
        h.extend_from_slice(&sample_rate.to_le_bytes());
        h.extend_from_slice(&byte_rate.to_le_bytes());
        h.extend_from_slice(&block_align.to_le_bytes());
        h.extend_from_slice(&bits_per_sample.to_le_bytes());

        h.extend_from_slice(b"data");
        h.extend_from_slice(&(pcm_data_length as u32).to_le_bytes());
        h
    }
}

fn read_full_or_eof(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        let n = file.read(&mut buf[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    Ok(total)
}

fn copy_file_timestamps(src: &Path, dst: &Path) {
    if let Ok(meta) = fs::metadata(src) {
        if let Ok(mtime) = meta.modified() {
            if let Ok(file) = File::options().write(true).open(dst) {
                let times = FileTimes::new().set_modified(mtime);
                let _ = file.set_times(times);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_stereo_patterns() {
        let m1 = SplitStereoDetector::split_channel_role("Chitarra_Split.L.sd2").unwrap();
        assert_eq!(m1.base_title, "Chitarra_Split");
        assert_eq!(m1.role, SplitChannelRole::Left);

        let m2 = SplitStereoDetector::split_channel_role("Chitarra_Split.R.sd2").unwrap();
        assert_eq!(m2.base_title, "Chitarra_Split");
        assert_eq!(m2.role, SplitChannelRole::Right);

        let m3 = SplitStereoDetector::split_channel_role("Vocal_R.sd2").unwrap();
        assert_eq!(m3.base_title, "Vocal");
        assert_eq!(m3.role, SplitChannelRole::Right);
    }

    #[test]
    fn test_wav_header_standard_and_rf64() {
        let h = SD2ToWAVConverter::build_wav_header(1000, 48000, 2, 3);
        assert_eq!(h.len(), 44);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(&h[8..12], b"WAVE");
        assert_eq!(&h[36..40], b"data");

        let big = SD2ToWAVConverter::build_wav_header(5_000_000_000, 96000, 2, 3);
        assert_eq!(big.len(), 80);
        assert_eq!(&big[0..4], b"RF64");
        assert_eq!(&big[12..16], b"ds64");
    }

    #[test]
    fn test_bit_perfect_against_sample_sd2_files() {
        let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Esempi_SD2");
        if !samples_dir.exists() {
            return;
        }

        // 1. Synth_Stereo_24bit_48kHz.sd2 -> bit-perfect match with Synth_Stereo_24bit_48kHz.wav
        let synth_sd2 = samples_dir.join("Synth_Stereo_24bit_48kHz.sd2");
        let synth_ref = samples_dir.join("Synth_Stereo_24bit_48kHz.wav");
        if synth_sd2.exists() && synth_ref.exists() {
            let info = SD2Parser::analyze(&synth_sd2, 44100).unwrap();
            assert_eq!(info.format.sample_rate, 48000);
            assert_eq!(info.format.bytes_per_sample, 3);
            assert_eq!(info.format.channels, 2);

            let out = std::env::temp_dir().join("sd2_test_synth.wav");
            SD2ToWAVConverter::convert_single_file(&info, &out, false, |_| {}).unwrap();
            assert_eq!(fs::read(&out).unwrap(), fs::read(&synth_ref).unwrap());
            let _ = fs::remove_file(&out);
        }

        // 2. Chitarra_Split.L.sd2 + Chitarra_Split.R.sd2 -> bit-perfect match with Chitarra_Split.wav
        let left_sd2 = samples_dir.join("Chitarra_Split.L.sd2");
        let right_sd2 = samples_dir.join("Chitarra_Split.R.sd2");
        let split_ref = samples_dir.join("Chitarra_Split.wav");
        if left_sd2.exists() && right_sd2.exists() && split_ref.exists() {
            let l_info = SD2Parser::analyze(&left_sd2, 44100).unwrap();
            let r_info = SD2Parser::analyze(&right_sd2, 44100).unwrap();
            assert_eq!(l_info.format.channels, 1);
            assert_eq!(r_info.format.channels, 1);

            let out = std::env::temp_dir().join("sd2_test_split.wav");
            SD2ToWAVConverter::convert_split_stereo_pair(&l_info, &r_info, &out, false, |_| {})
                .unwrap();
            assert_eq!(fs::read(&out).unwrap(), fs::read(&split_ref).unwrap());
            let _ = fs::remove_file(&out);
        }

        // 3. Piano_AppleDouble_16bit_44kHz.sd2 -> AppleDouble ._ parsing
        let piano_sd2 = samples_dir.join("Piano_AppleDouble_16bit_44kHz.sd2");
        if piano_sd2.exists() {
            let info = SD2Parser::analyze(&piano_sd2, 48000).unwrap();
            assert_eq!(info.format.sample_rate, 44100);
            assert_eq!(info.format.bytes_per_sample, 2);
            assert!(info.metadata_source.has_original_metadata());
        }
    }
}
