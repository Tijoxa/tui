# tui

Bibliothèque Python inspirée de [Trogon](https://github.com/Textualize/trogon). Elle affiche les paramètres d'une commande dans le terminal avec [Ratatui](https://ratatui.rs/) ou dans une fenêtre native [GPUI](https://github.com/zed-industries/gpui).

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

Installer l’extra `tui[typer]` avec une version compatible de Typer. Déclarer les options `--tui` et `--gpui` avec des callbacks eager. Les callbacks chargent l’extension native à la demande.

```python
from typing import Annotated

import typer
from tui.typer import open_form, open_gpui

app = typer.Typer()

@app.command()
def cli(
    name: Annotated[str, typer.Argument(help="Name to greet.")],
    *,
    tui: Annotated[bool, typer.Option(
        "--tui", callback=open_form, is_eager=True, expose_value=False,
    )] = False,
    gpui: Annotated[bool, typer.Option(
        "--gpui", callback=open_gpui, is_eager=True, expose_value=False,
    )] = False,
) -> None:
    typer.echo(f"Hello, {name}!")
```

Le formulaire reprend les paramètres résolus par Typer. Les booléens et les choix utilisent des menus déroulants, les listes des lignes répétables et les tuples un contrôle par valeur. Les autres paramètres reçoivent une saisie texte que Typer convertit et valide. Laisser une option de côté conserve la valeur de défaut de la CLI. Le bouton **Run** exécute la commande après la fermeture du formulaire si les valeurs passent la validation.

Sur une app Typer à sous-commandes, déclarer l'option sur le callback du groupe avec `@app.callback()`. Typer 0.26 accepte `Literal` seul. Pour `list[Literal[...]]`, placer `@literal_lists` de `tui.typer` sous `@app.command()`. L'adaptateur conserve les valeurs littérales dans la fonction Python et les présente comme des choix répétables dans le formulaire et le terminal.

Avec Click, installer l'extra `tui[click]` et déclarer les options sur le groupe ou la commande avec `is_flag=True, is_eager=True, expose_value=False`. Utiliser les callbacks `open_form` et `open_gpui` de `tui.click`.

Avec argparse, intercepter les options d'interface avant `parse_args()` et appeler `tui.argparse.open_form(parser, graphical=True)` pour `--gpui` ou `open_form(parser)` pour `--tui`. La fonction retourne le `Namespace` validé ou `None` si le formulaire se ferme sans exécution.

La fenêtre GPUI propose les thèmes **Light**, **Dark** et **Auto**. Le mode **Auto** suit l'apparence du système.

## Publier les wheels

Configurer le secret Actions `PYTHON_PACKAGES_TOKEN` avec un jeton GitHub limité au dépôt `Tijoxa/python-packages` et doté de la permission **Contents: Read and write**. Lancer **Release Python wheels** manuellement depuis `main`.

Le workflow teste les wheels CPython 3.14 installées sur Windows x64, Linux x64, macOS Apple Silicon et macOS Intel. Il publie une release `tui-v<version>` et son manifeste `wheel-index.json` dans le dépôt public de l’index. Le workflow **Publish package index** de ce dépôt indexe ensuite la release lors de son prochain passage.
