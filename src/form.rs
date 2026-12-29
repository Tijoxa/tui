use gpui::{
    App, AppContext, ClickEvent, Context, Entity, SharedString, Stateful, Window, div, prelude::*,
    rgb,
};
use gpui_component::{
    ActiveTheme, Icon, Root, Selectable, StyledExt, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};
use gpui_kit_assets::{IconName, icon_assets};
use pyo3::prelude::*;

type SlotSpec = (String, Vec<String>, bool);
type FieldSpec = (String, String, bool, bool, Vec<SlotSpec>);
type CommandSpec = (String, Vec<FieldSpec>);

icon_assets!(pub(crate) ThemeIcons, [Monitor, Sun, Moon]);

#[derive(Clone, Copy, PartialEq)]
enum Appearance {
    Auto,
    Light,
    Dark,
}

impl Appearance {
    fn apply(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Auto => Theme::sync_system_appearance(Some(window), cx),
            Self::Light => Theme::change(ThemeMode::Light, Some(window), cx),
            Self::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        }
    }
}

#[pyfunction]
pub(crate) fn run_form(
    py: Python<'_>,
    title: String,
    commands: Vec<CommandSpec>,
    submit: Py<PyAny>,
) -> PyResult<()> {
    let heading = title.clone();
    py.detach(move || {
        super::launch(
            title,
            (700., 640.),
            gpui_component::init,
            move |window, cx| {
                let view = cx.new(|cx| Form::new(heading, commands, submit, window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
    })
}

enum Control {
    Text(Entity<InputState>),
    Choice(Option<SharedString>),
}

struct Field {
    label: SharedString,
    help: SharedString,
    required: bool,
    repeat: bool,
    slots: Vec<SlotSpec>,
    rows: Vec<Vec<Control>>,
}

impl Field {
    fn add(&mut self, window: &mut Window, cx: &mut App) {
        self.rows.push(
            self.slots
                .iter()
                .map(|(hint, choices, hidden)| {
                    if choices.is_empty() {
                        Control::Text(cx.new(|cx| {
                            InputState::new(window, cx)
                                .placeholder(hint.clone())
                                .masked(*hidden)
                        }))
                    } else {
                        Control::Choice(None)
                    }
                })
                .collect(),
        );
    }

    fn values(&self, cx: &App) -> Option<Vec<Vec<String>>> {
        self.rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|control| match control {
                        Control::Text(input) => Some(input.read(cx).value().to_string()),
                        Control::Choice(value) => value.as_ref().map(ToString::to_string),
                    })
                    .collect()
            })
            .collect()
    }

    fn focus_last_row(&self, window: &mut Window, cx: &mut App) {
        if let Some(Control::Text(input)) = self.rows.last().and_then(|row| row.first()) {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
    }
}

struct Form {
    title: SharedString,
    commands: Vec<CommandSpec>,
    fields: Vec<Option<Vec<Field>>>,
    selected: usize,
    appearance: Appearance,
    _appearance_subscription: gpui::Subscription,
    submit: Py<PyAny>,
    error: Option<SharedString>,
}

impl Form {
    fn new(
        title: String,
        commands: Vec<CommandSpec>,
        submit: Py<PyAny>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let appearance = Appearance::Auto;
        appearance.apply(window, cx);
        let subscription = cx.observe_window_appearance(window, |form, window, cx| {
            form.appearance.apply(window, cx);
            cx.notify();
        });
        let mut form = Self {
            title: title.into(),
            fields: (0..commands.len()).map(|_| None).collect(),
            commands,
            selected: 0,
            appearance,
            _appearance_subscription: subscription,
            submit,
            error: None,
        };
        form.select(0, window, cx);
        form
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        self.selected = index;
        self.error = None;
        let Some((_, specs)) = self.commands.get(index) else {
            return;
        };
        if self.fields[index].is_some() {
            return;
        }
        let fields: Vec<_> = specs
            .iter()
            .cloned()
            .map(|(label, help, required, repeat, slots)| {
                let mut field = Field {
                    label: label.into(),
                    help: help.into(),
                    required,
                    repeat,
                    slots,
                    rows: Vec::new(),
                };
                if required {
                    field.add(window, cx);
                }
                field
            })
            .collect();
        if let Some(field) = fields.iter().find(|field| !field.rows.is_empty()) {
            field.focus_last_row(window, cx);
        }
        self.fields[index] = Some(fields);
    }

    fn submit(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fields) = self.fields.get(self.selected).and_then(Option::as_ref) else {
            return;
        };
        let mut values = Vec::with_capacity(fields.len());
        for field in fields {
            let Some(rows) = field.values(cx) else {
                self.error = Some(format!("Choose a value for {}.", field.label).into());
                cx.notify();
                return;
            };
            let rows = if field.required && rows.len() == 1 && rows[0].iter().all(String::is_empty)
            {
                Vec::new()
            } else {
                rows
            };
            values.push(rows);
        }
        let result = Python::attach(|py| {
            self.submit
                .call1(py, (self.selected, values))?
                .extract::<Option<String>>(py)
        });
        match result {
            Ok(None) => window.remove_window(),
            Ok(Some(error)) => self.error = Some(error.into()),
            Err(error) => self.error = Some(error.to_string().into()),
        }
        cx.notify();
    }

    fn render_field(&self, index: usize, field: &Field, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id(("field", index))
            .flex()
            .flex_col()
            .gap_2()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().font_semibold().child(field.label.clone()))
                    .child(
                        div().text_xs().text_color(theme.muted_foreground).child(
                            field
                                .slots
                                .iter()
                                .map(|(hint, _, _)| hint.as_str())
                                .collect::<Vec<_>>()
                                .join(" · "),
                        ),
                    )
                    .when(field.required, |line| {
                        line.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("required"),
                        )
                    }),
            )
            .when(!field.help.is_empty(), |container| {
                container.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(field.help.clone()),
                )
            })
            .children(field.rows.iter().enumerate().map(|(row_index, row)| {
                div()
                    .id(("row", row_index))
                    .flex()
                    .gap_2()
                    .items_center()
                    .children(row.iter().enumerate().map(|(slot, control)| {
                        let element = div().id(("slot", slot)).flex_1().min_w_0();
                        match control {
                            Control::Text(input) => element.child(Input::new(input)),
                            Control::Choice(selected) => element
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .children(field.slots[slot].1.iter().enumerate().map(
                                    |(choice_index, choice)| {
                                        let choice: SharedString = choice.clone().into();
                                        let active = selected.as_ref() == Some(&choice);
                                        button(("choice", choice_index), choice.clone(), active, cx)
                                            .on_click(cx.listener(move |form, _, _, cx| {
                                                form.fields[form.selected].as_mut().unwrap()
                                                    [index]
                                                    .rows[row_index][slot] =
                                                    Control::Choice(Some(choice.clone()));
                                                cx.notify();
                                            }))
                                    },
                                )),
                        }
                    }))
                    .when(!field.required || field.rows.len() > 1, |row| {
                        row.child(button("remove", "Remove", false, cx).on_click(cx.listener(
                            move |form, _, _, cx| {
                                form.fields[form.selected].as_mut().unwrap()[index]
                                    .rows
                                    .remove(row_index);
                                cx.notify();
                            },
                        )))
                    })
            }))
            .when(field.repeat || field.rows.is_empty(), |container| {
                container.child(
                    div().child(
                        button(
                            "add",
                            if field.repeat {
                                "Add value"
                            } else {
                                "Set value"
                            },
                            false,
                            cx,
                        )
                        .on_click(cx.listener(
                            move |form, _, window, cx| {
                                let field =
                                    &mut form.fields[form.selected].as_mut().unwrap()[index];
                                field.add(window, cx);
                                field.focus_last_row(window, cx);
                                cx.notify();
                            },
                        )),
                    ),
                )
            })
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .px_6()
                    .py_4()
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(div().text_xl().font_semibold().child(self.title.clone()))
                    .child(
                        div().flex().gap_1().children(
                            [
                                ("System theme", IconName::Monitor, Appearance::Auto),
                                ("Light theme", IconName::Sun, Appearance::Light),
                                ("Dark theme", IconName::Moon, Appearance::Dark),
                            ]
                            .into_iter()
                            .map(|(label, icon, appearance)| {
                                Button::new(label)
                                    .ghost()
                                    .selected(self.appearance == appearance)
                                    .icon(Icon::new(icon))
                                    .tooltip(label)
                                    .accessibility_label(label)
                                    .on_click(cx.listener(move |form, _, window, cx| {
                                        form.appearance = appearance;
                                        appearance.apply(window, cx);
                                        cx.notify();
                                    }))
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("fields")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_6()
                    .when(self.commands.len() > 1, |body| {
                        body.child(div().flex().flex_wrap().gap_2().py_3().children(
                            self.commands.iter().enumerate().map(|(index, (label, _))| {
                                button(
                                    ("command", index),
                                    label.clone(),
                                    self.selected == index,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |form, _, window, cx| {
                                        form.select(index, window, cx);
                                        cx.notify();
                                    },
                                ))
                            }),
                        ))
                    })
                    .children(
                        self.fields
                            .get(self.selected)
                            .and_then(Option::as_ref)
                            .into_iter()
                            .flatten()
                            .enumerate()
                            .map(|(index, field)| self.render_field(index, field, cx)),
                    ),
            )
            .child(
                div()
                    .px_6()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(rgb(0xc03c35))
                            .children(self.error.clone()),
                    )
                    .child(
                        button("cancel", "Cancel", false, cx)
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .child(button("submit", "Run", true, cx).on_click(cx.listener(Self::submit))),
            )
    }
}

fn button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    active: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let theme = cx.theme();
    let bg = if active {
        theme.primary
    } else {
        theme.secondary
    };
    let color = if active {
        theme.primary_foreground
    } else {
        theme.secondary_foreground
    };
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(bg)
        .text_color(color)
        .text_sm()
        .child(text.into())
}
