from collections.abc import Callable

from ._click_form import Field

type Commands = list[tuple[str, list[Field]]]
type Submit = Callable[[int, list[list[list[str]]]], str | None]

def run_window(title: str, message: str) -> None: ...
def run_form(title: str, commands: Commands, submit: Submit) -> None: ...
def run_terminal(title: str, commands: Commands, submit: Submit) -> None: ...
