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

/// Modalità di esportazione metadati DAW nei file WAV generati
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WAVMetadataMode {
    /// Automatico intelligente: scrive BWF `bext` se presente un timestamp/commento SD2, più `cue`/`LIST` e `smpl`
    Auto,
    /// Forza sempre il chunk Broadcast WAV (`bext`) anche senza `ddRL` (usa TimeReference = 0 + data file)
    ForceBwf,
    /// Solo PCM puro senza chunk metadati aggiuntivi
    Off,
}

impl WAVMetadataMode {
    pub fn from_cli_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "bwf" | "force" | "force-bwf" | "always" => Some(Self::ForceBwf),
            "off" | "none" | "pcm" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ForceBwf => "bwf",
            Self::Off => "off",
        }
    }
}

/// Tipo di loop audio estratto dalla risorsa SD2 `'sdLL'`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SD2LoopType {
    /// Loop avanti standard (`LoopSense == 117` -> WAV `smpl` type `0`)
    Forward,
    /// Loop ping-pong / alternato (`LoopSense == 118` -> WAV `smpl` type `1`)
    Alternating,
}

impl SD2LoopType {
    pub fn wav_smpl_type(self) -> u32 {
        match self {
            Self::Forward => 0,
            Self::Alternating => 1,
        }
    }
}

/// Regione estratta dalla risorsa Digidesign `'ddRL'`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SD2Region {
    pub id: u32,
    pub start_frame: u32,
    pub stop_frame: u32,
    pub sync_frame: u32,
    pub name: String,
}

impl SD2Region {
    pub fn frame_length(&self) -> u32 {
        self.stop_frame.saturating_sub(self.start_frame)
    }
}

/// Marker estratto dalla risorsa Sound Designer II `'sdML'`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SD2Marker {
    pub id: u16,
    pub position: u32,
    pub is_text: bool,
    pub name: String,
}

/// Loop audio estratto dalla risorsa Sound Designer II `'sdLL'`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SD2Loop {
    pub index: u16,
    pub start_frame: u32,
    pub end_frame: u32,
    pub loop_type: SD2LoopType,
    pub channel: u16,
}

/// Metadati DAW completi estratti dal Resource Fork SD2 (`ddRL`, `sdML`, `sdLL`, `sdDD`, `STR 2356`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SD2RichMetadata {
    /// Original Time Stamp in campioni dalla mezzanotte (da `ddRL`)
    pub original_time_stamp: Option<u64>,
    /// User Time Stamp in campioni dalla mezzanotte (da `ddRL`)
    pub user_time_stamp: Option<u64>,
    /// Sotto-regioni (esclusa la whole-file region 0..fine) da `ddRL`
    pub regions: Vec<SD2Region>,
    /// Marker / locator da `sdML`
    pub markers: Vec<SD2Marker>,
    /// Loop audio da `sdLL`
    pub loops: Vec<SD2Loop>,
    /// Commento documento da `sdDD`
    pub comment: Option<String>,
    /// Nota MIDI root da `'STR '` ID 2356 (`midi-note`)
    pub midi_note: Option<u8>,
    /// Avviso non bloccante se una coppia Split Stereo (.L/.R) ha timestamp BWF differenti
    pub split_timestamp_mismatch: Option<(u64, u64)>,
}

impl SD2RichMetadata {
    /// Precedenza: Original TimeStamp, con fallback a User TimeStamp se 0/assente
    pub fn effective_time_reference(&self) -> Option<u64> {
        self.original_time_stamp
            .filter(|&v| v > 0)
            .or_else(|| self.user_time_stamp.filter(|&v| v > 0))
    }

    pub fn has_bext_source_data(&self) -> bool {
        self.effective_time_reference().is_some()
            || self
                .comment
                .as_deref()
                .map(|c| !c.trim().is_empty())
                .unwrap_or(false)
    }

    pub fn has_any_daw_metadata(&self) -> bool {
        self.has_bext_source_data()
            || !self.regions.is_empty()
            || !self.markers.is_empty()
            || !self.loops.is_empty()
    }

    /// Filtra via eventuali whole-file region che coprono [0..total_frames]
    pub fn filter_whole_file_regions(&mut self, total_frames: u64) {
        self.regions.retain(|r| {
            if r.id == 0 || r.stop_frame <= r.start_frame {
                return false;
            }
            if total_frames > 0 && r.start_frame == 0 && (r.stop_frame as u64) >= total_frames {
                return false;
            }
            true
        });
    }

    /// Unisce i metadati di una coppia Split Stereo (.L + .R):
    /// priorità a `.L`, fallback automatico a `.R` se `.L` è privo di un metadato,
    /// e segnala `split_timestamp_mismatch` se entrambi hanno timestamp diversi.
    pub fn merge_split_stereo(left: &Self, right: &Self) -> Self {
        let l_ts = left.effective_time_reference();
        let r_ts = right.effective_time_reference();
        let mismatch = match (l_ts, r_ts) {
            (Some(l), Some(r)) if l != r => Some((l, r)),
            _ => None,
        };

        let (original_time_stamp, user_time_stamp) = if l_ts.is_some() {
            (left.original_time_stamp, left.user_time_stamp)
        } else {
            (right.original_time_stamp, right.user_time_stamp)
        };

        let regions = if !left.regions.is_empty() {
            left.regions.clone()
        } else {
            right.regions.clone()
        };
        let markers = if !left.markers.is_empty() {
            left.markers.clone()
        } else {
            right.markers.clone()
        };
        let loops = if !left.loops.is_empty() {
            left.loops.clone()
        } else {
            right.loops.clone()
        };
        let comment = left
            .comment
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| right.comment.clone().filter(|s| !s.trim().is_empty()));
        let midi_note = left.midi_note.or(right.midi_note);

        Self {
            original_time_stamp,
            user_time_stamp,
            regions,
            markers,
            loops,
            comment,
            midi_note,
            split_timestamp_mismatch: mismatch,
        }
    }
}

/// Formatta una posizione in campioni come `HH:MM:SS.mmm`
pub fn format_samples_as_timecode(samples: u64, sample_rate: u32) -> String {
    if sample_rate == 0 {
        return "00:00:00.000".to_string();
    }
    let total_ms = ((samples as f64 / sample_rate as f64) * 1000.0).round() as u64;
    let hours = total_ms / 3_600_000;
    let mins = (total_ms / 60_000) % 60;
    let secs = (total_ms / 1_000) % 60;
    let ms = total_ms % 1_000;
    format!("{:02}:{:02}:{:02}.{:03}", hours, mins, secs, ms)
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
    /// Metadati DAW estratti da ddRL, sdML, sdLL, sdDD
    pub rich_metadata: SD2RichMetadata,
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
            if let Some((format, extra_info, mut rich_metadata)) =
                Self::parse_resource_map_for_sd2_full(&rsrc_data)
            {
                let mut info = SD2FileInfo {
                    path: path.to_path_buf(),
                    format,
                    metadata_source: SD2MetadataSource::ResourceFork,
                    data_offset: 0,
                    data_byte_count: file_size,
                    mac_file_type: Some("Sd2f".to_string()),
                    mac_creator: None,
                    extra_info,
                    rich_metadata: SD2RichMetadata::default(),
                };
                rich_metadata.filter_whole_file_regions(info.total_frames());
                info.rich_metadata = rich_metadata;
                return Ok(info);
            }
        }

        // 2. Tentativo lettura file AppleDouble sidecar (._filename o __MACOSX/._filename)
        if let Some(ad) = read_apple_double_sidecar(path) {
            if let Some((format, extra_info, mut rich_metadata)) =
                Self::parse_resource_map_for_sd2_full(&ad.resource_fork)
            {
                let mut info = SD2FileInfo {
                    path: path.to_path_buf(),
                    format,
                    metadata_source: SD2MetadataSource::AppleDouble,
                    data_offset: 0,
                    data_byte_count: file_size,
                    mac_file_type: ad.file_type.or_else(|| Some("Sd2f".to_string())),
                    mac_creator: ad.creator,
                    extra_info,
                    rich_metadata: SD2RichMetadata::default(),
                };
                rich_metadata.filter_whole_file_regions(info.total_frames());
                info.rich_metadata = rich_metadata;
                return Ok(info);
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
            rich_metadata: SD2RichMetadata::default(),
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
    pub fn parse_resource_map_for_sd2(rsrc: &[u8]) -> Option<(SD2AudioFormat, Option<String>)> {
        Self::parse_resource_map_for_sd2_full(rsrc).map(|(fmt, extra, _)| (fmt, extra))
    }

    /// Analizza il Resource Fork Mac OS estraendo:
    /// - `'STR '` ID 1000 ("sample-size"), 1001 ("sample-rate"), 1002 ("channels"), 2356 ("midi-note")
    /// - `'ddRL'` (Digidesign Region List: timestamp originale/utente e sotto-regioni Pro Tools)
    /// - `'sdML'` (Sound Designer II Marker List: marker numerici e testuali)
    /// - `'sdLL'` (Sound Designer II Loop List: loop forward / ping-pong)
    /// - `'sdDD'` (Document Data: commento documento)
    pub fn parse_resource_map_for_sd2_full(
        rsrc: &[u8],
    ) -> Option<(SD2AudioFormat, Option<String>, SD2RichMetadata)> {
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
        let mut ddrl_payload: Option<&[u8]> = None;
        let mut sdml_payload: Option<&[u8]> = None;
        let mut sdll_payload: Option<&[u8]> = None;
        let mut sddd_payload: Option<&[u8]> = None;

        let mut type_cursor = type_list_offset + 2;
        for _ in 0..num_types {
            if type_cursor + 8 > rsrc.len() {
                break;
            }
            let type_code = decode_mac_roman(&rsrc[type_cursor..type_cursor + 4]);
            let num_res_minus_1 = read_u16_be(rsrc, type_cursor + 4)? as usize;
            let ref_list_rel_offset = read_u16_be(rsrc, type_cursor + 6)? as usize;
            type_cursor += 8;

            if matches!(type_code.as_str(), "sdDD" | "sdRL" | "ddRL" | "sdML" | "sdLL") {
                has_sd2_specific = true;
            }

            if !matches!(
                type_code.as_str(),
                "STR " | "ddRL" | "sdML" | "sdLL" | "sdDD"
            ) {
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
                let payload = &rsrc[payload_start..payload_start + res_length];

                match type_code.as_str() {
                    "STR " => {
                        let str_len = payload[0] as usize;
                        let actual_len = str_len.min(res_length.saturating_sub(1));
                        if actual_len == 0 {
                            continue;
                        }
                        let value = decode_mac_roman(&payload[1..1 + actual_len])
                            .trim()
                            .to_string();
                        str_by_id.insert(res_id, value.clone());

                        if name_rel_offset >= 0 {
                            if let Some(abs_name_pos) =
                                name_list_offset.checked_add(name_rel_offset as usize)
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
                    "ddRL" => {
                        if ddrl_payload.is_none() || res_id == 1000 {
                            ddrl_payload = Some(payload);
                        }
                    }
                    "sdML" => {
                        if sdml_payload.is_none() || res_id == 1000 {
                            sdml_payload = Some(payload);
                        }
                    }
                    "sdLL" => {
                        if sdll_payload.is_none() || res_id == 1000 {
                            sdll_payload = Some(payload);
                        }
                    }
                    "sdDD" => {
                        if sddd_payload.is_none() || res_id == 1000 {
                            sddd_payload = Some(payload);
                        }
                    }
                    _ => {}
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

        let mut rich = SD2RichMetadata::default();
        if let Some(midi_str) = str_by_name
            .get("midi-note")
            .or_else(|| str_by_id.get(&2356))
        {
            if let Ok(note) = midi_str.parse::<u8>() {
                if note <= 127 {
                    rich.midi_note = Some(note);
                }
            }
        }
        if let Some(payload) = ddrl_payload {
            parse_ddrl_resource(payload, parsed_sample_rate, &mut rich);
        }
        if let Some(payload) = sdml_payload {
            parse_sdml_resource(payload, &mut rich);
        }
        if let Some(payload) = sdll_payload {
            parse_sdll_resource(payload, &mut rich);
        }
        if let Some(payload) = sddd_payload {
            parse_sddd_resource(payload, &mut rich);
        }

        let extra = if has_sd2_specific {
            "Risorse SD2 complete (STR + ddRL/sdML/sdLL/sdDD)".to_string()
        } else {
            "Risorse STR 1000/1001/1002".to_string()
        };
        Some((format, Some(extra), rich))
    }
}

/// Parsing risorsa `'ddRL'` (Digidesign Region List, ID 1000):
/// Header: `i16 VersionNumber`, `u32 HeaderSize` (bytes dopo i primi 6), `u32 RegionSize` (tipicamente 56 / 0x38),
///         `u32 ResourceDate`, `u32 NextID`.
/// Ogni `RegionRec`: `u32 RegionID`, `u32 StartFrame`, `u32 StopFrame`, `u32 SynchFrame`,
///                   `u32 TimeStampMS (Original)`, `u32 TimeStampLS (User)`, `Str31 RegionName` (32 byte).
fn parse_ddrl_resource(payload: &[u8], sample_rate: u32, out: &mut SD2RichMetadata) {
    if payload.len() < 10 {
        return;
    }
    let header_size = match read_u32_be(payload, 2) {
        Some(v) => v as usize,
        None => return,
    };
    let region_size = match read_u32_be(payload, 6) {
        Some(v) if v >= 24 => v as usize,
        _ => return,
    };
    let mut pos = match 6usize.checked_add(header_size) {
        Some(v) if v <= payload.len() => v,
        _ => return,
    };

    while pos + region_size <= payload.len() {
        let rec = &payload[pos..pos + region_size];
        let region_id = read_u32_be(rec, 0).unwrap_or(0);
        let start_frame = read_u32_be(rec, 4).unwrap_or(0);
        let stop_frame = read_u32_be(rec, 8).unwrap_or(0);
        let sync_frame = read_u32_be(rec, 12).unwrap_or(0);
        let ts_a = read_u32_be(rec, 16).unwrap_or(0);
        let ts_b = read_u32_be(rec, 20).unwrap_or(0);

        let name = if region_size >= 26 {
            let max_chars = (region_size - 25).min(31);
            let name_len = (rec[24] as usize).min(max_chars);
            decode_mac_roman(&rec[25..25 + name_len]).trim().to_string()
        } else {
            String::new()
        };

        let (orig_ts, user_ts) = decode_ddrl_timestamps(ts_a, ts_b, sample_rate);
        if region_id == 0 {
            if orig_ts.is_some() {
                out.original_time_stamp = orig_ts;
            }
            if user_ts.is_some() {
                out.user_time_stamp = user_ts;
            }
        } else {
            // Fallback: se la whole-file region non ha timestamp, usa il primo timestamp valido trovato
            if out.original_time_stamp.is_none() && orig_ts.is_some() {
                out.original_time_stamp = orig_ts;
            }
            if out.user_time_stamp.is_none() && user_ts.is_some() {
                out.user_time_stamp = user_ts;
            }
            if stop_frame > start_frame {
                out.regions.push(SD2Region {
                    id: region_id,
                    start_frame,
                    stop_frame,
                    sync_frame,
                    name,
                });
            }
        }

        pos += region_size;
    }
}

/// Decodifica i due campi `u32` a offset +16/+20 del record `ddRL`:
/// - Pro Tools memorizza `OriginalTimeStamp` (+16) e `UserTimeStamp` (+20) in campioni dalla mezzanotte.
/// - Su sample rate > 48 kHz con timestamp 64-bit (`ts_a <= 16` e `ts_b > 1_000_000`) supporta anche la coppia MS/LS 64-bit.
fn decode_ddrl_timestamps(ts_a: u32, ts_b: u32, sample_rate: u32) -> (Option<u64>, Option<u64>) {
    match (ts_a, ts_b) {
        (0, 0) => (None, None),
        (0, b) => (None, Some(b as u64)),
        (a, 0) => (Some(a as u64), None),
        (a, b) => {
            if sample_rate > 48_000 && a <= 16 && b > 1_000_000 {
                let combined = ((a as u64) << 32) | (b as u64);
                (Some(combined), None)
            } else {
                (Some(a as u64), Some(b as u64))
            }
        }
    }
}

/// Parsing risorsa `'sdML'` (Sound Designer II Marker List, ID 1000):
/// Header (8 byte): `i16 Version`, `i32 MarkerOffset`, `u16 NumMarkers`.
/// Ogni `MarkerRecord`: `i16 MarkerType0`, `i16 MarkerType1`, `u32 Position`, `u32 Text(0)`,
///                      `i16 CursorID`, `u16 MarkerID`, `u32 TextLength`, `TheText[TextLength]`.
fn parse_sdml_resource(payload: &[u8], out: &mut SD2RichMetadata) {
    if payload.len() < 8 {
        return;
    }
    let num_markers = match read_u16_be(payload, 6) {
        Some(n) => n as usize,
        None => return,
    };
    let mut pos = 8usize;
    for _ in 0..num_markers {
        if pos + 20 > payload.len() {
            break;
        }
        let marker_type = read_u16_be(payload, pos).unwrap_or(1) as i16;
        let position = read_u32_be(payload, pos + 4).unwrap_or(0);
        let marker_id = read_u16_be(payload, pos + 14).unwrap_or(0);
        let text_len = read_u32_be(payload, pos + 16).unwrap_or(0) as usize;
        pos += 20;

        if pos.checked_add(text_len).map_or(true, |end| end > payload.len()) {
            break;
        }
        let mut name = decode_mac_roman(&payload[pos..pos + text_len])
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_string();
        pos += text_len;

        if name.is_empty() {
            name = format!("Marker {}", marker_id);
        }
        out.markers.push(SD2Marker {
            id: marker_id,
            position,
            is_text: marker_type == 2,
            name,
        });
    }
}

/// Parsing risorsa `'sdLL'` (Sound Designer II Loop List, ID 1000):
/// Header (8 byte): `i16 Version`, `i16 HScale`, `i16 VScale`, `u16 NumLoops`.
/// Ogni `LoopRecord` (14 byte): `u32 LoopStart`, `u32 LoopEnd`, `u16 LoopIndex`, `u16 LoopSense`, `u16 Channel`.
fn parse_sdll_resource(payload: &[u8], out: &mut SD2RichMetadata) {
    if payload.len() < 8 {
        return;
    }
    let num_loops = match read_u16_be(payload, 6) {
        Some(n) => n as usize,
        None => return,
    };
    let mut pos = 8usize;
    for _ in 0..num_loops {
        if pos + 14 > payload.len() {
            break;
        }
        let start_frame = read_u32_be(payload, pos).unwrap_or(0);
        let end_frame = read_u32_be(payload, pos + 4).unwrap_or(0);
        let index = read_u16_be(payload, pos + 8).unwrap_or(1);
        let sense = read_u16_be(payload, pos + 10).unwrap_or(117);
        let channel = read_u16_be(payload, pos + 12).unwrap_or(0);
        pos += 14;

        if end_frame > start_frame {
            let loop_type = if sense == 118 {
                SD2LoopType::Alternating
            } else {
                SD2LoopType::Forward
            };
            out.loops.push(SD2Loop {
                index,
                start_frame,
                end_frame,
                loop_type,
                channel,
            });
        }
    }
}

/// Parsing risorsa `'sdDD'` (Document Data, ID 1000):
/// `Comment` (Str255) inizia a offset 10 (1 byte lunghezza + fino a 255 byte MacRoman).
fn parse_sddd_resource(payload: &[u8], out: &mut SD2RichMetadata) {
    if payload.len() < 12 {
        return;
    }
    let len = (payload[10] as usize).min(payload.len().saturating_sub(11)).min(255);
    if len == 0 {
        return;
    }
    let comment = decode_mac_roman(&payload[11..11 + len])
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_string();
    if !comment.is_empty() {
        out.comment = Some(comment);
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

    if let Some((format, _, mut rich_metadata)) = SD2Parser::parse_resource_map_for_sd2_full(&rsrc_data)
    {
        let mut info = SD2FileInfo {
            path: path.to_path_buf(),
            format,
            metadata_source: SD2MetadataSource::MacBinary,
            data_offset: 128,
            data_byte_count: data_len,
            mac_file_type: file_type,
            mac_creator: file_creator,
            extra_info: Some("Estratto da contenitore MacBinary".to_string()),
            rich_metadata: SD2RichMetadata::default(),
        };
        rich_metadata.filter_whole_file_regions(info.total_frames());
        info.rich_metadata = rich_metadata;
        return Ok(Some(info));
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
        metadata_mode: WAVMetadataMode,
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

        let (pre_chunks, post_chunks) = Self::build_metadata_chunks(
            &info.rich_metadata,
            metadata_mode,
            format.sample_rate,
            total_frames,
            &info.file_name(),
            &info.path,
        );
        let header = Self::build_wav_header_with_chunks(
            pcm_byte_size,
            format.sample_rate,
            format.channels,
            bps as u16,
            &pre_chunks,
            post_chunks.len() as u64,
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

        if !post_chunks.is_empty() {
            if pcm_byte_size % 2 == 1 {
                out_file
                    .write_all(&[0u8])
                    .map_err(|e| format!("Write error: {}", e))?;
            }
            out_file
                .write_all(&post_chunks)
                .map_err(|e| format!("Write error: {}", e))?;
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
        metadata_mode: WAVMetadataMode,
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

        let merged_meta =
            SD2RichMetadata::merge_split_stereo(&left_info.rich_metadata, &right_info.rich_metadata);
        let source_label = output_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| left_info.file_name());
        let (pre_chunks, post_chunks) = Self::build_metadata_chunks(
            &merged_meta,
            metadata_mode,
            sample_rate,
            total_frames,
            &source_label,
            &left_info.path,
        );
        let header = Self::build_wav_header_with_chunks(
            total_output_pcm,
            sample_rate,
            output_channels,
            bps as u16,
            &pre_chunks,
            post_chunks.len() as u64,
        );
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

        if !post_chunks.is_empty() {
            if total_output_pcm % 2 == 1 {
                out_file
                    .write_all(&[0u8])
                    .map_err(|e| format!("Write error: {}", e))?;
            }
            out_file
                .write_all(&post_chunks)
                .map_err(|e| format!("Write error: {}", e))?;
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
        Self::build_wav_header_with_chunks(
            pcm_data_length,
            sample_rate,
            channels,
            bytes_per_sample,
            &[],
            0,
        )
    }

    pub fn build_wav_header_with_chunks(
        pcm_data_length: u64,
        sample_rate: u32,
        channels: u16,
        bytes_per_sample: u16,
        pre_data_chunks: &[u8],
        post_data_byte_len: u64,
    ) -> Vec<u8> {
        let block_align = channels * bytes_per_sample;
        let byte_rate = sample_rate * (block_align as u32);
        let bits_per_sample = bytes_per_sample * 8;

        let data_pad: u64 = if post_data_byte_len > 0 && pcm_data_length % 2 == 1 {
            1
        } else {
            0
        };
        let pre_len = pre_data_chunks.len() as u64;
        let standard_riff_size = 36u64
            .saturating_add(pre_len)
            .saturating_add(pcm_data_length)
            .saturating_add(data_pad)
            .saturating_add(post_data_byte_len);

        // Se supera i 4 GB -> RF64 (EBU Tech 3306)
        if standard_riff_size > u32::MAX as u64 || pcm_data_length > u32::MAX as u64 {
            let mut h = Vec::with_capacity(80 + pre_data_chunks.len());
            let total_riff_size = 72u64
                .saturating_add(pre_len)
                .saturating_add(pcm_data_length)
                .saturating_add(data_pad)
                .saturating_add(post_data_byte_len);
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

            h.extend_from_slice(pre_data_chunks);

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

        let mut h = Vec::with_capacity(44 + pre_data_chunks.len());
        let riff_chunk_size = standard_riff_size as u32;
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&riff_chunk_size.to_le_bytes());
        h.extend_from_slice(b"WAVE");

        h.extend_from_slice(pre_data_chunks);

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

    /// Costruisce i chunk metadati pre-data (`bext`) e post-data (`cue `, `LIST/adtl`, `smpl`)
    /// secondo la modalità `WAVMetadataMode`.
    pub fn build_metadata_chunks(
        meta: &SD2RichMetadata,
        mode: WAVMetadataMode,
        sample_rate: u32,
        total_frames: u64,
        source_name: &str,
        source_path: &Path,
    ) -> (Vec<u8>, Vec<u8>) {
        if mode == WAVMetadataMode::Off {
            return (Vec::new(), Vec::new());
        }

        let mut pre = Vec::new();
        let write_bext = match mode {
            WAVMetadataMode::Auto => meta.has_bext_source_data(),
            WAVMetadataMode::ForceBwf => true,
            WAVMetadataMode::Off => false,
        };
        if write_bext {
            let (date, time) = file_origination_date_time(source_path);
            let time_ref = meta.effective_time_reference().unwrap_or(0);
            let description = meta
                .comment
                .as_deref()
                .filter(|c| !c.trim().is_empty())
                .unwrap_or(source_name);
            pre.extend_from_slice(&Self::build_bext_chunk(description, &date, &time, time_ref));
        }

        let mut post = Vec::new();
        let sub_regions: Vec<&SD2Region> = meta
            .regions
            .iter()
            .filter(|r| {
                r.id != 0
                    && r.stop_frame > r.start_frame
                    && !(total_frames > 0 && r.start_frame == 0 && (r.stop_frame as u64) >= total_frames)
            })
            .collect();

        if !sub_regions.is_empty() || !meta.markers.is_empty() {
            let (cue, list) = Self::build_cue_and_list_chunks(&sub_regions, &meta.markers);
            post.extend_from_slice(&cue);
            post.extend_from_slice(&list);
        }

        if !meta.loops.is_empty() {
            post.extend_from_slice(&Self::build_smpl_chunk(
                &meta.loops,
                sample_rate,
                meta.midi_note.unwrap_or(60),
            ));
        }

        (pre, post)
    }

    /// Costruisce il chunk Broadcast Wave Extension `'bext'` (EBU Tech 3285 v1, 602 byte payload).
    pub fn build_bext_chunk(
        description: &str,
        origination_date: &str,
        origination_time: &str,
        time_reference: u64,
    ) -> Vec<u8> {
        let mut chunk = Vec::with_capacity(610);
        chunk.extend_from_slice(b"bext");
        chunk.extend_from_slice(&602u32.to_le_bytes());

        write_fixed_ascii(&mut chunk, description, 256);
        write_fixed_ascii(&mut chunk, "CQLab SD2 to WAV", 32);

        let ref_compact = format!(
            "CQLAB{}{}",
            origination_date.replace('-', ""),
            origination_time.replace(':', "")
        );
        write_fixed_ascii(&mut chunk, &ref_compact, 32);
        write_fixed_ascii(&mut chunk, origination_date, 10);
        write_fixed_ascii(&mut chunk, origination_time, 8);

        let tr_low = (time_reference & 0xFFFF_FFFF) as u32;
        let tr_high = (time_reference >> 32) as u32;
        chunk.extend_from_slice(&tr_low.to_le_bytes());
        chunk.extend_from_slice(&tr_high.to_le_bytes());
        // Version = 1 (EBU Tech 3285 v1)
        chunk.extend_from_slice(&1u16.to_le_bytes());
        // UMID (64 byte) + Reserved (190 byte) = 254 byte a zero
        chunk.resize(chunk.len() + 254, 0u8);
        chunk
    }

    /// Costruisce i chunk `'cue '` e `'LIST'` (`'adtl'` con `'labl'` e `'ltxt'` per le regioni).
    pub fn build_cue_and_list_chunks(
        regions: &[&SD2Region],
        markers: &[SD2Marker],
    ) -> (Vec<u8>, Vec<u8>) {
        let total_points = regions.len() + markers.len();
        let mut cue_payload = Vec::with_capacity(4 + total_points * 24);
        cue_payload.extend_from_slice(&(total_points as u32).to_le_bytes());

        let mut adtl_body = Vec::new();
        adtl_body.extend_from_slice(b"adtl");

        let mut next_cue_id: u32 = 1;

        for region in regions {
            let cue_id = next_cue_id;
            next_cue_id += 1;
            append_cue_point(&mut cue_payload, cue_id, region.start_frame);

            // 'ltxt' (20 byte payload) per lunghezza regione ("rgn ")
            adtl_body.extend_from_slice(b"ltxt");
            adtl_body.extend_from_slice(&20u32.to_le_bytes());
            adtl_body.extend_from_slice(&cue_id.to_le_bytes());
            adtl_body.extend_from_slice(&region.frame_length().to_le_bytes());
            adtl_body.extend_from_slice(b"rgn ");
            adtl_body.extend_from_slice(&0u16.to_le_bytes()); // country
            adtl_body.extend_from_slice(&0u16.to_le_bytes()); // language
            adtl_body.extend_from_slice(&0u16.to_le_bytes()); // dialect
            adtl_body.extend_from_slice(&0u16.to_le_bytes()); // code page

            if !region.name.is_empty() {
                append_adtl_labl(&mut adtl_body, cue_id, &region.name);
            }
        }

        for marker in markers {
            let cue_id = next_cue_id;
            next_cue_id += 1;
            append_cue_point(&mut cue_payload, cue_id, marker.position);

            if !marker.name.is_empty() {
                append_adtl_labl(&mut adtl_body, cue_id, &marker.name);
            }
        }

        let mut cue_chunk = Vec::with_capacity(8 + cue_payload.len());
        cue_chunk.extend_from_slice(b"cue ");
        cue_chunk.extend_from_slice(&(cue_payload.len() as u32).to_le_bytes());
        cue_chunk.extend_from_slice(&cue_payload);

        let mut list_chunk = Vec::with_capacity(8 + adtl_body.len() + 1);
        list_chunk.extend_from_slice(b"LIST");
        list_chunk.extend_from_slice(&(adtl_body.len() as u32).to_le_bytes());
        list_chunk.extend_from_slice(&adtl_body);
        if adtl_body.len() % 2 == 1 {
            list_chunk.push(0);
        }

        (cue_chunk, list_chunk)
    }

    /// Costruisce il chunk `'smpl'` (Sampler Chunk) dai loop SD2 `'sdLL'`.
    pub fn build_smpl_chunk(loops: &[SD2Loop], sample_rate: u32, midi_unity_note: u8) -> Vec<u8> {
        let payload_len = 36 + loops.len() * 24;
        let mut chunk = Vec::with_capacity(8 + payload_len);
        chunk.extend_from_slice(b"smpl");
        chunk.extend_from_slice(&(payload_len as u32).to_le_bytes());

        let sample_period = if sample_rate > 0 {
            (1_000_000_000.0 / (sample_rate as f64)).round() as u32
        } else {
            22676
        };
        chunk.extend_from_slice(&0u32.to_le_bytes()); // manufacturer
        chunk.extend_from_slice(&0u32.to_le_bytes()); // product
        chunk.extend_from_slice(&sample_period.to_le_bytes());
        chunk.extend_from_slice(&(midi_unity_note.min(127) as u32).to_le_bytes());
        chunk.extend_from_slice(&0u32.to_le_bytes()); // midi pitch fraction
        chunk.extend_from_slice(&0u32.to_le_bytes()); // smpte format
        chunk.extend_from_slice(&0u32.to_le_bytes()); // smpte offset
        chunk.extend_from_slice(&(loops.len() as u32).to_le_bytes());
        chunk.extend_from_slice(&0u32.to_le_bytes()); // sampler data

        for (i, lp) in loops.iter().enumerate() {
            let cue_id = if lp.index > 0 {
                lp.index as u32
            } else {
                (i + 1) as u32
            };
            // In SD2 LoopEnd è il primo campione DOPO la fine del loop; in WAV smpl dwEnd è inclusivo.
            let wav_end = lp.end_frame.saturating_sub(1).max(lp.start_frame);
            chunk.extend_from_slice(&cue_id.to_le_bytes());
            chunk.extend_from_slice(&lp.loop_type.wav_smpl_type().to_le_bytes());
            chunk.extend_from_slice(&lp.start_frame.to_le_bytes());
            chunk.extend_from_slice(&wav_end.to_le_bytes());
            chunk.extend_from_slice(&0u32.to_le_bytes()); // fraction
            chunk.extend_from_slice(&0u32.to_le_bytes()); // play count (0 = infinite)
        }
        chunk
    }
}

fn append_cue_point(buf: &mut Vec<u8>, cue_id: u32, sample_frame: u32) {
    buf.extend_from_slice(&cue_id.to_le_bytes());
    buf.extend_from_slice(&sample_frame.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&sample_frame.to_le_bytes());
}

fn append_adtl_labl(adtl: &mut Vec<u8>, cue_id: u32, text: &str) {
    let text_bytes = text.as_bytes();
    let payload_len = 4 + text_bytes.len() + 1;
    adtl.extend_from_slice(b"labl");
    adtl.extend_from_slice(&(payload_len as u32).to_le_bytes());
    adtl.extend_from_slice(&cue_id.to_le_bytes());
    adtl.extend_from_slice(text_bytes);
    adtl.push(0);
    if payload_len % 2 == 1 {
        adtl.push(0);
    }
}

fn write_fixed_ascii(buf: &mut Vec<u8>, text: &str, width: usize) {
    let mut written = 0usize;
    for ch in text.chars() {
        if written >= width {
            break;
        }
        let b = if ch.is_ascii() && !ch.is_ascii_control() {
            ch as u8
        } else {
            b'?'
        };
        buf.push(b);
        written += 1;
    }
    while written < width {
        buf.push(0);
        written += 1;
    }
}

fn file_origination_date_time(path: &Path) -> (String, String) {
    let sys_time = fs::metadata(path)
        .ok()
        .and_then(|m| m.created().ok().or_else(|| m.modified().ok()))
        .unwrap_or_else(std::time::SystemTime::now);
    let secs = sys_time
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    unix_secs_to_utc_date_time(secs)
}

/// Conversione UTC `YYYY-MM-DD` / `HH:MM:SS` senza dipendenze esterne (algoritmo civil-from-days di Howard Hinnant).
fn unix_secs_to_utc_date_time(secs: i64) -> (String, String) {
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    let hour = sec_of_day / 3600;
    let minute = (sec_of_day % 3600) / 60;
    let second = sec_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    (
        format!("{:04}-{:02}-{:02}", year, m, d),
        format!("{:02}:{:02}:{:02}", hour, minute, second),
    )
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

    /// Costruisce un Resource Fork Mac OS sintetico per i test unitari.
    fn build_test_resource_fork(resources: &[([u8; 4], i16, Option<&str>, Vec<u8>)]) -> Vec<u8> {
        let data_offset: u32 = 256;
        let mut data_section = Vec::new();
        let mut by_type: Vec<([u8; 4], Vec<(i16, Option<&str>, u32)>)> = Vec::new();

        for (rtype, rid, name, payload) in resources {
            let rel_data_off = data_section.len() as u32;
            data_section.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            data_section.extend_from_slice(payload);

            if let Some((_, list)) = by_type.iter_mut().find(|(t, _)| t == rtype) {
                list.push((*rid, *name, rel_data_off));
            } else {
                by_type.push((*rtype, vec![(*rid, *name, rel_data_off)]));
            }
        }

        let map_offset = data_offset + data_section.len() as u32;
        let type_list_rel: u16 = 28;
        let type_list_bytes = 2 + by_type.len() * 8;
        let mut ref_lists = Vec::new();
        let mut name_list = Vec::new();
        let mut type_entries = Vec::new();

        for (rtype, entries) in &by_type {
            let ref_list_offset = (type_list_bytes + ref_lists.len()) as u16;
            type_entries.push((*rtype, (entries.len() - 1) as u16, ref_list_offset));

            for (rid, name, rel_data_off) in entries {
                let name_off: i16 = if let Some(n) = name {
                    let off = name_list.len() as i16;
                    name_list.push(n.len() as u8);
                    name_list.extend_from_slice(n.as_bytes());
                    off
                } else {
                    -1
                };
                ref_lists.extend_from_slice(&rid.to_be_bytes());
                ref_lists.extend_from_slice(&name_off.to_be_bytes());
                ref_lists.extend_from_slice(&(rel_data_off & 0x00FF_FFFF).to_be_bytes());
                ref_lists.extend_from_slice(&0u32.to_be_bytes());
            }
        }

        let name_list_rel = (type_list_rel as usize + type_list_bytes + ref_lists.len()) as u16;
        let mut map = Vec::new();
        map.resize(24, 0u8);
        map.extend_from_slice(&type_list_rel.to_be_bytes());
        map.extend_from_slice(&name_list_rel.to_be_bytes());
        map.extend_from_slice(&((by_type.len() - 1) as u16).to_be_bytes());
        for (rtype, count_m1, ref_off) in type_entries {
            map.extend_from_slice(&rtype);
            map.extend_from_slice(&count_m1.to_be_bytes());
            map.extend_from_slice(&ref_off.to_be_bytes());
        }
        map.extend_from_slice(&ref_lists);
        map.extend_from_slice(&name_list);

        let data_len = data_section.len() as u32;
        let map_len = map.len() as u32;
        let mut rsrc = Vec::new();
        rsrc.extend_from_slice(&data_offset.to_be_bytes());
        rsrc.extend_from_slice(&map_offset.to_be_bytes());
        rsrc.extend_from_slice(&data_len.to_be_bytes());
        rsrc.extend_from_slice(&map_len.to_be_bytes());
        rsrc.resize(data_offset as usize, 0u8);
        rsrc.extend_from_slice(&data_section);
        rsrc.extend_from_slice(&map);
        rsrc
    }

    fn pstr(s: &str) -> Vec<u8> {
        let mut v = Vec::with_capacity(1 + s.len());
        v.push(s.len() as u8);
        v.extend_from_slice(s.as_bytes());
        v
    }

    fn build_ddrl_payload(regions: &[(u32, u32, u32, u32, u32, u32, &str)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&1i16.to_be_bytes()); // version
        p.extend_from_slice(&12u32.to_be_bytes()); // header size after first 6 bytes
        p.extend_from_slice(&56u32.to_be_bytes()); // region record size (0x38)
        p.extend_from_slice(&0u32.to_be_bytes()); // resource date
        p.extend_from_slice(&((regions.len() + 1) as u32).to_be_bytes()); // next id
        for &(id, start, stop, sync, ts_orig, ts_user, name) in regions {
            p.extend_from_slice(&id.to_be_bytes());
            p.extend_from_slice(&start.to_be_bytes());
            p.extend_from_slice(&stop.to_be_bytes());
            p.extend_from_slice(&sync.to_be_bytes());
            p.extend_from_slice(&ts_orig.to_be_bytes());
            p.extend_from_slice(&ts_user.to_be_bytes());
            let mut str31 = [0u8; 32];
            let nb = name.as_bytes();
            let len = nb.len().min(31);
            str31[0] = len as u8;
            str31[1..1 + len].copy_from_slice(&nb[..len]);
            p.extend_from_slice(&str31);
        }
        p
    }

    fn build_sdml_payload(markers: &[(u16, u32, i16, &str)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&1i16.to_be_bytes()); // version
        p.extend_from_slice(&0i32.to_be_bytes()); // marker offset
        p.extend_from_slice(&(markers.len() as u16).to_be_bytes());
        for &(id, pos, mtype, text) in markers {
            p.extend_from_slice(&mtype.to_be_bytes());
            p.extend_from_slice(&mtype.to_be_bytes());
            p.extend_from_slice(&pos.to_be_bytes());
            p.extend_from_slice(&0u32.to_be_bytes());
            let cursor_id: i16 = if mtype == 2 { 3012 } else { 24430 };
            p.extend_from_slice(&cursor_id.to_be_bytes());
            p.extend_from_slice(&id.to_be_bytes());
            p.extend_from_slice(&(text.len() as u32).to_be_bytes());
            p.extend_from_slice(text.as_bytes());
        }
        p
    }

    fn build_sdll_payload(loops: &[(u32, u32, u16, u16, u16)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&1i16.to_be_bytes());
        p.extend_from_slice(&1i16.to_be_bytes());
        p.extend_from_slice(&9i16.to_be_bytes());
        p.extend_from_slice(&(loops.len() as u16).to_be_bytes());
        for &(start, end, idx, sense, ch) in loops {
            p.extend_from_slice(&start.to_be_bytes());
            p.extend_from_slice(&end.to_be_bytes());
            p.extend_from_slice(&idx.to_be_bytes());
            p.extend_from_slice(&sense.to_be_bytes());
            p.extend_from_slice(&ch.to_be_bytes());
        }
        p
    }

    fn build_sddd_payload(comment: &str) -> Vec<u8> {
        let mut p = vec![0u8; 276];
        p[0..2].copy_from_slice(&1i16.to_be_bytes());
        let cb = comment.as_bytes();
        let len = cb.len().min(255);
        p[10] = len as u8;
        p[11..11 + len].copy_from_slice(&cb[..len]);
        p
    }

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

        // RF64 con chunk bext (610 byte) e post-data (120 byte)
        let bext = SD2ToWAVConverter::build_bext_chunk("Test", "2026-12-09", "10:00:00", 172_800_000);
        assert_eq!(bext.len(), 610);
        let big_bwf = SD2ToWAVConverter::build_wav_header_with_chunks(
            5_000_000_000,
            48000,
            2,
            3,
            &bext,
            120,
        );
        assert_eq!(&big_bwf[0..4], b"RF64");
        assert_eq!(big_bwf.len(), 80 + 610);
        let ds64_riff = u64::from_le_bytes(big_bwf[20..28].try_into().unwrap());
        assert_eq!(ds64_riff, 5_000_000_000 + 72 + 610 + 120);
    }

    #[test]
    fn test_parse_rich_sd2_resources_and_wav_roundtrip() {
        let ddrl = build_ddrl_payload(&[
            // Whole-file region (ID 0): 01:00:00.000 @ 48 kHz = 172_800_000 samples
            (0, 0, 48_000, 0, 172_800_000, 172_800_000, "MasterTake.sd2"),
            // Sub-regioni interne
            (1, 4_800, 14_400, 4_800, 172_804_800, 0, "Chorus In"),
            (2, 24_000, 36_000, 24_000, 172_824_000, 0, "Guitar Solo"),
        ]);
        let sdml = build_sdml_payload(&[
            (1, 1_200, 2, "Verse 1"),
            (2, 18_000, 1, ""),
        ]);
        let sdll = build_sdll_payload(&[
            (1_000, 9_000, 1, 117, 0),  // Forward
            (10_000, 20_000, 2, 118, 0), // Alternating / Ping-Pong
        ]);
        let sddd = build_sddd_payload("Pro Tools archival session");

        let rsrc = build_test_resource_fork(&[
            (*b"STR ", 1000, Some("sample-size"), pstr("3")),
            (*b"STR ", 1001, Some("sample-rate"), pstr("48000.0000")),
            (*b"STR ", 1002, Some("channels"), pstr("1")),
            (*b"STR ", 2356, Some("midi-note"), pstr("64")),
            (*b"ddRL", 1000, None, ddrl),
            (*b"sdML", 1000, None, sdml),
            (*b"sdLL", 1000, None, sdll),
            (*b"sdDD", 1000, None, sddd),
        ]);

        let (fmt, _, mut rich) = SD2Parser::parse_resource_map_for_sd2_full(&rsrc).unwrap();
        assert_eq!(fmt.sample_rate, 48000);
        assert_eq!(fmt.bytes_per_sample, 3);
        assert_eq!(fmt.channels, 1);

        rich.filter_whole_file_regions(48_000);
        assert_eq!(rich.effective_time_reference(), Some(172_800_000));
        assert_eq!(format_samples_as_timecode(172_800_000, 48000), "01:00:00.000");
        // La whole-file region (ID 0) è esclusa dalle sotto-regioni!
        assert_eq!(rich.regions.len(), 2);
        assert_eq!(rich.regions[0].name, "Chorus In");
        assert_eq!(rich.regions[0].frame_length(), 9_600);
        assert_eq!(rich.regions[1].name, "Guitar Solo");
        assert_eq!(rich.markers.len(), 2);
        assert_eq!(rich.markers[0].name, "Verse 1");
        assert_eq!(rich.markers[1].name, "Marker 2");
        assert_eq!(rich.loops.len(), 2);
        assert_eq!(rich.loops[0].loop_type, SD2LoopType::Forward);
        assert_eq!(rich.loops[1].loop_type, SD2LoopType::Alternating);
        assert_eq!(rich.comment.as_deref(), Some("Pro Tools archival session"));
        assert_eq!(rich.midi_note, Some(64));

        // Verifica conversione completa su file mono 24-bit con numero dispari di frame (es. 101 frame -> 303 byte PCM dispari!)
        let tmp_dir = std::env::temp_dir().join("sd2_v130_unit_test");
        let _ = fs::create_dir_all(&tmp_dir);
        let sd2_path = tmp_dir.join("OddMono.sd2");
        let ad_path = tmp_dir.join("._OddMono.sd2");
        let wav_path = tmp_dir.join("OddMono.wav");

        // 101 frame * 3 byte = 303 byte (dispari -> verifica padding RIFF dopo data!)
        fs::write(&sd2_path, vec![0x12u8; 303]).unwrap();
        // Scrive AppleDouble sidecar con il Resource Fork
        let mut ad = Vec::new();
        ad.extend_from_slice(&0x0005_1607u32.to_be_bytes());
        ad.extend_from_slice(&0x0002_0000u32.to_be_bytes());
        ad.resize(24, 0u8);
        ad.extend_from_slice(&1u16.to_be_bytes()); // 1 entry
        ad.extend_from_slice(&2u32.to_be_bytes()); // entry ID 2 = resource fork
        ad.extend_from_slice(&38u32.to_be_bytes()); // offset
        ad.extend_from_slice(&(rsrc.len() as u32).to_be_bytes());
        ad.extend_from_slice(&rsrc);
        fs::write(&ad_path, &ad).unwrap();

        let info = SD2Parser::analyze(&sd2_path, 44100).unwrap();
        assert_eq!(info.metadata_source, SD2MetadataSource::AppleDouble);
        assert_eq!(info.rich_metadata.effective_time_reference(), Some(172_800_000));

        SD2ToWAVConverter::convert_single_file(
            &info,
            &wav_path,
            false,
            WAVMetadataMode::Auto,
            |_| {},
        )
        .unwrap();

        let wav = fs::read(&wav_path).unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        let riff_size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
        assert_eq!(riff_size + 8, wav.len());
        assert_eq!(&wav[8..12], b"WAVE");

        // Scorre tutti i chunk RIFF verificando allineamento pari e presenza di bext, fmt, data, cue, LIST, smpl
        let mut cursor = 12usize;
        let mut found_chunks = Vec::new();
        let mut found_bext_tr = None;
        let mut found_cue_count = None;
        let mut found_smpl_loops = None;
        let mut found_smpl_midi = None;
        while cursor + 8 <= wav.len() {
            let cid = std::str::from_utf8(&wav[cursor..cursor + 4]).unwrap().to_string();
            let csize = u32::from_le_bytes(wav[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
            let body = &wav[cursor + 8..cursor + 8 + csize];
            match cid.as_str() {
                "bext" => {
                    assert_eq!(csize, 602);
                    assert!(std::str::from_utf8(&body[0..256]).unwrap().starts_with("Pro Tools archival session"));
                    assert!(std::str::from_utf8(&body[256..288]).unwrap().starts_with("CQLab SD2 to WAV"));
                    let lo = u32::from_le_bytes(body[338..342].try_into().unwrap()) as u64;
                    let hi = u32::from_le_bytes(body[342..346].try_into().unwrap()) as u64;
                    found_bext_tr = Some((hi << 32) | lo);
                }
                "cue " => {
                    found_cue_count = Some(u32::from_le_bytes(body[0..4].try_into().unwrap()));
                }
                "LIST" => {
                    assert_eq!(&body[0..4], b"adtl");
                    let body_str = String::from_utf8_lossy(body);
                    assert!(body_str.contains("Chorus In"));
                    assert!(body_str.contains("Guitar Solo"));
                    assert!(body_str.contains("Verse 1"));
                    assert!(body_str.contains("rgn "));
                }
                "smpl" => {
                    found_smpl_midi = Some(u32::from_le_bytes(body[12..16].try_into().unwrap()));
                    found_smpl_loops = Some(u32::from_le_bytes(body[28..32].try_into().unwrap()));
                    // Loop 1: start 1000, end 8999 (inclusivo), type 0 (forward)
                    assert_eq!(u32::from_le_bytes(body[40..44].try_into().unwrap()), 0);
                    assert_eq!(u32::from_le_bytes(body[44..48].try_into().unwrap()), 1000);
                    assert_eq!(u32::from_le_bytes(body[48..52].try_into().unwrap()), 8999);
                    // Loop 2: type 1 (alternating)
                    assert_eq!(u32::from_le_bytes(body[64..68].try_into().unwrap()), 1);
                }
                _ => {}
            }
            found_chunks.push(cid);
            cursor += 8 + csize + (csize % 2);
        }
        assert_eq!(cursor, wav.len());
        assert_eq!(found_chunks, vec!["bext", "fmt ", "data", "cue ", "LIST", "smpl"]);
        assert_eq!(found_bext_tr, Some(172_800_000));
        assert_eq!(found_cue_count, Some(4)); // 2 sub-regions + 2 markers
        assert_eq!(found_smpl_loops, Some(2));
        assert_eq!(found_smpl_midi, Some(64));

        // Modalità Off -> solo RIFF + fmt + data (44 + 303 = 347 byte)
        let wav_off = tmp_dir.join("OddMono_off.wav");
        SD2ToWAVConverter::convert_single_file(&info, &wav_off, false, WAVMetadataMode::Off, |_| {})
            .unwrap();
        assert_eq!(fs::read(&wav_off).unwrap().len(), 44 + 303);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_ddrl_user_timestamp_fallback_and_split_merge() {
        // Original = 0, User = 96_000 -> fallback a User TimeStamp
        let ddrl_user_only = build_ddrl_payload(&[(0, 0, 48_000, 0, 0, 96_000, "Track.R.sd2")]);
        let rsrc_r = build_test_resource_fork(&[
            (*b"STR ", 1000, Some("sample-size"), pstr("2")),
            (*b"STR ", 1001, Some("sample-rate"), pstr("48000")),
            (*b"STR ", 1002, Some("channels"), pstr("1")),
            (*b"ddRL", 1000, None, ddrl_user_only),
        ]);
        let (_, _, rich_r) = SD2Parser::parse_resource_map_for_sd2_full(&rsrc_r).unwrap();
        assert_eq!(rich_r.effective_time_reference(), Some(96_000));

        // Fallback da .L vuoto -> .R
        let empty_l = SD2RichMetadata::default();
        let merged_fallback = SD2RichMetadata::merge_split_stereo(&empty_l, &rich_r);
        assert_eq!(merged_fallback.effective_time_reference(), Some(96_000));
        assert_eq!(merged_fallback.split_timestamp_mismatch, None);

        // Priorità a .L con avviso mismatch se .L e .R differiscono
        let mut rich_l = SD2RichMetadata::default();
        rich_l.original_time_stamp = Some(48_000);
        let merged_mismatch = SD2RichMetadata::merge_split_stereo(&rich_l, &rich_r);
        assert_eq!(merged_mismatch.effective_time_reference(), Some(48_000));
        assert_eq!(
            merged_mismatch.split_timestamp_mismatch,
            Some((48_000, 96_000))
        );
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
            SD2ToWAVConverter::convert_single_file(
                &info,
                &out,
                false,
                WAVMetadataMode::Off,
                |_| {},
            )
            .unwrap();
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
            SD2ToWAVConverter::convert_split_stereo_pair(
                &l_info,
                &r_info,
                &out,
                false,
                WAVMetadataMode::Off,
                |_| {},
            )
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
