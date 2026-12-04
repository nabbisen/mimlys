<!-- pass: ok: 3 pages, 1 command blocks (1 tested, 0 untested), 1 both-shells, 0 sh/powershell pairs, every block marked; tested blocks run: 1 on Linux and macOS, 1 on Windows -->

Prose, output and configuration hold any character: café,  , …, ​.

```text
mimlys …
```

```toml
name = "café"
```

Printable ASCII from the space to the tilde, and tabs:

```sh,tested,both-shells
echo ' !"#$%&()*+,-./09:;<=>?@AZ[\]^_`az{|}~'
	# a tab
```
