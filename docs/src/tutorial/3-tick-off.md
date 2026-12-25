# 3. Tick things off

A tap puts a thing into the basket. For that a name is not enough: every thing needs an id and a mark.

```rust,ignore
{{#include ../../../examples/shopping/chapters/3.rs}}
```

## A type of your own

`struct Item` puts three values together. `derive` lets Rust write code for us: `Clone` to copy an item, `PartialEq` to compare two. Uxide compares them to find the rows that really changed.

## A component with properties

`ItemRow` is a component with two arguments. In `ux!` they are its properties: `ItemRow { item, items }`. It gets the item as it is now, and the signal, to change it.

In `for item in items.get() { key: item.id, … }` the **key** tells which row belongs to which item. Without it every change would make all rows again.

A `Row` with `on_click` is a button that looks like you want. An `Icon` says nothing to a blind person, so it has a `label`.

## Values that follow from others

`memo` computes a value from signals and keeps it up to date. `left` never has to be set by hand, so it cannot be wrong.

## Asking first

`async move ||` is a handler that can wait. `remove.await` waits for the answer to the dialog, and the app goes on meanwhile.

## Try

Sort the list so that what is in the basket comes last: `items.sort_by_key(|item| item.done)` inside `update`, after the `for`.
