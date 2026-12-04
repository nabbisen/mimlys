<!-- pass: ok: 3 pages, 4 command blocks (3 tested, 1 untested), 0 both-shells, 1 sh/powershell pairs, every block marked; tested blocks run: 2 on Linux and macOS, 1 on Windows -->

A fence indented as a list item's text, and its twin, each under its label:

1. Look:

   On Linux and macOS:

   ```sh,tested
   mimlys status
   ```

   On Windows:

   ```powershell,tested
   mimlys.exe status
   ```

- A bullet, and a line of it
      that goes on, indented, as the paragraph does.

A closing fence indented four more than its opening one is the block's text:

```text
    ```
```

 On Linux and macOS:

 ~~~sh,untested=model,unix-only
 mimlys run x
 ~~~

Three backticks that are inline code: ``` and, at the start of a line,
```a``` here.

<!-- tested -->

<!--
A comment of several lines, at the margin.
-->

A comment closed on its line, twice: <!-- a --> <!-- b -->, and `<!--` in code is only text.

<!-- one --> <!-- another -->

On Linux and macOS:

<!-- tested -->

```sh,tested,unix-only
id -u
```

<id> is a placeholder at the start of a line, and `<pre>` in code is only text.

An escaped directive is text: \{{#include nothing}}.

| a | b |
|---|---|
| 1 | 2 |

---
