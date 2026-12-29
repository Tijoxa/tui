"""Build command forms from Click and Typer parameter metadata."""

from dataclasses import dataclass
from enum import Enum
from threading import current_thread, main_thread
from typing import Any

type Slot = tuple[str, list[str], bool]
type Field = tuple[str, str, bool, bool, list[Slot], str | None]
type Rows = list[list[list[str]]]


@dataclass(frozen=True)
class Parameter:
    parameter: Any
    field: Field

    @classmethod
    def from_click(cls, parameter: Any) -> Parameter:
        option = parameter.param_type_name == "option"
        name = _option_name(parameter) if option else parameter.human_readable_name
        help_text = getattr(parameter, "help", None) or ""
        hidden = bool(getattr(parameter, "hide_input", False))
        default = parameter.default
        default_label = None
        if (
            not hidden
            and not parameter.required
            and default is not None
            and not callable(default)
            and str(default) != "Sentinel.UNSET"
        ):
            default_label = str(default.value if isinstance(default, Enum) else default)

        param_type = parameter.type
        if option and parameter.is_flag:
            choices = ["true", "false"] if parameter.secondary_opts else ["true"]
            slots = [("Flag", choices, False)]
        else:
            param_types = (
                param_type.types
                if hasattr(param_type, "types")
                else [param_type] * max(1, parameter.nargs)
            )
            slots = [_slot(value_type, hidden) for value_type in param_types]
        repeat = parameter.nargs == -1 or (option and parameter.multiple)
        return cls(
            parameter,
            (name, help_text, parameter.required, repeat, slots, default_label),
        )

    def append_args(
        self, rows: list[list[str]], options: list[str], arguments: list[str]
    ) -> None:
        parameter = self.parameter
        for row in rows:
            if parameter.param_type_name != "option":
                arguments.extend(row)
                continue
            flag = _option_name(parameter)
            if parameter.count:
                try:
                    count = int(row[0])
                except ValueError:
                    raise ValueError(f"{flag} needs a nonnegative integer.") from None
                if count < 0:
                    raise ValueError(f"{flag} needs a nonnegative integer.")
                options.extend([flag] * count)
            elif parameter.is_flag:
                options.append(
                    flag if row[0] == "true" else parameter.secondary_opts[0]
                )
            elif flag.startswith("--"):
                options.append(f"{flag}={row[0]}")
                options.extend(row[1:])
            else:
                options.extend((flag, *row))


def _option_name(parameter: Any) -> str:
    return next(
        (name for name in parameter.opts if name.startswith("--")), parameter.opts[0]
    )


def _slot(value_type: Any, hidden: bool) -> Slot:
    hint = value_type.name or "value"
    if getattr(value_type, "formats", None):
        hint = value_type.formats[0]
    choices = []
    if hasattr(value_type, "normalize_choice"):
        choices = [
            value_type.normalize_choice(choice, None) for choice in value_type.choices
        ]
    elif value_type.name == "boolean":
        choices = ["true", "false"]
    return hint, [] if hidden else choices, hidden


def _parameters(ctx: Any) -> list[Parameter]:
    return [
        Parameter.from_click(parameter)
        for parameter in ctx.command.params
        if parameter.expose_value and not getattr(parameter, "hidden", False)
    ]


def _args(parameters: list[Parameter], values: Rows) -> list[str]:
    options: list[str] = []
    arguments: list[str] = []
    omitted_argument = None
    for parameter, rows in zip(parameters, values, strict=True):
        if parameter.parameter.param_type_name == "argument":
            if not rows:
                omitted_argument = omitted_argument or parameter.field[0]
            elif omitted_argument is not None:
                raise ValueError(
                    f"Enter {omitted_argument} before {parameter.field[0]}."
                )
        parameter.append_args(rows, options, arguments)
    return [*options, "--", *arguments] if arguments else options


type Route = list[tuple[str, list[Parameter]]]


def _routes(ctx: Any) -> list[Route]:
    command = ctx.command
    fields = _parameters(ctx)
    if not hasattr(command, "list_commands"):
        return [[("", fields)]]
    routes = [[("", fields)]] if command.invoke_without_command else []
    for name in command.list_commands(ctx):
        child = command.get_command(ctx, name)
        if child is None or child.hidden:
            continue
        child_ctx = child.context_class(
            child, info_name=name, parent=ctx, resilient_parsing=True
        )
        for route in _routes(child_ctx):
            routes.append([("", fields), (name, route[0][1]), *route[1:]])
    return routes


def open_command_form(
    ctx: Any, usage_error: type[Exception], *, graphical: bool = False
) -> None:
    if current_thread() is not main_thread():
        raise RuntimeError("The command form must be opened on the main thread")

    from ._native import run_form, run_terminal

    routes = _routes(ctx)
    if not routes:
        raise ValueError("This application has no visible commands.")
    commands = [
        (
            " ".join(name for name, _ in route if name) or ctx.info_name or "Command",
            [parameter.field for _, fields in route for parameter in fields],
        )
        for route in routes
    ]
    prepared = None
    pending_args = None

    def prepare(index: int, values: Rows) -> str | None:
        nonlocal prepared, pending_args
        args = []
        cursor = 0
        route = routes[index]
        try:
            for name, fields in route:
                if name:
                    args.append(name)
                end = cursor + len(fields)
                args.extend(_args(fields, values[cursor:end]))
                cursor = end
            if len(route) == 1:
                prepared = ctx.command.make_context(
                    ctx.info_name, args, parent=ctx.parent
                )
            else:
                pending_args = args
        except usage_error as error:
            format_message = getattr(error, "format_message", None)
            return format_message() if format_message else str(error)
        except ValueError as error:
            return str(error)
        return None

    render = run_form if graphical else run_terminal
    render(ctx.info_name or "Command", commands, prepare)
    if prepared is not None:
        with prepared:
            ctx.command.invoke(prepared)
    if pending_args is not None:
        with ctx.command.make_context(
            ctx.info_name, pending_args, parent=ctx.parent
        ) as selected:
            ctx.command.invoke(selected)
