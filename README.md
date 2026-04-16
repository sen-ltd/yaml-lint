# yaml-lint

A small YAML linter with an opinionated `--fix` mode. Written in Rust, two
runtime dependencies (`clap`, `serde_yaml`), multi-stage Alpine image under
20 MB.

```sh
$ yaml-lint config.yaml
config.yaml:1:1: error [tabs] tab character; YAML forbids tabs in indentation
config.yaml:1:13: warning [trailing-whitespace] trailing whitespace
config.yaml:2:1: info [empty-value] key `key` has an empty value
config.yaml:3:1: error [duplicate-key] duplicate key `key` at this indentation level
config.yaml:4:121: info [long-line] line is 134 chars, max is 120
```

`yamllint` (Python) is the incumbent but heavy and config-laden. `yq` parses
YAML beautifully but doesn't lint. Most teams ship syntactically broken YAML
to CI and learn the hard way: tab indentation is silently rejected,
duplicate keys are implementation-defined under the YAML 1.2 spec, BOM'd
files won't load in some parsers, trailing whitespace confuses diff review.
`yaml-lint` catches the common issues and can rewrite the file with `--fix`
for the mechanical ones.

## Rules

| Rule                 | Severity | Fixable | What it checks                                                           |
| -------------------- | -------- | ------- | ------------------------------------------------------------------------ |
| `tabs`               | error    | yes     | Tab character anywhere; YAML forbids tabs in indentation                 |
| `duplicate-key`      | error    | no      | Same key appears twice at the same indent level in the same mapping     |
| `bom`                | error    | yes     | File starts with a UTF-8 BOM; YAML does not allow it                    |
| `trailing-whitespace`| warning  | yes     | Line ends with spaces or tabs                                            |
| `crlf`               | warning  | yes     | File uses CRLF line endings; prefer LF                                   |
| `indent-mix`         | warning  | no      | Mixed indentation levels (e.g. 2-space and 3-space in the same file)    |
| `no-trailing-newline`| warning  | yes     | File does not end with a newline                                         |
| `long-line`          | info     | no      | Line exceeds `--max-line-length` (default 120, counted in characters)   |
| `empty-value`        | info     | no      | `key:` with nothing after it                                             |

Each rule can be turned off with `--disable RULE` (repeatable). Unknown rule
ids are an error, not a silent no-op.

## --fix

```sh
$ yaml-lint config.yaml --fix
```

The fixer is conservative and only performs mechanical rewrites that cannot
change the semantics:

- BOM removal
- CRLF → LF
- Leading tabs → 2 spaces each
- Trailing whitespace stripped
- Missing final newline appended

It intentionally does **not** fix `duplicate-key`, `indent-mix`, `empty-value`,
or `long-line`. Those need human judgment and, in two cases, a real AST
(not just a value tree) to preserve comments. Running `yaml-lint --fix`
followed by `yaml-lint --fail-on warning` is safe to put in CI.

## Output formats

- `--format text` (default) — `path:line:col: severity [rule] message`
- `--format json` — one JSON object per file: `{"file":"...","findings":[...]}`
- `--format github` — GitHub Actions annotation syntax
  (`::error file=...,line=...,col=...::message`)

## Exit codes

| Code | Meaning                                                      |
| ---- | ------------------------------------------------------------ |
| 0    | No findings at or above `--fail-on` (default `error`)        |
| 1    | Findings at or above `--fail-on`                             |
| 2    | Bad arguments, IO error, unknown rule                        |

`--fail-on` accepts `info`, `warning`, or `error`. In strict CI you want
`--fail-on warning`. For loose advisory runs, leave the default and only
break the build on `tabs`, `duplicate-key`, `bom`, and parse errors.

## Install

```sh
cargo install --path .
```

Or Docker (≤20 MB Alpine image):

```sh
docker build -t yaml-lint .
docker run --rm -v "$PWD":/work yaml-lint /work/config.yaml
```

## pre-commit hook

```yaml
repos:
  - repo: local
    hooks:
      - id: yaml-lint
        name: yaml-lint
        entry: yaml-lint --fail-on warning
        language: system
        files: \.ya?ml$
```

## Build

```sh
cargo build --release
cargo test --release
./target/release/yaml-lint --help
```

## Tests

61 tests total (40 unit + 21 integration via `assert_cmd`):
per-rule detection, clean-file negatives, fixer idempotency, fixer
round-trip (apply → re-lint → zero mechanical findings), duplicate-key
sibling vs. nested, empty-value, indent-mix, long-line with CJK character
width, every output format, every exit code, `--disable` suppression,
unknown-rule rejection, multi-file runs.

## What's out of scope

- **Schema validation**. Use
  [`check-jsonschema`](https://github.com/python-jsonschema/check-jsonschema)
  if you need that. yaml-lint is only about YAML-the-format.
- **The "Norway problem"** (`country: no` parsing as `false`). That's a
  YAML 1.1 boolean-coercion quirk; serde_yaml already targets YAML 1.2
  where `no` stays a string. Worth knowing about, not worth a rule.
- **Preserving comments through `--fix`**. The fixer works on text, not
  the parse tree, precisely so comments survive.

## License

MIT — see `LICENSE`.

<!-- sen-publish:links -->
## Links

- 📝 記事: https://sen.ltd/portfolio/articles/yaml-lint/
- 📝 dev.to: https://dev.to/sendotltd/writing-a-yaml-linter-in-rust-because-yaml-is-secretly-terrible-58en
<!-- /sen-publish:links -->
