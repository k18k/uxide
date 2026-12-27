# A command

A project from `uxpdf new` is a program that makes its documents. `uxpdf build cli` puts it into `dist` as one small file, with the
fonts and pictures in it:

```bash
uxpdf build cli
```

It runs on any machine of the same kind, without Rust and without anything else. For another system, build it there, for
example in GitHub Actions.

## The data

From a file, from an argument, or from another command:

```bash
my-invoice input.json                          # writes invoice.pdf
my-invoice --data '{"number": "17", …}' -o 17.pdf
my-invoice '{"number": "17", …}'               # JSON is easy to tell from the name of a file
curl -s https://example.com/17.json | my-invoice > 17.pdf
```

- The PDF goes into the file after `-o`, or into one with the name of the document.
- If the output goes into a file or to another command, so does the PDF. `-o -` always does that.
- Warnings and errors go to the error output, and the exit code of an error is 1.

## Several documents

```rust,ignore
uxpdf::generators!(Invoice, Reminder);
```

Then the name of one comes first: `my-invoice reminder input.json`. `my-invoice --help` lists them.

## From another language

Start the program and write the data to its input. In Python:

```python
pdf = subprocess.run(["./my-invoice"], input=json.dumps(data).encode(), capture_output=True, check=True).stdout
```
