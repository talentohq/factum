Omarchy themes (MIT, copied from `~/.local/share/omarchy/themes/*/colors.toml`) and the tokens
`derive()` in `src/theme.rs` produces for each one.

`expected.json` holds golden values: the `theme::tests::matches_the_golden_values` test fails if
`derive()` starts giving different tokens for any of these themes, so colour changes never slip
in by accident.

After an intended change to `derive()` (or after adding a theme here), refresh the file and
review the diff before committing:

    FACTUM_UPDATE_GOLDEN=1 cargo test -p factum-core theme::
