use iced::widget::Component;
use iced::{
    alignment,
    widget::{column, row, space},
    Element, Length,
};

use crate::jstation::{
    data::dsp::{utility_settings, UtilitySettings},
    prelude::*,
};
use crate::ui;

#[derive(Debug, Clone)]
pub enum Event {
    UtilitySettings(UtilitySettings),
    Parameter(utility_settings::Parameter),
}

#[derive(Debug)]
pub enum PrivEvent {
    Stereo(bool),
    DryTrack(bool),
    DigitalOutLevel(utility_settings::DigitalOutLevel),
    GlobalCabinet(bool),
    MidiMerge(bool),
    MidiChannel(utility_settings::MidiChannel),
    MidiChannelReleased,
}

pub struct Panel<'a, Message> {
    settings: UtilitySettings,
    midi_channel_changed: bool,
    on_change: Box<dyn 'a + Fn(Event) -> Message>,
}

impl<'a, Message> Panel<'a, Message> {
    pub fn new<F>(settings: UtilitySettings, on_change: F) -> Self
    where
        F: 'a + Fn(Event) -> Message,
    {
        Self {
            settings,
            midi_channel_changed: false,
            on_change: Box::new(on_change),
        }
    }
}

impl<'a, Message> Component<Message> for Panel<'a, Message> {
    type State = ();
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<PrivEvent>;

    fn update(&mut self, _state: &mut Self::State, event: Option<PrivEvent>) -> Option<Message> {
        use PrivEvent::*;

        match event? {
            Stereo(is_checked) => self.settings.stereo_mono = is_checked,
            DryTrack(is_checked) => self.settings.dry_track = is_checked,
            DigitalOutLevel(digital_out_level) => {
                return self
                    .settings
                    .digital_out_level
                    .set(digital_out_level)
                    .map(|new_dol| (self.on_change)(Event::Parameter(new_dol.into())));
            }
            GlobalCabinet(is_checked) => self.settings.global_cabinet = is_checked,
            MidiMerge(is_checked) => self.settings.midi_merge = is_checked,
            MidiChannel(chan) => {
                self.settings.midi_channel.set(chan)?;

                self.midi_channel_changed = true;

                // Don't propagate just yet, wait for `MidiChannelReleased`.
                return None;
            }
            MidiChannelReleased => {
                if !self.midi_channel_changed {
                    return None;
                }

                // Propagating change => reset flag
                self.midi_channel_changed = false;
            }
        }

        Some((self.on_change)(Event::UtilitySettings(self.settings)))
    }

    fn view(&self, _state: &Self::State) -> Element<'_, Option<PrivEvent>> {
        use PrivEvent::*;

        let content: Element<_> = column![
            row![
                column![
                    ui::settings_checkbox("Stereo", self.settings.stereo_mono, |b| Some(Stereo(b))),
                    space().height(Length::Fixed(10f32)),
                    ui::settings_checkbox("Dry Track", self.settings.dry_track, |b| Some(
                        DryTrack(b)
                    )),
                ],
                space().width(Length::Fixed(10f32)),
                column![
                    ui::settings_checkbox(
                        "Global Cabinet",
                        self.settings.global_cabinet,
                        |b| Some(GlobalCabinet(b)),
                    ),
                    space().height(Length::Fixed(10f32)),
                    ui::settings_checkbox("Midi Merge", self.settings.midi_merge, |b| Some(
                        MidiMerge(b)
                    )),
                ],
            ],
            space().height(Length::Fixed(30f32)),
            column![row![
                ui::knob(self.settings.midi_channel, |normal| {
                    MidiChannel(utility_settings::MidiChannel::from_normal(normal))
                })
                .name("Midi chan")
                .on_release(|| Some(MidiChannelReleased))
                .build(),
                space().width(Length::Fixed(30f32)),
                ui::knob(self.settings.digital_out_level, |normal| {
                    DigitalOutLevel(utility_settings::DigitalOutLevel::from_normal(normal))
                })
                .name("Digital out")
                .on_release(|| Some(MidiChannelReleased))
                .build(),
            ]]
            .align_x(alignment::Horizontal::Center),
        ]
        .width(Length::Fill)
        .into();

        // Set to true to debug layout
        if false {
            content.explain(iced::Color::WHITE)
        } else {
            content
        }
    }
}

impl<'a, Message: 'a> From<Panel<'a, Message>> for Element<'a, Message> {
    fn from(panel: Panel<'a, Message>) -> Self {
        iced::widget::component(panel)
    }
}
