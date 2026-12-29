"""Generate a native form from an argparse parser and its subparsers."""

import argparse
from contextlib import redirect_stderr
from io import StringIO
from threading import current_thread, main_thread

from ._click_form import Field, Rows

type Route = list[tuple[str, list[argparse.Action]]]


def _routes(parser: argparse.ArgumentParser) -> list[Route]:
    actions = []
    routes = []
    seen = set()
    for action in parser._actions:
        if isinstance(action, argparse._SubParsersAction):
            for name, child in action.choices.items():
                if child in seen:
                    continue
                seen.add(child)
                for route in _routes(child):
                    routes.append([("", actions), (name, route[0][1]), *route[1:]])
        elif (
            not {"--tui", "--gpui"}.intersection(action.option_strings)
            and action.help != argparse.SUPPRESS
            and not isinstance(action, (argparse._HelpAction, argparse._VersionAction))
        ):
            actions.append(action)
    return routes or [[("", actions)]]


def _field(action: argparse.Action) -> Field:
    label = action.option_strings[-1] if action.option_strings else action.dest
    help_text = action.help or ""
    default = (
        None
        if action.required
        or action.default is None
        or action.default == argparse.SUPPRESS
        else str(action.default)
    )
    if action.nargs == 0 and not isinstance(action, argparse._CountAction):
        choices = (
            ["true", "false"]
            if isinstance(action, argparse.BooleanOptionalAction)
            else ["set"]
        )
        return (
            label,
            help_text,
            action.required,
            False,
            [("Flag", choices, False)],
            default,
        )
    choices = [] if action.choices is None else list(map(str, action.choices))
    hint = str(action.metavar or getattr(action.type, "__name__", "text"))
    repeat = action.nargs in ("*", "+") or isinstance(
        action, (argparse._AppendAction, argparse._ExtendAction)
    )
    width = max(action.nargs, 1) if isinstance(action.nargs, int) else 1
    return (
        label,
        help_text,
        action.required,
        repeat,
        [(hint, choices, False)] * width,
        default,
    )


def _args(actions: list[argparse.Action], values: Rows, *, leaf: bool) -> list[str]:
    options: list[str] = []
    positionals: list[str] = []
    for action, rows in zip(actions, values, strict=True):
        if not rows:
            continue
        if not action.option_strings:
            positionals.extend(value for row in rows for value in row)
            continue
        flag = action.option_strings[0]
        if isinstance(action, argparse._CountAction):
            count = int(rows[0][0])
            if count < 0:
                raise ValueError(f"{flag} needs a nonnegative integer.")
            options.extend([flag] * count)
        elif isinstance(action, argparse.BooleanOptionalAction):
            enabled = rows[0][0] == "true"
            options.append(
                next(
                    name
                    for name in action.option_strings
                    if name.startswith("--no-") != enabled
                )
            )
        elif action.nargs == 0:
            options.append(flag)
        elif action.nargs in ("*", "+"):
            options.extend([flag, *(value for row in rows for value in row)])
        else:
            for first, *rest in rows:
                options.extend([f"{flag}={first}", *rest])
    return (
        [*options, "--", *positionals]
        if leaf and positionals
        else [*options, *positionals]
    )


def open_form(
    parser: argparse.ArgumentParser, *, graphical: bool = False
) -> argparse.Namespace | None:
    """Return parsed arguments when the form is submitted, or None on cancel."""
    if current_thread() is not main_thread():
        raise RuntimeError("The command form must be opened on the main thread")

    from ._native import run_form, run_terminal

    routes = _routes(parser)
    commands = [
        (
            " ".join(name for name, _ in route if name),
            [_field(action) for _, actions in route for action in actions],
        )
        for route in routes
    ]
    parsed = None

    def prepare(index: int, values: Rows) -> str | None:
        nonlocal parsed
        args = []
        cursor = 0
        route = routes[index]
        errors = StringIO()
        try:
            for segment, (name, actions) in enumerate(route):
                if name:
                    args.append(name)
                end = cursor + len(actions)
                args.extend(
                    _args(actions, values[cursor:end], leaf=segment == len(route) - 1)
                )
                cursor = end
            with redirect_stderr(errors):
                parsed = parser.parse_args(args)
        except SystemExit as error:
            return errors.getvalue().strip() or f"Parser exited with code {error.code}."
        except (ValueError, argparse.ArgumentError) as error:
            return str(error)
        return None

    render = run_form if graphical else run_terminal
    render(parser.prog, commands, prepare)
    return parsed
