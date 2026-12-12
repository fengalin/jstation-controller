use iced::widget::Component;
use iced::{
    alignment,
    widget::{column, row, space, text},
    Element, Length,
};

use crate::jstation::{
    data::dsp::{effect, Effect},
    prelude::*,
};
use crate::ui;

pub struct Panel {
    effect: Effect,
}

impl Panel {
    pub fn new(effect: Effect) -> Self {
        Self { effect }
    }
}

impl<Message> Component<Message> for Panel
where
    Message: From<effect::Parameter>,
{
    type State = ();
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<effect::Parameter>;

    fn update(
        &mut self,
        _state: &mut Self::State,
        param: Option<effect::Parameter>,
    ) -> Option<Message> {
        self.effect.set(param?).map(Message::from)
    }

    fn view(&self, _state: &Self::State) -> Element<'_, Option<effect::Parameter>> {
        let title_area = column![
            text("Effect"),
            space().height(Length::Fixed(10f32)),
            row![
                ui::toggler(self.effect.switch.into(), |is_on| {
                    Some(effect::Parameter::Switch(is_on.into()))
                }),
                ui::pick_list(
                    effect::Type::names(),
                    Some(self.effect.typ.name()),
                    |name| Some(name.param().into()),
                ),
                column![
                    ui::radio("Pre", effect::Post::FALSE, Some(self.effect.post), |post| {
                        Some(post.into())
                    }),
                    space().height(Length::Fixed(6f32)),
                    ui::radio("Post", effect::Post::TRUE, Some(self.effect.post), |post| {
                        Some(post.into())
                    }),
                ],
            ]
            .spacing(15),
        ];

        use effect::Parameter::*;
        let mut content = row![ui::knob(self.effect.mix, |normal| {
            Mix(effect::Mix::from_normal(normal))
        })
        .build(),]
        .spacing(10)
        .align_y(alignment::Vertical::Bottom);

        content = content.push({
            // FIXME could be a pick list for Wah
            ui::knob(self.effect.speed, |normal| {
                Speed(
                    effect::Speed::from_normal(self.effect.typ.into(), normal)
                        .expect("always defined"),
                )
            })
            .name(match self.effect.speed.assignment() {
                effect::SpeedAssignment::Speed => "Speed",
                effect::SpeedAssignment::WahType => "Type",
                effect::SpeedAssignment::Semitones => "½tones",
            })
            .build()
        });

        content = content.push({
            ui::knob(self.effect.depth, |normal| {
                Depth(
                    effect::Depth::from_normal(self.effect.typ.into(), normal)
                        .expect("always defined"),
                )
            })
            .name(match self.effect.depth.assignment() {
                effect::DepthAssignment::Depth => "Depth",
                effect::DepthAssignment::Detune => "Detune",
            })
            .build()
        });

        if self.effect.regen.is_active() {
            content = content.push(
                ui::knob(self.effect.regen, |normal| {
                    Regen(
                        effect::Regen::from_normal(self.effect.typ.into(), normal)
                            .expect("regen is active"),
                    )
                })
                .build(),
            )
        }

        let content = ui::dsp(title_area, content);

        // Set to true to debug layout
        if false {
            Element::from(content).explain(iced::Color::WHITE)
        } else {
            content.into()
        }
    }
}

impl<'a, Message> From<Panel> for Element<'a, Message>
where
    Message: 'a + From<effect::Parameter>,
{
    fn from(panel: Panel) -> Self {
        iced::widget::component(panel)
    }
}
