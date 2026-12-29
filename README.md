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
