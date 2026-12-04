<!-- pass: ok: 3 pages, 12 command blocks (6 tested, 6 untested), 3 both-shells, 3 sh/powershell pairs, every block marked; tested blocks run: 4 on Linux and macOS, 3 on Windows -->

A command that is the same in both shells is written once:

```sh,tested,both-shells
mimlys	--version
```

Twins, each under its label, with the other test's marker between a label and its fence:

On Linux and macOS:

<!-- tested -->
```sh,tested
mimlys status
```

On Windows:

<!-- tested -->

```powershell,tested
mimlys.exe status
```

```sh,untested=install,both-shells
cargo install mimlys --locked
```

On Linux and macOS:

```sh,untested=model
mimlys run x --scope ./project
```

On Windows:

```powershell,untested=model
mimlys run x --scope .\project
```

Then, in either:

```sh,untested=machine,both-shells
mimlys toolchain revoke --all
```

On Linux and macOS:

```sh,untested=illustration
mimlys promote <task>   # ~/project
```

On Windows:

```powershell,untested=illustration
mimlys promote <task>   # $HOME\project
```

On Linux and macOS:

```sh,tested,unix-only
id -u
```

On Windows:

```powershell,tested,windows-only
whoami
```

A block for one platform, alone under its label:

On Linux and macOS:

```sh,tested,unix-only
uname
```

Output and configuration blocks are not command blocks, whatever they hold, and need no label:

```text
mimlys 0.15.0
```

```toml
data_dir = "/srv/mimlys"
```

```json
{"ok": true}
```

A fence inside a longer fence is the longer fence's text:

````text
```bash
not a block
```
````
