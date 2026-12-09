use crate::core::{
    format_samples_as_timecode, SD2LoopType, SD2MetadataSource, SD2RichMetadata, WAVMetadataMode,
};
use crate::l10n::{AppLanguage, KOFI_URL};
use crate::model::{reveal_in_file_manager, AppState, ConversionJobItem, ConversionJobStatus};
use crate::preview::AudioPreviewPlayer;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::path::PathBuf;
use std::time::Duration;

const AVAILABLE_SAMPLE_RATES: &[u32] = &[
    22050, 32000, 44100, 48000, 88200, 96000, 176400, 192000,
];
const AVAILABLE_BYTES_PER_SAMPLE: &[(usize, &str)] = &[
    (1, "8-bit"),
    (2, "16-bit"),
    (3, "24-bit"),
    (4, "32-bit"),
];
const AVAILABLE_CHANNELS: &[(u16, &str)] = &[(1, "1 ch (Mono)"), (2, "2 ch (Stereo)")];

pub struct SD2GuiApp {
    state: AppState,
    preview: AudioPreviewPlayer,
}

impl SD2GuiApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, initial_paths: Vec<PathBuf>) -> Self {
        let mut state = AppState::new();
        if !initial_paths.is_empty() {
            state.add_paths(initial_paths);
        }
        Self {
            state,
            preview: AudioPreviewPlayer::new(),
        }
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title(self.state.l10n().browse_files_button())
            .pick_files()
        {
            self.state.add_paths(files);
        }
    }

    fn pick_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(self.state.l10n().browse_folder_button())
            .pick_folder()
        {
            self.state.add_paths(vec![folder]);
        }
    }

    fn pick_custom_output_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(self.state.l10n().choose_folder_button())
            .pick_folder()
        {
            self.state.custom_output_directory = Some(folder);
            self.state.use_custom_output_directory = true;
        }
    }
}

impl eframe::App for SD2GuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.state.poll_batch_events();

        if self.state.is_converting_batch || self.preview.playing_item_id.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        // Gestione Drag & Drop nativo
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.state.add_paths(dropped);
        }
        let is_hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());

        let t = self.state.l10n();

        // MARK: - Header Superiore
        egui::TopBottomPanel::top("header_panel")
            .frame(
                egui::Frame::none()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Icona Waveform
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(10.0),
                        Color32::from_rgb(59, 108, 224),
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "SD2",
                        egui::FontId::proportional(14.0),
                        Color32::WHITE,
                    );

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t.header_title())
                                    .size(16.0)
                                    .strong(),
                            );
                            egui::Frame::none()
                                .fill(Color32::from_rgb(65, 98, 219))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("CQLab Edition")
                                            .size(11.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                });
                        });
                        ui.label(
                            RichText::new(t.header_subtitle())
                                .size(11.5)
                                .weak(),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.state.jobs.is_empty() {
                            let clear_btn = ui.add_enabled(
                                !self.state.is_converting_batch,
                                egui::Button::new(
                                    RichText::new(t.clear_button())
                                        .color(Color32::from_rgb(220, 75, 75)),
                                ),
                            );
                            if clear_btn.clicked() {
                                self.preview.stop();
                                self.state.clear_all();
                            }
                        }

                        if ui.button(t.add_folder_button()).clicked() {
                            self.pick_folder();
                        }
                        if ui.button(t.add_files_button()).clicked() {
                            self.pick_files();
                        }

                        ui.separator();

                        // Selettore lingua IT / EN
                        let mut lang = self.state.language;
                        ui.selectable_value(&mut lang, AppLanguage::En, "EN");
                        ui.selectable_value(&mut lang, AppLanguage::It, "IT");
                        self.state.set_language(lang);
                    });
                });
            });

        // MARK: - Barra Opzioni & Destinazione
        egui::TopBottomPanel::top("options_panel")
            .frame(
                egui::Frame::none()
                    .fill(ctx.style().visuals.faint_bg_color)
                    .inner_margin(egui::Margin::symmetric(18.0, 9.0))
                    .stroke(Stroke::new(
                        1.0_f32,
                        ctx.style().visuals.widgets.noninteractive.bg_stroke.color,
                    )),
            )
            .show(ctx, |ui| {
                // Riga 1: Toggle + Destinazione
                ui.horizontal(|ui| {
                    let prev_merge = self.state.merge_split_stereo;
                    ui.checkbox(
                        &mut self.state.merge_split_stereo,
                        t.merge_split_stereo_toggle(),
                    );
                    if prev_merge != self.state.merge_split_stereo {
                        self.preview.stop();
                        self.state.rebuild_jobs_from_raw_files();
                    }

                    ui.add_space(12.0);
                    ui.checkbox(
                        &mut self.state.preserve_timestamps,
                        t.preserve_timestamps_toggle(),
                    );

                    ui.add_space(12.0);
                    ui.label(RichText::new(t.daw_metadata_label()).weak().size(12.0));
                    let mode_label = match self.state.metadata_mode {
                        WAVMetadataMode::Auto => t.metadata_mode_auto(),
                        WAVMetadataMode::ForceBwf => t.metadata_mode_force_bwf(),
                        WAVMetadataMode::Off => t.metadata_mode_off(),
                    };
                    egui::ComboBox::from_id_salt("daw_metadata_mode_combo")
                        .width(155.0)
                        .selected_text(mode_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.state.metadata_mode,
                                WAVMetadataMode::Auto,
                                t.metadata_mode_auto(),
                            );
                            ui.selectable_value(
                                &mut self.state.metadata_mode,
                                WAVMetadataMode::ForceBwf,
                                t.metadata_mode_force_bwf(),
                            );
                            ui.selectable_value(
                                &mut self.state.metadata_mode,
                                WAVMetadataMode::Off,
                                t.metadata_mode_off(),
                            );
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.state.use_custom_output_directory {
                            let label = self
                                .state
                                .custom_output_directory
                                .as_ref()
                                .and_then(|p| p.file_name())
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| t.choose_folder_button().to_string());
                            if ui.button(format!("📁 {}", label)).clicked() {
                                self.pick_custom_output_folder();
                            }
                        }

                        egui::ComboBox::from_id_salt("wav_dest_combo")
                            .width(195.0)
                            .selected_text(if self.state.use_custom_output_directory {
                                t.custom_folder_option()
                            } else {
                                t.same_folder_option()
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.state.use_custom_output_directory,
                                    false,
                                    t.same_folder_option(),
                                );
                                ui.selectable_value(
                                    &mut self.state.use_custom_output_directory,
                                    true,
                                    t.custom_folder_option(),
                                );
                            });

                        ui.label(RichText::new(t.wav_destination_label()).weak().size(12.0));
                    });
                });

                ui.add_space(6.0);

                // Riga 2: Parametri fallback
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.fallback_defaults_label()).weak().size(11.5));

                    egui::ComboBox::from_id_salt("fallback_sr")
                        .width(95.0)
                        .selected_text(format!("{} Hz", self.state.default_fallback_sample_rate))
                        .show_ui(ui, |ui| {
                            for &sr in AVAILABLE_SAMPLE_RATES {
                                ui.selectable_value(
                                    &mut self.state.default_fallback_sample_rate,
                                    sr,
                                    format!("{} Hz", sr),
                                );
                            }
                        });

                    egui::ComboBox::from_id_salt("fallback_bits")
                        .width(72.0)
                        .selected_text(format!("{}-bit", self.state.default_fallback_bit_depth))
                        .show_ui(ui, |ui| {
                            for bits in [16usize, 24, 8, 32] {
                                ui.selectable_value(
                                    &mut self.state.default_fallback_bit_depth,
                                    bits,
                                    format!("{}-bit", bits),
                                );
                            }
                        });

                    ui.label(RichText::new(t.channels_label()).weak().size(11.5));
                    egui::ComboBox::from_id_salt("fallback_ch")
                        .width(110.0)
                        .selected_text(if self.state.default_fallback_channels == 1 {
                            "Mono (1 ch)"
                        } else {
                            "Stereo (2 ch)"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.state.default_fallback_channels,
                                2,
                                "Stereo (2 ch)",
                            );
                            ui.selectable_value(
                                &mut self.state.default_fallback_channels,
                                1,
                                "Mono (1 ch)",
                            );
                        });

                    let has_heuristic = self
                        .state
                        .jobs
                        .iter()
                        .any(|j| !j.primary_info.metadata_source.has_original_metadata());
                    if ui
                        .add_enabled(has_heuristic, egui::Button::new(t.apply_fallback_button()))
                        .clicked()
                    {
                        self.state.apply_fallback_to_heuristic_files();
                    }
                });
            });

        // MARK: - Footer con Stato, Pulsante Ko-fi e Pulsante Conversione
        egui::TopBottomPanel::bottom("footer_panel")
            .frame(
                egui::Frame::none()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .stroke(Stroke::new(
                        1.0_f32,
                        ctx.style().visuals.widgets.noninteractive.bg_stroke.color,
                    )),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&self.state.status_summary)
                                .size(12.5)
                                .strong(),
                        );
                        if self.state.is_converting_batch {
                            ui.add(
                                egui::ProgressBar::new(self.state.batch_progress)
                                    .desired_width(320.0)
                                    .show_percentage(),
                            );
                        } else {
                            ui.label(RichText::new(t.footer_signature()).size(10.5).weak());
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Pulsante primario Converti in WAV
                        let convert_enabled =
                            !self.state.jobs.is_empty() && !self.state.is_converting_batch;
                        let convert_btn = ui.add_enabled(
                            convert_enabled,
                            egui::Button::new(
                                RichText::new(t.convert_button_title(self.state.jobs.len()))
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(if convert_enabled {
                                Color32::from_rgb(38, 114, 236)
                            } else {
                                Color32::from_rgb(90, 100, 118)
                            })
                            .rounding(Rounding::same(7.0))
                            .min_size(Vec2::new(155.0, 34.0)),
                        );
                        if convert_btn.clicked() {
                            self.preview.stop();
                            self.state.start_convert_all();
                        }

                        ui.add_space(10.0);

                        // Pulsante Donazioni Ko-fi
                        let kofi_btn = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("☕ {}", t.kofi_button_title()))
                                        .size(12.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(255, 94, 91))
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(142.0, 34.0)),
                            )
                            .on_hover_text(t.kofi_button_help());
                        if kofi_btn.clicked() {
                            let _ = open::that(KOFI_URL);
                        }
                    });
                });
            });

        // MARK: - Area Centrale: Zona Vuota o Lista File
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.state.jobs.is_empty() {
                self.render_empty_drop_zone(ui);
            } else {
                self.render_job_list(ui);
            }

            if is_hovering_files {
                let rect = ui.max_rect().shrink(8.0);
                ui.painter().rect(
                    rect,
                    Rounding::same(10.0),
                    Color32::from_rgba_unmultiplied(40, 110, 235, 36),
                    Stroke::new(2.5_f32, Color32::from_rgb(56, 132, 244)),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    t.drop_overlay_hint(),
                    egui::FontId::proportional(18.0),
                    Color32::WHITE,
                );
            }
        });
    }
}

impl SD2GuiApp {
    fn render_empty_drop_zone(&mut self, ui: &mut egui::Ui) {
        let t = self.state.l10n();
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(
                    RichText::new("⬇")
                        .size(44.0)
                        .color(Color32::from_rgb(66, 133, 244)),
                );
                ui.add_space(8.0);
                ui.label(RichText::new(t.drop_zone_title()).size(16.0).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(t.drop_zone_subtitle()).size(12.5).weak());
                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    let total_width = 320.0;
                    let pad = ((ui.available_width() - total_width) / 2.0).max(0.0);
                    ui.add_space(pad);

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t.browse_files_button())
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(38, 114, 236))
                            .rounding(Rounding::same(7.0))
                            .min_size(Vec2::new(155.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.pick_files();
                    }

                    ui.add_space(10.0);

                    if ui
                        .add(
                            egui::Button::new(RichText::new(t.browse_folder_button()).size(13.0))
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(155.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.pick_folder();
                    }
                });
            });
        });
    }

    fn render_job_list(&mut self, ui: &mut egui::Ui) {
        let jobs_snapshot: Vec<ConversionJobItem> = self.state.jobs.clone();
        let mut to_remove: Option<u64> = None;
        let mut format_updates: Vec<(u64, Option<u32>, Option<usize>, Option<u16>)> = Vec::new();
        let t = self.state.l10n();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                for job in &jobs_snapshot {
                    let is_playing = self.preview.is_playing(job.id);
                    egui::Frame::none()
                        .fill(ui.style().visuals.faint_bg_color)
                        .rounding(Rounding::same(8.0))
                        .stroke(Stroke::new(
                            1.0_f32,
                            ui.style().visuals.widgets.noninteractive.bg_stroke.color,
                        ))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Play / Stop Anteprima
                                let play_btn = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(if is_playing { "■" } else { "▶" })
                                                .size(14.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(if is_playing {
                                            Color32::from_rgb(230, 126, 34)
                                        } else {
                                            Color32::from_rgb(46, 120, 232)
                                        })
                                        .rounding(Rounding::same(14.0))
                                        .min_size(Vec2::splat(28.0)),
                                    )
                                    .on_hover_text(if is_playing {
                                        t.stop_preview_help()
                                    } else {
                                        t.play_preview_help()
                                    });
                                if play_btn.clicked() {
                                    self.preview.toggle_preview(
                                        job.id,
                                        &job.primary_info,
                                        job.right_partner_info.as_ref(),
                                    );
                                }

                                ui.add_space(6.0);

                                // Nome, badge e info
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(job.display_name()).size(13.5).strong(),
                                        );
                                        if job.is_split_stereo_pair() {
                                            render_badge(
                                                ui,
                                                t.split_stereo_badge(),
                                                Color32::from_rgb(155, 89, 182),
                                            );
                                        }
                                        let (badge_txt, badge_col) = metadata_badge_style(
                                            job.primary_info.metadata_source,
                                            t,
                                        );
                                        render_badge(ui, badge_txt, badge_col);

                                        let rich = job.effective_rich_metadata();
                                        let sr = job.primary_info.format.sample_rate;
                                        if rich.has_any_daw_metadata() || rich.split_timestamp_mismatch.is_some() {
                                            let tooltip = build_daw_metadata_tooltip(&rich, sr, t);
                                            if let Some(tr) = rich.effective_time_reference() {
                                                let tc = format_samples_as_timecode(tr, sr);
                                                render_badge_with_tooltip(
                                                    ui,
                                                    &format!("BWF {}", tc),
                                                    Color32::from_rgb(41, 128, 185),
                                                    &tooltip,
                                                );
                                            }
                                            if let Some((l_ts, r_ts)) = rich.split_timestamp_mismatch {
                                                let warn = t.split_tc_mismatch_warning(
                                                    &format_samples_as_timecode(l_ts, sr),
                                                    &format_samples_as_timecode(r_ts, sr),
                                                );
                                                render_badge_with_tooltip(
                                                    ui,
                                                    "⚠ L/R TC",
                                                    Color32::from_rgb(230, 126, 34),
                                                    &warn,
                                                );
                                            }
                                            if !rich.regions.is_empty() {
                                                render_badge_with_tooltip(
                                                    ui,
                                                    &t.regions_badge(rich.regions.len()),
                                                    Color32::from_rgb(142, 68, 173),
                                                    &tooltip,
                                                );
                                            }
                                            if !rich.markers.is_empty() {
                                                render_badge_with_tooltip(
                                                    ui,
                                                    &t.markers_badge(rich.markers.len()),
                                                    Color32::from_rgb(22, 160, 133),
                                                    &tooltip,
                                                );
                                            }
                                            if !rich.loops.is_empty() {
                                                render_badge_with_tooltip(
                                                    ui,
                                                    &t.loops_badge(rich.loops.len()),
                                                    Color32::from_rgb(211, 84, 0),
                                                    &tooltip,
                                                );
                                            }
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("→ {}", job.output_file_name()))
                                                .monospace()
                                                .size(11.5)
                                                .weak(),
                                        );
                                        ui.label(RichText::new("•").weak());
                                        ui.label(
                                            RichText::new(
                                                t.duration_text(
                                                    &job.primary_info.formatted_duration(),
                                                ),
                                            )
                                            .size(11.5)
                                            .weak(),
                                        );
                                        ui.label(RichText::new("•").weak());
                                        ui.label(
                                            RichText::new(
                                                t.pcm_frames_text(job.primary_info.total_frames()),
                                            )
                                            .size(11.5)
                                            .weak(),
                                        );
                                    });
                                });

                                // Controlli destra
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rm = ui
                                            .add_enabled(
                                                !self.state.is_converting_batch,
                                                egui::Button::new("✕").frame(false),
                                            )
                                            .on_hover_text(t.remove_item_help());
                                        if rm.clicked() {
                                            to_remove = Some(job.id);
                                        }

                                        // Stato
                                        match &job.status {
                                            ConversionJobStatus::Ready => {
                                                ui.label(
                                                    RichText::new(t.status_ready())
                                                        .size(12.0)
                                                        .weak(),
                                                );
                                            }
                                            ConversionJobStatus::Converting => {
                                                ui.horizontal(|ui| {
                                                    ui.spinner();
                                                    ui.label(
                                                        RichText::new(t.status_converting())
                                                            .size(11.5),
                                                    );
                                                });
                                            }
                                            ConversionJobStatus::Completed(out_path) => {
                                                if ui
                                                    .small_button(format!(
                                                        "✓ {}",
                                                        t.show_wav_button()
                                                    ))
                                                    .clicked()
                                                {
                                                    reveal_in_file_manager(out_path);
                                                }
                                            }
                                            ConversionJobStatus::Failed(err_msg) => {
                                                ui.label(
                                                    RichText::new(format!("⚠ {}", t.status_error()))
                                                        .color(Color32::from_rgb(230, 70, 70))
                                                        .strong()
                                                        .size(11.5),
                                                )
                                                .on_hover_text(err_msg);
                                            }
                                        }

                                        ui.add_space(8.0);

                                        // Canali
                                        if job.is_split_stereo_pair() {
                                            ui.label(
                                                RichText::new("2 ch (L+R)").size(11.5).strong(),
                                            );
                                        } else {
                                            let mut sel_ch = job.primary_info.format.channels;
                                            let prev_ch = sel_ch;
                                            egui::ComboBox::from_id_salt(("ch", job.id))
                                                .width(96.0)
                                                .selected_text(match sel_ch {
                                                    1 => "1 ch (Mono)".to_string(),
                                                    2 => "2 ch (Stereo)".to_string(),
                                                    n => format!("{} ch", n),
                                                })
                                                .show_ui(ui, |ui| {
                                                    for &(ch, lbl) in AVAILABLE_CHANNELS {
                                                        ui.selectable_value(&mut sel_ch, ch, lbl);
                                                    }
                                                });
                                            if sel_ch != prev_ch {
                                                format_updates
                                                    .push((job.id, None, None, Some(sel_ch)));
                                            }
                                        }

                                        // Bit Depth
                                        let mut sel_bps = job.primary_info.format.bytes_per_sample;
                                        let prev_bps = sel_bps;
                                        egui::ComboBox::from_id_salt(("bps", job.id))
                                            .width(68.0)
                                            .selected_text(format!("{}-bit", sel_bps * 8))
                                            .show_ui(ui, |ui| {
                                                for &(bps, lbl) in AVAILABLE_BYTES_PER_SAMPLE {
                                                    ui.selectable_value(&mut sel_bps, bps, lbl);
                                                }
                                            });
                                        if sel_bps != prev_bps {
                                            format_updates
                                                .push((job.id, None, Some(sel_bps), None));
                                        }

                                        // Sample Rate
                                        let mut sel_sr = job.primary_info.format.sample_rate;
                                        let prev_sr = sel_sr;
                                        egui::ComboBox::from_id_salt(("sr", job.id))
                                            .width(92.0)
                                            .selected_text(format!("{} Hz", sel_sr))
                                            .show_ui(ui, |ui| {
                                                for &sr in AVAILABLE_SAMPLE_RATES {
                                                    ui.selectable_value(
                                                        &mut sel_sr,
                                                        sr,
                                                        format!("{} Hz", sr),
                                                    );
                                                }
                                                if !AVAILABLE_SAMPLE_RATES.contains(&prev_sr) {
                                                    ui.selectable_value(
                                                        &mut sel_sr,
                                                        prev_sr,
                                                        format!("{} Hz", prev_sr),
                                                    );
                                                }
                                            });
                                        if sel_sr != prev_sr {
                                            format_updates.push((job.id, Some(sel_sr), None, None));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
            });

        for (id, sr, bps, ch) in format_updates {
            self.state.update_format(id, sr, bps, ch);
        }
        if let Some(id) = to_remove {
            if self.preview.playing_item_id == Some(id) {
                self.preview.stop();
            }
            self.state.remove_job(id);
        }
    }
}

fn render_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(6.0, 1.5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

fn render_badge_with_tooltip(ui: &mut egui::Ui, text: &str, color: Color32, tooltip: &str) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
    let resp = egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(6.0, 1.5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        })
        .response;
    resp.on_hover_text(tooltip);
}

fn build_daw_metadata_tooltip(
    meta: &SD2RichMetadata,
    sample_rate: u32,
    t: crate::l10n::L10n,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(tr) = meta.effective_time_reference() {
        lines.push(format!(
            "BWF TimeReference: {} ({} samples)",
            format_samples_as_timecode(tr, sample_rate),
            tr
        ));
    }
    if let Some((l_ts, r_ts)) = meta.split_timestamp_mismatch {
        lines.push(t.split_tc_mismatch_warning(
            &format_samples_as_timecode(l_ts, sample_rate),
            &format_samples_as_timecode(r_ts, sample_rate),
        ));
    }
    if let Some(comment) = &meta.comment {
        lines.push(format!("Comment: {}", comment));
    }
    if !meta.regions.is_empty() {
        lines.push(format!("{}:", t.regions_badge(meta.regions.len())));
        for r in meta.regions.iter().take(12) {
            lines.push(format!(
                "  • {} ({} → {})",
                if r.name.is_empty() { "(unnamed)" } else { &r.name },
                format_samples_as_timecode(r.start_frame as u64, sample_rate),
                format_samples_as_timecode(r.stop_frame as u64, sample_rate),
            ));
        }
        if meta.regions.len() > 12 {
            lines.push(format!("  … +{}", meta.regions.len() - 12));
        }
    }
    if !meta.markers.is_empty() {
        lines.push(format!("{}:", t.markers_badge(meta.markers.len())));
        for m in meta.markers.iter().take(12) {
            lines.push(format!(
                "  • {} @ {}",
                m.name,
                format_samples_as_timecode(m.position as u64, sample_rate),
            ));
        }
        if meta.markers.len() > 12 {
            lines.push(format!("  … +{}", meta.markers.len() - 12));
        }
    }
    if !meta.loops.is_empty() {
        lines.push(format!("{}:", t.loops_badge(meta.loops.len())));
        for l in meta.loops.iter().take(8) {
            let kind = match l.loop_type {
                SD2LoopType::Forward => "Forward",
                SD2LoopType::Alternating => "Ping-Pong",
            };
            lines.push(format!(
                "  • #{} {}: {} → {}",
                l.index, kind, l.start_frame, l.end_frame
            ));
        }
    }
    lines.join("\n")
}

fn metadata_badge_style(
    source: SD2MetadataSource,
    t: crate::l10n::L10n,
) -> (&'static str, Color32) {
    let label = t.metadata_badge_text(source);
    let color = match source {
        SD2MetadataSource::ResourceFork | SD2MetadataSource::SplitPartner => {
            Color32::from_rgb(46, 184, 92)
        }
        SD2MetadataSource::AppleDouble => Color32::from_rgb(26, 178, 168),
        SD2MetadataSource::MacBinary | SD2MetadataSource::Manual => {
            Color32::from_rgb(58, 134, 245)
        }
        SD2MetadataSource::Heuristic => Color32::from_rgb(235, 148, 36),
    };
    (label, color)
}
