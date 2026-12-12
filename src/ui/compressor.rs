use iced::widget::Component;
use iced::{widget::row, Element};

use crate::jstation::{
    data::dsp::{compressor, Compressor},
    prelude::*,
};
use crate::ui;

pub struct Panel {
    compressor: Compressor,
}

impl Panel {
    pub fn new(compressor: Compressor) -> Self {
        Self { compressor }
    }
}

impl<Message> Component<Message> for Panel
where
    Message: From<compressor::Parameter>,
{
    type State = ();
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<compressor::Parameter>;

    fn update(
        &mut self,
        _state: &mut Self::State,
        event: Option<compressor::Parameter>,
    ) -> Option<Message> {
        self.compressor.set(event?).map(Message::from)
    }

    fn view(&self, _state: &Self::State) -> Element<'_, Option<compressor::Parameter>> {
        use compressor::Parameter::*;

        let content: Element<_> = ui::dsp(
            ui::switch("Compressor", self.compressor.switch, |is_on| {
                Some(compressor::Switch::from(is_on).into())
            }),
            row![
                ui::knob(self.compressor.threshold, |normal| Threshold(
                    compressor::Threshold::from_normal(normal)
                ))
                .name("Thold")
                .build(),
                ui::knob(self.compressor.ratio, |normal| {
                    Ratio(compressor::Ratio::from_normal(normal))
                })
                .build(),
                ui::knob(self.compressor.gain, |normal| Gain(
                    compressor::Gain::from_normal(normal)
                ))
                .build(),
                ui::knob(self.compressor.freq, |normal| {
                    Freq(compressor::Freq::from_normal(normal))
                })
                .name("Freq")
                .build(),
            ]
            .spacing(10),
        )
        .into();

        // Set to true to debug layout
        if false {
            content.explain(iced::Color::WHITE)
        } else {
            content
        }
    }
}

impl<'a, Message> From<Panel> for Element<'a, Message>
where
    Message: 'a + From<compressor::Parameter>,
{
    fn from(panel: Panel) -> Self {
        iced::widget::component(panel)
    }
}
