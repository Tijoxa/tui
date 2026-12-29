"""Expose the native form as an eager Typer option."""

from enum import Enum
from functools import wraps
from inspect import signature
from operator import getitem
from types import GenericAlias, UnionType
from typing import Annotated, Literal, Union, get_args, get_origin, get_type_hints

import typer
from typer._click.exceptions import UsageError


def literal_lists(command):
    """Make list[Literal[...]] a repeatable choice on Typer 0.26."""
    original = signature(command)
    hints = get_type_hints(command, include_extras=True)
    choices = {}
    parameters = []
    for parameter in original.parameters.values():
        annotation = hints.get(parameter.name, parameter.annotation)
        metadata = ()
        if get_origin(annotation) is Annotated:
            annotation, *metadata = get_args(annotation)
        optional = get_origin(annotation) in (Union, UnionType) and type(
            None
        ) in get_args(annotation)
        if optional:
            alternatives = [
                item for item in get_args(annotation) if item is not type(None)
            ]
            if len(alternatives) == 1:
                annotation = alternatives[0]
        if get_origin(annotation) is list:
            item = get_args(annotation)[0]
            if get_origin(item) is Literal:
                choice = Enum(
                    f"{parameter.name.title()}Choice",
                    {f"VALUE_{i}": value for i, value in enumerate(get_args(item))},
                )
                choices[parameter.name] = choice
                collection = GenericAlias(list, choice)
                annotation = collection | None if optional else collection
                if metadata:
                    annotation = getitem(Annotated, (annotation, *metadata))
                hints[parameter.name] = annotation
                parameter = parameter.replace(annotation=annotation)
        parameters.append(parameter)
    if not choices:
        return command

    @wraps(command)
    def wrapped(*args, **kwargs):
        bound = original.bind(*args, **kwargs)
        for name, choice in choices.items():
            if (values := bound.arguments.get(name)) is not None:
                bound.arguments[name] = [
                    item.value if isinstance(item, choice) else item for item in values
                ]
        return command(*bound.args, **bound.kwargs)

    wrapped.__dict__["__signature__"] = original.replace(parameters=parameters)
    wrapped.__annotations__ = hints
    return wrapped


def open_form(ctx: typer.Context, value: bool) -> None:
    """Eager callback for an option declared with `expose_value=False`."""
    if value and not ctx.resilient_parsing:
        from ._click_form import open_command_form

        open_command_form(ctx, UsageError)
        ctx.exit()


def open_gpui(ctx: typer.Context, value: bool) -> None:
    """Eager callback for the graphical form."""
    if value and not ctx.resilient_parsing:
        from ._click_form import open_command_form

        open_command_form(ctx, UsageError, graphical=True)
        ctx.exit()
