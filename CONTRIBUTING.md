# Contributing

Contributions are welcome. **A vulnerability is not reported or fixed in public:** read [SECURITY.md](./SECURITY.md) first.

## The terms

- mimlys is licensed under [Apache-2.0](./LICENSE), inbound and outbound: you contribute under the license you receive it under.
- Contributions are accepted under the [Developer Certificate of Origin 1.1](https://developercertificate.org/). Read it: by signing off a commit you certify what it says. There is no CLA.

Sign off every commit:

```sh
git commit -s
```

This adds the line `Signed-off-by: <your name> <your address>`, from your git `user.name` and `user.email`. Both become part of the public history; GitHub can give you a no-reply address to use instead (in your account's email settings).

The sign-off must name the commit's own author, exactly. CI refuses a pull request in which a commit lacks it, or which holds a merge commit. To add it afterwards:

```sh
git commit --amend -s --no-edit        # the last commit
git rebase --signoff origin/main       # every commit of your branch
```

`origin/main` stands for the `main` of this repository, whatever your remote for it is called.

GitHub's "Update branch" merges, and the check refuses a merge commit; choose "Update with rebase", or rebase locally. A suggestion committed from a review has no sign-off either; bring it into your branch (`git pull --rebase`), and if its author is you, with the name and address of your git settings, the same commands add it.

## How a change goes

1. **Open an issue first** for anything beyond a small fix.
2. **A change of design goes through an RFC:** see [rfcs/README.md](./rfcs/README.md).
3. **Open a pull request.** Every change is reviewed by the architect.
4. **History stays linear:** rebase on `main`; no merge commits.
5. **CI must pass.** A command block in the README or in the book's pages for new users follows §22.3 of the external design.

## Where the rules live

- [Requirements](./docs/src/maintainers/requirements.md): what mimlys must do.
- [External design](./docs/src/maintainers/external-design.md): how it behaves.
- [Repository guards](./docs/src/maintainers/repository-guards.md): what CI checks.
