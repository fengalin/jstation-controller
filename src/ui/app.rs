use std::{
    borrow::Cow,
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock},
};

use iced::{
    alignment,
    widget::{column, container, progress_bar, row, scrollable, space, Column, Text},
    Element, Font, Length, Padding, Task, Theme,
};

use crate::config::Config;
use crate::jstation::{
    self,
    data::{dsp, Program, ProgramId, ProgramNb, ProgramsBank},
    dump::{Dump, DumpKind},
    prelude::*,
};
use crate::midi;
use crate::ui::{self, style, widget};

pub static APP_NAME: LazyLock<Arc<str>> = LazyLock::new(|| "J-Station Controller".into());

static PROGRAMS_BANKS: LazyLock<Cow<'static, [ProgramsBank]>> =
    LazyLock::new(|| vec![ProgramsBank::User, ProgramsBank::Factory].into());

struct DumpDialog {
    inner: rfd::FileDialog,
}

impl DumpDialog {
    fn new(folder: Option<&Path>) -> Self {
        let mut inner = rfd::FileDialog::new().add_filter("Sysex", &["syx"]);

        if let Some(folder) = folder {
            inner = inner.set_directory(folder);
        }

        Self { inner }
    }

    fn pick(self) -> Option<PathBuf> {
        self.inner.pick_file()
    }

    fn save(self, file_name: &str) -> Option<PathBuf> {
        self.inner.set_file_name(file_name).save_file()
    }
}

pub struct App {
    jstation: ui::JStation,

    ports: Rc<RefCell<ui::midi::Ports>>,
    scanner_ctx: Option<midi::scanner::Context>,
    starting: bool,

    panel: Panel,
    pending_import: Option<PendingImport>,
    use_dark_them: bool,
    status_text: Cow<'static, str>,
    config: Config,
}

impl App {
    fn handle_device_evt(
        &mut self,
        res: Result<jstation::Message, jstation::Error>,
    ) -> Result<Task<Message>, Error> {
        use jstation::Message::*;
        match res {
            Ok(SysEx(sysex)) => {
                use jstation::Procedure::*;
                match sysex.proc {
                    WhoAmIResp(_) => {
                        self.jstation.handle_device(SysEx(sysex)).inspect_err(|_| {
                            self.ports.borrow_mut().set_disconnected();
                        })?;

                        self.set_status("Found J-Station");

                        let (port_in, port_out) = self
                            .jstation
                            .iface()
                            .connected_ports()
                            .expect("Not connected");
                        self.ports.borrow_mut().set_ports(port_in, port_out);

                        return Ok(Task::done(Message::HideModal));
                    }
                    EndBankDumpResp(_) => {
                        self.starting = false;
                        self.jstation.handle_device(SysEx(sysex))?
                    }
                    _ => self.jstation.handle_device(SysEx(sysex))?,
                }
            }
            Ok(ChannelVoice(cv)) => self.jstation.handle_device(ChannelVoice(cv))?,
            Err(err) if err.is_handshake_timeout() => {
                if let Some(scanner_ctx) = self.scanner_ctx.take() {
                    self.scanner_ctx = self.jstation.scan_next(scanner_ctx);
                }

                if self.scanner_ctx.is_none() {
                    self.jstation.clear();
                    self.ports.borrow_mut().set_disconnected();
                    self.starting = false;
                    self.panel = Panel::MidiConnection;

                    return Err(Error::JStationNotFound);
                }
            }
            Err(err) => {
                // Switch to true to panic on first error
                if false {
                    panic!("{err}");
                } else {
                    Err(err)?;
                }
            }
        }

        if let Some(outcome) = self.jstation.take_restore_outcome() {
            return Ok(Task::done(Message::RestoreFinished(outcome)));
        }

        Ok(Task::none())
    }

    fn set_status(&mut self, status: impl Into<Cow<'static, str>>) {
        self.status_text = status.into();
    }

    fn clear_status(&mut self) {
        self.status_text = Default::default();
    }

    fn show_error(&mut self, err: impl ToString) {
        let err = err.to_string();
        log::error!("{err}");
        self.status_text = err.into();
    }

    fn refresh_ports(&mut self) {
        match self.jstation.refresh() {
            Ok(()) => self.ports.borrow_mut().update_from(self.jstation.iface()),
            Err(err) => self.show_error(format!("Midi ports not found: {err}")),
        }
    }

    fn get_export_file_name(&self, kind: DumpKind) -> Option<String> {
        match kind {
            DumpKind::Bank => Some(format!(
                "J-Station {} Backup.syx",
                self.jstation.programs_bank()
            )),
            DumpKind::Program => {
                let prog_id = self.jstation.cur_prog_id()?;
                let name = self.jstation.get_program(prog_id)?.name();

                Some(format!("{} {}.syx", prog_id.nb(), name))
            }
        }
    }

    fn apply_import(&mut self, path: PathBuf, program: Program) -> Result<(), Error> {
        self.jstation.import_program(&program)?;
        self.set_status(format!("Imported program from {}", path.display()));
        self.panel = Panel::Main;

        Ok(())
    }

    fn export_dump(&mut self, kind: DumpKind, path: &Path) -> Result<(), Error> {
        let (bytes, noun) = match kind {
            DumpKind::Bank => (
                self.jstation
                    .export_bank()
                    .ok_or_else(|| Error::NoProgramsLoaded(self.jstation.programs_bank()))?,
                "bank",
            ),
            DumpKind::Program => (
                self.jstation
                    .export_program()
                    .ok_or(Error::NoCurrentProgram)?,
                "program",
            ),
        };

        std::fs::write(path, bytes).map_err(|source| Error::WriteDumpFile {
            path: path.to_path_buf(),
            source,
        })?;

        self.set_status(format!("Exported {noun} to {}", path.display()));

        Ok(())
    }
}

impl App {
    pub fn boot() -> (App, Task<Message>) {
        let mut app = App {
            jstation: ui::JStation::new(),

            ports: RefCell::new(ui::midi::Ports::default()).into(),
            scanner_ctx: None,
            starting: true,

            panel: Panel::default(),
            pending_import: None,
            use_dark_them: true,
            status_text: Default::default(),
            config: Config::load(),
        };

        app.refresh_ports();

        (app, Task::done(Message::StartScan))
    }

    pub fn title(&self) -> String {
        APP_NAME.to_string()
    }

    pub fn theme(&self) -> Theme {
        if self.use_dark_them {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    pub fn update(&mut self, event: Message) -> Task<Message> {
        use Message::*;
        let res = match event {
            JStation(res) => match self.handle_device_evt(res) {
                Ok(cmd) => {
                    self.clear_status();
                    return cmd;
                }
                Err(err) => {
                    self.starting = false;
                    Err(err)
                }
            },
            Parameter(param) => {
                self.jstation.update_param(param);
                Ok(())
            }
            SelectProgram(prog_id) => self.jstation.change_program(prog_id).map_err(Into::into),
            StoreTo(prog_nb) => {
                self.panel = Panel::Main;
                self.jstation.store_to(prog_nb).map_err(Into::into)
            }
            ShowStoreTo => {
                self.panel = Panel::StoreTo;
                Ok(())
            }
            Undo => self.jstation.undo().map_err(Into::into),
            Rename(name) => {
                self.jstation.rename(name);
                Ok(())
            }
            HideModal => {
                if self.panel.is_tuner() {
                    let _ = self.jstation.tuner_off();
                }

                self.jstation.cancel_restore();
                self.pending_import = None;
                self.panel = Panel::Main;
                Ok(())
            }
            SelectProgramsBank(bank) => {
                self.jstation.select_bank(bank);
                Ok(())
            }
            StartScan => {
                log::debug!("Scanning Midi ports for J-Station");
                self.scanner_ctx = self.jstation.start_scan();

                if self.scanner_ctx.is_none() {
                    self.set_status("Couldn't scan for J-Station");
                    self.starting = false;
                    self.panel = Panel::MidiConnection;
                }

                return Task::none();
            }
            UtilitySettings(settings) => {
                self.jstation.update_utility_settings(settings);
                Ok(())
            }
            Midi(ui::midi::Selection { port_in, port_out }) => {
                use midi::Scannable;
                self.jstation
                    .connect(port_in, port_out)
                    .map(|_| ())
                    .map_err(|err| {
                        self.jstation.clear();
                        self.ports.borrow_mut().set_disconnected();
                        err.into()
                    })
            }
            UseDarkTheme(use_dark) => {
                self.use_dark_them = use_dark;
                Ok(())
            }
            ShowMidiConnection => {
                self.panel = Panel::MidiConnection;
                Ok(())
            }
            ShowTuner => match self.jstation.tuner_on() {
                Ok(()) => {
                    self.panel = Panel::Tuner;
                    Ok(())
                }
                Err(err) => Err(err.into()),
            },
            ShowUtilitySettings => {
                self.panel = Panel::UtilitySettings;
                Ok(())
            }
            ShowImportExport => {
                self.panel = Panel::ImportExport;
                Ok(())
            }
            PickImport(kind) => {
                let folder = self.config.dump_folder().map(Path::to_path_buf);

                return Task::perform(
                    smol::unblock(move || DumpDialog::new(folder.as_deref()).pick()),
                    move |path| Import(kind, path),
                );
            }
            PickExport(kind) => {
                let Some(file_name) = self.get_export_file_name(kind) else {
                    self.show_error(Error::NoCurrentProgram);
                    return Task::none();
                };
                let folder = self.config.dump_folder().map(Path::to_path_buf);

                return Task::perform(
                    smol::unblock(move || DumpDialog::new(folder.as_deref()).save(&file_name)),
                    move |path| Export(kind, path),
                );
            }
            Import(kind, path) => {
                if let Some(path) = path {
                    self.config.set_dump_folder_from_file(&path);

                    match PendingImport::read(kind, &path) {
                        Ok(pending) => self.pending_import = Some(pending),
                        Err(err) => self.show_error(err),
                    }
                }

                return Task::none();
            }
            AcceptImport => {
                if let Some(pending) = self.pending_import.take() {
                    let result = match pending {
                        PendingImport::Bank { path, programs } => {
                            let result = self.jstation.start_restore(&programs);
                            self.pending_import = Some(PendingImport::Bank { path, programs });

                            result.map_err(Into::into)
                        }
                        PendingImport::Program { path, program } => {
                            self.apply_import(path, program)
                        }
                    };

                    if let Err(err) = result {
                        self.show_error(err);
                    }
                }

                return Task::none();
            }
            RestoreFinished(outcome) => {
                let Some(PendingImport::Bank { path, .. }) = self.pending_import.take() else {
                    log::error!("Restore outcome without a pending bank import");
                    return Task::none();
                };

                match outcome {
                    Ok(count) => {
                        let noun = if count == 1 { "program" } else { "programs" };
                        self.set_status(format!("Imported {count} {noun} from {}", path.display()));
                        self.panel = Panel::Main;
                    }
                    Err(err) => self.show_error(err),
                }

                return Task::none();
            }
            CancelImport => {
                self.pending_import = None;
                Ok(())
            }
            CancelRestore => {
                self.jstation.cancel_restore();
                self.pending_import = None;
                Ok(())
            }
            Export(kind, path) => {
                if let Some(path) = path {
                    self.config.set_dump_folder_from_file(&path);

                    match self.export_dump(kind, &path) {
                        Ok(()) => self.panel = Panel::Main,
                        Err(err) => self.show_error(err),
                    }
                }

                return Task::none();
            }
        };

        match res {
            Ok(()) => self.clear_status(),
            Err(err) => self.show_error(err),
        }

        Task::none()
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        self.jstation.subscription().map(Message::JStation)
    }

    pub fn view(&self) -> Element<'_, Message> {
        use Message::*;

        if self.starting
            || self.jstation.bank_dump_in_progress()
            || self.jstation.factory_download_in_progress()
        {
            return self.loading_view();
        }

        let content: Element<_> = match self.panel {
            Panel::Main => {
                let mut dsp = column![
                    ui::compressor::Panel::new(self.jstation.dsp().compressor),
                    ui::wah_expr::Panel::new(
                        self.jstation.dsp().expression,
                        self.jstation.dsp().pedal,
                        self.jstation.dsp().wah,
                    ),
                ]
                .spacing(11);

                let effect_post = self.jstation.dsp().effect.post;

                if !effect_post.is_true() {
                    dsp = dsp.push(ui::effect::Panel::new(self.jstation.dsp().effect));
                }

                dsp = dsp.push(ui::amp::Panel::new(self.jstation.dsp().amp));

                dsp = dsp.push(row![
                    ui::dsp_cell(ui::cabinet::Panel::new(self.jstation.dsp().cabinet)),
                    space().width(Length::Fixed(10f32)),
                    ui::dsp_cell(ui::noise_gate::Panel::new(self.jstation.dsp().noise_gate)),
                ]);

                if effect_post.is_true() {
                    dsp = dsp.push(ui::effect::Panel::new(self.jstation.dsp().effect));
                }

                dsp = dsp.push(ui::delay::Panel::new(self.jstation.dsp().delay));
                dsp = dsp.push(ui::reverb::Panel::new(self.jstation.dsp().reverb));

                let progs = Column::with_children(
                    ProgramNb::enumerate()
                        .map(|prog_nb| {
                            let prog_id = ProgramId::new(self.jstation.programs_bank(), prog_nb);

                            let style = if self.jstation.cur_prog_id() == Some(prog_id) {
                                ui::style::Button::ListItemSelected
                            } else {
                                ui::style::Button::ListItem
                            };

                            iced::widget::Button::new(row![
                                ui::value_label(prog_id.nb().to_string()),
                                space().width(Length::Fixed(5f32)),
                                ui::value_label(
                                    self.jstation
                                        .get_program(prog_id)
                                        .map_or("", Program::name)
                                        .to_string()
                                )
                                .width(Length::Fill),
                            ])
                            .on_press(SelectProgram(prog_id))
                            // Vertical padding tuned so the list bottom aligns
                            // with the DSP column bottom (1-line program names)
                            .padding([4.3, 10.0])
                            .style(style.style_fn())
                            .into()
                        })
                        .collect::<Vec<Element<_>>>(),
                );

                let mut left_header = row![
                    ui::button("Settings...")
                        .on_press(ShowUtilitySettings)
                        .style(style::Button::Default.style_fn()),
                    space().width(Length::Fixed(10f32)),
                    ui::button("MIDI...")
                        .on_press(ShowMidiConnection)
                        .style(style::Button::Default.style_fn()),
                    space().width(Length::Fixed(10f32)),
                    ui::button("Tuner...")
                        .on_press(ShowTuner)
                        .style(style::Button::Default.style_fn()),
                    space().width(Length::Fixed(10f32)),
                    ui::text_input("program name", self.jstation.dsp().name.as_str())
                        .on_input(Rename)
                        .width(Length::Fill),
                ]
                .width(widget::DEFAULT_DSP_WIDTH);

                if self.jstation.iface().is_connected() {
                    left_header = left_header.push(space().width(Length::Fixed(10f32)));

                    if self.jstation.has_changed() {
                        left_header = left_header.push(
                            ui::button("Undo")
                                .on_press(Undo)
                                .style(style::Button::Default.style_fn()),
                        );
                        left_header = left_header.push(space().width(Length::Fixed(10f32)));
                    }

                    left_header = left_header.push(
                        ui::button("Store...")
                            .on_press(ShowStoreTo)
                            .style(style::Button::Active.style_fn()),
                    );
                }

                let mut right_header = row![ui::pick_list(
                    PROGRAMS_BANKS.clone(),
                    Some(self.jstation.programs_bank()),
                    move |bank| { SelectProgramsBank(bank) }
                )
                .width(Length::Fill)];

                if self.jstation.iface().is_connected() {
                    right_header = right_header.push(space().width(Length::Fixed(10f32))).push(
                        ui::button("Import/Export...")
                            .on_press(ShowImportExport)
                            .style(style::Button::Default.style_fn()),
                    );
                }

                column![
                    row![
                        left_header,
                        space().width(widget::DSP_PROGRAM_SPACING),
                        right_header
                    ],
                    space().height(Length::Fixed(10f32)),
                    row![
                        scrollable(dsp),
                        space().width(widget::DSP_PROGRAM_SPACING),
                        scrollable(progs),
                    ],
                ]
                .into()
            }
            Panel::StoreTo => {
                let progs = scrollable(Column::with_children(
                    ProgramNb::enumerate()
                        .map(|prog_nb| {
                            let prog_id = ProgramId::new_user(prog_nb);

                            let style = if self
                                .jstation
                                .cur_prog_id()
                                .is_some_and(|cur_prog_id| cur_prog_id.nb() == prog_id.nb())
                            {
                                ui::style::Button::ListItemSelected
                            } else {
                                ui::style::Button::ListItem
                            };

                            iced::widget::Button::new(row![
                                ui::value_label(prog_id.nb().to_string()),
                                space().width(Length::Fixed(5f32)),
                                ui::value_label(
                                    self.jstation
                                        .get_program(prog_id)
                                        .map_or("", Program::name)
                                        .to_string()
                                )
                                .width(Length::Fill),
                            ])
                            .on_press(StoreTo(prog_id.nb()))
                            .style(style.style_fn())
                            .into()
                        })
                        .collect::<Vec<Element<_>>>(),
                ));

                ui::modal("Store to...", progs, HideModal)
            }
            Panel::MidiConnection => ui::modal(
                "MIDI Connection",
                column![
                    ui::midi::Panel::new(self.ports.clone(), Midi),
                    space().height(Length::Fixed(20f32)),
                    ui::button("Scan")
                        .on_press(StartScan)
                        .style(style::Button::Default.style_fn()),
                ]
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Right),
                HideModal,
            ),
            Panel::Tuner => ui::modal(
                "Tuner On",
                ui::button("Done")
                    .on_press(HideModal)
                    .style(style::Button::Active.style_fn()),
                HideModal,
            ),
            Panel::UtilitySettings => ui::modal(
                "Utility Settings",
                ui::utility_settings::Panel::new(
                    self.jstation.dsp().utility_settings,
                    Message::from,
                ),
                HideModal,
            ),
            Panel::ImportExport => {
                let cur_prog = self.jstation.cur_prog_id().and_then(|prog_id| {
                    self.jstation
                        .get_program(prog_id)
                        .map(|prog| format!("{} {}", prog_id.nb(), prog.name()))
                });
                // Avoid device operations while a factory bank download is running
                let download_in_progress = self.jstation.factory_download_in_progress();
                // The device rejects writes to the read-only factory bank
                let can_import = self.jstation.programs_bank().is_user() && !download_in_progress;
                let can_export = !download_in_progress;

                let action_button = |label: String, message: Message, enabled: bool| {
                    let button = ui::button(label)
                        .style(style::Button::Default.style_fn())
                        .width(Length::Fill);

                    if enabled {
                        button.on_press(message)
                    } else {
                        button
                    }
                };

                let content = if let Some(progress) = self.jstation.restore_progress() {
                    column![
                        Text::new(format!(
                            "Restoring program {} / {}: {}",
                            progress.current, progress.total, progress.name
                        ))
                        .size(15)
                        .width(Length::Fill),
                        space().height(Length::Fixed(20f32)),
                        action_button("Cancel".to_string(), CancelRestore, true),
                    ]
                } else if let Some(pending) = &self.pending_import {
                    let file_name = pending.file_name();
                    let (text, can_accept) = match pending {
                        PendingImport::Bank { programs, .. } => {
                            if programs.is_empty() {
                                ("No programs to import.".to_string(), false)
                            } else {
                                (
                                    format!(
                                        "Overwrite the user bank with the {} programs from {}?",
                                        programs.len(),
                                        file_name,
                                    ),
                                    true,
                                )
                            }
                        }
                        PendingImport::Program { .. } => match &cur_prog {
                            Some(prog) => (
                                format!("Overwrite current program {prog} with {}?", file_name),
                                true,
                            ),
                            None => ("No current program to overwrite.".to_string(), false),
                        },
                    };

                    let accept = ui::button("Accept")
                        .style(style::Button::Active.style_fn())
                        .width(Length::Fill);
                    let accept = if can_accept {
                        accept.on_press(AcceptImport)
                    } else {
                        accept
                    };

                    column![
                        Text::new(text).size(15).width(Length::Fill),
                        space().height(Length::Fixed(20f32)),
                        row![
                            action_button("Cancel".to_string(), CancelImport, true),
                            space().width(Length::Fixed(10f32)),
                            accept,
                        ],
                    ]
                } else {
                    column![
                        action_button(
                            "Import bank...".to_string(),
                            PickImport(DumpKind::Bank),
                            can_import,
                        ),
                        space().height(Length::Fixed(10f32)),
                        action_button(
                            "Export bank...".to_string(),
                            PickExport(DumpKind::Bank),
                            can_export,
                        ),
                        space().height(Length::Fixed(20f32)),
                        action_button(
                            cur_prog.as_deref().map_or_else(
                                || "Import program...".to_string(),
                                |prog| format!("Import program into {prog}..."),
                            ),
                            PickImport(DumpKind::Program),
                            can_import && cur_prog.is_some(),
                        ),
                        space().height(Length::Fixed(10f32)),
                        action_button(
                            cur_prog.as_deref().map_or_else(
                                || "Export program...".to_string(),
                                |prog| format!("Export program {prog}..."),
                            ),
                            PickExport(DumpKind::Program),
                            can_export && cur_prog.is_some(),
                        ),
                    ]
                };

                ui::modal("Import/Export", content, HideModal)
            }
        };

        let content: Element<_> = container(column![
            content,
            space().height(Length::Fill),
            row![
                Text::new(self.status_text.clone())
                    .size(18)
                    .width(Length::Fill),
                ui::checkbox("Dark Theme", self.use_dark_them, UseDarkTheme),
            ],
        ])
        .padding(Padding {
            top: 10.0,
            right: 10.0,
            bottom: 4.0,
            left: 10.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::background_style)
        .into();

        // Set to true to debug layout
        if false {
            content.explain(iced::Color::WHITE)
        } else {
            content
        }
    }

    fn loading_view(&self) -> Element<'_, Message> {
        let total = ProgramNb::enumerate().count();
        let (text, loaded) = if self.jstation.bank_dump_in_progress() {
            let loaded = self.loaded_program_count(ProgramsBank::User);
            (
                format!("Loading user programs... {loaded} / {total}"),
                Some(loaded),
            )
        } else if self.jstation.factory_download_in_progress() {
            let loaded = self.loaded_program_count(ProgramsBank::Factory);
            (
                format!("Loading factory presets... {loaded} / {total}"),
                Some(loaded),
            )
        } else {
            ("Connecting to J-Station...".to_string(), None)
        };

        let mut content = column![Text::new(text).size(18).font(Font::MONOSPACE)]
            .align_x(alignment::Horizontal::Center);
        if let Some(loaded) = loaded {
            content = content.push(space().height(Length::Fixed(20f32))).push(
                progress_bar(0.0..=total as f32, loaded as f32)
                    .style(style::progress_bar_style)
                    .length(Length::Fixed(300f32))
                    .girth(Length::Fixed(8f32)),
            );
        }

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }

    fn loaded_program_count(&self, bank: ProgramsBank) -> usize {
        ProgramNb::enumerate()
            .filter(|nb| {
                self.jstation
                    .get_program(ProgramId::new(bank, *nb))
                    .is_some()
            })
            .count()
    }
}

/// An import read from a file, applied only once confirmed.
enum PendingImport {
    Bank {
        path: PathBuf,
        programs: Vec<Program>,
    },
    Program {
        path: PathBuf,
        program: Program,
    },
}

#[derive(Debug, Clone)]
pub enum Message {
    JStation(Result<jstation::Message, jstation::Error>),
    Parameter(dsp::Parameter),
    Midi(ui::midi::Selection),
    Rename(String),
    SelectProgram(ProgramId),
    SelectProgramsBank(ProgramsBank),
    ShowUtilitySettings,
    ShowMidiConnection,
    ShowStoreTo,
    ShowTuner,
    ShowImportExport,
    PickImport(DumpKind),
    PickExport(DumpKind),
    Import(DumpKind, Option<PathBuf>),
    Export(DumpKind, Option<PathBuf>),
    AcceptImport,
    CancelImport,
    RestoreFinished(Result<usize, jstation::Error>),
    CancelRestore,
    StartScan,
    StoreTo(ProgramNb),
    Undo,
    HideModal,
    UseDarkTheme(bool),
    UtilitySettings(dsp::UtilitySettings),
}

impl From<dsp::amp::Parameter> for Message {
    fn from(param: dsp::amp::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::cabinet::Parameter> for Message {
    fn from(param: dsp::cabinet::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::compressor::Parameter> for Message {
    fn from(param: dsp::compressor::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::delay::Parameter> for Message {
    fn from(param: dsp::delay::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::effect::Parameter> for Message {
    fn from(param: dsp::effect::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::noise_gate::Parameter> for Message {
    fn from(param: dsp::noise_gate::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<dsp::reverb::Parameter> for Message {
    fn from(param: dsp::reverb::Parameter) -> Self {
        Message::Parameter(param.into())
    }
}

impl From<ui::utility_settings::Event> for Message {
    fn from(evt: ui::utility_settings::Event) -> Self {
        use ui::utility_settings::Event::*;
        match evt {
            UtilitySettings(settings) => Message::UtilitySettings(settings),
            Parameter(param) => Message::Parameter(param.into()),
        }
    }
}

impl From<dsp::Parameter> for Message {
    fn from(param: dsp::Parameter) -> Self {
        Message::Parameter(param)
    }
}

#[derive(Clone, Copy, Debug, Default)]
enum Panel {
    #[default]
    Main,
    StoreTo,
    MidiConnection,
    Tuner,
    UtilitySettings,
    ImportExport,
}

impl Panel {
    fn is_tuner(self) -> bool {
        matches!(self, Panel::Tuner)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Couldn't find J-Station")]
    JStationNotFound,
    #[error("J-Station error: {}", .0)]
    JStation(#[from] jstation::Error),
    #[error("Unexpected program received {}, expected {}", .received, .expected)]
    UnexpectedProgramNumber {
        received: ProgramId,
        expected: ProgramId,
    },
    #[error("Unexpected program received {}", .0)]
    UnexpectedProgram(ProgramId),
    #[error("No current program")]
    NoCurrentProgram,
    #[error("No programs loaded for the {}", .0)]
    NoProgramsLoaded(ProgramsBank),
    #[error("Couldn't read {}: {}", .path.display(), .source)]
    ReadDumpFile {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Couldn't write {}: {}", .path.display(), .source)]
    WriteDumpFile {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Couldn't parse {} as a J-Station dump file", .path.display())]
    ParseDumpFile { path: PathBuf },
    #[error("{} is not a program bank dump file", .path.display())]
    NotBankDumpFile { path: PathBuf },
    #[error("{} is not a single program dump file", .path.display())]
    NotProgramDumpFile { path: PathBuf },
}

#[derive(Debug, Copy, Clone, Hash)]
pub enum Subscription {
    JStation,
}

impl Dump {
    fn read(path: &Path) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(|source| Error::ReadDumpFile {
            path: path.to_path_buf(),
            source,
        })?;

        Self::parse(&bytes).map_err(|_| Error::ParseDumpFile {
            path: path.to_path_buf(),
        })
    }
}

impl PendingImport {
    fn file_name(&self) -> Cow<'_, str> {
        let path = match self {
            Self::Bank { path, .. } | Self::Program { path, .. } => path,
        };

        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
    }

    fn read(kind: DumpKind, path: &Path) -> Result<Self, Error> {
        let payload = Dump::read(path)?;

        match (kind, payload) {
            (DumpKind::Bank, Dump::Bank(programs)) => Ok(Self::Bank {
                path: path.to_path_buf(),
                programs,
            }),
            (DumpKind::Program, Dump::Program(program)) => Ok(Self::Program {
                path: path.to_path_buf(),
                program,
            }),
            (DumpKind::Bank, Dump::Program(_)) => Err(Error::NotBankDumpFile {
                path: path.to_path_buf(),
            }),
            (DumpKind::Program, Dump::Bank(_)) => Err(Error::NotProgramDumpFile {
                path: path.to_path_buf(),
            }),
        }
    }
}

#[cfg(test)]
mod headless_spike;

#[cfg(test)]
mod tests;
