use iced::widget::Component;
use iced::{
    widget::{column, row, space, text},
    Element, Length,
};

use crate::jstation::{
    data::dsp::{delay, Delay},
    prelude::*,
};
use crate::ui;

pub struct Panel {
    delay: Delay,
}

impl Panel {
    pub fn new(delay: Delay) -> Self {
        Self { delay }
    }
}

impl<Message> Component<Message> for Panel
where
    Message: From<delay::Parameter>,
{
    type State = ();
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<delay::Parameter>;

    fn update(
        &mut self,
        _state: &mut Self::State,
        event: Option<delay::Parameter>,
    ) -> Option<Message> {
        self.delay.set(event?).map(Message::from)
    }

    fn view(&self, _state: &Self::State) -> Element<'_, Option<delay::Parameter>> {
        use delay::Parameter::*;

        let title_area = column![
            text("Delay"),
            space().height(Length::Fixed(10f32)),
            row![
                ui::toggler(self.delay.switch.into(), |is_on| {
                    Some(delay::Parameter::Switch(is_on.into()))
                }),
                ui::pick_list(delay::Type::names(), Some(self.delay.typ.name()), |name| {
                    Some(name.param().into())
                }),
            ]
            .spacing(15),
        ];

        let content: Element<_> = ui::dsp(
            title_area,
            row![
                ui::knob(self.delay.level, |normal| {
                    Level(delay::Level::from_normal(normal))
                })
                .build(),
                ui::knob(self.delay.time_course, |normal| TimeCourse(
                    delay::TimeCourse::from_normal(normal)
                ))
                .name("Course")
                .build(),
                ui::knob(self.delay.time_fine, |normal| TimeFine(
                    delay::TimeFine::from_normal(normal)
                ))
                .name("Fine")
                .build(),
                ui::knob(self.delay.feedback, |normal| {
                    Feedback(delay::Feedback::from_normal(normal))
                })
                .name("Fback")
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
    Message: 'a + From<delay::Parameter>,
{
    fn from(panel: Panel) -> Self {
        iced::widget::component(panel)
    }
}
