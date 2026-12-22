# Deskwing

Utiliser un iPad comme deuxième écran tactile d'un PC Windows, avec un simple câble USB.

> Projet en cours de développement.

## Principe

```text
        PC Windows (Rust)                               iPad (Swift)
 capture d'écran → encodage H.264  ── câble USB ──►  décodage → affichage
      tactile Windows              ◄── câble USB ──  touchers
```

- **Une app de chaque côté.** iPadOS ne sait pas recevoir l'écran d'un PC Windows sans application.
- **Pas de réseau.** Tout passe par le câble, grâce au service USB d'Apple pour Windows.
- **Un vrai écran.** Tant que l'iPad est connecté, Windows voit un deuxième moniteur, grâce au [pilote d'écran virtuel de Parsec](https://github.com/nomi-san/parsec-vdd). Win+P et les paramètres d'affichage fonctionnent donc comme avec n'importe quel écran.

**[Télécharger la dernière version](https://github.com/RubanTome/Deskwing/releases/latest)** · **[Guide d'installation](docs/installation.md)**

Le format des échanges est décrit dans [docs/protocol.md](docs/protocol.md).

## Organisation

| Dossier | Contenu |
| --- | --- |
| `crates/deskwing-protocol` | Messages échangés entre le PC et l'iPad |
| `crates/deskwing-host` | Programme Windows : app `deskwing` et version en ligne de commande `deskwing-cli` |
| `ios` | App iPad, compilée par GitHub Actions |
| `installer` | Installateur Windows : l'app et le pilote d'écran virtuel |

## Développement

Il faut [Rust](https://rustup.rs) et les Build Tools de Visual Studio.

```powershell
cargo test
```

Les tests de l'encodeur demandent une puce graphique : `cargo test -- --include-ignored`. L'exemple `fake_ipad` remplace l'iPad pendant le développement : lance-le, puis l'app avec `DESKWING_CONNECT=127.0.0.1:7891`. Une version de développement peut tourner à côté de l'app installée.

`installer/build.ps1` fabrique `Deskwing-Setup.exe`, avec [Inno Setup 6](https://jrsoftware.org/isdl.php).

### Publier une version

Mettre à jour `docs/release-notes.md` et la version dans `Cargo.toml` et `ios/project.yml`, puis pousser une étiquette sur `main` : `git tag v0.2.0`, `git push origin v0.2.0`. GitHub Actions compile et publie les deux apps.

### Conventions

- Une branche par fonctionnalité, fusionnée dans `main` par pull request.
- Branches : `feat/…`, `fix/…`, `docs/…`, `ci/…`, `refactor/…`
- Commits : [Conventional Commits](https://www.conventionalcommits.org/fr/), par exemple `feat(host): add touch injection`.

## Licence

[MIT](LICENSE)
