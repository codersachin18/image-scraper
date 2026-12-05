#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scrape;

use eframe::egui;
use scrape::{scrape_page, DownloadedImage, ScrapeResult};
use std::{
    path::PathBuf,
    process::Command,
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
    time::Duration,
};

const BG: egui::Color32 = egui::Color32::from_rgb(11, 14, 22);
const PANEL: egui::Color32 = egui::Color32::from_rgb(20, 25, 37);
const PANEL_RAISED: egui::Color32 = egui::Color32::from_rgb(26, 32, 47);
const BORDER: egui::Color32 = egui::Color32::from_rgb(48, 57, 78);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(112, 132, 255);
const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(133, 151, 255);
const LOGO_BG: egui::Color32 = egui::Color32::from_rgb(8, 10, 15);
const BUTTON_BG: egui::Color32 = egui::Color32::from_rgb(23, 26, 33);
const BUTTON_BORDER: egui::Color32 = egui::Color32::from_rgb(72, 79, 94);
const TEXT: egui::Color32 = egui::Color32::from_rgb(235, 239, 249);
const MUTED: egui::Color32 = egui::Color32::from_rgb(150, 161, 181);
const ERROR: egui::Color32 = egui::Color32::from_rgb(255, 139, 151);
const CARD_WIDTH: f32 = 236.0;

struct PreviewImage {
    file_name: String,
    bytes: Vec<u8>,
    texture: Option<egui::TextureHandle>,
}

struct ImageScrapperApp {
    page_url: String,
    is_scraping: bool,
    status: String,
    error: Option<String>,
    warnings: Vec<String>,
    output_folder: Option<PathBuf>,
    images: Vec<PreviewImage>,
    result_receiver: Option<Receiver<Result<ScrapeResult, String>>>,
}

impl Default for ImageScrapperApp {
    fn default() -> Self {
        Self {
            page_url: String::new(),
            is_scraping: false,
            status: "Paste a webpage link to get started.".to_owned(),
            error: None,
            warnings: Vec::new(),
            output_folder: None,
            images: Vec::new(),
            result_receiver: None,
        }
    }
}

impl ImageScrapperApp {
    fn new(creation_context: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = egui::Color32::from_rgb(14, 18, 27);
        visuals.faint_bg_color = PANEL_RAISED;
        visuals.widgets.noninteractive.bg_fill = PANEL;
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
        visuals.widgets.inactive.bg_fill = PANEL_RAISED;
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(12);
        visuals.widgets.hovered.bg_fill = BORDER;
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(12);
        visuals.widgets.active.bg_fill = ACCENT;
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(12);
        visuals.selection.bg_fill = ACCENT;
        visuals.hyperlink_color = ACCENT_HOVER;
        visuals.error_fg_color = ERROR;
        creation_context.egui_ctx.set_visuals(visuals);
        Self::default()
    }

    fn start_scrape(&mut self, ctx: egui::Context) {
        let url = self.page_url.trim().to_owned();
        let (sender, receiver) = mpsc::channel();
        self.result_receiver = Some(receiver);
        self.is_scraping = true;
        self.status = "Reading the page and downloading its images...".to_owned();
        self.error = None;
        self.warnings.clear();
        self.images.clear();
        self.output_folder = None;

        thread::spawn(move || {
            let result = scrape_page(&url).map_err(|error| format!("{error:#}"));
            let _ = sender.send(result);
            ctx.request_repaint();
        });
    }

    fn receive_result(&mut self) {
        let Some(receiver) = &self.result_receiver else {
            return;
        };

        match receiver.try_recv() {
            Ok(Ok(result)) => {
                self.status = format!(
                    "Saved {} image(s) to {}",
                    result.images.len(),
                    result.output_folder.display()
                );
                self.output_folder = Some(result.output_folder);
                self.warnings = result.warnings;
                self.images = result.images.into_iter().map(PreviewImage::from).collect();
                self.is_scraping = false;
                self.result_receiver = None;
            }
            Ok(Err(error)) => {
                self.error = Some(error);
                self.status = "Scraping did not complete.".to_owned();
                self.is_scraping = false;
                self.result_receiver = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.error = Some("The scraping task stopped unexpectedly.".to_owned());
                self.status = "Scraping did not complete.".to_owned();
                self.is_scraping = false;
                self.result_receiver = None;
            }
        }
    }

    fn show_image_grid(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(14.0, 14.0);
            for (index, image) in self.images.iter_mut().enumerate() {
                if image.texture.is_none() {
                    if let Ok(decoded) = image::load_from_memory(&image.bytes) {
                        let thumbnail = decoded.thumbnail(480, 320).to_rgba8();
                        let size = [thumbnail.width() as usize, thumbnail.height() as usize];
                        let color_image =
                            egui::ColorImage::from_rgba_unmultiplied(size, thumbnail.as_raw());
                        image.texture = Some(ui.ctx().load_texture(
                            &image.file_name,
                            color_image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }

                card_frame(PANEL)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            let image_width = CARD_WIDTH - 20.0;
                            ui.set_width(image_width);
                            if let Some(texture) = &image.texture {
                                ui.add_sized(
                                    [image_width, 156.0],
                                    egui::Image::new(texture)
                                        .fit_to_exact_size(egui::vec2(image_width, 156.0)),
                                );
                            } else {
                                egui::Frame::new()
                                    .fill(BG)
                                    .corner_radius(egui::CornerRadius::same(10))
                                    .show(ui, |ui| {
                                        ui.allocate_ui(egui::vec2(image_width, 156.0), |ui| {
                                            ui.centered_and_justified(|ui| {
                                                ui.label(
                                                    egui::RichText::new("Preview unavailable")
                                                        .color(MUTED),
                                                );
                                            });
                                        });
                                    });
                            }
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{:02}", index + 1))
                                        .small()
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.add_sized(
                                    [image_width - 78.0, 18.0],
                                    egui::Label::new(
                                        egui::RichText::new(&image.file_name).small().color(TEXT),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{:.0} KB",
                                                image.bytes.len() as f32 / 1024.0
                                            ))
                                            .small()
                                            .color(MUTED),
                                        );
                                    },
                                );
                            });
                        });
                    });
            }
        });
    }
}

impl From<DownloadedImage> for PreviewImage {
    fn from(image: DownloadedImage) -> Self {
        Self {
            file_name: image.file_name,
            bytes: image.bytes,
            texture: None,
        }
    }
}

impl eframe::App for ImageScrapperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_result();
        if self.is_scraping {
            ctx.request_repaint_after(Duration::from_millis(80));
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        card_frame(PANEL).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(52.0, 52.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    icon_rect,
                                    egui::CornerRadius::same(16),
                                    LOGO_BG,
                                );
                                ui.painter().text(
                                    icon_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "IS",
                                    egui::FontId::proportional(18.0),
                                    egui::Color32::WHITE,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("Image Scraper")
                                            .size(27.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Preview and save images from a webpage",
                                        )
                                        .size(14.0)
                                        .color(MUTED),
                                    );
                                });
                            });
                        });

                        ui.add_space(16.0);
                        card_frame(PANEL).show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("PAGE URL")
                                    .size(11.0)
                                    .strong()
                                    .color(MUTED),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                let button_width = 158.0;
                                let input_width =
                                    (ui.available_width() - button_width - 12.0).max(180.0);
                                ui.add_sized(
                                    [input_width, 52.0],
                                    egui::TextEdit::singleline(&mut self.page_url)
                                        .hint_text("Paste a webpage link, e.g. https://…")
                                        .desired_width(input_width)
                                        .margin(egui::vec2(14.0, 14.0)),
                                );

                                let button_text = if self.is_scraping {
                                    "Scraping…"
                                } else {
                                    "Scrape images"
                                };
                                let can_start =
                                    !self.is_scraping && !self.page_url.trim().is_empty();
                                if ui
                                    .add_enabled(
                                        can_start,
                                        egui::Button::new(
                                            egui::RichText::new(button_text)
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(BUTTON_BG)
                                        .stroke(egui::Stroke::new(1.0_f32, BUTTON_BORDER))
                                        .corner_radius(egui::CornerRadius::same(12))
                                        .min_size(egui::vec2(button_width, 52.0)),
                                    )
                                    .clicked()
                                {
                                    self.start_scrape(ctx.clone());
                                }
                            });
                            ui.add_space(9.0);
                            ui.label(
                                egui::RichText::new(
                                    "Only save images you’re allowed to use  ·  One page  ·  Up to 50 images",
                                )
                                .size(12.0)
                                .color(MUTED),
                            );
                        });

                        ui.add_space(16.0);
                        if self.is_scraping {
                            card_frame(PANEL_RAISED).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Spinner::new()
                                            .size(20.0)
                                            .color(ACCENT_HOVER),
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new("Working on it")
                                                .strong()
                                                .color(TEXT),
                                        );
                                        ui.label(
                                            egui::RichText::new(&self.status)
                                                .small()
                                                .color(MUTED),
                                        );
                                    });
                                });
                            });
                        } else if let Some(error) = &self.error {
                            card_frame(egui::Color32::from_rgb(43, 24, 34)).show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Couldn’t finish scraping")
                                        .strong()
                                        .color(ERROR),
                                );
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new(error).color(TEXT));
                            });
                        } else if !self.images.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Saved images")
                                        .size(19.0)
                                        .strong()
                                        .color(TEXT),
                                );
                                ui.label(
                                    egui::RichText::new(self.images.len().to_string())
                                        .small()
                                        .strong()
                                        .color(ACCENT_HOVER),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let Some(folder) = &self.output_folder {
                                            if ui
                                                .add(
                                                    egui::Button::new("Open folder")
                                                        .corner_radius(
                                                            egui::CornerRadius::same(10),
                                                        ),
                                                )
                                                .clicked()
                                            {
                                                if let Err(error) =
                                                    Command::new("explorer").arg(folder).spawn()
                                                {
                                                    self.error = Some(format!(
                                                        "Could not open the download folder: {error}"
                                                    ));
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                            if let Some(folder) = &self.output_folder {
                                ui.label(
                                    egui::RichText::new(folder.display().to_string())
                                        .small()
                                        .color(MUTED),
                                );
                            }
                            ui.add_space(12.0);
                            self.show_image_grid(ui);
                        } else {
                            card_frame(PANEL).show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(24.0);
                                    ui.label(
                                        egui::RichText::new("IMG")
                                            .size(18.0)
                                            .strong()
                                            .color(ACCENT_HOVER),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Your image previews will appear here")
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Paste a page link above to get started.",
                                        )
                                        .size(13.0)
                                        .color(MUTED),
                                    );
                                    ui.add_space(24.0);
                                });
                            });
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(&self.status).color(MUTED));
                        }

                        if !self.warnings.is_empty() {
                            ui.add_space(10.0);
                            card_frame(PANEL).show(ui, |ui| {
                                ui.collapsing(
                                    egui::RichText::new(format!(
                                        "{} image(s) skipped",
                                        self.warnings.len()
                                    ))
                                    .color(MUTED),
                                    |ui| {
                                        for warning in &self.warnings {
                                            ui.label(
                                                egui::RichText::new(warning).small().color(MUTED),
                                            );
                                        }
                                    },
                                );
                            });
                        }
                    });
            });
    }
}

fn card_frame(fill: egui::Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(egui::CornerRadius::same(18))
        .inner_margin(egui::Margin::same(18))
}

fn app_icon() -> egui::IconData {
    let size = 64_u32;
    let scale = 4_u32;
    let spacing = 4_u32;
    let start_x = (size - (10 * scale + spacing)) / 2;
    let start_y = (size - 7 * scale) / 2;
    let glyphs: [[u8; 7]; 2] = [
        [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111,
        ],
        [
            0b11111, 0b10000, 0b10000, 0b11111, 0b00001, 0b00001, 0b11111,
        ],
    ];
    let mut rgba = vec![0_u8; (size * size * 4) as usize];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[8, 10, 15, 255]);
    }

    for (glyph_index, glyph) in glyphs.iter().enumerate() {
        let glyph_x = start_x + glyph_index as u32 * (5 * scale + spacing);
        for (row, bits) in glyph.iter().enumerate() {
            for column in 0..5_u32 {
                if bits & (1 << (4 - column)) == 0 {
                    continue;
                }
                for y in 0..scale {
                    for x in 0..scale {
                        let pixel_x = glyph_x + column * scale + x;
                        let pixel_y = start_y + row as u32 * scale + y;
                        let index = ((pixel_y * size + pixel_x) * 4) as usize;
                        rgba[index..index + 4].copy_from_slice(&[245, 247, 252, 255]);
                    }
                }
            }
        }
    }

    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 720.0])
            .with_min_inner_size([640.0, 480.0])
            .with_icon(Arc::new(app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "Image Scraper",
        options,
        Box::new(|creation_context| Ok(Box::new(ImageScrapperApp::new(creation_context)))),
    )
}
