use iced::widget::Component;
use iced::{
    widget::{column, row, space, text},
    Element, Length,
};

use crate::jstation::{
    data::dsp::{reverb, Reverb},
    prelude::*,
};
use crate::ui;

pub struct Panel {
    reverb: Reverb,
}

impl Panel {
    pub fn new(reverb: Reverb) -> Self {
        Self { reverb }
    }
}

impl<Message> Component<Message> for Panel
where
    Message: From<reverb::Parameter>,
{
    type State = ();
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<reverb::Parameter>;

    fn update(
        &mut self,
        _state: &mut Self::State,
        event: Option<reverb::Parameter>,
    ) -> Option<Message> {
        self.reverb.set(event?).map(Message::from)
    }

    fn view(&self, _state: &Self::State) -> Element<'_, Option<reverb::Parameter>> {
        use reverb::Parameter::*;

        let title_area = column![
            text("Reverb"),
            space().height(Length::Fixed(10f32)),
            row![
                ui::toggler(self.reverb.switch.into(), |is_on| {
                    Some(reverb::Parameter::Switch(is_on.into()))
                }),
                ui::pick_list(
                    reverb::Type::names(),
                    Some(self.reverb.typ.name()),
                    |name| Some(name.param().into()),
                ),
            ]
            .spacing(15),
        ];

        let content: Element<_> = ui::dsp(
            title_area,
            row![
                ui::knob(self.reverb.level, |normal| {
                    Level(reverb::Level::from_normal(normal))
                })
                .build(),
                ui::knob(self.reverb.diffusion, |normal| Diffusion(
                    reverb::Diffusion::from_normal(normal)
                ))
                .name("Diff.")
                .build(),
                ui::knob(self.reverb.density, |normal| Density(
                    reverb::Density::from_normal(normal)
                ))
                .build(),
                ui::knob(self.reverb.decay, |normal| {
                    Decay(reverb::Decay::from_normal(normal))
                })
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
    Message: 'a + From<reverb::Parameter>,
{
    fn from(panel: Panel) -> Self {
        iced::widget::component(panel)
    }
}
