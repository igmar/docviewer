---
title: GFM sample
tags: [viewer, test]
---

# GitHub-flavoured Markdown

Intro paragraph with **bold**, *italic*, ~~strike~~, `code` and an autolink: https://example.com.

## Tables and lists

| Signal | Width | Notes |
|:-------|------:|:-----:|
| clk    | 1     | main  |
| data   | 8     | bus   |

- [x] Done item
- [ ] Open item
  1. nested
  2. ordered

Term
: Definition list entry.

## Alerts

> [!NOTE]
> Useful information.

> [!WARNING]
> Critical content.

## Images

Local: ![board](img/board.svg)

Remote (not loaded): ![remote](https://example.com/logo.png)

## Diagram

```wavedrom
{ signal: [ { name: 'clk', wave: 'p....' }, { name: 'req', wave: '01..0' } ] }
```

## Code

```rust
fn main() {
    println!("hello");
}
```

## Links

- [RST sample](basic.rst)
- [Bitfield section of the AsciiDoc sample](wavedrom.adoc#_register_bitfield)
- [Back to the top](#github-flavoured-markdown)
- [External](https://example.com/)
- [Not a document](img/board.svg)

## Hostile HTML is removed

<script>document.title = 'pwned'</script>
<img src="img/board.svg" onerror="alert(1)" alt="sanitized image">
<a href="javascript:alert(1)">javascript link</a>

<details><summary>Raw HTML details (allowed)</summary>Inside.</details>

## Footnotes

A claim[^src].

[^src]: The source.
