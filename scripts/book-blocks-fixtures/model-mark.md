<!-- pass: ok: 3 pages, 4 command blocks (4 tested, 0 untested), 2 both-shells, 1 sh/powershell pairs, every block marked; tested blocks run: 3 on Linux and macOS, 3 on Windows, of the tested blocks 3 run in the model job only -->

The model job runs a block marked `tested=model`, with an engine. It counts as tested:

```sh,tested=model,both-shells
mimlys init --engine llama-server --yes
```

Twins, each under its label:

On Linux and macOS:

```sh,tested=model
mimlys run "fix the failing test in this project" --scope .
```

On Windows:

```powershell,tested=model
mimlys.exe run "fix the failing test in this project" --scope .
```

```sh,tested,both-shells
mimlys --version
```
