# bruce-db browser

A desktop app for looking at a bruce-db store: its Sequences, grouped by Kind and named by bruce-db's indexes, each
Sequence's records, and each record in full, with its submission, payload, signature and Notarisations, and whether it
checks against the Keys the store holds. An Attestation is shown as what it says, its claims by name, and as what
verifying it finds, with its standing where the store holds its issuer's revocation list.

It opens a trial made by `bruce-db found-registry` or a chat example's directory, either holding `keys.cose` and the
store, or a store's directory of Domains:

```sh
dx run --args "$HOME/path/to/trial"
```

Run it with `dx`, Dioxus's tool, not `cargo run`: a window built by plain Cargo opens empty, as Dioxus's own scripts are
bundled by `dx`, which hands the app its arguments with `--args`, quoted together; `~` is not expanded inside the
quotes, so the path is given with `$HOME` or in full. Two numbers after the path pick a Sequence and a record to show
first, by their positions in the lists from 0, e.g. for a screenshot.

It only reads; it never writes to the store or opens the Key Store.
