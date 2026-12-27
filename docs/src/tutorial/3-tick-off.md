# 3. Tick things off

This chapter lets a tap put a thing into the basket, and a button remove what is in it. So far the app has [a list of names](2-list.md) that grows. A name is not enough any more: every thing needs an id and a mark.

This is the whole file now ([3.rs](https://github.com/k18k/uxide/blob/main/examples/shopping/chapters/3.rs) in the repository):

```rust,ignore (a file of examples/shopping, where it is tested)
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
