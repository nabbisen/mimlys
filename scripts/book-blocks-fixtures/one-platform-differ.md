<!-- pass: ok: 3 pages, 13 command blocks (13 tested, 0 untested), 1 both-shells, 2 sh/powershell pairs, every block marked; tested blocks run: 8 on Linux and macOS, 6 on Windows -->

Texts that differ, if only in what is indented inside them:

On Linux and macOS:

```sh,tested,unix-only
if true; then
  id
fi
```

On Windows:

```powershell,tested,windows-only
if true; then
id
fi
```

Two blocks for one platform, with one text, are not one for each:

On Linux and macOS:

```sh,tested,unix-only
uname
```

And again:

On Linux and macOS:

```sh,tested,unix-only
uname
```

One for each platform, with another command block between them:

On Linux and macOS:

```sh,tested,unix-only
whoami
```

Then, in either:

```sh,tested,both-shells
mimlys status
```

On Windows:

```powershell,tested,windows-only
whoami
```

A twin, and a later step for one platform with the twin's text, are not one for each:

On Linux and macOS:

```sh,tested
ls
```

On Windows:

```powershell,tested
dir
```

On Linux and macOS:

```sh,tested,unix-only
dir
```

Nor a step for one platform and the twin after it:

On Windows:

```powershell,tested,windows-only
id
```

On Linux and macOS:

```sh,tested
id
```

On Windows:

```powershell,tested
whoami
```
