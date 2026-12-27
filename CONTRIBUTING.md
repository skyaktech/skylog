# Contributing

How to build and check a change is in [AGENTS.md](AGENTS.md).

## Make a release

For maintainers. A version is three numbers, such as 1.2.3.

1. Set the version in `Cargo.toml`, under `[workspace.package]`, run `cargo build --workspace` so that `Cargo.lock` has it too, and bring both to `main` with a pull request.
2. On an up-to-date `main` with nothing uncommitted, run all gates: `.skymill/gates.sh`.
3. Run `scripts/draft-release.sh 1.2.3`. It builds and signs the app, waits until Apple has checked it, which mostly takes a few minutes, and uploads `Skylog-1.2.3.zip` as a draft to the [releases](https://github.com/skyaktech/skylog/releases). Only maintainers see a draft.
4. The script then starts CI, which opens the download on a Mac that has never had Skylog. Wait until that [passes](https://github.com/skyaktech/skylog/actions/workflows/try-download.yml).
5. Check the draft, see below, and publish it on GitHub, which then makes the tag `v1.2.3`. If something is wrong, delete the draft and start again.

If the script stops, it says why and what to do. If it stops because CI did not start, the draft is there: start the workflow by hand, with the tag of the draft.

### Before publishing a draft

- The run of CI for this tag has passed. Its two screenshots, kept with the run, show the usual question of macOS, whether to open an app from the Internet, and a window with `hello.log`.
- Download the zip from the draft with a browser, open it, and move Skylog to Applications. macOS asks only once, and `Get Info` in Finder tells the right version.
- Open a log of your own with it, scroll, filter and find.
- The notes say what is new. GitHub writes the list of pull requests, which may need a hand.

### Try it out

The version `0.0.0` is a trial: `scripts/draft-release.sh 0.0.0` takes any commit that is pushed, on any branch, whatever version `Cargo.toml` has. Delete its draft afterwards. Never publish it.

`scripts/make-download.sh 0.0.0` makes only the zip, in `target/download`. Without `SIGN_AS` it is not signed with a certificate and needs nothing of the list below, but macOS blocks it on other Macs.

### Once on each Mac that makes releases

1. Install a `Developer ID Application` certificate with its private key. `security find-identity -v -p codesigning` has to list it.
2. Install [gh](https://cli.github.com), and run `gh auth login`.
3. Make an app-specific password for the Apple Account at [account.apple.com](https://account.apple.com), and save it in the keychain, as the profile `skyed`. This asks for the password:

   ```sh
   xcrun notarytool store-credentials skyed --apple-id <account> --team-id <team ID>
   ```

   The name is that of [Skyed](https://github.com/skyaktech/skyed), which has the same Apple account: a Mac that makes its releases has the profile already. For a profile with another name, set `NOTARY_PROFILE`.

The certificate and the password stay on that Mac. CI has neither, and only tries a download.
