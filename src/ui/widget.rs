use std::{borrow::Cow, fmt, marker::PhantomData};

use iced::{
    alignment,
    widget::{
        column, container, row, space, text, Button, Checkbox, PickList, Radio, Text, TextInput,
        Toggler,
    },
    Element, Length,
};

use crate::jstation::{data::Normal, prelude::*};
use crate::ui::style;

pub const DEFAULT_DSP_WIDTH: Length = Length::Fixed(622f32);
pub const DSP_PROGRAM_SPACING: Length = Length::Fixed(10f32);

pub fn button<'a, Message>(title: impl Into<Cow<'a, str>>) -> Button<'a, Message> {
    Button::new(text(title.into()).size(15))
}

pub fn checkbox<'a, Message, F>(
    title: impl Into<String>,
    is_checked: bool,
    f: F,
) -> Checkbox<'a, Message>
where
    Message: 'a,
    F: 'a + Fn(bool) -> Message,
{
    Checkbox::new(is_checked)
        .label(title.into())
        .on_toggle(f)
        .size(13)
        .text_size(15)
        .spacing(6)
        .style(style::checkbox_style)
}

pub fn settings_checkbox<'a, Message, F>(
    title: impl Into<String>,
    is_checked: bool,
    f: F,
) -> Checkbox<'a, Message>
where
    Message: 'a,
    F: 'a + Fn(bool) -> Message,
{
    Checkbox::new(is_checked)
        .label(title.into())
        .on_toggle(f)
        .size(19)
        .text_size(18)
        .style(style::checkbox_style)
}

// Helpers return `Element` (stable across iced versions) rather than concrete
// `Column`/`Container` types, whose generics change in the next iced version.
pub fn dsp<'a, Message>(
    title_area: impl Into<Element<'a, Message>>,
    element: impl Into<Element<'a, Message>>,
) -> Element<'a, Message>
where
    Message: 'a,
{
    container(
        row![
            container(title_area).width(Length::Fixed(270f32)),
            element.into(),
        ]
        .padding(8),
    )
    .width(DEFAULT_DSP_WIDTH)
    .style(style::dsp_container_style)
    .into()
}

/// Height of a DSP cell holding a side-by-side panel, so panels sharing a
/// row render as equal-height rack units.
///
/// Must stay at or above the natural height of the tallest cell (currently
/// the Cabinet panel at ~108). Shorter cells keep their content top-aligned.
const DSP_CELL_HEIGHT: f32 = 112.0;

/// Wraps a DSP panel in its styled cell, keeping its content width.
pub fn dsp_cell<'a, Message>(element: impl Into<Element<'a, Message>>) -> Element<'a, Message>
where
    Message: 'a,
{
    container(row![element.into()].padding(8))
        .height(Length::Fixed(DSP_CELL_HEIGHT))
        .style(style::dsp_container_style)
        .into()
}

pub fn label<'a>(text: impl Into<Cow<'a, str>>) -> Text<'a> {
    Text::new(text.into()).size(18)
}

/// Title of a DSP panel.
///
/// Inherits the default text size so all panel titles render alike.
pub fn panel_title<'a>(text: impl Into<Cow<'a, str>>) -> Text<'a> {
    Text::new(text.into())
}

pub fn amp_cabinet_label<'a>(text: impl Into<Cow<'a, str>>) -> Text<'a> {
    Text::new(text.into()).size(16).width(Length::Fixed(85f32))
}

pub fn param_label<'a>(text: impl Into<Cow<'a, str>>) -> Text<'a> {
    label(text).width(Length::Fixed(55f32))
}

pub fn value_label(text: impl ToString) -> Text<'static> {
    Text::new(text.to_string()).size(14)
}

pub fn modal<'a, Message>(
    title: &'a str,
    element: impl Into<Element<'a, Message>>,
    on_hide: Message,
) -> Element<'a, Message>
where
    Message: 'a + Clone,
{
    const CLOSE_BTN_WIDTH: f32 = 25.0;

    container(
        column![
            row![
                container(text(title))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                Button::new(text("X").size(15).align_x(alignment::Horizontal::Center))
                    .on_press(on_hide)
                    .width(Length::Fixed(CLOSE_BTN_WIDTH))
                    .style(style::Button::ModalClose.style_fn()),
            ]
            .align_y(alignment::Vertical::Center),
            space().height(Length::Fixed(30f32)),
            container(element.into())
                .width(Length::Fill)
                .center_x(Length::Fill),
        ]
        .width(Length::Fixed(350f32)),
    )
    .width(Length::Fill)
    .center_x(Length::Fill)
    .height(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

pub fn pick_list<'a, T, Message>(
    options: impl Into<Cow<'a, [T]>>,
    selected: Option<T>,
    on_selected: impl 'a + Fn(T) -> Message,
) -> PickList<'a, T, Cow<'a, [T]>, T, Message>
where
    T: ToString + Eq + Clone + 'a,
    Message: Clone + 'a,
{
    PickList::new(options.into(), selected, on_selected).text_size(15)
}

pub fn radio<'a, V, Message>(
    label: impl Into<String>,
    value: V,
    selected: Option<V>,
    f: impl Fn(V) -> Message,
) -> Radio<'a, Message>
where
    Message: Clone + 'a,
    V: Eq + Copy + 'a,
{
    Radio::new(label, value, selected, f)
        .size(16)
        .text_size(18)
        .spacing(5)
        .style(style::radio_style)
}

pub fn switch<'a, Field, Message, OnChange, Output>(
    name: &'a str,
    field: Field,
    on_change: OnChange,
) -> Element<'a, Message>
where
    Field: BoolParameter,
    Message: 'a,
    Output: Into<Message>,
    OnChange: 'a + Fn(bool) -> Output,
{
    column![
        panel_title(name),
        space().height(iced::Length::Fixed(10f32)),
        toggler(field.is_true(), move |is_true| (on_change)(is_true).into())
    ]
    .align_x(alignment::Horizontal::Left)
    .into()
}

pub fn text_input<'a, Message>(placeholder: &str, value: &str) -> TextInput<'a, Message>
where
    Message: 'a + Clone,
{
    iced::widget::text_input(placeholder, value).size(15)
}

pub fn toggler<'a, Message>(
    is_active: bool,
    f: impl 'a + Fn(bool) -> Message,
) -> Toggler<'a, Message> {
    Toggler::new(is_active)
        .on_toggle(f)
        .width(Length::Shrink)
        .style(style::toggler_style)
}

pub fn hslider<'a, Field, Message, OnChange, Output>(
    field: Field,
    on_change: OnChange,
) -> iced_audio::HSlider<'a, Option<Message>, iced::Theme>
where
    Field: DiscreteParameter + fmt::Debug,
    Message: 'a,
    Output: Into<Message>,
    OnChange: 'a + Fn(Normal) -> Output,
{
    iced_audio::HSlider::new(to_ui_param(field))
        .on_gesture(move |gesture| match gesture {
            iced_audio::Gesture::Gesturing(normal) => {
                Some((on_change)(to_jstation_normal(normal)).into())
            }
            // `GestureStart`/`GestureEnd` carry no value
            _ => None,
        })
        .width(Length::Fill)
}

#[track_caller]
fn build_knob<'a, Field, Message, OnChange, OnRelease, Output>(
    field: Field,
    name: Option<&'a str>,
    on_change: OnChange,
    on_release: Option<OnRelease>,
) -> Element<'a, Option<Message>>
where
    Field: DiscreteParameter + fmt::Display + fmt::Debug,
    Message: 'a,
    Output: Into<Message>,
    OnChange: 'a + Fn(Normal) -> Output,
    OnRelease: 'a + Fn() -> Option<Output>,
{
    let knob = iced_audio::Knob::new(to_ui_param(field))
        .on_gesture(move |gesture| match gesture {
            iced_audio::Gesture::Gesturing(normal) => {
                Some((on_change)(to_jstation_normal(normal)).into())
            }
            iced_audio::Gesture::GestureEnd => on_release
                .as_ref()
                .and_then(|on_release| on_release())
                .map(Into::into),
            iced_audio::Gesture::GestureStart => None,
        })
        .size(Length::Fixed(35f32));

    column![
        param_label(name.unwrap_or_else(|| field.param_name()))
            .align_x(alignment::Horizontal::Center),
        knob,
        value_label(field),
    ]
    .spacing(5)
    .align_x(alignment::Horizontal::Center)
    .into()
}

pub fn knob<'a, Field, Message, OnChange, Output>(
    field: Field,
    on_change: OnChange,
) -> KnobBuilder<'a, Field, Message, OnChange, Output>
where
    Field: DiscreteParameter + fmt::Display,
    Message: 'a,
    Output: Into<Message>,
    OnChange: Fn(Normal) -> Output,
{
    KnobBuilder {
        field,
        on_change,
        name: None,
        phantom: PhantomData,
    }
}

pub struct KnobBuilder<'a, Field, Message, OnChange, Output>
where
    Field: DiscreteParameter + fmt::Display,
    Message: 'a,
    Output: Into<Message>,
    OnChange: Fn(Normal) -> Output,
{
    field: Field,
    on_change: OnChange,
    name: Option<&'a str>,
    phantom: PhantomData<&'a Message>,
}

impl<'a, Field, Message, OnChange, Output> KnobBuilder<'a, Field, Message, OnChange, Output>
where
    Field: DiscreteParameter + fmt::Display + fmt::Debug,
    Message: 'a,
    Output: 'a + Into<Message>,
    OnChange: 'a + Fn(Normal) -> Output,
{
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn on_release<OnRelease>(
        self,
        on_release: OnRelease,
    ) -> KnobBuilderOnRelease<'a, Field, Message, OnChange, OnRelease, Output>
    where
        OnRelease: Fn() -> Option<Output>,
    {
        KnobBuilderOnRelease {
            field: self.field,
            on_change: self.on_change,
            name: self.name,
            on_release,
            phantom: PhantomData,
        }
    }

    #[track_caller]
    pub fn build(self) -> Element<'a, Option<Message>> {
        let on_release_none = Option::<fn() -> Option<Output>>::None;
        build_knob(self.field, self.name, self.on_change, on_release_none)
    }
}

pub struct KnobBuilderOnRelease<'a, Field, Message, OnChange, OnRelease, Output>
where
    Field: DiscreteParameter + fmt::Display,
    Message: 'a,
    Output: Into<Message>,
    OnChange: Fn(Normal) -> Output,
    OnRelease: Fn() -> Option<Output>,
{
    field: Field,
    on_change: OnChange,
    name: Option<&'a str>,
    on_release: OnRelease,
    phantom: PhantomData<&'a Message>,
}

impl<'a, Field, Message, OnChange, OnRelease, Output>
    KnobBuilderOnRelease<'a, Field, Message, OnChange, OnRelease, Output>
where
    Field: DiscreteParameter + fmt::Display + fmt::Debug,
    Message: 'a,
    Output: Into<Message>,
    OnChange: 'a + Fn(Normal) -> Output,
    OnRelease: 'a + Fn() -> Option<Output>,
{
    #[track_caller]
    pub fn build(self) -> Element<'a, Option<Message>> {
        build_knob(self.field, self.name, self.on_change, Some(self.on_release))
    }
}

#[inline]
fn to_ui_normal(normal: crate::jstation::data::Normal) -> iced_audio::Normal {
    // Both `Normal` types are `#[repr(transparent)]` newtypes over an `f32` in (0.0..=1.0).
    unsafe { std::mem::transmute(normal) }
}

#[track_caller]
#[inline]
fn to_ui_param<P>(param: P) -> iced_audio::NormalParam
where
    P: crate::jstation::data::DiscreteParameter + fmt::Debug,
{
    let (Some(normal), Some(default)) = (param.normal(), param.normal_default()) else {
        panic!("Attempt to get a value from an inactive parameter {param:?}");
    };

    iced_audio::NormalParam::new(to_ui_normal(normal), to_ui_normal(default))
}

fn to_jstation_normal(normal: iced_audio::Normal) -> crate::jstation::data::Normal {
    // Both `Normal` types are `#[repr(transparent)]` newtypes over an `f32` in (0.0..=1.0).
    unsafe { std::mem::transmute(normal) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn to_ui_normal() {
        use super::to_ui_normal;
        use crate::jstation::data::Normal;

        const JS_MIN: Normal = Normal::MIN;
        const JS_CENTER: Normal = Normal::CENTER;
        const JS_MAX: Normal = Normal::MAX;

        assert_eq!(to_ui_normal(JS_MIN).as_f32(), JS_MIN.as_ratio());
        assert_eq!(to_ui_normal(JS_CENTER).as_f32(), JS_CENTER.as_ratio());
        assert_eq!(to_ui_normal(JS_MAX).as_f32(), JS_MAX.as_ratio());

        let less_than_min_res = Normal::try_from(0.0 - f32::EPSILON);
        assert!(less_than_min_res.is_err());

        let more_than_max_res = Normal::try_from(1.0 + f32::EPSILON);
        assert!(more_than_max_res.is_err());
    }

    #[test]
    fn to_jstation_normal() {
        use super::to_jstation_normal;
        use iced_audio::Normal;

        const UI_MIN: Normal = Normal::MIN;
        const UI_CENTER: Normal = Normal::CENTER;
        const UI_MAX: Normal = Normal::MAX;

        assert!((to_jstation_normal(UI_MIN).as_ratio() - UI_MIN.as_f32()).abs() < 0.005);
        assert!((to_jstation_normal(UI_CENTER).as_ratio() - UI_CENTER.as_f32()).abs() < 0.005);
        assert!((to_jstation_normal(UI_MAX).as_ratio() - UI_MAX.as_f32()).abs() < 0.005);

        let clipped_less_than_min = Normal::new(0.0 - f32::EPSILON);
        assert!(
            (to_jstation_normal(clipped_less_than_min).as_ratio() - UI_MIN.as_f32()).abs() < 0.005
        );

        let clipped_more_than_max = Normal::new(1.0 + f32::EPSILON);
        assert!(
            (to_jstation_normal(clipped_more_than_max).as_ratio() - UI_MAX.as_f32()).abs() < 0.005
        );
    }
}
