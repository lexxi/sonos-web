#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

use dabstick::dabplus::{Format, Stats};
use dabstick::raon::CHANNELS;
use dabstick::receiver::{Command, Config, Event, Receiver, Station};

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/dabstick-gui.png"))
        .expect("the bundled icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([520.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native("DAB+ Radio", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

enum State {
    Idle,
    Scanning { channel: &'static str, done: usize, found: usize },
    Tuning(Station),
    Playing { station: Station, bitrate: u16 },
}

struct App {
    receiver: Receiver,
    config: Config,
    filter: String,
    state: State,
    format: Option<Format>,
    text: String,
    /// URI and bytes of the current slide.
    slide: Option<(String, egui::load::Bytes)>,
    slide_count: u32,
    reception: Stats,
    error: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let config = Config::load();
        let ctx = cc.egui_ctx.clone();
        let receiver = Receiver::spawn(config.volume, move || ctx.request_repaint());
        // an optional argument names a station to start playing right away
        if let Some(wanted) = std::env::args().nth(1).map(|arg| arg.to_lowercase())
            && let Some(station) =
                config.stations.iter().find(|s| s.label.to_lowercase().contains(&wanted))
        {
            receiver.send(Command::Play(station.clone()));
        }
        Self {
            receiver,
            config,
            filter: String::new(),
            state: State::Idle,
            format: None,
            text: String::new(),
            slide: None,
            slide_count: 0,
            reception: Stats::default(),
            error: None,
        }
    }

    fn save_config(&mut self) {
        if let Err(error) = self.config.save() {
            self.error = Some(format!("{error:#}"));
        }
    }

    fn clear_programme(&mut self, ctx: &egui::Context) {
        self.format = None;
        self.text.clear();
        self.reception = Stats::default();
        if let Some((uri, _)) = self.slide.take() {
            ctx.forget_image(&uri);
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.receiver.events.try_recv() {
            match event {
                Event::ScanProgress { channel, done, found } => {
                    self.error = None;
                    self.state = State::Scanning { channel, done, found };
                }
                Event::ScanFinished(stations) => {
                    self.state = State::Idle;
                    if stations.is_empty() {
                        self.error = Some("Scan found no stations. Is an antenna connected?".into());
                    } else {
                        self.config.stations = stations;
                        self.config.stations.sort_by_key(|s| s.label.to_lowercase());
                        self.save_config();
                    }
                }
                Event::Tuning(station) => {
                    self.error = None;
                    self.clear_programme(ctx);
                    self.state = State::Tuning(station);
                }
                Event::Playing { station, bitrate } => self.state = State::Playing { station, bitrate },
                Event::Format(format) => self.format = Some(format),
                Event::Text(text) => self.text = text,
                Event::Slide(slide) => {
                    if let Some((uri, _)) = self.slide.take() {
                        ctx.forget_image(&uri);
                    }
                    self.slide_count += 1;
                    let uri = format!("bytes://slide-{}.{}", self.slide_count, slide.extension);
                    self.slide = Some((uri, slide.data.into()));
                }
                Event::Reception(stats) => self.reception = stats,
                Event::Stopped => {
                    self.state = State::Idle;
                    self.clear_programme(ctx);
                }
                Event::Error(error) => {
                    self.state = State::Idle;
                    self.error = Some(error);
                }
            }
        }
    }

    fn current_station(&self) -> Option<&Station> {
        match &self.state {
            State::Tuning(station) | State::Playing { station, .. } => Some(station),
            _ => None,
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let scanning = matches!(self.state, State::Scanning { .. });
            if scanning {
                if ui.button("Cancel scan").clicked() {
                    self.receiver.send(Command::Stop);
                }
            } else if ui.button("Scan").on_hover_text("Search all channels, about 1.5 minutes").clicked() {
                self.receiver.send(Command::Scan);
            }
            let playing = self.current_station().is_some();
            if ui.add_enabled(playing, egui::Button::new("Stop")).clicked() {
                self.receiver.send(Command::Stop);
            }
            ui.separator();
            ui.label("Volume");
            let slider = egui::Slider::new(&mut self.config.volume, 0.0..=1.0).show_value(false);
            let response = ui.add(slider);
            if response.changed() {
                self.receiver.send(Command::Volume(self.config.volume));
            }
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                self.save_config();
            }
        });
    }

    fn station_list(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter").desired_width(f32::INFINITY));
        ui.add_space(4.0);
        if self.config.stations.is_empty() {
            ui.weak("No stations yet.\nPress Scan to search.");
            return;
        }
        let filter = self.filter.to_lowercase();
        let current = self.current_station().cloned();
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for station in &self.config.stations {
                if !station.label.to_lowercase().contains(&filter) {
                    continue;
                }
                let selected = current.as_ref() == Some(station);
                let response = ui
                    .selectable_label(selected, &station.label)
                    .on_hover_text(format!("{} · {}", station.ensemble, station.channel));
                if response.clicked() {
                    clicked = Some(station.clone());
                }
            }
        });
        if let Some(station) = clicked {
            self.receiver.send(Command::Play(station));
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
                return;
            }
            match &self.state {
                State::Idle => {
                    ui.weak(format!("{} stations", self.config.stations.len()));
                }
                State::Scanning { channel, done, found } => {
                    let progress = *done as f32 / CHANNELS.len() as f32;
                    ui.add(egui::ProgressBar::new(progress).desired_width(160.0));
                    ui.label(format!("Scanning {channel} · {found} stations found"));
                }
                State::Tuning(station) => {
                    ui.spinner();
                    ui.label(format!("Tuning {} …", station.channel));
                }
                State::Playing { station, bitrate } => {
                    let format = self.format.map_or(String::new(), |f| format!(" · {f}"));
                    ui.weak(format!("{} · {} · {bitrate} kbit/s{format}", station.ensemble, station.channel));
                    let lost = self.reception.uncorrectable + self.reception.bad_aus;
                    if lost > 0 {
                        ui.separator();
                        ui.weak(format!("{lost} reception errors"));
                    }
                }
            }
        });
    }

    fn now_playing(&self, ui: &mut egui::Ui) {
        let Some(station) = self.current_station() else {
            ui.centered_and_justified(|ui| {
                ui.weak(if self.config.stations.is_empty() {
                    "Press Scan to search for stations"
                } else {
                    "Pick a station"
                });
            });
            return;
        };
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            ui.heading(&station.label);
            ui.add_space(6.0);
            // keep the text area a fixed height so the slide does not jump when text changes
            ui.allocate_ui(egui::vec2(ui.available_width(), 48.0), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&self.text).size(15.0)).wrap());
                });
            });
            ui.add_space(6.0);
            if let Some((uri, bytes)) = &self.slide {
                let image = egui::Image::from_bytes(uri.clone(), bytes.clone())
                    .max_size(ui.available_size())
                    .corner_radius(6);
                ui.add(image);
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_events(ui.ctx());

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.add_space(2.0);
            self.status_bar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::left("stations").default_size(210.0).min_size(140.0).show(ui, |ui| {
            ui.add_space(4.0);
            self.station_list(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| self.now_playing(ui));
    }
}
