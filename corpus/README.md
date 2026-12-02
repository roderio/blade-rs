# Real-world Blade corpus

blade-rs is tested against real Blade templates from open-source Laravel projects, not just hand-written examples.

The templates are **not committed**. [`sources.toml`](sources.toml) lists each upstream repo, pinned to a commit, with its license. Fetch them with:

```sh
cargo xtask corpus          # clone/update into corpus/.cache, copy *.blade.php into corpus/files
cargo xtask corpus --stats  # count what's already fetched
```

Files are copied byte for byte. Upstream line endings (LF or CRLF) are preserved, including on Windows, because later tests compare output to input exactly.

## Adding a source

1. The license must be MIT, Apache-2.0 or BSD-3-Clause. Check it with `gh api repos/<owner>/<repo> --jq .license.spdx_id`.
2. Pin a full commit SHA: `gh api repos/<owner>/<repo>/commits/HEAD --jq .sha`.
3. List the directories that hold Blade files under `include`.
4. Add a `[[source]]` entry and run `cargo xtask corpus`. It fails if an include directory has no `.blade.php` files.

## Licenses

Each fetched file stays under its upstream project's license. The corpus is only used for testing and is never redistributed with blade-rs.
