<!-- pass: ok: 3 pages, 7 command blocks (5 tested, 2 untested), 1 both-shells, 3 sh/powershell pairs, every block marked; tested blocks run: 3 on Linux and macOS, 3 on Windows -->

Blanks after a label are not shown; two empty lines are one:

On Linux and macOS:   


```sh,tested
mimlys status
```

The other test's marker right under the label ends its paragraph:

On Windows:
<!-- tested -->
```powershell,tested
mimlys.exe status
```

A fence right under its label ends the paragraph too; the twins differ only in what is
indented inside them:

On Linux and macOS:
```sh,tested
if true; then
  mimlys status
fi
```

On Windows:
```powershell,tested
if true; then
mimlys status
fi
```

- A list item, its labels and blocks inside it:

  On Linux and macOS:

  ```sh,untested=model
  mimlys init
  ```

  On Windows:

  ```powershell,untested=model
  mimlys.exe init
  ```

A block for both shells after a heading that names a platform is under no label:

## On Windows

```sh,tested,both-shells
mimlys --version
```
