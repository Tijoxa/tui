use std::{cell::Cell, rc::Rc};

use gpui::{
    AppContext, AsyncApp, Bounds, Context, IntoElement, ParentElement, QuitMode, Render,
    SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, rgb, size,
};
use pyo3::{exceptions::PyRuntimeError, prelude::*};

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
        let open_result = Rc::new(Cell::new(None));
        let result = Rc::clone(&open_result);

        gpui_platform::application()
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(move |cx| {
                let bounds = Bounds::centered(None, size(px(560.), px(320.)), cx);
                let window = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some(title.into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    move |_, cx| {
                        cx.new(|_| MainView {
                            message: message.into(),
                        })
                    },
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
    })
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_window, module)?)?;
    Ok(())
}
