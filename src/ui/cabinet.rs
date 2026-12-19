use iced::widget::Component;
use iced::{
    widget::{column, row, space},
    Element, Length,
};

use crate::jstation::{
    data::dsp::{cabinet, Cabinet},
    prelude::*,
};
use crate::ui;

#[derive(Debug, Clone)]
pub enum Event {
    Parameter(cabinet::Parameter),
    MustShowNicks(bool),
}

impl From<cabinet::Type> for Event {
    fn from(param: cabinet::Type) -> Self {
        Event::Parameter(cabinet::Parameter::Type(param))
    }
}

pub struct Panel {
    cabinet: Cabinet,
}

impl Panel {
    pub fn new(cabinet: Cabinet) -> Self {
        Self { cabinet }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    show_nick: bool,
}

impl<Message> Component<Message> for Panel
where
    Message: From<cabinet::Parameter>,
{
    type State = State;
    // `None` is emitted by knob/slider widgets for gestures that carry no value.
    type Event = Option<Event>;

    fn update(&mut self, state: &mut Self::State, event: Option<Event>) -> Option<Message> {
        use Event::*;
        match event? {
            Parameter(cabinet_param) => {
                return self.cabinet.set(cabinet_param).map(Message::from);
            }
            MustShowNicks(show_nick) => state.show_nick = show_nick,
        }

        None
    }

    fn view(&self, state: &Self::State) -> Element<'_, Option<Event>> {
        let mut cabinet_types = column![
            ui::panel_title("Cabinet"),
            space().height(Length::Fixed(10f32)),
            row![
                ui::amp_cabinet_label(self.cabinet.typ.param_name()),
                ui::checkbox("nick", state.show_nick, |show| {
                    Some(Event::MustShowNicks(show))
                }),
            ],
            space().height(Length::Fixed(5f32)),
        ]
        .width(Length::Fixed(350f32));

        if state.show_nick {
            cabinet_types = cabinet_types.push(ui::pick_list(
                cabinet::Type::nicks(),
                Some(self.cabinet.typ.nick()),
                |nick| Some(nick.param().into()),
            ));
        } else {
            cabinet_types = cabinet_types.push(ui::pick_list(
                cabinet::Type::names(),
                Some(self.cabinet.typ.name()),
                |name| Some(name.param().into()),
            ));
        }

        let content: Element<_> = cabinet_types.into();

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
    Message: 'a + From<cabinet::Parameter>,
{
    fn from(panel: Panel) -> Self {
        iced::widget::component(panel)
    }
}
