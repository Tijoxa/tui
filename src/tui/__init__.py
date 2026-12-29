from threading import current_thread, main_thread

__all__ = ["Tui", "hello"]


class Tui:
    """A native window that can be launched from a Python CLI."""

    def __init__(
        self, *, title: str = "Tui", message: str = "Hello from GPUI!"
    ) -> None:
        self.title = title
        self.message = message

    def run(self) -> None:
        """Open the window on the main thread and wait until it closes."""
        if current_thread() is not main_thread():
            raise RuntimeError("Tui.run() must be called on the main thread")

        from ._native import run_window

        run_window(self.title, self.message)


def hello() -> str:
    return "Hello from tui!"
