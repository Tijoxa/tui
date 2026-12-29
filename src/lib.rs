use std::{cell::Cell, rc::Rc};

use gpui::{
    App, AppContext, AsyncApp, Bounds, Context, Entity, IntoElement, ParentElement, QuitMode,
    Render, SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px,
    rgb, size,
};
use pyo3::{exceptions::PyRuntimeError, prelude::*};

mod form;
mod terminal;

type SlotSpec = (String, Vec<String>, bool);
type FieldSpec = (String, String, bool, bool, Vec<SlotSpec>, Option<String>);
type CommandSpec = (String, Vec<FieldSpec>);

struct MainView {
    message: SharedString,
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(rgb(0x171a21))
            .text_color(rgb(0xf2f4f8))
            .text_xl()
            .child(self.message.clone())
    }
}

#[pyfunction]
fn run_window(py: Python<'_>, title: String, message: String) -> PyResult<()> {
    py.detach(move || {
        launch(
            title,
            (560., 320.),
            |_| {},
            move |_, cx| {
                cx.new(|_| MainView {
                    message: message.into(),
                })
            },
        )
    })
}

fn launch<V: Render + 'static>(
    title: String,
    dimensions: (f32, f32),
    initialize: impl FnOnce(&mut App) + 'static,
    view: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> PyResult<()> {
    let open_result = Rc::new(Cell::new(None));
    let result = Rc::clone(&open_result);

    gpui_platform::application()
        .with_assets(form::ThemeIcons)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            initialize(cx);
            let bounds = Bounds::centered(None, size(px(dimensions.0), px(dimensions.1)), cx);
            let window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(title.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                view,
            );

            cx.spawn(async move |cx: &mut AsyncApp| match window.await {
                Ok(_) => {
                    result.set(Some(Ok(())));
                    cx.update(|app| app.activate(true));
                }
                Err(error) => {
                    result.set(Some(Err(error.to_string())));
                    cx.update(|app| app.quit());
                }
            })
            .detach();
        });

    open_result
        .take()
        .unwrap_or_else(|| Err("GPUI exited before opening a window".into()))
        .map_err(|error| PyRuntimeError::new_err(format!("Could not open GPUI: {error}")))
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_window, module)?)?;
    module.add_function(wrap_pyfunction!(form::run_form, module)?)?;
    module.add_function(wrap_pyfunction!(terminal::run_terminal, module)?)?;
    Ok(())
}
