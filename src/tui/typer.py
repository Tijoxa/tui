"""Use Typer's resolved command parameters to build a native form."""

from dataclasses import dataclass
from threading import current_thread, main_thread

import typer
from typer._click import Parameter as ClickParameter
from typer._click import types
from typer._click.exceptions import UsageError
from typer._types import TyperChoice
from typer.core import TyperOption


type Slot = tuple[str, list[str], bool]
type Field = tuple[str, str, bool, bool, list[Slot]]
type Rows = list[list[list[str]]]


@dataclass(frozen=True)
class Parameter:
    parameter: ClickParameter
    field: Field

    @classmethod
    def from_click(cls, parameter: ClickParameter) -> Parameter:
        option = isinstance(parameter, TyperOption)
        name = _option_name(parameter) if option else parameter.human_readable_name
        help_text = getattr(parameter, "help", None) or ""
        hidden = bool(getattr(parameter, "hide_input", False))
        default = parameter.default
        if not hidden and not parameter.required and default is not None and not callable(default):
            help_text = f"{help_text}  Default: {default}".strip()

        param_type = parameter.type
        if option and parameter.is_flag:
            choices = ["true", "false"] if parameter.secondary_opts else ["true"]
            slots = [("Flag", choices, False)]
        else:
            param_types = (
                param_type.types if isinstance(param_type, types.Tuple)
                else [param_type] * max(1, parameter.nargs)
            )
            slots = [_slot(value_type, hidden) for value_type in param_types]
        repeat = parameter.nargs == -1 or (option and parameter.multiple)
        return cls(parameter, (name, help_text, parameter.required, repeat, slots))

    def append_args(
        self, rows: list[list[str]], options: list[str], arguments: list[str]
    ) -> None:
        parameter = self.parameter
        for row in rows:
            if not isinstance(parameter, TyperOption):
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
                options.append(flag if row[0] == "true" else parameter.secondary_opts[0])
            elif flag.startswith("--"):
                options.append(f"{flag}={row[0]}")
                options.extend(row[1:])
            else:
                options.extend((flag, *row))


def _option_name(parameter: TyperOption) -> str:
    return next((name for name in parameter.opts if name.startswith("--")), parameter.opts[0])


def _slot(value_type: types.ParamType, hidden: bool) -> Slot:
    hint = value_type.name or "value"
    if isinstance(value_type, types.DateTime):
        hint = value_type.formats[0]
    choices = []
    if isinstance(value_type, TyperChoice):
        choices = [value_type.normalize_choice(choice, None) for choice in value_type.choices]
    elif isinstance(value_type, types.BoolParamType):
        choices = ["true", "false"]
    return hint, [] if hidden else choices, hidden


def _parameters(ctx: typer.Context) -> list[Parameter]:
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
                raise ValueError(f"Enter {omitted_argument} before {parameter.field[0]}.")
        parameter.append_args(rows, options, arguments)
    return [*options, "--", *arguments] if arguments else options


def open_form(ctx: typer.Context, value: bool) -> None:
    """Eager callback for an option declared with `expose_value=False`."""
    if not value or ctx.resilient_parsing:
        return
    if current_thread() is not main_thread():
        raise RuntimeError("The Typer form must be opened on the main thread")

    from ._native import run_form

    parameters = _parameters(ctx)
    prepared = None

    def prepare(values: Rows) -> str | None:
        nonlocal prepared
        try:
            args = _args(parameters, values)
            prepared = ctx.command.make_context(ctx.info_name, args, parent=ctx.parent)
        except UsageError as error:
            return error.format_message()
        except ValueError as error:
            return str(error)
        return None

    run_form(ctx.info_name or "Command", [item.field for item in parameters], prepare)
    if prepared is not None:
        with prepared:
            ctx.command.invoke(prepared)
    raise typer.Exit()
