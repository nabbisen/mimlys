<!-- pass: ok: 3 pages, 12 command blocks (4 tested, 8 untested), 5 sh/powershell pairs, every block marked -->

```sh,tested
mimlys status
```

```powershell,tested
mimlys status
```

```sh,untested=install
mimlys status
```

```powershell,untested=install
mimlys status
```

```sh,untested=model
mimlys status
```

```powershell,untested=model
mimlys status
```

```sh,untested=machine
mimlys status
```

```powershell,untested=machine
mimlys status
```

```sh,untested=illustration
mimlys status
```

```powershell,untested=illustration
mimlys status
```

```sh,tested,unix-only
id -u
```

```powershell,tested,windows-only
whoami
```

Output and configuration blocks are not command blocks, whatever they hold:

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
