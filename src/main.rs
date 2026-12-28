#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;

use core::{
    default_downloads_dir, find_duplicates, find_large_files, folder_root_stats, format_size,
    organize_folder, undo_last_sort, WorkerEvent, DUPLICATES_FOLDER,
};
use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin, Pos2, Rect,
    RichText, Rounding, Sense, Stroke, Vec2,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Ru,
    En,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Cleanup,
    Appearance,
    General,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UiScale {
    Compact,
    Standard,
    Large,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemePreset {
    Midnight,
    Obsidian,
    Slate,
    Light,
}

#[derive(Clone, Copy)]
struct Palette {
    sidebar_bg: Color32,
    panel_bg: Color32,
    divider: Color32,
    row_bg: Color32,
    row_hover: Color32,
    ctrl_bg: Color32,
    ctrl_active: Color32,
    text_primary: Color32,
    text_muted: Color32,
    log_bg: Color32,
    log_text: Color32,
    accent: Color32,
    accent_soft: Color32,
    accent_text: Color32,
    ok_green: Color32,
    radius: f32,
    is_light: bool,
}

impl Palette {
    fn build(preset: ThemePreset, accent: Color32, radius: f32) -> Self {
        let blend = |base: Color32, tint: Color32, alpha: f32| -> Color32 {
            let inv = 1.0_f32 - alpha;
            Color32::from_rgb(
                (base.r() as f32 * inv + tint.r() as f32 * alpha) as u8,
                (base.g() as f32 * inv + tint.g() as f32 * alpha) as u8,
                (base.b() as f32 * inv + tint.b() as f32 * alpha) as u8,
            )
        };

        let (sidebar_bg, panel_bg, divider, row_bg, row_hover, ctrl_bg, ctrl_active, text_primary, text_muted, log_bg, log_text, is_light) =
            match preset {
                ThemePreset::Midnight => (
                    Color32::from_rgb(8, 9, 13),
                    Color32::from_rgb(12, 14, 19),
                    Color32::from_rgb(26, 29, 38),
                    Color32::from_rgb(20, 22, 29),
                    Color32::from_rgb(27, 30, 39),
                    Color32::from_rgb(31, 35, 45),
                    Color32::from_rgb(56, 62, 76),
                    Color32::from_rgb(235, 238, 245),
                    Color32::from_rgb(130, 137, 152),
                    Color32::from_rgb(10, 11, 16),
                    Color32::from_rgb(203, 213, 225),
                    false,
                ),
                ThemePreset::Obsidian => (
                    Color32::from_rgb(4, 4, 6),
                    Color32::from_rgb(8, 8, 11),
                    Color32::from_rgb(22, 22, 28),
                    Color32::from_rgb(15, 15, 20),
                    Color32::from_rgb(23, 23, 30),
                    Color32::from_rgb(28, 28, 36),
                    Color32::from_rgb(52, 52, 64),
                    Color32::from_rgb(240, 240, 244),
                    Color32::from_rgb(132, 132, 145),
                    Color32::from_rgb(6, 6, 9),
                    Color32::from_rgb(212, 212, 216),
                    false,
                ),
                ThemePreset::Slate => (
                    Color32::from_rgb(13, 15, 20),
                    Color32::from_rgb(20, 22, 27),
                    Color32::from_rgb(34, 37, 44),
                    Color32::from_rgb(30, 32, 39),
                    Color32::from_rgb(36, 39, 47),
                    Color32::from_rgb(44, 47, 56),
                    Color32::from_rgb(76, 81, 92),
                    Color32::from_rgb(238, 240, 244),
                    Color32::from_rgb(139, 145, 157),
                    Color32::from_rgb(16, 18, 23),
                    Color32::from_rgb(209, 213, 219),
                    false,
                ),
                ThemePreset::Light => (
                    Color32::from_rgb(236, 239, 244),
                    Color32::from_rgb(246, 247, 250),
                    Color32::from_rgb(218, 223, 232),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(242, 244, 248),
                    Color32::from_rgb(229, 233, 240),
                    Color32::from_rgb(203, 210, 222),
                    Color32::from_rgb(24, 28, 36),
                    Color32::from_rgb(100, 108, 124),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(45, 52, 66),
                    true,
                ),
            };

        let accent_soft = if is_light {
            blend(Color32::WHITE, accent, 0.16_f32)
        } else {
            blend(sidebar_bg, accent, 0.16_f32)
        };
        let accent_text = if is_light {
            Color32::WHITE
        } else {
            Color32::from_rgb(10, 12, 18)
        };

        Self {
            sidebar_bg,
            panel_bg,
            divider,
            row_bg,
            row_hover,
            ctrl_bg,
            ctrl_active,
            text_primary,
            text_muted,
            log_bg,
            log_text,
            accent,
            accent_soft,
            accent_text,
            ok_green: Color32::from_rgb(74, 222, 128),
            radius,
            is_light,
        }
    }
}

const ACCENT_SWATCHES: &[(Color32, &str)] = &[
    (Color32::from_rgb(122, 162, 247), "Blue"),
    (Color32::from_rgb(56, 189, 248), "Cyan"),
    (Color32::from_rgb(52, 211, 153), "Emerald"),
    (Color32::from_rgb(167, 139, 250), "Violet"),
    (Color32::from_rgb(251, 113, 133), "Rose"),
    (Color32::from_rgb(251, 191, 36), "Amber"),
];

struct App {
    lang: Lang,
    page: Page,
    scale: UiScale,
    theme_preset: ThemePreset,
    accent: Color32,
    corner_radius: f32,
    path_text: String,
    min_mb_text: String,
    log: String,
    progress: f32,
    busy: bool,
    auto_sort: bool,
    auto_stop: Option<Arc<AtomicBool>>,
    rx: Option<Receiver<WorkerEvent>>,
    root_count: usize,
    root_size: u64,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let dir = default_downloads_dir();
        let (root_count, root_size) = folder_root_stats(&dir);
        Self {
            lang: Lang::Ru,
            page: Page::Overview,
            scale: UiScale::Standard,
            theme_preset: ThemePreset::Midnight,
            accent: ACCENT_SWATCHES[0].0,
            corner_radius: 14.0_f32,
            path_text: dir.to_string_lossy().into_owned(),
            min_mb_text: "100".to_string(),
            log: "Готово. Выберите папку и нужное действие.\n".to_string(),
            progress: 0.0_f32,
            busy: false,
            auto_sort: false,
            auto_stop: None,
            rx: None,
            root_count,
            root_size,
        }
    }

    fn palette(&self) -> Palette {
        Palette::build(self.theme_preset, self.accent, self.corner_radius)
    }

    fn t(&self, ru: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            Lang::Ru => ru,
            Lang::En => en,
        }
    }

    fn refresh_stats(&mut self) {
        let (count, size) = folder_root_stats(&PathBuf::from(&self.path_text));
        self.root_count = count;
        self.root_size = size;
    }

    fn spawn_task(
        &mut self,
        clear_log: bool,
        task: impl FnOnce(mpsc::Sender<WorkerEvent>) + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        if clear_log {
            self.log.clear();
        }
        self.progress = 0.0_f32;
        self.busy = true;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            task(tx.clone());
            let _ = tx.send(WorkerEvent::Done);
        });
    }

    fn toggle_auto_sort(&mut self) {
        if self.auto_sort {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_clone = stop.clone();
            let dir = PathBuf::from(&self.path_text);
            let msg = match self.lang {
                Lang::Ru => {
                    format!("[Автосортировка] Включена для {} (каждые 5 сек).\n", dir.display())
                }
                Lang::En => format!("[Auto-sort] Enabled for {} (every 5s).\n", dir.display()),
            };
            self.log.push_str(&msg);
            self.auto_stop = Some(stop);

            thread::spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    let _ = organize_folder(&dir, true, true, None);
                    for _ in 0..50 {
                        if stop_clone.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        } else {
            if let Some(stop) = self.auto_stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
            let msg = self.t("[Автосортировка] Выключена.\n", "[Auto-sort] Disabled.\n");
            self.log.push_str(msg);
        }
    }

    fn open_folder(&self) {
        let path = PathBuf::from(&self.path_text);
        if !path.exists() {
            return;
        }
        #[cfg(target_os = "windows")]
        let _ = Command::new("explorer").arg(&path).spawn();
        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg(&path).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = Command::new("xdg-open").arg(&path).spawn();
    }

    fn apply_scale(&self, ctx: &egui::Context) {
        let ppp = match self.scale {
            UiScale::Compact => 0.92_f32,
            UiScale::Standard => 1.0_f32,
            UiScale::Large => 1.12_f32,
        };
        ctx.set_pixels_per_point(ppp);
    }

    fn draw_log_console(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let clear_label = self.t("Очистить лог", "Clear log");
        let log_title = self.t("Журнал событий", "Activity log");

        ui.horizontal(|ui| {
            ui.label(RichText::new(log_title).size(12.5_f32).color(pal.text_muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(pill_button(clear_label, pal.ctrl_bg, pal.text_primary, pal.radius))
                    .clicked()
                {
                    self.log.clear();
                }
            });
        });
        ui.add_space(6.0_f32);

        if self.busy || self.progress > 0.0_f32 {
            let bar_rect = ui
                .allocate_space(Vec2::new(ui.available_width(), 5.0_f32))
                .1;
            ui.painter()
                .rect_filled(bar_rect, Rounding::same(3.0_f32), pal.ctrl_bg);
            let fill_w = bar_rect.width() * self.progress.clamp(0.0_f32, 1.0_f32);
            if fill_w > 0.5_f32 {
                let fill_rect =
                    Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                ui.painter()
                    .rect_filled(fill_rect, Rounding::same(3.0_f32), pal.accent);
            }
            ui.add_space(8.0_f32);
        }

        // Fill remaining static space with zero outer scrollbar
        let remaining = ui.available_height().max(90.0_f32);
        Frame::none()
            .fill(pal.log_bg)
            .rounding(Rounding::same(pal.radius))
            .inner_margin(Margin::same(12.0_f32))
            .show(ui, |ui| {
                ui.set_height((remaining - 24.0_f32).max(66.0_f32));
                egui::ScrollArea::vertical()
                    .id_salt("log_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.log)
                                .font(egui::TextStyle::Monospace)
                                .text_color(pal.log_text)
                                .desired_width(f32::INFINITY)
                                .frame(false)
                                .interactive(true),
                        );
                    });
            });
    }

    fn page_overview(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new(self.t("Обзор", "Overview"))
                .size(25.0_f32)
                .strong()
                .color(pal.text_primary),
        );
        ui.add_space(12.0_f32);

        section_label(ui, self.t("Рабочая папка", "Target folder"), pal);
        setting_row(ui, self.t("Путь", "Folder path"), None, pal, |ui| {
            let entry_w = (ui.available_width() - 188.0_f32).clamp(140.0_f32, 320.0_f32);
            let resp = ui.add_sized(
                [entry_w, 30.0_f32],
                egui::TextEdit::singleline(&mut self.path_text)
                    .margin(Margin::symmetric(10.0_f32, 6.0_f32)),
            );
            if resp.changed() {
                self.refresh_stats();
            }
            if ui
                .add(pill_button(
                    self.t("Обзор…", "Browse…"),
                    pal.ctrl_bg,
                    pal.text_primary,
                    pal.radius,
                ))
                .clicked()
            {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_directory(&self.path_text)
                    .pick_folder()
                {
                    self.path_text = folder.to_string_lossy().into_owned();
                    self.refresh_stats();
                }
            }
            if ui
                .add(pill_button(
                    self.t("Открыть", "Open"),
                    pal.ctrl_bg,
                    pal.text_primary,
                    pal.radius,
                ))
                .clicked()
            {
                self.open_folder();
            }
        });

        ui.add_space(10.0_f32);
        section_label(ui, self.t("Состояние папки", "Folder status"), pal);

        ui.columns(3, |cols| {
            let status_text = if self.busy {
                self.t("В процессе…", "Working…")
            } else {
                self.t("Готов", "Ready")
            };
            let status_color = if self.busy { pal.accent } else { pal.ok_green };

            let items = [
                (
                    self.t("Файлов в корне", "Root files"),
                    self.root_count.to_string(),
                    pal.text_primary,
                ),
                (
                    self.t("Размер (в корне)", "Root size"),
                    format_size(self.root_size),
                    pal.text_primary,
                ),
                (self.t("Статус", "Status"), status_text.to_string(), status_color),
            ];

            for (col, (lbl, val, color)) in cols.iter_mut().zip(items) {
                Frame::none()
                    .fill(pal.row_bg)
                    .rounding(Rounding::same(pal.radius))
                    .inner_margin(Margin::symmetric(14.0_f32, 10.0_f32))
                    .show(col, |ui| {
                        ui.label(RichText::new(lbl).size(11.5_f32).color(pal.text_muted));
                        ui.add_space(2.0_f32);
                        ui.label(RichText::new(val).size(17.0_f32).strong().color(color));
                    });
            }
        });

        ui.add_space(10.0_f32);
        section_label(ui, self.t("Быстрые действия", "Quick actions"), pal);

        setting_row(
            ui,
            self.t("Сортировка файлов", "Sort files"),
            Some(self.t(
                "Раскладывает файлы по категориям без перезаписи",
                "Organizes files into categories safely",
            )),
            pal,
            |ui| {
                let busy = self.busy;
                let dir = PathBuf::from(&self.path_text);
                if ui
                    .add_enabled(
                        !busy,
                        pill_button(
                            self.t("Предпросмотр", "Preview"),
                            pal.ctrl_bg,
                            pal.text_primary,
                            pal.radius,
                        ),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        let _ = organize_folder(&dir, false, false, Some(&tx));
                    });
                }
                let dir = PathBuf::from(&self.path_text);
                if ui
                    .add_enabled(
                        !busy,
                        pill_button(
                            self.t("Отсортировать", "Sort now"),
                            pal.accent,
                            pal.accent_text,
                            pal.radius,
                        ),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        let _ = organize_folder(&dir, true, false, Some(&tx));
                    });
                }
                let dir = PathBuf::from(&self.path_text);
                if ui
                    .add_enabled(
                        !busy,
                        pill_button(
                            self.t("Откат", "Undo"),
                            pal.ctrl_bg,
                            pal.text_primary,
                            pal.radius,
                        ),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        let _ = undo_last_sort(&dir, Some(&tx));
                    });
                }
            },
        );

        ui.add_space(8.0_f32);
        let auto_title = self.t("Автосортировка в фоне", "Background auto-sort");
        let auto_sub = self.t(
            "Проверяет выбранную папку каждые 5 секунд",
            "Checks the target folder every 5 seconds",
        );
        let mut auto_val = self.auto_sort;
        let mut toggled = false;
        setting_row(ui, auto_title, Some(auto_sub), pal, |ui| {
            if smooth_toggle(ui, &mut auto_val, pal).changed() {
                toggled = true;
            }
        });
        if toggled {
            self.auto_sort = auto_val;
            self.toggle_auto_sort();
        }

        ui.add_space(12.0_f32);
        self.draw_log_console(ui, pal);
    }

    fn page_cleanup(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new(self.t("Очистка", "Cleanup"))
                .size(25.0_f32)
                .strong()
                .color(pal.text_primary),
        );
        ui.add_space(12.0_f32);

        section_label(ui, self.t("Дубликаты", "Duplicates"), pal);
        setting_row(
            ui,
            self.t("Поиск копий (SHA-256)", "Scan duplicates (SHA-256)"),
            Some(self.t(
                "Сначала сравнивает размер и первые 64 КБ для скорости",
                "Compares file size and first 64 KB first for speed",
            )),
            pal,
            |ui| {
                let dir = PathBuf::from(&self.path_text);
                if ui
                    .add_enabled(
                        !self.busy,
                        pill_button(
                            self.t("Найти", "Scan"),
                            pal.ctrl_bg,
                            pal.text_primary,
                            pal.radius,
                        ),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        let _ = find_duplicates(&dir, false, Some(&tx));
                    });
                }
                let dir = PathBuf::from(&self.path_text);
                let move_lbl = match self.lang {
                    Lang::Ru => format!("В {DUPLICATES_FOLDER}"),
                    Lang::En => format!("Move to {DUPLICATES_FOLDER}"),
                };
                if ui
                    .add_enabled(
                        !self.busy,
                        pill_button(&move_lbl, pal.accent, pal.accent_text, pal.radius),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        let _ = find_duplicates(&dir, true, Some(&tx));
                    });
                }
            },
        );

        ui.add_space(10.0_f32);
        section_label(ui, self.t("Крупные файлы", "Large files"), pal);
        setting_row(
            ui,
            self.t("Порог размера (МБ)", "Minimum size (MB)"),
            Some(self.t(
                "Показывает самые тяжёлые файлы во всех подпапках",
                "Lists the largest files across subfolders",
            )),
            pal,
            |ui| {
                ui.add_sized(
                    [68.0_f32, 30.0_f32],
                    egui::TextEdit::singleline(&mut self.min_mb_text)
                        .margin(Margin::symmetric(10.0_f32, 6.0_f32)),
                );
                let min_mb = self
                    .min_mb_text
                    .replace(',', ".")
                    .parse::<f64>()
                    .unwrap_or(100.0);
                let dir = PathBuf::from(&self.path_text);
                if ui
                    .add_enabled(
                        !self.busy,
                        pill_button(
                            self.t("Показать", "Find"),
                            pal.accent,
                            pal.accent_text,
                            pal.radius,
                        ),
                    )
                    .clicked()
                {
                    self.spawn_task(true, move |tx| {
                        find_large_files(&dir, min_mb, 40, Some(&tx));
                    });
                }
            },
        );

        ui.add_space(12.0_f32);
        self.draw_log_console(ui, pal);
    }

    fn page_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: Palette) {
        ui.label(
            RichText::new(self.t("Оформление", "Appearance"))
                .size(25.0_f32)
                .strong()
                .color(pal.text_primary),
        );
        ui.add_space(12.0_f32);

        section_label(ui, self.t("Тема", "Theme"), pal);
        let mut preset = self.theme_preset;
        let lbl_midnight = self.t("Полночь", "Midnight");
        let lbl_obsidian = self.t("OLED", "Obsidian");
        let lbl_slate = self.t("Графит", "Slate");
        let lbl_light = self.t("Светлая", "Light");
        setting_row(
            ui,
            self.t("Цветовая схема", "Color scheme"),
            Some(self.t(
                "Полночь — глубокий тёмный по умолчанию",
                "Midnight is the deep dark default",
            )),
            pal,
            |ui| {
                segmented_pill(
                    ui,
                    &mut preset,
                    &[
                        (ThemePreset::Midnight, lbl_midnight),
                        (ThemePreset::Obsidian, lbl_obsidian),
                        (ThemePreset::Slate, lbl_slate),
                        (ThemePreset::Light, lbl_light),
                    ],
                    pal,
                );
            },
        );
        if preset != self.theme_preset {
            self.theme_preset = preset;
            apply_visuals(ctx, self.palette());
        }

        ui.add_space(8.0_f32);
        let mut chosen_accent = self.accent;
        setting_row(
            ui,
            self.t("Акцентный цвет", "Accent color"),
            Some(self.t(
                "Цвет кнопок, тумблеров, логотипа и активной вкладки",
                "Colors buttons, toggles, logo, and active tab",
            )),
            pal,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0_f32;
                    for &(swatch, _) in ACCENT_SWATCHES.iter().rev() {
                        let is_selected = chosen_accent == swatch;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0_f32), Sense::click());
                        let center = rect.center();
                        if is_selected {
                            ui.painter().circle_stroke(
                                center,
                                11.5_f32,
                                Stroke::new(2.0_f32, pal.text_primary),
                            );
                        }
                        ui.painter().circle_filled(center, 8.5_f32, swatch);
                        if resp.clicked() {
                            chosen_accent = swatch;
                        }
                    }
                });
            },
        );
        if chosen_accent != self.accent {
            self.accent = chosen_accent;
            apply_visuals(ctx, self.palette());
        }

        ui.add_space(8.0_f32);
        let mut radius = self.corner_radius;
        setting_row(
            ui,
            self.t("Скругление углов", "Corner rounding"),
            Some(self.t(
                "От более строгих углов до мягких капсул",
                "From sharper corners to softer pills",
            )),
            pal,
            |ui| {
                let label = format!("{radius:.0} px");
                ui.label(RichText::new(label).size(12.5_f32).color(pal.text_muted));
                ui.add(
                    egui::Slider::new(&mut radius, 6.0_f32..=18.0_f32)
                        .show_value(false)
                        .trailing_fill(true),
                );
            },
        );
        if (radius - self.corner_radius).abs() > 0.1_f32 {
            self.corner_radius = radius;
            apply_visuals(ctx, self.palette());
        }

        ui.add_space(8.0_f32);
        let mut scale = self.scale;
        let lbl_compact = self.t("Компактный", "Compact");
        let lbl_std = self.t("Стандарт", "Standard");
        let lbl_large = self.t("Крупнее", "Large");
        setting_row(
            ui,
            self.t("Размер интерфейса", "Interface scale"),
            None,
            pal,
            |ui| {
                segmented_pill(
                    ui,
                    &mut scale,
                    &[
                        (UiScale::Compact, lbl_compact),
                        (UiScale::Standard, lbl_std),
                        (UiScale::Large, lbl_large),
                    ],
                    pal,
                );
            },
        );
        if scale != self.scale {
            self.scale = scale;
            self.apply_scale(ctx);
        }
    }

    fn page_general(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new(self.t("Общие", "General"))
                .size(25.0_f32)
                .strong()
                .color(pal.text_primary),
        );
        ui.add_space(12.0_f32);

        section_label(ui, self.t("Основное", "Main"), pal);

        let mut lang = self.lang;
        setting_row(ui, self.t("Язык", "Language"), None, pal, |ui| {
            segmented_pill(
                ui,
                &mut lang,
                &[(Lang::Ru, "Русский"), (Lang::En, "English")],
                pal,
            );
        });
        self.lang = lang;

        ui.add_space(8.0_f32);

        let mut auto_val = self.auto_sort;
        let mut toggled = false;
        setting_row(
            ui,
            self.t("Автосортировка в фоне", "Background auto-sort"),
            Some(self.t("Интервал проверки — 5 секунд", "Check interval: 5 seconds")),
            pal,
            |ui| {
                if smooth_toggle(ui, &mut auto_val, pal).changed() {
                    toggled = true;
                }
            },
        );
        if toggled {
            self.auto_sort = auto_val;
            self.toggle_auto_sort();
        }
    }

    fn page_about(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new(self.t("О программе", "About"))
                .size(25.0_f32)
                .strong()
                .color(pal.text_primary),
        );
        ui.add_space(12.0_f32);

        section_label(ui, "Sweep", pal);
        setting_row(ui, self.t("Версия", "Version"), None, pal, |ui| {
            ui.label(RichText::new("v4.0 • Rust").color(pal.accent).strong());
        });
        ui.add_space(8.0_f32);
        setting_row(
            ui,
            self.t("Архитектура", "Architecture"),
            Some(self.t(
                "Нативный GUI",
                "Native GUI",
            )),
            pal,
            |ui| {
                ui.label(RichText::new("Rust").color(pal.text_muted));
            },
        );
        ui.add_space(8.0_f32);
        setting_row(
            ui,
            self.t("Режимы", "Modes"),
            Some(self.t(
                "GUI + CLI (--dry-run, --apply, --undo, --duplicates, --large-mb)",
                "GUI + CLI (--dry-run, --apply, --undo, --duplicates, --large-mb)",
            )),
            pal,
            |ui| {
                ui.label(RichText::new("Win / CLI").color(pal.text_muted));
            },
        );
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(stop) = self.auto_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            let mut finished = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    WorkerEvent::Log(line) => {
                        self.log.push_str(&line);
                        self.log.push('\n');
                    }
                    WorkerEvent::Progress(p) => self.progress = p,
                    WorkerEvent::Done => finished = true,
                }
            }
            if finished {
                self.busy = false;
                self.rx = None;
                self.refresh_stats();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }

        let pal = self.palette();

        // Left Sidebar (static)
        egui::SidePanel::left("sidebar")
            .exact_width(210.0_f32)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(pal.sidebar_bg)
                    .inner_margin(Margin::symmetric(12.0_f32, 18.0_f32))
                    .stroke(Stroke::new(1.0_f32, pal.divider)),
            )
            .show(ctx, |ui| {
                // Brand row with custom folder + sorting arrow emblem
                ui.horizontal(|ui| {
                    ui.add_space(6.0_f32);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0_f32), Sense::hover());
                    let p = ui.painter();
                    let min = rect.min;
                    let tab_color = Color32::from_rgb(
                        pal.accent.r().saturating_sub(24),
                        pal.accent.g().saturating_sub(22),
                        pal.accent.b().saturating_sub(15),
                    );
                    let tab = Rect::from_min_size(
                        Pos2::new(min.x + 1.0_f32, min.y + 3.0_f32),
                        Vec2::new(10.0_f32, 6.0_f32),
                    );
                    p.rect_filled(tab, Rounding::same(2.5_f32), tab_color);
                    let body = Rect::from_min_size(
                        Pos2::new(min.x + 1.0_f32, min.y + 6.5_f32),
                        Vec2::new(22.0_f32, 14.5_f32),
                    );
                    p.rect_filled(body, Rounding::same(4.0_f32), pal.accent);

                    let s = Stroke::new(2.2_f32, pal.accent_text);
                    p.line_segment(
                        [
                            Pos2::new(min.x + 7.5_f32, min.y + 16.5_f32),
                            Pos2::new(min.x + 16.5_f32, min.y + 10.5_f32),
                        ],
                        s,
                    );
                    p.line_segment(
                        [
                            Pos2::new(min.x + 12.2_f32, min.y + 10.5_f32),
                            Pos2::new(min.x + 16.5_f32, min.y + 10.5_f32),
                        ],
                        s,
                    );
                    p.line_segment(
                        [
                            Pos2::new(min.x + 16.5_f32, min.y + 10.5_f32),
                            Pos2::new(min.x + 16.5_f32, min.y + 14.8_f32),
                        ],
                        s,
                    );

                    ui.add_space(6.0_f32);
                    ui.label(
                        RichText::new("Sweep")
                            .size(17.0_f32)
                            .strong()
                            .color(pal.text_primary),
                    );
                });

                ui.add_space(20.0_f32);

                let nav_items = [
                    (Page::Overview, self.t("Обзор", "Overview")),
                    (Page::Cleanup, self.t("Очистка", "Cleanup")),
                    (Page::Appearance, self.t("Оформление", "Appearance")),
                    (Page::General, self.t("Общие", "General")),
                    (Page::About, self.t("О программе", "About")),
                ];

                for (page, label) in nav_items {
                    let selected = self.page == page;
                    let fill = if selected {
                        pal.accent_soft
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if selected {
                        Stroke::new(1.5_f32, pal.accent)
                    } else {
                        Stroke::NONE
                    };
                    let text_color = if selected {
                        pal.text_primary
                    } else {
                        pal.text_muted
                    };

                    let btn =
                        egui::Button::new(RichText::new(label).size(14.0_f32).color(text_color))
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(Rounding::same((pal.radius - 2.0_f32).max(6.0_f32)))
                            .min_size(Vec2::new(ui.available_width(), 38.0_f32));

                    if ui
                        .add_sized([ui.available_width(), 38.0_f32], btn)
                        .clicked()
                    {
                        self.page = page;
                    }
                    ui.add_space(4.0_f32);
                }
            });

        // Static main panel — NO outer ScrollArea!
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(pal.panel_bg)
                    .inner_margin(Margin::symmetric(24.0_f32, 20.0_f32)),
            )
            .show(ctx, |ui| match self.page {
                Page::Overview => self.page_overview(ui, pal),
                Page::Cleanup => self.page_cleanup(ui, pal),
                Page::Appearance => self.page_appearance(ui, ctx, pal),
                Page::General => self.page_general(ui, pal),
                Page::About => self.page_about(ui, pal),
            });
    }
}

fn section_label(ui: &mut egui::Ui, text: &str, pal: Palette) {
    ui.label(RichText::new(text).size(12.0_f32).color(pal.text_muted));
    ui.add_space(5.0_f32);
}

fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    pal: Palette,
    right: impl FnOnce(&mut egui::Ui),
) {
    Frame::none()
        .fill(pal.row_bg)
        .rounding(Rounding::same(pal.radius))
        .inner_margin(Margin::symmetric(16.0_f32, 10.0_f32))
        .show(ui, |ui| {
            ui.set_min_height(30.0_f32);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(14.0_f32).color(pal.text_primary));
                    if let Some(sub) = subtitle {
                        ui.label(RichText::new(sub).size(11.5_f32).color(pal.text_muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    right(ui);
                });
            });
        });
}

fn pill_button(text: &str, bg: Color32, fg: Color32, radius: f32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).size(13.0_f32).color(fg))
        .fill(bg)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same((radius - 4.0_f32).max(6.0_f32)))
        .min_size(Vec2::new(68.0_f32, 30.0_f32))
}

fn segmented_pill<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    options: &[(T, &str)],
    pal: Palette,
) {
    Frame::none()
        .fill(pal.ctrl_bg)
        .rounding(Rounding::same((pal.radius - 3.0_f32).max(6.0_f32)))
        .inner_margin(Margin::same(3.0_f32))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0_f32;
                for (val, label) in options {
                    let active = *current == *val;
                    let fill = if active {
                        pal.ctrl_active
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if active {
                        pal.text_primary
                    } else {
                        pal.text_muted
                    };
                    let btn = egui::Button::new(RichText::new(*label).size(12.5_f32).color(fg))
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same((pal.radius - 6.0_f32).max(4.0_f32)))
                        .min_size(Vec2::new(62.0_f32, 26.0_f32));
                    if ui.add(btn).clicked() {
                        *current = *val;
                    }
                }
            });
        });
}

fn smooth_toggle(ui: &mut egui::Ui, on: &mut bool, pal: Palette) -> egui::Response {
    let desired = Vec2::new(44.0_f32, 24.0_f32);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let bg = if *on {
        pal.accent
    } else if response.hovered() {
        pal.row_hover
    } else {
        pal.ctrl_bg
    };

    let radius = rect.height() * 0.5_f32;
    ui.painter().rect_filled(rect, Rounding::same(radius), bg);

    let knob_r = radius - 3.5_f32;
    let cx = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    let knob_color = if *on {
        pal.accent_text
    } else if pal.is_light {
        Color32::WHITE
    } else {
        Color32::from_rgb(209, 213, 219)
    };
    ui.painter()
        .circle_filled(Pos2::new(cx, rect.center().y), knob_r, knob_color);

    response
}

fn apply_visuals(ctx: &egui::Context, pal: Palette) {
    let mut visuals = if pal.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = pal.panel_bg;
    visuals.window_fill = pal.panel_bg;
    visuals.extreme_bg_color = pal.ctrl_bg;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.widgets.inactive.bg_fill = pal.ctrl_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.rounding = Rounding::same((pal.radius - 4.0_f32).max(6.0_f32));
    visuals.widgets.hovered.bg_fill = pal.row_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.rounding = Rounding::same((pal.radius - 4.0_f32).max(6.0_f32));
    visuals.widgets.active.bg_fill = pal.ctrl_active;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.rounding = Rounding::same((pal.radius - 4.0_f32).max(6.0_f32));
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    ctx.set_visuals(visuals);

    // Subtle thin dark scrollbar for the log console
    let mut style = (*ctx.style()).clone();
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 5.0_f32,
        handle_min_length: 24.0_f32,
        bar_inner_margin: 4.0_f32,
        bar_outer_margin: 2.0_f32,
        floating: true,
        ..Default::default()
    };
    ctx.set_style(style);
}

fn configure_smooth_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("smooth_sans".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "smooth_sans".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn try_run_cli() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return false;
    }

    let mut path = default_downloads_dir();
    let mut dry_run = false;
    let mut apply = false;
    let mut undo = false;
    let mut dups = false;
    let mut move_dups = false;
    let mut large_mb: Option<f64> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--path" if i + 1 < args.len() => {
                path = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--dry-run" => dry_run = true,
            "--apply" => apply = true,
            "--undo" => undo = true,
            "--duplicates" => dups = true,
            "--move-duplicates" => move_dups = true,
            "--large-mb" if i + 1 < args.len() => {
                large_mb = args[i + 1].replace(',', ".").parse::<f64>().ok();
                i += 1;
            }
            "--help" | "-h" => {
                println!(
                    "Sweep (Rust)\n\
                     Flags: --path DIR | --dry-run | --apply | --undo | --duplicates | --move-duplicates | --large-mb N"
                );
                return true;
            }
            _ => {}
        }
        i += 1;
    }

    if undo {
        let _ = undo_last_sort(&path, None);
    }
    if apply {
        let _ = organize_folder(&path, true, false, None);
    } else if dry_run {
        let _ = organize_folder(&path, false, false, None);
    }
    if move_dups {
        let _ = find_duplicates(&path, true, None);
    } else if dups {
        let _ = find_duplicates(&path, false, None);
    }
    if let Some(mb) = large_mb {
        find_large_files(&path, mb, 40, None);
    }
    true
}

fn build_sweep_icon() -> egui::IconData {
    let size: usize = 64;
    let ss: usize = 4; // 4x supersampling for crisp anti-aliased edges
    let inv_ss = 1.0_f32 / (ss as f32);
    let inv_samples = 1.0_f32 / ((ss * ss) as f32);
    let mut rgba = vec![0u8; size * size * 4];

    let dist_to_segment = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let abx = bx - ax;
        let aby = by - ay;
        let len_sq = abx * abx + aby * aby;
        let t = if len_sq > 0.0_f32 {
            (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0_f32, 1.0_f32)
        } else {
            0.0_f32
        };
        let cx = ax + t * abx;
        let cy = ay + t * aby;
        ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
    };

    let rounded_rect_sdf = |px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32| -> f32 {
        let qx = (px - cx).abs() - (hw - r);
        let qy = (py - cy).abs() - (hh - r);
        let ox = qx.max(0.0_f32);
        let oy = qy.max(0.0_f32);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0_f32) - r
    };

    // Colors: dark rounded background (#0c0e13), pastel-blue folder (#7aa2f7), arrow cut (#0c0e13)
    let bg = (12.0_f32, 14.0_f32, 19.0_f32);
    let fg = (122.0_f32, 162.0_f32, 247.0_f32);
    let fg_tab = (98.0_f32, 138.0_f32, 232.0_f32);

    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0_f32;
            let mut g_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut a_acc = 0.0_f32;

            for sy in 0..ss {
                for sx in 0..ss {
                    let u = ((x as f32) + ((sx as f32) + 0.5_f32) * inv_ss) / (size as f32);
                    let v = ((y as f32) + ((sy as f32) + 0.5_f32) * inv_ss) / (size as f32);

                    // Outer dark rounded square
                    if rounded_rect_sdf(u, v, 0.5_f32, 0.5_f32, 0.48_f32, 0.48_f32, 0.22_f32) > 0.0_f32 {
                        continue;
                    }

                    // Folder tab (top-left) and folder body
                    let in_tab = rounded_rect_sdf(u, v, 0.34_f32, 0.31_f32, 0.16_f32, 0.09_f32, 0.055_f32) <= 0.0_f32;
                    let in_body = rounded_rect_sdf(u, v, 0.50_f32, 0.56_f32, 0.32_f32, 0.22_f32, 0.075_f32) <= 0.0_f32;

                    // Diagonal upward-right sorting arrow inside folder
                    let arrow_w = 0.042_f32;
                    let on_shaft = dist_to_segment(u, v, 0.39_f32, 0.65_f32, 0.60_f32, 0.46_f32) <= arrow_w;
                    let on_head1 = dist_to_segment(u, v, 0.47_f32, 0.46_f32, 0.60_f32, 0.46_f32) <= arrow_w;
                    let on_head2 = dist_to_segment(u, v, 0.60_f32, 0.46_f32, 0.60_f32, 0.58_f32) <= arrow_w;
                    let in_arrow = on_shaft || on_head1 || on_head2;

                    let (cr, cg, cb) = if in_arrow {
                        bg
                    } else if in_body {
                        fg
                    } else if in_tab {
                        fg_tab
                    } else {
                        bg
                    };

                    r_acc += cr;
                    g_acc += cg;
                    b_acc += cb;
                    a_acc += 255.0_f32;
                }
            }

            let idx = (y * size + x) * 4;
            if a_acc > 0.0_f32 {
                let norm = 1.0_f32 / (a_acc / 255.0_f32);
                rgba[idx] = (r_acc * norm).round().clamp(0.0_f32, 255.0_f32) as u8;
                rgba[idx + 1] = (g_acc * norm).round().clamp(0.0_f32, 255.0_f32) as u8;
                rgba[idx + 2] = (b_acc * norm).round().clamp(0.0_f32, 255.0_f32) as u8;
                rgba[idx + 3] = (a_acc * inv_samples).round().clamp(0.0_f32, 255.0_f32) as u8;
            }
        }
    }

    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn main() -> eframe::Result<()> {
    if try_run_cli() {
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Sweep")
            .with_inner_size([940.0_f32, 650.0_f32])
            .with_min_inner_size([820.0_f32, 560.0_f32])
            .with_icon(Arc::new(build_sweep_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "Sweep",
        options,
        Box::new(|cc| {
            configure_smooth_fonts(&cc.egui_ctx);
            apply_visuals(
                &cc.egui_ctx,
                Palette::build(ThemePreset::Midnight, ACCENT_SWATCHES[0].0, 14.0_f32),
            );
            Ok(Box::new(App::new(cc)))
        }),
    )
}