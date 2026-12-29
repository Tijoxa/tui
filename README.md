# tui

Bibliothèque Python pour ouvrir une fenêtre native [GPUI](https://github.com/zed-industries/gpui) depuis une commande installée. Le projet s'inspire de [Trogon](https://github.com/Textualize/trogon). Le prototype ouvre une fenêtre avec un titre et un texte configurables.

## Intégrer dans un autre projet

Avec Python 3.14, Rust et les [dépendances système de GPUI](https://gpui.rs/docs/installation/#system-dependencies) installées, ajouter la dépendance avec `uv add ../tui` si les deux dépôts sont côte à côte. Dans un module installable, par exemple `mon_projet`, définir la commande Python.

```python
from tui import Tui

app = Tui(title="Mon outil", message="Bienvenue")


def cli() -> None:
    app.run()
```

Dans le `pyproject.toml` du projet appelant, déclarer le point d'entrée.

```toml
[project.scripts]
mon-outil = "mon_projet:cli"
```

`uv run mon-outil` ouvre la fenêtre. `Tui.run()` s'exécute sur le thread principal et retourne quand la fenêtre se ferme. Maturin compile l'extension Rust lors de l'installation depuis les sources.

## Formulaire Typer

Installer l’extra `tui[typer]` avec une version compatible de Typer. Déclarer une option `--tui` avec un callback eager dans la commande à afficher. Le callback charge l’extension native à la demande.

```python
from typing import Annotated

import typer

app = typer.Typer()


def launch_form(ctx: typer.Context, value: bool) -> None:
    if value:
        from tui.typer import open_form

        open_form(ctx, value)


@app.command()
def cli(
    name: Annotated[str, typer.Argument(help="Name to greet.")],
    *,
    tui: Annotated[bool, typer.Option(
        "--tui", callback=launch_form, is_eager=True, expose_value=False,
    )] = False,
) -> None:
    typer.echo(f"Hello, {name}!")
```

Le formulaire reprend les paramètres résolus par Typer. Les booléens et les choix utilisent des boutons, les listes des lignes répétables et les tuples un contrôle par valeur. Les autres paramètres reçoivent une saisie texte que Typer convertit et valide. Laisser une option de côté conserve la valeur de défaut de la CLI. Le bouton **Run** exécute la commande après la fermeture du formulaire si les valeurs passent la validation.

Sur une app Typer à sous-commandes, déclarer l'option sur le callback du groupe avec `@app.callback()`. Typer 0.26 accepte `Literal` seul. Pour `list[Literal[...]]`, placer `@literal_lists` de `tui.typer` sous `@app.command()`. L'adaptateur conserve les valeurs littérales dans la fonction Python et les présente comme des choix répétables dans le formulaire et le terminal.

Avec Click, installer l'extra `tui[click]` et déclarer `click.option("--tui", is_flag=True, is_eager=True, expose_value=False, callback=open_form)` sur le groupe ou la commande. Le callback s'importe depuis `tui.click`.

Avec argparse, placer un branchement sur `--tui` avant `parse_args()` et appeler `tui.argparse.open_form(parser)`. La fonction retourne le `Namespace` validé ou `None` si la fenêtre est fermée sans exécution.

Les trois intégrations proposent les thèmes **Light**, **Dark** et **Auto**. Le mode **Auto** suit l'apparence du système.
