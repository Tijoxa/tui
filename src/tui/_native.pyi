from collections.abc import Callable

def run_window(title: str, message: str) -> None: ...
def run_form(
    title: str,
    commands: list[
        tuple[str, list[tuple[str, str, bool, bool, list[tuple[str, list[str], bool]]]]]
    ],
    submit: Callable[[int, list[list[list[str]]]], str | None],
) -> None: ...
