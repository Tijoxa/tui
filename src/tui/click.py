"""Expose the native form as an eager Click option."""

import click


def open_form(ctx: click.Context, param: click.Parameter, value: bool) -> None:
    """Callback for an eager option declared with `expose_value=False`."""
    if value and not ctx.resilient_parsing:
        from ._click_form import open_command_form

        open_command_form(ctx, click.UsageError)
        ctx.exit()


def open_gpui(ctx: click.Context, param: click.Parameter, value: bool) -> None:
    """Eager callback for the graphical form."""
    if value and not ctx.resilient_parsing:
        from ._click_form import open_command_form

        open_command_form(ctx, click.UsageError, graphical=True)
        ctx.exit()
