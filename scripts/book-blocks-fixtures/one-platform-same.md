<!-- refuse: 6: a `unix-only` block next to a `windows-only` one (line 12) with the same text: write the command once, as one `sh` block marked `both-shells`, with no label -->
<!-- refuse: 24: a `windows-only` block next to a `unix-only` one (line 37) with the same text: write the command once, as one `sh` block marked `both-shells`, with no label -->

On Linux and macOS:

```sh,tested,unix-only
mimlys --version
```

On Windows:

```powershell,tested,windows-only
mimlys --version
```

Between the two pairs:

```sh,tested,both-shells
mimlys status
```

On Windows:

```powershell,untested=model,windows-only

mimlys run x   
```

A block that shows output stands between:

```text
x
```

On Linux and macOS:

```sh,untested=model,unix-only
mimlys run x

```
