use std::{
    borrow::Cow,
    cell::RefCell,
    rc::Rc,
    sync::{Arc, LazyLock},
};

use iced::{
    alignment,
    widget::{column, container, row, scrollable, space, Column, Text},
    Element, Length, Padding, Task, Theme,
};

use crate::jstation::{
    self,
    data::{dsp, Program, ProgramId, ProgramNb, ProgramsBank},
    prelude::*,
};
use crate::midi;
use crate::ui::{self, style, widget};

pub static APP_NAME: LazyLock<Arc<str>> = LazyLock::new(|| "J-Station Controller".into());

static PROGRAMS_BANKS: LazyLock<Cow<'static, [ProgramsBank]>> =
    LazyLock::new(|| vec![ProgramsBank::User, ProgramsBank::Factory].into());

pub struct App {
    jstation: ui::JStation,

    ports: Rc<RefCell<ui::midi::Ports>>,
    scanner_ctx: Option<midi::scanner::Context>,

    panel: Panel,
    use_dark_them: bool,
    status_text: Cow<'static, str>,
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
}

impl App {
    pub fn boot() -> (App, Task<Message>) {
        let mut app = App {
            jstation: ui::JStation::new(),

            ports: RefCell::new(ui::midi::Ports::default()).into(),
            scanner_ctx: None,

            panel: Panel::default(),
            use_dark_them: true,
            status_text: Default::default(),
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
                Err(err) => Err(err),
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

                let right_header = row![ui::pick_list(
                    PROGRAMS_BANKS.clone(),
                    Some(self.jstation.programs_bank()),
                    move |bank| { SelectProgramsBank(bank) }
                )
                .width(Length::Fill),];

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
}

impl Panel {
    fn is_tuner(self) -> bool {
        matches!(self, Panel::Tuner)
    }
}

#[derive(Clone, Debug, thiserror::Error)]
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
}

#[derive(Debug, Copy, Clone, Hash)]
pub enum Subscription {
    JStation,
}

#[cfg(test)]
mod headless_spike;
