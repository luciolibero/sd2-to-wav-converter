use crate::core::{
    format_samples_as_timecode, SD2FileInfo, SD2LoopType, SD2MetadataSource, SD2Parser,
    SD2RichMetadata, SD2ToWAVConverter, SplitChannelRole, SplitStereoDetector, WAVMetadataMode,
};
use crate::model::ConversionJobItem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn print_cli_usage() {
    println!(
        "\
SD2 to WAV Converter — CQLab v1.3.0 (Windows / Linux / macOS | IT / EN)
Converte file Sound Designer II (.sd2) in WAV preservando le identiche caratteristiche dell'originale.
Converts Sound Designer II (.sd2) files to WAV preserving the exact original characteristics.

Uso / Usage:
  GUI:
    sd2-to-wav-converter [file_or_folder ...]

  Terminale / CLI:
    sd2wav [options] <file_or_folder_1> [file_or_folder_2 ...]
    sd2-to-wav-converter --cli [options] <file_or_folder_1> [file_or_folder_2 ...]

Opzioni / Options:
  -o, --output <dir>          Cartella di destinazione / Output folder for WAV files
  --metadata <auto|bwf|off>   Metadati DAW (BWF bext, cue/LIST, smpl) (default: auto)
  --inspect                   Mostra metadati/timecode/regioni/marker/loop senza convertire
  --sr <Hz>                   Default Sample Rate when Resource Fork is missing (default: 44100)
  --bits <8|16|24|32>         Default Bit Depth when Resource Fork is missing (default: 16)
  --channels <1|2>            Default Channels when Resource Fork is missing (default: 2)
  --no-split-merge            Do not auto-merge Split Stereo (.L / .R) pairs
  -h, --help                  Mostra questo aiuto / Show this help message

Supporta il progetto / Support on Ko-fi: https://ko-fi.com/lucio54341"
    );
}

pub fn run_cli_mode(args: &[String]) -> i32 {
    let mut output_dir: Option<PathBuf> = None;
    let mut fallback_sr: u32 = 44100;
    let mut fallback_bits: Option<usize> = None;
    let mut fallback_channels: Option<u16> = None;
    let mut merge_split = true;
    let mut metadata_mode = WAVMetadataMode::Auto;
    let mut inspect_only = false;
    let mut input_paths: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_cli_usage();
                return 0;
            }
            "--cli" => {}
            "--inspect" => {
                inspect_only = true;
            }
            "--metadata" => {
                if i + 1 < args.len() {
                    if let Some(parsed) = WAVMetadataMode::from_cli_str(&args[i + 1]) {
                        metadata_mode = parsed;
                    } else {
                        eprintln!(
                            "Invalid --metadata value '{}'. Expected: auto, bwf, off.",
                            args[i + 1]
                        );
                        return 1;
                    }
                    i += 1;
                }
            }
            "-o" | "--output" => {
                if i + 1 < args.len() {
                    output_dir = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            "--sr" => {
                if i + 1 < args.len() {
                    if let Ok(v) = args[i + 1].parse::<u32>() {
                        fallback_sr = v;
                    }
                    i += 1;
                }
            }
            "--bits" => {
                if i + 1 < args.len() {
                    if let Ok(v) = args[i + 1].parse::<usize>() {
                        fallback_bits = Some(v);
                    }
                    i += 1;
                }
            }
            "--channels" => {
                if i + 1 < args.len() {
                    if let Ok(v) = args[i + 1].parse::<u16>() {
                        fallback_channels = Some(v);
                    }
                    i += 1;
                }
            }
            "--no-split-merge" => {
                merge_split = false;
            }
            other => {
                input_paths.push(PathBuf::from(other));
            }
        }
        i += 1;
    }

    if input_paths.is_empty() {
        print_cli_usage();
        return 1;
    }

    let mut raw_files: Vec<SD2FileInfo> = Vec::new();
    for path in &input_paths {
        if !path.exists() {
            eprintln!("Warning: Path not found: {}", path.display());
            continue;
        }
        if path.is_dir() {
            for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
                if entry.file_type().is_file() && SD2Parser::is_likely_sd2_file(entry.path()) {
                    if let Ok(mut info) = SD2Parser::analyze(entry.path(), fallback_sr) {
                        apply_cli_fallbacks(&mut info, fallback_bits, fallback_channels);
                        raw_files.push(info);
                    }
                }
            }
        } else if let Ok(mut info) = SD2Parser::analyze(path, fallback_sr) {
            apply_cli_fallbacks(&mut info, fallback_bits, fallback_channels);
            raw_files.push(info);
        }
    }

    if raw_files.is_empty() {
        eprintln!("Nessun file SD2 valido trovato / No valid SD2 files found.");
        return 1;
    }

    let mut used: HashSet<PathBuf> = HashSet::new();
    let mut failures = 0usize;

    if merge_split {
        let mut right_map: HashMap<String, SD2FileInfo> = HashMap::new();
        for info in &raw_files {
            if let Some(m) = SplitStereoDetector::split_channel_role(&info.file_name()) {
                if m.role == SplitChannelRole::Right && info.format.channels == 1 {
                    let parent = info
                        .path
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    right_map.insert(format!("{}/{}", parent, m.base_title.to_lowercase()), info.clone());
                }
            }
        }

        for info in &raw_files {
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
                    if let Some(mut right_info) = right_map.get(&key).cloned() {
                        if !used.contains(&right_info.path) {
                            let mut left_info = info.clone();
                            if left_info.metadata_source.has_original_metadata()
                                && !right_info.metadata_source.has_original_metadata()
                            {
                                right_info.format = left_info.format;
                            } else if right_info.metadata_source.has_original_metadata()
                                && !left_info.metadata_source.has_original_metadata()
                            {
                                left_info.format = right_info.format;
                            }
                            used.insert(left_info.path.clone());
                            used.insert(right_info.path.clone());

                            let merged_meta = SD2RichMetadata::merge_split_stereo(
                                &left_info.rich_metadata,
                                &right_info.rich_metadata,
                            );

                            if inspect_only {
                                print_inspect_report(
                                    &format!("{} + {} (Split Stereo)", left_info.file_name(), right_info.file_name()),
                                    left_info.format.sample_rate,
                                    left_info.format.bits_per_sample(),
                                    2,
                                    left_info.total_frames().min(right_info.total_frames()),
                                    &left_info.formatted_duration(),
                                    left_info.metadata_source.raw_label(),
                                    &merged_meta,
                                );
                                continue;
                            }

                            if let Some((l_ts, r_ts)) = merged_meta.split_timestamp_mismatch {
                                eprintln!(
                                    "Warning: BWF timestamp differs between L ({}) and R ({}) — using L",
                                    format_samples_as_timecode(l_ts, left_info.format.sample_rate),
                                    format_samples_as_timecode(r_ts, left_info.format.sample_rate),
                                );
                            }

                            let dest_dir = output_dir.clone().unwrap_or_else(|| {
                                left_info
                                    .path
                                    .parent()
                                    .unwrap_or_else(|| Path::new("."))
                                    .to_path_buf()
                            });
                            let out_path = dest_dir.join(format!("{}.wav", m.base_title));
                            println!(
                                "Split Stereo: {} + {} -> {} [{} Hz, {}-bit, Stereo | metadata={}]",
                                left_info.file_name(),
                                right_info.file_name(),
                                out_path.file_name().unwrap_or_default().to_string_lossy(),
                                left_info.format.sample_rate,
                                left_info.format.bits_per_sample(),
                                metadata_mode.cli_name()
                            );
                            match SD2ToWAVConverter::convert_split_stereo_pair(
                                &left_info,
                                &right_info,
                                &out_path,
                                true,
                                metadata_mode,
                                |_| {},
                            ) {
                                Ok(()) => println!("OK: {}", out_path.display()),
                                Err(e) => {
                                    eprintln!("Error: {}", e);
                                    failures += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for info in &raw_files {
        if used.contains(&info.path) {
            continue;
        }
        if inspect_only {
            print_inspect_report(
                &info.file_name(),
                info.format.sample_rate,
                info.format.bits_per_sample(),
                info.format.channels,
                info.total_frames(),
                &info.formatted_duration(),
                info.metadata_source.raw_label(),
                &info.rich_metadata,
            );
            continue;
        }
        let dest_dir = output_dir.clone().unwrap_or_else(|| {
            info.path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        });
        let job = ConversionJobItem {
            id: 0,
            primary_info: info.clone(),
            right_partner_info: None,
            custom_output_name: None,
            status: crate::model::ConversionJobStatus::Ready,
        };
        let out_path = dest_dir.join(job.output_file_name());
        println!(
            "Convert: {} -> {} [{} Hz, {}-bit, {} ch - {} | metadata={}]",
            info.file_name(),
            job.output_file_name(),
            info.format.sample_rate,
            info.format.bits_per_sample(),
            info.format.channels,
            info.metadata_source.raw_label(),
            metadata_mode.cli_name()
        );
        match SD2ToWAVConverter::convert_single_file(info, &out_path, true, metadata_mode, |_| {}) {
            Ok(()) => println!("OK: {}", out_path.display()),
            Err(e) => {
                eprintln!("Error on {}: {}", info.file_name(), e);
                failures += 1;
            }
        }
    }

    if failures == 0 { 0 } else { 2 }
}

fn print_inspect_report(
    title: &str,
    sample_rate: u32,
    bits: usize,
    channels: u16,
    frames: u64,
    duration: &str,
    source_label: &str,
    meta: &SD2RichMetadata,
) {
    println!("============================================================");
    println!("File: {}", title);
    println!(
        "  Audio:    {} Hz | {}-bit | {} ch | {} frames ({})",
        sample_rate, bits, channels, frames, duration
    );
    println!("  Source:   {}", source_label);
    if let Some(tr) = meta.effective_time_reference() {
        println!(
            "  BWF TC:   {} ({} samples)",
            format_samples_as_timecode(tr, sample_rate),
            tr
        );
    } else {
        println!("  BWF TC:   (none)");
    }
    if let Some((l_ts, r_ts)) = meta.split_timestamp_mismatch {
        println!(
            "  WARNING:  L/R timestamp mismatch — L={} vs R={} (L will be used)",
            format_samples_as_timecode(l_ts, sample_rate),
            format_samples_as_timecode(r_ts, sample_rate)
        );
    }
    if let Some(comment) = &meta.comment {
        println!("  Comment:  {}", comment);
    }
    if let Some(midi) = meta.midi_note {
        println!("  MIDI Note: {}", midi);
    }
    println!("  Regions:  {}", meta.regions.len());
    for r in &meta.regions {
        println!(
            "    - [#{id}] {name} : {start} -> {stop} (len {len} frames)",
            id = r.id,
            name = if r.name.is_empty() { "(unnamed)" } else { &r.name },
            start = format_samples_as_timecode(r.start_frame as u64, sample_rate),
            stop = format_samples_as_timecode(r.stop_frame as u64, sample_rate),
            len = r.frame_length()
        );
    }
    println!("  Markers:  {}", meta.markers.len());
    for m in &meta.markers {
        println!(
            "    - [#{id}] {name} @ {pos} ({raw} frames)",
            id = m.id,
            name = m.name,
            pos = format_samples_as_timecode(m.position as u64, sample_rate),
            raw = m.position
        );
    }
    println!("  Loops:    {}", meta.loops.len());
    for l in &meta.loops {
        let kind = match l.loop_type {
            SD2LoopType::Forward => "Forward",
            SD2LoopType::Alternating => "Ping-Pong",
        };
        println!(
            "    - [#{idx}] {kind}: {start} -> {end} (ch {ch})",
            idx = l.index,
            kind = kind,
            start = l.start_frame,
            end = l.end_frame,
            ch = l.channel
        );
    }
}

fn apply_cli_fallbacks(
    info: &mut SD2FileInfo,
    fallback_bits: Option<usize>,
    fallback_channels: Option<u16>,
) {
    if info.metadata_source == SD2MetadataSource::Heuristic {
        if let Some(bits) = fallback_bits {
            info.format.bytes_per_sample = (bits / 8).clamp(1, 4);
        }
        if let Some(ch) = fallback_channels {
            info.format.channels = ch.max(1);
        }
    }
}
