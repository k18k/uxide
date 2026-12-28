# What only a person can try

An app for a real iPhone, a real Android phone and a Mac. It shows one thing after another that no simulator and no test can answer, with a button to try it and two to say how it went. At the end it makes a report, to be shared from the phone.

It takes about 15 minutes for each device, and any Apple account is enough.

```bash
cd tests/phone
cargo run --manifest-path ../../Cargo.toml -p uxide-cli -- run android   # a phone on a cable, with USB debugging
cargo run --manifest-path ../../Cargo.toml -p uxide-cli -- open ios      # then choose your team and your phone in Xcode, and Run
cargo run --manifest-path ../../Cargo.toml -p uxide-cli -- run mac
```

What the report says goes into [`docs/support.toml`](../../docs/support.toml) as `device`, with the version and the date.
